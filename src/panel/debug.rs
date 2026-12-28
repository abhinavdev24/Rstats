//! Test hooks, controlled by environment variables. Release builds have none of them.
//! docs/07-risks-and-testing.md lists them.

#[cfg(not(debug_assertions))]
mod hooks {
    use crate::read::battery::Snapshot;
    pub fn stays_open() -> bool {
        false
    }
    pub fn dark() -> Option<bool> {
        None
    }
    pub fn room() -> Option<f64> {
        None
    }
    pub fn limit() -> Option<f64> {
        None
    }
    pub fn opened() {}
    pub fn trimmed(_: f64) {}
    pub fn demo(s: Snapshot) -> Snapshot {
        s
    }
}

#[cfg(debug_assertions)]
mod hooks {
    use crate::panel::{exit, open_tab, tab, ui};
    use crate::read::battery::Snapshot;
    use crate::{msg, sys::*};
    use core::ffi::{c_char, c_void, CStr};

    fn env(name: &CStr) -> *const c_char {
        unsafe { getenv(name.as_ptr()) }
    }
    /// RS_STAY=1: keep the window open when the user clicks elsewhere.
    pub fn stays_open() -> bool {
        !env(c"RS_STAY").is_null()
    }
    /// RS_LOOK=dark or light: ignore the system's appearance.
    pub fn dark() -> Option<bool> {
        let look = env(c"RS_LOOK");
        (!look.is_null()).then(|| unsafe { *look } as u8 == b'd')
    }
    fn number(name: &CStr) -> Option<f64> {
        let v = env(name);
        (!v.is_null()).then(|| unsafe { atof(v) })
    }
    /// RS_ROOM=points: act as if the screen were this high.
    pub fn room() -> Option<f64> {
        number(c"RS_ROOM")
    }
    /// RS_LIMIT=MB: start a new window above this footprint.
    pub fn limit() -> Option<f64> {
        number(c"RS_LIMIT").map(|mb| mb * 1048576.0)
    }
    /// RS_PNG=file: save a picture of the window after 5 seconds, then exit.
    pub fn opened() {
        if !env(c"RS_PNG").is_null() {
            make_class(c"RSDebug", c"NSObject", &[(c"save:", save as *const c_void, c"v@:@")]);
            perform_later(new(c"RSDebug"), c"save:", 5.0);
        }
    }
    extern "C" fn save(_: Id, _: Sel, _: Id) {
        let n = msg![ui().window, c"windowNumber"; isize];
        let all = rect(f64::INFINITY, f64::INFINITY, 0.0, 0.0);
        let image = unsafe { CGWindowListCreateImage(all, 8, n as u32, 0) };
        if !image.is_null() {
            let rep =
                msg![msg![cls(c"NSBitmapImageRep"), c"alloc"; Id], c"initWithCGImage:", image => Id; Id];
            let none = shared(c"NSDictionary", c"dictionary");
            let data = msg![rep, c"representationUsingType:properties:", 4 => usize, none => Id; Id];
            msg![data, c"writeToFile:atomically:", ns(env(c"RS_PNG")) => Id, true => bool; bool];
        }
        exit(0)
    }
    /// RS_SWITCH=n: change tab n times, printing the footprint after each purge, then exit.
    pub fn trimmed(bytes: f64) {
        let changes = env(c"RS_SWITCH");
        unsafe {
            if changes.is_null() {
                return;
            }
            let (n, which) = (ui().changes, ui().which);
            dprintf(
                1,
                c"%d %s %.2f MB\n".as_ptr(),
                n,
                tab::NAMES[which as usize].as_ptr(),
                bytes / 1048576.0,
            );
            if n as f64 >= atof(changes) {
                exit(0);
            }
            open_tab((which + 1) % tab::COUNT as u32);
        }
    }
    /// RS_DEMO: replaces the readings that decide the flow state with made-up ones:
    /// c = charging, a = assisting, p = plugged in, d = discharging, m = measuring.
    pub fn demo(mut s: Snapshot) -> Snapshot {
        let demo = env(c"RS_DEMO");
        if demo.is_null() {
            return s;
        }
        let (external, charging, adapter, battery, load) = match unsafe { *demo } as u8 {
            b'c' => (true, true, 33.5, 22., 11.5),
            b'a' => (true, false, 28., -14., 42.),
            b'p' => (true, false, 9.2, 0., 9.2),
            b'm' => (true, true, 0., 0., 12.),
            _ => (false, false, 0., -4., 4.),
        };
        s.status.external = external;
        s.status.charging = charging;
        (s.adapter_w, s.battery_w, s.load_w) = (adapter, battery, load);
        s.battery_a = battery / 12.34;
        s.charger_v = if adapter > 0. { 20. } else { 0. };
        s.charger_a = adapter / 20.;
        s.rated_w = if external { 67. } else { 0. };
        s
    }
}

pub use hooks::*;
