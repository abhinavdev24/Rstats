//! Keeps the Mac awake with its lid closed, while a caffeinate session runs and its menu's
//! **Lid Closed** switch is on. `caffeine::Lid` has the rules for when this is safe.
//!
//! macOS has no public way to do this. We tell its power management to ignore the lid, which needs
//! no password. Unlike other requests this one outlives our process, so it is taken back at every
//! way out. After a crash or force quit, which leaves no time for that, the next start does it.

use super::awake;
use crate::caffeine::{Lid, Surroundings};
use crate::history;
use crate::read::{battery, lid_closed, tool};
use crate::{msg, sys::*};
use core::ffi::c_int;
use core::ptr::{addr_of_mut, null_mut};

/// Seconds between checks. They go on while the display is off and nothing else is measured.
const INTERVAL: f64 = 5.0;

static mut LID: Lid = Lid::NEW;
/// The connection to power management, or 0 if not opened yet.
static mut POWER: u32 = 0;
/// Whether macOS ignores the lid because of us.
static mut HELD: bool = false;
static mut TARGET: Id = NIL;
static mut TIMER: Id = NIL;

/// Call once at startup.
pub fn prepare() {
    unsafe {
        TARGET = {
            make_class(
                c"RSLid",
                c"NSObject",
                &[(c"check:", check as *const _, c"v@:@"), (c"leave:", leave as *const _, c"v@:@")],
            );
            new(c"RSLid")
        };
        if history::lid_ignored() {
            HELD = true; // left over from a run that crashed or was force quit
            ignore_lid(false);
        }
        msg![shared(c"NSNotificationCenter", c"defaultCenter"), c"addObserver:selector:name:object:",
            TARGET => Id, sel(c"leave:") => Sel, ns(c"NSApplicationWillTerminateNotification".as_ptr()) => Id,
            NIL => Id; ()];
        for signal in [SIGHUP, SIGINT, SIGTERM] {
            signal_catch(signal, stopped);
        }
    }
}

/// Follows the session and the switch. Call after either has changed.
pub fn apply() {
    let wanted = awake::status().0 && history::lid_stays_awake();
    unsafe {
        if wanted && TIMER.is_null() {
            LID = Lid::NEW;
            TIMER = msg![repeat(TARGET, c"check:", INTERVAL), c"retain"; Id];
        } else if !wanted && !TIMER.is_null() {
            msg![TIMER, c"invalidate"; ()];
            msg![TIMER, c"release"; ()];
            TIMER = NIL;
        }
    }
    if wanted {
        look();
    } else if unsafe { HELD } {
        ignore_lid(false);
    }
}

extern "C" fn check(_: Id, _: Sel, _: Id) {
    apply(); // also notices the end of the session
}

fn look() {
    let Some(closed) = lid_closed() else { return };
    let status = battery::Battery::open().and_then(|b| b.status()).unwrap_or_default();
    let around = Surroundings { closed, plugged: status.external, percent: status.percent, hot: is_hot() };
    let step = unsafe { (*addr_of_mut!(LID)).step(around) };
    // Repeated each time: macOS may forget it when a charger or display comes or goes.
    if step.stay_awake || unsafe { HELD } {
        ignore_lid(step.stay_awake);
    }
    // Nobody can see it, and it would only heat up.
    if step.just_closed && !has_other_display() {
        tool::run(&[c"/usr/bin/pmset", c"displaysleepnow"]);
    }
}

/// Whether macOS is slowing the Mac down because of its temperature.
fn is_hot() -> bool {
    const SERIOUS: isize = 2;
    msg![shared(c"NSProcessInfo", c"processInfo"), c"thermalState"; isize] >= SERIOUS
}

fn has_other_display() -> bool {
    let (mut ids, mut count) = ([0u32; 8], 0);
    unsafe {
        CGGetOnlineDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count);
        ids[..count.min(8) as usize].iter().any(|id| CGDisplayIsBuiltin(*id) == 0)
    }
}

fn ignore_lid(on: bool) {
    unsafe {
        if POWER == 0 {
            POWER = IOPMFindPowerManagement(0);
        }
        if on {
            // Noted first: if this process dies in between, the next start still puts it right.
            history::set_lid_ignored(true);
        }
        // If macOS refuses, nothing has changed, and the next check tries again.
        if tell_power_management(on) {
            HELD = on;
        }
        history::set_lid_ignored(HELD);
    }
}
/// Returns whether macOS accepted it. Safe to call from a signal handler once `POWER` is set.
unsafe fn tell_power_management(on: bool) -> bool {
    /// `kPMSetClamshellSleepState` in the source of macOS.
    const SET_CLAMSHELL_SLEEP_STATE: u32 = 12;
    let ignore = on as u64;
    IOConnectCallScalarMethod(POWER, SET_CLAMSHELL_SLEEP_STATE, &ignore, 1, null_mut(), null_mut()) == 0
}

extern "C" fn leave(_: Id, _: Sel, _: Id) {
    if unsafe { HELD } {
        ignore_lid(false);
    }
}
extern "C" fn stopped(_: c_int) {
    unsafe {
        if HELD {
            tell_power_management(false);
            history::set_lid_ignored(false);
        }
        _exit(0)
    }
}
