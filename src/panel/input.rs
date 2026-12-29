//! Clicks and the pointer: what is where, what a click does, and when the window closes.

use super::page::{self, Action};
use super::processes::{list, CROSS_AREA};
use super::tab::Tab;
use super::window::PAD;
use super::{leave, open_tab, redraw, ui, BATTERY, CPU, NETWORK, RAM};
use crate::{history, msg, sys::*};
use core::ffi::c_void;
use core::ptr::addr_of_mut;

// ---- what is where, filled in while drawing ----

/// Makes an area clickable. `r` is in page coordinates.
pub fn add_hit(r: Rect, action: Action) {
    let u = ui();
    if u.hit_count < u.hits.len() {
        u.hits[u.hit_count] = (rect(r.x + PAD, r.y + PAD, r.w, r.h), action);
        u.hit_count += 1;
    }
}

/// Remembers where the process rows are. `top` is in page coordinates.
pub fn set_rows(top: f64, count: usize) {
    ui().rows = (top + PAD, count);
}

// ---- leaving ----

/// Watches for clicks in other apps, and for the user switching app or space.
pub fn close_when_user_leaves() {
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

extern "C" fn clicked_away(_: *const Block, _: Id) {
    let p = msg![cls(c"NSEvent"), c"mouseLocation"; Point];
    let icon = ui().icon;
    let on_icon = p.x >= icon.x && p.x <= icon.x + icon.w && p.y >= icon.y && p.y <= icon.y + icon.h + 1.0;
    // The menu bar process handles clicks on its own icon.
    if !on_icon {
        leave();
    }
}

pub extern "C" fn switched_away(_: Id, _: Sel, notification: Id) {
    let info = msg![notification, c"userInfo"; Id];
    let app = msg![info, c"objectForKey:", unsafe { NSWorkspaceApplicationKey } => Id; Id];
    // A space change carries no app, so its pid reads as 0.
    let pid = msg![app, c"processIdentifier"; i32];
    // macOS may also announce this process itself starting up.
    if pid != unsafe { getpid() } {
        leave();
    }
}

// ---- the pointer ----

/// Asks for pointer movements over the window, which never becomes the active one.
pub fn watch_pointer() {
    const ENTER_AND_EXIT: usize = 1 << 0;
    const MOVES: usize = 1 << 1;
    const ALWAYS: usize = 1 << 7;
    const WHOLE_VIEW: usize = 1 << 9;
    let view = ui().view;
    let area = msg![msg![cls(c"NSTrackingArea"), c"alloc"; Id], c"initWithRect:options:owner:userInfo:",
        rect(0.0, 0.0, 0.0, 0.0) => Rect, ENTER_AND_EXIT | MOVES | ALWAYS | WHOLE_VIEW => usize,
        view => Id, NIL => Id; Id];
    msg![view, c"addTrackingArea:", area => Id; ()];
    msg![area, c"release"; ()];
}

/// Where an event happened, from the window's top left.
fn place(event: Id) -> (f64, f64) {
    let p = msg![event, c"locationInWindow"; Point];
    (p.x, ui().height - p.y)
}

/// The process row at a height in the window.
fn row_at(y: f64) -> Option<usize> {
    let (top, count) = ui().rows;
    let row = (y - top) / page::ROW;
    (row >= 0.0 && row < count as f64).then_some(row as usize)
}

fn set_hover(row: Option<usize>) {
    if ui().hover != row {
        ui().hover = row;
        redraw();
    }
}
pub extern "C" fn pointed(_: Id, _: Sel, event: Id) {
    set_hover(row_at(place(event).1));
}
pub extern "C" fn pointer_left(_: Id, _: Sel, _: Id) {
    set_hover(None);
}

// ---- clicks ----

/// Opens Activity Monitor on the page that matches the tab.
pub fn open_activity_monitor() {
    // It has no page for the GPU, so that one opens on the page used last.
    let page = match ui().which {
        CPU => Some(0),
        RAM => Some(1),
        BATTERY => Some(2),
        NETWORK => Some(4),
        _ => None,
    };
    let id = ns(c"com.apple.ActivityMonitor".as_ptr());
    if let Some(page) = page {
        let settings = msg![msg![cls(c"NSUserDefaults"), c"alloc"; Id], c"initWithSuiteName:", id => Id; Id];
        msg![settings, c"setInteger:forKey:", page => isize, ns(c"SelectedTab".as_ptr()) => Id; ()];
        msg![settings, c"synchronize"; bool];
        msg![settings, c"release"; ()];
    }
    let workspace = shared(c"NSWorkspace", c"sharedWorkspace");
    let app = msg![workspace, c"URLForApplicationWithBundleIdentifier:", id => Id; Id];
    if !app.is_null() && msg![workspace, c"openURL:", app => Id; bool] {
        leave();
    }
}

/// Opens the page of System Settings where Low Power Mode is changed. Rstats only shows it:
/// macOS lets nobody but an administrator change it.
fn open_battery_settings() {
    let page = ns(c"x-apple.systempreferences:com.apple.Battery-Settings.extension".as_ptr());
    let url = msg![cls(c"NSURL"), c"URLWithString:", page => Id; Id];
    if msg![shared(c"NSWorkspace", c"sharedWorkspace"), c"openURL:", url => Id; bool] {
        leave();
    }
}

/// Does what the place under the pointer stands for.
pub extern "C" fn clicked(_: Id, _: Sel, event: Id) {
    let u = ui();
    let (x, y) = place(event);
    // Only a row that already shows its cross reacts.
    if let Some(row) = row_at(y) {
        if u.hover == Some(row) && !u.cross.is_null() && x < PAD + CROSS_AREA {
            list(u.which).rows[row].force_quit();
            redraw();
        }
        return;
    }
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
        Action::ActivityMonitor => open_activity_monitor(),
        Action::BatterySettings => open_battery_settings(),
        Action::RefreshAddress => {
            if let Tab::Net(t) = &mut u.tab {
                t.look_up();
            }
        }
    }
}
