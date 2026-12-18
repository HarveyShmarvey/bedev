//! The walls a loop makes when it is carried along its frame's normal.

use std::fmt;

use bedev_math::{P3, V3};

use crate::{both, Drawn, DrawnError, Outline, OutlineError};

/// Which side of a loop's walls the tool is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSide {
    /// Inside the loop: the walls of a pocket or a bore.
    Inside,
    /// Outside the loop: the walls of a boss.
    Outside,
}

/// The walls a loop makes when it is carried along its frame's normal: a
/// plane, two directions that measure across it, an outline drawn in those
/// directions, and the two heights above the plane the walls run between.
///
/// The tool that cuts them stands along `axis()`, beside them, on the side
/// `tool_side()` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Extrude {
    drawn: Drawn,
    low: f64,
    high: f64,
    tool_side: ToolSide,
}

/// Why a loop's walls could not be made.
#[derive(Debug, Clone, PartialEq)]
pub enum ExtrudeError {
    /// The origin or a direction is not finite, a direction is not of unit
    /// length, or the two are not square to each other.
    Frame,
    /// The outline has fewer than three points and no arc.
    TooFewPoints,
    /// The outline's point with this number, from zero, is not finite.
    Point(usize),
    /// The edge that leaves the outline's point with this number, from
    /// zero, is no arc: its ends are not the same distance from its
    /// centre, or it has no radius.
    Arc(usize),
    /// The outline encloses no area.
    NoArea,
    /// A height is not finite, or the low end is not below the high end.
    Heights,
}

impl From<DrawnError> for ExtrudeError {
    fn from(e: DrawnError) -> ExtrudeError {
        match e {
            DrawnError::Frame => ExtrudeError::Frame,
            DrawnError::TooFewPoints => ExtrudeError::TooFewPoints,
            DrawnError::Point(i) => ExtrudeError::Point(i),
            DrawnError::Arc(i) => ExtrudeError::Arc(i),
            DrawnError::NoArea => ExtrudeError::NoArea,
        }
    }
}

impl From<OutlineError> for ExtrudeError {
    fn from(e: OutlineError) -> ExtrudeError {
        DrawnError::from(e).into()
    }
}

impl fmt::Display for ExtrudeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            ExtrudeError::Frame => DrawnError::Frame.fmt(f),
            ExtrudeError::TooFewPoints => DrawnError::TooFewPoints.fmt(f),
            ExtrudeError::Point(i) => DrawnError::Point(i).fmt(f),
            ExtrudeError::Arc(i) => DrawnError::Arc(i).fmt(f),
            ExtrudeError::NoArea => DrawnError::NoArea.fmt(f),
            ExtrudeError::Heights => write!(
                f,
                "the walls' two heights must be finite, the low end below the high end"
            ),
        }
    }
}

impl std::error::Error for ExtrudeError {}

impl Extrude {
    /// The walls of the loop with straight edges between these corners,
    /// drawn in the plane through `origin`, measured along `u` and `v`,
    /// from `low` to `high` above that plane, with the tool on `tool_side`
    /// of them. The outline is kept running counter-clockwise seen from
    /// the tool's shank, and is turned round if it was given the other
    /// way.
    pub fn new(
        origin: P3,
        u: V3,
        v: V3,
        outline: Vec<[f64; 2]>,
        low: f64,
        high: f64,
        tool_side: ToolSide,
    ) -> Result<Extrude, ExtrudeError> {
        let outline = Outline::polygon(outline);
        Extrude::of(origin, u, v, outline, low, high, tool_side)
    }

    /// The walls of a loop whose edges are lines or arcs, as `new` makes
    /// them. Where the loop has an arc the wall is round.
    pub fn of(
        origin: P3,
        u: V3,
        v: V3,
        outline: Outline,
        low: f64,
        high: f64,
        tool_side: ToolSide,
    ) -> Result<Extrude, ExtrudeError> {
        let drawn = Drawn::new(origin, u, v, outline)?;
        if !(low.is_finite() && high.is_finite() && low < high) {
            return Err(ExtrudeError::Heights);
        }
        Ok(Extrude {
            drawn,
            low,
            high,
            tool_side,
        })
    }

