//! Keeps the Mac awake while a caffeinate session runs. macOS drops the requests by itself when
//! their time is up or when this process ends, so the Mac can never be kept awake by accident.

use crate::caffeine::Session;
use crate::history;
use crate::read::cf::cfstr;
use crate::sys::*;
use core::ptr::{addr_of_mut, null};

/// The requests that macOS is holding for us, or 0.
static mut HELD: [u32; 3] = [0; 3];

fn now() -> i64 {
    unsafe { time(core::ptr::null_mut()) }
}

/// Starts without a session: one from an earlier run ended with that process.
pub fn reset() {
    history::set_caffeine(Session::OFF);
}

/// Follows the choice that the menu has stored.
pub fn apply() {
    release();
    let session = history::caffeine();
    if !session.is_on(now()) {
        return;
    }
    let options = history::caffeine_options();
    let wanted = [
        (c"PreventUserIdleSystemSleep", true),
        (c"PreventUserIdleDisplaySleep", !options.display_may_sleep),
        (c"PreventDiskIdle", options.disks_stay_awake),
    ];
    // 0 stands for no limit.
    let seconds = session.left(now()).unwrap_or(0) as f64;
    let (name, action) = (cfstr(c"Rstats caffeinate"), cfstr(c"TimeoutActionRelease"));
    for (i, (kind, on)) in wanted.into_iter().enumerate() {
        if on {
            let kind = cfstr(kind);
            unsafe {
                let held = &raw mut HELD[i];
                IOPMAssertionCreateWithDescription(
                    kind.0,
                    name.0,
                    null(),
                    null(),
                    null(),
                    seconds,
                    action.0,
                    held,
                );
            }
        }
    }
}

fn release() {
    for id in unsafe { core::mem::take(&mut *addr_of_mut!(HELD)) } {
        if id != 0 {
            unsafe { IOPMAssertionRelease(id) };
        }
    }
}

/// Whether a session is on, and the seconds it has left if it ends. Call regularly: this also
/// clears a session that is over.
pub fn status() -> (bool, Option<i64>) {
    let session = history::caffeine();
    let on = session.is_on(now());
    if !on && session != Session::OFF {
        release();
        reset();
    }
    (on, if on { session.left(now()) } else { None })
}
