//! Battery tab.

use super::page::*;
use super::ribbons::{self, Ribbon};
use super::tab::{list, set_list, Tab, BATTERY};
use crate::draw::{weight, Align, Tone};
use crate::flow::{self, State};
use crate::format::{hours, round};
use crate::history::{clock, BARS, CHARGING, ON_BATTERY};
use crate::read::battery::{self as reader, Snapshot};
use crate::read::procs::{parse_top, Top};
use crate::read::smc::Smc;
use crate::read::tool;
use crate::{fmt, sys::*};
use core::ffi::{c_void, CStr};

const CAPTION: f64 = 20.0;
const CHART: f64 = 80.0;
const CAPACITY: f64 = 44.0;
/// Seconds between runs of `top`, which takes 0.7 seconds of CPU time.
const TOP_INTERVAL: f64 = 10.0;

pub struct Battery {
    battery: Option<reader::Battery>,
    smc: Option<Smc>,
    shown: Option<Snapshot>,
    ribbons: [Ribbon; 2],
    pub icons: Icons,
    top_at: f64,
    new: Top,
    /// `top` prints twice; only the second list compares two moments.
    headers: u32,
}

impl Battery {
    pub fn open() -> Battery {
        static mut WATCHING: bool = false;
        unsafe {
            if !WATCHING {
                WATCHING = true;
                reader::on_change(power_changed);
            }
        }
        Battery {
            battery: reader::Battery::open(),
            smc: Smc::open(),
            shown: None,
            ribbons: [Ribbon::new(), Ribbon::new()],
            icons: Icons::new(),
            top_at: 0.0,
            new: Top::EMPTY,
            headers: 0,
        }
    }

    pub fn read(&mut self) {
        self.read_battery();
        if clock() - self.top_at > TOP_INTERVAL {
            self.top_at = clock();
            (self.new, self.headers) = (Top::EMPTY, 0);
            let command =
                [c"/usr/bin/top", c"-l", c"2", c"-o", c"power", c"-n", c"14", c"-stats", c"pid,power"];
            tool::start(0, &command, line, |_| end());
        }
    }
    fn read_battery(&mut self) {
        let s = self.battery.as_ref().and_then(|b| b.snapshot(self.smc.as_ref()));
        self.shown = s.map(super::debug::demo);
    }

    pub fn height(&self) -> f64 {
        let Some(s) = &self.shown else { return flow::HEIGHT + CAPTION + PROCESSES };
        let adapter = if s.status.external { SEPARATOR + 3.0 * ROW } else { 0.0 };
        flow::HEIGHT
            + CAPTION
            + 3.0 * SEPARATOR
            + CHART
            + 2.0 * ROW
            + CAPACITY
            + 6.0 * ROW
            + adapter
            + PROCESSES
    }

    pub fn draw(&mut self, p: &mut Page) {
        if let Some(s) = self.shown {
            self.draw_battery(p, &s);
        } else {
            let y = p.y + flow::HEIGHT / 2.0;
            p.text(c"No battery".as_ptr(), INNER / 2.0, y, 13.0, weight::REGULAR, Tone::Dim, Align::Center);
            self.ribbons.iter().for_each(|r| r.hide());
            p.y += flow::HEIGHT + CAPTION;
        }
        p.processes(list(BATTERY), &mut self.icons, c"Energy", |v| fmt!(c"%.1f", v), false);
    }

