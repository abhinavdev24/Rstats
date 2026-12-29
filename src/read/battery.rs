//! Read-only battery and charger data from the I/O registry and the SMC.

use super::cf::{get, number, Entry, Owned};
use super::smc::Smc;
use crate::{msg, sys::*};
use core::ffi::{c_void, CStr};

/// What IOKit reports for a time estimate that is not ready.
const STILL_CALCULATING: i64 = 65535;

/// What the menu bar shows.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Status {
    pub percent: i32,
    pub charging: bool,
    /// A charger is connected.
    pub external: bool,
    /// Low Power Mode is on.
    pub low_power: bool,
}

/// What the colour of the battery stands for, in the menu bar and in the window.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Supply {
    /// Yellow. Comes first, whether a charger is connected or not.
    LowPower,
    /// Green.
    Charger,
    /// Blue.
    #[default]
    Battery,
}
impl Status {
    pub fn supply(&self) -> Supply {
        if self.low_power {
            Supply::LowPower
        } else if self.external {
            Supply::Charger
        } else {
            Supply::Battery
        }
    }
}

/// Everything the Battery tab shows.
#[derive(Clone, Copy, PartialEq)]
pub struct Snapshot {
    pub status: Status,
    pub design_mah: i64,
    pub max_mah: i64,
    pub cycles: i64,
    /// Celsius.
    pub temperature: Option<f64>,
    /// Minutes, or None while macOS is still working it out.
    pub to_full: Option<i64>,
    pub to_empty: Option<i64>,

    // Amps, volts and watts. Battery values are positive when charging, negative when discharging.
    pub charger_a: f64,
    pub charger_v: f64,
    pub battery_a: f64,
    pub battery_v: f64,
    pub adapter_w: f64,
    /// What the charger is rated for, or 0 if unknown.
    pub rated_w: f64,
    pub battery_w: f64,
    pub load_w: f64,
}

impl Snapshot {
    /// Plugged in, but macOS hasn't published adapter numbers yet. A connected
    /// charger always has bus voltage, so ~0 V means "not measured yet".
    pub fn pending(&self) -> bool {
        self.status.external && self.charger_v < 1.0
    }
    /// Battery capacity left compared with when it was new, 0 to 1.
    pub fn health(&self) -> f64 {
        (self.max_mah as f64 / (self.design_mah as f64).max(1.0)).min(1.0)
    }
}

/// Whether Low Power Mode is on right now. macOS keeps separate settings for battery and charger,
/// and this follows the one in use.
fn low_power() -> bool {
    msg![shared(c"NSProcessInfo", c"processInfo"), c"isLowPowerModeEnabled"; bool]
}

/// The battery's I/O registry entry. Only the keys we need are ever fetched.
pub struct Battery(Entry);

impl Battery {
    pub fn open() -> Option<Battery> {
        Entry::service(c"AppleSmartBattery").map(Battery)
    }
    fn prop(&self, key: &CStr) -> Owned {
        self.0.prop(key)
    }
    fn num(&self, key: &CStr) -> Option<f64> {
        number(self.prop(key).0)
    }
    fn flag(&self, key: &CStr) -> bool {
        let v = self.prop(key);
        unsafe { !v.0.is_null() && CFGetTypeID(v.0) == CFBooleanGetTypeID() && CFBooleanGetValue(v.0) }
    }

    /// The few cheap values the menu bar needs.
    pub fn status(&self) -> Option<Status> {
        Some(Status {
            percent: self.num(c"CurrentCapacity")? as i32,
            charging: self.flag(c"IsCharging"),
            external: self.flag(c"ExternalConnected"),
            low_power: low_power(),
        })
    }

    pub fn snapshot(&self, smc: Option<&Smc>) -> Option<Snapshot> {
        let status = self.status()?;
        let data = self.prop(c"BatteryData");
        let tele = self.prop(c"PowerTelemetryData");
        let adapter = self.prop(c"AdapterDetails");
        // Adapter telemetry keeps stale values after unplugging, so gate it.
        let live = |k: &CStr| if status.external { get(&tele, k).unwrap_or(0.0) / 1000.0 } else { 0.0 };

        let adapter_w = live(c"SystemPowerIn");
        let load_w = get(&tele, c"SystemLoad").unwrap_or(0.0) / 1000.0;
        let battery_v = self.num(c"Voltage").unwrap_or(0.0) / 1000.0;

        // Amperage may arrive as an unsigned 16-bit value holding a negative number.
        let mut ma = self.num(c"Amperage").unwrap_or(0.0);
        if ma > 32767.0 && ma <= 65535.0 {
            ma -= 65536.0;
        }
        // Some Apple Silicon Macs leave Amperage at 0; use adapter - load instead.
        let (battery_a, battery_w) = if ma != 0.0 {
            (ma / 1000.0, battery_v * ma / 1000.0)
        } else if status.external {
            let w = adapter_w - load_w;
            (if battery_v > 0.0 { w / battery_v } else { 0.0 }, w)
        } else {
            (if battery_v > 0.0 { -load_w / battery_v } else { 0.0 }, -load_w)
        };

        let int = |v: Option<f64>| v.unwrap_or(0.0) as i64;
        let minutes = |k: &CStr| self.num(k).map(|m| m as i64).filter(|m| *m != STILL_CALCULATING);
        Some(Snapshot {
            status,
            design_mah: int(get(&data, c"DesignCapacity").or_else(|| self.num(c"DesignCapacity"))),
            max_mah: int(self.num(c"AppleRawMaxCapacity").or_else(|| get(&data, c"FullChargeCapacity"))),
            cycles: int(self.num(c"CycleCount")),
            temperature: smc.and_then(temperature),
            to_full: minutes(c"AvgTimeToFull"),
            to_empty: minutes(c"AvgTimeToEmpty"),
            charger_a: live(c"SystemCurrentIn"),
            charger_v: live(c"SystemVoltageIn"),
            battery_a,
            battery_v,
            adapter_w,
            rated_w: if status.external { get(&adapter, c"Watts").unwrap_or(0.0) } else { 0.0 },
            battery_w,
            load_w,
        })
    }
}

/// Average of the battery sensors that respond.
fn temperature(smc: &Smc) -> Option<f64> {
    let (mut sum, mut n) = (0.0, 0.0);
    for key in [b"TB0T", b"TB1T", b"TB2T"] {
        let value = smc.size(key).and_then(|size| smc.read(key, size));
        if let Some(t) = value.filter(|t| *t > -40.0 && *t < 120.0) {
            sum += t;
            n += 1.0;
        }
    }
    (n > 0.0).then(|| sum / n)
}

/// Calls `cb` on the main run loop whenever macOS reports a power change. No polling.
pub fn on_change(cb: extern "C" fn(*mut c_void)) {
    unsafe {
        let src = IOPSNotificationCreateRunLoopSource(cb, NIL);
        if !src.is_null() {
            CFRunLoopAddSource(CFRunLoopGetMain(), src, kCFRunLoopCommonModes);
        }
    }
}
