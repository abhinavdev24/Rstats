//! Type-checked access to CoreFoundation values, which is how the I/O registry returns data.

use crate::sys::*;
use core::ffi::{c_char, c_void, CStr};
use core::ptr::null;

/// A short NUL-terminated string, stored inline so no allocator is needed.
pub type Text = [c_char; 64];
pub const BLANK: Text = [0; 64];

/// Owned CF object, released on drop.
pub struct Owned(pub Cf);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}

/// A CFString for a dictionary or registry key.
pub fn cfstr(s: &CStr) -> Owned {
    Owned(unsafe { CFStringCreateWithCString(null(), s.as_ptr(), UTF8) })
}

/// Reads a CFNumber. None if `v` is missing or is something else.
pub fn number(v: Cf) -> Option<f64> {
    unsafe {
        if v.is_null() || CFGetTypeID(v) != CFNumberGetTypeID() {
            return None;
        }
        let mut n = 0i64;
        CFNumberGetValue(v, CF_NUMBER_I64, &mut n as *mut i64 as *mut c_void);
        Some(n as f64)
    }
}
/// Reads a CFBoolean. None if `v` is missing or is something else.
pub fn boolean(v: &Owned) -> Option<bool> {
    unsafe { (!v.0.is_null() && CFGetTypeID(v.0) == CFBooleanGetTypeID()).then(|| CFBooleanGetValue(v.0)) }
}
/// Copies a CFString into `out`. False if `v` is missing, is something else, or does not fit.
pub fn string(v: Cf, out: &mut Text) -> bool {
    unsafe {
        !v.is_null()
            && CFGetTypeID(v) == CFStringGetTypeID()
            && CFStringGetCString(v, out.as_mut_ptr(), out.len() as isize, UTF8)
    }
}
/// Looks up a number in a dictionary.
pub fn get(dict: &Owned, key: &CStr) -> Option<f64> {
    number(value(dict.0, cfstr(key).0))
}
/// The items of a CFArray. None at all if `v` is missing or is something else.
pub fn items(v: Cf) -> impl Iterator<Item = Cf> {
    let n = unsafe {
        if v.is_null() || CFGetTypeID(v) != CFArrayGetTypeID() {
            0
        } else {
            CFArrayGetCount(v)
        }
    };
    (0..n).map(move |i| unsafe { CFArrayGetValueAtIndex(v, i) })
}
/// Looks up any value in a dictionary. Null if it is missing or `dict` is something else.
pub fn value(dict: Cf, key: Cf) -> Cf {
    unsafe {
        if dict.is_null() || CFGetTypeID(dict) != CFDictionaryGetTypeID() {
            return null();
        }
        CFDictionaryGetValue(dict, key)
    }
}
/// The bytes of a CFData, or nothing.
pub fn bytes(v: &Owned) -> &[u8] {
    unsafe {
        if v.0.is_null() || CFGetTypeID(v.0) != CFDataGetTypeID() {
            return &[];
        }
        core::slice::from_raw_parts(CFDataGetBytePtr(v.0), CFDataGetLength(v.0) as usize)
    }
}

/// An I/O registry entry, released on drop.
pub struct Entry(pub u32);
impl Drop for Entry {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { IOObjectRelease(self.0) };
        }
    }
}
impl Entry {
    /// The first service of a class.
    pub fn service(class: &CStr) -> Option<Entry> {
        let s = unsafe { IOServiceGetMatchingService(0, IOServiceMatching(class.as_ptr())) };
        (s != 0).then_some(Entry(s))
    }
    pub fn path(path: *const c_char) -> Option<Entry> {
        let e = unsafe { IORegistryEntryFromPath(0, path) };
        (e != 0).then_some(Entry(e))
    }
    /// Reads one property. Fetching all of them would be far slower and larger.
    pub fn prop(&self, key: &CStr) -> Owned {
        Owned(unsafe { IORegistryEntryCreateCFProperty(self.0, cfstr(key).0, null(), 0) })
    }
}

/// Entries from an I/O registry iterator.
pub struct Entries(u32);
impl Entries {
    pub fn children(of: &Entry) -> Entries {
        let mut it = 0;
        unsafe { IORegistryEntryGetChildIterator(of.0, c"IOService".as_ptr(), &mut it) };
        Entries(it)
    }
}
impl Iterator for Entries {
    type Item = Entry;
    fn next(&mut self) -> Option<Entry> {
        if self.0 == 0 {
            return None;
        }
        let e = unsafe { IOIteratorNext(self.0) };
        (e != 0).then_some(Entry(e))
    }
}
impl Drop for Entries {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { IOObjectRelease(self.0) };
        }
    }
}
