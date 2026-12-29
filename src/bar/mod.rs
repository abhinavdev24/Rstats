//! The long-lived process: samples totals every 2 seconds, shows them in the menu bar and keeps
//! their history for the window. Nothing else is ever loaded here.

mod awake;
mod child;
mod debug;
mod icon;
mod lid;
mod mirrors;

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
/// How often leftover memory is returned to macOS.
const REDRAWS_PER_PURGE: u32 = 30;
/// Seconds after a change of width until AppKit's new pictures of the item are cleaned up.
const PURGE_DELAY: f64 = 1.0;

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
    /// A charger is connected.
    pub plugged: bool,
    pub supply: battery::Supply,
    /// Whether caffeinate is on, and the seconds it has left if it ends.
    pub caffeine: (bool, Option<i64>),
}

struct Bar {
    /// The NSStatusItem.
    item: Id,
    timer: Id,
    /// Receives timers and clicks.
    target: Id,
    /// Width of the item.
    width: f64,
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
    timer: NIL,
    target: NIL,
    width: 0.0,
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

    awake::reset();
    lid::prepare();
    child::watch(requested);
    mirrors::replace_pictures();
    let target = make_item();
    battery::on_change(power_changed);
    pause_with_display(target);
    b.timer = repeat(target, c"tick:", INTERVAL);
    msg![b.timer, c"setTolerance:", 0.3 => f64; ()];
    keep_awake();
    sample();
    debug::started();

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
            (c"purge:", purge as *const c_void, c"v@:@"),
            (c"mirror:", fill_mirrors as *const c_void, c"v@:@"),
            (c"sleep:", display_off as *const c_void, c"v@:@"),
            (c"wake:", display_on as *const c_void, c"v@:@"),
        ],
    );
    let b = bar();
    let target = new(c"RSBar");
    b.target = target;
    let system = shared(c"NSStatusBar", c"systemStatusBar");
    b.item = msg![msg![system, c"statusItemWithLength:", VARIABLE_LENGTH => f64; Id], c"retain"; Id];
    msg![button(), c"setTarget:", target => Id; ()];
    msg![button(), c"setAction:", sel(c"click:") => Sel; ()];
    msg![button(), c"sendActionOn:", LEFT_UP | RIGHT_UP => u64; isize];
    msg![button(), c"setWantsLayer:", true => bool; ()];
    target
}

fn button() -> Id {
    msg![bar().item, c"button"; Id]
}

/// Nobody can see the icon while the display is off, so nothing is sampled then.
fn pause_with_display(target: Id) {
    if debug::stays_awake() {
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
        child::open(c"--menu", panel::MAIN_MENU, area);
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
        icon::Part::Cup => {
            // Clicking the cup again only closes its menu.
            if !child::menu_just_closed() {
                child::close();
                let left = area.x + (area.w - icon::width()) / 2.0 + icon::cup_left();
                child::open(c"--menu", panel::CAFFEINE_MENU, rect(left, area.y, area.w, area.h));
            }
            return;
        }
    };
    choose(tab, area);
}

fn choose(tab: u32, area: Rect) {
    if !child::is_open() {
        child::close(); // it may be asking for a time
        child::open(c"--panel", tab, area);
    } else if history::open_tab() == tab {
        child::close();
    } else {
        history::want_tab(tab);
        child::change_tab();
    }
}

/// Does what a window or menu asked for when it ended.
fn requested(code: i32) {
    if code == panel::CAFFEINE_CHANGED {
        awake::apply();
        lid::apply();
        show(history::record());
    } else {
        reopen();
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

extern "C" fn purge(_: Id, _: Sel, _: Id) {
    slim::purge();
}

/// Fills mirrors that macOS has just added, for example for a new space.
fn show_mirrors_soon() {
    perform_later(bar().target, c"mirror:", 0.05);
}
extern "C" fn fill_mirrors(_: Id, _: Sel, _: Id) {
    mirrors::show(button());
}

/// Called by macOS on every power change, so that the icon follows at once.
extern "C" fn power_changed(_: *mut c_void) {
    let Some(status) = bar().battery.as_ref().and_then(|b| b.status()).map(debug::demo) else { return };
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
    let battery = b.battery.as_ref().and_then(|b| b.status()).map(debug::demo);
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

/// Draws the icon, if it would look different, and fits the item to it.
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
        plugged: n.battery.external,
        supply: n.battery.supply(),
        caffeine: awake::status(),
    };
    let b = bar();
    let pool = unsafe { objc_autoreleasePoolPush() };
    let changed = icon::update(&reading);
    let width = icon::width();
    if width != b.width {
        b.width = width;
        msg![b.item, c"setLength:", width => f64; ()];
        perform_later(b.target, c"purge:", PURGE_DELAY);
    }
    mirrors::show(button());
    if changed {
        b.redraws += 1;
        msg![button(), c"setAccessibilityLabel:", ns(icon::spoken().p()) => Id; ()];
        debug::redrawn(b.redraws);
    }
    unsafe { objc_autoreleasePoolPop(pool) };
    if b.redraws >= debug::redraws_per_purge().unwrap_or(REDRAWS_PER_PURGE) {
        b.redraws = 0;
        slim::purge();
    }
}
