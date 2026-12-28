//! The menu behind the coffee cup: how long to keep the Mac awake.

use super::menu::Menu;
use crate::caffeine::{long, next_time, Choice, Session, LENGTHS};
use crate::history::{self, CaffeineOptions};
use crate::read::procs;
use crate::{fmt, msg, sys::*};
use core::ffi::{c_void, CStr};

// Tags of the items. The lengths use their own minutes, which start at 10.
const FOREVER: isize = 1;
const UNTIL: isize = 2;
const STOP: isize = 3;
const DISPLAY: isize = 4;
const DISKS: isize = 5;

/// The tag of the clicked item, or 0.
static mut PICKED: isize = 0;
/// The checked item and its name, whose remaining time counts down while the menu is open.
static mut CURRENT: (Id, &CStr) = (NIL, c"");

fn now() -> i64 {
    unsafe { time(core::ptr::null_mut()) }
}

/// Shows the menu below the cup. Returns whether anything was changed.
pub fn show(cup: Rect) -> bool {
    let session = history::caffeine();
    let on = session.is_on(now());
    let menu = Menu::new(
        c"RSCaffeine",
        &[(c"pick:", pick as *const c_void, c"v@:@"), (c"count:", count as *const c_void, c"v@:@")],
    );
    let add = |menu: &Menu, title: &'static CStr, tag: isize, checked: bool| {
        let item = menu.add(title, c"pick:", c"");
        msg![item, c"setTag:", tag => isize; ()];
        msg![item, c"setState:", checked as isize => isize; ()];
        if checked {
            unsafe { CURRENT = (item, title) };
        }
        item
    };

    let others = procs::count_named(c"caffeinate");
    if others > 0 {
        let item = menu.note(c"External caffeination");
        let plural = if others == 1 { c"" } else { c"es" };
        set_title(item, c"External caffeination", fmt!(c"%d process%s", others, plural.as_ptr()));
    }
    let options = history::caffeine_options();
    let future = menu.submenu(c"Options for Future Sessions");
    add(&future, c"Keep Display On", DISPLAY, !options.display_may_sleep);
    add(&future, c"Keep Disks Awake", DISKS, options.disks_stay_awake);
    unsafe { CURRENT = (NIL, c"") }; // options do not count down
    menu.separator();

    menu.note(c"Caffeinate");
    let chosen = |c: Choice| on && session.choice == c;
    add(&menu, c"Indefinitely", FOREVER, chosen(Choice::Forever));
    for (minutes, title) in LENGTHS {
        add(&menu, title, minutes as isize, chosen(Choice::Minutes(minutes)));
    }
    menu.separator();
    add(&menu, c"Until…", UNTIL, chosen(Choice::Until));
    if on {
        add(&menu, c"Stop Caffeinate", STOP, false);
    }

    count(NIL, core::ptr::null(), NIL);
    // An ordinary timer would stand still while a menu is open.
    let timer = msg![cls(c"NSTimer"), c"timerWithTimeInterval:target:selector:userInfo:repeats:",
        1.0 => f64, menu.target => Id, sel(c"count:") => Sel, NIL => Id, true => bool; Id];
    msg![shared(c"NSRunLoop", c"currentRunLoop"), c"addTimer:forMode:",
        timer => Id, ns(c"kCFRunLoopCommonModes".as_ptr()) => Id; ()];
    super::debug::menu_opened();
    menu.show(cup);
    msg![timer, c"invalidate"; ()];
    act(unsafe { PICKED }, options)
}

/// Carries out a click, once the menu is gone.
fn act(tag: isize, mut options: CaffeineOptions) -> bool {
    let choice = match tag {
        0 => return false,
        DISPLAY | DISKS => {
            if tag == DISPLAY {
                options.display_may_sleep = !options.display_may_sleep;
            } else {
                options.disks_stay_awake = !options.disks_stay_awake;
            }
            history::set_caffeine_options(options);
            return false; // a running session stays as it is
        }
        STOP => Choice::Off,
        FOREVER => Choice::Forever,
        UNTIL => {
            let Some(end) = ask_for_time() else { return false };
            history::set_caffeine(Session { choice: Choice::Until, end });
            return true;
        }
        minutes => Choice::Minutes(minutes as u32),
    };
    history::set_caffeine(Session::start(choice, now()));
    true
}

extern "C" fn pick(_: Id, _: Sel, item: Id) {
    unsafe { PICKED = msg![item, c"tag"; isize] };
}

/// Updates the time next to the checked item.
extern "C" fn count(_: Id, _: Sel, _: Id) {
    let (item, title) = unsafe { CURRENT };
    if let Some(left) = history::caffeine().left(now()).filter(|_| !item.is_null()) {
        set_title(item, title, fmt!(c"%s remain", long(left).p()));
    }
}

/// Gives an item a title followed by a gray detail.
fn set_title(item: Id, title: &CStr, detail: Buf) {
    let font = msg![cls(c"NSFont"), c"menuFontOfSize:", 0.0 => f64; Id];
    let gray = shared(c"NSColor", c"secondaryLabelColor");
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let plain = msg![cls(c"NSDictionary"), c"dictionaryWithObject:forKey:", font => Id, keys[0] => Id; Id];
    let text = msg![msg![cls(c"NSMutableAttributedString"), c"alloc"; Id], c"initWithString:attributes:",
        ns(title.as_ptr()) => Id, plain => Id; Id];
    let detail = msg![msg![cls(c"NSAttributedString"), c"alloc"; Id], c"initWithString:attributes:",
        ns(fmt!(c" %s", detail.p()).p()) => Id, dictionary(keys, [font, gray]) => Id; Id];
    msg![text, c"appendAttributedString:", detail => Id; ()];
    msg![item, c"setAttributedTitle:", text => Id; ()];
    msg![text, c"release"; ()];
    msg![detail, c"release"; ()];
}

/// Asks until when to stay awake. None if cancelled.
fn ask_for_time() -> Option<i64> {
    const HOUR_AND_MINUTE: usize = 0x000C;
    const FIRST_BUTTON: isize = 1000;
    let alert = new(c"NSAlert");
    msg![alert, c"setMessageText:", ns(c"Keep this Mac awake until".as_ptr()) => Id; ()];
    msg![alert, c"setInformativeText:", ns(c"A time that has passed today means tomorrow.".as_ptr()) => Id; ()];
    msg![alert, c"addButtonWithTitle:", ns(c"Caffeinate".as_ptr()) => Id; Id];
    msg![alert, c"addButtonWithTitle:", ns(c"Cancel".as_ptr()) => Id; Id];
    let picker = new(c"NSDatePicker");
    msg![picker, c"setDatePickerElements:", HOUR_AND_MINUTE => usize; ()];
    let suggestion = (now() + 3600) as f64;
    msg![picker, c"setDateValue:",
        msg![cls(c"NSDate"), c"dateWithTimeIntervalSince1970:", suggestion => f64; Id] => Id; ()];
    msg![picker, c"sizeToFit"; ()];
    msg![alert, c"setAccessoryView:", picker => Id; ()];
    msg![msg![alert, c"window"; Id], c"setInitialFirstResponder:", picker => Id; ()];

    let app = shared(c"NSApplication", c"sharedApplication");
    msg![app, c"activateIgnoringOtherApps:", true => bool; ()];
    super::debug::dialog_opened();
    if msg![alert, c"runModal"; isize] != FIRST_BUTTON {
        return None;
    }
    let chosen = msg![msg![picker, c"dateValue"; Id], c"timeIntervalSince1970"; f64];
    Some(next_time(chosen as i64, now()))
}
