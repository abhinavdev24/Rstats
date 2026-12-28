//! Memory reduction that applies to a whole process. See docs/04-memory-and-cpu.md for measurements.

use crate::sys::*;
use core::ffi::{c_void, CStr};

/// Allocator settings: pack the heap tightly instead of spreading it out for speed.
/// Keep in step with `LSEnvironment` in bundle.sh.
const ALLOCATOR: [(&CStr, &CStr); 3] = [
    (c"MallocSpaceEfficient", c"1"),
    (c"MallocMaxMagazines", c"1"),
    (c"LIBDISPATCH_CONTINUATION_ALLOCATOR", c"0"),
];

/// Allow everything except opening the Apple GPU driver. `ps` and `top` run as root, which macOS
/// refuses to start from a sandbox, so those two are let out of it.
const NO_GPU: &CStr = c"(version 1)(allow default)\
    (deny iokit-open (iokit-user-client-class-regex #\"^AGX\"))\
    (allow process-exec (literal \"/bin/ps\") (literal \"/usr/bin/top\") (with no-sandbox))";

/// Called once, at the start of the menu bar process. The panel inherits both parts.
pub fn prepare() {
    unsafe {
        // macOS reads these when a process starts, so the menu bar process gets them from
        // Info.plist instead; setting them here covers the panel. Do not restart the process
        // to apply them: macOS then loses track of the app and never shows its icon.
        for (name, value) in ALLOCATOR {
            setenv(name.as_ptr(), value.as_ptr(), 1);
        }
        // AppKit loads the GPU driver just in case. We never draw with it, so refuse it.
        let mut error = core::ptr::null_mut();
        sandbox_init(NO_GPU.as_ptr(), 0, &mut error);
    }
}

/// Tells the system frameworks in this process to empty their caches, as they would when
/// the Mac runs low on memory, then returns free heap pages to the OS.
pub fn purge() {
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    const CRITICAL: u64 = 4;
    unsafe {
        // Looked up at run time because it is not a public function; skipped if it ever goes away.
        let simulate = dlsym(RTLD_DEFAULT, c"cache_simulate_memory_warning_event".as_ptr());
        if !simulate.is_null() {
            let simulate: extern "C" fn(u64) = core::mem::transmute(simulate);
            simulate(CRITICAL);
        }
        malloc_zone_pressure_relief(NIL, 0);
    }
}
