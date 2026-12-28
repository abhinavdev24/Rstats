//! GPU load and memory, and, for the GPU tab only, Neural Engine load and frames per second.

use super::cf::{cfstr, get, string, Entry, BLANK};
use super::ioreport::Report;
use crate::history::clock;
use crate::sys::*;

/// Load of the GPU as a share, and the memory it uses in bytes.
pub struct Gpu(Option<Entry>);
impl Gpu {
    pub fn open() -> Gpu {
        Gpu(Entry::service(c"IOAccelerator"))
    }
    pub fn read(&self) -> Option<(f64, f64)> {
        let stats = self.0.as_ref()?.prop(c"PerformanceStatistics");
        let load = get(&stats, c"Device Utilization %")? / 100.0;
        Some((load.min(1.0), get(&stats, c"In use system memory").unwrap_or(0.0)))
    }
}

/// What only the GPU tab shows.
pub struct Extras {
    energy: Option<Report>,
    /// Built-in display, then external ones.
    displays: [Option<Report>; 3],
    max_watts: f64,
    at: f64,
    /// Load of the Neural Engine as a share. An estimate: Apple does not publish its limit.
    pub engine: f64,
    pub fps: f64,
}
impl Extras {
    pub fn open() -> Extras {
        let swaps = |group| Report::open(group, Some(c"swap"));
        Extras {
            energy: Report::open(c"Energy Model", None),
            displays: [swaps(c"DCP"), swaps(c"DCPEXT0"), swaps(c"DCPEXT1")],
            // The values Stats uses for the base chips.
            max_watts: match super::chip_generation() {
                1 => 2.0,
                2 => 2.5,
                3 => 3.0,
                4 => 6.0,
                6.. => 16.0,
                _ => 8.0,
            },
            at: clock(),
            engine: 0.0,
            fps: 0.0,
        }
    }

    pub fn read(&mut self) {
        let now = clock();
        let seconds = now - self.at;
        if seconds < 0.2 {
            return;
        }
        self.at = now;
        let mut joules = 0.0;
        if let Some(energy) = &mut self.energy {
            let engine = cfstr(c"ANE");
            energy.each_change(|c| unsafe {
                if CFStringHasPrefix(c.name(), engine.0) {
                    let mut unit = BLANK;
                    string(c.unit(), &mut unit);
                    joules += c.value() * unit_in_joules(unit[0] as u8);
                }
            });
        }
        self.engine = (joules / seconds / self.max_watts).clamp(0.0, 1.0);
        let mut frames = 0.0;
        for display in self.displays.iter_mut().flatten() {
            display.each_change(|c| frames += c.value());
        }
        self.fps = frames / seconds;
    }
}

fn unit_in_joules(first: u8) -> f64 {
    match first {
        b'm' => 1e-3,
        b'u' | 0xC2 => 1e-6, // 0xC2 starts the micro sign
        b'p' => 1e-12,
        _ => 1e-9,
    }
}
