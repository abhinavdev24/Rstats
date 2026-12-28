//! Area charts of the shared history.

use super::page::{add_layer, remove_layer, Color, Page, INNER};
use crate::history::{Sample, SAMPLES};
use crate::{msg, sys::*};
use core::ptr::null;

/// An area chart: a gradient seen through the shape of the data.
pub struct Chart {
    gradient: Id,
    shape: Id,
    /// Drawn hanging down from the top.
    down: bool,
}
impl Chart {
    pub fn new(color: Color, down: bool) -> Chart {
        let gradient = add_layer(c"CAGradientLayer", 1.0);
        let shape = shared(c"CAShapeLayer", c"layer");
        msg![gradient, c"setMask:", shape => Id; ()];
        // From the bottom to the top: strongest at the peaks, fading towards the axis.
        let (bottom, top) = if down { (1.0, 0.5) } else { (0.5, 1.0) };
        let colors = array(&[color.with_alpha(bottom), color.with_alpha(top)]);
        msg![gradient, c"setColors:", colors => Id; ()];
        Chart { gradient, shape, down }
    }

    /// Shows all samples across the page's width. `value` gives heights from 0 to 1.
    pub fn draw(&self, page: &Page, y: f64, h: f64, value: impl Fn(&Sample) -> f64) {
        let frame = rect(0.0, page.height - y - h, INNER, h);
        msg![self.gradient, c"setFrame:", frame => Rect; ()];
        msg![self.shape, c"setFrame:", rect(0.0, 0.0, INNER, h) => Rect; ()];
        let base = if self.down { h } else { 0.0 };
        unsafe {
            let p = CGPathCreateMutable();
            let mut open = false;
            let mut last = 0.0;
            for i in 0..SAMPLES {
                let s = page.record.sample(i);
                let x = i as f64 * INNER / (SAMPLES - 1) as f64;
                if s.is_gap() {
                    if open {
                        CGPathAddLineToPoint(p, null(), last, base);
                        CGPathCloseSubpath(p);
                    }
                    open = false;
                    continue;
                }
                let v = value(&s).clamp(0.0, 1.0) * h;
                if !open {
                    CGPathMoveToPoint(p, null(), x, base);
                    open = true;
                }
                CGPathAddLineToPoint(p, null(), x, if self.down { h - v } else { v });
                last = x;
            }
            if open {
                CGPathAddLineToPoint(p, null(), last, base);
                CGPathCloseSubpath(p);
            }
            msg![self.shape, c"setPath:", p => Id; ()];
            CFRelease(p);
        }
    }
}
impl Drop for Chart {
    fn drop(&mut self) {
        remove_layer(self.gradient);
    }
}
