//! CPU tab.

use super::charts::Chart;
use super::page::*;
use super::processes::{list, set_list, Icons, PROCESSES};
use super::tab::{self, CPU};
use crate::draw::{weight, Align, Tone};
use crate::format;
use crate::read::cpu::{self, Cores, Kind, KINDS};
use crate::read::procs::{parse_top, Top, ROWS};
use crate::read::tool;
use crate::{fmt, sys::*};
use core::ffi::CStr;

const CHART: f64 = 70.0;
const COLUMNS: f64 = 50.0;
const AVERAGE: f64 = 46.0;

pub struct Cpu {
    cores: Cores,
    chart: Chart,
    pub icons: Icons,
    /// The process list being received.
    new: Top,
}

fn style(kind: Kind) -> (&'static CStr, Color) {
    match kind {
        Kind::Efficiency => (c"Efficiency cores:", Color::Teal),
        Kind::Performance => (c"Performance cores:", Color::Indigo),
        Kind::Super => (c"Super cores:", Color::Orange),
    }
}

impl Cpu {
    pub fn open() -> Cpu {
        Cpu {
            cores: Cores::open(),
            chart: Chart::new(Color::Blue, false),
            icons: Icons::new(),
            new: Top::EMPTY,
        }
    }
    pub fn read(&mut self) {
        self.cores.read();
        tool::start(0, &[c"/bin/ps", c"-Aceo", c"pid,pcpu", c"-r"], line, end);
    }
    fn kinds(&self) -> impl Iterator<Item = Kind> + '_ {
        KINDS.into_iter().filter(|k| self.cores.number_of(*k) > 0)
    }
    pub fn height(&self) -> f64 {
        let kinds = self.kinds().count() as f64;
        let frequency = if self.cores.mhz_of_all() > 0.0 { SEPARATOR + (1.0 + kinds) * ROW } else { 0.0 };
        DASHBOARD
            + SEPARATOR
            + CHART
            + COLUMNS
            + SEPARATOR
            + (3.0 + kinds) * ROW
            + frequency
            + SEPARATOR
            + AVERAGE
            + PROCESSES
    }

    pub fn draw(&mut self, p: &mut Page) {
        let now = &p.record.now;
        let (system, user) = (now.cpu_system, now.cpu_user);
        let mhz = self.cores.mhz_of_all();
        let frequency = if mhz > 0.0 { fmt!(c"%.2f GHz", mhz / 1000.0) } else { fmt!(c"–") };
        let temperature = super::header::degrees(now.cpu_temp);
        p.dashboard(
            system + user,
            &[(system, Color::Red), (user, Color::Blue)],
            [
                (&temperature, c"Temperature"),
                (&frequency, c"Frequency"),
                (&format::uptime(cpu::uptime()), c"Uptime"),
            ],
        );

        p.separator(c"Usage history", None);
        self.chart.draw(p, p.y, CHART, |s| s.cpu as f64 / 10000.0);
        p.y += CHART;
        self.columns(p);

        p.separator(c"Details", None);
        let percent = |v: f64| fmt!(c"%d%%", format::round(v * 100.0) as i32);
        p.row(c"System:", &percent(system), Some(Color::Red));
        p.row(c"User:", &percent(user), Some(Color::Blue));
        p.gray_row(c"Idle:", &percent((1.0 - system - user).max(0.0)));
        for kind in self.kinds() {
            let (name, color) = style(kind);
            p.row(name, &percent(self.cores.load_of(kind)), Some(color));
        }

        if mhz > 0.0 {
            p.separator(c"Frequency", None);
            p.row(c"All cores:", &fmt!(c"%.0f MHz", mhz), None);
            for kind in self.kinds() {
                let (name, color) = style(kind);
                p.row(name, &fmt!(c"%.0f MHz", self.cores.mhz[kind as usize]), Some(color));
            }
        }

        p.separator(c"Average load", None);
        let width = (INNER - 12.0) / 3.0;
        for (i, (load, name)) in
            cpu::average_load().iter().zip([c"1 minute", c"5 minutes", c"15 minutes"]).enumerate()
        {
            let x = i as f64 * (width + 6.0);
            p.canvas.fill(rect(x, p.y, width, 42.0), 6.0, Tone::Box.ink());
            let middle = x + width / 2.0;
            let value = fmt!(c"%.2f", *load);
            p.text(value.p(), middle, p.y + 14.0, 12.5, weight::SEMIBOLD, Tone::Text, Align::Center);
            p.text(name.as_ptr(), middle, p.y + 31.0, 10.0, weight::REGULAR, Tone::Dim, Align::Center);
        }
        p.y += AVERAGE;

        p.processes(list(CPU), &mut self.icons, c"Usage", |v| fmt!(c"%.1f%%", v), false);
    }

    /// One column of blocks per core.
    fn columns(&self, p: &mut Page) {
        const BLOCKS: usize = 8;
        let n = self.cores.count.max(1);
        let width = INNER / n as f64;
        for i in 0..self.cores.count {
            let filled = (format::round(self.cores.load[i] as f64 * BLOCKS as f64) as usize).max(1);
            for b in 0..BLOCKS {
                let block = rect(i as f64 * width + 2.0, p.y + 44.0 - b as f64 * 5.0, width - 4.0, 4.0);
                if b < filled {
                    p.fill(block, 1.0, style(self.cores.kinds[i]).1);
                } else {
                    p.canvas.fill(block, 1.0, Tone::Faint.ink());
                }
            }
        }
        p.y += COLUMNS;
    }
}

/// `ps` lists the busiest process first, so the first rows are all we need.
fn line(slot: usize, line: &[u8]) {
    let tab::Tab::Cpu(t) = &mut super::ui().tab else { return };
    if let Some((pid, percent)) = parse_top(line).filter(|p| p.0 != tool::pid(slot)) {
        t.new.add(pid, percent, 0.0);
        if t.new.len == ROWS {
            tool::stop(slot);
            end(slot);
        }
    }
}
fn end(_: usize) {
    if let tab::Tab::Cpu(t) = &mut super::ui().tab {
        set_list(CPU, core::mem::replace(&mut t.new, Top::EMPTY));
        super::redraw();
    }
}
