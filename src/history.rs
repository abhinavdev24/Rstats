//! What the menu bar process has measured, in one memory-mapped file shared with the window.
//!
//! The menu bar process is the only writer, apart from the fields marked as the window's. A
//! counter that is odd during a write lets the window notice and retry a half-finished read.
//! Because the file backs the memory, it survives restarts and does not count as used RAM.

use crate::caffeine::Session;
use crate::read::battery::{Status, Supply};
use crate::sys::*;
use core::ptr::{addr_of, addr_of_mut};
use core::sync::atomic::{fence, AtomicI64, AtomicU32, Ordering::SeqCst};

pub const SAMPLES: usize = 180;
pub const BARS: usize = 60;
pub const CHECKS: usize = 90;
/// Seconds that one battery bar stands for: 60 bars cover 12 hours.
const BAR_SECONDS: i64 = 720;

/// One point in the charts.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Sample {
    /// Shares in units of 1/10000.
    pub cpu: u16,
    pub gpu: u16,
    pub ram: u16,
    /// In MB.
    pub gpu_mem: u16,
    /// Bytes per second.
    pub up: u32,
    pub down: u32,
}
impl Sample {
    /// Stands for time without measurements, such as sleep.
    pub const GAP: Sample = Sample { cpu: u16::MAX, gpu: 0, ram: 0, gpu_mem: 0, up: 0, down: 0 };
    pub fn is_gap(&self) -> bool {
        self.cpu == u16::MAX
    }
}

/// A share of 0 to 1 as stored in a sample.
pub fn share(v: f64) -> u16 {
    (v.clamp(0.0, 1.0) * 10000.0) as u16
}

/// The latest reading. Shares are 0 to 1, sizes are bytes, speeds are bytes per second.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Now {
    pub cpu_system: f64,
    pub cpu_user: f64,
    /// Average over the cores, in Celsius. 0 if unknown.
    pub cpu_temp: f64,
    pub gpu_temp: f64,
    pub gpu: f64,
    pub gpu_mem: f64,
    pub ram: Ram,
    pub up: f64,
    pub down: f64,
    pub total_up: f64,
    pub total_down: f64,
    pub battery: Status,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Ram {
    pub total: f64,
    pub used: f64,
    pub app: f64,
    pub wired: f64,
    pub compressed: f64,
    pub swap: f64,
    /// 0 to 100.
    pub pressure: f64,
    /// 1 normal, 2 warning, 4 critical.
    pub level: u32,
    pub _pad: u32,
}

/// A battery bar: 0 for no data, otherwise the level plus one, and the state in the high byte.
pub type Bar = u16;
const ON_BATTERY: u16 = 0;
/// 1 and 2 are the same now. Older bars told charging from being only plugged in.
const ON_CHARGER: u16 = 2;
const LOW_POWER: u16 = 3;

pub fn bar(s: &Status) -> Bar {
    let state = match s.supply() {
        Supply::Battery => ON_BATTERY,
        Supply::Charger => ON_CHARGER,
        Supply::LowPower => LOW_POWER,
    };
    (s.percent.clamp(0, 100) as u16 + 1) | state << 8
}
/// The charge that a bar stands for, from 0 to 1, and what supplied the power. None without data.
pub fn read_bar(bar: Bar) -> Option<(f64, Supply)> {
    let supply = match bar >> 8 {
        ON_BATTERY => Supply::Battery,
        LOW_POWER => Supply::LowPower,
        _ => Supply::Charger,
    };
    (bar != 0).then(|| ((bar & 0xFF).saturating_sub(1) as f64 / 100.0, supply))
}

/// The part that the menu bar process writes and the window copies.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Record {
    /// Number of samples ever written; the next goes to `head % SAMPLES`.
    head: u32,
    _pad: u32,
    samples: [Sample; SAMPLES],
    pub now: Now,
    /// Oldest first.
    pub bars: [Bar; BARS],
    /// Which `BAR_SECONDS` period the last bar stands for.
    period: i64,
}

impl Record {
    pub const EMPTY: Record = Record {
        head: 0,
        _pad: 0,
        samples: [Sample::GAP; SAMPLES],
        now: unsafe { core::mem::zeroed() },
        bars: [0; BARS],
        period: 0,
    };
    pub fn push(&mut self, s: Sample) {
        self.samples[self.head as usize % SAMPLES] = s;
        self.head = self.head.wrapping_add(1) % (SAMPLES as u32 * 1000);
    }
    /// The `i`th sample, oldest first.
    pub fn sample(&self, i: usize) -> Sample {
        self.samples[(self.head as usize + i) % SAMPLES]
    }
    /// Sets the bar for the current time, moving older ones along as time passes.
    pub fn set_bar(&mut self, unix: i64, bar: Bar) {
        let period = unix / BAR_SECONDS;
        let passed = (period - self.period).clamp(0, BARS as i64) as usize;
        self.bars.copy_within(passed.., 0);
        self.bars[BARS - passed..].fill(0);
        self.period = period;
        self.bars[BARS - 1] = bar;
    }
}

