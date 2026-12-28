//! Everything needed to talk to macOS without crates: shared types, raw bindings (`ffi`),
//! Objective-C helpers (`objc`) and C-string formatting.

mod ffi;
mod objc;

pub use ffi::*;
pub use objc::*;

use core::ffi::{c_char, c_void};

#[cfg(not(target_arch = "aarch64"))]
compile_error!("rstats supports Apple Silicon only (objc_msgSend struct returns differ on x86_64)");

/// An Objective-C object, or a CoreGraphics object that this code treats like one.
pub type Id = *mut c_void;
/// A selector (method name).
pub type Sel = *const c_void;
/// A CoreFoundation object.
pub type Cf = *const c_void;
pub const NIL: Id = core::ptr::null_mut();

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Size {
    pub w: f64,
    pub h: f64,
}
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
pub const fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

/// Small NUL-terminated formatting buffer (snprintf is far smaller than core::fmt).
pub struct Buf(pub [c_char; 96]);
impl Buf {
    pub fn p(&self) -> *const c_char {
        self.0.as_ptr()
    }
}
#[macro_export]
macro_rules! fmt {
    ($f:literal $(, $a:expr)*) => {{
        let mut b = $crate::sys::Buf([0; 96]);
        #[allow(unused_unsafe)]
        unsafe { $crate::sys::snprintf(b.0.as_mut_ptr(), 96, $f.as_ptr() $(, $a)*); }
        b
    }};
}
