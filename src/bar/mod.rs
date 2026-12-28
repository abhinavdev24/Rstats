//! The long-lived process: samples totals every 2 seconds, shows them in the menu bar and keeps
//! their history for the window. Nothing else is ever loaded here.

mod child;
mod icon;

use crate::history::{self, clock, share, Record, Sample};
use crate::panel::{self, keep_awake};
use crate::read::{battery, cpu, gpu, net, ram, rate, temp};
use crate::{msg, slim, sys::*};
use core::ffi::c_void;
use core::ptr::addr_of_mut;

/// Seconds between samples.
const INTERVAL: f64 = 2.0;
/// Samples further apart than this have a gap between them: the Mac was asleep.
const GAP: f64 = 3.0 * INTERVAL;
/// AppKit keeps a picture of every icon it has shown until it is asked to clean up.
const REDRAWS_PER_PURGE: u32 = 8;

/// What the menu bar shows. Shares are 0 to 1, speeds are bytes per second.
#[derive(Clone, Copy, Default)]
pub struct Reading {
    pub up: f64,
    pub down: f64,
    pub ram: f64,
    pub cpu: f64,
    pub gpu: f64,
    pub cpu_temp: f64,
    pub gpu_temp: f64,
    pub percent: i32,
    pub charging: bool,
    pub external: bool,
}

struct Bar {
    /// The NSStatusItem.
    item: Id,
    /// Shows the icon's bitmap, on top of the item's empty button.
    layer: Id,
    timer: Id,
    /// Width of the item, and whether it was drawn for a dark menu bar.
    width: f64,
    dark: bool,
    redraws: u32,

    at: f64,
    resets: u32,
    load: cpu::Load,
    gpu: Option<gpu::Gpu>,
    traffic: net::Traffic,
    temperatures: Option<temp::Temperatures>,
    battery: Option<battery::Battery>,
}

static mut BAR: Bar = Bar {
    item: NIL,
    layer: NIL,
    timer: NIL,
    width: 0.0,
    dark: false,
    redraws: 0,
    at: 0.0,
    resets: 0,
    load: cpu::Load::NEW,
    gpu: None,
    traffic: net::Traffic::NEW,
    temperatures: None,
    battery: None,
};
/// Only used on the main thread.
fn bar() -> &'static mut Bar {
    unsafe { &mut *addr_of_mut!(BAR) }
}

pub fn run(app: Id) {
    history::open();
    let b = bar();
    b.resets = history::resets();
    b.gpu = Some(gpu::Gpu::open());
    b.temperatures = temp::Temperatures::open(crate::read::chip_generation());
    b.battery = battery::Battery::open();

    child::watch(reopen);
    let target = make_item();
    battery::on_change(power_changed);
    pause_with_display(target);
    b.timer = repeat(target, c"tick:", INTERVAL);
    msg![b.timer, c"setTolerance:", 0.3 => f64; ()];
    keep_awake();
    sample();
    #[cfg(debug_assertions)] // RS_CLICK=1: act out clicks on the icon, one every 4 seconds
    if unsafe { !getenv(c"RS_CLICK".as_ptr()).is_null() } {
        repeat(target, c"act:", 4.0);
    }

    // Do not replace this with a plain run loop: the app would then ignore requests to quit.
    msg![app, c"run"; ()];
}

/// Creates the item, and returns the object that receives its events.
fn make_item() -> Id {
    const VARIABLE_LENGTH: f64 = -1.0;
    const LEFT_UP: u64 = 1 << 2;
    const RIGHT_UP: u64 = 1 << 4;
    make_class(
        c"RSBar",
        c"NSObject",
        &[
            (c"click:", clicked as *const c_void, c"v@:@"),
            (c"tick:", tick as *const c_void, c"v@:@"),
            (c"sleep:", display_off as *const c_void, c"v@:@"),
            (c"wake:", display_on as *const c_void, c"v@:@"),
            #[cfg(debug_assertions)]
            (c"act:", act as *const c_void, c"v@:@"),
        ],
    );
    let b = bar();
    let target = new(c"RSBar");
    let system = shared(c"NSStatusBar", c"systemStatusBar");
    b.item = msg![msg![system, c"statusItemWithLength:", VARIABLE_LENGTH => f64; Id], c"retain"; Id];
    msg![button(), c"setTarget:", target => Id; ()];
    msg![button(), c"setAction:", sel(c"click:") => Sel; ()];
    msg![button(), c"sendActionOn:", LEFT_UP | RIGHT_UP => u64; isize];
    msg![button(), c"setWantsLayer:", true => bool; ()];
    b.layer = msg![shared(c"CALayer", c"layer"), c"retain"; Id];
    msg![msg![button(), c"layer"; Id], c"addSublayer:", b.layer => Id; ()];
    target
}

