//! The app's icons as short drawing programs. Drawing them ourselves instead of loading
//! SF Symbols saves about 2 MB, plus 6 MB while the window opens.

/// Icon drawing steps, in a 16 x 16 box with y down.
#[derive(Clone, Copy)]
pub enum Op {
    /// Move to a point.
    M(f32, f32),
    /// Line to a point.
    L(f32, f32),
    /// Curve to a point: control point, then end point.
    Q(f32, f32, f32, f32),
    /// Centre, radius, start and end angle in radians.
    Arc(f32, f32, f32, f32, f32),
    /// x, y, width, height, corner radius.
    Box(f32, f32, f32, f32, f32),
    Fill,
    Stroke(f32),
}

use Op::*;

/// The battery outline and its terminal.
const SHELL: Op = Box(0.7, 4.4, 12.9, 7.2, 2.2);
const TIP: Op = Box(14.6, 6.6, 1.1, 2.8, 0.55);

/// Charger, charging.
pub static BOLT: [Op; 7] =
    [M(9.8, 0.8), L(3.2, 9.2), L(7.4, 9.2), L(6.2, 15.2), L(12.8, 6.6), L(8.6, 6.6), Fill];
/// On adapter.
pub static PLUG: [Op; 14] = [
    M(5.8, 1.6),
    L(5.8, 5.0),
    M(10.2, 1.6),
    L(10.2, 5.0),
    Stroke(1.6),
    M(3.4, 5.0),
    L(12.6, 5.0),
    L(12.6, 7.2),
    Q(12.6, 11.6, 8.0, 11.6),
    Q(3.4, 11.6, 3.4, 7.2),
    Fill,
    M(8.0, 11.0),
    L(8.0, 14.8),
    Stroke(1.6),
];
/// Full battery.
pub static BATTERY: [Op; 6] = [SHELL, Stroke(1.1), Box(2.3, 6.0, 9.7, 4.0, 0.9), Fill, TIP, Fill];
pub static LAPTOP: [Op; 5] =
    [Box(2.6, 3.0, 10.8, 7.6, 1.3), Stroke(1.1), M(0.9, 12.5), L(15.1, 12.5), Stroke(1.4)];
/// Force quit.
pub static CROSS: [Op; 5] = [M(3.5, 3.5), L(12.5, 12.5), M(12.5, 3.5), L(3.5, 12.5), Stroke(2.0)];
/// Opens Activity Monitor.
pub static BARS: [Op; 4] =
    [Box(1.5, 8.5, 3.4, 6.0, 0.8), Box(6.3, 1.5, 3.4, 13.0, 0.8), Box(11.1, 5.0, 3.4, 9.5, 0.8), Fill];
/// Refresh and reset buttons.
pub static AGAIN: [Op; 6] =
    [Arc(8.0, 8.4, 5.2, -0.9, 4.4), Stroke(1.4), M(8.2, 1.2), L(11.8, 4.2), L(8.0, 6.6), Fill];
