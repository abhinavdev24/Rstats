//! Pure logic: which way power flows, and the diagram geometry. No system calls.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    /// Charger to battery and laptop.
    Charging,
    /// Charger and battery to laptop.
    Assisting,
    /// Charger to laptop.
    AdapterOnly,
    /// Battery to laptop.
    Discharging,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Node {
    Charger,
    Battery,
    Laptop,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Link {
    pub from: Node,
    pub to: Node,
    pub watts: f64,
}

/// The diagram: one or two links, listed from top to bottom.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Graph {
    pub state: State,
    pub first: Link,
    pub second: Option<Link>,
}

/// Readings below this are treated as noise.
pub const DEADBAND: f64 = 0.3;

/// The plugged-in/charging booleans pick the state because they update instantly;
/// the wattages can lag a plug/unplug by a long time.
/// `battery` is signed: positive = charging, negative = discharging.
pub fn derive(external: bool, charging: bool, adapter: f64, battery: f64, load: f64) -> Graph {
    use Node::*;
    let link = |from, to, watts| Link { from, to, watts };
    if !external {
        Graph { state: State::Discharging, first: link(Battery, Laptop, -battery), second: None }
    } else if charging {
        Graph {
            state: State::Charging,
            first: link(Charger, Battery, battery),
            second: Some(link(Charger, Laptop, load)),
        }
    } else if battery < -DEADBAND {
        Graph {
            state: State::Assisting,
            first: link(Charger, Laptop, adapter),
            second: Some(link(Battery, Laptop, -battery)),
        }
    } else {
        Graph { state: State::AdapterOnly, first: link(Charger, Laptop, load), second: None }
    }
}

/// Total thickness of the flow, however many streams share it.
pub const PIPE: f64 = 100.0;
/// Gap between two stacked nodes.
pub const GAP: f64 = 16.0;
/// Smallest a node may be squeezed to, so its icon still fits.
pub const MIN_NODE: f64 = 40.0;

/// Splits `PIPE` between two streams in proportion to their power.
pub fn split(a: f64, b: f64) -> (f64, f64) {
    let (a, b) = (a.abs(), b.abs());
    let sum = a + b;
    let top = if sum > 0.0 { a / sum * PIPE } else { PIPE / 2.0 };
    let top = top.clamp(MIN_NODE, PIPE - MIN_NODE);
    (top, PIPE - top)
}

/// Height of the area the diagram is centred in.
pub const HEIGHT: f64 = 120.0;

/// Where a ribbon starts and ends vertically, measured up from the bottom of the flow area.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ribbon {
    /// Bottom edge at the left end.
    pub from: f64,
    /// Bottom edge at the right end.
    pub to: f64,
    pub thickness: f64,
}

/// Lays out one ribbon per link. The side with two nodes spreads them apart by `GAP`; on the
/// shared side the ribbons stay joined, so the flow keeps its total thickness throughout.
pub fn ribbons(graph: &Graph) -> (Ribbon, Option<Ribbon>) {
    let bottom = (HEIGHT - PIPE) / 2.0;
    let Some(second) = graph.second else {
        return (Ribbon { from: bottom, to: bottom, thickness: PIPE }, None);
    };
    let (upper, lower) = split(graph.first.watts, second.watts);
    // Bottom edges of the (upper, lower) ribbon where they are joined and where they are apart.
    let joined = (bottom + lower, bottom);
    let apart = (joined.0 + GAP / 2.0, joined.1 - GAP / 2.0);
    let (from, to) = if graph.first.from == second.from { (joined, apart) } else { (apart, joined) };
    (
        Ribbon { from: from.0, to: to.0, thickness: upper },
        Some(Ribbon { from: from.1, to: to.1, thickness: lower }),
    )
}

#[cfg(test)]
mod tests {
    use super::{Node::*, *};
    fn l(from: Node, to: Node, watts: f64) -> Link {
        Link { from, to, watts }
    }

    #[test]
    fn charging() {
        let g = derive(true, true, 30., 10., 20.);
        assert_eq!(
            g,
            Graph {
                state: State::Charging,
                first: l(Charger, Battery, 10.),
                second: Some(l(Charger, Laptop, 20.))
            }
        );
    }
    #[test]
    fn assisting() {
        let g = derive(true, false, 28., -32., 60.);
        assert_eq!(
            g,
            Graph {
                state: State::Assisting,
                first: l(Charger, Laptop, 28.),
                second: Some(l(Battery, Laptop, 32.))
            }
        );
    }
    #[test]
    fn adapter_only() {
        let g = derive(true, false, 15., 0., 15.);
        assert_eq!(g, Graph { state: State::AdapterOnly, first: l(Charger, Laptop, 15.), second: None });
    }
    #[test]
    fn discharging() {
        let g = derive(false, false, 0., -12., 12.);
        assert_eq!(g, Graph { state: State::Discharging, first: l(Battery, Laptop, 12.), second: None });
    }
    #[test]
    fn deadband() {
        assert_eq!(derive(true, false, 15., 0.1, 15.).state, State::AdapterOnly);
        assert_eq!(derive(true, false, 10., -(DEADBAND + 0.01), 15.).state, State::Assisting);
        assert_eq!(derive(true, false, 10., -(DEADBAND - 0.01), 15.).state, State::AdapterOnly);
    }
    #[test]
    fn no_adapter_always_discharges() {
        assert_eq!(derive(false, false, 0., 5., 5.).state, State::Discharging);
    }
    #[test]
    fn booleans_beat_stale_watts() {
        assert_eq!(derive(true, true, 0., -12., 12.).state, State::Charging);
        assert_eq!(derive(false, false, 30., 10., 20.).state, State::Discharging);
    }
    #[test]
    fn split_is_proportional_with_a_floor() {
        assert_eq!(split(1., 1.), (50., 50.));
        assert_eq!(split(0., 0.), (50., 50.));
        assert_eq!(split(1., 99.), (40., 60.));
        assert_eq!(split(-99., 1.), (60., 40.));
        assert_eq!(split(45., 55.), (45., 55.));
    }
    #[test]
    fn ribbons_keep_their_thickness_and_order() {
        let (a, b) = ribbons(&derive(true, true, 65., 18., 47.));
        let b = b.unwrap();
        assert_eq!(a.thickness + b.thickness, PIPE);
        assert_eq!(a.from, b.from + b.thickness); // joined at the charger
        assert_eq!(a.to, b.to + b.thickness + GAP); // apart at the other end
    }
    #[test]
    fn ribbons_join_at_the_laptop_when_assisting() {
        let (a, b) = ribbons(&derive(true, false, 28., -32., 60.));
        let b = b.unwrap();
        assert_eq!(a.to, b.to + b.thickness);
        assert_eq!(a.from, b.from + b.thickness + GAP);
    }
}