fn button() -> Id {
    msg![bar().item, c"button"; Id]
}

/// Nobody can see the icon while the display is off, so nothing is sampled then.
fn pause_with_display(target: Id) {
    #[cfg(debug_assertions)] // RS_AWAKE=1: keep going, for long measurements
    if unsafe { !getenv(c"RS_AWAKE".as_ptr()).is_null() } {
        return;
    }
    let center = msg![shared(c"NSWorkspace", c"sharedWorkspace"), c"notificationCenter"; Id];
    for (action, name) in unsafe {
        [
            (c"sleep:", NSWorkspaceScreensDidSleepNotification),
            (c"wake:", NSWorkspaceScreensDidWakeNotification),
        ]
    } {
        msg![center, c"addObserver:selector:name:object:",
            target => Id, sel(action) => Sel, name => Id, NIL => Id; ()];
    }
}
extern "C" fn display_off(_: Id, _: Sel, _: Id) {
    msg![bar().timer, c"setFireDate:", shared(c"NSDate", c"distantFuture") => Id; ()];
}
extern "C" fn display_on(_: Id, _: Sel, _: Id) {
    msg![bar().timer, c"setFireDate:", shared(c"NSDate", c"date") => Id; ()];
}

// ---- clicks ----

/// A left click opens the tab under the pointer, or closes the window if that tab is already
/// open. A right click shows the menu.
extern "C" fn clicked(_: Id, _: Sel, _: Id) {
    const RIGHT_UP: u64 = 4;
    let area = msg![msg![button(), c"window"; Id], c"frame"; Rect];
    let event = msg![shared(c"NSApplication", c"sharedApplication"), c"currentEvent"; Id];
    if !event.is_null() && msg![event, c"type"; u64] == RIGHT_UP {
        child::close();
        child::open(c"--menu", 0, area);
        return;
    }
    let at = msg![cls(c"NSEvent"), c"mouseLocation"; Point];
    let x = at.x - area.x - (area.w - icon::width()) / 2.0;
    let y = area.y + area.h / 2.0 + icon::HEIGHT / 2.0 - at.y;
    let tab = match icon::part_at(x, y) {
        icon::Part::Network => panel::NETWORK,
        icon::Part::Ram => panel::RAM,
        icon::Part::Cpu => panel::CPU,
        icon::Part::Gpu => panel::GPU,
        icon::Part::Battery => panel::BATTERY,
    };
    choose(tab, area);
}

fn choose(tab: u32, area: Rect) {
    if !child::is_open() {
        child::open(c"--panel", tab, area);
    } else if history::open_tab() == tab {
        child::close();
    } else {
        history::want_tab(tab);
        child::change_tab();
    }
}

/// Opens CPU, switches to GPU, closes it by choosing GPU again, and so on.
#[cfg(debug_assertions)]
extern "C" fn act(_: Id, _: Sel, _: Id) {
    static mut STEP: usize = 0;
    let area = msg![msg![button(), c"window"; Id], c"frame"; Rect];
    unsafe {
        let tab =
            [panel::CPU, panel::GPU, panel::GPU, panel::NETWORK, panel::BATTERY, panel::BATTERY][STEP % 6];
        STEP += 1;
        choose(tab, area);
        dprintf(2, c"chose %d, window open: %d\n".as_ptr(), tab, child::is_open() as i32);
    }
}

/// The window has used too much memory and ended itself: open a fresh one on the same tab.
fn reopen() {
    let area = msg![msg![button(), c"window"; Id], c"frame"; Rect];
    child::open(c"--panel", history::open_tab(), area);
}

// ---- sampling ----

extern "C" fn tick(_: Id, _: Sel, _: Id) {
    sample();
}

/// Called by macOS on every power change, so that the icon follows at once.
extern "C" fn power_changed(_: *mut c_void) {
    let Some(status) = bar().battery.as_ref().and_then(|b| b.status()) else { return };
    history::write(|r| r.now.battery = status);
    show(history::record());
}

