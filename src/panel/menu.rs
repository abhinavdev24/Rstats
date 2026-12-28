//! The right-click menu: start at login, and quit.

use crate::{msg, sys::*};
use core::ffi::{c_char, c_void};

/// `SMAppServiceStatusEnabled`
const ENABLED: isize = 1;

/// This app as something that macOS can start at login. Null if not run from an app bundle.
fn login_item() -> Id {
    const RTLD_LAZY: i32 = 1;
    let path = c"/System/Library/Frameworks/ServiceManagement.framework/ServiceManagement";
    // Only this menu needs the framework, so it is not linked to the other processes.
    unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
    shared(c"SMAppService", c"mainAppService")
}

/// Shows the menu below the icon and returns when it is dismissed.
pub fn show(icon: Rect) {
    make_class(
        c"RSMenu",
        c"NSObject",
        &[(c"login:", toggle_login as *const c_void, c"v@:@"), (c"quit:", quit as *const c_void, c"v@:@")],
    );
    let (menu, target) = (new(c"NSMenu"), new(c"RSMenu"));
    let add = |title: *const c_char, action, key: *const c_char| {
        let item = msg![menu, c"addItemWithTitle:action:keyEquivalent:",
            ns(title) => Id, sel(action) => Sel, ns(key) => Id; Id];
        msg![item, c"setTarget:", target => Id; ()];
        item
    };
    let login = add(c"Start at Login".as_ptr(), c"login:", c"".as_ptr());
    let on = msg![login_item(), c"status"; isize] == ENABLED;
    msg![login, c"setState:", on as isize => isize; ()];
    msg![menu, c"addItem:", shared(c"NSMenuItem", c"separatorItem") => Id; ()];
    add(c"Quit rstats".as_ptr(), c"quit:", c"q".as_ptr());
    msg![menu, c"popUpMenuPositioningItem:atLocation:inView:", NIL => Id,
        Point { x: icon.x, y: icon.y - 5.0 } => Point, NIL => Id; bool];
}

extern "C" fn toggle_login(_: Id, _: Sel, _: Id) {
    let item = login_item();
    let none = core::ptr::null_mut::<Id>();
    if msg![item, c"status"; isize] == ENABLED {
        msg![item, c"unregisterAndReturnError:", none => *mut Id; bool];
    } else {
        msg![item, c"registerAndReturnError:", none => *mut Id; bool];
    }
}

/// Ends the menu bar process. This one ends when the menu closes.
extern "C" fn quit(_: Id, _: Sel, _: Id) {
    unsafe {
        let parent = getppid();
        if parent > 1 {
            kill(parent, SIGTERM);
        }
    }
}
