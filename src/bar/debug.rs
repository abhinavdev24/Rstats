//! Test hooks for the menu bar process, controlled by environment variables. Release builds have
//! none of them. docs/07-risks-and-testing.md lists them.

#[cfg(not(debug_assertions))]
mod hooks {
    use crate::read::battery::Status;
    pub fn started() {}
    pub fn stays_awake() -> bool {
        false
    }
    pub fn dark() -> Option<bool> {
        None
    }
    pub fn redraws_per_purge() -> Option<u32> {
        None
    }
    pub fn redrawn(_: u32) {}
    pub fn demo(s: Status) -> Status {
        s
    }
}

#[cfg(debug_assertions)]
mod hooks {
    use crate::bar::{button, child, choose};
    use crate::caffeine::{Choice, Session};
    use crate::history;
    use crate::panel::{BATTERY, CPU, GPU, NETWORK};
    use crate::read::battery::Status;
    use crate::{msg, sys::*};
    use core::ffi::{c_char, c_void, CStr};

    fn env(name: &CStr) -> *const c_char {
        unsafe { getenv(name.as_ptr()) }
    }

    /// RS_CLICK=1: act out clicks on the icon, one every 4 seconds. RS_CAFFEINE=minutes: start a
    /// caffeinate session, or one without an end for 0.
    pub fn started() {
        let minutes = env(c"RS_CAFFEINE");
        if !minutes.is_null() {
            let minutes = unsafe { atof(minutes) } as u32;
            let choice = if minutes > 0 { Choice::Minutes(minutes) } else { Choice::Forever };
            history::set_caffeine(Session::start(choice, unsafe { time(core::ptr::null_mut()) }));
            crate::bar::awake::apply();
            crate::bar::lid::apply();
        }
        if !env(c"RS_CUP").is_null() {
            make_class(c"RSCup", c"NSObject", &[(c"open:", open_cup as *const c_void, c"v@:@")]);
            perform_later(new(c"RSCup"), c"open:", 2.0);
        }
        if !env(c"RS_CLICK").is_null() {
            make_class(c"RSClicker", c"NSObject", &[(c"act:", act as *const c_void, c"v@:@")]);
            repeat(new(c"RSClicker"), c"act:", 4.0);
        }
    }
    /// RS_CUP=1: open the coffee cup's menu after 2 seconds.
    extern "C" fn open_cup(_: Id, _: Sel, _: Id) {
        let area = msg![msg![button(), c"window"; Id], c"frame"; Rect];
        child::open(c"--menu", crate::panel::CAFFEINE_MENU, area);
    }
    /// Opens CPU, switches to GPU, closes it by choosing GPU again, and so on.
    extern "C" fn act(_: Id, _: Sel, _: Id) {
        static mut STEP: usize = 0;
        let area = msg![msg![button(), c"window"; Id], c"frame"; Rect];
        unsafe {
            let tab = [CPU, GPU, GPU, NETWORK, BATTERY, BATTERY][STEP % 6];
            STEP += 1;
            choose(tab, area);
            dprintf(2, c"chose %d, window open: %d\n".as_ptr(), tab, child::is_open() as i32);
        }
    }

    /// RS_DEMO and RS_LOW: the same made-up battery states as in the window.
    pub fn demo(mut s: Status) -> Status {
        let (demo, low) = (env(c"RS_DEMO"), env(c"RS_LOW"));
        if !demo.is_null() {
            let state = unsafe { *demo } as u8;
            s.charging = matches!(state, b'c' | b'm');
            s.external = s.charging || matches!(state, b'a' | b'p');
        }
        if !low.is_null() {
            s.low_power = unsafe { atof(low) } != 0.0;
        }
        s
    }
    /// RS_AWAKE=1: keep sampling while the display is off, for long measurements.
    pub fn stays_awake() -> bool {
        !env(c"RS_AWAKE").is_null()
    }
    /// RS_LOOK=dark or light: ignore the menu bar's appearance.
    pub fn dark() -> Option<bool> {
        let look = env(c"RS_LOOK");
        (!look.is_null()).then(|| unsafe { *look } as u8 == b'd')
    }
    /// RS_PURGE=n: redraws between purges.
    pub fn redraws_per_purge() -> Option<u32> {
        let n = env(c"RS_PURGE");
        (!n.is_null()).then(|| unsafe { atof(n) } as u32)
    }
    /// RS_BAR_PNG=file: saves the item as it looks after the third redraw.
    pub fn redrawn(count: u32) {
        let file = env(c"RS_BAR_PNG");
        if file.is_null() || count != 3 {
            return;
        }
        let area = msg![button(), c"bounds"; Rect];
        let rep = msg![button(), c"bitmapImageRepForCachingDisplayInRect:", area => Rect; Id];
        msg![button(), c"cacheDisplayInRect:toBitmapImageRep:", area => Rect, rep => Id; ()];
        let none = shared(c"NSDictionary", c"dictionary");
        let data = msg![rep, c"representationUsingType:properties:", 4 => usize, none => Id; Id];
        msg![data, c"writeToFile:atomically:", ns(file) => Id, true => bool; bool];
    }
}

pub use hooks::*;
