//! The parts that tabs are built from: section titles, rows and rings. See also `charts` and
//! `processes`.
//!
//! Text and grays go into one bitmap at a byte per pixel. Everything in colour is a vector shape,
//! one layer per colour, which needs no bitmap at all. Coordinates are points from the top left.

use super::ui;
use crate::draw::{font, icons, weight, Align, Canvas, Line, Tone};
use crate::history::Record;
use crate::{fmt, msg, sys::*};
use core::ffi::{c_char, CStr};
use core::ptr::null;

/// Width of the content.
pub const INNER: f64 = 304.0;

// Heights of the parts.
pub const SEPARATOR: f64 = 30.0;
pub const ROW: f64 = 22.0;
pub const DASHBOARD: f64 = 120.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Color {
    Blue,
    Red,
    Orange,
    Pink,
    Green,
    Yellow,
    Teal,
    Indigo,
}
pub const COLORS: usize = 8;
const NAMES: [&CStr; COLORS] = [
    c"systemBlueColor",
    c"systemRedColor",
    c"systemOrangeColor",
    c"systemPinkColor",
    c"systemGreenColor",
    c"systemYellowColor",
    c"systemTealColor",
    c"systemIndigoColor",
];
impl Color {
    pub fn with_alpha(self, alpha: f64) -> Id {
        let c = shared(c"NSColor", NAMES[self as usize]);
        msg![msg![c, c"colorWithAlphaComponent:", alpha => f64; Id], c"CGColor"; Id]
    }
}

/// The colour whose shapes are at `i` in `Page::shapes`.
pub fn color(i: usize) -> Color {
    use Color::*;
    [Blue, Red, Orange, Pink, Green, Yellow, Teal, Indigo][i]
}

/// What a click does.
#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Tab(u32),
    ResetTotals,
    RefreshAddress,
    ActivityMonitor,
}

/// One pass of drawing.
pub struct Page<'a> {
    pub canvas: &'a Canvas,
    pub record: &'a Record,
    /// Top of the next part.
    pub y: f64,
    pub height: f64,
    /// Processes to leave out, so that the window fits on a small screen.
    pub hidden_rows: usize,
    /// Shapes of each colour, created when first used.
    pub shapes: [Id; COLORS],
}

