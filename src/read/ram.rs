//! Memory use, calculated as Stats and Activity Monitor do.

use super::sysctl_value;
use crate::history::Ram;
use crate::sys::*;

pub fn read() -> Option<Ram> {
    const HOST_VM_INFO64: i32 = 4;
    // Indexes into vm_statistics64, seen as 32-bit numbers.
    const ACTIVE: usize = 1;
    const INACTIVE: usize = 2;
    const WIRED: usize = 3;
    const PURGEABLE: usize = 22;
    const SPECULATIVE: usize = 23;
    const COMPRESSOR: usize = 32;
    const EXTERNAL: usize = 34;

    static mut HOST: u32 = 0;
    let mut v = [0u32; 104];
    let mut n = v.len() as u32;
    unsafe {
        if HOST == 0 {
            HOST = mach_host_self();
        }
        if host_statistics64(HOST, HOST_VM_INFO64, v.as_mut_ptr(), &mut n) != 0 {
            return None;
        }
    }
    let page = sysctl_value::<u64>(c"hw.pagesize").unwrap_or(16384) as f64;
    let size = |i: usize| v[i] as f64 * page;

    let total = sysctl_value::<u64>(c"hw.memsize")? as f64;
    let (wired, compressed) = (size(WIRED), size(COMPRESSOR));
    let used = size(ACTIVE) + size(INACTIVE) + size(SPECULATIVE) + wired + compressed
        - size(PURGEABLE)
        - size(EXTERNAL);
    let used = used.clamp(0.0, total);
    // total, available, used, then page size and flags
    let swap: [u64; 4] = sysctl_value(c"vm.swapusage").unwrap_or_default();
    Some(Ram {
        total,
        used,
        app: (used - wired - compressed).max(0.0),
        wired,
        compressed,
        swap: swap[2] as f64,
        pressure: 100.0 - sysctl_value::<i32>(c"kern.memorystatus_level").unwrap_or(100) as f64,
        level: sysctl_value(c"kern.memorystatus_vm_pressure_level").unwrap_or(1),
        _pad: 0,
    })
}
