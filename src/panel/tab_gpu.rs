//! GPU tab.

use super::charts::Chart;
use super::page::*;
use super::processes::{list, set_list, Icons, PROCESSES};
use super::tab::GPU;
use crate::history::SAMPLES;
use crate::read::gpu::Extras;
use crate::read::procs::GpuTime;
use crate::{fmt, format};

const CHART: f64 = 90.0;
const SMALL_CHART: f64 = 45.0;
pub const HEIGHT: f64 = DASHBOARD + SEPARATOR + CHART + SEPARATOR + SMALL_CHART + PROCESSES;

pub struct Gpu {
    extras: Extras,
    time: GpuTime,
    chart: Chart,
    memory: Chart,
    pub icons: Icons,
}

impl Gpu {
    pub fn open() -> Gpu {
        Gpu {
            extras: Extras::open(),
            time: GpuTime::NEW,
            chart: Chart::new(Color::Blue, false),
            memory: Chart::new(Color::Blue, false),
            icons: Icons::new(),
        }
    }
    pub fn read(&mut self) {
        self.extras.read();
        if let Some(top) = self.time.read() {
            set_list(GPU, top);
        }
    }
    pub fn draw(&mut self, p: &mut Page) {
        let now = &p.record.now;
        p.dashboard(
            now.gpu,
            &[(now.gpu, Color::Blue)],
            [
                (&fmt!(c"%d%%", format::round(self.extras.engine * 100.0) as i32), c"ANE utilization"),
                (&format::memory(now.gpu_mem), c"Memory usage"),
                (&fmt!(c"%.0f", self.extras.fps), c"FPS"),
            ],
        );
        p.separator(c"Usage history", None);
        self.chart.draw(p, p.y, CHART, |s| s.gpu as f64 / 10000.0);
        p.y += CHART;

        p.separator(c"Memory usage history", None);
        let highest = (0..SAMPLES).map(|i| p.record.sample(i).gpu_mem).max().unwrap_or(0).max(1) as f64;
        self.memory.draw(p, p.y, SMALL_CHART, |s| s.gpu_mem as f64 / highest);
        p.y += SMALL_CHART;

        p.processes(list(GPU), &mut self.icons, c"Usage", |v| fmt!(c"%.1f%%", v * 100.0), false);
    }
}