    /// The direction a tool cutting these walls stands along: the one the
    /// loop was carried along, from the low end to the high.
    pub fn axis(&self) -> V3 {
        self.drawn.axis()
    }

    /// The outline's corners, counter-clockwise seen from the tool's
    /// shank, as distances along the two directions. The edge between two
    /// of them may be an arc: `true_outline` says.
    pub fn outline(&self) -> &[[f64; 2]] {
        self.drawn.outline.corners()
    }

    /// The outline as it is: its corners and the line or arc that leaves
    /// each, counter-clockwise seen from the tool's shank.
    pub fn true_outline(&self) -> &Outline {
        &self.drawn.outline
    }

    /// Whether an edge of the outline is an arc.
    pub fn has_arc(&self) -> bool {
        self.drawn.outline.has_arc()
    }

    /// The height of the walls' low end above the plane.
    pub fn low(&self) -> f64 {
        self.low
    }

    /// The height of the walls' high end above the plane.
    pub fn high(&self) -> f64 {
        self.high
    }

    /// Which side of the walls the tool is on.
    pub fn tool_side(&self) -> ToolSide {
        self.tool_side
    }

    /// The point at these distances along the two directions and this
    /// height above the plane.
    pub fn at(&self, uv: [f64; 2], height: f64) -> P3 {
        self.drawn.at(uv, height)
    }

    /// Where a point lies: its distances along the two directions, and its
    /// height above the plane.
    pub fn locate(&self, p: P3) -> ([f64; 2], f64) {
        self.drawn.locate(p)
    }

    /// Whether the outline never turns inward: no corner of it points
    /// into it and no arc of it bulges inward.
    pub fn is_convex(&self) -> bool {
        self.drawn.is_convex()
    }

