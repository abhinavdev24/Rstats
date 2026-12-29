//! CPU drawing with CoreGraphics and CoreText. AppKit's own drawing (popovers,
//! layer-backed views) starts a GPU renderer that costs tens of MB.

pub mod icons;
pub mod surface;

use crate::{msg, sys::*};
use core::ffi::c_char;
use core::ptr::null;
use icons::Op;

static mut DARK: bool = true;
/// Chooses between the light and the dark look. Call once, before drawing.
pub fn set_dark(dark: bool) {
    unsafe { DARK = dark }
}
/// Whether the window has the dark look.
pub fn is_dark() -> bool {
    unsafe { DARK }
}
/// The window's grays, following the system's appearance.
#[derive(Clone, Copy)]
pub enum Tone {
    Background,
    Text,
    /// Secondary text.
    Dim,
    /// Lines and empty tracks.
    Faint,
    /// Boxes behind content.
    Box,
    /// The unused part of rings and bars.
    Rest,
    /// The window's outline.
    Edge,
}
impl Tone {
    pub fn ink(self) -> Ink {
        let (light, dark) = match self {
            Tone::Background => (1.0, 0.16),
            Tone::Text => (0.11, 0.96),
            Tone::Dim => (0.43, 0.64),
            Tone::Faint => (0.90, 0.24),
            Tone::Box => (0.93, 0.23),
            Tone::Rest => (0.84, 0.34),
            Tone::Edge => (0.78, 0.36),
        };
        Ink::Gray(if unsafe { DARK } { dark } else { light }, 1.0)
    }
}

#[derive(Clone, Copy)]
pub enum Ink {
    /// White level and alpha.
    Gray(f64, f64),
    /// Red, green and blue in sRGB. Unlike system colours these need no conversion.
    Rgb(f64, f64, f64),
    /// A borrowed CGColor.
    Cg(Id),
}
impl Ink {
    /// Runs `f` with this ink as a CGColor.
    pub fn with(self, f: impl FnOnce(Id)) {
        match self {
            Ink::Cg(c) => f(c),
            Ink::Rgb(r, g, b) => unsafe {
                let c = CGColorCreateSRGB(r, g, b, 1.0);
                f(c);
                CFRelease(c);
            },
            Ink::Gray(w, a) => unsafe {
                let c = CGColorCreateGenericGrayGamma2_2(w, a);
                f(c);
                CFRelease(c);
            },
        }
    }
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Values of `NSFontWeight`.
pub mod weight {
    pub const REGULAR: f64 = 0.0;
    pub const MEDIUM: f64 = 0.23;
    pub const SEMIBOLD: f64 = 0.3;
    pub const BOLD: f64 = 0.4;
}

/// The system font. `weight` is one of the `weight` constants.
pub fn font(size: f64, weight: f64) -> Id {
    msg![cls(c"NSFont"), c"systemFontOfSize:weight:", size => f64, weight => f64; Id]
}

/// One laid-out line of text.
pub struct Line {
    line: Cf,
    pub width: f64,
    rise: f64,
}
impl Line {
    pub fn new(s: *const c_char, font: Id, ink: Ink) -> Line {
        let mut line = Line { line: null(), width: 0.0, rise: 0.0 };
        ink.with(|color| unsafe {
            let (keys, values) = ([kCTFontAttributeName, kCTForegroundColorAttributeName], [font, color]);
            let text = msg![msg![cls(c"NSAttributedString"), c"alloc"; Id], c"initWithString:attributes:",
                ns(s) => Id, dictionary(keys, values) => Id; Id];
            line.line = CTLineCreateWithAttributedString(text);
            CFRelease(text);
            let (mut up, mut down) = (0.0, 0.0);
            line.width = CTLineGetTypographicBounds(line.line, &mut up, &mut down, null());
            line.rise = (up - down) / 2.0; // baseline, below the vertical middle
        });
        line
    }
    /// Shortens the line with an ellipsis if it is wider than `width`.
    pub fn fit(mut self, width: f64, font: Id, ink: Ink) -> Line {
        const AT_END: u32 = 1;
        if self.width > width {
            let dots = Line::new(c"…".as_ptr(), font, ink);
            unsafe {
                let short = CTLineCreateTruncatedLine(self.line, width, AT_END, dots.line);
                if !short.is_null() {
                    CFRelease(self.line);
                    self.line = short;
                    self.width = width;
                }
            }
        }
        self
    }
    /// Adds the outlines of the letters to a path, with the text's vertical middle at `y`,
    /// measured up from the bottom. Coloured text drawn this way needs no bitmap.
    pub fn outline(&self, path: Id, x: f64, y: f64) {
        unsafe {
            for run in crate::read::cf::items(CTLineGetGlyphRuns(self.line)) {
                let n = CTRunGetGlyphCount(run).min(32);
                let (mut glyphs, mut at) = ([0u16; 32], [Point::default(); 32]);
                CTRunGetGlyphs(run, Range(0, n), glyphs.as_mut_ptr());
                CTRunGetPositions(run, Range(0, n), at.as_mut_ptr());
                let font = CFDictionaryGetValue(CTRunGetAttributes(run), kCTFontAttributeName);
                for i in 0..n as usize {
                    let glyph = CTFontCreatePathForGlyph(font, glyphs[i], null());
                    if !glyph.is_null() {
                        let shift = [1.0, 0.0, 0.0, 1.0, x + at[i].x, y - self.rise + at[i].y];
                        CGPathAddPath(path, &shift, glyph);
                        CFRelease(glyph);
                    }
                }
            }
        }
    }
}
impl Drop for Line {
    fn drop(&mut self) {
        unsafe { CFRelease(self.line) }
    }
}

/// `CGBitmapInfo` values: premultiplied alpha in the display's native byte order, and no alpha.
const BGRA: u32 = 2 | 2 << 12;
const GRAY: u32 = 0;

/// Something to draw on. Coordinates are points, y down from the top.
pub struct Canvas {
    ctx: Id,
    h: f64,
}
impl Canvas {
    /// A new bitmap: transparent colour (4 bytes per pixel), or opaque gray (1 byte per pixel).
    pub fn new(w: f64, h: f64, scale: f64, color: bool) -> Canvas {
        unsafe {
            let (space, info) =
                if color { (kCGColorSpaceSRGB, BGRA) } else { (kCGColorSpaceGenericGrayGamma2_2, GRAY) };
            let space = CGColorSpaceCreateWithName(space);
            let ctx =
                CGBitmapContextCreate(NIL, (w * scale) as usize, (h * scale) as usize, 8, 0, space, info);
            CFRelease(space);
            CGContextScaleCTM(ctx, scale, scale);
            let c = Canvas { ctx, h };
            if !color {
                c.fill(rect(0.0, 0.0, w, h), 0.0, Tone::Background.ink());
            }
            c
        }
    }
    /// Draws on existing memory of `size` pixels, after clearing it.
    pub fn over(data: Id, row: usize, size: (usize, usize), h: f64, scale: f64, color: bool) -> Canvas {
        unsafe {
            let (space, info) =
                if color { (kCGColorSpaceSRGB, BGRA) } else { (kCGColorSpaceGenericGrayGamma2_2, GRAY) };
            let space = CGColorSpaceCreateWithName(space);
            let ctx = CGBitmapContextCreate(data, size.0, size.1, 8, row, space, info);
            CFRelease(space);
            let all = rect(0.0, 0.0, size.0 as f64, size.1 as f64);
            if color {
                CGContextClearRect(ctx, all);
            } else {
                Tone::Background.ink().with(|c| {
                    CGContextSetFillColorWithColor(ctx, c);
                    CGContextFillRect(ctx, all);
                });
            }
            CGContextScaleCTM(ctx, scale, scale);
            Canvas { ctx, h }
        }
    }
    /// Ends drawing on existing memory.
    pub fn finish(self) {
        unsafe { CFRelease(self.ctx) }
    }
    /// Ends drawing and returns the image, which the caller owns.
    pub fn image(self) -> Id {
        unsafe {
            if self.ctx.is_null() {
                return NIL;
            }
            let i = CGBitmapContextCreateImage(self.ctx);
            CFRelease(self.ctx);
            i
        }
    }

