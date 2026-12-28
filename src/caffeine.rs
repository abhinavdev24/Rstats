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
    /// Until a time that was typed in.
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

/// The next moment at which the clock shows the same time as at `chosen`.
pub fn next_time(chosen: i64, now: i64) -> i64 {
    const DAY: i64 = 86400;
    let minute = chosen - chosen.rem_euclid(60);
    now + 1 + (minute - now - 1).rem_euclid(DAY)
}

/// For the menu: `9m 55s`, or `1h 59m` from an hour on.
pub fn long(seconds: i64) -> Buf {
    let s = seconds as i32;
    if s >= 3600 {
        fmt!(c"%dh %dm", s / 3600, s / 60 % 60)
    } else {
        fmt!(c"%dm %ds", s / 60, s % 60)
    }
}

/// For the menu bar: whole minutes, rounded up, as `10m` or `1:59`.
pub fn short(seconds: i64) -> Buf {
    let m = (seconds as i32 + 59) / 60;
    if m >= 60 {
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
    fn times_are_always_ahead() {
        let day = 86400;
        assert_eq!(next_time(5 * 3600 + 42, 3600), 5 * 3600); // later today, seconds dropped
        assert_eq!(next_time(3600, 5 * 3600), day + 3600); // passed, so tomorrow
        assert_eq!(next_time(3600, 3600), day + 3600);
        assert_eq!(next_time(9 * day + 3600, 0), 3600); // only the time of day counts
    }
    #[test]
    fn time_left_as_text() {
        assert_eq!([595, 59, 7199, 3600].map(|v| s(long(v))), ["9m 55s", "0m 59s", "1h 59m", "1h 0m"]);
        assert_eq!([600, 595, 1, 3600, 7140].map(|v| s(short(v))), ["10m", "10m", "1m", "1:00", "1:59"]);
    }
}
