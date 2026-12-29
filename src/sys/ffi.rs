//! Hand-written declarations of the C functions and constants this app uses, one block per
//! library. Signatures follow Apple's headers; nothing here has behaviour of its own.
#![allow(non_upper_case_globals)]

use super::{Cf, Id, Rect, Sel};
use core::ffi::{c_char, c_int, c_void};

/// From <signal.h>.
pub const SIGKILL: c_int = 9;
pub const SIGTERM: c_int = 15;
pub const SIGHUP: c_int = 1;
pub const SIGINT: c_int = 2;
pub const SIGCHLD: c_int = 20;
pub const SIGUSR1: c_int = 30;
/// From <sys/wait.h>.
pub const WNOHANG: c_int = 1;
/// `kCFStringEncodingUTF8`
pub const UTF8: u32 = 0x0800_0100;
/// `kCFNumberSInt64Type`
pub const CF_NUMBER_I64: isize = 4;

/// `struct tm`: a moment in the local calendar.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Tm {
    pub second: c_int,
    pub minute: c_int,
    pub hour: c_int,
    pub day: c_int,
    pub month: c_int,
    pub year: c_int,
    /// Days since Sunday.
    pub weekday: c_int,
    pub day_of_year: c_int,
    /// -1 lets `mktime` find out.
    pub daylight_saving: c_int,
    pub offset: isize,
    pub zone: *const c_char,
}
impl Default for Tm {
    fn default() -> Tm {
        unsafe { core::mem::zeroed() }
    }
}

#[link(name = "objc")]
extern "C" {
    pub fn objc_msgSend();
    pub fn objc_getClass(name: *const c_char) -> Id;
    pub fn sel_registerName(name: *const c_char) -> Sel;
    pub fn objc_allocateClassPair(sup: Id, name: *const c_char, extra: usize) -> Id;
    pub fn objc_registerClassPair(cls: Id);
    pub fn class_getInstanceMethod(cls: Id, sel: Sel) -> Id;
    pub fn method_getTypeEncoding(method: Id) -> *const c_char;
    pub fn method_setImplementation(method: Id, imp: *const c_void) -> *const c_void;
    pub fn class_addMethod(cls: Id, sel: Sel, imp: *const c_void, types: *const c_char) -> bool;
    pub fn objc_autoreleasePoolPush() -> Id;
    pub fn objc_autoreleasePoolPop(pool: Id);
}

