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

/// Outlines nearer each other than this touch.
const TOUCH: f64 = 1e-9;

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
        across(&self.outline, uv)
    }
}

/// How far a point is from the nearest point of the straight line
/// between two others, squared.
fn off_edge2(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (e, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let len2 = e[0] * e[0] + e[1] * e[1];
    let along = if len2 > 0.0 {
        ((w[0] * e[0] + w[1] * e[1]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let off = [w[0] - e[0] * along, w[1] - e[1] * along];
    off[0] * off[0] + off[1] * off[1]
}

/// The signed distance from a point to an outline drawn in the same
/// plane. Negative inside the outline.
fn across(outline: &[[f64; 2]], uv: [f64; 2]) -> f64 {
    let n = outline.len();
    let mut nearest = f64::INFINITY;
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        nearest = nearest.min(off_edge2(uv, a, b));
        // A line from the point along the first direction crosses
        // this edge.
        if (a[1] > uv[1]) != (b[1] > uv[1])
            && uv[0] < a[0] + (uv[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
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

/// Whether two outlines cross or touch: an edge of one meets an edge of
/// the other, or comes as near as makes no difference.
fn meet(one: &[[f64; 2]], other: &[[f64; 2]]) -> bool {
    let cross = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let edges = |outline: &[[f64; 2]], i: usize| (outline[i], outline[(i + 1) % outline.len()]);
    (0..one.len()).any(|i| {
        let (a, b) = edges(one, i);
        (0..other.len()).any(|j| {
            let (c, d) = edges(other, j);
            let crosses = (cross(a, b, c) > 0.0) != (cross(a, b, d) > 0.0)
                && (cross(c, d, a) > 0.0) != (cross(c, d, b) > 0.0);
            let apart2 = off_edge2(a, c, d)
                .min(off_edge2(b, c, d))
                .min(off_edge2(c, a, b))
                .min(off_edge2(d, a, b));
            crosses || apart2 <= TOUCH * TOUCH
        })
    })
}

/// A flat region: a plane, two directions that measure across it, and an
/// outline drawn in those directions, less the islands drawn inside it.
///
/// The tool that cuts it stands along `axis()`, which points away from the
/// material under the plane. A face and a pocket's floor are both this.
/// Which one it is, whether the outline is an open edge the tool may run
/// past or a wall it must stay inside, is said by the path planned for it.
/// An island is a loop inside the outline that is left out of the region:
/// what stands there is no part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    drawn: Drawn,
    /// Each island's outline, counter-clockwise seen from the tool.
    islands: Vec<Vec<[f64; 2]>>,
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
    /// The island with this number, from zero, cannot be left out of the
    /// region.
    Island(usize, IslandError),
}

/// Why a loop cannot be left out of a region as an island.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IslandError {
    /// Its outline has fewer than three points.
    TooFewPoints,
    /// Its outline's point with this number, from zero, is not finite.
    Point(usize),
    /// Its outline encloses no area.
    NoArea,
    /// It lies outside the region's outline.
    Outside,
    /// It crosses or touches the region's outline.
    Crosses,
    /// It crosses, touches, holds or lies within the island with this
    /// number, from zero.
    Meets(usize),
}

impl fmt::Display for IslandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IslandError::TooFewPoints => DrawnError::TooFewPoints.fmt(f),
            IslandError::Point(i) => DrawnError::Point(*i).fmt(f),
            IslandError::NoArea => DrawnError::NoArea.fmt(f),
            IslandError::Outside => write!(f, "it lies outside the region's outline"),
            IslandError::Crosses => write!(f, "it crosses or touches the region's outline"),
            IslandError::Meets(other) => {
                write!(f, "it touches or overlaps island {other}")
            }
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
        match *self {
            RegionError::Frame => DrawnError::Frame.fmt(f),
            RegionError::TooFewPoints => DrawnError::TooFewPoints.fmt(f),
            RegionError::Point(i) => DrawnError::Point(i).fmt(f),
            RegionError::NoArea => DrawnError::NoArea.fmt(f),
            RegionError::Island(i, why) => write!(f, "island {i}: {why}"),
        }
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
            islands: Vec::new(),
        })
    }

    /// The region less these islands as well: loops drawn in the same
    /// two directions, each wholly inside the outline, touching neither
    /// it nor each other. Each is kept running counter-clockwise seen
    /// from the tool, from its first point.
    pub fn less(mut self, islands: Vec<Vec<[f64; 2]>>) -> Result<Region, RegionError> {
        for island in islands {
            let at = self.islands.len();
            let fail = |why: IslandError| Err(RegionError::Island(at, why));
            let drawn = match Drawn::new(self.drawn.origin, self.drawn.u, self.drawn.v, island) {
                Ok(drawn) => drawn.outline,
                Err(DrawnError::Point(i)) => return fail(IslandError::Point(i)),
                Err(DrawnError::NoArea) => return fail(IslandError::NoArea),
                // The frame is the region's, which was found sound.
                Err(DrawnError::TooFewPoints | DrawnError::Frame) => {
                    return fail(IslandError::TooFewPoints)
                }
            };
            if meet(&drawn, &self.drawn.outline) {
                return fail(IslandError::Crosses);
            }
            if self.drawn.across(drawn[0]) >= 0.0 {
                return fail(IslandError::Outside);
            }
            let overlaps = |other: &Vec<[f64; 2]>| {
                meet(&drawn, other)
                    || across(other, drawn[0]) < 0.0
                    || across(&drawn, other[0]) < 0.0
            };
            if let Some(other) = self.islands.iter().position(overlaps) {
                return fail(IslandError::Meets(other));
            }
            self.islands.push(drawn);
        }
        Ok(self)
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

    /// The islands left out of the region, each as its outline,
    /// counter-clockwise seen from the tool.
    pub fn islands(&self) -> &[Vec<[f64; 2]>] {
        &self.islands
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

    /// Whether no corner of the region's edge points into it: the
    /// outline never turns inward and no island is left out of it.
    pub fn is_convex(&self) -> bool {
        self.islands.is_empty() && self.drawn.is_convex()
    }

    /// The signed distance, in the plane, from a point of it to the
    /// region's edge: its outline or an island's. Negative inside the
    /// region, which is inside the outline and outside every island.
    fn across(&self, uv: [f64; 2]) -> f64 {
        // An island lies inside the outline and apart from the others,
        // so the nearest edge is the one that decides.
        self.islands
            .iter()
            .fold(self.drawn.across(uv), |d, island| {
                d.max(-across(island, uv))
            })
    }

    /// The signed distance from `p` to the space over the region: all
    /// that lies inside the outline, outside every island and above the
    /// plane, however high. Negative inside that space.
    pub fn distance_above(&self, p: P3) -> f64 {
        let (uv, height) = self.locate(p);
        both(self.across(uv), -height)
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

    /// A square of 20 about the origin.
    fn plate() -> Region {
        let outline = vec![[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];
        let (u, v) = (V3::new(0.6, 0.8, 0.0), V3::new(0.0, 0.0, 1.0));
        Region::new(P3::new(1.0, 2.0, 3.0), u, v, outline).expect("flat")
    }

    fn block(lo: [f64; 2], hi: [f64; 2]) -> Vec<[f64; 2]> {
        vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
    }

    #[test]
    fn the_space_over_an_island_is_no_part_of_the_space_over_its_region() {
        // An island given clockwise is turned round from its first point.
        let mut post = block([-2.0, -1.0], [4.0, 3.0]);
        post.reverse();
        let first = post[0];
        let f = plate()
            .less(vec![post, block([-8.0, -8.0], [-6.0, -6.0])])
            .expect("islands");
        assert_eq!(f.islands().len(), 2);
        assert_eq!(f.islands()[0][0], first);
        assert!(twice_area(&f.islands()[0]) > 0.0);
        assert!(!f.is_convex() && plate().is_convex());
        let d = |uv, h| f.distance_above(f.at(uv, h));
        // Over the island: as far outside as its nearest edge.
        assert!((d([1.0, 1.0], 9.0) - 2.0).abs() < 1e-12);
        assert!((d([3.5, 1.0], 9.0) - 0.5).abs() < 1e-12);
        // Under it: as far as where that edge meets the plane.
        assert!((d([1.0, 1.0], -0.5) - 4.25_f64.sqrt()).abs() < 1e-12);
        assert!((d([3.0, 1.0], -3.0) - 10.0_f64.sqrt()).abs() < 1e-12);
        // Beside it, under the plane: the plane.
        assert!((d([7.0, 1.0], -4.0) - 4.0).abs() < 1e-12);
        // Over the region: to the nearest of an island, the outline and
        // the plane.
        assert!((d([5.5, 1.0], 9.0) + 1.5).abs() < 1e-12);
        assert!((d([9.0, 1.0], 9.0) + 1.0).abs() < 1e-12);
        assert!((d([5.5, 1.0], 0.25) + 0.25).abs() < 1e-12);
        assert!((d([-5.0, -7.0], 9.0) + 1.0).abs() < 1e-12);
        // Off the island's corner, the corner.
        assert!((d([7.0, 7.0], 9.0) + 3.0).abs() < 1e-12);
        assert!((d([6.0, 6.0], 9.0) + 13.0_f64.sqrt()).abs() < 1e-12);
        // Outside the outline nothing of an island is nearer.
        assert!((d([13.0, 1.0], 9.0) - 3.0).abs() < 1e-12);
        // A true distance: it changes by no more than the way gone.
        let step = 0.37;
        for i in 0..40 {
            for j in 0..40 {
                let uv = [-14.0 + 0.7 * i as f64, -14.0 + 0.7 * j as f64];
                for h in [-2.0, 0.3, 5.0] {
                    let here = d(uv, h);
                    for way in [[step, 0.0], [0.0, step], [0.6 * step, 0.8 * step]] {
                        let there = d([uv[0] + way[0], uv[1] + way[1]], h);
                        assert!((there - here).abs() <= step + 1e-12, "{uv:?}");
                    }
                    assert!((d(uv, h + step) - here).abs() <= step + 1e-12);
                }
            }
        }
    }

    #[test]
    fn an_island_that_is_not_wholly_inside_and_apart_from_the_others_is_refused() {
        let less = |islands: Vec<Vec<[f64; 2]>>| plate().less(islands).map(|_| ());
        let island = |why| Err(RegionError::Island(0, why));
        assert_eq!(less(vec![]), Ok(()));
        assert_eq!(
            less(vec![block([12.0, 0.0], [14.0, 2.0])]),
            island(IslandError::Outside)
        );
        // Round the whole outline.
        assert_eq!(
            less(vec![block([-12.0, -12.0], [12.0, 12.0])]),
            island(IslandError::Outside)
        );
        assert_eq!(
            less(vec![block([8.0, 0.0], [12.0, 2.0])]),
            island(IslandError::Crosses)
        );
        // Touching the outline along an edge, and at a corner.
        assert_eq!(
            less(vec![block([8.0, 0.0], [10.0, 2.0])]),
            island(IslandError::Crosses)
        );
        assert_eq!(
            less(vec![vec![[10.0, 0.0], [8.0, 1.0], [8.0, -1.0]]]),
            island(IslandError::Crosses)
        );
        assert_eq!(
            less(vec![block([0.0, 0.0], [0.0, 2.0])]),
            island(IslandError::NoArea)
        );
        assert_eq!(
            less(vec![vec![[0.0, 0.0], [1.0, 0.0]]]),
            island(IslandError::TooFewPoints)
        );
        assert_eq!(
            less(vec![vec![[0.0, 0.0], [1.0, f64::NAN], [1.0, 1.0]]]),
            island(IslandError::Point(1))
        );
        // Two that cross, two that touch, and one inside another, either
        // way round.
        let first = block([-4.0, -4.0], [0.0, 0.0]);
        for second in [
            block([-2.0, -2.0], [2.0, 2.0]),
            block([0.0, -4.0], [3.0, 0.0]),
            block([-3.0, -3.0], [-1.0, -1.0]),
            block([-6.0, -6.0], [2.0, 2.0]),
        ] {
            assert_eq!(
                less(vec![first.clone(), second]),
                Err(RegionError::Island(1, IslandError::Meets(0)))
            );
        }
        assert_eq!(less(vec![first, block([0.5, -4.0], [3.0, 0.0])]), Ok(()));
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
