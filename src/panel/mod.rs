//! The short-lived process: the window, or the right-click menu. Exits as soon as it closes.
//!
//! Only the tab on screen is loaded. This file holds the window's state, starts it, switches
//! between tabs and redraws the page. The rest is split by job:
//!
//! - `window`: the window and its layers, `menu`: the right-click menu,
//!   `caffeine_menu`: the coffee cup's menu,
//!   `until_dialog`: asks it for a date and time
//! - `input`: clicks and the pointer
//! - `header`, `page`, `charts`, `processes`, `ribbons`: the parts that tabs are drawn from
//! - `tab`: what the tabs have in common, `tab_*`: one file per tab
//! - `debug`: test hooks, absent from release builds

mod caffeine_menu;
mod charts;
mod debug;
mod header;
mod input;
mod menu;
mod page;
mod processes;
mod ribbons;
mod tab;
mod tab_battery;
mod tab_cpu;
mod tab_gpu;
mod tab_net;
mod tab_ram;
mod until_dialog;
mod window;

use crate::draw::set_dark;
use crate::history::{self, Record};
use crate::read::procs::ROWS;
use crate::read::{footprint, tool};
use crate::{fmt, msg, slim, sys::*};
use core::ffi::c_void;
use core::ptr::{addr_of_mut, null_mut};
use page::{Action, Page, COLORS, INNER};
use tab::Tab;
use window::{layer, PAD};

pub use tab::{BATTERY, CPU, GPU, NETWORK, RAM};

/// Seconds between readings.
const REFRESH: f64 = 2.0;
/// Many readings are changes since the one before, so the second one follows quickly.
const SECOND_READING: f64 = 0.5;
/// Seconds after opening a tab until memory left over from the last one is returned to macOS.
const TRIM_DELAY: f64 = 0.7;
/// If more than this many bytes are still used after that, a new process takes over.
const LIMIT: f64 = 10.0 * 1048576.0;
/// Exit code that asks the menu bar process for a new window on the same tab.
pub const REOPEN: i32 = 75;
/// Exit code that tells the menu bar process about a new caffeinate session.
pub const CAFFEINE_CHANGED: i32 = 76;
/// The menus, as numbered in this process's arguments.
pub const MAIN_MENU: u32 = 0;
pub const CAFFEINE_MENU: u32 = 1;

struct Ui {
    /// The menu bar icon's position on screen.
    icon: Rect,
    window: Id,
    /// The content view, which also receives every action.
    view: Id,
    // Layers, back to front. The page's coloured shapes and charts are inside `sheet`.
    bubble: Id,
    tip: Id,
    /// Everything gray.
    sheet: Id,
    shapes: [Id; COLORS],

    tab: Tab,
    /// Which tab is open.
    which: u32,
    /// How often the tab was changed.
    changes: u32,
    record: Record,
    /// Places that react to a click, in window coordinates from the top left.
    hits: [(Rect, Action); 10],
    hit_count: usize,
    /// Top of the process rows in window coordinates, and their number.
    rows: (f64, usize),
    /// The process row under the pointer.
    hover: Option<usize>,
    /// The layer with the force quit cross, while there is one.
    cross: Id,
    /// Height of the window without its tip.
    height: f64,
    /// Pixels per point.
    scale: f64,
}

static mut UI: Ui = Ui {
    icon: rect(0.0, 0.0, 0.0, 0.0),
    window: NIL,
    view: NIL,
    bubble: NIL,
    tip: NIL,
    sheet: NIL,
    shapes: [NIL; COLORS],
    tab: Tab::None,
    which: 0,
    changes: 0,
    record: Record::EMPTY,
    hits: [(rect(0.0, 0.0, 0.0, 0.0), Action::Tab(0)); 10],
    hit_count: 0,
    rows: (0.0, 0),
    hover: None,
    cross: NIL,
    height: 0.0,
    scale: 2.0,
};

/// Everything here runs on the main thread, and callers use one field at a time.
fn ui() -> &'static mut Ui {
    unsafe { &mut *addr_of_mut!(UI) }
}

// ---- starting up ----

/// Shows a menu, then returns.
pub fn run_menu(which: u32, icon: Rect) {
    if which != CAFFEINE_MENU {
        return menu::show(icon);
    }
    history::open();
    if caffeine_menu::show(icon) {
        exit(CAFFEINE_CHANGED);
    }
}

