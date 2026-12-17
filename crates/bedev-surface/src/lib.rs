//! Surfaces: the faces of a part that a path is planned for.
//!
//! A surface is geometry in a setup frame and nothing else. It does not say
//! which tool cuts it or how.

mod extrude;

use std::fmt;

use bedev_math::{P3, V3};

pub use extrude::{Extrude, ExtrudeError, ToolSide};

/// How far a frame's directions may be from unit length and from square
/// to each other.
const FRAME_EPS: f64 = 1e-9;

/// A loop drawn in a frame: a plane, two directions that measure across
/// it, and an outline drawn in those directions.
#[derive(Debug, Clone, PartialEq)]
struct Drawn {
    origin: P3,
    u: V3,
    v: V3,
    outline: Vec<[f64; 2]>,
}

/// Why a loop could not be drawn in a frame.
#[derive(Debug, Clone, PartialEq)]
enum DrawnError {
    Frame,
    TooFewPoints,
    Point(usize),
    NoArea,
}

impl fmt::Display for DrawnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DrawnError::Frame => write!(
                f,
                "the plane's two directions must be finite, of unit length and square to each other"
            ),
            DrawnError::TooFewPoints => write!(f, "an outline needs at least three points"),
            DrawnError::Point(i) => write!(f, "outline point {i} is not a finite number"),
            DrawnError::NoArea => write!(f, "the outline encloses no area"),
        }
    }
}

