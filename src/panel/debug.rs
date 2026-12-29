//! Test hooks, controlled by environment variables. Release builds have none of them.
//! docs/07-risks-and-testing.md lists them.

#[cfg(not(debug_assertions))]
mod hooks {
    use crate::read::battery::Snapshot;
    use crate::read::cf::Text;
    use crate::read::net::Public;
    use crate::sys::Id;
    pub fn stays_open() -> bool {
        false
    }
    pub fn dark() -> Option<bool> {
        None
    }
    pub fn room() -> Option<f64> {
        None
    }
    pub fn limit() -> Option<f64> {
        None
    }
    pub fn opened() {}
    pub fn menu_opened(_: Id, _: Id) {}
    pub fn dialog_opened(_: Id) {}
    pub fn screen_tool() -> Option<&'static core::ffi::CStr> {
        None
    }
    pub fn hide_addresses(_: &mut Text, _: &mut Text, _: &mut [Public; 2]) {}
    pub fn trimmed(_: f64) {}
    pub fn demo(s: Snapshot) -> Snapshot {
        s
    }
}

#[cfg(debug_assertions)]
mod hooks {
    use crate::panel::{exit, open_tab, tab, ui};
    use crate::read::battery::Snapshot;
    use crate::read::cf::Text;
    use crate::read::net::Public;
    use crate::{fmt, msg, sys::*};
    use core::ffi::{c_char, c_void, CStr};

