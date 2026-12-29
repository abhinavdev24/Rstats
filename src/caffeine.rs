//! Caffeinate: keeping the Mac awake for a while. This file has the rules and the wording.
//!
//! `panel/caffeine_menu.rs` shows the choices and `history.rs` hands the choice over.
//! `bar/awake.rs` then asks macOS to stay awake, because only the menu bar process lives long enough.

use crate::{fmt, sys::*};
use core::ffi::CStr;

/// What was chosen in the menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choice {
    Off,
    Forever,
    Minutes(u32),
    /// Until a moment chosen in `panel/until_dialog.rs`.
    Until,
}

/// A choice, and when it ends in seconds since 1970. The end means nothing for `Off` and `Forever`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Session {
    pub choice: Choice,
    pub end: i64,
}

/// The lengths in the menu.
pub static LENGTHS: [(u32, &CStr); 7] = [
    (10, c"10 Minutes"),
    (30, c"30 Minutes"),
    (60, c"1 Hour"),
    (120, c"2 Hours"),
    (240, c"4 Hours"),
    (480, c"8 Hours"),
    (720, c"12 Hours"),
];

impl Session {
    pub const OFF: Session = Session { choice: Choice::Off, end: 0 };

    pub fn start(choice: Choice, now: i64) -> Session {
        let minutes = if let Choice::Minutes(m) = choice { m as i64 } else { 0 };
        Session { choice, end: now + minutes * 60 }
    }

    /// Seconds left. None if there is no end, or no session.
    pub fn left(&self, now: i64) -> Option<i64> {
        matches!(self.choice, Choice::Minutes(_) | Choice::Until).then_some((self.end - now).max(0))
    }
    /// Whether the Mac should be kept awake now.
    pub fn is_on(&self, now: i64) -> bool {
        self.choice != Choice::Off && self.left(now) != Some(0)
    }

    /// As two numbers, for the shared file. All zeros mean `Off`.
    pub fn pack(&self) -> (u32, i64) {
        let choice = match self.choice {
            Choice::Off => 0,
            Choice::Forever => 1,
            Choice::Until => 2,
            Choice::Minutes(m) => 2 + m,
        };
        (choice, self.end)
    }
    pub fn unpack((choice, end): (u32, i64)) -> Session {
        let choice = match choice {
            0 => Choice::Off,
            1 => Choice::Forever,
            2 => Choice::Until,
            m => Choice::Minutes(m - 2),
        };
        Session { choice, end }
    }
}

/// What decides whether the Mac may stay awake with its lid closed.
#[derive(Clone, Copy)]
pub struct Surroundings {
    pub closed: bool,
    pub plugged: bool,
    /// Battery charge.
    pub percent: i32,
    /// macOS is slowing the Mac down because of its temperature.
    pub hot: bool,
}
/// What to do after a look at the lid.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Step {
    pub stay_awake: bool,
    pub just_closed: bool,
}
/// Keeps an eye on a Mac that stays awake with its lid closed, where nobody would notice a problem.
pub struct Lid {
    was_closed: bool,
    /// It got too hot or too low. The Mac then sleeps as usual until the lid is opened, instead of
    /// waking up again as soon as it has cooled down.
    gave_up: bool,
}
impl Lid {
    pub const NEW: Lid = Lid { was_closed: false, gave_up: false };
    /// Without a charger, the Mac may sleep from this charge on.
    pub const LOWEST: i32 = 20;

    pub fn step(&mut self, s: Surroundings) -> Step {
        let safe = !s.hot && (s.plugged || s.percent > Lid::LOWEST);
        self.gave_up = s.closed && (self.gave_up || !safe);
        let just_closed = s.closed && !self.was_closed;
        self.was_closed = s.closed;
        Step { stay_awake: safe && !self.gave_up, just_closed }
    }
}