/// Twice the area an outline encloses, positive when it runs
/// counter-clockwise.
fn twice_area(outline: &[[f64; 2]]) -> f64 {
    let n = outline.len();
    (0..n)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// The signed distance to what lies inside both of two spaces, from the
/// signed distance to each, when the two are measured in directions
/// square to each other. Negative inside both.
fn both(a: f64, b: f64) -> f64 {
    if a <= 0.0 && b <= 0.0 {
        a.max(b)
    } else {
        let (a, b) = (a.max(0.0), b.max(0.0));
        (a * a + b * b).sqrt()
    }
}

impl Drawn {
    /// A loop in the plane through `origin`, measured along `u` and `v`.
    /// The outline is kept running counter-clockwise seen from the side
    /// `u` crossed with `v` points to, and is turned round if it was given
    /// the other way.
    fn new(origin: P3, u: V3, v: V3, mut outline: Vec<[f64; 2]>) -> Result<Drawn, DrawnError> {
        let finite = |w: V3| w.x.is_finite() && w.y.is_finite() && w.z.is_finite();
        let unit = |w: V3| (w.length() - 1.0).abs() <= FRAME_EPS;
        let placed = origin.x.is_finite() && origin.y.is_finite() && origin.z.is_finite();
        if !(placed && finite(u) && finite(v) && unit(u) && unit(v) && u.dot(v).abs() <= FRAME_EPS)
        {
            return Err(DrawnError::Frame);
        }
        if outline.len() < 3 {
            return Err(DrawnError::TooFewPoints);
        }
        if let Some(i) = outline
            .iter()
            .position(|p| !(p[0].is_finite() && p[1].is_finite()))
        {
            return Err(DrawnError::Point(i));
        }
        let area = twice_area(&outline);
        if area == 0.0 {
            return Err(DrawnError::NoArea);
        }
        if area < 0.0 {
            // The first point stays first.
            outline[1..].reverse();
        }
        Ok(Drawn {
            origin,
            u,
            v,
            outline,
        })
    }

    /// The direction square to the plane that the outline runs
    /// counter-clockwise seen from.
    fn axis(&self) -> V3 {
        self.u.cross(self.v)
    }

    /// The point at these distances along the two directions and this
    /// height above the plane.
    fn at(&self, uv: [f64; 2], height: f64) -> P3 {
        self.origin + self.u * uv[0] + self.v * uv[1] + self.axis() * height
    }

    /// Where a point lies: its distances along the two directions, and its
    /// height above the plane.
    fn locate(&self, p: P3) -> ([f64; 2], f64) {
        let d = p - self.origin;
        ([d.dot(self.u), d.dot(self.v)], d.dot(self.axis()))
    }

    /// Whether the outline never turns inward.
    fn is_convex(&self) -> bool {
        let n = self.outline.len();
        (0..n).all(|i| {
            let (a, b, c) = (
                self.outline[i],
                self.outline[(i + 1) % n],
                self.outline[(i + 2) % n],
            );
            (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) >= 0.0
        })
    }

    /// The signed distance, in the plane, from a point of it to the
    /// outline. Negative inside the outline.
    fn across(&self, uv: [f64; 2]) -> f64 {
        let n = self.outline.len();
        let mut nearest = f64::INFINITY;
        let mut inside = false;
        for i in 0..n {
            let (a, b) = (self.outline[i], self.outline[(i + 1) % n]);
            let (e, w) = ([b[0] - a[0], b[1] - a[1]], [uv[0] - a[0], uv[1] - a[1]]);
            let len2 = e[0] * e[0] + e[1] * e[1];
            let along = if len2 > 0.0 {
                ((w[0] * e[0] + w[1] * e[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let off = [w[0] - e[0] * along, w[1] - e[1] * along];
            nearest = nearest.min(off[0] * off[0] + off[1] * off[1]);
            // A line from the point along the first direction crosses
            // this edge.
            if (a[1] > uv[1]) != (b[1] > uv[1])
                && uv[0] < a[0] + (uv[1] - a[1]) / (b[1] - a[1]) * e[0]
            {
                inside = !inside;
            }
        }
        if inside {
            -nearest.sqrt()
        } else {
            nearest.sqrt()
        }
    }
}

/// A flat region: a plane, two directions that measure across it, and an
/// outline drawn in those directions.
///
/// The tool that cuts it stands along `axis()`, which points away from the
/// material under the plane. A face and a pocket's floor are both this.
/// Which one it is, whether the outline is an open edge the tool may run
/// past or a wall it must stay inside, is said by the path planned for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    drawn: Drawn,
}

/// Why a flat region could not be made.
#[derive(Debug, Clone, PartialEq)]
pub enum RegionError {
    /// The origin or a direction is not finite, a direction is not of unit
    /// length, or the two are not square to each other.
    Frame,
    /// The outline has fewer than three points.
    TooFewPoints,
    /// The outline's point with this number, from zero, is not finite.
    Point(usize),
    /// The outline encloses no area.
    NoArea,
}

impl RegionError {
    fn drawn(&self) -> DrawnError {
        match *self {
            RegionError::Frame => DrawnError::Frame,
            RegionError::TooFewPoints => DrawnError::TooFewPoints,
            RegionError::Point(i) => DrawnError::Point(i),
            RegionError::NoArea => DrawnError::NoArea,
        }
    }
}

impl From<DrawnError> for RegionError {
    fn from(e: DrawnError) -> RegionError {
        match e {
            DrawnError::Frame => RegionError::Frame,
            DrawnError::TooFewPoints => RegionError::TooFewPoints,
            DrawnError::Point(i) => RegionError::Point(i),
            DrawnError::NoArea => RegionError::NoArea,
        }
    }
}

impl fmt::Display for RegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.drawn().fmt(f)
    }
}

impl std::error::Error for RegionError {}

impl Region {
    /// A flat region through `origin`, measured along `u` and `v`. The
    /// outline is kept running counter-clockwise seen from the tool, and
    /// is turned round if it was given the other way.
    pub fn new(origin: P3, u: V3, v: V3, outline: Vec<[f64; 2]>) -> Result<Region, RegionError> {
        Ok(Region {
            drawn: Drawn::new(origin, u, v, outline)?,
        })
    }

    /// The direction a tool cutting this region stands along: out of the
    /// material, square to the plane.
    pub fn axis(&self) -> V3 {
        self.drawn.axis()
    }

    /// The outline, counter-clockwise seen from the tool, as distances
    /// along the two directions.
    pub fn outline(&self) -> &[[f64; 2]] {
        &self.drawn.outline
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

    /// Whether the outline never turns inward.
    pub fn is_convex(&self) -> bool {
        self.drawn.is_convex()
    }

    /// The signed distance from `p` to the space over the region: all
    /// that lies inside the outline and above the plane, however high.
    /// Negative inside that space.
    pub fn distance_above(&self, p: P3) -> f64 {
        let (uv, height) = self.locate(p);
        both(self.drawn.across(uv), -height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<[f64; 2]> {
        vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]]
    }

    #[test]
    fn the_axis_is_square_to_both_directions_and_points_at_the_tool() {
        let f = Region::new(P3::ORIGIN, V3::X, V3::Y, square()).expect("flat");
        assert_eq!(f.axis(), V3::Z);
        let g = Region::new(P3::ORIGIN, V3::Y, V3::Z, square()).expect("flat");
        assert_eq!(g.axis(), V3::X);
    }

    #[test]
    fn a_point_placed_is_found_again() {
        let u = V3::new(0.6, 0.8, 0.0);
        let v = V3::new(0.0, 0.0, 1.0);
        let f = Region::new(P3::new(1.0, 2.0, 3.0), u, v, square()).expect("flat");
        let (uv, h) = f.locate(f.at([2.5, -1.5], 0.75));
        assert!((uv[0] - 2.5).abs() < 1e-12 && (uv[1] + 1.5).abs() < 1e-12);
        assert!((h - 0.75).abs() < 1e-12);
    }

    #[test]
    fn an_outline_given_clockwise_is_turned_round_from_the_same_first_point() {
        let mut clockwise = square();
        clockwise.reverse();
        let first = clockwise[0];
        let f = Region::new(P3::ORIGIN, V3::X, V3::Y, clockwise).expect("flat");
        assert_eq!(f.outline()[0], first);
        assert!(twice_area(f.outline()) > 0.0);
        assert!(f.is_convex());
    }

    #[test]
    fn an_outline_that_turns_inward_is_not_convex() {
        let l = vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [1.0, 1.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ];
        assert!(!Region::new(P3::ORIGIN, V3::X, V3::Y, l)
            .expect("flat")
            .is_convex());
    }

    #[test]
    fn the_space_over_a_region_is_measured_from_its_walls_and_its_plane() {
        let u = V3::new(0.6, 0.8, 0.0);
        let v = V3::new(0.0, 0.0, 1.0);
        let f = Region::new(P3::new(1.0, 2.0, 3.0), u, v, square()).expect("flat");
        let d = |uv, h| f.distance_above(f.at(uv, h));
        assert!((d([2.0, 1.5], 5.0) + 1.5).abs() < 1e-12);
        assert!((d([2.0, 1.5], 0.25) + 0.25).abs() < 1e-12);
        assert!((d([0.5, 1.5], 9.0) + 0.5).abs() < 1e-12);
        assert!((d([2.0, 1.5], -2.0) - 2.0).abs() < 1e-12);
        assert!((d([-3.0, 1.5], 9.0) - 3.0).abs() < 1e-12);
        assert!((d([7.0, 7.0], -12.0) - 13.0).abs() < 1e-12);

        // The notch of an outline that turns inward is outside it.
        let l = vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [1.0, 1.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ];
        let f = Region::new(P3::ORIGIN, V3::X, V3::Y, l).expect("flat");
        assert!((f.distance_above(P3::new(2.0, 2.0, 5.0)) - 1.0).abs() < 1e-12);
        assert!((f.distance_above(P3::new(0.5, 2.0, 5.0)) + 0.5).abs() < 1e-12);
    }

    #[test]
    fn what_is_not_a_flat_region_is_refused() {
        let make = |u, v, o| Region::new(P3::ORIGIN, u, v, o);
        assert_eq!(
            make(V3::new(2.0, 0.0, 0.0), V3::Y, square()),
            Err(RegionError::Frame)
        );
        assert_eq!(make(V3::X, V3::X, square()), Err(RegionError::Frame));
        assert_eq!(
            make(V3::X, V3::Y, square()[..2].to_vec()),
            Err(RegionError::TooFewPoints)
        );
        let mut bad = square();
        bad[2][1] = f64::NAN;
        assert_eq!(make(V3::X, V3::Y, bad), Err(RegionError::Point(2)));
        let line = vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]];
        assert_eq!(make(V3::X, V3::Y, line), Err(RegionError::NoArea));
    }
}