/// How the window's connectivity checks went.
pub const OFFLINE: u8 = 1;
pub const ONLINE: u8 = 2;
/// Time during which nothing was checked.
pub const UNKNOWN: u8 = 3;

const MAGIC: u32 = u32::from_be_bytes(*b"RSTS");
const VERSION: u32 = 1;
/// One memory page.
const FILE_SIZE: usize = 16384;

#[repr(C)]
struct File {
    magic: u32,
    version: u32,
    /// Odd while `record` is being written.
    sequence: AtomicU32,
    /// Set by the menu bar process: the tab the window should show.
    wanted_tab: AtomicU32,
    record: Record,

    // The window's own fields.
    /// The tab on screen.
    open_tab: AtomicU32,
    /// Goes up by one to ask for the network totals to be cleared.
    resets: AtomicU32,
    checks_head: u32,
    checks: [u8; CHECKS],

    // Written by the coffee cup's menu. The menu bar process clears the session when it is over.
    /// See `Session::pack`.
    caffeine: AtomicU32,
    caffeine_end: AtomicI64,
    /// 1 if sessions let the display turn off.
    display_may_sleep: AtomicU32,
    /// 1 if sessions keep the Mac awake with its lid closed.
    lid_stays_awake: AtomicU32,
    /// Written by the menu bar process: 1 while it has macOS ignore the lid.
    lid_ignored: AtomicU32,
}
const _: () = assert!(core::mem::size_of::<File>() <= FILE_SIZE);

static mut FILE: *mut File = core::ptr::null_mut();
/// Used if the file cannot be opened: history then lasts only as long as the process.
static mut FALLBACK: File = unsafe { core::mem::zeroed() };

fn file() -> &'static mut File {
    unsafe { &mut *FILE }
}

/// Maps the file, creating or resetting it if needed. Call once per process.
pub fn open() {
    unsafe {
        FILE = map().unwrap_or(addr_of_mut!(FALLBACK));
        let f = file();
        if f.magic != MAGIC || f.version != VERSION {
            core::ptr::write_bytes(FILE as *mut u8, 0, core::mem::size_of::<File>());
            f.record = Record::EMPTY;
            (f.magic, f.version) = (MAGIC, VERSION);
        }
    }
}

unsafe fn map() -> Option<*mut File> {
    const READ_WRITE_CREATE: i32 = 0x2 | 0x200;
    const PROT_READ_WRITE: i32 = 1 | 2;
    const MAP_SHARED: i32 = 1;
    let home = getenv(c"HOME".as_ptr());
    if home.is_null() {
        return None;
    }
    let mut path = [0 as core::ffi::c_char; 512];
    let folder = c"%s/Library/Application Support/rstats".as_ptr();
    snprintf(path.as_mut_ptr(), 512, folder, home);
    mkdir(path.as_ptr(), 0o700);
    let name = c"%s/Library/Application Support/rstats/%s".as_ptr();
    snprintf(path.as_mut_ptr(), 512, name, home, file_name());
    let fd = crate::sys::open(path.as_ptr(), READ_WRITE_CREATE, 0o600);
    if fd < 0 {
        return None;
    }
    let sized = ftruncate(fd, FILE_SIZE as i64) == 0;
    let at = mmap(NIL, FILE_SIZE, PROT_READ_WRITE, MAP_SHARED, fd, 0);
    close(fd);
    (sized && at as isize != -1).then_some(at as *mut File)
}

fn file_name() -> *const core::ffi::c_char {
    #[cfg(debug_assertions)] // RS_HISTORY=name keeps tests away from the real history
    unsafe {
        let name = getenv(c"RS_HISTORY".as_ptr());
        if !name.is_null() {
            return name;
        }
    }
    c"history.bin".as_ptr()
}

// ---- the menu bar process ----

/// Changes the record. Only for the menu bar process.
pub fn write(f: impl FnOnce(&mut Record)) {
    let file = file();
    let n = file.sequence.load(SeqCst) | 1;
    file.sequence.store(n, SeqCst);
    fence(SeqCst);
    f(&mut file.record);
    fence(SeqCst);
    file.sequence.store(n.wrapping_add(1), SeqCst);
}

/// The record, for the process that writes it.
pub fn record() -> &'static Record {
    &file().record
}

pub fn want_tab(tab: u32) {
    file().wanted_tab.store(tab, SeqCst);
}
pub fn open_tab() -> u32 {
    file().open_tab.load(SeqCst)
}
/// How often the window has asked for the totals to be cleared.
pub fn resets() -> u32 {
    file().resets.load(SeqCst)
}

// ---- the window ----

/// Copies the record. Keeps the old copy if the writer is busy, which only a crash could cause.
pub fn copy(out: &mut Record) {
    let file = file();
    for _ in 0..1000 {
        let before = file.sequence.load(SeqCst);
        if before & 1 == 0 {
            fence(SeqCst);
            let copy = unsafe { core::ptr::read_volatile(addr_of!(file.record)) };
            fence(SeqCst);
            if file.sequence.load(SeqCst) == before {
                *out = copy;
                return;
            }
        }
        core::hint::spin_loop();
    }
}

