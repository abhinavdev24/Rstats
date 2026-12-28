//! The power flow diagram. Ribbons are animated by the window server, so this process does no
//! work per frame. Boxes and icons are part of the page's bitmap.

use super::page::{add_layer, remove_layer, Color, Page, INNER};
use crate::draw::{font, icons, weight, Line, Tone};
use crate::flow::{self, Graph, Link, Node, State};
use crate::{fmt, msg, sys::*};
use core::ptr::null;

/// Width of the charger, battery and laptop boxes.
const NODE_W: f64 = 46.0;

/// `CAFrameRateRange`: minimum, maximum and preferred frames per second.
#[repr(C)]
struct FrameRate(f32, f32, f32);

/// A gradient that moves sideways, seen through a ribbon-shaped mask, with a label on top.
pub struct Ribbon {
    gradient: Id,
    shape: Id,
    label: Id,
}

fn color(s: State) -> Color {
    match s {
        State::Charging => Color::Green,
        State::Assisting => Color::Orange,
        State::AdapterOnly => Color::Blue,
        State::Discharging => Color::Yellow,
    }
}

impl Ribbon {
    pub fn new() -> Ribbon {
        let r = Ribbon {
            gradient: add_layer(c"CAGradientLayer", 1.0),
            shape: shared(c"CAShapeLayer", c"layer"),
            label: add_layer(c"CAShapeLayer", 2.0),
        };
        msg![r.gradient, c"setMask:", r.shape => Id; ()];
        msg![r.gradient, c"setStartPoint:", Point { x: 0.0, y: 0.5 } => Point; ()];
        msg![r.gradient, c"setEndPoint:", Point { x: 1.0, y: 0.5 } => Point; ()];
        Tone::Text.ink().with(|c| msg![r.label, c"setFillColor:", c => Id; ()]);
        let from = numbers([-0.5, -0.25, 0.0]);

        let still =
            msg![shared(c"NSWorkspace", c"sharedWorkspace"), c"accessibilityDisplayShouldReduceMotion"; bool];
        if still {
            msg![r.gradient, c"setLocations:", numbers([0.2, 0.5, 0.8]) => Id; ()];
            return r;
        }
        msg![r.gradient, c"setLocations:", from => Id; ()];
        let anim =
            msg![cls(c"CABasicAnimation"), c"animationWithKeyPath:", ns(c"locations".as_ptr()) => Id; Id];
        msg![anim, c"setFromValue:", from => Id; ()];
        msg![anim, c"setToValue:", numbers([1.0, 1.25, 1.5]) => Id; ()];
        msg![anim, c"setDuration:", 1.6 => f64; ()];
        msg![anim, c"setRepeatCount:", f32::INFINITY => f32; ()];
        msg![anim, c"setRemovedOnCompletion:", false => bool; ()];
        msg![anim, c"setPreferredFrameRateRange:", FrameRate(15.0, 30.0, 24.0) => FrameRate; ()];
        msg![r.gradient, c"addAnimation:forKey:", anim => Id, ns(c"shimmer".as_ptr()) => Id; ()];
        r
    }

    pub fn hide(&self) {
        msg![self.gradient, c"setHidden:", true => bool; ()];
        msg![self.label, c"setHidden:", true => bool; ()];
    }

    fn update(&self, frame: Rect, link: &Link, span: flow::Ribbon, state: State, pending: bool) {
        for l in [self.gradient, self.label] {
            msg![l, c"setHidden:", false => bool; ()];
            msg![l, c"setFrame:", frame => Rect; ()];
        }
        msg![self.shape, c"setFrame:", rect(0.0, 0.0, INNER, flow::HEIGHT) => Rect; ()];
        self.set_shape(span);
        let c = color(state);
        let shades = array(&[c.with_alpha(0.35), c.with_alpha(0.9), c.with_alpha(0.35)]);
        msg![self.gradient, c"setColors:", shades => Id; ()];

        // Only the charger's readings can lag.
        let text = if pending && link.from == Node::Charger {
            fmt!(c"Measuring…")
        } else {
            fmt!(c"%.1f W", link.watts)
        };
        let line = Line::new(text.p(), font(11.5, weight::SEMIBOLD), Tone::Text.ink());
        unsafe {
            let p = CGPathCreateMutable();
            let middle = (span.from + span.to + span.thickness) / 2.0;
            line.outline(p, (INNER - line.width) / 2.0, middle);
            msg![self.label, c"setPath:", p => Id; ()];
            CFRelease(p);
        }
    }

