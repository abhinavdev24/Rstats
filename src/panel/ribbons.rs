//! The charge bar and power flow diagram, drawn as in PowerFlow. Only the colours are our
//! own: they mean the same as those of the battery in the menu bar. The window server animates the
//! ribbons, so this process does no work per frame. Boxes and icons are part of the page's bitmap.

use super::page::{add_layer, remove_layer, supply_color, Page, INNER};
use super::window::{canvas, set_image};
use crate::draw::icons::{self, Op};
use crate::draw::{font, is_dark, weight, Align, Ink, Tone};
use crate::flow::{self, Graph, Link, Node, State};
use crate::read::battery::{Snapshot, Status, Supply};
use crate::{fmt, msg, sys::*};
use core::ptr::null;

/// Space above and beside the diagram.
pub const EDGE: f64 = 8.0;

// PowerFlow is always dark. The dark look uses its grays, and the light look the page's own.

/// Text and icons.
fn ink() -> Ink {
    if is_dark() {
        Ink::Gray(1.0, 1.0)
    } else {
        Tone::Text.ink()
    }
}
/// The charger's rating.
fn dim() -> Ink {
    if is_dark() {
        Ink::Gray(1.0, 0.7)
    } else {
        Tone::Dim.ink()
    }
}
/// Tracks and boxes, over the background.
fn faint() -> Ink {
    if is_dark() {
        Ink::Gray(1.0, 0.08)
    } else {
        Tone::Box.ink()
    }
}

/// Width of the diagram.
const W: f64 = INNER - 2.0 * EDGE;
/// Charge bar.
const BAR_H: f64 = 34.0;
const SPACE: f64 = 14.0;
/// Width of the charger, battery and laptop boxes.
const NODE_W: f64 = 46.0;
/// Everything, from the space above the charge bar down.
pub const HEIGHT: f64 = EDGE + BAR_H + SPACE + flow::HEIGHT;

/// Seconds the light takes to pass through a ribbon.
pub const ROUND: f64 = 1.6;
/// Size of the label in the middle of a ribbon.
const LABEL: Size = Size { w: 100.0, h: 14.0 };

/// `CAFrameRateRange`: minimum, maximum and preferred frames per second.
#[repr(C)]
struct FrameRate(f32, f32, f32);

/// A gradient that moves sideways, seen through a ribbon-shaped mask, with a label on top.
pub struct Ribbon {
    gradient: Id,
    shape: Id,
    label: Id,
}

/// The colour for what supplies the power, as a CGColor.
fn color(s: Supply, alpha: f64) -> Id {
    let name = supply_color(s).name();
    // System colours turn into fixed ones for whichever appearance is current.
    let appearance = cls(c"NSAppearance");
    let before = msg![appearance, c"currentAppearance"; Id];
    let look = if is_dark() { c"NSAppearanceNameDarkAqua" } else { c"NSAppearanceNameAqua" };
    let look = msg![appearance, c"appearanceNamed:", ns(look.as_ptr()) => Id; Id];
    msg![appearance, c"setCurrentAppearance:", look => Id; ()];
    let c = msg![shared(c"NSColor", name), c"colorWithAlphaComponent:", alpha => f64; Id];
    let c = msg![c, c"CGColor"; Id];
    msg![appearance, c"setCurrentAppearance:", before => Id; ()];
    c
}

