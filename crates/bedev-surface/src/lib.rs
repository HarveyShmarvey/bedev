//! Surfaces: the faces of a part that a path is planned for.
//!
//! A surface is geometry in a setup frame and nothing else. It does not say
//! which tool cuts it or how.

mod extrude;
mod foot;
mod outline;
mod ruled;

use std::fmt;

use bedev_math::{P3, V3};

pub use extrude::{BoundError, Break, Extrude, ExtrudeError, ToolSide};
pub use foot::FootError;
pub use outline::{carriers_meet, Edge, Outline, OutlineError, Piece};
pub use ruled::{Drawing, LoopError, Ruled, RuledError};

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
    outline: Outline,
}

/// Why a loop could not be drawn in a frame.
#[derive(Debug, Clone, PartialEq)]
enum DrawnError {
    Frame,
    TooFewPoints,
    Point(usize),
    Arc(usize),
    NoArea,
}

impl fmt::Display for DrawnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DrawnError::Frame => write!(
                f,
                "the plane's two directions must be finite, of unit length and square to each other"
            ),
            DrawnError::TooFewPoints => write!(
                f,
                "an outline needs at least three points, or an arc among its edges"
            ),
            DrawnError::Point(i) => write!(f, "outline point {i} is not a finite number"),
            DrawnError::Arc(i) => write!(
                f,
                "the arc that leaves outline point {i} does not have both its ends the same distance from its centre, and more than nothing"
            ),
            DrawnError::NoArea => write!(f, "the outline encloses no area"),
        }
    }
}

impl From<OutlineError> for DrawnError {
    fn from(e: OutlineError) -> DrawnError {
        match e {
            OutlineError::TooFewPoints => DrawnError::TooFewPoints,
            OutlineError::Point(i) => DrawnError::Point(i),
            OutlineError::Arc(i) => DrawnError::Arc(i),
        }
    }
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

/// An outline found sound, running counter-clockwise from its first
/// corner: turned round if it was given the other way.
fn sound(outline: Outline) -> Result<Outline, DrawnError> {
    let outline = Outline::new(outline.corners().to_vec(), outline.edges().to_vec())?;
    let area = outline.twice_area();
    if area == 0.0 {
        return Err(DrawnError::NoArea);
    }
    Ok(if area < 0.0 {
        outline.reversed()
    } else {
        outline
    })
}

impl Drawn {
    /// A loop in the plane through `origin`, measured along `u` and `v`.
    /// The outline is kept running counter-clockwise seen from the side
    /// `u` crossed with `v` points to, and is turned round if it was given
    /// the other way.
    fn new(origin: P3, u: V3, v: V3, outline: Outline) -> Result<Drawn, DrawnError> {
        let finite = |w: V3| w.x.is_finite() && w.y.is_finite() && w.z.is_finite();
        let unit = |w: V3| (w.length() - 1.0).abs() <= FRAME_EPS;
        let placed = origin.x.is_finite() && origin.y.is_finite() && origin.z.is_finite();
        if !(placed && finite(u) && finite(v) && unit(u) && unit(v) && u.dot(v).abs() <= FRAME_EPS)
        {
            return Err(DrawnError::Frame);
        }
        Ok(Drawn {
            origin,
            u,
            v,
            outline: sound(outline)?,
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
        self.outline.is_convex()
    }

    /// The signed distance, in the plane, from a point of it to the
    /// outline. Negative inside the outline.
    fn across(&self, uv: [f64; 2]) -> f64 {
        -self.outline.depth(uv)
    }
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
///
/// An edge of the outline or of an island is a straight line or an arc,
/// and every distance is measured to the true arc.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    drawn: Drawn,
    /// Each island's outline, counter-clockwise seen from the tool.
    islands: Vec<Outline>,
    /// The corners of each island's outline.
    island_corners: Vec<Vec<[f64; 2]>>,
    /// The radius of the round at the foot of the walls that stand on the
    /// outline, nothing where they have none, and of those on each
    /// island.
    foot: f64,
    island_feet: Vec<f64>,
}

/// Why a flat region could not be made.
#[derive(Debug, Clone, PartialEq)]
pub enum RegionError {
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
    /// The island with this number, from zero, cannot be left out of the
    /// region.
    Island(usize, IslandError),
}

/// Why a loop cannot be left out of a region as an island.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IslandError {
    /// Its outline has fewer than three points and no arc.
    TooFewPoints,
    /// Its outline's point with this number, from zero, is not finite.
    Point(usize),
    /// The edge that leaves its outline's point with this number, from
    /// zero, is no arc.
    Arc(usize),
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
            IslandError::Arc(i) => DrawnError::Arc(*i).fmt(f),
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
            DrawnError::Arc(i) => RegionError::Arc(i),
            DrawnError::NoArea => RegionError::NoArea,
        }
    }
}

