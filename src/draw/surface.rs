//! A bitmap shared with the window server. Unlike a CGImage it is drawn into again and again,
//! so repeated updates leave no old copies behind.

use super::Canvas;
use crate::{msg, sys::*};

pub struct Surface {
    surface: Id,
    /// In pixels.
    width: usize,
    height: usize,
    color: bool,
}

impl Surface {
    pub const NONE: Surface = Surface { surface: NIL, width: 0, height: 0, color: true };

    /// Makes sure the surface has this size, then draws on it. `w` and `h` are in points.
    pub fn draw(&mut self, w: f64, h: f64, scale: f64, color: bool, f: impl FnOnce(&Canvas)) -> Id {
        let (pw, ph) = ((w * scale + 0.99) as usize, (h * scale + 0.99) as usize);
        if self.surface.is_null() || (pw, ph, color) != (self.width, self.height, self.color) {
            self.free();
            (self.width, self.height, self.color) = (pw, ph, color);
            let n = |v: usize| msg![cls(c"NSNumber"), c"numberWithUnsignedLong:", v => usize; Id];
            let (bytes, format) = if color { (4, *b"BGRA") } else { (1, *b"L008") };
            unsafe {
                let keys =
                    [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat];
                let values = [n(pw), n(ph), n(bytes), n(u32::from_be_bytes(format) as usize)];
                let properties = msg![cls(c"NSDictionary"), c"dictionaryWithObjects:forKeys:count:",
                    values.as_ptr() => *const Id, keys.as_ptr() => *const Id, 4 => usize; Id];
                self.surface = IOSurfaceCreate(properties);
            }
        }
        if self.surface.is_null() {
            return NIL;
        }
        unsafe {
            IOSurfaceLock(self.surface, 0, core::ptr::null_mut());
            let (base, row) = (IOSurfaceGetBaseAddress(self.surface), IOSurfaceGetBytesPerRow(self.surface));
            let canvas = Canvas::over(base, row, (pw, ph), h, scale, color);
            f(&canvas);
            canvas.finish();
            IOSurfaceUnlock(self.surface, 0, core::ptr::null_mut());
        }
        self.surface
    }

    pub fn free(&mut self) {
        if !self.surface.is_null() {
            unsafe { CFRelease(self.surface) }
            self.surface = NIL;
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        self.free()
    }
}
