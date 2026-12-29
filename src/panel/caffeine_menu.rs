//! The menu behind the coffee cup: how long to keep the Mac awake.

use super::menu::Menu;
use crate::caffeine::{long, Choice, Session, LENGTHS};
use crate::draw::{Canvas, Ink};
use crate::history;
use crate::read::{lid_closed, procs, tool};
use crate::{fmt, msg, sys::*};
use core::ffi::{c_void, CStr};

// Tags of the items. The lengths use their own minutes, which start at 10.
const FOREVER: isize = 1;
const UNTIL: isize = 2;
const STOP: isize = 3;
const SCREEN_OFF: isize = 4;

/// Size of the display switch.
const SWITCH: Size = Size { w: 32.0, h: 18.0 };

/// The tag of the clicked item, or 0.
static mut PICKED: isize = 0;
/// Whether a switch was used.
static mut SWITCHED: bool = false;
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
        &[
            (c"pick:", pick as *const c_void, c"v@:@"),
            (c"count:", count as *const c_void, c"v@:@"),
            (c"display:", switch_display as *const c_void, c"v@:@"),
            (c"lid:", switch_lid as *const c_void, c"v@:@"),
        ],
    );
    let add = |title: &'static CStr, tag: isize, checked: bool| {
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
    let switch = add_switch(&menu, c"Display", c"display:", !history::display_may_sleep(), on);
    let lid = if lid_closed().is_some() {
        add_switch(&menu, c"Lid Closed", c"lid:", history::lid_stays_awake(), on)
    } else {
        NIL
    };
    add(c"Turn Screen Off", SCREEN_OFF, false);
    menu.separator();

    menu.note(c"Caffeinate");
    let chosen = |c: Choice| on && session.choice == c;
    add(c"Indefinitely", FOREVER, chosen(Choice::Forever));
    for (minutes, title) in LENGTHS {
        add(title, minutes as isize, chosen(Choice::Minutes(minutes)));
    }
    menu.separator();
    add(c"Until…", UNTIL, chosen(Choice::Until));
    if on {
        add(c"Stop Caffeinate", STOP, false);
    }

    count(NIL, core::ptr::null(), NIL);
    // An ordinary timer would stand still while a menu is open.
    let timer = msg![cls(c"NSTimer"), c"timerWithTimeInterval:target:selector:userInfo:repeats:",
        1.0 => f64, menu.target => Id, sel(c"count:") => Sel, NIL => Id, true => bool; Id];
    msg![shared(c"NSRunLoop", c"currentRunLoop"), c"addTimer:forMode:",
        timer => Id, ns(c"kCFRunLoopCommonModes".as_ptr()) => Id; ()];
    super::debug::menu_opened(switch, lid);
    menu.show(cup);
    msg![timer, c"invalidate"; ()];
    let picked = act(unsafe { PICKED });
    picked || unsafe { SWITCHED }
}

/// Carries out a click, once the menu is gone.
fn act(tag: isize) -> bool {
    let choice = match tag {
        0 => return false,
        SCREEN_OFF => {
            turn_screen_off();
            return false;
        }
        STOP => Choice::Off,
        FOREVER => Choice::Forever,
        UNTIL => {
            let Some(end) = super::until_dialog::ask() else { return false };
            history::set_caffeine(Session { choice: Choice::Until, end });
            return true;
        }
        minutes => Choice::Minutes(minutes as u32),
    };
    history::set_caffeine(Session::start(choice, now()));
    true
}

/// Turns only the screen off. The Mac itself stays awake if a session is on.
fn turn_screen_off() {
    /// Time to let go of the mouse, which would turn the screen on again.
    const LET_GO: u32 = 1_000_000;
    unsafe { usleep(LET_GO) };
    tool::run(&[super::debug::screen_tool().unwrap_or(c"/usr/bin/pmset"), c"displaysleepnow"]);
}

extern "C" fn pick(_: Id, _: Sel, item: Id) {
    unsafe { PICKED = msg![item, c"tag"; isize] };
}

/// Applies to a running session too, as soon as the menu closes.
extern "C" fn switch_display(_: Id, _: Sel, switch: Id) {
    history::set_display_may_sleep(msg![switch, c"state"; isize] == 0);
    unsafe { SWITCHED = true };
}