impl From<OutlineError> for RegionError {
    fn from(e: OutlineError) -> RegionError {
        DrawnError::from(e).into()
    }
}

impl fmt::Display for RegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            RegionError::Frame => DrawnError::Frame.fmt(f),
            RegionError::TooFewPoints => DrawnError::TooFewPoints.fmt(f),
            RegionError::Point(i) => DrawnError::Point(i).fmt(f),
            RegionError::Arc(i) => DrawnError::Arc(i).fmt(f),
            RegionError::NoArea => DrawnError::NoArea.fmt(f),
            RegionError::Island(i, why) => write!(f, "island {i}: {why}"),
        }
    }
}

impl std::error::Error for RegionError {}

impl Region {
    /// A flat region through `origin`, measured along `u` and `v`, whose
    /// outline has straight edges between these corners. The outline is
    /// kept running counter-clockwise seen from the tool, and is turned
    /// round if it was given the other way.
    pub fn new(origin: P3, u: V3, v: V3, outline: Vec<[f64; 2]>) -> Result<Region, RegionError> {
        Region::of(origin, u, v, Outline::polygon(outline))
    }

    /// A flat region through `origin`, measured along `u` and `v`, within
    /// an outline whose edges are lines or arcs. The outline is kept
    /// running counter-clockwise seen from the tool, and is turned round
    /// if it was given the other way.
    pub fn of(origin: P3, u: V3, v: V3, outline: Outline) -> Result<Region, RegionError> {
        Ok(Region {
            drawn: Drawn::new(origin, u, v, outline)?,
            islands: Vec::new(),
            island_corners: Vec::new(),
            foot: 0.0,
            island_feet: Vec::new(),
        })
    }

    /// The region less these islands as well: loops with straight edges
    /// drawn in the same two directions, each wholly inside the outline,
    /// touching neither it nor each other. Each is kept running
    /// counter-clockwise seen from the tool, from its first point.
    pub fn less(self, islands: Vec<Vec<[f64; 2]>>) -> Result<Region, RegionError> {
        self.without(islands.into_iter().map(Outline::polygon).collect())
    }

    /// The region less these islands as well, as `less` leaves them out:
    /// loops whose edges are lines or arcs.
    pub fn without(mut self, islands: Vec<Outline>) -> Result<Region, RegionError> {
        for island in islands {
            let at = self.islands.len();
            let fail = |why: IslandError| Err(RegionError::Island(at, why));
            let drawn = match sound(island) {
                Ok(drawn) => drawn,
                Err(DrawnError::Point(i)) => return fail(IslandError::Point(i)),
                Err(DrawnError::Arc(i)) => return fail(IslandError::Arc(i)),
                Err(DrawnError::NoArea) => return fail(IslandError::NoArea),
                // The frame is the region's, which was found sound.
                Err(DrawnError::TooFewPoints | DrawnError::Frame) => {
                    return fail(IslandError::TooFewPoints)
                }
            };
            if drawn.apart(&self.drawn.outline) <= TOUCH {
                return fail(IslandError::Crosses);
            }
            if self.drawn.across(drawn.corners()[0]) >= 0.0 {
                return fail(IslandError::Outside);
            }
            let overlaps = |other: &Outline| {
                drawn.apart(other) <= TOUCH
                    || other.depth(drawn.corners()[0]) > 0.0
                    || drawn.depth(other.corners()[0]) > 0.0
            };
            if let Some(other) = self.islands.iter().position(overlaps) {
                return fail(IslandError::Meets(other));
            }
            self.island_corners.push(drawn.corners().to_vec());
            self.islands.push(drawn);
            self.island_feet.push(0.0);
        }
        Ok(self)
    }

