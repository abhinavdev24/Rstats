//! The "Top processes" lists.

use super::cf::{cfstr, Entries, Entry};
use super::cf::{items, number, string, value, Text, BLANK};
use super::footprint;
use crate::history::clock;
use crate::sys::*;
use core::ffi::{c_char, CStr};

pub const ROWS: usize = 8;

#[derive(Clone, Copy, PartialEq)]
pub struct Row {
    pub pid: i32,
    pub value: f64,
    /// Only for the network list, which has two columns.
    pub second: f64,
    pub name: Text,
}
impl Row {
    /// The process ID of a row whose process was force quit.
    pub const ENDED: i32 = -1;

    /// Whether macOS lets this user end the process. System processes belong to other users.
    pub fn can_quit(&self) -> bool {
        self.pid > 1 && unsafe { kill(self.pid, 0) } == 0
    }
    /// Ends the process at once, without letting it save anything.
    pub fn force_quit(&mut self) {
        // The list can be older than the process, and macOS uses process IDs again.
        if self.can_quit() && name(self.pid) == self.name && unsafe { kill(self.pid, SIGKILL) } == 0 {
            self.pid = Row::ENDED;
        }
    }
}

/// The processes with the highest values, highest first.
#[derive(Clone, Copy, PartialEq)]
pub struct Top {
    pub rows: [Row; ROWS],
    pub len: usize,
}
impl Top {
    pub const EMPTY: Top =
        Top { rows: [Row { pid: 0, value: 0.0, second: 0.0, name: [0; 64] }; ROWS], len: 0 };

    pub fn add(&mut self, pid: i32, value: f64, second: f64) {
        let rank = |v: f64, s: f64| v.max(s);
        let new = rank(value, second);
        let at = self.rows[..self.len].iter().position(|r| rank(r.value, r.second) < new).unwrap_or(self.len);
        if at == ROWS {
            return;
        }
        self.len = (self.len + 1).min(ROWS);
        self.rows.copy_within(at..self.len - 1, at + 1);
        self.rows[at] = Row { pid, value, second, name: [0; 64] };
    }

    /// Looks up the names, reusing those in `before`.
    pub fn name_all(&mut self, before: &Top) {
        for row in &mut self.rows[..self.len] {
            match before.rows[..before.len].iter().find(|r| r.pid == row.pid && r.name[0] != 0) {
                Some(known) => row.name = known.name,
                None => row.name = name(row.pid),
            }
        }
        // A process without a name has already ended.
        let mut kept = 0;
        for i in 0..self.len {
            if self.rows[i].name[0] != 0 {
                self.rows[kept] = self.rows[i];
                kept += 1;
            }
        }
        self.len = kept;
    }
}

/// The full file name of a process. Tools such as `top` cut names off.
fn name(pid: i32) -> Text {
    let mut out = BLANK;
    let mut path = [0 as c_char; 4096];
    unsafe {
        let mut n = proc_pidpath(pid, path.as_mut_ptr(), 4096).max(0) as usize;
        let mut from = path.as_ptr();
        if n > 0 {
            while n > 0 && path[n - 1] as u8 != b'/' {
                n -= 1;
            }
            from = from.add(n);
        } else if pid == 0 {
            from = c"kernel_task".as_ptr();
        } else {
            proc_name(pid, path.as_mut_ptr(), 4096);
        }
        snprintf(out.as_mut_ptr(), out.len(), c"%s".as_ptr(), from);
    }
    out
}

/// How many processes have this exact name.
pub fn count_named(wanted: &CStr) -> i32 {
    let mut pids = [0i32; 4096];
    let n = unsafe { proc_listallpids(pids.as_mut_ptr(), size_of_val(&pids) as i32) }.max(0) as usize;
    let mut count = 0;
    for &pid in &pids[..n.min(4096)] {
        let mut name = [0 as c_char; 64];
        unsafe {
            proc_name(pid, name.as_mut_ptr(), 64);
            count += (strcmp(name.as_ptr(), wanted.as_ptr()) == 0) as i32;
        }
    }
    count
}

/// Memory of all processes. macOS refuses to tell a normal process about system ones, so those
/// come from `top`.
pub struct Memory {
    system: [(i32, f64); 24],
    len: usize,
}
impl Memory {
    pub const NEW: Memory = Memory { system: [(0, 0.0); 24], len: 0 };

    /// Call before reading new output from `top`.
    pub fn start(&mut self) {
        self.len = 0;
    }
    /// Takes in a line from `top`, which lists the largest first.
    pub fn line(&mut self, line: &[u8]) {
        if let Some((pid, bytes)) = parse_top(line) {
            if self.len < self.system.len() && footprint(pid).is_none() {
                self.system[self.len] = (pid, bytes);
                self.len += 1;
            }
        }
    }
    pub fn read(&self) -> Top {
        let mut top = Top::EMPTY;
        let mut pids = [0i32; 4096];
        let n = unsafe { proc_listallpids(pids.as_mut_ptr(), size_of_val(&pids) as i32) }.max(0) as usize;
        for &pid in &pids[..n.min(4096)] {
            if let Some(bytes) = footprint(pid) {
                top.add(pid, bytes, 0.0);
            }
        }
        for &(pid, bytes) in &self.system[..self.len] {
            top.add(pid, bytes, 0.0);
        }
        top
    }
}