    /// Two S-curves joined at the ends, running from the left box to the right one.
    fn set_shape(&self, span: flow::Ribbon) {
        let (x0, x1, mid) = (NODE_W, INNER - NODE_W, INNER / 2.0);
        let (y0, y1, h) = (span.from, span.to, span.thickness);
        unsafe {
            let p = CGPathCreateMutable();
            CGPathMoveToPoint(p, null(), x0, y0);
            CGPathAddCurveToPoint(p, null(), mid, y0, mid, y1, x1, y1);
            CGPathAddLineToPoint(p, null(), x1, y1 + h);
            CGPathAddCurveToPoint(p, null(), mid, y1 + h, mid, y0 + h, x0, y0 + h);
            CGPathCloseSubpath(p);
            msg![self.shape, c"setPath:", p => Id; ()];
            CFRelease(p);
        }
    }
}
impl Drop for Ribbon {
    fn drop(&mut self) {
        remove_layer(self.gradient);
        remove_layer(self.label);
    }
}

/// An NSArray of three NSNumbers.
fn numbers(values: [f64; 3]) -> Id {
    array(&values.map(|v| msg![cls(c"NSNumber"), c"numberWithDouble:", v => f64; Id]))
}

/// Draws the diagram at the top of what is left of the page.
pub fn draw(p: &Page, layers: &[Ribbon; 2], graph: &Graph, pending: bool) {
    let frame = rect(0.0, p.height - p.y - flow::HEIGHT, INNER, flow::HEIGHT);
    let (first, second) = flow::ribbons(graph);
    layers[0].update(frame, &graph.first, first, graph.state, pending);
    match graph.second.as_ref().zip(second) {
        Some((link, span)) => layers[1].update(frame, link, span, graph.state, pending),
        None => layers[1].hide(),
    }

    let node = |n: Node, left: bool, bottom: f64, h: f64| {
        let x = if left { 0.0 } else { INNER - NODE_W };
        let y = p.y + flow::HEIGHT - bottom - h;
        p.canvas.fill(rect(x, y, NODE_W, h), 8.0, Tone::Box.ink());
        let icon: &[_] = match n {
            Node::Charger => &icons::PLUG,
            Node::Battery => &icons::BATTERY,
            Node::Laptop => &icons::LAPTOP,
        };
        p.canvas.icon(icon, 22.0, x + NODE_W / 2.0, y + h / 2.0, Tone::Text.ink());
    };
    let whole = |a: f64, b: f64| (a.min(b), flow::PIPE);
    match graph.second.zip(second) {
        None => {
            node(graph.first.from, true, first.from, first.thickness);
            node(graph.first.to, false, first.to, first.thickness);
        }
        // Two streams share one box, on the left when charging and on the right when assisting.
        Some((link, second)) => {
            let shared_left = graph.first.from == link.from;
            if shared_left {
                let (bottom, h) = whole(first.from, second.from);
                node(link.from, true, bottom, h);
                node(graph.first.to, false, first.to, first.thickness);
                node(link.to, false, second.to, second.thickness);
            } else {
                let (bottom, h) = whole(first.to, second.to);
                node(link.to, false, bottom, h);
                node(graph.first.from, true, first.from, first.thickness);
                node(link.from, true, second.from, second.thickness);
            }
        }
    }
}