    /// The signed distance from `p` to the space the tool's side of the
    /// walls takes, between their two heights: all that lies inside the
    /// outline for a tool inside, all that lies outside it for a tool
    /// outside. Negative inside that space.
    pub fn distance_tool_side(&self, p: P3) -> f64 {
        let (uv, height) = self.locate(p);
        let across = match self.tool_side {
            ToolSide::Inside => self.drawn.across(uv),
            ToolSide::Outside => -self.drawn.across(uv),
        };
        both(across, (self.low - height).max(height - self.high))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_math::Portable;

    fn square() -> Vec<[f64; 2]> {
        vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]]
    }

    /// The walls of a 4 by 3 loop from 1 to 6 above a plane that stands
    /// along nothing in particular.
    fn walls(tool_side: ToolSide) -> Extrude {
        let u = V3::new(0.6, 0.8, 0.0);
        let v = V3::new(0.0, 0.0, 1.0);
        Extrude::new(P3::new(1.0, 2.0, 3.0), u, v, square(), 1.0, 6.0, tool_side).expect("walls")
    }

    #[test]
    fn walls_say_what_they_were_made_from() {
        let w = walls(ToolSide::Outside);
        assert_eq!(w.axis(), V3::new(0.8, -0.6, 0.0));
        assert_eq!((w.low(), w.high()), (1.0, 6.0));
        assert_eq!(w.tool_side(), ToolSide::Outside);
        assert!(w.is_convex());
        let (uv, h) = w.locate(w.at([2.5, -1.5], 0.75));
        assert!((uv[0] - 2.5).abs() < 1e-12 && (uv[1] + 1.5).abs() < 1e-12);
        assert!((h - 0.75).abs() < 1e-12);
    }

    #[test]
    fn an_outline_given_clockwise_is_turned_round_from_the_same_first_point() {
        let mut clockwise = square();
        clockwise.reverse();
        let first = clockwise[0];
        let w = Extrude::new(
            P3::ORIGIN,
            V3::X,
            V3::Y,
            clockwise,
            0.0,
            1.0,
            ToolSide::Inside,
        )
        .expect("walls");
        assert_eq!(w.outline()[0], first);
        assert_eq!(
            w.outline(),
            [[0.0, 3.0], [0.0, 0.0], [4.0, 0.0], [4.0, 3.0]]
        );
    }

    #[test]
    fn a_tool_inside_takes_the_space_inside_the_outline_between_the_heights() {
        let w = walls(ToolSide::Inside);
        let d = |uv, h| w.distance_tool_side(w.at(uv, h));
        // Inside: the nearest of the walls and the two ends.
        assert!((d([2.0, 1.5], 3.5) + 1.5).abs() < 1e-12);
        assert!((d([0.5, 1.5], 3.5) + 0.5).abs() < 1e-12);
        assert!((d([2.0, 1.5], 1.25) + 0.25).abs() < 1e-12);
        assert!((d([2.0, 1.5], 5.5) + 0.5).abs() < 1e-12);
        assert!(d([4.0, 1.5], 3.5).abs() < 1e-12, "on a wall");
        // Beside the walls, within the heights.
        assert!((d([-3.0, 1.5], 3.5) - 3.0).abs() < 1e-12);
        assert!((d([7.0, 7.0], 3.5) - 5.0).abs() < 1e-12);
        // Below the low end and above the high one.
        assert!((d([2.0, 1.5], -1.0) - 2.0).abs() < 1e-12);
        assert!((d([2.0, 1.5], 8.0) - 2.0).abs() < 1e-12);
        // Off an edge of an end: across and along together.
        assert!((d([7.0, 1.5], 10.0) - 5.0).abs() < 1e-12);
        assert!((d([-4.0, 1.5], -2.0) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn a_tool_outside_takes_the_space_outside_the_outline_between_the_heights() {
        let w = walls(ToolSide::Outside);
        let d = |uv, h| w.distance_tool_side(w.at(uv, h));
        // Outside the outline: the nearest of the walls and the two ends.
        assert!((d([-3.0, 1.5], 3.5) + 2.5).abs() < 1e-12);
        assert!((d([-0.5, 1.5], 3.5) + 0.5).abs() < 1e-12);
        assert!((d([-3.0, 1.5], 1.25) + 0.25).abs() < 1e-12);
        assert!((d([-3.0, 1.5], 5.5) + 0.5).abs() < 1e-12);
        // Off a corner the corner is the nearest of the walls.
        assert!((d([7.0, 7.0], 3.5) + 2.5).abs() < 1e-12);
        assert!((d([4.3, 3.4], 3.5) + 0.5).abs() < 1e-12);
        assert!(d([4.0, 1.5], 3.5).abs() < 1e-12, "on a wall");
        // Inside the outline is the boss: the nearest wall is how far.
        assert!((d([2.0, 1.5], 3.5) - 1.5).abs() < 1e-12);
        assert!((d([0.5, 1.5], 3.5) - 0.5).abs() < 1e-12);
        // Below the low end and above the high one.
        assert!((d([-3.0, 1.5], -1.0) - 2.0).abs() < 1e-12);
        assert!((d([-3.0, 1.5], 8.0) - 2.0).abs() < 1e-12);
        // Over the boss: across and along together.
        assert!((d([2.0, 1.5], 8.0) - 2.5).abs() < 1e-12);
        assert!((d([2.0, 1.5], -1.0) - 2.5).abs() < 1e-12);
    }

    /// The walls of a circle of radius 5 about 3 4 from 1 to 6 above the
    /// same plane.
    fn round(tool_side: ToolSide) -> Extrude {
        let u = V3::new(0.6, 0.8, 0.0);
        let v = V3::new(0.0, 0.0, 1.0);
        let circle = Outline::circle([3.0, 4.0], 5.0);
        Extrude::of(P3::new(1.0, 2.0, 3.0), u, v, circle, 1.0, 6.0, tool_side).expect("walls")
    }

    #[test]
    fn round_walls_are_measured_from_the_circle_itself() {
        let bore = round(ToolSide::Inside);
        assert!(bore.has_arc() && bore.is_convex());
        let d = |uv, h| bore.distance_tool_side(bore.at(uv, h));
        assert!(
            (d([3.0, 4.0], 3.5) + 2.5).abs() < 1e-12,
            "the ends are nearer"
        );
        assert!((d([6.0, 8.0], 3.5)).abs() < 1e-12, "on the wall: 3 4 5");
        assert!((d([5.4, 7.2], 3.5) + 1.0).abs() < 1e-12);
        assert!((d([9.0, 12.0], 3.5) - 5.0).abs() < 1e-12);
        assert!((d([9.0, 12.0], 18.0) - 13.0).abs() < 1e-12, "5 12 13");
        let boss = round(ToolSide::Outside);
        let d = |uv, h| boss.distance_tool_side(boss.at(uv, h));
        assert!(
            (d([9.0, 12.0], 3.5) + 2.5).abs() < 1e-12,
            "the ends are nearer"
        );
        assert!((d([6.6, 8.8], 3.5) + 1.0).abs() < 1e-12);
        assert!((d([5.4, 7.2], 3.5) - 1.0).abs() < 1e-12);
        assert!((d([3.0, 4.0], 3.5) - 5.0).abs() < 1e-12);
        // Nearer the wall than the ends, the two sides are each other's
        // opposite everywhere round it.
        for k in 0..32 {
            let (sin, cos) = (f64::from(k) * 0.2).psin_cos();
            for r in [3.5, 4.5, 5.0, 5.5, 6.5] {
                let p = bore.at([3.0 + r * cos, 4.0 + r * sin], 3.5);
                let (inside, outside) = (bore.distance_tool_side(p), boss.distance_tool_side(p));
                assert!((inside + outside).abs() < 1e-12);
                assert!((inside - (r - 5.0)).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn nearer_the_walls_than_their_ends_the_two_sides_are_each_others_opposite() {
        let (inside, outside) = (walls(ToolSide::Inside), walls(ToolSide::Outside));
        for uv in [[2.0, 1.5], [0.5, 2.5], [-1.0, 1.5], [5.0, 4.0], [4.3, 3.4]] {
            let p = inside.at(uv, 3.5);
            assert_eq!(inside.distance_tool_side(p), -outside.distance_tool_side(p));
        }
    }

    #[test]
    fn what_are_not_walls_is_refused() {
        let make =
            |u, v, o, low, high| Extrude::new(P3::ORIGIN, u, v, o, low, high, ToolSide::Inside);
        assert_eq!(
            make(V3::new(2.0, 0.0, 0.0), V3::Y, square(), 0.0, 1.0),
            Err(ExtrudeError::Frame)
        );
        assert_eq!(
            make(V3::X, V3::Y, square()[..2].to_vec(), 0.0, 1.0),
            Err(ExtrudeError::TooFewPoints)
        );
        let mut bad = square();
        bad[2][1] = f64::NAN;
        assert_eq!(
            make(V3::X, V3::Y, bad, 0.0, 1.0),
            Err(ExtrudeError::Point(2))
        );
        let line = vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]];
        assert_eq!(
            make(V3::X, V3::Y, line, 0.0, 1.0),
            Err(ExtrudeError::NoArea)
        );
        assert_eq!(
            make(V3::X, V3::Y, square(), 1.0, 1.0),
            Err(ExtrudeError::Heights)
        );
        assert_eq!(
            make(V3::X, V3::Y, square(), 2.0, 1.0),
            Err(ExtrudeError::Heights)
        );
        assert_eq!(
            make(V3::X, V3::Y, square(), 0.0, f64::INFINITY),
            Err(ExtrudeError::Heights)
        );
    }
}
