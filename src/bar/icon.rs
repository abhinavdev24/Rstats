//! The menu bar image: three two-line columns, a battery and a coffee cup.
//!
//! ```text
//! 10K4M   C40%  31°   [78]  cup
//! R49%    G20%  32°         9m
//! ```

use super::Reading;
use crate::caffeine;
use crate::draw::surface::Surface;
use crate::draw::{icons, weight, Align, Canvas, Ink, Line};
use crate::format::{round, short_speed};
use crate::read::battery::Supply;
use crate::{fmt, msg, sys::*};
use core::ptr::addr_of_mut;

// Sizes in points.
pub const HEIGHT: f64 = 22.0;
/// Pixels per point. On other displays the window server scales the picture.
const SCALE: f64 = 2.0;
/// Vertical middle of each text line.
const LINES: [f64; 2] = [5.5, 16.5];
const WHITE: Ink = Ink::Rgb(1.0, 1.0, 1.0);
const BLACK: Ink = Ink::Rgb(0.0, 0.0, 0.0);
/// Space on each side of a column.
const PAD: f64 = 4.0;
const FONT: f64 = 10.0;
/// The battery, and the space left and right of its text.
const BODY_HEIGHT: f64 = 12.0;
const BODY_PAD: f64 = 2.75;
/// The bolt after the text: the size of its box, and the width it takes up.
const BOLT: f64 = 9.0;
const BOLT_WIDTH: f64 = 5.0;
const COLUMNS: usize = 3;
/// Width of the coffee cup, and of the time below it unless that is wider.
const CUP: f64 = 15.0;
const CUP_FONT: f64 = 8.5;

/// The texts on screen, as one comparable value: nothing is redrawn while it stays the same.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    up: (i32, char),
    down: (i32, char),
    ram: i64,
    cpu: i64,
    gpu: i64,
    cpu_temp: i64,
    gpu_temp: i64,
    percent: i32,
    plugged: bool,
    supply: Supply,
    caffeine: bool,
    /// Whole minutes that caffeinate has left, or 0 if it has no end.
    minutes: i64,
}

struct State {
    shown: Option<Shown>,
    /// Width of each column, without padding.
    widths: [f64; COLUMNS],
    /// Redraws left before a column may shrink again.
    hold: [u8; COLUMNS],
    battery: f64,
    /// Width of the cup's column, without padding.
    cup: f64,
    /// Goes up with every visible change.
    version: u32,
}
static mut STATE: State =
    State { shown: None, widths: [0.0; COLUMNS], hold: [0; COLUMNS], battery: 0.0, cup: CUP, version: 0 };

fn state() -> &'static mut State {
    unsafe { &mut *addr_of_mut!(STATE) }
}

/// The part of the icon at a point.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Network,
    Ram,
    Cpu,
    Gpu,
    Battery,
    Cup,
}

fn percent(v: f64) -> i64 {
    round(v * 100.0).clamp(0, 100)
}

/// Takes in a new reading. Returns whether the icon looks different now.
pub fn update(r: &Reading) -> bool {
    let new = Shown {
        up: short_speed(r.up),
        down: short_speed(r.down),
        ram: percent(r.ram),
        cpu: percent(r.cpu),
        gpu: percent(r.gpu),
        cpu_temp: round(r.cpu_temp),
        gpu_temp: round(r.gpu_temp),
        percent: r.percent.clamp(0, 100),
        plugged: r.plugged,
        supply: r.supply,
        caffeine: r.caffeine.0,
        minutes: r.caffeine.1.map_or(0, |s| (s + 59) / 60),
    };
    let s = state();
    if s.shown == Some(new) {
        return false;
    }
    s.shown = Some(new);
    s.version += 1;

    // A column grows at once, but shrinks only after five narrower redraws in a row,
    // so that its neighbours do not jump around.
    for i in 0..COLUMNS {
        let [a, b] = [0, 1].map(|line| text(&new, i, line, WHITE).width);
        let want = a.max(b);
        if want >= s.widths[i] {
            (s.widths[i], s.hold[i]) = (want, 5);
        } else if s.hold[i] > 0 {
            s.hold[i] -= 1;
        } else {
            s.widths[i] = want;
        }
    }
    let text = battery_label(&new, WHITE).width + if new.plugged { BOLT_WIDTH } else { 0.0 };
    // Whole pixels, so that its right side is sharp.
    s.battery = round(text * 2.0) as f64 / 2.0 + 2.0 * BODY_PAD;
    s.cup = time_left(&new, WHITE).map_or(CUP, |t| t.width.max(CUP));

    true
}

