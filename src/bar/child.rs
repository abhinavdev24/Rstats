//! Starting and stopping the short-lived process that shows the window or the menu.

use crate::history::clock;
use crate::panel::{CAFFEINE_CHANGED, REOPEN};
use crate::{fmt, sys::*};
use core::ffi::{c_char, c_int, c_void, CStr};
use core::ptr::null;

/// The process we last started, or 0 once it has ended.
static mut CHILD: c_int = 0;
/// Whether that process shows the window. If not, it shows a menu.
static mut IS_WINDOW: bool = false;
/// When a menu was last dismissed.
static mut MENU_ENDED: f64 = 0.0;
/// Called with the exit code of a process that wants something done.
static mut ON_REQUEST: fn(c_int) = |_| {};

/// Call once at startup. Clears away ended children, and passes on what
/// they ask for: `REOPEN` or `CAFFEINE_CHANGED`.
pub fn watch(on_request: fn(c_int)) {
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
                    if !IS_WINDOW {
                        MENU_ENDED = clock();
                    }
                    let code = status >> 8;
                    if status & 0xFF == 0 && (code == REOPEN || code == CAFFEINE_CHANGED) {
                        ON_REQUEST(code);
                    }
                }
            }
        }
    }
    unsafe {
        ON_REQUEST = on_request;
        let kind = &raw const _dispatch_source_type_signal;
        let s =
            dispatch_source_create(kind.cast(), SIGCHLD as usize, 0, (&raw const _dispatch_main_q).cast());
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
            IS_WINDOW = strcmp(role.as_ptr(), c"--panel".as_ptr()) == 0;
        }
    }
}

/// Whether the window is open.
pub fn is_open() -> bool {
    unsafe { CHILD != 0 && IS_WINDOW }
}
/// Whether the click being handled is the one that dismissed a menu.
pub fn menu_just_closed() -> bool {
    unsafe { clock() - MENU_ENDED < 0.3 }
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
