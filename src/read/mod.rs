//! Everything that is measured. Each module reads one thing and keeps only what it needs for
//! the next reading.

pub mod battery;
pub mod cf;
pub mod cpu;
pub mod gpu;
pub mod ioreport;
pub mod net;
pub mod ping;
pub mod procs;
pub mod ram;
pub mod smc;
pub mod temp;
pub mod tool;

use crate::sys::*;
use core::ffi::{c_void, CStr};

/// Change per second between two readings of a counter. None if it went backwards, which means
/// that it was reset, or if the readings are too far apart to say anything about now.
pub fn rate(before: f64, after: f64, seconds: f64) -> Option<f64> {
    (after >= before && seconds > 0.0 && seconds < 10.0).then(|| (after - before) / seconds)
}

/// The port for asking the kernel about the whole Mac.
pub fn host() -> u32 {
    // Each call to mach_host_self adds a reference that has to be given back, so ask once.
    static mut HOST: u32 = 0;
    unsafe {
        if HOST == 0 {
            HOST = mach_host_self();
        }
        HOST
    }
}

/// Reads a fixed-size sysctl value.
pub fn sysctl_value<T: Copy + Default>(name: &CStr) -> Option<T> {
    let mut v = T::default();
    let mut n = size_of::<T>();
    let r =
        unsafe { sysctlbyname(name.as_ptr(), &mut v as *mut T as *mut c_void, &mut n, core::ptr::null(), 0) };
    (r == 0 && n == size_of::<T>()).then_some(v)
}

/// Whether the lid is closed. None on a Mac without one.
pub fn lid_closed() -> Option<bool> {
    cf::boolean(&cf::Entry::service(c"IOPMrootDomain")?.prop(c"AppleClamshellState"))
}

/// The generation of an Apple M chip, or 0 for anything else.
pub fn chip_generation() -> u32 {
    let mut name = [0u8; 64];
    let mut n = name.len();
    let r = unsafe {
        sysctlbyname(
            c"machdep.cpu.brand_string".as_ptr(),
            name.as_mut_ptr().cast(),
            &mut n,
            core::ptr::null(),
            0,
        )
    };
    if r == 0 {
        generation(&name)
    } else {
        0
    }
}

fn generation(name: &[u8]) -> u32 {
    let Some(rest) = name.strip_prefix(b"Apple M") else { return 0 };
    rest.iter().take_while(|c| c.is_ascii_digit()).fold(0, |n, c| n * 10 + (c - b'0') as u32)
}

/// This process's or another's memory, as Activity Monitor shows it. None if not permitted.
pub fn footprint(pid: i32) -> Option<f64> {
    const RUSAGE_INFO_V4: i32 = 4;
    const PHYS_FOOTPRINT: usize = 72 / 8;
    let mut info = [0u64; 296 / 8];
    let r = unsafe { proc_pid_rusage(pid, RUSAGE_INFO_V4, info.as_mut_ptr()) };
    (r == 0).then(|| info[PHYS_FOOTPRINT] as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_ignore_resets_and_long_gaps() {
        assert_eq!(rate(100.0, 300.0, 2.0), Some(100.0));
        assert_eq!(rate(300.0, 100.0, 2.0), None);
        assert_eq!(rate(100.0, 300.0, 0.0), None);
        assert_eq!(rate(100.0, 300.0, 3600.0), None);
    }
    #[test]
    fn chip_names() {
        assert_eq!(generation(b"Apple M5\0"), 5);
        assert_eq!(generation(b"Apple M12 Pro\0"), 12);
        assert_eq!(generation(b"Intel(R) Core\0"), 0);
    }
}