/// Shows the window and handles events until it closes.
pub fn run_window(app: Id, which: u32, icon: Rect) {
    history::open();
    // Tools that have ended are then cleaned up by macOS.
    unsafe { signal_ignore(SIGCHLD) };

    let appearance = msg![msg![app, c"effectiveAppearance"; Id], c"name"; Id];
    set_dark(debug::dark().unwrap_or(msg![appearance, c"containsString:", ns(c"Dark".as_ptr()) => Id; bool]));

    let u = ui();
    u.icon = icon;
    u.view = make_view();
    msg![u.view, c"setWantsLayer:", true => bool; ()];
    u.window = window::create(u.view, icon);
    u.scale = msg![u.window, c"backingScaleFactor"; f64];
    u.bubble = window::make_bubble();
    u.tip = layer(c"CALayer", -2.0);
    u.sheet = layer(c"CALayer", -1.0);

    open_tab(which);
    msg![u.window, c"orderFrontRegardless"; ()];
    input::watch_pointer();
    debug::opened();
    input::close_when_user_leaves();
    listen_for_tab_requests();
    let timer = repeat(u.view, c"tick:", REFRESH);
    msg![timer, c"setTolerance:", 0.3 => f64; ()];
    keep_awake();
    msg![app, c"run"; ()];
}

/// The view that receives every action in this process.
fn make_view() -> Id {
    make_class(
        c"RSView",
        c"NSView",
        &[
            (c"mouseDown:", input::clicked as *const c_void, c"v@:@"),
            (c"mouseEntered:", input::pointed as *const c_void, c"v@:@"),
            (c"mouseMoved:", input::pointed as *const c_void, c"v@:@"),
            (c"mouseExited:", input::pointer_left as *const c_void, c"v@:@"),
            (c"acceptsFirstMouse:", yes as *const c_void, c"B@:@"),
            (c"tick:", tick as *const c_void, c"v@:@"),
            (c"soon:", tick as *const c_void, c"v@:@"),
            (c"trim:", trim as *const c_void, c"v@:@"),
            (c"left:", input::switched_away as *const c_void, c"v@:@"),
            (c"isAccessibilityElement", yes as *const c_void, c"B@:"),
            (c"accessibilityRole", role as *const c_void, c"@@:"),
        ],
    );
    new(c"RSView")
}
extern "C" fn yes() -> bool {
    true
}
extern "C" fn role(_: Id, _: Sel) -> Id {
    ns(c"AXGroup".as_ptr())
}

/// Keeps App Nap from delaying the readings, but still lets the Mac sleep.
pub fn keep_awake() {
    // NSActivityUserInitiatedAllowingIdleSystemSleep
    const USER_INITIATED: u64 = 0x00EF_FFFF;
    let activity = msg![shared(c"NSProcessInfo", c"processInfo"), c"beginActivityWithOptions:reason:",
        USER_INITIATED => u64, ns(c"Showing live readings".as_ptr()) => Id; Id];
    msg![activity, c"retain"; Id];
}

/// The menu bar process sends SIGUSR1 after storing which tab it wants.
fn listen_for_tab_requests() {
    extern "C" fn requested(_: *mut c_void) {
        let wanted = history::wanted_tab();
        if wanted != ui().which && wanted < tab::COUNT as u32 {
            open_tab(wanted);
        }
    }
    unsafe {
        signal_ignore(SIGUSR1);
        let kind = &raw const _dispatch_source_type_signal;
        let s =
            dispatch_source_create(kind.cast(), SIGUSR1 as usize, 0, (&raw const _dispatch_main_q).cast());
        dispatch_source_set_event_handler_f(s, requested);
        dispatch_resume(s);
    }
}

// ---- events ----

fn exit(code: i32) -> ! {
    tool::stop_all();
    unsafe { _exit(code) }
}

/// The user turned to something else.
fn leave() {
    if !debug::stays_open() {
        exit(0);
    }
}

extern "C" fn tick(_: Id, _: Sel, _: Id) {
    // Orphans are adopted by process 1, so this means the menu bar process is gone.
    if unsafe { getppid() } == 1 && !debug::stays_open() {
        exit(0);
    }
    tool::check_time();
    read();
}

// ---- tabs ----

/// Unloads the current tab, then loads another. The old one is gone before the new one is
/// created, so that two are never in memory at once.
fn open_tab(which: u32) {
    let u = ui();
    unsafe {
        let pool = objc_autoreleasePoolPush();
        if !matches!(u.tab, Tab::None) {
            u.changes += 1;
            unload();
        }
        objc_autoreleasePoolPop(pool);

        let pool = objc_autoreleasePoolPush();
        u.which = which;
        history::set_open_tab(which);
        u.tab.load(which);
        read();
        objc_autoreleasePoolPop(pool);
    }
    perform_later(u.view, c"soon:", SECOND_READING);
    perform_later(u.view, c"trim:", TRIM_DELAY);
}