#[link(name = "System")]
extern "C" {
    pub static mach_task_self_: u32;
    pub static environ: *const *const c_char;
    pub fn snprintf(buf: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
    pub fn atof(s: *const c_char) -> f64;
    pub fn strcmp(a: *const c_char, b: *const c_char) -> c_int;
    pub fn _exit(code: c_int) -> !;
    pub fn getppid() -> c_int;
    pub fn getpid() -> c_int;
    pub fn kill(pid: c_int, sig: c_int) -> c_int;
    pub fn usleep(microseconds: u32) -> c_int;
    pub fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    /// `handler` is an address, or 1 to ignore the signal.
    fn signal(sig: c_int, handler: usize) -> usize;
    pub fn _NSGetExecutablePath(buf: *mut c_char, size: *mut u32) -> c_int;
    pub fn posix_spawn(
        pid: *mut c_int,
        path: *const c_char,
        actions: *const c_void,
        attr: *const c_void,
        argv: *const *const c_char,
        envp: *const *const c_char,
    ) -> c_int;
    pub fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    pub static _NSConcreteGlobalBlock: [*const c_void; 32];
    pub fn getenv(name: *const c_char) -> *const c_char;
    pub fn setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int;
    pub fn sandbox_init(profile: *const c_char, flags: u64, err: *mut *mut c_char) -> c_int;
    pub fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    pub fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    #[cfg(debug_assertions)]
    pub fn dprintf(fd: c_int, fmt: *const c_char, ...) -> c_int;
}

/// Calls `f` for a signal. Processes that we start are not affected, unlike with `signal_ignore`.
pub unsafe fn signal_catch(sig: c_int, f: extern "C" fn(c_int)) {
    signal(sig, f as *const () as usize);
}
pub unsafe fn signal_ignore(sig: c_int) {
    signal(sig, 1);
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub static kCFRunLoopCommonModes: Cf;
    pub fn CFRelease(o: Cf);
    pub fn CFGetTypeID(o: Cf) -> usize;
    pub fn CFNumberGetTypeID() -> usize;
    pub fn CFBooleanGetTypeID() -> usize;
    pub fn CFStringGetTypeID() -> usize;
    pub fn CFDictionaryGetTypeID() -> usize;
    pub fn CFNumberGetValue(n: Cf, kind: isize, out: *mut c_void) -> bool;
    pub fn CFBooleanGetValue(b: Cf) -> bool;
    pub fn CFStringCreateWithCString(a: Cf, s: *const c_char, enc: u32) -> Cf;
    pub fn CFStringGetCString(s: Cf, buf: *mut c_char, n: isize, enc: u32) -> bool;
    pub fn CFDictionaryGetValue(d: Cf, k: Cf) -> Cf;
    pub fn CFArrayGetCount(a: Cf) -> isize;
    pub fn CFArrayGetValueAtIndex(a: Cf, i: isize) -> Cf;
    pub fn CFRunLoopGetMain() -> Id;
    pub fn CFRunLoopAddSource(rl: Id, src: Cf, mode: Cf);
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    pub fn IOServiceMatching(name: *const c_char) -> Cf;
    pub fn IOServiceGetMatchingService(port: u32, matching: Cf) -> u32;
    pub fn IOObjectRelease(o: u32) -> c_int;
    pub fn IORegistryEntryCreateCFProperty(e: u32, key: Cf, a: Cf, opts: u32) -> Cf;
    pub fn IOServiceOpen(s: u32, task: u32, kind: u32, conn: *mut u32) -> c_int;
    pub fn IOServiceClose(conn: u32) -> c_int;
    pub fn IOConnectCallStructMethod(
        c: u32,
        sel: u32,
        i: *const c_void,
        il: usize,
        o: *mut c_void,
        ol: *mut usize,
    ) -> c_int;
    /// Type, name, details, readable reason, path to translations, seconds, action, and the new ID.
    pub fn IOPMAssertionCreateWithDescription(
        kind: Cf,
        name: Cf,
        details: Cf,
        reason: Cf,
        translations: Cf,
        seconds: f64,
        action: Cf,
        id: *mut u32,
    ) -> c_int;
    pub fn IOPMAssertionRelease(id: u32) -> c_int;
    pub fn IOPMFindPowerManagement(port: u32) -> u32;
    pub fn IOConnectCallScalarMethod(
        conn: u32,
        method: u32,
        input: *const u64,
        inputs: u32,
        output: *mut u64,
        outputs: *mut u32,
    ) -> c_int;
    pub fn IOPSNotificationCreateRunLoopSource(cb: extern "C" fn(*mut c_void), ctx: *mut c_void) -> Cf;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    pub static kCGColorSpaceSRGB: Cf;
    pub static kCGColorSpaceGenericGrayGamma2_2: Cf;
    pub fn CGColorSpaceCreateWithName(name: Cf) -> Id;
    pub fn CGColorCreateGenericGrayGamma2_2(white: f64, alpha: f64) -> Id;
    pub fn CGColorCreateSRGB(r: f64, g: f64, b: f64, a: f64) -> Id;
    pub fn CGPathCreateMutable() -> Id;
    pub fn CGPathCreateWithRoundedRect(r: Rect, rx: f64, ry: f64, m: Cf) -> Id;
    pub fn CGPathMoveToPoint(p: Id, m: Cf, x: f64, y: f64);
    pub fn CGPathAddLineToPoint(p: Id, m: Cf, x: f64, y: f64);
    pub fn CGPathAddCurveToPoint(p: Id, m: Cf, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64);
    pub fn CGPathCloseSubpath(p: Id);
    pub fn CGBitmapContextCreate(
        data: Id,
        w: usize,
        h: usize,
        bits: usize,
        row: usize,
        space: Id,
        info: u32,
    ) -> Id;
    pub fn CGBitmapContextCreateImage(c: Id) -> Id;
    pub fn CGContextClearRect(c: Id, r: Rect);
    pub fn CGContextFillRect(c: Id, r: Rect);
    pub fn CGContextClipToRect(c: Id, r: Rect);
    pub fn CGContextSaveGState(c: Id);
    pub fn CGContextRestoreGState(c: Id);
    pub fn CGContextTranslateCTM(c: Id, x: f64, y: f64);
    pub fn CGContextScaleCTM(c: Id, x: f64, y: f64);
    pub fn CGContextSetFillColorWithColor(c: Id, color: Id);
    pub fn CGContextSetStrokeColorWithColor(c: Id, color: Id);
    pub fn CGContextSetLineWidth(c: Id, w: f64);
    pub fn CGContextSetLineCap(c: Id, cap: i32);
    pub fn CGContextSetLineJoin(c: Id, join: i32);
    pub fn CGContextMoveToPoint(c: Id, x: f64, y: f64);
    pub fn CGContextAddLineToPoint(c: Id, x: f64, y: f64);
    pub fn CGContextAddQuadCurveToPoint(c: Id, cx: f64, cy: f64, x: f64, y: f64);
    pub fn CGContextAddArc(c: Id, x: f64, y: f64, r: f64, from: f64, to: f64, clockwise: c_int);
    pub fn CGContextAddPath(c: Id, p: Id);
    pub fn CGContextFillPath(c: Id);
    pub fn CGContextStrokePath(c: Id);
    pub fn CGContextSetTextPosition(c: Id, x: f64, y: f64);
    #[cfg(debug_assertions)]
    pub fn CGWindowListCreateImage(bounds: Rect, option: u32, window: u32, image: u32) -> Id;
}

#[link(name = "CoreText", kind = "framework")]
extern "C" {
    pub static kCTFontAttributeName: Id;
    pub static kCTForegroundColorAttributeName: Id;
    pub fn CTLineCreateWithAttributedString(s: Id) -> Cf;
    pub fn CTLineGetTypographicBounds(l: Cf, ascent: *mut f64, descent: *mut f64, leading: *const f64)
        -> f64;
    pub fn CTLineDraw(l: Cf, c: Id);
}

#[link(name = "QuartzCore", kind = "framework")]
extern "C" {}

#[link(name = "AppKit", kind = "framework")]
extern "C" {
    pub static NSFontAttributeName: Id;
    pub static NSForegroundColorAttributeName: Id;
    pub static NSWorkspaceApplicationKey: Id;
    pub static NSWorkspaceScreensDidSleepNotification: Id;
    pub static NSWorkspaceScreensDidWakeNotification: Id;
    pub static NSWorkspaceDidActivateApplicationNotification: Id;
    pub static NSWorkspaceActiveSpaceDidChangeNotification: Id;
}

#[link(name = "IOSurface", kind = "framework")]
extern "C" {
    pub static kIOSurfaceWidth: Id;
    pub static kIOSurfaceHeight: Id;
    pub static kIOSurfaceBytesPerElement: Id;
    pub static kIOSurfacePixelFormat: Id;
    pub fn IOSurfaceCreate(properties: Id) -> Id;
    pub fn IOSurfaceLock(s: Id, options: u32, seed: *mut u32) -> c_int;
    pub fn IOSurfaceUnlock(s: Id, options: u32, seed: *mut u32) -> c_int;
    pub fn IOSurfaceGetBaseAddress(s: Id) -> Id;
    pub fn IOSurfaceGetBytesPerRow(s: Id) -> usize;
}

/// `CLOCK_MONOTONIC_RAW`: keeps counting while the Mac sleeps.
pub const CLOCK_MONOTONIC: c_int = 4;

#[link(name = "System")]
extern "C" {
    pub fn clock_gettime_nsec_np(clock: c_int) -> u64;
    pub fn time(out: *mut i64) -> i64;
    pub fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    pub fn mktime(tm: *mut Tm) -> i64;
    pub fn strstr(text: *const c_char, part: *const c_char) -> *const c_char;

    // Files and memory.
    pub fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    pub fn close(fd: c_int) -> c_int;
    pub fn read(fd: c_int, buf: *mut c_void, n: usize) -> isize;
    pub fn ftruncate(fd: c_int, size: i64) -> c_int;
    pub fn mkdir(path: *const c_char, mode: u16) -> c_int;
    pub fn mmap(at: *mut c_void, n: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;

    // System totals.
    pub fn mach_host_self() -> u32;
    pub fn host_statistics(host: u32, flavor: c_int, out: *mut u32, count: *mut u32) -> c_int;
    pub fn host_statistics64(host: u32, flavor: c_int, out: *mut u32, count: *mut u32) -> c_int;
    pub fn host_processor_info(
        host: u32,
        flavor: c_int,
        cpus: *mut u32,
        info: *mut *mut u32,
        count: *mut u32,
    ) -> c_int;
    pub fn vm_deallocate(task: u32, address: usize, size: usize) -> c_int;
    pub fn sysctl(
        mib: *const c_int,
        n: u32,
        old: *mut c_void,
        old_len: *mut usize,
        new: *const c_void,
        new_len: usize,
    ) -> c_int;
    pub fn sysctlbyname(
        name: *const c_char,
        old: *mut c_void,
        old_len: *mut usize,
        new: *const c_void,
        new_len: usize,
    ) -> c_int;

    // Processes.
    pub fn proc_listallpids(buf: *mut c_int, bytes: c_int) -> c_int;
    pub fn proc_pid_rusage(pid: c_int, flavor: c_int, out: *mut u64) -> c_int;
    pub fn proc_pidpath(pid: c_int, buf: *mut c_char, n: u32) -> c_int;
    pub fn proc_name(pid: c_int, buf: *mut c_char, n: u32) -> c_int;
    pub fn pipe(fds: *mut c_int) -> c_int;
    pub fn posix_spawn_file_actions_init(a: *mut *mut c_void) -> c_int;
    pub fn posix_spawn_file_actions_destroy(a: *mut *mut c_void) -> c_int;
    pub fn posix_spawn_file_actions_adddup2(a: *mut *mut c_void, from: c_int, to: c_int) -> c_int;
    pub fn posix_spawn_file_actions_addopen(
        a: *mut *mut c_void,
        fd: c_int,
        path: *const c_char,
        flags: c_int,
        mode: u16,
    ) -> c_int;
    pub fn posix_spawnattr_init(a: *mut *mut c_void) -> c_int;
    pub fn posix_spawnattr_destroy(a: *mut *mut c_void) -> c_int;
    pub fn posix_spawnattr_setflags(a: *mut *mut c_void, flags: i16) -> c_int;
    pub fn posix_spawnattr_setsigdefault(a: *mut *mut c_void, set: *const u32) -> c_int;

    // Network.
    pub fn if_nametoindex(name: *const c_char) -> u32;
    pub fn getifaddrs(out: *mut *mut c_void) -> c_int;
    pub fn freeifaddrs(list: *mut c_void);
    pub fn inet_ntop(family: c_int, addr: *const c_void, out: *mut c_char, n: u32) -> *const c_char;
    pub fn socket(family: c_int, kind: c_int, protocol: c_int) -> c_int;
    pub fn sendto(fd: c_int, b: *const c_void, n: usize, flags: c_int, to: *const c_void, tl: u32) -> isize;

    // Dispatch, through its plain C functions.
    pub static _dispatch_main_q: [u8; 64];
    pub static _dispatch_source_type_read: [u8; 64];
    pub static _dispatch_source_type_signal: [u8; 64];
    pub fn dispatch_source_create(
        kind: *const c_void,
        handle: usize,
        mask: usize,
        queue: *const c_void,
    ) -> Id;
    pub fn dispatch_set_context(o: Id, context: *mut c_void);
    pub fn dispatch_source_set_event_handler_f(s: Id, f: extern "C" fn(*mut c_void));
    pub fn dispatch_source_set_cancel_handler_f(s: Id, f: extern "C" fn(*mut c_void));
    pub fn dispatch_source_get_handle(s: Id) -> usize;
    pub fn dispatch_source_cancel(s: Id);
    pub fn dispatch_resume(o: Id);
    pub fn dispatch_release(o: Id);
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    pub fn IOIteratorNext(it: u32) -> u32;
    pub fn IORegistryEntryGetChildIterator(e: u32, plane: *const c_char, out: *mut u32) -> c_int;
    pub fn IORegistryEntryGetRegistryEntryID(e: u32, id: *mut u64) -> c_int;
    pub fn IORegistryEntryFromPath(port: u32, path: *const c_char) -> u32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub fn CFArrayGetTypeID() -> usize;
    pub fn CFStringHasPrefix(s: Cf, prefix: Cf) -> bool;
    pub fn CFDataGetTypeID() -> usize;
    pub fn CFDataGetBytePtr(d: Cf) -> *const u8;
    pub fn CFDataGetLength(d: Cf) -> isize;
    pub fn CFDictionaryCreateMutableCopy(a: Cf, capacity: isize, d: Cf) -> Cf;
}

// Private, but stable since macOS 11, and used by Apple's powermetrics.
#[link(name = "IOReport")]
extern "C" {
    pub fn IOReportCopyChannelsInGroup(group: Cf, subgroup: Cf, a: u64, b: u64, c: u64) -> Cf;
    pub fn IOReportCreateSubscription(a: Cf, channels: Cf, out: *mut Cf, id: u64, b: Cf) -> Cf;
    pub fn IOReportCreateSamples(subscription: Cf, channels: Cf, a: Cf) -> Cf;
    pub fn IOReportCreateSamplesDelta(old: Cf, new: Cf, a: Cf) -> Cf;
    pub fn IOReportChannelGetChannelName(c: Cf) -> Cf;
    pub fn IOReportChannelGetUnitLabel(c: Cf) -> Cf;
    pub fn IOReportSimpleGetIntegerValue(c: Cf, a: c_int) -> i64;
    pub fn IOReportStateGetCount(c: Cf) -> c_int;
    pub fn IOReportStateGetNameForIndex(c: Cf, i: c_int) -> Cf;
    pub fn IOReportStateGetResidency(c: Cf, i: c_int) -> i64;
}

#[link(name = "SystemConfiguration", kind = "framework")]
extern "C" {
    pub fn SCDynamicStoreCopyValue(store: Cf, key: Cf) -> Cf;
    pub fn SCNetworkInterfaceCopyAll() -> Cf;
    pub fn SCNetworkInterfaceGetBSDName(i: Cf) -> Cf;
    pub fn SCNetworkInterfaceGetLocalizedDisplayName(i: Cf) -> Cf;
    pub fn SCNetworkInterfaceGetHardwareAddressString(i: Cf) -> Cf;
}

/// `CFRange`: where to start, and how many.
#[repr(C)]
pub struct Range(pub isize, pub isize);

/// `CGAffineTransform`: a, b, c, d, tx, ty.
pub type Transform = [f64; 6];

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    pub fn CGPathAddPath(p: Id, m: *const Transform, other: Id);
    pub fn CGPathAddRoundedRect(p: Id, m: Cf, r: Rect, rx: f64, ry: f64);
    pub fn CGPathAddArc(p: Id, m: Cf, x: f64, y: f64, r: f64, from: f64, to: f64, clockwise: bool);
    pub fn CGPathCreateCopyByStrokingPath(p: Id, m: Cf, width: f64, cap: i32, join: i32, limit: f64) -> Id;
    pub fn CGContextDrawImage(c: Id, r: Rect, image: Id);
    pub fn CGContextSetInterpolationQuality(c: Id, q: i32);
    pub fn CGContextSetBlendMode(c: Id, mode: i32);
    pub fn CGGetOnlineDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    pub fn CGDisplayIsBuiltin(id: u32) -> u32;
}

#[link(name = "CoreText", kind = "framework")]
extern "C" {
    pub fn CTLineGetGlyphRuns(l: Cf) -> Cf;
    pub fn CTLineCreateTruncatedLine(l: Cf, width: f64, kind: u32, token: Cf) -> Cf;
    pub fn CTRunGetGlyphCount(r: Cf) -> isize;
    pub fn CTRunGetGlyphs(r: Cf, range: Range, out: *mut u16);
    pub fn CTRunGetPositions(r: Cf, range: Range, out: *mut super::Point);
    pub fn CTRunGetAttributes(r: Cf) -> Cf;
    pub fn CTFontCreatePathForGlyph(font: Cf, glyph: u16, m: Cf) -> Id;
}
