//! Numbers as text. Pure logic, except that `fmt!` calls snprintf.

use crate::fmt;
use crate::sys::*;

/// A transfer speed for the menu bar: at most two digits and never a decimal.
/// Speeds of 100 to 499 of a unit stay at 99 until they round to 1 of the next.
pub fn short_speed(bytes_per_second: f64) -> (i32, char) {
    let mut v = bytes_per_second.max(0.0) / 1000.0;
    let mut unit = 0;
    while v >= 499.5 && unit < 2 {
        v /= 1000.0;
        unit += 1;
    }
    let n = if v < 1.0 && unit > 0 { 1 } else { round(v) as i32 };
    (n.min(99), ['K', 'M', 'G'][unit])
}

pub fn round(v: f64) -> i64 {
    (v + 0.5) as i64
}

/// Memory, in units of 1024: `490.4 MB`, `15.85 GB`.
pub fn memory(bytes: f64) -> Buf {
    let mb = bytes / 1048576.0;
    if mb >= 1000.0 {
        fmt!(c"%.2f GB", mb / 1024.0)
    } else if mb >= 100.0 {
        fmt!(c"%.0f MB", mb)
    } else {
        fmt!(c"%.1f MB", mb)
    }
}

/// Transferred data, in units of 1000, as network tools show it.
pub fn traffic(bytes: f64) -> Buf {
    match bytes {
        b if b >= 999.5e9 => fmt!(c"%.2f TB", b / 1e12),
        b if b >= 999.5e6 => fmt!(c"%.1f GB", b / 1e9),
        b if b >= 999.5e3 => fmt!(c"%.1f MB", b / 1e6),
        b => fmt!(c"%.0f KB", b / 1e3),
    }
}

/// A speed in full: the number, and its unit.
pub fn speed(bytes_per_second: f64) -> (Buf, &'static core::ffi::CStr) {
    match bytes_per_second.max(0.0) {
        b if b >= 999.5e6 => (fmt!(c"%.1f", b / 1e9), c"GB/s"),
        b if b >= 999.5e3 => (fmt!(c"%.1f", b / 1e6), c"MB/s"),
        b => (fmt!(c"%.0f", b / 1e3), c"KB/s"),
    }
}

/// Minutes as `14:30`.
pub fn hours(minutes: i64) -> Buf {
    fmt!(c"%d:%02d", (minutes / 60) as i32, (minutes % 60) as i32)
}

/// Seconds as `3d 4h` or `6h 4m`.
pub fn uptime(seconds: f64) -> Buf {
    let m = (seconds / 60.0) as i32;
    if m >= 1440 {
        fmt!(c"%dd %dh", m / 1440, m / 60 % 24)
    } else {
        fmt!(c"%dh %dm", m / 60, m % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(b: Buf) -> String {
        unsafe { core::ffi::CStr::from_ptr(b.p()) }.to_str().unwrap().into()
    }
    #[test]
    fn short_speeds_have_two_digits_and_no_decimals() {
        let kb = |v: f64| short_speed(v * 1000.0);
        for (v, want) in [
            (0.0, (0, 'K')),
            (0.4, (0, 'K')),
            (8.0, (8, 'K')),
            (99.0, (99, 'K')),
            (120.0, (99, 'K')),
            (499.0, (99, 'K')),
            (500.0, (1, 'M')),
            (4200.0, (4, 'M')),
            (120_000.0, (99, 'M')),
            (500_000.0, (1, 'G')),
            (-5.0, (0, 'K')),
        ] {
            assert_eq!(kb(v), want, "{v} KB/s");
        }
    }
    #[test]
    fn sizes_and_times() {
        assert_eq!(s(memory(490.4 * 1048576.0)), "490 MB");
        assert_eq!(s(memory(15.85 * 1024.0 * 1048576.0)), "15.85 GB");
        assert_eq!(s(traffic(2.1e12)), "2.10 TB");
        assert_eq!(s(traffic(999.9e6)), "1.0 GB");
        assert_eq!(s(hours(870)), "14:30");
        assert_eq!(s(uptime(21840.0)), "6h 4m");
        assert_eq!(s(uptime(90000.0)), "1d 1h");
    }
}