    /// Adds a rounded rectangle to the current path.
    fn add(&self, r: Rect, radius: f64) {
        let limit = r.w.min(r.h) / 2.0; // CoreGraphics aborts on larger radii
        let radius = radius.min(limit);
        if limit <= 0.0 {
            return;
        }
        unsafe {
            let p =
                CGPathCreateWithRoundedRect(rect(r.x, self.h - r.y - r.h, r.w, r.h), radius, radius, null());
            CGContextAddPath(self.ctx, p);
            CFRelease(p);
        }
    }
    /// Sets the colour for both filling and stroking.
    fn ink(&self, ink: Ink) {
        ink.with(|c| unsafe {
            CGContextSetFillColorWithColor(self.ctx, c);
            CGContextSetStrokeColorWithColor(self.ctx, c);
        });
    }
    pub fn fill(&self, r: Rect, radius: f64, ink: Ink) {
        self.ink(ink);
        self.add(r, radius);
        unsafe { CGContextFillPath(self.ctx) }
    }
    pub fn outline(&self, r: Rect, radius: f64, width: f64, ink: Ink) {
        self.ink(ink);
        self.add(r, radius);
        unsafe {
            CGContextSetLineWidth(self.ctx, width);
            CGContextStrokePath(self.ctx)
        }
    }
    /// Everything that `f` draws becomes a hole, which shows what is behind the canvas.
    pub fn cut_out(&self, f: impl FnOnce()) {
        const DESTINATION_OUT: i32 = 23;
        unsafe {
            CGContextSaveGState(self.ctx);
            CGContextSetBlendMode(self.ctx, DESTINATION_OUT);
            f();
            CGContextRestoreGState(self.ctx);
        }
    }
    /// Fills only the part of a rounded box that lies left of `end`.
    pub fn fill_until(&self, r: Rect, radius: f64, end: f64, ink: Ink) {
        unsafe {
            CGContextSaveGState(self.ctx);
            CGContextClipToRect(self.ctx, rect(r.x, self.h - r.y - r.h, end - r.x, r.h));
            self.fill(r, radius, ink);
            CGContextRestoreGState(self.ctx);
        }
    }
    /// Fills a box that is rounded on its left or right side only.
    pub fn fill_side(&self, r: Rect, radius: f64, left: bool, ink: Ink) {
        unsafe {
            CGContextSaveGState(self.ctx);
            CGContextClipToRect(self.ctx, rect(r.x, self.h - r.y - r.h, r.w, r.h));
            self.fill(rect(if left { r.x } else { r.x - radius }, r.y, r.w + radius, r.h), radius, ink);
            CGContextRestoreGState(self.ctx);
        }
    }
    pub fn image_at(&self, image: Id, r: Rect) {
        const HIGH: i32 = 3;
        unsafe {
            CGContextSetInterpolationQuality(self.ctx, HIGH);
            CGContextDrawImage(self.ctx, rect(r.x, self.h - r.y - r.h, r.w, r.h), image);
        }
    }
    /// The window's pointer: a rounded point rising from the bottom edge, plus one point of overlap.
    pub fn tip(&self, s: Size, line: f64, edge: Ink) {
        unsafe {
            let (m, h) = (s.w / 2.0, s.h);
            for stroke in [false, true] {
                // Inset by half a line so the stroke stays inside the bitmap.
                let p = CGPathCreateMutable();
                let top = h + 1.0 - line / 2.0;
                let base = 1.0 - line / 2.0;
                CGPathMoveToPoint(p, null(), 0.0, base);
                CGPathAddCurveToPoint(p, null(), m * 0.42, base, m * 0.56, h * 0.42, m * 0.76, h * 0.74);
                CGPathAddCurveToPoint(p, null(), m * 0.88, h * 0.93, m * 0.94, top, m, top);
                CGPathAddCurveToPoint(p, null(), m * 1.06, top, m * 1.12, h * 0.93, m * 1.24, h * 0.74);
                CGPathAddCurveToPoint(p, null(), m * 1.44, h * 0.42, m * 1.58, base, s.w, base);
                if !stroke {
                    CGPathAddLineToPoint(p, null(), s.w, 0.0);
                    CGPathAddLineToPoint(p, null(), 0.0, 0.0);
                }
                CGContextAddPath(self.ctx, p);
                CFRelease(p);
                self.ink(if stroke { edge } else { Tone::Background.ink() });
                CGContextSetLineWidth(self.ctx, line);
                if stroke {
                    CGContextStrokePath(self.ctx)
                } else {
                    CGContextFillPath(self.ctx)
                }
            }
        }
    }
    /// Draws a line of text, vertically centred on `cy`.
    pub fn line(&self, l: &Line, x: f64, cy: f64, align: Align) {
        let x = match align {
            Align::Left => x,
            Align::Center => x - l.width / 2.0,
            Align::Right => x - l.width,
        };
        let y = ((self.h - cy - l.rise) * 2.0 + 0.5) as i64 as f64 / 2.0; // whole Retina pixels keep text sharp
        unsafe {
            CGContextSetTextPosition(self.ctx, x, y);
            CTLineDraw(l.line, self.ctx)
        }
    }
    pub fn text(&self, s: *const c_char, x: f64, cy: f64, font: Id, ink: Ink, align: Align) {
        self.line(&Line::new(s, font, ink), x, cy, align)
    }
    /// Draws an icon centred on (cx, cy). `size` is the side of its 16-unit box.
    pub fn icon(&self, ops: &[Op], size: f64, cx: f64, cy: f64, ink: Ink) {
        unsafe {
            CGContextSaveGState(self.ctx);
            CGContextTranslateCTM(self.ctx, cx - size / 2.0, self.h - cy + size / 2.0);
            CGContextScaleCTM(self.ctx, size / 16.0, -size / 16.0);
            CGContextSetLineCap(self.ctx, 1); // round
            CGContextSetLineJoin(self.ctx, 1); // round
            self.ink(ink);
            let f = |v: f32| v as f64;
            for op in ops {
                match *op {
                    Op::M(x, y) => CGContextMoveToPoint(self.ctx, f(x), f(y)),
                    Op::L(x, y) => CGContextAddLineToPoint(self.ctx, f(x), f(y)),
                    Op::Q(a, b, x, y) => CGContextAddQuadCurveToPoint(self.ctx, f(a), f(b), f(x), f(y)),
                    Op::Arc(x, y, r, from, to) => {
                        CGContextAddArc(self.ctx, f(x), f(y), f(r), f(from), f(to), 0)
                    }
                    Op::Box(x, y, w, h, r) => {
                        let p = CGPathCreateWithRoundedRect(rect(f(x), f(y), f(w), f(h)), f(r), f(r), null());
                        CGContextAddPath(self.ctx, p);
                        CFRelease(p);
                    }
                    Op::Fill => CGContextFillPath(self.ctx),
                    Op::Stroke(w) => {
                        CGContextSetLineWidth(self.ctx, f(w));
                        CGContextStrokePath(self.ctx)
                    }
                }
            }
            CGContextRestoreGState(self.ctx);
        }
    }
}