/// A button for a common end: its title, the days from today, and the hour.
pub type QuickPick = (&'static CStr, i32, i32);

/// The three quick picks for this moment. `weekday` counts from Sunday, which is 0.
pub fn quick_picks(weekday: i32, hour: i32) -> [QuickPick; 3] {
    const SUNDAY: i32 = 0;
    const MONDAY: i32 = 1;
    const FRIDAY: i32 = 5;
    [
        if hour < 23 { (c"Tonight 11 PM", 0, 23) } else { (c"Tomorrow 11 PM", 1, 23) },
        // Someone still up at 2 AM means the coming morning.
        if hour < 8 { (c"Today 9 AM", 0, 9) } else { (c"Tomorrow 9 AM", 1, 9) },
        // The start of the week, unless that is tomorrow or a whole week away.
        if weekday == SUNDAY || weekday == MONDAY {
            (c"Friday 9 AM", FRIDAY - weekday, 9)
        } else {
            (c"Monday 9 AM", MONDAY + 7 - weekday, 9)
        },
    ]
}

/// More seconds than this are shown as this many, which is 68 years.
const LONGEST: i64 = i32::MAX as i64 - 60;

/// For the menu: `9m 55s`, `1h 59m` from an hour on, and `2d 5h` from a day on.
pub fn long(seconds: i64) -> Buf {
    let s = seconds.min(LONGEST) as i32;
    if s >= 86400 {
        fmt!(c"%dd %dh", s / 86400, s / 3600 % 24)
    } else if s >= 3600 {
        fmt!(c"%dh %dm", s / 3600, s / 60 % 60)
    } else {
        fmt!(c"%dm %ds", s / 60, s % 60)
    }
}

/// For the menu bar: whole minutes, rounded up, as `10m`, `1:59` or `2d`.
pub fn short(seconds: i64) -> Buf {
    let m = (seconds.min(LONGEST) as i32 + 59) / 60;
    if m >= 1440 {
        fmt!(c"%dd", m / 1440)
    } else if m >= 60 {
        fmt!(c"%d:%02d", m / 60, m % 60)
    } else {
        fmt!(c"%dm", m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(b: Buf) -> String {
        unsafe { CStr::from_ptr(b.p()) }.to_str().unwrap().into()
    }
    #[test]
    fn a_closed_lid_is_watched() {
        let fine = Surroundings { closed: true, plugged: false, percent: 80, hot: false };
        let open = Surroundings { closed: false, ..fine };
        let mut lid = Lid::NEW;
        assert_eq!(lid.step(open), Step { stay_awake: true, just_closed: false });
        assert_eq!(lid.step(fine), Step { stay_awake: true, just_closed: true });
        assert_eq!(lid.step(fine), Step { stay_awake: true, just_closed: false });

        // Too hot: sleeps, and keeps doing so after cooling down until the lid is opened.
        assert!(!lid.step(Surroundings { hot: true, ..fine }).stay_awake);
        assert!(!lid.step(fine).stay_awake);
        assert!(lid.step(open).stay_awake);
        assert!(lid.step(fine).stay_awake);

        // Nearly empty counts only without a charger.
        let low = Surroundings { percent: Lid::LOWEST, ..fine };
        assert!(lid.step(Surroundings { plugged: true, ..low }).stay_awake);
        assert!(!lid.step(low).stay_awake);
        assert!(!lid.step(Surroundings { plugged: true, ..low }).stay_awake);
    }
    #[test]
    fn sessions_end() {
        let s = Session::start(Choice::Minutes(10), 1000);
        assert_eq!((s.left(1005), s.is_on(1599), s.is_on(1600)), (Some(595), true, false));
        assert_eq!(s.left(9999), Some(0));
        let forever = Session::start(Choice::Forever, 1000);
        assert_eq!((forever.left(5000), forever.is_on(i64::MAX)), (None, true));
        assert!(!Session::OFF.is_on(0));
    }
    #[test]
    fn sessions_survive_packing() {
        for choice in [Choice::Off, Choice::Forever, Choice::Until, Choice::Minutes(10), Choice::Minutes(720)]
        {
            let s = Session { choice, end: 77 };
            assert_eq!(Session::unpack(s.pack()), s);
        }
        assert_eq!(Session::unpack((0, 0)), Session::OFF);
    }
    #[test]
    fn quick_picks_fit_the_moment() {
        let days = |weekday, hour| quick_picks(weekday, hour).map(|p| p.1);
        assert_eq!(days(3, 15), [0, 1, 5]); // Wednesday afternoon: tonight, tomorrow, Monday
        assert_eq!(days(3, 23), [1, 1, 5]); // 11 PM has come
        assert_eq!(days(3, 2), [0, 0, 5]); // the middle of the night
        assert_eq!((days(6, 12)[2], days(0, 12)[2], days(1, 12)[2]), (2, 5, 4));
        for weekday in 0..7 {
            for hour in 0..24 {
                for (title, days, at) in quick_picks(weekday, hour) {
                    assert!(days * 24 + at > hour, "{title:?} on day {weekday} at {hour}");
                }
            }
        }
    }
    #[test]
    fn time_left_as_text() {
        assert_eq!([595, 59, 7199, 3600].map(|v| s(long(v))), ["9m 55s", "0m 59s", "1h 59m", "1h 0m"]);
        assert_eq!([190_800, 86_400].map(|v| s(long(v))), ["2d 5h", "1d 0h"]);
        assert_eq!([190_800, 86_340].map(|v| s(short(v))), ["2d", "23:59"]);
        assert_eq!((s(long(i64::MAX)), s(short(i64::MAX))), ("24855d 3h".into(), "24855d".into()));
        assert_eq!([600, 595, 1, 3600, 7140].map(|v| s(short(v))), ["10m", "10m", "1m", "1:00", "1:59"]);
    }
}
