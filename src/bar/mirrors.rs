//! Shows one bitmap everywhere the menu bar item appears.
//!
//! macOS shows an item through a mirror window for every space, display and look of the menu bar:
//! ten of them on a laptop with a few spaces. AppKit gives each mirror its own picture and redraws
//! all of them on every change, which is slow and costs 64 KB each. Here they share a bitmap in
//! memory that belongs to the window server as much as to us.
//!
//! This looks for AppKit's mirror views by name. If a macOS update renames them, AppKit's own
//! pictures simply stay visible.

use super::icon;
use crate::{msg, sys::*};
use core::ffi::{c_void, CStr};

/// Marks our layer inside a view.
const NAME: &CStr = c"rstats";
/// AppKit's view inside each mirror window.
const MIRROR: &CStr = c"NSStatusItemReplicantView";

/// Stops AppKit from taking a picture of the item for each mirror whenever its width changes.
/// Nothing shows those pictures, and they would take half a megabyte. Without the mirror views
/// that `show` fills instead, everything is left as it is.
pub fn replace_pictures() {
    unsafe {
        let method =
            class_getInstanceMethod(cls(c"NSStatusItem"), sel(c"_redrawReplicantSnapshot:sourceView:"));
        let takes_two_objects =
            !method.is_null() && strcmp(method_getTypeEncoding(method), c"v32@0:8@16@24".as_ptr()) == 0;
        if takes_two_objects && !cls(MIRROR).is_null() {
            method_setImplementation(method, skip as *const c_void);
        }
    }
}
/// A new mirror may be the reason for the call, so fill it soon.
extern "C" fn skip(_: Id, _: Sel, _: Id, _: Id) {
    super::show_mirrors_soon();
}

/// Puts the current icon into the item's button and all of its mirrors. Cheap if nothing changed.
pub fn show(button: Id) {
    let transaction = cls(c"CATransaction");
    msg![transaction, c"begin"; ()];
    msg![transaction, c"setDisableActions:", true => bool; ()];
    update(button);
    let mirror = cls(MIRROR);
    if !mirror.is_null() {
        let windows = msg![shared(c"NSApplication", c"sharedApplication"), c"windows"; Id];
        each(windows, |window| {
            find(msg![window, c"contentView"; Id], mirror, 4);
        });
    }
    msg![transaction, c"commit"; ()];
}

fn each(array: Id, mut f: impl FnMut(Id)) {
    for i in 0..msg![array, c"count"; usize] {
        f(msg![array, c"objectAtIndex:", i => usize; Id]);
    }
}

/// Updates the mirrors in `view`, looking at most `depth` levels down.
fn find(view: Id, mirror: Id, depth: u32) {
    let subviews = msg![view, c"subviews"; Id];
    if msg![view, c"isKindOfClass:", mirror => Id; bool] {
        // AppKit's own pictures. A hidden view is not redrawn and needs no memory.
        each(subviews, |picture| {
            // Every change of width brings a new one.
            let has_image = msg![picture, c"respondsToSelector:", sel(c"setImage:") => Sel; bool]
                && !msg![picture, c"image"; Id].is_null();
            if has_image {
                msg![picture, c"setImage:", NIL => Id; ()];
            }
            if !msg![picture, c"isHidden"; bool] {
                msg![picture, c"setHidden:", true => bool; ()];
                empty(msg![picture, c"layer"; Id]);
            }
        });
        update(view);
    } else if depth > 0 {
        each(subviews, |v| find(v, mirror, depth - 1));
    }
}

/// Releases the bitmaps of a layer and those inside it.
fn empty(layer: Id) {
    msg![layer, c"setContents:", NIL => Id; ()];
    each(msg![layer, c"sublayers"; Id], empty);
}

fn update(view: Id) {
    let root = msg![view, c"layer"; Id];
    if root.is_null() {
        return;
    }
    let mut ours = NIL;
    each(msg![root, c"sublayers"; Id], |l| {
        let name = msg![l, c"name"; Id];
        if !name.is_null() && msg![name, c"isEqualToString:", ns(NAME.as_ptr()) => Id; bool] {
            ours = l;
        }
    });
    if ours.is_null() {
        // The button has a bitmap of its own too, although it has nothing to show.
        each(msg![root, c"sublayers"; Id], empty);
        ours = shared(c"CALayer", c"layer");
        msg![ours, c"setName:", ns(NAME.as_ptr()) => Id; ()];
        msg![root, c"addSublayer:", ours => Id; ()];
    }
    // Every space can have a light or a dark menu bar, depending on its wallpaper.
    let look = msg![msg![view, c"effectiveAppearance"; Id], c"name"; Id];
    let dark = msg![look, c"containsString:", ns(c"Dark".as_ptr()) => Id; bool];
    #[cfg(debug_assertions)] // RS_LOOK=light or dark
    let dark = unsafe {
        let look = getenv(c"RS_LOOK".as_ptr());
        if look.is_null() {
            dark
        } else {
            *look as u8 == b'd'
        }
    };
    let picture = icon::picture(dark);
    if msg![ours, c"contents"; Id] != picture {
        msg![ours, c"setContents:", picture => Id; ()];
    }
    let area = msg![view, c"bounds"; Rect];
    let y = ((area.h - icon::HEIGHT) / 2.0) as i32 as f64;
    let x = ((area.w - icon::width()) / 2.0) as i32 as f64;
    let frame = rect(x, y, icon::width(), icon::HEIGHT);
    if msg![ours, c"frame"; Rect] != frame {
        msg![ours, c"setFrame:", frame => Rect; ()];
    }
}
