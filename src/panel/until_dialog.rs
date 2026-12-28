//! Asks until when to keep the Mac awake: quick picks for common times, or any date and time.

use crate::caffeine::{long, quick_picks};
use crate::{fmt, msg, sys::*};
use core::ffi::{c_char, c_void};
use core::ptr::{addr_of_mut, null_mut};

// Layout of the part below the title, with y up from the bottom.
const WIDTH: f64 = 372.0;
const HEIGHT: f64 = 98.0;
const GAP: f64 = 6.0;
const PICKS_Y: f64 = 68.0;
const FIELDS_Y: f64 = 32.0;

/// How the dialog ends when a quick pick is clicked: this, plus its number.
const PICKED: isize = 100;

struct Dialog {
    /// When each quick pick ends. Set on opening, so that midnight does not move them.
    picks: [i64; 3],
    /// The fields. Both hold the full date and time, and each shows its half.
    date: Id,
    time: Id,
    /// The chosen moment in words.
    words: Id,
    /// The button that starts the session.
    start: Id,
}
static mut DIALOG: Dialog = Dialog { picks: [0; 3], date: NIL, time: NIL, words: NIL, start: NIL };
fn dialog() -> &'static mut Dialog {
    unsafe { &mut *addr_of_mut!(DIALOG) }
}

fn now() -> i64 {
    unsafe { time(null_mut()) }
}

/// Shows the dialog. Returns the chosen moment in seconds since 1970, or None if cancelled.
pub fn ask() -> Option<i64> {
    const FIRST_BUTTON: isize = 1000;
    const PICKED_LAST: isize = PICKED + 2;
    make_class(
        c"RSUntil",
        c"NSObject",
        &[(c"pick:", pick as *const c_void, c"v@:@"), (c"changed:", changed as *const c_void, c"v@:@")],
    );
    let target = new(c"RSUntil");
    let alert = new(c"NSAlert");
    msg![alert, c"setMessageText:", ns(c"Keep this Mac awake until".as_ptr()) => Id; ()];
    let d = dialog();
    d.start = msg![alert, c"addButtonWithTitle:", ns(c"Caffeinate".as_ptr()) => Id; Id];
    msg![alert, c"addButtonWithTitle:", ns(c"Cancel".as_ptr()) => Id; Id];
    msg![alert, c"setAccessoryView:", make_content(target) => Id; ()];
    msg![msg![alert, c"window"; Id], c"setInitialFirstResponder:", d.time => Id; ()];
    let in_an_hour = (now() + 3600) as f64;
    choose(msg![cls(c"NSDate"), c"dateWithTimeIntervalSince1970:", in_an_hour => f64; Id]);

    let app = shared(c"NSApplication", c"sharedApplication");
    msg![app, c"activateIgnoringOtherApps:", true => bool; ()];
    super::debug::dialog_opened(target);
    match msg![alert, c"runModal"; isize] {
        FIRST_BUTTON => Some(chosen()),
        code @ PICKED..=PICKED_LAST => Some(d.picks[(code - PICKED) as usize]),
        _ => None,
    }
}