    /// Tells the region of walls: where they state a round at their foot,
    /// their low end is in the region's plane, and their loop is the
    /// region's outline or one of its islands, the round stands on the
    /// region and is no part of the space over it. Walls that state none,
    /// and walls that stand elsewhere, change nothing.
    pub fn keep_foot(&mut self, walls: &Extrude) -> Result<(), FootError> {
        let Region {
            drawn,
            islands,
            foot,
            island_feet,
            ..
        } = self;
        let mut bounds = vec![foot::Bound {
            outline: &drawn.outline,
            side: ToolSide::Inside,
            foot,
        }];
        for (outline, foot) in islands.iter().zip(island_feet) {
            let side = ToolSide::Outside;
            bounds.push(foot::Bound {
                outline,
                side,
                foot,
            });
        }
        walls.tell(foot::Space {
            axis: drawn.axis(),
            locate: &|p| drawn.locate(p),
            bounds,
        })
    }

    /// The radius of the round at the foot of the walls that stand on the
    /// outline: nothing where they have none.
    pub fn foot(&self) -> f64 {
        self.foot
    }

    /// The radius of the round at the foot of the walls that stand on
    /// each island, in the islands' order: nothing where they have none.
    pub fn island_feet(&self) -> &[f64] {
        &self.island_feet
    }

    /// The direction a tool cutting this region stands along: out of the
    /// material, square to the plane.
    pub fn axis(&self) -> V3 {
        self.drawn.axis()
    }

    /// The outline's corners, counter-clockwise seen from the tool, as
    /// distances along the two directions. The edge between two of them
    /// may be an arc: `true_outline` says.
    pub fn outline(&self) -> &[[f64; 2]] {
        self.drawn.outline.corners()
    }

    /// The outline as it is: its corners and the line or arc that leaves
    /// each, counter-clockwise seen from the tool.
    pub fn true_outline(&self) -> &Outline {
        &self.drawn.outline
    }

    /// The islands left out of the region, each as its outline's
    /// corners, counter-clockwise seen from the tool. The edge between
    /// two of them may be an arc: `true_islands` says.
    pub fn islands(&self) -> &[Vec<[f64; 2]>] {
        &self.island_corners
    }

    /// The islands left out of the region, each as its outline is:
    /// corners and the line or arc that leaves each, counter-clockwise
    /// seen from the tool.
    pub fn true_islands(&self) -> &[Outline] {
        &self.islands
    }

    /// Whether an edge of the outline or of an island is an arc.
    pub fn has_arc(&self) -> bool {
        self.drawn.outline.has_arc() || self.islands.iter().any(Outline::has_arc)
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

    /// Whether nothing of the region's edge points into it: the outline
    /// never turns inward, no arc of it bulges inward, and no island is
    /// left out of it.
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
            .fold(self.drawn.across(uv), |d, island| d.max(island.depth(uv)))
    }