/// Accessible description of what is shown.
pub fn spoken() -> Buf {
    let Some(s) = state().shown else { return fmt!(c"Rstats") };
    fmt!(
        c"CPU %d%%, GPU %d%%, memory %d%%, battery %d%%%s",
        s.cpu as i32,
        s.gpu as i32,
        s.ram as i32,
        s.percent,
        if s.caffeine { c", caffeinate on" } else { c"" }.as_ptr()
    )
}

/// The icon for a light or a dark menu bar, as layer contents. Drawn when first asked for after
/// a change, so the look that no menu bar uses costs nothing.
pub fn picture(dark: bool) -> Id {
    struct Look {
        surface: Surface,
        contents: Id,
        version: u32,
    }
    const NEW: Look = Look { surface: Surface::NONE, contents: NIL, version: 0 };
    static mut LOOKS: [Look; 2] = [NEW; 2];
    let version = state().version;
    let look = unsafe { &mut (*addr_of_mut!(LOOKS))[dark as usize] };
    if look.version != version {
        look.version = version;
        // A new surface each time: drawing on the one on screen would flicker, and keeping a
        // second one would take 64 KB. The window server lets go of the old one by itself.
        look.surface = Surface::NONE;
        look.contents = look.surface.draw(width(), HEIGHT, SCALE, true, |c| paint(c, dark));
    }
    look.contents
}

fn columns_width(s: &State) -> f64 {
    s.widths.iter().map(|w| w + 2.0 * PAD).sum()
}

/// What is at (`x`, `y`) in the icon, with `y` down from the top.
pub fn part_at(x: f64, y: f64) -> Part {
    let s = state();
    let top = y < HEIGHT / 2.0;
    let mut right = 0.0;
    for (i, w) in s.widths.iter().enumerate() {
        right += w + 2.0 * PAD;
        if x < right {
            return match (i, top) {
                (0, true) => Part::Network,
                (0, false) => Part::Ram,
                (_, true) => Part::Cpu,
                (_, false) => Part::Gpu,
            };
        }
    }
    if x < cup_left() {
        Part::Battery
    } else {
        Part::Cup
    }
}

/// Left edge of the cup's column.
pub fn cup_left() -> f64 {
    let s = state();
    columns_width(s) + PAD + s.battery + 3.0 + 1.0
}

/// Width of the whole icon, in whole points so that the text stays sharp.
pub fn width() -> f64 {
    (cup_left() + PAD + state().cup + 1.0 + 0.99) as i32 as f64
}

fn font(size: f64, weight: f64) -> Id {
    msg![cls(c"NSFont"), c"monospacedDigitSystemFontOfSize:weight:", size => f64, weight => f64; Id]
}

/// A temperature that could not be read is stored as 0.
fn degrees(t: i64) -> Buf {
    if t > 0 {
        fmt!(c"%d°", t as i32)
    } else {
        fmt!(c"–")
    }
}

fn text(s: &Shown, column: usize, line: usize, ink: Ink) -> Line {
    let t = match (column, line) {
        (0, 0) => fmt!(c"%d%c%d%c", s.up.0, s.up.1 as i32, s.down.0, s.down.1 as i32),
        (0, _) => fmt!(c"R%d%%", s.ram as i32),
        (1, 0) => fmt!(c"C%d%%", s.cpu as i32),
        (1, _) => fmt!(c"G%d%%", s.gpu as i32),
        (_, 0) => degrees(s.cpu_temp),
        (_, _) => degrees(s.gpu_temp),
    };
    Line::new(t.p(), font(FONT, weight::MEDIUM), ink)
}

/// The time below the cup, if caffeinate is on and has an end.
fn time_left(s: &Shown, ink: Ink) -> Option<Line> {
    let text = caffeine::short(s.minutes * 60);
    (s.minutes > 0).then(|| Line::new(text.p(), font(CUP_FONT, weight::SEMIBOLD), ink))
}