impl Ribbon {
    pub fn new() -> Ribbon {
        let r = Ribbon {
            gradient: add_layer(c"CAGradientLayer", 1.0),
            shape: shared(c"CAShapeLayer", c"layer"),
            label: add_layer(c"CALayer", 2.0),
        };
        msg![r.gradient, c"setMask:", r.shape => Id; ()];
        msg![r.gradient, c"setStartPoint:", Point { x: 0.0, y: 0.5 } => Point; ()];
        msg![r.gradient, c"setEndPoint:", Point { x: 1.0, y: 0.5 } => Point; ()];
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
        msg![anim, c"setDuration:", ROUND => f64; ()];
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

    fn update(&self, frame: Rect, link: &Link, span: flow::Ribbon, supply: Supply, pending: bool) {
        for l in [self.gradient, self.label] {
            msg![l, c"setHidden:", false => bool; ()];
        }
        msg![self.gradient, c"setFrame:", frame => Rect; ()];
        msg![self.shape, c"setFrame:", rect(0.0, 0.0, W, flow::HEIGHT) => Rect; ()];
        self.set_shape(span);
        let shades = array(&[color(supply, 0.35), color(supply, 0.9), color(supply, 0.35)]);
        msg![self.gradient, c"setColors:", shades => Id; ()];

        // Only the charger's readings can lag.
        let text = if pending && link.from == Node::Charger {
            fmt!(c"Measuring…")
        } else {
            fmt!(c"%.1f W", link.watts)
        };
        let c = canvas(LABEL.w, LABEL.h, true);
        let face = font(11.0, weight::SEMIBOLD);
        c.text(text.p(), LABEL.w / 2.0, LABEL.h / 2.0, face, ink(), Align::Center);
        let middle = frame.y + (span.from + span.to + span.thickness) / 2.0;
        let place = rect(frame.x + (W - LABEL.w) / 2.0, middle - LABEL.h / 2.0, LABEL.w, LABEL.h);
        msg![self.label, c"setFrame:", place => Rect; ()];
        set_image(self.label, c);
    }

    /// Two S-curves joined at the ends, running from the left box to the right one.
    fn set_shape(&self, span: flow::Ribbon) {
        let (x0, x1, mid) = (NODE_W, W - NODE_W, W / 2.0);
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

/// The layers of the diagram.
pub struct Diagram {
    bar: Id,
    ribbons: [Ribbon; 2],
}
impl Diagram {
    pub fn new() -> Diagram {
        Diagram { bar: add_layer(c"CALayer", 1.0), ribbons: [Ribbon::new(), Ribbon::new()] }
    }
    pub fn hide(&self) {
        msg![self.bar, c"setHidden:", true => bool; ()];
        self.ribbons.iter().for_each(Ribbon::hide);
    }

    /// Draws everything at the top of what is left of the page.
    pub fn draw(&self, p: &Page, graph: &Graph, s: &Snapshot) {
        self.draw_bar(p, graph.state, &s.status);

        let frame = rect(EDGE, p.height - p.y - HEIGHT, W, flow::HEIGHT);
        let supply = s.status.supply();
        let (first, second) = flow::ribbons(graph);
        self.ribbons[0].update(frame, &graph.first, first, supply, s.pending());
        match graph.second.as_ref().zip(second) {
            Some((link, span)) => self.ribbons[1].update(frame, link, span, supply, s.pending()),
            None => self.ribbons[1].hide(),
        }
        draw_nodes(p, graph, s.rated_w);
    }

    fn draw_bar(&self, p: &Page, state: State, status: &Status) {
        let percent = status.percent;
        let (r, cy) = (BAR_H / 2.0, BAR_H / 2.0);
        let c = canvas(W, BAR_H, true);
        c.fill(rect(0.0, 0.0, W, BAR_H), r, faint());
        let full = W * percent.clamp(0, 100) as f64 / 100.0;
        c.fill(rect(0.0, 0.0, full, BAR_H), r, Ink::Cg(color(status.supply(), 1.0)));
        c.text(fmt!(c"%d%%", percent).p(), 16.0, cy, font(13.0, weight::SEMIBOLD), ink(), Align::Left);
        let (icon, size): (&[Op], f64) = match state {
            State::Charging | State::Assisting => (&icons::BOLT, 16.0),
            State::AdapterOnly => (&icons::PLUG, 16.0),
            State::Discharging => (&icons::BATTERY, 18.0),
        };
        c.icon(icon, size, W / 2.0, cy, ink());
        msg![self.bar, c"setHidden:", false => bool; ()];
        let frame = rect(EDGE, p.height - p.y - EDGE - BAR_H, W, BAR_H);
        msg![self.bar, c"setFrame:", frame => Rect; ()];
        set_image(self.bar, c);
    }
}
impl Drop for Diagram {
    fn drop(&mut self) {
        remove_layer(self.bar);
    }
}

/// The boxes at the ends of the ribbons.
fn draw_nodes(p: &Page, g: &Graph, rated: f64) {
    let node = |n, on_left, y, h| draw_node(p, n, on_left, y, h, rated);
    let (a, b) = flow::ribbons(g);
    match (g.second, b) {
        // One box on the left feeding two on the right.
        (Some(second), Some(b)) if second.from == g.first.from => {
            node(g.first.from, true, b.from, flow::PIPE);
            node(g.first.to, false, a.to, a.thickness);
            node(second.to, false, b.to, b.thickness);
        }
        // Two boxes on the left feeding one on the right.
        (Some(second), Some(b)) => {
            node(g.first.from, true, a.from, a.thickness);
            node(second.from, true, b.from, b.thickness);
            node(second.to, false, b.to, flow::PIPE);
        }
        _ => {
            node(g.first.from, true, a.from, a.thickness);
            node(g.first.to, false, a.to, a.thickness);
        }
    }
}

/// `y` is the box's bottom edge, measured up from the bottom of the flow area. Only the outer
/// corners are round, so that the ribbon joins the box in a straight seam.
fn draw_node(p: &Page, n: Node, on_left: bool, y: f64, h: f64, rated: f64) {
    let x = EDGE + if on_left { 0.0 } else { W - NODE_W };
    let top = p.y + HEIGHT - y - h;
    p.canvas.fill_side(rect(x, top, NODE_W, h), 8.0, on_left, faint());
    let (cx, cy) = (x + NODE_W / 2.0, top + h / 2.0);
    let icon: &[Op] = match n {
        Node::Charger => &icons::BOLT,
        Node::Battery => &icons::BATTERY,
        Node::Laptop => &icons::LAPTOP,
    };
    let rated = if n == Node::Charger { rated } else { 0.0 };
    p.canvas.icon(icon, 23.0, cx, if rated > 0.0 { cy - 8.0 } else { cy }, ink());
    if rated > 0.0 {
        let (text, face) = (fmt!(c"%.0fW", rated), font(10.0, weight::REGULAR));
        p.canvas.text(text.p(), cx, cy + 14.0, face, dim(), Align::Center);
    }
}