pub fn wanted_tab() -> u32 {
    file().wanted_tab.load(SeqCst)
}
pub fn set_open_tab(tab: u32) {
    file().open_tab.store(tab, SeqCst);
}
pub fn reset_totals() {
    file().resets.fetch_add(1, SeqCst);
}
pub fn add_check(result: u8) {
    let f = file();
    // One mark is enough for any stretch of time without checks.
    let last = f.checks[(f.checks_head as usize + CHECKS - 1) % CHECKS];
    if result == UNKNOWN && (last == UNKNOWN || last == 0) {
        return;
    }
    f.checks[f.checks_head as usize % CHECKS] = result;
    f.checks_head = (f.checks_head + 1) % CHECKS as u32;
}
/// The `i`th connectivity check, oldest first. 0 if there is none.
pub fn check(i: usize) -> u8 {
    let f = file();
    f.checks[(f.checks_head as usize + i) % CHECKS]
}

// ---- caffeinate, for both processes ----

pub fn caffeine() -> Session {
    Session::unpack((file().caffeine.load(SeqCst), file().caffeine_end.load(SeqCst)))
}
pub fn set_caffeine(s: Session) {
    let (choice, end) = s.pack();
    file().caffeine_end.store(end, SeqCst);
    file().caffeine.store(choice, SeqCst);
}

/// Whether caffeinate lets the display turn off. It keeps it on by default.
pub fn display_may_sleep() -> bool {
    file().display_may_sleep.load(SeqCst) & 1 != 0
}
pub fn set_display_may_sleep(on: bool) {
    file().display_may_sleep.store(on as u32, SeqCst);
}

/// Whether caffeinate keeps the Mac awake with its lid closed. It does not by default.
pub fn lid_stays_awake() -> bool {
    file().lid_stays_awake.load(SeqCst) == 1
}
pub fn set_lid_stays_awake(on: bool) {
    file().lid_stays_awake.store(on as u32, SeqCst);
}
/// Whether macOS was told to ignore the lid. Still set at startup if the last run was force quit.
pub fn lid_ignored() -> bool {
    file().lid_ignored.load(SeqCst) == 1
}
pub fn set_lid_ignored(on: bool) {
    file().lid_ignored.store(on as u32, SeqCst);
}

/// Seconds since some fixed point, including time asleep.
pub fn clock() -> f64 {
    unsafe { clock_gettime_nsec_np(CLOCK_MONOTONIC) as f64 / 1e9 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(cpu: u16) -> Sample {
        Sample { cpu, ..Default::default() }
    }
    #[test]
    fn samples_wrap_around_oldest_first() {
        let mut r = Record::EMPTY;
        assert!(r.sample(0).is_gap() && r.sample(SAMPLES - 1).is_gap());
        for i in 0..SAMPLES as u16 + 5 {
            r.push(s(i));
        }
        assert_eq!(r.sample(0), s(5));
        assert_eq!(r.sample(SAMPLES - 1), s(SAMPLES as u16 + 4));
    }
    #[test]
    fn bars_move_with_time() {
        let mut r = Record::EMPTY;
        r.set_bar(BAR_SECONDS * 100, 10);
        r.set_bar(BAR_SECONDS * 100 + 5, 11);
        assert_eq!(r.bars[BARS - 2..], [0, 11]);
        r.set_bar(BAR_SECONDS * 102, 12);
        assert_eq!(r.bars[BARS - 4..], [0, 11, 0, 12]);
        r.set_bar(BAR_SECONDS * 5000, 13);
        assert_eq!(r.bars[BARS - 2..], [0, 13]);
        r.set_bar(BAR_SECONDS * 4000, 14); // the clock was set back
        assert_eq!(r.bars[BARS - 1], 14);
    }
    #[test]
    fn bars_keep_charge_and_supply() {
        let status = |external, low_power| Status { percent: 80, external, low_power, ..Default::default() };
        for (s, want) in [
            (status(false, false), Supply::Battery),
            (status(true, false), Supply::Charger),
            (status(false, true), Supply::LowPower),
            (status(true, true), Supply::LowPower),
        ] {
            assert_eq!(read_bar(bar(&s)), Some((0.8, want)));
        }
        assert_eq!(read_bar(0), None);
        assert_eq!(read_bar(51 | 1 << 8), Some((0.5, Supply::Charger))); // from an older version
    }
    #[test]
    fn a_half_finished_write_is_not_read() {
        unsafe { FILE = addr_of_mut!(FALLBACK) };
        write(|r| r.now.up = 1.0);
        let mut out = Record::EMPTY;
        copy(&mut out);
        assert_eq!(out.now.up, 1.0);
        file().sequence.fetch_add(1, SeqCst); // the writer stopped halfway
        file().record.now.up = 2.0;
        copy(&mut out);
        assert_eq!(out.now.up, 1.0);
        write(|r| r.now.up = 3.0); // and recovers on its next write
        copy(&mut out);
        assert_eq!(out.now.up, 3.0);
    }
}