    fn draw_battery(&mut self, p: &mut Page, s: &Snapshot) {
        let on = s.status;
        let graph = flow::derive(on.external, on.charging, s.adapter_w, s.battery_w, s.load_w);
        ribbons::draw(p, &self.ribbons, &graph, s.pending());
        p.y += flow::HEIGHT;
        let caption = fmt!(c"%d%% · %s", on.percent, state_name(graph.state).as_ptr());
        p.text(caption.p(), INNER / 2.0, p.y + 9.0, 12.0, weight::MEDIUM, Tone::Text, Align::Center);
        p.y += CAPTION;

        self.bars(p);

        p.separator(c"Details", None);
        let source = if on.external { fmt!(c"AC Power") } else { fmt!(c"Battery Power") };
        p.row(c"Source:", &source, None);
        let (label, minutes) =
            if on.charging { (c"Time to charge:", s.to_full) } else { (c"Time to discharge:", s.to_empty) };
        let time = match minutes {
            Some(m) if on.charging || !on.external || graph.state == State::Assisting => hours(m),
            _ => fmt!(c"–"),
        };
        p.row(label, &time, None);

        p.separator(c"Battery", None);
        self.capacity(p, s);
        p.row(c"Health:", &fmt!(c"%d%%", round(s.health() * 100.0) as i32), None);
        p.row(c"Cycles:", &fmt!(c"%d", s.cycles as i32), None);
        p.row(c"Temperature:", &s.temperature.map_or(fmt!(c"–"), |t| fmt!(c"%.0f°C", t)), None);
        p.row(c"Power:", &fmt!(c"%.1f W", s.battery_w), None);
        p.row(c"Current:", &fmt!(c"%.0f mA", s.battery_a * 1000.0), None);
        p.row(c"Voltage:", &fmt!(c"%.2f V", s.battery_v), None);

        if on.external {
            p.separator(c"Power adapter", None);
            let known = |v: f64, text: Buf| if v > 0.0 { text } else { fmt!(c"–") };
            p.row(c"Rating:", &known(s.rated_w, fmt!(c"%.0f W", s.rated_w)), None);
            p.row(c"Voltage:", &known(s.charger_v, fmt!(c"%.1f V", s.charger_v)), None);
            p.row(c"Current:", &known(s.charger_v, fmt!(c"%.2f A", s.charger_a)), None);
        }
    }

    /// The charge over the last 12 hours, coloured by state.
    fn bars(&self, p: &mut Page) {
        p.separator(c"Usage history", None);
        let (h, step) = (CHART - 2.0, INNER / BARS as f64);
        for (i, bar) in p.record.bars.into_iter().enumerate() {
            let x = i as f64 * step + 0.5;
            p.canvas.fill(rect(x, p.y, 3.6, h), 1.5, Tone::Faint.ink());
            let level = (bar & 0xFF).saturating_sub(1) as f64 / 100.0;
            if level > 0.0 {
                let color = match bar >> 8 {
                    ON_BATTERY => Color::Yellow,
                    CHARGING => Color::Green,
                    _ => Color::Blue,
                };
                p.fill(rect(x, p.y + h * (1.0 - level), 3.6, h * level), 1.5, color);
            }
        }
        p.y += CHART;
    }

    fn capacity(&self, p: &mut Page, s: &Snapshot) {
        for (x, align, label, mah) in [
            (3.0, Align::Left, c"Max capacity", s.max_mah),
            (INNER - 3.0, Align::Right, c"Designed capacity", s.design_mah),
        ] {
            let value = fmt!(c"%d mAh", mah as i32);
            p.text(label.as_ptr(), x, p.y + 7.0, 10.0, weight::REGULAR, Tone::Dim, align);
            p.text(value.p(), x, p.y + 22.0, 12.5, weight::SEMIBOLD, Tone::Text, align);
        }
        p.canvas.fill(rect(0.0, p.y + 34.0, INNER, 5.0), 2.5, Tone::Rest.ink());
        p.fill(rect(0.0, p.y + 34.0, INNER * s.health(), 5.0), 2.5, Color::Green);
        p.y += CAPACITY;
    }
}

pub fn state_name(s: State) -> &'static CStr {
    match s {
        State::Charging => c"Charging",
        State::Assisting => c"Battery assisting",
        State::AdapterOnly => c"On adapter",
        State::Discharging => c"On battery",
    }
}

/// Shows a plug or unplug at once.
extern "C" fn power_changed(_: *mut c_void) {
    if let Tab::Battery(t) = &mut super::ui().tab {
        t.read_battery();
        super::redraw();
    }
}

fn line(slot: usize, line: &[u8]) {
    let Tab::Battery(t) = &mut super::ui().tab else { return };
    if line.starts_with(b"PID") {
        t.headers += 1;
    } else if t.headers == 2 {
        if let Some((pid, energy)) = parse_top(line).filter(|p| p.0 != tool::pid(slot)) {
            t.new.add(pid, energy, 0.0);
        }
    }
}
fn end() {
    if let Tab::Battery(t) = &mut super::ui().tab {
        if t.new.len > 0 {
            set_list(BATTERY, t.new);
            super::redraw();
        }
    }
}