/// GPU time per process, from the drivers' own counters.
pub struct GpuTime {
    /// Client, and its GPU time in nanoseconds.
    before: [(u64, u64); 160],
    len: usize,
    at: f64,
}
impl GpuTime {
    pub const NEW: GpuTime = GpuTime { before: [(0, 0); 160], len: 0, at: 0.0 };

    /// GPU use since the last call as shares. None the first time.
    pub fn read(&mut self) -> Option<Top> {
        let mut now = [(0u64, 0u64); 160];
        let mut n = 0;
        // Several clients can belong to one process.
        let mut sums = [(0i32, 0u64); 96];
        let mut processes = 0;
        let (creator_key, usage_key, time_key) =
            (c"IOUserClientCreator", c"AppUsage", cfstr(c"accumulatedGPUTime"));
        let gpu = Entry::service(c"IOAccelerator")?;
        for client in Entries::children(&gpu) {
            let usage = client.prop(usage_key);
            let time: f64 = items(usage.0).filter_map(|q| number(value(q, time_key.0))).sum();
            let mut creator = BLANK;
            if time <= 0.0 || n == now.len() || !string_start(client.prop(creator_key).0, &mut creator) {
                continue;
            }
            let Some(pid) = parse_creator(&creator) else { continue };
            let mut id = 0;
            unsafe { IORegistryEntryGetRegistryEntryID(client.0, &mut id) };
            now[n] = (id, time as u64);
            n += 1;
            let known = self.before[..self.len].iter().find(|c| c.0 == id);
            let used = known.map_or(0, |c| (time as u64).saturating_sub(c.1));
            if let Some(p) = sums[..processes].iter_mut().find(|p| p.0 == pid) {
                p.1 += used;
            } else if processes < sums.len() {
                sums[processes] = (pid, used);
                processes += 1;
            }
        }
        let seconds = clock() - self.at;
        let first = self.at == 0.0;
        (self.before, self.len, self.at) = (now, n, clock());
        if first {
            return None;
        }
        let mut top = Top::EMPTY;
        for &(pid, used) in &sums[..processes] {
            top.add(pid, used as f64 / 1e9 / seconds, 0.0);
        }
        Some(top)
    }
}

/// Copies a CFString. Long names do not fit, but the process ID at the start is all we need.
fn string_start(v: Cf, out: &mut Text) -> bool {
    if string(v, out) {
        return true;
    }
    let mut long = [0 as c_char; 512];
    unsafe {
        if v.is_null()
            || CFGetTypeID(v) != CFStringGetTypeID()
            || !CFStringGetCString(v, long.as_mut_ptr(), 512, UTF8)
        {
            return false;
        }
    }
    out.copy_from_slice(&long[..64]);
    out[63] = 0;
    true
}

/// Network traffic per process, from `nettop`'s running totals.
pub struct Connections {
    /// Process, and its bytes sent and received.
    before: [(i32, f64, f64); 200],
    now: [(i32, f64, f64); 200],
    len: usize,
    count: usize,
    at: f64,
}
impl Connections {
    pub const NEW: Connections =
        Connections { before: [(0, 0.0, 0.0); 200], now: [(0, 0.0, 0.0); 200], len: 0, count: 0, at: 0.0 };

    pub fn start(&mut self) {
        self.count = 0;
    }
    pub fn line(&mut self, line: &[u8]) {
        if let Some(p) = parse_nettop(line) {
            if self.count < self.now.len() {
                self.now[self.count] = p;
                self.count += 1;
            }
        }
    }
    /// Speeds since the last complete output. None the first time.
    pub fn finish(&mut self) -> Option<Top> {
        let seconds = clock() - self.at;
        let first = self.at == 0.0;
        let mut top = Top::EMPTY;
        for &(pid, up, down) in &self.now[..self.count] {
            if let Some(b) = self.before[..self.len].iter().find(|b| b.0 == pid) {
                let speed = |before: f64, after: f64| super::rate(before, after, seconds).unwrap_or(0.0);
                top.add(pid, speed(b.2, down), speed(b.1, up));
            }
        }
        (self.before, self.len, self.at) = (self.now, self.count, clock());
        (!first).then_some(top)
    }
}

// ---- reading the tools' output ----

/// The next word of a line, and what follows it.
fn word(line: &[u8]) -> (&[u8], &[u8]) {
    let start = line.iter().position(|c| *c != b' ').unwrap_or(line.len());
    let line = &line[start..];
    let end = line.iter().position(|c| *c == b' ').unwrap_or(line.len());
    line.split_at(end)
}

fn whole(digits: &[u8]) -> Option<f64> {
    let ok = !digits.is_empty() && digits.iter().all(u8::is_ascii_digit);
    ok.then(|| digits.iter().fold(0.0, |n, d| n * 10.0 + (d - b'0') as f64))
}

