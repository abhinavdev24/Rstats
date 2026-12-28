//! The "Top processes" list: rows, app icons, and the cross that force quits a process.

use super::page::*;
use super::tab::COUNT;
use super::{input, ui, window};
use crate::draw::{font, icons, weight, Align, Line, Tone};
use crate::read::procs::{Row, Top, ROWS};
use crate::{msg, sys::*};
use core::ffi::CStr;
use core::ptr::addr_of_mut;

/// Height of a list, with its title.
pub const PROCESSES: f64 = SEPARATOR + (ROWS as f64 + 1.0) * ROW;
/// Side of the cross's square, which hides the icon.
const CROSS: f64 = 17.0;
/// Width of the clickable area around the cross.
pub const CROSS_AREA: f64 = 24.0;

// ---- the lists ----

/// The last process list of each tab. This is the only thing kept after leaving one, so that
/// coming back does not start with an empty list.
static mut LISTS: [Top; COUNT] = [Top::EMPTY; COUNT];

pub fn list(tab: u32) -> &'static mut Top {
    unsafe { &mut (*addr_of_mut!(LISTS))[tab as usize] }
}

/// Replaces a tab's process list, looking up the names of new entries. The list holds still while
/// the pointer is on it, so that a click never hits a process that has just moved there.
pub fn set_list(tab: u32, mut top: Top) {
    if super::ui().hover.is_some() {
        return;
    }
    top.name_all(list(tab));
    *list(tab) = top;
}

// ---- drawing ----

impl Page<'_> {
    /// The process list. `show` turns a row's value into text; `second` is for a second column.
    pub fn processes(&mut self, top: &Top, icons: &mut Icons, title: &CStr, show: fn(f64) -> Buf, two: bool) {
        self.separator(c"Top processes", Some(Action::ActivityMonitor));
        let y = self.y + ROW / 2.0;
        self.text(c"Process".as_ptr(), 25.0, y, 11.0, weight::REGULAR, Tone::Dim, Align::Left);
        if two {
            self.fill(rect(INNER - 77.0, y - 5.0, 10.0, 10.0), 3.0, Color::Blue);
            self.fill(rect(INNER - 13.0, y - 5.0, 10.0, 10.0), 3.0, Color::Red);
        } else {
            self.text(title.as_ptr(), INNER - 3.0, y, 11.0, weight::MEDIUM, Tone::Dim, Align::Right);
        }
        self.y += ROW;
        icons.place(self.y, self.height);
        let rows = ROWS - self.hidden_rows;
        input::set_rows(self.y, top.len.min(rows));
        for (i, row) in top.rows[..top.len.min(rows)].iter().enumerate() {
            let y = self.y + (i as f64 + 0.5) * ROW;
            let ended = row.pid == Row::ENDED;
            if ui().hover == Some(i) {
                self.canvas.fill(rect(0.0, y - ROW / 2.0, INNER, ROW), 5.0, Tone::Box.ink());
                if row.can_quit() {
                    self.cross(y);
                }
            }
            if !icons.has(i, row.pid) {
                self.canvas.fill(rect(3.0, y - 6.5, 13.0, 13.0), 3.0, Tone::Rest.ink());
            }
            let (face, ink) = (font(12.5, weight::REGULAR), if ended { Tone::Dim } else { Tone::Text }.ink());
            let space = INNER - 25.0 - if two { 132.0 } else { 74.0 };
            let name = Line::new(row.name.as_ptr(), face, ink).fit(space, face, ink);
            self.canvas.line(&name, 25.0, y, Align::Left);
            let size = if two { 11.0 } else { 12.5 };
            let value = |v: f64, x: f64| {
                self.text(show(v).p(), x, y, size, weight::SEMIBOLD, Tone::Text, Align::Right)
            };
            if ended {
                self.text(c"Ended".as_ptr(), INNER - 3.0, y, 11.0, weight::REGULAR, Tone::Dim, Align::Right);
            } else if two {
                value(row.value, INNER - 67.0);
                value(row.second, INNER - 3.0);
            } else {
                value(row.value, INNER - 3.0);
            }
        }
        self.y += rows as f64 * ROW;
    }

    /// Covers the icon of the row at `y` with a cross.
    fn cross(&self, y: f64) {
        let canvas = window::canvas(CROSS, CROSS, false);
        canvas.fill(rect(0.0, 0.0, CROSS, CROSS), 0.0, Tone::Box.ink());
        canvas.icon(&icons::CROSS, 13.0, CROSS / 2.0, CROSS / 2.0, Tone::Text.ink());
        let layer = add_layer(c"CALayer", 20.0);
        let frame = rect(1.0, self.height - y - CROSS / 2.0, CROSS, CROSS);
        msg![layer, c"setFrame:", frame => Rect; ()];
        window::set_image(layer, canvas);
        ui().cross = layer;
    }
}

/// The icons next to a process list, in one narrow bitmap. Processes that are not apps have none.
pub struct Icons {
    layer: Id,
    shown: [i32; ROWS],
    found: [bool; ROWS],
}
/// Size of an icon in points.
const ICON: f64 = 16.0;
impl Icons {
    pub fn new() -> Icons {
        Icons { layer: add_layer(c"CALayer", 1.0), shown: [-1; ROWS], found: [false; ROWS] }
    }
    fn has(&self, i: usize, pid: i32) -> bool {
        self.found[i] && self.shown[i] == pid
    }
    fn place(&self, y: f64, height: f64) {
        // Rows that are left out would be below the page.
        msg![ui().sheet, c"setMasksToBounds:", true => bool; ()];
        let h = ROWS as f64 * ROW;
        msg![self.layer, c"setFrame:", rect(1.5, height - y - h, ICON, h) => Rect; ()];
    }
    /// Redraws the icons if the list changed. Returns whether it did.
    pub fn update(&mut self, top: &Top) -> bool {
        let mut pids = [-1; ROWS];
        pids.iter_mut().zip(&top.rows[..top.len]).for_each(|(p, r)| *p = r.pid);
        if pids == self.shown {
            return false;
        }
        self.shown = pids;
        let h = ROWS as f64 * ROW;
        let canvas = window::canvas(ICON, h, true);
        for (i, &pid) in pids.iter().enumerate() {
            unsafe {
                let pool = objc_autoreleasePoolPush();
                let app = msg![cls(c"NSRunningApplication"),
                    c"runningApplicationWithProcessIdentifier:", pid => i32; Id];
                let mut r = rect(0.0, 0.0, ICON, ICON);
                let image = msg![msg![app, c"icon"; Id], c"CGImageForProposedRect:context:hints:",
                    &mut r => *mut Rect, NIL => Id, NIL => Id; Id];
                self.found[i] = !image.is_null();
                if self.found[i] {
                    canvas.image_at(image, rect(0.0, (i as f64 + 0.5) * ROW - ICON / 2.0, ICON, ICON));
                }
                objc_autoreleasePoolPop(pool);
            }
        }
        window::set_image(self.layer, canvas);
        true
    }
}
impl Drop for Icons {
    fn drop(&mut self) {
        remove_layer(self.layer);
    }
}