/// The quick picks, the fields, and the line that puts the choice into words.
fn make_content(target: Id) -> Id {
    const DATE: usize = 0x00E0;
    const HOUR_AND_MINUTE: usize = 0x000C;
    const CENTERED: usize = 1;
    let d = dialog();
    let content = msg![msg![cls(c"NSView"), c"alloc"; Id], c"initWithFrame:",
        rect(0.0, 0.0, WIDTH, HEIGHT) => Rect; Id];
    let add = |view: Id, frame: Rect| {
        msg![view, c"setFrame:", frame => Rect; ()];
        msg![content, c"addSubview:", view => Id; ()];
    };

    let today = broken_down(now());
    let width = (WIDTH - 2.0 * GAP) / 3.0;
    for (i, (title, days, hour)) in quick_picks(today.weekday, today.hour).into_iter().enumerate() {
        d.picks[i] = local_time(&today, days, hour);
        let button = msg![cls(c"NSButton"), c"buttonWithTitle:target:action:",
            ns(title.as_ptr()) => Id, target => Id, sel(c"pick:") => Sel; Id];
        msg![button, c"setTag:", i as isize => isize; ()];
        add(button, rect(i as f64 * (width + GAP), PICKS_Y, width, 28.0));
    }

    let field = |elements: usize| {
        let field = new(c"NSDatePicker");
        msg![field, c"setDatePickerElements:", elements => usize; ()];
        msg![field, c"setTarget:", target => Id; ()];
        msg![field, c"setAction:", sel(c"changed:") => Sel; ()];
        msg![field, c"sizeToFit"; ()];
        (field, msg![field, c"frame"; Rect])
    };
    let ((date, date_size), (time, time_size)) = (field(DATE), field(HOUR_AND_MINUTE));
    (d.date, d.time) = (date, time);
    let left = (WIDTH - date_size.w - 2.0 * GAP - time_size.w) / 2.0;
    add(date, rect(left, FIELDS_Y, date_size.w, date_size.h));
    add(time, rect(left + date_size.w + 2.0 * GAP, FIELDS_Y, time_size.w, time_size.h));

    d.words = msg![cls(c"NSTextField"), c"labelWithString:", ns(c"".as_ptr()) => Id; Id];
    msg![d.words, c"setAlignment:", CENTERED => usize; ()];
    msg![d.words, c"setTextColor:", shared(c"NSColor", c"secondaryLabelColor") => Id; ()];
    add(d.words, rect(0.0, 0.0, WIDTH, 18.0));
    content
}

/// The moment in the fields, without its seconds.
fn chosen() -> i64 {
    let date = msg![dialog().date, c"dateValue"; Id];
    let t = msg![date, c"timeIntervalSince1970"; f64] as i64;
    t - t.rem_euclid(60)
}

/// Puts a moment into both fields and into words.
fn choose(date: Id) {
    const MEDIUM: usize = 2;
    const SHORT: usize = 1;
    let d = dialog();
    msg![d.date, c"setDateValue:", date => Id; ()];
    msg![d.time, c"setDateValue:", date => Id; ()];

    let left = chosen() - now();
    msg![d.start, c"setEnabled:", left > 0 => bool; ()];
    let words = if left > 0 {
        // Writes "Tomorrow at 9:00 AM" in the way this Mac shows times.
        let format = new(c"NSDateFormatter");
        msg![format, c"setDateStyle:", MEDIUM => usize; ()];
        msg![format, c"setTimeStyle:", SHORT => usize; ()];
        msg![format, c"setDoesRelativeDateFormatting:", true => bool; ()];
        let text = msg![format, c"stringFromDate:", date => Id; Id];
        msg![format, c"release"; ()];
        // Counted in whole minutes, because the fields have no seconds.
        let minutes = (left + 59) / 60;
        let left = if minutes < 60 { fmt!(c"%dm", minutes as i32) } else { long(minutes * 60) };
        fmt!(c"%s, %s from now", msg![text, c"UTF8String"; *const c_char], left.p())
    } else {
        fmt!(c"That time has already passed")
    };
    msg![d.words, c"setStringValue:", ns(words.p()) => Id; ()];
}

/// One field was changed, so the other one has to follow.
extern "C" fn changed(_: Id, _: Sel, field: Id) {
    choose(msg![field, c"dateValue"; Id]);
}

/// A quick pick starts at once.
extern "C" fn pick(_: Id, _: Sel, button: Id) {
    let code = PICKED + msg![button, c"tag"; isize];
    msg![shared(c"NSApplication", c"sharedApplication"), c"stopModalWithCode:", code => isize; ()];
}

// ---- the local calendar ----

fn broken_down(t: i64) -> Tm {
    let mut tm = Tm::default();
    unsafe { localtime_r(&t, &mut tm) };
    tm
}

/// A full hour some days from `today`. `mktime` takes care of months and daylight saving time.
fn local_time(today: &Tm, days: i32, hour: i32) -> i64 {
    let mut tm = Tm { day: today.day + days, hour, minute: 0, second: 0, daylight_saving: -1, ..*today };
    unsafe { mktime(&mut tm) }
}
