//! RAM tab.

use super::charts::Chart;
use super::page::*;
use super::processes::{list, set_list, Icons, PROCESSES};
use super::tab::{Tab, RAM};
use crate::draw::Tone;
use crate::format::{memory, round};
use crate::history::clock;
use crate::read::procs::Memory;
use crate::read::tool;
use crate::{fmt, sys::*};

const CHART: f64 = 90.0;
const BAR: f64 = 16.0;
pub const HEIGHT: f64 = DASHBOARD + SEPARATOR + CHART + SEPARATOR + 6.0 * ROW + BAR + PROCESSES;
/// Seconds between runs of `top`, which takes 0.6 seconds of CPU time.
const TOP_INTERVAL: f64 = 10.0;

pub struct Ram {
    processes: Memory,
    top_at: f64,
    chart: Chart,
    pub icons: Icons,
}

impl Ram {
    pub fn open() -> Ram {
        Ram {
            processes: Memory::NEW,
            top_at: 0.0,
            chart: Chart::new(Color::Blue, false),
            icons: Icons::new(),
        }
    }
    pub fn read(&mut self) {
        if clock() - self.top_at > TOP_INTERVAL {
            self.top_at = clock();
            self.processes.start();
            let command = [c"/usr/bin/top", c"-l", c"1", c"-o", c"mem", c"-n", c"40", c"-stats", c"pid,mem"];
            tool::start(0, &command, line, |_| end());
        } else {
            self.list();
        }
    }
    fn list(&self) {
        set_list(RAM, self.processes.read());
    }

    pub fn draw(&mut self, p: &mut Page) {
        let r = &p.record.now.ram;
        let share = |v: f64| v / r.total.max(1.0);
        let parts = [(r.app, Color::Blue), (r.wired, Color::Orange), (r.compressed, Color::Pink)];
        p.dashboard(
            share(r.used),
            &parts.map(|(v, c)| (share(v), c)),
            [
                (&memory(r.used), c"Usage"),
                (&fmt!(c"%d%%", round(r.pressure) as i32), c"Memory pressure"),
                (&memory(r.swap), c"Swap"),
            ],
        );
        p.separator(c"Usage history", None);
        self.chart.draw(p, p.y, CHART, |s| s.ram as f64 / 10000.0);
        p.y += CHART;

        p.separator(c"Details", None);
        p.row(c"Used:", &memory(r.used), None);
        p.canvas.fill(rect(0.0, p.y + 2.0, INNER, 10.0), 3.0, Tone::Rest.ink());
        let mut x = 0.0;
        for (v, color) in parts {
            let w = share(v) * INNER;
            p.fill(rect(x, p.y + 2.0, w, 10.0), if x == 0.0 { 3.0 } else { 0.0 }, color);
            x += w;
        }
        p.y += BAR;
        p.row(c"App:", &memory(r.app), Some(Color::Blue));
        p.row(c"Wired:", &memory(r.wired), Some(Color::Orange));
        p.row(c"Compressed:", &memory(r.compressed), Some(Color::Pink));
        p.gray_row(c"Free:", &memory(r.total - r.used));
        let level = match r.level {
            4 => fmt!(c"Critical"),
            2 => fmt!(c"Warning"),
            _ => fmt!(c"Normal"),
        };
        p.row(c"Memory pressure:", &level, None);

        p.processes(list(RAM), &mut self.icons, c"Usage", memory_short, false);
    }
}

/// Without decimals below 1 GB, as in Stats.
fn memory_short(bytes: f64) -> Buf {
    if bytes < 1000.0 * 1048576.0 {
        fmt!(c"%.0f MB", bytes / 1048576.0)
    } else {
        memory(bytes)
    }
}

fn line(_: usize, line: &[u8]) {
    if let Tab::Ram(t) = &mut super::ui().tab {
        t.processes.line(line);
    }
}
fn end() {
    if let Tab::Ram(t) = &mut super::ui().tab {
        t.list();
        super::redraw();
    }
}