/// A number such as `12`, `12.5` or `12,5`.
fn decimal(text: &[u8]) -> Option<f64> {
    match text.iter().position(|c| *c == b'.' || *c == b',') {
        None => whole(text),
        Some(at) => {
            let mut scale = 1.0;
            text[at + 1..].iter().for_each(|_| scale *= 10.0);
            Some(whole(&text[..at])? + whole(&text[at + 1..])? / scale)
        }
    }
}

/// `414  793M`: a process and its memory or energy use. Changes are marked with + or -.
pub fn parse_top(line: &[u8]) -> Option<(i32, f64)> {
    let (pid, rest) = word(line);
    let pid = pid.strip_suffix(b"*").unwrap_or(pid);
    let (mut amount, _) = word(rest);
    while let Some(shorter) = amount.strip_suffix(b"+").or(amount.strip_suffix(b"-")) {
        amount = shorter;
    }
    let (unit, digits) = amount.split_last()?;
    let scale = match unit {
        b'B' => 1.0,
        b'K' => 1024.0,
        b'M' => 1048576.0,
        b'G' => 1073741824.0,
        _ => return Some((whole(pid)? as i32, decimal(amount)?)),
    };
    Some((whole(pid)? as i32, decimal(digits)? * scale))
}

/// `Code Helper (Pl.26852,1200,3400,`: name and process ID, bytes received, bytes sent.
/// Returns the process ID, bytes sent and bytes received.
fn parse_nettop(line: &[u8]) -> Option<(i32, f64, f64)> {
    let mut fields = line.strip_suffix(b",")?.rsplitn(3, |c| *c == b',');
    let (up, down) = (whole(fields.next()?)?, whole(fields.next()?)?);
    let pid = fields.next()?.rsplit(|c| *c == b'.').next()?;
    Some((whole(pid)? as i32, up, down))
}

/// `pid 414, WindowServer`
fn parse_creator(text: &Text) -> Option<i32> {
    let bytes = text.map(|c| c as u8);
    let rest = bytes.strip_prefix(b"pid ")?;
    let n = rest.iter().position(|c| !c.is_ascii_digit())?;
    whole(&rest[..n]).map(|v| v as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_the_largest_in_order() {
        let mut t = Top::EMPTY;
        for i in [3, 9, 1, 7, 5, 11, 2, 8, 10, 4, 6] {
            t.add(i, i as f64, 0.0);
        }
        assert_eq!(t.rows.map(|r| r.pid), [11, 10, 9, 8, 7, 6, 5, 4]);
        t.add(99, 0.0, 9.5); // the second column counts too
        assert_eq!(t.rows[2].pid, 99);
        assert_eq!(t.len, 8);
    }
    #[test]
    fn force_quits_only_the_named_process() {
        let mut child = std::process::Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let pid = child.id() as i32;
        let mut row = Row { pid, value: 0.0, second: 0.0, name: BLANK };
        row.force_quit(); // another name: the ID now belongs to something else
        assert_eq!(row.pid, pid);
        assert!(child.try_wait().unwrap().is_none());
        row.name = name(pid);
        row.force_quit();
        assert_eq!(row.pid, Row::ENDED);
        assert!(!child.wait().unwrap().success());
        assert!(!row.can_quit());
        for pid in [0, 1] {
            assert!(!Row { pid, ..row }.can_quit());
        }
    }
    #[test]
    fn top_lines() {
        assert_eq!(parse_top(b"414    793M  "), Some((414, 793.0 * 1048576.0)));
        assert_eq!(parse_top(b"414*   1024K+ "), Some((414, 1048576.0)));
        assert_eq!(parse_top(b"0  12.5 "), Some((0, 12.5)));
        assert_eq!(parse_top(b"800  26,5"), Some((800, 26.5)));
        for bad in ["PID    MEM", "", "Processes: 731 total", "2026/12/28 02:25:22", "5"] {
            assert_eq!(parse_top(bad.as_bytes()), None, "{bad}");
        }
    }
    #[test]
    fn nettop_lines() {
        assert_eq!(parse_nettop(b"apsd.385,435580,510193,"), Some((385, 510193.0, 435580.0)));
        assert_eq!(parse_nettop(b"2.1.358.36194,1,2,"), Some((36194, 2.0, 1.0)));
        assert_eq!(parse_nettop(b"Odd, name (x).12,1,2,"), Some((12, 2.0, 1.0)));
        assert_eq!(parse_nettop(b",bytes_in,bytes_out,"), None);
        assert_eq!(parse_nettop(b""), None);
    }
    #[test]
    fn gpu_client_names() {
        let text = |s: &str| {
            let mut t = BLANK;
            s.bytes().zip(&mut t).for_each(|(c, o)| *o = c as c_char);
            t
        };
        assert_eq!(parse_creator(&text("pid 414, WindowServer")), Some(414));
        assert_eq!(parse_creator(&text("kernel")), None);
    }
}
