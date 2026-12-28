//! The window itself: a transparent borderless panel holding a stack of plain layers.

use super::ui;
use crate::draw::{Canvas, Tone};
use crate::{msg, sys::*};
use core::ffi::CStr;

pub const WIDTH: f64 = 320.0;
/// Space around the content.
pub const PAD: f64 = 8.0;
const CORNER: f64 = 16.0;
/// The point that connects the window to the menu bar.
const TIP: Size = Size { w: 26.0, h: 9.0 };

const NONACTIVATING: usize = 1 << 7;
const BUFFERED: usize = 2;
const STATUS_BAR_LEVEL: isize = 25;
const ALL_SPACES: usize = 1 << 0;
const OVER_FULL_SCREEN: usize = 1 << 8;
/// Distance kept from the sides of the screen.
const SCREEN_MARGIN: f64 = 8.0;

/// Creates the window, still hidden, with `view` as its content.
pub fn create(view: Id, icon: Rect) -> Id {
    // Borderless, and clicking it never takes focus from the current app.
    let window = msg![msg![cls(c"NSPanel"), c"alloc"; Id], c"initWithContentRect:styleMask:backing:defer:",
        rect(icon.x, icon.y - 100.0, WIDTH, 100.0) => Rect, NONACTIVATING => usize, BUFFERED => usize, false => bool; Id];
    msg![window, c"setBackgroundColor:", shared(c"NSColor", c"clearColor") => Id; ()];
    msg![window, c"setOpaque:", false => bool; ()];
    msg![window, c"setHasShadow:", true => bool; ()];
    msg![window, c"setLevel:", STATUS_BAR_LEVEL => isize; ()];
    msg![window, c"setCollectionBehavior:", ALL_SPACES | OVER_FULL_SCREEN => usize; ()];
    msg![window, c"setContentView:", view => Id; ()];
    window
}

/// The rounded background behind everything.
pub fn make_bubble() -> Id {
    let bubble = layer(c"CALayer", -3.0);
    msg![bubble, c"setCornerRadius:", CORNER => f64; ()];
    msg![bubble, c"setBorderWidth:", 1.0 / ui().scale => f64; ()];
    Tone::Background.ink().with(|c| msg![bubble, c"setBackgroundColor:", c => Id; ()]);
    Tone::Edge.ink().with(|c| msg![bubble, c"setBorderColor:", c => Id; ()]);
    bubble
}

/// Sizes the window for `height`, keeps it on the icon's screen, and points it at the icon.
pub fn fit(height: f64) {
    let u = ui();
    u.height = height;
    let middle = u.icon.x + u.icon.w / 2.0;
    let x = keep_on_screen(middle - WIDTH / 2.0, middle, u.icon.y);
    let total = height + TIP.h;
    msg![u.window, c"setFrame:display:", rect(x, u.icon.y - total, WIDTH, total) => Rect, false => bool; ()];
    msg![u.bubble, c"setFrame:", rect(0.0, 0.0, WIDTH, height) => Rect; ()];

    // The tip overlaps the bubble by a point to hide the border beneath it.
    let c = canvas(TIP.w, TIP.h + 1.0, true);
    c.tip(TIP, 1.0 / u.scale, Tone::Edge.ink());
    let at = (middle - x - TIP.w / 2.0).clamp(CORNER, WIDTH - CORNER - TIP.w);
    msg![u.tip, c"setFrame:", rect(at, height - 1.0, TIP.w, TIP.h + 1.0) => Rect; ()];
    set_image(u.tip, c);
    msg![u.window, c"invalidateShadow"; ()];
}

/// Height available between the icon and the bottom of its screen.
pub fn room() -> f64 {
    let icon = ui().icon;
    let mut room = 2000.0;
    screens(|f| {
        if contains(f, icon.x + icon.w / 2.0, icon.y) {
            room = icon.y - f.y - TIP.h - SCREEN_MARGIN;
        }
    });
    room
}

fn screens(mut f: impl FnMut(Rect)) {
    let all = shared(c"NSScreen", c"screens");
    for i in 0..msg![all, c"count"; usize] {
        f(msg![msg![all, c"objectAtIndex:", i => usize; Id], c"frame"; Rect]);
    }
}
fn contains(f: Rect, x: f64, y: f64) -> bool {
    x >= f.x && x < f.x + f.w && y >= f.y && y < f.y + f.h
}

/// Limits the window's left edge `x` to the screen that contains (`icon_x`, `icon_y`).
fn keep_on_screen(x: f64, icon_x: f64, icon_y: f64) -> f64 {
    let mut kept = x;
    screens(|f| {
        if contains(f, icon_x, icon_y) {
            kept = x.min(f.x + f.w - WIDTH - SCREEN_MARGIN).max(f.x + SCREEN_MARGIN);
        }
    });
    kept
}

/// A new layer in the window. Higher `z` is nearer the front.
pub fn layer(class: &CStr, z: f64) -> Id {
    let layer = shared(class, c"layer");
    msg![layer, c"setZPosition:", z => f64; ()];
    msg![msg![ui().view, c"layer"; Id], c"addSublayer:", layer => Id; ()];
    layer
}

/// A bitmap at the screen's resolution. See `Canvas::new` for `color`.
pub fn canvas(w: f64, h: f64, color: bool) -> Canvas {
    Canvas::new(w, h, ui().scale, color)
}

/// Displays a finished canvas in a layer.
pub fn set_image(layer: Id, canvas: Canvas) {
    let image = canvas.image();
    msg![layer, c"setContents:", image => Id; ()];
    if !image.is_null() {
        unsafe { CFRelease(image) };
    }
}
