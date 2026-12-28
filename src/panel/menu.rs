//! What both menus are made with, and the right-click menu: start at login, and quit.

use crate::{msg, sys::*};
use core::ffi::{c_void, CStr};

/// A menu whose items send their actions to one object.
pub struct Menu {
    menu: Id,
    pub target: Id,
}
impl Menu {
    /// `class` is a new class, with a method for each action.
    pub fn new(class: &CStr, actions: &[Method]) -> Menu {
        make_class(class, c"NSObject", actions);
        Menu { menu: new(c"NSMenu"), target: new(class) }
    }
    pub fn add(&self, title: &CStr, action: &CStr, key: &CStr) -> Id {
        let item = self.item(title, sel(action), key);
        msg![item, c"setTarget:", self.target => Id; ()];
        item
    }
    /// A gray line that cannot be clicked.
    pub fn note(&self, title: &CStr) -> Id {
        self.item(title, core::ptr::null(), c"")
    }
    pub fn submenu(&self, title: &CStr) -> Menu {
        let menu = new(c"NSMenu");
        msg![self.note(title), c"setSubmenu:", menu => Id; ()];
        Menu { menu, target: self.target }
    }
    pub fn separator(&self) {
        msg![self.menu, c"addItem:", shared(c"NSMenuItem", c"separatorItem") => Id; ()];
    }
    fn item(&self, title: &CStr, action: Sel, key: &CStr) -> Id {
        msg![self.menu, c"addItemWithTitle:action:keyEquivalent:",
            ns(title.as_ptr()) => Id, action => Sel, ns(key.as_ptr()) => Id; Id]
    }
    /// Shows the menu below `icon` and returns when it is dismissed.
    pub fn show(&self, icon: Rect) {
        msg![self.menu, c"popUpMenuPositioningItem:atLocation:inView:", NIL => Id,
            Point { x: icon.x, y: icon.y - 5.0 } => Point, NIL => Id; bool];
    }
}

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

/// Shows the right-click menu below the icon and returns when it is dismissed.
pub fn show(icon: Rect) {
    let menu = Menu::new(
        c"RSMenu",
        &[(c"login:", toggle_login as *const c_void, c"v@:@"), (c"quit:", quit as *const c_void, c"v@:@")],
    );
    let login = menu.add(c"Start at Login", c"login:", c"");
    let on = msg![login_item(), c"status"; isize] == ENABLED;
    msg![login, c"setState:", on as isize => isize; ()];
    menu.separator();
    menu.add(c"Quit Rstats", c"quit:", c"q");
    menu.show(icon);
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