    fn env(name: &CStr) -> *const c_char {
        unsafe { getenv(name.as_ptr()) }
    }
    /// RS_STAY=1: keep the window open when the user clicks elsewhere.
    pub fn stays_open() -> bool {
        !env(c"RS_STAY").is_null()
    }
    /// RS_LOOK=dark or light: ignore the system's appearance.
    pub fn dark() -> Option<bool> {
        let look = env(c"RS_LOOK");
        (!look.is_null()).then(|| unsafe { *look } as u8 == b'd')
    }
    fn number(name: &CStr) -> Option<f64> {
        let v = env(name);
        (!v.is_null()).then(|| unsafe { atof(v) })
    }
    /// RS_ROOM=points: act as if the screen were this high.
    pub fn room() -> Option<f64> {
        number(c"RS_ROOM")
    }
    /// RS_LIMIT=MB: start a new window above this footprint.
    pub fn limit() -> Option<f64> {
        number(c"RS_LIMIT").map(|mb| mb * 1048576.0)
    }
    /// RS_PNG=file: save a picture of the window after 5 seconds (or RS_WAIT), then exit.
    pub fn opened() {
        if !env(c"RS_POINT").is_null() {
            make_class(c"RSPointer", c"NSObject", &[(c"point:", point as *const c_void, c"v@:@")]);
            perform_later(new(c"RSPointer"), c"point:", 3.0);
        }
        if !env(c"RS_LINK").is_null() {
            make_class(c"RSLink", c"NSObject", &[(c"link:", link as *const c_void, c"v@:@")]);
            perform_later(new(c"RSLink"), c"link:", 2.0);
        }
        if !env(c"RS_MONITOR").is_null() {
            crate::panel::input::open_activity_monitor();
        }
        if !env(c"RS_PNG").is_null() {
            perform_later(debugger(), c"save:", number(c"RS_WAIT").unwrap_or(5.0));
        }
    }
    /// RS_POINT=name: after 3 seconds, act as if the pointer were on the cross of this process.
    /// RS_KILL=1: then click it. RS_MONITOR=1: open Activity Monitor from the first tab shown.
    extern "C" fn point(_: Id, _: Sel, _: Id) {
        let u = ui();
        let list = crate::panel::processes::list(u.which);
        let wanted = |r: &crate::read::procs::Row| unsafe { strcmp(r.name.as_ptr(), env(c"RS_POINT")) } == 0;
        let Some(row) = list.rows[..list.len].iter().position(wanted) else {
            unsafe { dprintf(1, c"not in the list\n".as_ptr()) };
            return;
        };
        let y = u.rows.0 + (row as f64 + 0.5) * crate::panel::page::ROW;
        let event = |kind| mouse(kind, Point { x: 18.0, y: u.height - y });
        msg![u.view, c"mouseMoved:", event(5) => Id; ()];
        if !env(c"RS_KILL").is_null() {
            msg![u.view, c"mouseDown:", event(1) => Id; ()];
        }
    }
    /// A made-up mouse event at a place in the window, measured from its bottom left.
    fn mouse(kind: usize, at: Point) -> Id {
        msg![cls(c"NSEvent"),
            c"mouseEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:clickCount:pressure:",
            kind => usize, at => Point, 0 => usize, 0.0 => f64, window() => isize, NIL => Id, 0 => isize,
            1 => isize, 1.0 => f32; Id]
    }
    /// RS_KEYS=n: in the coffee cup's menu, press the down arrow n times and then return. A dialog
    /// that this opens gets another return.
    /// With RS_PNG: save a picture instead, of the dialog if RS_KEYS is set and of the menu if not.
    /// RS_FLIP=1: use the Display switch, or with 2 the Lid Closed switch.
    pub fn menu_opened(display: Id, lid: Id) {
        if let Some(n) = number(c"RS_FLIP") {
            msg![if n == 2.0 { lid } else { display }, c"performClick:", NIL => Id; ()];
        }
        match number(c"RS_KEYS") {
            Some(downs) => {
                (0..downs as i32).for_each(|_| press(125, c"\u{F701}"));
                press(36, c"\r");
            }
            None => save_front_soon(),
        }
    }
    /// RS_SCREEN=tool: run this instead of `pmset`, so that tests leave the screen on.
    pub fn screen_tool() -> Option<&'static CStr> {
        let tool = env(c"RS_SCREEN");
        (!tool.is_null()).then(|| unsafe { CStr::from_ptr(tool) })
    }
    /// RS_PICK=n: click the quick pick with this number, from 0.
    pub fn dialog_opened(target: Id) {
        if let Some(n) = number(c"RS_PICK") {
            let button = new(c"NSButton");
            msg![button, c"setTag:", n as isize => isize; ()];
            let modes = array(&[ns(c"kCFRunLoopCommonModes".as_ptr())]);
            msg![target, c"performSelector:withObject:afterDelay:inModes:",
                sel(c"pick:") => Sel, button => Id, 0.5 => f64, modes => Id; ()];
            return;
        }
        if !env(c"RS_PNG").is_null() {
            save_front_soon();
        } else if number(c"RS_KEYS").is_some() {
            press(36, c"\r");
        }
    }
    fn press(code: u16, text: &CStr) {
        let (app, text) = (shared(c"NSApplication", c"sharedApplication"), ns(text.as_ptr()));
        const DOWN_AND_UP: [usize; 2] = [10, 11];
        for kind in DOWN_AND_UP {
            let event = msg![cls(c"NSEvent"),
                c"keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:",
                kind => usize, Point { x: 0.0, y: 0.0 } => Point, 0 => usize, 0.0 => f64, 0 => isize, NIL => Id,
                text => Id, text => Id, false => bool, code => u16; Id];
            msg![app, c"postEvent:atStart:", event => Id, false => bool; ()];
        }
    }
    fn save_front_soon() {
        if !env(c"RS_PNG").is_null() {
            let modes = array(&[ns(c"kCFRunLoopCommonModes".as_ptr())]);
            msg![debugger(), c"performSelector:withObject:afterDelay:inModes:",
                sel(c"front:") => Sel, NIL => Id, 1.5 => f64, modes => Id; ()];
        }
    }
    /// RS_FRAMES=n: with RS_PNG, save n pictures spread over one round of the animation instead.
    extern "C" fn save(_: Id, _: Sel, _: Id) {
        static mut FRAME: i32 = 0;
        let Some(frames) = number(c"RS_FRAMES") else {
            save_as(window(), env(c"RS_PNG"));
            exit(0)
        };
        unsafe {
            if FRAME == 0 {
                repeat(debugger(), c"save:", crate::panel::ribbons::ROUND / frames);
            } else {
                save_as(window(), fmt!(c"%s.%02d.png", env(c"RS_PNG"), FRAME).p());
            }
            FRAME += 1;
            if FRAME as f64 > frames {
                exit(0);
            }
        }
    }
    /// The object that receives `save:`.
    fn debugger() -> Id {
        static mut DEBUGGER: Id = NIL;
        unsafe {
            if DEBUGGER.is_null() {
                make_class(
                    c"RSDebug",
                    c"NSObject",
                    &[
                        (c"save:", save as *const c_void, c"v@:@"),
                        (c"front:", save_front as *const c_void, c"v@:@"),
                    ],
                );
                DEBUGGER = new(c"RSDebug");
            }
            DEBUGGER
        }
    }
    fn window() -> isize {
        msg![ui().window, c"windowNumber"; isize]
    }
    extern "C" fn save_front(_: Id, _: Sel, _: Id) {
        // Front to back, so the menu or dialog comes first.
        let numbers = msg![cls(c"NSWindow"), c"windowNumbersWithOptions:", 0 => usize; Id];
        save_as(msg![msg![numbers, c"firstObject"; Id], c"integerValue"; isize], env(c"RS_PNG"));
        exit(0)
    }
    fn save_as(n: isize, file: *const c_char) {
        let all = rect(f64::INFINITY, f64::INFINITY, 0.0, 0.0);
        let image = unsafe { CGWindowListCreateImage(all, 8, n as u32, 0) };
        if !image.is_null() {
            let rep =
                msg![msg![cls(c"NSBitmapImageRep"), c"alloc"; Id], c"initWithCGImage:", image => Id; Id];
            let none = shared(c"NSDictionary", c"dictionary");
            let data = msg![rep, c"representationUsingType:properties:", 4 => usize, none => Id; Id];
            msg![data, c"writeToFile:atomically:", ns(file) => Id, true => bool; bool];
        }
    }
    /// RS_PRIVATE=1: show example addresses, for screenshots.
    pub fn hide_addresses(mac: &mut Text, ip: &mut Text, public: &mut [Public; 2]) {
        if env(c"RS_PRIVATE").is_null() {
            return;
        }
        let set = |out: &mut Text, text: &CStr| unsafe {
            snprintf(out.as_mut_ptr(), out.len(), c"%s".as_ptr(), text.as_ptr());
        };
        set(mac, c"02:00:5e:10:00:00");
        set(ip, c"192.168.1.20");
        set(&mut public[0].ip, c"203.0.113.7");
        set(&mut public[1].ip, c"2001:db8::7");
    }
    /// RS_SWITCH=n: change tab n times, printing the footprint after each purge, then exit.
    pub fn trimmed(bytes: f64) {
        let changes = env(c"RS_SWITCH");
        unsafe {
            if changes.is_null() {
                return;
            }
            let (n, which) = (ui().changes, ui().which);
            dprintf(
                1,
                c"%d %s %.2f MB\n".as_ptr(),
                n,
                tab::NAMES[which as usize].as_ptr(),
                bytes / 1048576.0,
            );
            if n as f64 >= atof(changes) {
                exit(0);
            }
            open_tab((which + 1) % tab::COUNT as u32);
        }
    }
    /// RS_LINK=1: click the Low Power Mode switch, which opens System Settings.
    extern "C" fn link(_: Id, _: Sel, _: Id) {
        use crate::panel::page::Action::BatterySettings;
        let u = ui();
        let Some((r, _)) = u.hits[..u.hit_count].iter().find(|(_, a)| *a == BatterySettings) else { return };
        let at = Point { x: r.x + r.w / 2.0, y: u.height - r.y - r.h / 2.0 };
        msg![u.view, c"mouseDown:", mouse(1, at) => Id; ()];
    }
    /// RS_DEMO: replaces the readings that decide the flow state with made-up ones:
    /// c = charging, a = assisting, p = plugged in, d = discharging, m = measuring.
    /// RS_LOW=1 or 0: show Low Power Mode as on or off.
    pub fn demo(mut s: Snapshot) -> Snapshot {
        if let Some(low) = number(c"RS_LOW") {
            s.status.low_power = low != 0.0;
        }
        let demo = env(c"RS_DEMO");
        if demo.is_null() {
            return s;
        }
        let (external, charging, adapter, battery, load) = match unsafe { *demo } as u8 {
            b'c' => (true, true, 65., 18., 47.),
            b'a' => (true, false, 28., -32., 60.),
            b'p' => (true, false, 15., 0., 15.),
            b'm' => (true, true, 0., 0., 12.),
            _ => (false, false, 0., -7., 7.),
        };
        s.status.external = external;
        s.status.charging = charging;
        (s.adapter_w, s.battery_w, s.load_w) = (adapter, battery, load);
        s.battery_a = battery / 12.34;
        s.charger_v = if adapter > 0. { 20. } else { 0. };
        s.charger_a = adapter / 20.;
        s.rated_w = if external { 65. } else { 0. };
        s
    }
}

pub use hooks::*;