fn battery_label(s: &Shown, ink: Ink) -> Line {
    Line::new(fmt!(c"%d", s.percent).p(), font(FONT, weight::MEDIUM), ink)
}

fn paint(c: &Canvas, dark: bool) {
    let ink = if dark { WHITE } else { Ink::Rgb(0.1, 0.1, 0.1) };
    let s = state();
    let Some(shown) = s.shown else { return };
    let mut x = 0.0;
    for (i, w) in s.widths.iter().enumerate() {
        for (line, y) in LINES.iter().enumerate() {
            c.line(&text(&shown, i, line, ink), x + PAD, *y, Align::Left);
        }
        x += w + 2.0 * PAD;
    }

    battery(c, &shown, x + PAD, s.battery, dark);

    let middle = cup_left() + PAD + s.cup / 2.0;
    let cup: &[_] = if shown.caffeine { &icons::CUP_FULL } else { &icons::CUP_EMPTY };
    match time_left(&shown, ink) {
        Some(time) => {
            c.icon(cup, 12.5, middle, 6.5, ink);
            c.line(&time, middle, 17.0, Align::Center);
        }
        None => c.icon(cup, CUP, middle, HEIGHT / 2.0 - 1.0, ink),
    }
}

/// The battery, as macOS draws its own: filled up to the charge, with the text cut out of it.
/// The colours mean the same as in the window (see `supply_color`), in shades that stand out from
/// the menu bar behind the text.
fn battery(c: &Canvas, shown: &Shown, x: f64, width: f64, dark: bool) {
    const RADIUS: f64 = 4.0;
    let (light, deep) = match shown.supply {
        Supply::LowPower => (Ink::Rgb(0.973, 0.847, 0.286), Ink::Rgb(0.95, 0.75, 0.10)),
        Supply::Charger => (Ink::Rgb(0.45, 0.90, 0.55), Ink::Rgb(0.13, 0.62, 0.27)),
        Supply::Battery => (Ink::Rgb(0.50, 0.80, 1.00), Ink::Rgb(0.00, 0.45, 0.92)),
    };
    let (color, rest) = if dark { (light, Ink::Gray(1.0, 0.47)) } else { (deep, Ink::Gray(0.0, 0.35)) };
    let middle = HEIGHT / 2.0;
    let body = rect(x, middle - BODY_HEIGHT / 2.0, width, BODY_HEIGHT);
    // Ends on a whole pixel, for a sharp edge.
    let end = x + (width * shown.percent as f64 / 100.0 * 2.0) as i64 as f64 / 2.0;
    c.fill(body, RADIUS, rest);
    c.cut_out(|| c.fill_until(body, RADIUS, end, WHITE));
    c.fill_until(body, RADIUS, end, color);
    c.fill_side(rect(x + width + 1.0, middle - 2.0, 1.5, 4.0), 1.5, false, rest);

    let text = |ink: fn() -> Ink| {
        let label = battery_label(shown, ink());
        c.line(&label, x + BODY_PAD, middle - 0.5, Align::Left);
        if shown.plugged {
            c.icon(&icons::BOLT, BOLT, x + BODY_PAD + label.width + BOLT_WIDTH / 2.0, middle, ink());
        }
    };
    // Yellow is too light for text that lets a light menu bar through.
    if !dark && shown.supply == Supply::LowPower {
        text(|| BLACK);
    } else {
        c.cut_out(|| text(|| WHITE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clicks_find_their_part() {
        let s = state();
        s.widths = [30.0, 25.0, 15.0]; // columns end at 38, 71 and 94
        s.battery = 20.0; // ends at 118, and its terminal at 121
        for (x, y, want) in [
            (5.0, 3.0, Part::Network),
            (5.0, 15.0, Part::Ram),
            (40.0, 3.0, Part::Cpu),
            (70.0, 20.0, Part::Gpu),
            (75.0, 3.0, Part::Cpu),
            (93.0, 20.0, Part::Gpu),
            (95.0, 3.0, Part::Battery),
            (121.0, 3.0, Part::Battery),
            (123.0, 20.0, Part::Cup),
        ] {
            assert_eq!(part_at(x, y), want, "at {x}, {y}");
        }
    }
}