    /// The signed distance from `p` to the space over the region: all
    /// that lies inside the outline, outside every island and above the
    /// plane, however high, less the rounds at the foot of the walls that
    /// stand on its loops. Negative inside that space. With such a round
    /// it is nowhere more than the true distance.
    pub fn distance_above(&self, p: P3) -> f64 {
        let (uv, height) = self.locate(p);
        let mut distance = both(self.across(uv), -height);
        if height < self.foot {
            let round = foot::round(self.drawn.across(uv), height, self.foot);
            distance = distance.max(round.unwrap_or(distance));
        }
        for (island, &radius) in self.islands.iter().zip(&self.island_feet) {
            if height < radius {
                let round = foot::round(island.depth(uv), height, radius);
                distance = distance.max(round.unwrap_or(distance));
            }
        }
        distance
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
        assert!(f.true_outline().twice_area() > 0.0);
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

    /// A slot 10 wide with a half circle at each end, about the centres
    /// 0 5 and 20 5, and a round post 4 across in its middle, on a plane
    /// that stands along nothing in particular.
    fn slot() -> Region {
        let ccw = |centre| Edge::Arc { centre, ccw: true };
        let outline = Outline::new(
            vec![[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]],
            vec![Edge::Line, ccw([20.0, 5.0]), Edge::Line, ccw([0.0, 5.0])],
        )
        .expect("a slot");
        let (u, v) = (V3::new(0.6, 0.8, 0.0), V3::new(0.0, 0.0, 1.0));
        Region::of(P3::new(1.0, 2.0, 3.0), u, v, outline)
            .expect("flat")
            .without(vec![Outline::circle([10.0, 5.0], 2.0)])
            .expect("a post")
    }

    #[test]
    fn the_space_over_a_region_with_arcs_is_measured_from_the_arcs_themselves() {
        let f = slot();
        assert!(f.has_arc() && f.true_outline().is_convex());
        let d = |uv, h| f.distance_above(f.at(uv, h));
        // Inside a round end, and beyond it: from the arc.
        assert!((d([23.0, 5.0], 9.0) + 2.0).abs() < 1e-12);
        assert!((d([27.0, 5.0], 9.0) - 2.0).abs() < 1e-12);
        assert!((d([-3.0, 9.0], 9.0)).abs() < 1e-12, "on the arc: 3 4 5");
        assert!((d([-6.0, 13.0], 9.0) - 5.0).abs() < 1e-12);
        // Where the corners of the outline are there is no corner: the
        // arc leaves the straight side along it.
        assert!((d([20.0, 0.5], 9.0) + 0.5).abs() < 1e-12);
        assert!((d([24.0, 8.0], 9.0)).abs() < 1e-12, "on the arc: 4 3 5");
        // Beside a straight side.
        assert!((d([10.0, 9.0], 9.0) + 1.0).abs() < 1e-12);
        assert!((d([10.0, 12.0], 9.0) - 2.0).abs() < 1e-12);
        // Over the post, and beside it.
        assert!((d([10.0, 5.0], 9.0) - 2.0).abs() < 1e-12);
        assert!((d([11.0, 5.0], 9.0) - 1.0).abs() < 1e-12);
        assert!((d([13.0, 5.0], 9.0) + 1.0).abs() < 1e-12);
        assert!(
            (d([13.0, 9.0], 9.0) + 1.0).abs() < 1e-12,
            "the wall is nearer"
        );
        // Below the plane, and below it beyond the arc.
        assert!((d([23.0, 5.0], -3.0) - 3.0).abs() < 1e-12);
        assert!((d([28.0, 5.0], -4.0) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn a_region_with_arcs_keeps_them_whichever_way_round_it_is_given() {
        let f = slot();
        let turned = Region::of(
            P3::new(1.0, 2.0, 3.0),
            V3::new(0.6, 0.8, 0.0),
            V3::new(0.0, 0.0, 1.0),
            f.true_outline().reversed(),
        )
        .expect("flat")
        .without(vec![f.true_islands()[0].reversed()])
        .expect("a post");
        assert!(turned.true_outline().twice_area() > 0.0);
        assert!(turned.true_islands()[0].twice_area() > 0.0);
        assert_eq!(turned.outline()[0], f.outline()[0]);
        for uv in [
            [23.0, 5.0],
            [27.0, 5.0],
            [10.0, 5.0],
            [13.0, 9.0],
            [-6.0, 13.0],
        ] {
            let p = f.at(uv, 4.0);
            assert!((turned.distance_above(p) - f.distance_above(p)).abs() < 1e-12);
        }
        // The area is the true one: a 20 by 10 rectangle and a circle
        // of 10, less nothing for the post, which is no part of it.
        let area = 0.5 * f.true_outline().twice_area();
        assert!((area - (200.0 + 25.0 * std::f64::consts::PI)).abs() < 1e-9);
    }

    #[test]
    fn an_island_with_arcs_that_is_not_wholly_inside_is_refused() {
        let round = |centre, r| slot_less(Outline::circle(centre, r));
        let island = |why| RegionError::Island(0, why);
        assert!(round([10.0, 5.0], 4.9).is_ok());
        assert_eq!(
            round([10.0, 5.0], 5.0).err(),
            Some(island(IslandError::Crosses))
        );
        assert_eq!(
            round([24.0, 5.0], 1.5).err(),
            Some(island(IslandError::Crosses))
        );
        assert!(round([23.0, 5.0], 1.5).is_ok(), "within the round end");
        assert_eq!(
            round([30.0, 5.0], 1.0).err(),
            Some(island(IslandError::Outside))
        );
    }

    /// The slot with no post and this island.
    fn slot_less(island: Outline) -> Result<Region, RegionError> {
        let f = slot();
        Region::of(
            P3::new(1.0, 2.0, 3.0),
            V3::new(0.6, 0.8, 0.0),
            V3::new(0.0, 0.0, 1.0),
            f.true_outline().clone(),
        )
        .expect("flat")
        .without(vec![island])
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
        assert!(f.true_islands()[0].twice_area() > 0.0);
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
