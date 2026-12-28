//! A thin layer over the Objective-C runtime: messages, classes, strings and blocks.

use super::ffi::*;
use super::{Id, Sel, NIL};
use core::ffi::{c_char, c_void, CStr};

/// Looks up a selector (method name).
pub fn sel(name: &CStr) -> Sel {
    unsafe { sel_registerName(name.as_ptr()) }
}
/// Looks up a class by name.
pub fn cls(name: &CStr) -> Id {
    unsafe { objc_getClass(name.as_ptr()) }
}

/// Sends an Objective-C message. Argument and return types are spelled out because the
/// compiler cannot check them against AppKit's headers.
///
/// `msg![receiver, c"selector:", value => Type, ...; ReturnType]`
#[macro_export]
macro_rules! msg {
    ($o:expr, $s:literal $(, $a:expr => $t:ty)* ; $r:ty) => {{
        #[allow(unused_unsafe)]
        unsafe {
            let f: extern "C" fn($crate::sys::Id, $crate::sys::Sel $(, $t)*) -> $r =
                core::mem::transmute($crate::sys::objc_msgSend as *const ());
            f($o, $crate::sys::sel($s) $(, $a)*)
        }
    }};
}

/// `[[Class alloc] init]`, owned by the caller.
pub fn new(class: &CStr) -> Id {
    msg![cls(class), c"new"; Id]
}

/// Autoreleased NSString.
pub fn ns(s: *const c_char) -> Id {
    msg![cls(c"NSString"), c"stringWithUTF8String:", s => *const c_char; Id]
}

/// Selector, implementation, and Objective-C type encoding.
pub type Method = (&'static CStr, *const c_void, &'static CStr);
/// Defines a new Objective-C class with the given methods.
pub fn make_class(name: &CStr, sup: &CStr, methods: &[Method]) -> Id {
    unsafe {
        let c = objc_allocateClassPair(cls(sup), name.as_ptr(), 0);
        for (s, imp, types) in methods {
            class_addMethod(c, sel(s), *imp, types.as_ptr());
        }
        objc_registerClassPair(c);
        c
    }
}

/// A capture-less Objective-C block.
#[repr(C)]
pub struct Block {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: *const c_void,
    desc: *const [usize; 2],
}
static BLOCK_DESC: [usize; 2] = [0, core::mem::size_of::<Block>()];
impl Block {
    pub fn new(invoke: *const c_void) -> Block {
        Block {
            isa: &raw const _NSConcreteGlobalBlock as *const c_void,
            flags: 1 << 28, // BLOCK_IS_GLOBAL
            reserved: 0,
            invoke,
            desc: &BLOCK_DESC,
        }
    }
}

/// `[class selector]` for the many class methods that take nothing and return an object.
pub fn shared(class: &CStr, selector: &CStr) -> Id {
    unsafe {
        let send: extern "C" fn(Id, Sel) -> Id = core::mem::transmute(objc_msgSend as *const ());
        send(cls(class), sel(selector))
    }
}

/// An autoreleased NSArray.
pub fn array(items: &[Id]) -> Id {
    msg![cls(c"NSArray"), c"arrayWithObjects:count:", items.as_ptr() => *const Id, items.len() => usize; Id]
}

/// An autoreleased NSDictionary with two entries, which is all that text attributes need.
pub fn dictionary(keys: [Id; 2], values: [Id; 2]) -> Id {
    msg![cls(c"NSDictionary"), c"dictionaryWithObjects:forKeys:count:",
        values.as_ptr() => *const Id, keys.as_ptr() => *const Id, 2 => usize; Id]
}

/// Runs `action` on `target` after a delay, replacing any such call already waiting.
pub fn perform_later(target: Id, action: &CStr, seconds: f64) {
    let action = sel(action);
    msg![cls(c"NSObject"), c"cancelPreviousPerformRequestsWithTarget:selector:object:",
        target => Id, action => Sel, NIL => Id; ()];
    msg![target, c"performSelector:withObject:afterDelay:", action => Sel, NIL => Id, seconds => f64; ()];
}

/// Calls `action` on `target` every `seconds`. Returns the timer.
pub fn repeat(target: Id, action: &CStr, seconds: f64) -> Id {
    msg![cls(c"NSTimer"), c"scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:",
        seconds => f64, target => Id, sel(action) => Sel, NIL => Id, true => bool; Id]
}

/// Calls `f(context)` on the main thread whenever `fd` has data. The file is closed when this ends.
pub fn watch(fd: i32, context: usize, f: extern "C" fn(*mut c_void)) -> Id {
    unsafe {
        let kind = &raw const _dispatch_source_type_read;
        let s = dispatch_source_create(kind.cast(), fd as usize, 0, (&raw const _dispatch_main_q).cast());
        dispatch_set_context(s, context as *mut c_void);
        dispatch_source_set_event_handler_f(s, f);
        dispatch_resume(s);
        s
    }
}

/// Ends `watch`, and closes its file as soon as that is safe.
pub fn unwatch(source: Id) {
    extern "C" fn close_file(fd: *mut c_void) {
        unsafe { close(fd as usize as i32) };
    }
    unsafe {
        // From here on only the cancel handler runs, so the context can carry the file instead.
        let fd = dispatch_source_get_handle(source);
        dispatch_set_context(source, fd as *mut c_void);
        dispatch_source_set_cancel_handler_f(source, close_file);
        dispatch_source_cancel(source);
        dispatch_release(source);
    }
}
