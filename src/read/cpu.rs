//! CPU load, core types, frequency, average load and uptime.

use super::cf::{bytes, string, Entry, BLANK};
use super::ioreport::Report;
use super::sysctl_value;
use crate::fmt;
use crate::sys::*;

/// Ticks spent as user, system, idle and nice.
type Ticks = [u32; 4];
const USER: usize = 0;
const SYSTEM: usize = 1;
const IDLE: usize = 2;

/// Shares of time spent in each state between two readings. The counters may wrap around.
fn shares(before: &Ticks, after: &Ticks) -> Option<[f64; 4]> {
    let mut d = [0.0; 4];
    for i in 0..4 {
        d[i] = after[i].wrapping_sub(before[i]) as f64;
    }
    let total: f64 = d.iter().sum();
    (total > 0.0).then(|| d.map(|v| v / total))
}

fn host() -> u32 {
    // Each call to mach_host_self adds a reference that has to be given back, so ask once.
    static mut HOST: u32 = 0;
    unsafe {
        if HOST == 0 {
            HOST = mach_host_self();
        }
        HOST
    }
}

/// Load of the whole CPU.
pub struct Load(Option<Ticks>);
impl Load {
    pub const NEW: Load = Load(None);

    /// System and user shares since the last call.
    pub fn read(&mut self) -> Option<(f64, f64)> {
        const HOST_CPU_LOAD_INFO: i32 = 3;
        let mut now = Ticks::default();
        let mut n = 4;
        if unsafe { host_statistics(host(), HOST_CPU_LOAD_INFO, now.as_mut_ptr(), &mut n) } != 0 {
            return None;
        }
        let s = self.0.replace(now).and_then(|before| shares(&before, &now))?;
        Some((s[SYSTEM], s[USER]))
    }
}

pub const MAX_CORES: usize = 40;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Efficiency,
    Performance,
    Super,
}
pub const KINDS: [Kind; 3] = [Kind::Efficiency, Kind::Performance, Kind::Super];

/// Load and frequency of each core. Only the CPU tab needs this.
pub struct Cores {
    pub count: usize,
    pub kinds: [Kind; MAX_CORES],
    pub load: [f32; MAX_CORES],
    before: [Ticks; MAX_CORES],
    /// Average MHz of each kind, or 0 if this Mac has none or it cannot be read.
    pub mhz: [f64; 3],
    tables: [Table; 3],
    states: Option<Report>,
}

/// The frequencies in MHz that one kind of core can run at, slowest first.
#[derive(Clone, Copy)]
struct Table {
    mhz: [u16; 32],
    len: usize,
}

impl Cores {
    pub fn open() -> Cores {
        let generation = super::chip_generation();
        let mut c = Cores {
            count: 0,
            kinds: [Kind::Performance; MAX_CORES],
            load: [0.0; MAX_CORES],
            before: [[0; 4]; MAX_CORES],
            mhz: [0.0; 3],
            tables: [Table { mhz: [0; 32], len: 0 }; 3],
            states: Report::open(c"CPU Stats", Some(c"CPU Core Performance States")),
        };
        for (i, kind) in c.kinds.iter_mut().enumerate() {
            let path = fmt!(c"IODeviceTree:/cpus/cpu%d", i as i32);
            let Some(cpu) = Entry::path(path.p()) else { break };
            *kind = match (bytes(&cpu.prop(c"cluster-type")).first(), generation) {
                (Some(b'E'), _) => Kind::Efficiency,
                (Some(b'P'), 5..) => Kind::Super,
                _ => Kind::Performance,
            };
        }
        if let Some(manager) = Entry::path(c"IODeviceTree:/arm-io/pmgr".as_ptr()) {
            let table = |name| Table::parse(bytes(&manager.prop(name)));
            let fast = table(c"voltage-states5-sram");
            c.tables = if generation >= 5 {
                let middle = table(c"voltage-states22-sram");
                [table(c"voltage-states1-sram"), if middle.len > 0 { middle } else { fast }, fast]
            } else {
                [table(c"voltage-states1-sram"), fast, Table { mhz: [0; 32], len: 0 }]
            };
        }
        c.read();
        c
    }

    pub fn read(&mut self) {
        self.read_load();
        self.read_frequency();
    }

    fn read_load(&mut self) {
        const PROCESSOR_CPU_LOAD_INFO: i32 = 2;
        let (mut cpus, mut info, mut n) = (0, core::ptr::null_mut(), 0);
        unsafe {
            if host_processor_info(host(), PROCESSOR_CPU_LOAD_INFO, &mut cpus, &mut info, &mut n) != 0 {
                return;
            }
            self.count = (cpus as usize).min(MAX_CORES);
            for i in 0..self.count {
                let now = *(info as *const Ticks).add(i);
                if let Some(s) = shares(&self.before[i], &now) {
                    self.load[i] = (1.0 - s[IDLE]) as f32;
                }
                self.before[i] = now;
            }
            vm_deallocate(mach_task_self_, info as usize, n as usize * 4);
        }
    }