impl Page<'_> {
    // ---- text ----

    #[allow(clippy::too_many_arguments)]
    pub fn text(&self, s: *const c_char, x: f64, y: f64, size: f64, w: f64, tone: Tone, align: Align) {
        self.canvas.text(s, x, y, font(size, w), tone.ink(), align)
    }
    /// Text in colour, starting at `x`. Returns where it ends.
    pub fn colored(&mut self, s: *const c_char, x: f64, y: f64, size: f64, w: f64, c: Color) -> f64 {
        let line = Line::new(s, font(size, w), Tone::Text.ink());
        line.outline(self.shape(c), x, self.height - y);
        x + line.width
    }

    // ---- shapes in colour ----

    /// The path that collects everything in one colour. Its y runs up from the bottom.
    pub fn shape(&mut self, c: Color) -> Id {
        let p = &mut self.shapes[c as usize];
        if p.is_null() {
            *p = unsafe { CGPathCreateMutable() };
        }
        *p
    }
    pub fn fill(&mut self, r: Rect, radius: f64, c: Color) {
        let limit = r.w.min(r.h) / 2.0; // CoreGraphics aborts on larger radii
        if limit <= 0.0 {
            return;
        }
        let (radius, r) = (radius.min(limit), rect(r.x, self.height - r.y - r.h, r.w, r.h));
        unsafe { CGPathAddRoundedRect(self.shape(c), null(), r, radius, radius) }
    }

    // ---- parts of a page ----

    /// A titled line between sections, with an optional button at its right end.
    pub fn separator(&mut self, title: &CStr, button: Option<Action>) {
        let y = self.y + SEPARATOR / 2.0;
        let line = Line::new(title.as_ptr(), font(11.5, weight::REGULAR), Tone::Dim.ink());
        let side = (INNER - line.width) / 2.0 - 10.0;
        let end = if button.is_some() { side - 24.0 } else { side };
        self.canvas.fill(rect(0.0, y, side, 1.0), 0.0, Tone::Faint.ink());
        self.canvas.fill(rect(INNER - side, y, end, 1.0), 0.0, Tone::Faint.ink());
        self.canvas.line(&line, INNER / 2.0, y, Align::Center);
        if let Some(action) = button {
            let icon: &[icons::Op] =
                if action == Action::ActivityMonitor { &icons::BARS } else { &icons::AGAIN };
            self.canvas.icon(icon, 13.0, INNER - 8.0, y, Tone::Dim.ink());
            super::input::add_hit(rect(INNER - 22.0, y - 12.0, 22.0, 24.0), action);
        }
        self.y += SEPARATOR;
    }

    pub fn row(&mut self, label: &CStr, value: &Buf, color: Option<Color>) {
        self.any_row(label, value.p(), 12.5, color, None)
    }
    /// A row whose swatch is gray instead of coloured.
    pub fn gray_row(&mut self, label: &CStr, value: &Buf) {
        self.any_row(label, value.p(), 12.5, None, Some(Tone::Rest))
    }
    pub fn any_row(
        &mut self,
        label: &CStr,
        value: *const c_char,
        size: f64,
        c: Option<Color>,
        gray: Option<Tone>,
    ) {
        let y = self.y + ROW / 2.0;
        let swatch = rect(3.0, y - 5.0, 10.0, 10.0);
        if let Some(c) = c {
            self.fill(swatch, 3.0, c);
        } else if let Some(tone) = gray {
            self.canvas.fill(swatch, 3.0, tone.ink());
        }
        let x = if c.is_some() || gray.is_some() { 21.0 } else { 3.0 };
        self.text(label.as_ptr(), x, y, 12.5, weight::REGULAR, Tone::Text, Align::Left);
        self.text(value, INNER - 3.0, y, size, weight::SEMIBOLD, Tone::Text, Align::Right);
        self.y += ROW;
    }

    /// The top of a tab: a ring made of coloured parts, and three facts next to it.
    pub fn dashboard(&mut self, share: f64, parts: &[(f64, Color)], facts: [(&Buf, &CStr); 3]) {
        const RADIUS: f64 = 47.0;
        const WIDTH: f64 = 10.0;
        const TURN: f64 = core::f64::consts::TAU;
        let (x, y) = (78.0, self.y + DASHBOARD / 2.0);
        let r = RADIUS;
        self.canvas.outline(rect(x - r, y - r, 2.0 * r, 2.0 * r), r, WIDTH, Tone::Rest.ink());
        let mut from = 0.0;
        for &(part, color) in parts {
            if part > 0.004 {
                let angle = |v: f64| TURN / 4.0 - v * TURN;
                unsafe {
                    let arc = CGPathCreateMutable();
                    let end = angle((from + part).min(1.0));
                    CGPathAddArc(arc, null(), x, self.height - y, r, angle(from), end, true);
                    let thick = CGPathCreateCopyByStrokingPath(arc, null(), WIDTH, 1, 1, 10.0);
                    CGPathAddPath(self.shape(color), null(), thick);
                    CFRelease(thick);
                    CFRelease(arc);
                }
            }
            from += part;
        }
        let share = fmt!(c"%d%%", crate::format::round(share * 100.0) as i32);
        self.text(share.p(), x, y, 18.0, weight::SEMIBOLD, Tone::Text, Align::Center);
        self.facts(facts);
        self.y += DASHBOARD;
    }

    /// Three values with their names below, on the right of a dashboard.
    pub fn facts(&self, facts: [(&Buf, &CStr); 3]) {
        for (i, (value, name)) in facts.iter().enumerate() {
            let y = self.y + 20.0 + i as f64 * 38.0;
            self.text(value.p(), 178.0, y, 12.5, weight::SEMIBOLD, Tone::Text, Align::Left);
            self.text(name.as_ptr(), 178.0, y + 15.0, 10.0, weight::REGULAR, Tone::Dim, Align::Left);
        }
    }
}

// ---- layers owned by a tab ----

/// Adds a layer to the page. It is removed again by its owner.
pub fn add_layer(class: &CStr, z: f64) -> Id {
    let layer = shared(class, c"layer");
    msg![layer, c"setZPosition:", z => f64; ()];
    msg![ui().sheet, c"addSublayer:", layer => Id; ()];
    layer
}
pub fn remove_layer(layer: Id) {
    msg![layer, c"removeFromSuperlayer"; ()];
}
