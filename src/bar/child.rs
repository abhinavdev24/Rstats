//! Starting and stopping the short-lived process that shows the window or the menu.

use crate::panel::REOPEN;
use crate::{fmt, sys::*};
use core::ffi::{c_char, c_int, c_void, CStr};
use core::ptr::null;

/// The process we last started, or 0 once it has ended.
static mut CHILD: c_int = 0;
/// Called when the window asks to be started again.
static mut ON_REOPEN: fn() = || {};

/// Call once at startup. Clears away ended children, and notices when a window wants a successor.
pub fn watch(on_reopen: fn()) {
    extern "C" fn ended(_: *mut c_void) {
        let mut status = 0;
        unsafe {
            loop {
                let pid = waitpid(-1, &mut status, WNOHANG);
                if pid <= 0 {
                    break;
                }
                if pid == CHILD {
                    CHILD = 0;
                    if status == REOPEN << 8 {
                        ON_REOPEN();
                    }
                }
            }
        }
    }
    unsafe {
        ON_REOPEN = on_reopen;
        let kind = &raw const _dispatch_source_type_signal;
        let s = dispatch_source_create(
            kind.cast(),
            SIGCHLD as usize,
            0,
            (&raw const _dispatch_main_q).cast(),
        );
        dispatch_source_set_event_handler_f(s, ended);
        dispatch_resume(s);
    }
}

/// Runs this same binary in another role (see main.rs), telling it where the icon is on screen.
pub fn open(role: &CStr, tab: u32, icon: Rect) {
    unsafe {
        let mut path = [0 as c_char; 1024];
        let mut size = path.len() as u32;
        if _NSGetExecutablePath(path.as_mut_ptr(), &mut size) != 0 {
            return;
        }
        let tab = fmt!(c"%d", tab);
        let (x, y) = (fmt!(c"%f", icon.x), fmt!(c"%f", icon.y));
        let (w, h) = (fmt!(c"%f", icon.w), fmt!(c"%f", icon.h));
        let argv = [path.as_ptr(), role.as_ptr(), tab.p(), x.p(), y.p(), w.p(), h.p(), null()];
        let mut pid = 0;
        if posix_spawn(&mut pid, path.as_ptr(), null(), null(), argv.as_ptr(), environ) == 0 {
            CHILD = pid;
        }
    }
}

pub fn is_open() -> bool {
    unsafe { CHILD != 0 }
}

pub fn close() {
    send(SIGTERM);
    unsafe { CHILD = 0 };
}

/// Tells the window to look at which tab is wanted.
pub fn change_tab() {
    send(SIGUSR1);
}

fn send(signal: c_int) {
    unsafe {
        if CHILD != 0 {
            kill(CHILD, signal);
        }
    }
}
