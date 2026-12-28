//! The top of the window, the same in every tab: temperatures, title and tab bar.

use super::page::{Action, Page, INNER};
use super::{input, tab, ui};
use crate::draw::{weight, Align, Tone};
use crate::{fmt, sys::*};

pub const HEIGHT: f64 = 67.0;

/// A temperature, or a dash if it could not be read.
pub fn degrees(t: f64) -> Buf {
    if t > 0.0 {
        fmt!(c"%.0f°C", t)
    } else {
        fmt!(c"–")
    }
}

/// Temperatures, title and the tab bar: the same in every tab.
pub fn draw(p: &mut Page) {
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
        input::add_hit(rect(r.x, bar.y, r.w, bar.h), Action::Tab(i as u32));
    }
    p.y = HEIGHT;
}