/// Takes one reading of everything the menu bar and the charts show.
fn sample() {
    let b = bar();
    let now = clock();
    let seconds = now - b.at;
    let first = b.at == 0.0;
    b.at = now;

    let load = b.load.read();
    let gpu = b.gpu.as_ref().and_then(|g| g.read());
    let ram = ram::read();
    let (up, down) = b.traffic.read();
    let temperatures = b.temperatures.as_ref().map(|t| t.read());
    let battery = b.battery.as_ref().and_then(|b| b.status());
    let resets = history::resets();
    let reset = core::mem::replace(&mut b.resets, resets) != resets;

    history::write(|r| {
        if let Some((system, user)) = load {
            (r.now.cpu_system, r.now.cpu_user) = (system, user);
        }
        (r.now.gpu, r.now.gpu_mem) = gpu.unwrap_or_default();
        r.now.ram = ram.unwrap_or(r.now.ram);
        (r.now.cpu_temp, r.now.gpu_temp) = temperatures.unwrap_or_default();
        r.now.up = rate(0.0, up, seconds).unwrap_or(0.0);
        r.now.down = rate(0.0, down, seconds).unwrap_or(0.0);
        if reset {
            (r.now.total_up, r.now.total_down) = (0.0, 0.0);
        }
        r.now.total_up += up;
        r.now.total_down += down;
        if let Some(status) = battery {
            r.now.battery = status;
            r.set_bar(unsafe { time(core::ptr::null_mut()) }, history::bar(&status));
        }
        if first || seconds > GAP {
            r.push(Sample::GAP);
        } else {
            let n = &r.now;
            r.push(Sample {
                cpu: share(n.cpu_system + n.cpu_user),
                gpu: share(n.gpu),
                ram: share(n.ram.used / n.ram.total.max(1.0)),
                gpu_mem: (n.gpu_mem / 1048576.0) as u16,
                up: n.up as u32,
                down: n.down as u32,
            });
        }
    });
    show(history::record());
}

// ---- drawing ----

/// RS_BAR_PNG=file: saves the item as AppKit's own snapshots of it, for other displays, show it.
#[cfg(debug_assertions)]
fn save_picture(button: Id) {
    unsafe {
        let file = getenv(c"RS_BAR_PNG".as_ptr());
        if file.is_null() || bar().redraws != 3 {
            return;
        }
        let area = msg![button, c"bounds"; Rect];
        let rep = msg![button, c"bitmapImageRepForCachingDisplayInRect:", area => Rect; Id];
        msg![button, c"cacheDisplayInRect:toBitmapImageRep:", area => Rect, rep => Id; ()];
        let none = shared(c"NSDictionary", c"dictionary");
        let data = msg![rep, c"representationUsingType:properties:", 4 => usize, none => Id; Id];
        msg![data, c"writeToFile:atomically:", ns(file) => Id, true => bool; bool];
    }
}

/// Draws the icon, if it would look different, and fits the item to it.
///
/// Giving AppKit a new NSImage each time would take about 20 ms, against 5 ms for this.
fn show(r: &Record) {
    let n = &r.now;
    let reading = Reading {
        up: n.up,
        down: n.down,
        ram: n.ram.used / n.ram.total.max(1.0),
        cpu: n.cpu_system + n.cpu_user,
        gpu: n.gpu,
        cpu_temp: n.cpu_temp,
        gpu_temp: n.gpu_temp,
        percent: n.battery.percent,
        charging: n.battery.charging,
        external: n.battery.external,
    };
    let b = bar();
    let pool = unsafe { objc_autoreleasePoolPush() };
    let button = button();
    let name = msg![msg![button, c"effectiveAppearance"; Id], c"name"; Id];
    let dark = msg![name, c"containsString:", ns(c"Dark".as_ptr()) => Id; bool];
    if icon::update(&reading) || dark != b.dark {
        b.dark = dark;
        let scale = msg![msg![button, c"window"; Id], c"backingScaleFactor"; f64].max(1.0);
        let transaction = cls(c"CATransaction");
        msg![transaction, c"begin"; ()];
        msg![transaction, c"setDisableActions:", true => bool; ()];
        let width = icon::width();
        if width != b.width {
            b.width = width;
            msg![b.item, c"setLength:", width => f64; ()];
        }
        let area = msg![button, c"bounds"; Rect];
        let y = ((area.h - icon::HEIGHT) / 2.0) as i32 as f64;
        let frame = rect((area.w - width) / 2.0, y, width, icon::HEIGHT);
        let contents = icon::draw(scale, dark);
        msg![b.layer, c"setFrame:", frame => Rect; ()];
        msg![b.layer, c"setContents:", contents => Id; ()];
        msg![transaction, c"commit"; ()];
        msg![button, c"setAccessibilityLabel:", ns(icon::spoken().p()) => Id; ()];
        b.redraws += 1;
        #[cfg(debug_assertions)]
        save_picture(button);
    }
    unsafe { objc_autoreleasePoolPop(pool) };
    if b.redraws >= REDRAWS_PER_PURGE {
        b.redraws = 0;
        slim::purge();
    }
}