    fn read_frequency(&mut self) {
        let Some(report) = &mut self.states else { return };
        let (mut sums, mut counts) = ([0.0; 3], [0.0; 3]);
        // From M5 on, "P" means Super, and "M" are the performance cores.
        let has_super = self.kinds[..self.count].contains(&Kind::Super);
        report.each_change(|channel| {
            let mut name = BLANK;
            if !string(channel.name(), &mut name) {
                return;
            }
            let has = |part: &core::ffi::CStr| unsafe { !strstr(name.as_ptr(), part.as_ptr()).is_null() };
            let kind = if has(c"ECPU") {
                Kind::Efficiency
            } else if has(c"PCPU") && has_super {
                Kind::Super
            } else if has(c"PCPU") || has(c"MCPU") {
                Kind::Performance
            } else {
                return;
            } as usize;
            if let Some(mhz) = self.tables[kind].average(channel.states()) {
                sums[kind] += mhz;
                counts[kind] += 1.0;
            }
        });
        for i in 0..3 {
            self.mhz[i] = if counts[i] > 0.0 { sums[i] / counts[i] } else { 0.0 };
        }
    }

    pub fn number_of(&self, kind: Kind) -> usize {
        self.kinds[..self.count].iter().filter(|k| **k == kind).count()
    }
    /// Average load of one kind of core.
    pub fn load_of(&self, kind: Kind) -> f64 {
        let mut sum = 0.0;
        for i in 0..self.count {
            if self.kinds[i] == kind {
                sum += self.load[i] as f64;
            }
        }
        sum / self.number_of(kind).max(1) as f64
    }
    /// Average frequency of all cores, or 0 if unknown.
    pub fn mhz_of_all(&self) -> f64 {
        let (mut sum, mut n) = (0.0, 0.0);
        for kind in KINDS {
            let mhz = self.mhz[kind as usize];
            if mhz > 0.0 {
                let count = self.number_of(kind) as f64;
                sum += mhz * count;
                n += count;
            }
        }
        if n > 0.0 {
            sum / n
        } else {
            0.0
        }
    }
}

impl Table {
    /// Pairs of 32-bit frequency and voltage. Frequencies are in Hz up to M3, and in kHz since.
    fn parse(data: &[u8]) -> Table {
        let mut t = Table { mhz: [0; 32], len: 0 };
        for pair in data.as_chunks::<8>().0.iter().take(32) {
            let f = u32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]);
            t.mhz[t.len] = if f > 100_000_000 { f / 1_000_000 } else { f / 1000 } as u16;
            t.len += 1;
        }
        t
    }
    /// The average, weighted by the time spent in each state. Idle states are left out. None
    /// if the states do not match the table. A core that was only idle counts as the slowest.
    fn average(&self, states: impl Iterator<Item = (bool, i64)>) -> Option<f64> {
        let (mut time, mut sum, mut n) = (0.0, 0.0, 0);
        for (idle, residency) in states {
            if idle && n == 0 {
                continue;
            }
            let mhz = *self.mhz[..self.len].get(n)? as f64;
            time += residency as f64;
            sum += residency as f64 * mhz;
            n += 1;
        }
        if n != self.len || n == 0 {
            None
        } else if time > 0.0 {
            Some(sum / time)
        } else {
            Some(self.mhz[0] as f64)
        }
    }
}

/// Average number of busy processes over 1, 5 and 15 minutes.
pub fn average_load() -> [f64; 3] {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct LoadAverage {
        load: [u32; 3],
        scale: i64,
    }
    let l: LoadAverage = sysctl_value(c"vm.loadavg").unwrap_or_default();
    l.load.map(|v| v as f64 / (l.scale as f64).max(1.0))
}

/// Seconds since the Mac started.
pub fn uptime() -> f64 {
    let boot: [i64; 2] = sysctl_value(c"kern.boottime").unwrap_or_default();
    unsafe { time(core::ptr::null_mut()) as f64 - boot[0] as f64 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn load_is_a_share_of_the_change() {
        assert_eq!(shares(&[10, 10, 10, 0], &[30, 20, 80, 0]), Some([0.2, 0.1, 0.7, 0.0]));
        assert_eq!(shares(&[1, 1, 1, 1], &[1, 1, 1, 1]), None);
        assert_eq!(shares(&[u32::MAX, 0, 0, 0], &[4, 0, 5, 0]), Some([0.5, 0.0, 0.5, 0.0]));
    }
    #[test]
    fn frequency_is_weighted_by_time() {
        let mut data = vec![];
        for khz in [1_000_000u32, 2_000_000, 3_000_000] {
            data.extend(khz.to_le_bytes());
            data.extend(700u32.to_le_bytes());
        }
        let t = Table::parse(&data);
        assert_eq!(t.mhz[..3], [1000, 2000, 3000]);
        let states = |s: &'static [(bool, i64)]| s.iter().copied();
        assert_eq!(t.average(states(&[(true, 900), (false, 1), (false, 0), (false, 1)])), Some(2000.0));
        assert_eq!(t.average(states(&[(true, 900), (false, 0), (false, 0), (false, 0)])), Some(1000.0));
        assert_eq!(t.average(states(&[(true, 900), (false, 1)])), None); // another chip's table
        assert_eq!(Table::parse(&600_000_000u32.to_le_bytes().repeat(2)).mhz[0], 600);
    }
}
