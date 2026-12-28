//! The short-lived process: the window, or the right-click menu. Exits as soon as it closes.
//!
//! Only the tab on screen is loaded. This file holds the window's state, events and the
//! switching between tabs.

mod debug;
mod menu;
mod page;
mod ribbons;
mod tab;
mod tab_battery;
mod tab_cpu;
mod tab_gpu;
mod tab_net;
mod tab_ram;
mod window;

use crate::draw::{set_dark, weight, Align, Tone};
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

/// Height of the temperatures, title and tab bar.
const HEADER: f64 = 67.0;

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
    height: 0.0,
    scale: 2.0,
};

/// Everything here runs on the main thread, and callers use one field at a time.
fn ui() -> &'static mut Ui {
    unsafe { &mut *addr_of_mut!(UI) }
}

// ---- starting up ----

/// Shows the right-click menu, then returns.
pub fn run_menu(icon: Rect) {
    menu::show(icon);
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
    debug::opened();
    close_when_user_leaves();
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
            (c"mouseDown:", clicked as *const c_void, c"v@:@"),
            (c"acceptsFirstMouse:", yes as *const c_void, c"B@:@"),
            (c"tick:", tick as *const c_void, c"v@:@"),
            (c"soon:", tick as *const c_void, c"v@:@"),
            (c"trim:", trim as *const c_void, c"v@:@"),
            (c"left:", switched_away as *const c_void, c"v@:@"),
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

/// Watches for clicks in other apps, and for the user switching app or space.
fn close_when_user_leaves() {
    const LEFT_DOWN: u64 = 1 << 1;
    const RIGHT_DOWN: u64 = 1 << 3;
    const OTHER_DOWN: u64 = 1 << 25;
    // AppKit keeps a pointer to the block, so it must be static.
    static mut CLICKED: Option<Block> = None;
    let block: *const Block =
        unsafe { (*addr_of_mut!(CLICKED)).insert(Block::new(clicked_away as *const c_void)) };
    msg![cls(c"NSEvent"), c"addGlobalMonitorForEventsMatchingMask:handler:",
        LEFT_DOWN | RIGHT_DOWN | OTHER_DOWN => u64, block => *const Block; Id];

    let center = msg![shared(c"NSWorkspace", c"sharedWorkspace"), c"notificationCenter"; Id];
    for name in unsafe {
        [NSWorkspaceDidActivateApplicationNotification, NSWorkspaceActiveSpaceDidChangeNotification]
    } {
        msg![center, c"addObserver:selector:name:object:",
            ui().view => Id, sel(c"left:") => Sel, name => Id, NIL => Id; ()];
    }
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

extern "C" fn clicked_away(_: *const Block, _: Id) {
    let p = msg![cls(c"NSEvent"), c"mouseLocation"; Point];
    let icon = ui().icon;
    let on_icon = p.x >= icon.x && p.x <= icon.x + icon.w && p.y >= icon.y && p.y <= icon.y + icon.h + 1.0;
    // The menu bar process handles clicks on its own icon.
    if !on_icon {
        leave();
    }
}

extern "C" fn switched_away(_: Id, _: Sel, notification: Id) {
    let info = msg![notification, c"userInfo"; Id];
    let app = msg![info, c"objectForKey:", unsafe { NSWorkspaceApplicationKey } => Id; Id];
    // A space change carries no app, so its pid reads as 0.
    let pid = msg![app, c"processIdentifier"; i32];
    // macOS may also announce this process itself starting up.
    if pid != unsafe { getpid() } {
        leave();
    }
}

extern "C" fn clicked(_: Id, _: Sel, event: Id) {
    let p = msg![event, c"locationInWindow"; Point];
    let u = ui();
    let (x, y) = (p.x, u.height - p.y);
    let inside = |r: &Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    let Some((_, action)) = u.hits[..u.hit_count].iter().find(|(r, _)| inside(r)) else { return };
    match *action {
        Action::Tab(t) if t == u.which => {}
        Action::Tab(t) => open_tab(t),
        Action::ResetTotals => {
            history::reset_totals();
            (u.record.now.total_up, u.record.now.total_down) = (0.0, 0.0);
            redraw();
        }
        Action::RefreshAddress => {
            if let Tab::Net(t) = &mut u.tab {
                t.look_up();
            }
        }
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

/// Makes an area clickable. `r` is in page coordinates.
pub fn add_hit(r: Rect, action: Action) {
    let u = ui();
    if u.hit_count < u.hits.len() {
        u.hits[u.hit_count] = (rect(r.x + PAD, r.y + PAD, r.w, r.h), action);
        u.hit_count += 1;
    }
}

/// A temperature, or a dash if it could not be read.
fn degrees(t: f64) -> Buf {
    if t > 0.0 {
        fmt!(c"%.0f°C", t)
    } else {
        fmt!(c"–")
    }
}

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
            icons.update(tab::list(u.which));
        }
        let full = HEADER + u.tab.height();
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
        draw_header(&mut page);
        u.tab.draw(&mut page);
        #[cfg(debug_assertions)]
        if (page.y - inner).abs_diff() > 0.01 {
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

trait AbsDiff {
    fn abs_diff(self) -> f64;
}
impl AbsDiff for f64 {
    fn abs_diff(self) -> f64 {
        if self < 0.0 {
            -self
        } else {
            self
        }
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

/// Temperatures, title and the tab bar: the same in every tab.
fn draw_header(p: &mut Page) {
    let u = ui();
    let y = 13.0;
    p.text(
        tab::NAMES[u.which as usize].as_ptr(),
        INNER / 2.0,
        y,
        15.0,
        weight::SEMIBOLD,
        Tone::Text,
        Align::Center,
    );
    let now = &p.record.now;
    let value = |t: f64| if t > 0.0 { fmt!(c"%.0f°", t) } else { fmt!(c"–") };
    p.text(c"CPU".as_ptr(), 4.0, y, 11.0, weight::REGULAR, Tone::Dim, Align::Left);
    p.text(value(now.cpu_temp).p(), 31.0, y, 11.0, weight::SEMIBOLD, Tone::Text, Align::Left);
    p.text(value(now.gpu_temp).p(), INNER - 4.0, y, 11.0, weight::SEMIBOLD, Tone::Text, Align::Right);
    p.text(c"GPU".as_ptr(), INNER - 26.0, y, 11.0, weight::REGULAR, Tone::Dim, Align::Right);

    let bar = rect(0.0, 31.0, INNER, 26.0);
    p.canvas.fill(bar, 7.0, Tone::Faint.ink());
    let width = (INNER - 4.0) / tab::COUNT as f64;
    for (i, name) in tab::NAMES.iter().enumerate() {
        let r = rect(2.0 + i as f64 * width, bar.y + 2.0, width, bar.h - 4.0);
        let selected = i as u32 == u.which;
        if selected {
            p.canvas.fill(r, 5.0, Tone::Background.ink());
        }
        let w = if selected { weight::SEMIBOLD } else { weight::REGULAR };
        p.text(name.as_ptr(), r.x + r.w / 2.0, r.y + r.h / 2.0, 11.5, w, Tone::Text, Align::Center);
        add_hit(rect(r.x, bar.y, r.w, bar.h), Action::Tab(i as u32));
    }
    p.y = HEADER;
}