fn unload() {
    let u = ui();
    tool::stop_all();
    u.tab = Tab::None;
    u.hover = None;
    for shape in &mut u.shapes {
        page::remove_layer(*shape);
        *shape = NIL;
    }
    msg![u.sheet, c"setContents:", NIL => Id; ()];
}

extern "C" fn trim(_: Id, _: Sel, _: Id) {
    slim::purge();
    let used = footprint(unsafe { getpid() }).unwrap_or(0.0);
    debug::trimmed(used);
    // Frameworks may hold on to memory that belonged to earlier tabs. Starting again frees it.
    // A window that has not changed tabs yet would only end up here again, so it stays.
    if used > debug::limit().unwrap_or(LIMIT) && ui().changes > 0 && !debug::stays_open() {
        exit(REOPEN);
    }
}

fn read() {
    let u = ui();
    history::copy(&mut u.record);
    u.tab.read();
    redraw();
}

// ---- drawing ----

/// Draws the page again from the latest readings.
fn redraw() {
    let u = ui();
    unsafe {
        let pool = objc_autoreleasePoolPush();
        // Without this, Core Animation would animate every change of size and content.
        let transaction = cls(c"CATransaction");
        msg![transaction, c"begin"; ()];
        msg![transaction, c"setDisableActions:", true => bool; ()];

        if let Some(icons) = u.tab.icons() {
            icons.update(processes::list(u.which));
        }
        let full = header::HEIGHT + u.tab.height();
        let excess = full + 2.0 * PAD - debug::room().unwrap_or(window::room());
        let hidden_rows = ((excess / page::ROW + 0.999).max(0.0) as usize).min(ROWS);
        let inner = full - hidden_rows as f64 * page::ROW;
        if inner + 2.0 * PAD != u.height {
            window::fit(inner + 2.0 * PAD);
            msg![u.sheet, c"setFrame:", rect(PAD, PAD, INNER, inner) => Rect; ()];
        }
        let canvas = window::canvas(INNER, inner, false);
        let mut page = Page {
            canvas: &canvas,
            record: &u.record,
            y: 0.0,
            height: inner,
            hidden_rows,
            shapes: [null_mut(); COLORS],
        };
        u.hit_count = 0;
        u.rows = (0.0, 0);
        if !u.cross.is_null() {
            page::remove_layer(u.cross);
            u.cross = NIL;
        }
        header::draw(&mut page);
        u.tab.draw(&mut page);
        #[cfg(debug_assertions)]
        if !(-0.01..0.01).contains(&(page.y - inner)) {
            dprintf(2, c"tab %d: drew %f of %f points\n".as_ptr(), u.which, page.y, inner);
        }
        show_shapes(&page);
        window::set_image(u.sheet, canvas);
        msg![transaction, c"commit"; ()];

        let now = &u.record.now;
        let spoken = fmt!(
            c"%s. CPU %.0f°C, GPU %.0f°C, CPU %.0f%%, GPU %.0f%%",
            tab::NAMES[u.which as usize].as_ptr(),
            now.cpu_temp,
            now.gpu_temp,
            (now.cpu_system + now.cpu_user) * 100.0,
            now.gpu * 100.0
        );
        msg![u.view, c"setAccessibilityLabel:", ns(spoken.p()) => Id; ()];
        objc_autoreleasePoolPop(pool);
    }
}

/// Hands each colour's shapes to its layer, creating layers as they are needed.
fn show_shapes(page: &Page) {
    let u = ui();
    for (i, &path) in page.shapes.iter().enumerate() {
        if path.is_null() {
            msg![u.shapes[i], c"setPath:", NIL => Id; ()];
            continue;
        }
        if u.shapes[i].is_null() {
            u.shapes[i] = page::add_layer(c"CAShapeLayer", 1.0 + COLORS as f64 - i as f64);
            let c = page::color(i).with_alpha(1.0);
            msg![u.shapes[i], c"setFillColor:", c => Id; ()];
        }
        msg![u.shapes[i], c"setFrame:", rect(0.0, 0.0, INNER, page.height) => Rect; ()];
        msg![u.shapes[i], c"setPath:", path => Id; ()];
        unsafe { CFRelease(path) };
    }
}