/// Also applies as soon as the menu closes.
extern "C" fn switch_lid(_: Id, _: Sel, switch: Id) {
    history::set_lid_stays_awake(msg![switch, c"state"; isize] == 1);
    unsafe { SWITCHED = true };
}
/// Adds a line with a switch at its right end. Using it leaves the menu open. `indented` tells
/// whether the menu has a checked item, which moves all titles to the right. Returns the switch.
fn add_switch(menu: &Menu, title: &CStr, action: &CStr, on: bool, indented: bool) -> Id {
    const LINE: Size = Size { w: 250.0, h: 26.0 };
    /// Space at the right end.
    const RIGHT: f64 = 16.0;
    const TOGGLE: usize = 3;
    const WIDTH_FOLLOWS: usize = 2;
    const LEFT_SPACE_FOLLOWS: usize = 1;
    let left = if indented { 30.0 } else { 16.0 };

    let line = msg![msg![cls(c"NSView"), c"alloc"; Id], c"initWithFrame:",
        rect(0.0, 0.0, LINE.w, LINE.h) => Rect; Id];
    msg![line, c"setAutoresizingMask:", WIDTH_FOLLOWS => usize; ()];

    let label = msg![cls(c"NSTextField"), c"labelWithString:", ns(title.as_ptr()) => Id; Id];
    msg![label, c"setFont:", msg![cls(c"NSFont"), c"menuFontOfSize:", 0.0 => f64; Id] => Id; ()];
    msg![label, c"sizeToFit"; ()];
    let height = msg![label, c"frame"; Rect].h;
    // A label's text starts 2 points inside its frame.
    msg![label, c"setFrameOrigin:", Point { x: left - 2.0, y: (LINE.h - height) / 2.0 } => Point; ()];

    let switch = msg![msg![cls(c"NSButton"), c"alloc"; Id], c"initWithFrame:",
        rect(LINE.w - RIGHT - SWITCH.w, (LINE.h - SWITCH.h) / 2.0, SWITCH.w, SWITCH.h) => Rect; Id];
    msg![switch, c"setButtonType:", TOGGLE => usize; ()];
    msg![switch, c"setBordered:", false => bool; ()];
    msg![switch, c"setTitle:", ns(c"".as_ptr()) => Id; ()];
    msg![switch, c"setImage:", switch_picture(false) => Id; ()];
    msg![switch, c"setAlternateImage:", switch_picture(true) => Id; ()];
    msg![switch, c"setState:", on as isize => isize; ()];
    msg![switch, c"setTarget:", menu.target => Id; ()];
    msg![switch, c"setAction:", sel(action) => Sel; ()];
    msg![switch, c"setAutoresizingMask:", LEFT_SPACE_FOLLOWS => usize; ()];
    msg![switch, c"setAccessibilityLabel:", ns(title.as_ptr()) => Id; ()];
    msg![switch, c"setAccessibilityRole:", ns(c"AXCheckBox".as_ptr()) => Id; ()];

    msg![line, c"addSubview:", label => Id; ()];
    msg![line, c"addSubview:", switch => Id; ()];
    msg![menu.note(title), c"setView:", line => Id; ()];
    switch
}

/// The switch as an NSImage. macOS draws its own switches gray in apps that are not in front,
/// which a menu bar app never is, so that on would look like off.
fn switch_picture(on: bool) -> Id {
    const SCALE: f64 = 2.0;
    const KNOB: f64 = SWITCH.h - 4.0;
    let c = Canvas::new(SWITCH.w, SWITCH.h, SCALE, true);
    let track = if on { Ink::Rgb(0.20, 0.78, 0.35) } else { Ink::Rgb(0.60, 0.60, 0.62) };
    c.fill(rect(0.0, 0.0, SWITCH.w, SWITCH.h), SWITCH.h / 2.0, track);
    let x = if on { SWITCH.w - KNOB - 2.0 } else { 2.0 };
    c.fill(rect(x, 2.0, KNOB, KNOB), KNOB / 2.0, Ink::Rgb(1.0, 1.0, 1.0));
    let image = c.image();
    let picture =
        msg![msg![cls(c"NSImage"), c"alloc"; Id], c"initWithCGImage:size:", image => Id, SWITCH => Size; Id];
    unsafe { CFRelease(image) };
    picture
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
