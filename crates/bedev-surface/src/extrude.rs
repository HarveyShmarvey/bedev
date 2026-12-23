//! The walls a loop makes when it is carried along its frame's normal.

use std::fmt;

use bedev_math::{Portable as _, P3, V3};

use crate::{both, foot, sound, Drawn, DrawnError, FootError, Outline, OutlineError, TOUCH};

/// Which side of a loop's walls the tool is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSide {
    /// Inside the loop: the walls of a pocket or a bore.
    Inside,
    /// Outside the loop: the walls of a boss.
    Outside,
}

/// How the edge at the high end of walls is broken: what the finished
/// part has there in place of a sharp corner between the walls and the
/// face that meets them at their high end. Lengths are millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Break {
    /// A flat at 45 degrees to the walls, this wide: it leaves the walls
    /// this far below their high end and reaches this far across from
    /// them at it.
    Chamfer(f64),
    /// A convex quarter-round of this radius, which the walls and the
    /// face at their high end both touch.
    Round(f64),
}

impl Break {
    /// How far the break reaches along the walls from their high end,
    /// and across from them: a chamfer's width or a round's radius.
    pub fn size(self) -> f64 {
        match self {
            Break::Chamfer(size) | Break::Round(size) => size,
        }
    }

    /// The word a break of this kind is written with.
    pub fn word(self) -> &'static str {
        match self {
            Break::Chamfer(_) => "chamfer",
            Break::Round(_) => "round",
        }
    }
}

/// The walls a loop makes when it is carried along its frame's normal: a
/// plane, two directions that measure across it, an outline drawn in those
/// directions, and the two heights above the plane the walls run between.
///
/// The tool that cuts them stands along `axis()`, beside them, on the side
/// `tool_side()` says. Its shank is beyond their high end, so the edge at
/// the high end is the one a tool reaches, and the one that may be broken.
///
/// The space on the tool's side may be bounded by other loops drawn in
/// the same plane, which `bounded` gives: loops that stand in it and are
/// kept, and for a tool outside the walls a loop the walls stand inside.
/// The walls are still the sides of the one loop. The others say only
/// where the space ends.
#[derive(Debug, Clone, PartialEq)]
pub struct Extrude {
    drawn: Drawn,
    low: f64,
    high: f64,
    tool_side: ToolSide,
    broken: Option<Break>,
    /// The loop the walls stand inside, counter-clockwise. Only with the
    /// tool outside the walls.
    within: Option<Outline>,
    /// The loops that stand in the space on the tool's side and are no
    /// part of it, each counter-clockwise.
    less: Vec<Outline>,
    /// The radius of the round at the foot of the walls, nothing when
    /// they have none, and of those at the foot of the walls that stand
    /// on the loop the walls stand inside and on each of `less`.
    foot: f64,
    within_foot: f64,
    less_feet: Vec<f64>,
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
    /// A chamfer's width or a round's radius is not a positive length, or
    /// is more than the walls are high.
    Break,
    /// The radius of the round at the foot of the walls is not a positive
    /// length, or with what the break at the high end takes is more than
    /// the walls are high.
    Foot,
    /// A loop the walls stand inside is given for walls with the tool
    /// inside them.
    WithinInside,
    /// Loops that stand in the space on the tool's side are given for
    /// walls with the tool outside them and no loop they stand inside.
    LessUnbounded,
    /// The loop the walls stand inside cannot bound the space on the
    /// tool's side.
    Within(BoundError),
    /// The loop with this number, from zero, of those that stand in the
    /// space on the tool's side cannot be left out of it.
    Less(usize, BoundError),
}

/// Why a loop cannot bound the space on the tool's side of walls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BoundError {
    /// Its outline has fewer than three points and no arc.
    TooFewPoints,
    /// Its outline's point with this number, from zero, is not finite.
    Point(usize),
    /// The edge that leaves its outline's point with this number, from
    /// zero, is no arc.
    Arc(usize),
    /// Its outline encloses no area.
    NoArea,
    /// It crosses or touches the walls' loop.
    Crosses,
    /// A loop the walls should stand inside does not hold them, or a loop
    /// that should stand on the tool's side of the walls is on the other.
    Apart,
    /// It crosses or touches the loop the walls stand inside, or lies
    /// outside it.
    Leaves,
    /// It crosses, touches, holds or lies within the loop with this
    /// number, from zero, of those that stand in the same space.
    Meets(usize),
}

impl fmt::Display for BoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BoundError::TooFewPoints => DrawnError::TooFewPoints.fmt(f),
            BoundError::Point(i) => DrawnError::Point(*i).fmt(f),
            BoundError::Arc(i) => DrawnError::Arc(*i).fmt(f),
            BoundError::NoArea => DrawnError::NoArea.fmt(f),
            BoundError::Crosses => write!(f, "it crosses or touches the walls' loop"),
            BoundError::Apart => write!(f, "it is not on the tool's side of the walls"),
            BoundError::Leaves => {
                write!(f, "it is not wholly inside the loop the walls stand inside")
            }
            BoundError::Meets(other) => write!(f, "it touches or overlaps loop {other}"),
        }
    }
}

/// A loop that bounds a space, found sound and running counter-clockwise.
fn bound(outline: Outline) -> Result<Outline, BoundError> {
    sound(outline).map_err(|e| match e {
        DrawnError::Point(i) => BoundError::Point(i),
        DrawnError::Arc(i) => BoundError::Arc(i),
        DrawnError::NoArea => BoundError::NoArea,
        // The frame is the walls', which was found sound.
        DrawnError::TooFewPoints | DrawnError::Frame => BoundError::TooFewPoints,
    })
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
            ExtrudeError::Break => write!(
                f,
                "a chamfer's width or a round's radius must be a positive length, and no more than the walls are high"
            ),
            ExtrudeError::Foot => write!(
                f,
                "the radius of the round at the foot of walls must be a positive length, and with the chamfer or the round at their high end no more than the walls are high"
            ),
            ExtrudeError::WithinInside => write!(
                f,
                "only walls with the tool outside them stand inside another loop"
            ),
            ExtrudeError::LessUnbounded => write!(
                f,
                "walls with the tool outside them have loops left out of their space only where they stand inside another loop"
            ),
            ExtrudeError::Within(why) => write!(f, "the loop the walls stand inside: {why}"),
            ExtrudeError::Less(i, why) => write!(f, "loop {i} left out: {why}"),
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
            broken: None,
            within: None,
            less: Vec::new(),
            foot: 0.0,
            within_foot: 0.0,
            less_feet: Vec::new(),
        })
    }

    /// The same walls with the space on the tool's side bounded by other
    /// loops, drawn in the walls' plane along the same two directions.
    ///
    /// `less` are loops that stand in that space and are no part of it:
    /// what stands inside each is kept. With the tool inside the walls
    /// each lies wholly inside the walls' loop. `within` is a loop the
    /// walls stand inside, for a tool outside them: the space ends at it,
    /// and each of `less` then lies inside it and outside the walls'
    /// loop. No two of all these loops touch or cross, and none of `less`
    /// holds another.
    ///
    /// The walls are the sides of their own loop as before. A break is of
    /// their edge alone.
    pub fn bounded(
        mut self,
        within: Option<Outline>,
        less: Vec<Outline>,
    ) -> Result<Extrude, ExtrudeError> {
        let own = &self.drawn.outline;
        let within = match (within, self.tool_side) {
            (None, ToolSide::Outside) if !less.is_empty() => {
                return Err(ExtrudeError::LessUnbounded)
            }
            (None, _) => None,
            (Some(_), ToolSide::Inside) => return Err(ExtrudeError::WithinInside),
            (Some(within), ToolSide::Outside) => {
                let within = bound(within).map_err(ExtrudeError::Within)?;
                if within.apart(own) <= TOUCH {
                    return Err(ExtrudeError::Within(BoundError::Crosses));
                }
                if within.depth(own.corners()[0]) <= 0.0 {
                    return Err(ExtrudeError::Within(BoundError::Apart));
                }
                Some(within)
            }
        };
        let mut kept: Vec<Outline> = Vec::with_capacity(less.len());
        for standing in less {
            let at = kept.len();
            let fail = |why: BoundError| Err(ExtrudeError::Less(at, why));
            let drawn = match bound(standing) {
                Ok(drawn) => drawn,
                Err(why) => return fail(why),
            };
            if drawn.apart(own) <= TOUCH {
                return fail(BoundError::Crosses);
            }
            // Inside the walls' loop for a tool inside it. For a tool
            // outside, neither inside the walls' loop nor round it.
            let inside = own.depth(drawn.corners()[0]) > 0.0;
            let stands = match self.tool_side {
                ToolSide::Inside => inside,
                ToolSide::Outside => !inside && drawn.depth(own.corners()[0]) <= 0.0,
            };
            if !stands {
                return fail(BoundError::Apart);
            }
            if let Some(within) = &within {
                if drawn.apart(within) <= TOUCH || within.depth(drawn.corners()[0]) <= 0.0 {
                    return fail(BoundError::Leaves);
                }
            }
            let overlaps = |other: &Outline| {
                drawn.apart(other) <= TOUCH
                    || other.depth(drawn.corners()[0]) > 0.0
                    || drawn.depth(other.corners()[0]) > 0.0
            };
            if let Some(other) = kept.iter().position(overlaps) {
                return fail(BoundError::Meets(other));
            }
            kept.push(drawn);
        }
        self.within = within;
        self.within_foot = 0.0;
        self.less_feet = vec![0.0; kept.len()];
        self.less = kept;
        Ok(self)
    }

    /// The loop the walls stand inside, where the space on the tool's
    /// side ends, if one bounds it: counter-clockwise seen from the
    /// tool's shank.
    pub fn within(&self) -> Option<&Outline> {
        self.within.as_ref()
    }

    /// The loops that stand in the space on the tool's side and are no
    /// part of it, each counter-clockwise seen from the tool's shank.
    pub fn less(&self) -> &[Outline] {
        &self.less
    }

    /// Every loop that bounds the space on the tool's side and is not
    /// the walls' own: those that stand in it, and the one the walls
    /// stand inside.
    pub fn bounding(&self) -> impl Iterator<Item = &Outline> + '_ {
        self.less.iter().chain(&self.within)
    }

    /// The same walls with the edge at their high end broken: the
    /// finished part has a chamfer or a round there, in the material
    /// beside the walls.
    pub fn with_break(mut self, how: Break) -> Result<Extrude, ExtrudeError> {
        let size = how.size();
        if !(size.is_finite() && size > 0.0 && size <= self.high - self.low) {
            return Err(ExtrudeError::Break);
        }
        if self.foot > 0.0 && size + self.foot > self.high - self.low {
            return Err(ExtrudeError::Foot);
        }
        self.broken = Some(how);
        Ok(self)
    }

    /// The same walls with a round of this radius at their foot: where
    /// they meet what lies at their low end the finished part has a
    /// concave quarter-round that both touch, in the space on the tool's
    /// side.
    pub fn with_foot(mut self, radius: f64) -> Result<Extrude, ExtrudeError> {
        let broken = self.broken.map_or(0.0, Break::size);
        if !(radius.is_finite() && radius > 0.0 && radius + broken <= self.high - self.low) {
            return Err(ExtrudeError::Foot);
        }
        self.foot = radius;
        Ok(self)
    }

    /// The radius of the round at the foot of the walls: nothing where
    /// they have none.
    pub fn foot(&self) -> f64 {
        self.foot
    }

    /// Every loop of `bounding`, each with the radius of the round at the
    /// foot of the walls that stand on it: nothing where they have none.
    pub fn bounding_feet(&self) -> impl Iterator<Item = (&Outline, f64)> + '_ {
        let less = self.less.iter().zip(self.less_feet.iter().copied());
        less.chain(self.within.iter().map(|w| (w, self.within_foot)))
    }

    /// Tells the walls of others: where the others state a round at their
    /// foot, their low end is in the plane of these walls' low end, and
    /// their loop is these walls' own or one that bounds the space on the
    /// tool's side of these, the round stands in that space and is no part
    /// of it. Others that state none, and others that stand elsewhere,
    /// change nothing.
    pub fn keep_foot(&mut self, walls: &Extrude) -> Result<(), FootError> {
        let Extrude {
            drawn,
            low,
            tool_side,
            within,
            less,
            foot,
            within_foot,
            less_feet,
            ..
        } = self;
        let mut bounds = vec![foot::Bound {
            outline: &drawn.outline,
            side: *tool_side,
            foot,
        }];
        if let Some(outline) = within {
            bounds.push(foot::Bound {
                outline,
                side: ToolSide::Inside,
                foot: within_foot,
            });
        }
        for (outline, foot) in less.iter().zip(less_feet) {
            let side = ToolSide::Outside;
            bounds.push(foot::Bound {
                outline,
                side,
                foot,
            });
        }
        walls.tell(foot::Space {
            axis: drawn.axis(),
            locate: &|p| {
                let (uv, height) = drawn.locate(p);
                (uv, height - *low)
            },
            bounds,
        })
    }

    /// Tells a space of the round at the foot of these walls.
    pub(crate) fn tell(&self, space: foot::Space) -> Result<(), FootError> {
        if self.foot <= 0.0 {
            return Ok(());
        }
        foot::told(
            space,
            &foot::Walls {
                radius: self.foot,
                axis: self.axis(),
                side: self.tool_side,
                outline: &self.drawn.outline,
                at: &|uv| self.at(uv, self.low),
                kept_out: &|uv| self.kept_out(uv),
            },
        )
    }

    /// How the edge at the walls' high end is broken, if it is.
    pub fn broken(&self) -> Option<Break> {
        self.broken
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

    /// The signed distance, in the plane, from a point of it to the
    /// loops that bound the space on the tool's side and are not the
    /// walls' own: negative where no such loop keeps the point out of
    /// that space. Nothing where no such loop is.
    fn kept_out(&self, uv: [f64; 2]) -> Option<f64> {
        let standing = self.less.iter().map(|l| l.depth(uv));
        let beyond = self.within.iter().map(|w| -w.depth(uv));
        standing.chain(beyond).reduce(f64::max)
    }

    /// The signed distance from `p` to the space the tool's side of the
    /// walls takes, between their two heights: all that lies inside the
    /// outline for a tool inside, all that lies outside it for a tool
    /// outside, and in either case outside every loop that stands in
    /// that space and inside the loop the walls stand inside, where
    /// there is one. Negative inside that space.
    ///
    /// Where the edge at the high end is broken, that space takes as well
    /// what the chamfer or the round removes from the material beside the
    /// walls. The distance is measured in the plane of the two numbers
    /// that say where a point is: how far across from the walls, and how
    /// high. That is the true distance wherever the nearest point of the
    /// walls is the nearest all the way there, and nowhere more than the
    /// true distance.
    ///
    /// With a sharp edge the distance is the true one, bounded or not.
    /// With a broken edge and bounding loops it is the true one inside
    /// the space wherever the unbounded one is, nowhere more than the
    /// true one, and the sharp walls' own wherever the break is farther
    /// off than they are.
    ///
    /// The round at the foot of the walls, and those at the foot of the
    /// walls on the loops that bound the space, are no part of it. Beside
    /// one the distance is measured as it is beside a break.
    pub fn distance_tool_side(&self, p: P3) -> f64 {
        let (uv, height) = self.locate(p);
        let mut distance = self.distance_no_foot(uv, height);
        let h = height - self.low;
        if h < self.foot {
            let s = match self.tool_side {
                ToolSide::Inside => self.drawn.across(uv),
                ToolSide::Outside => -self.drawn.across(uv),
            };
            if let Some(round) = foot::round(s, h, self.foot) {
                // Outside the space the nearest of it may be of what the
                // break takes, which is no farther than its size from the
                // edge at the high end.
                let edge = self
                    .broken
                    .map(|how| s.phypot(height - self.high) - how.size());
                distance = distance.max(edge.map_or(round, |edge| round.min(edge)));
            }
        }
        for (standing, &radius) in self.less.iter().zip(&self.less_feet) {
            if h < radius {
                let round = foot::round(standing.depth(uv), h, radius);
                distance = distance.max(round.unwrap_or(distance));
            }
        }
        if let Some(within) = self.within.as_ref().filter(|_| h < self.within_foot) {
            let round = foot::round(-within.depth(uv), h, self.within_foot);
            distance = distance.max(round.unwrap_or(distance));
        }
        distance
    }

    /// What `distance_tool_side` is where nothing has a round at its
    /// foot.
    fn distance_no_foot(&self, uv: [f64; 2], height: f64) -> f64 {
        let across = match self.tool_side {
            ToolSide::Inside => self.drawn.across(uv),
            ToolSide::Outside => -self.drawn.across(uv),
        };
        let ends = (self.low - height).max(height - self.high);
        match (self.broken, self.kept_out(uv)) {
            (None, None) => both(across, ends),
            // The bounding loops lie apart from the walls' loop and from
            // each other, so the nearest of them all decides.
            (None, Some(out)) => both(across.max(out), ends),
            (Some(how), None) => self.distance_broken(across, height, how),
            (Some(how), Some(out)) => {
                // What the break takes lies in the material beside the
                // walls, where no bounding loop reaches, so the space is
                // the unbounded one where the bounding loops let it be.
                let cut = self.distance_broken(across, height, how).max(out);
                if cut <= 0.0 {
                    return cut;
                }
                // Outside it, the nearest of the space is of the sharp
                // walls' space or of what the break takes, and nothing
                // the break takes is farther than its size from the edge
                // at the high end.
                let sharp = both(across.max(out), ends);
                let edge = across.phypot(height - self.high) - how.size();
                cut.max(sharp.min(edge))
            }
        }
    }

    /// The signed distance, in the plane of across and height, from a
    /// point `s` across from the walls, positive into the material, and
    /// `h` high, to the tool's side with its edge broken.
    ///
    /// That side is bounded by the low end out from the walls, the walls
    /// up to where the break leaves them, the chamfer's flat or the
    /// round's arc, and the high end out from where the break meets it.
    fn distance_broken(&self, s: f64, h: f64, how: Break) -> f64 {
        let (low, high, size) = (self.low, self.high, how.size());
        // Where the break leaves the walls.
        let leaves = high - size;
        // The distance to the part of the line at height `at` that runs
        // out from `from` across, away from the material.
        let ray = |from: f64, at: f64| {
            if s <= from {
                (h - at).abs()
            } else {
                (s - from).phypot(h - at)
            }
        };
        // The walls, from the low end up to where the break leaves them.
        let wall = s.phypot(h - h.clamp(low, leaves));
        let (edge, within) = match how {
            Break::Chamfer(_) => {
                // The flat from the walls at `leaves` to `size` across at
                // the high end, and how far along it the point stands.
                let t = (0.5 * (s + (h - leaves)) / size).clamp(0.0, 1.0);
                let flat = (s - t * size).phypot(h - (leaves + t * size));
                (flat, s + (high - h) <= size)
            }
            Break::Round(_) => {
                // The arc about the point `size` into the material and
                // `size` under the high end, from the walls to the high
                // end. Off the ends of the arc its two ends are nearest,
                // which the walls and the high end already measure.
                let (x, y) = (s - size, h - leaves);
                let from_centre = x.phypot(y);
                let arc = if x <= 0.0 && y >= 0.0 {
                    (from_centre - size).abs()
                } else {
                    f64::INFINITY
                };
                (arc, from_centre >= size)
            }
        };
        let nearest = ray(0.0, low).min(wall).min(edge).min(ray(size, high));
        let between = low <= h && h <= high;
        let inside = between && (s <= 0.0 || (s <= size && h >= leaves && within));
        if inside {
            -nearest
        } else {
            nearest
        }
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

    /// How far a number is from another, for a distance worked out by
    /// hand.
    fn near(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-12, "{got} is not {want}");
    }

    /// An outline that turns inward at 2 2: an L, 4 by 4 less its far
    /// corner.
    fn l_shape() -> Vec<[f64; 2]> {
        vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 2.0],
            [2.0, 2.0],
            [2.0, 4.0],
            [0.0, 4.0],
        ]
    }

    fn leaning(outline: Outline, tool_side: ToolSide, how: Break) -> Extrude {
        let u = V3::new(0.6, 0.8, 0.0);
        let v = V3::new(0.0, 0.0, 1.0);
        Extrude::of(P3::new(1.0, 2.0, 3.0), u, v, outline, 1.0, 6.0, tool_side)
            .and_then(|walls| walls.with_break(how))
            .expect("walls")
    }

    #[test]
    fn a_chamfer_is_a_flat_from_the_walls_to_the_high_end() {
        let half = 0.5f64.sqrt();
        let boss = leaning(
            Outline::polygon(square()),
            ToolSide::Outside,
            Break::Chamfer(1.0),
        );
        assert_eq!(boss.broken(), Some(Break::Chamfer(1.0)));
        let d = |uv, h| boss.distance_tool_side(boss.at(uv, h));
        // On the flat: as far in from a side as under the high end, the
        // two adding up to the width.
        near(d([0.5, 1.5], 5.5), 0.0);
        near(d([0.25, 1.5], 5.25), 0.0);
        near(d([2.0, 2.75], 5.25), 0.0);
        // Where the flat leaves the walls and where it meets the high end.
        near(d([0.0, 1.5], 5.0), 0.0);
        near(d([1.0, 1.5], 6.0), 0.0);
        // In the material under the flat, square to it.
        near(d([1.0, 1.5], 5.0), half);
        near(d([1.5, 1.5], 5.5), half);
        // In what the chamfer takes: the flat or the high end, whichever
        // is nearer.
        near(d([0.2, 1.5], 5.9), -0.1);
        near(d([0.1, 1.5], 5.5), -0.4 * half);
        // Below the chamfer the walls are what they were.
        near(d([0.5, 1.5], 3.0), 0.5);
        near(d([-0.5, 1.5], 3.0), -0.5);
        // At a corner that points at the tool the flats of its two sides
        // meet, and a point on both is on the part.
        near(d([0.5, 0.5], 5.5), 0.0);
        near(d([3.75, 2.75], 5.25), 0.0);
        near(d([1.0, 1.0], 5.0), half);
    }

    #[test]
    fn a_chamfer_follows_an_arc_and_goes_round_a_corner_that_points_away() {
        let half = 0.5f64.sqrt();
        let circle = || Outline::circle([3.0, 4.0], 5.0);
        // 3 4 5: a point `r` from the centre along 0.6 0.8.
        let out = |r: f64| [3.0 + 0.6 * r, 4.0 + 0.8 * r];
        let boss = leaning(circle(), ToolSide::Outside, Break::Chamfer(1.0));
        let d = |uv, h| boss.distance_tool_side(boss.at(uv, h));
        near(d(out(4.5), 5.5), 0.0);
        near(d(out(4.0), 6.0), 0.0);
        near(d(out(4.0), 5.0), half);
        near(d(out(5.5), 5.5), -0.5);
        let bore = leaning(circle(), ToolSide::Inside, Break::Chamfer(1.0));
        let d = |uv, h| bore.distance_tool_side(bore.at(uv, h));
        near(d(out(5.5), 5.5), 0.0);
        near(d(out(6.0), 6.0), 0.0);
        near(d(out(6.0), 5.0), half);
        near(d(out(4.5), 5.5), -0.5);
        // Where an outline turns inward its corner points away from a
        // tool outside it, and the chamfer goes round the corner: a point
        // of the material as far from the corner as under the high end.
        let ell = leaning(
            Outline::polygon(l_shape()),
            ToolSide::Outside,
            Break::Chamfer(1.0),
        );
        let d = |uv, h| ell.distance_tool_side(ell.at(uv, h));
        near(d([2.0 - 0.5 * half, 2.0 - 0.5 * half], 5.5), 0.0);
        near(d([2.0 - 0.3, 2.0 - 0.4], 5.5), 0.0);
        near(d([2.0 - 0.6, 2.0 - 0.8], 5.0), half);
        // The same corner points at a tool inside the outline, and the
        // flats of its two sides meet beyond it.
        let pit = leaning(
            Outline::polygon(l_shape()),
            ToolSide::Inside,
            Break::Chamfer(1.0),
        );
        let d = |uv, h| pit.distance_tool_side(pit.at(uv, h));
        near(d([2.5, 2.5], 5.5), 0.0);
        near(d([3.0, 3.0], 5.0), half);
        near(d([3.0, 2.5], 5.5), 0.0);
    }

    #[test]
    fn a_round_is_a_quarter_circle_the_walls_and_the_high_end_touch() {
        let half = 0.5f64.sqrt();
        let boss = leaning(
            Outline::polygon(square()),
            ToolSide::Outside,
            Break::Round(1.0),
        );
        let d = |uv, h| boss.distance_tool_side(boss.at(uv, h));
        // On the round: 1 from the point 1 in from the side and 1 under
        // the high end.
        near(d([1.0 - half, 1.5], 5.0 + half), 0.0);
        near(d([1.0 - 0.6, 1.5], 5.0 + 0.8), 0.0);
        near(d([0.0, 1.5], 5.0), 0.0);
        near(d([1.0, 1.5], 6.0), 0.0);
        // The middle of the round is in the material by its radius, and
        // a point between is as far in as it is short of the round.
        near(d([1.0, 1.5], 5.0), 1.0);
        near(d([1.0 - 0.3, 1.5], 5.0 + 0.4), 0.5);
        // In what the round takes, toward the sharp corner.
        near(d([0.05, 1.5], 5.95), -0.05);
        near(
            d([1.0 - 0.9, 1.5], 5.0 + 0.9),
            -(0.9 * 2f64.sqrt() - 1.0).min(0.1),
        );
        // Below the round the walls are what they were.
        near(d([0.5, 1.5], 3.0), 0.5);
        // At a corner that points at the tool the rounds of its two sides
        // meet.
        near(d([1.0 - half, 1.0 - half], 5.0 + half), 0.0);
        // Along an arc, and inside one.
        let circle = || Outline::circle([3.0, 4.0], 5.0);
        let out = |r: f64| [3.0 + 0.6 * r, 4.0 + 0.8 * r];
        let post = leaning(circle(), ToolSide::Outside, Break::Round(1.0));
        near(
            post.distance_tool_side(post.at(out(4.0 + half), 5.0 + half)),
            0.0,
        );
        let bore = leaning(circle(), ToolSide::Inside, Break::Round(1.0));
        near(
            bore.distance_tool_side(bore.at(out(6.0 - half), 5.0 + half)),
            0.0,
        );
        near(bore.distance_tool_side(bore.at(out(6.0), 5.0)), 1.0);
        // Round a corner that points away from the tool.
        let ell = leaning(
            Outline::polygon(l_shape()),
            ToolSide::Outside,
            Break::Round(1.0),
        );
        let far = 1.0 - half;
        near(
            ell.distance_tool_side(ell.at([2.0 - 0.6 * far, 2.0 - 0.8 * far], 5.0 + half)),
            0.0,
        );
    }

    #[test]
    fn a_broken_edge_takes_more_than_the_sharp_one_and_measures_no_farther_than_points_lie_apart() {
        let outlines = || {
            [
                Outline::polygon(square()),
                Outline::polygon(l_shape()),
                Outline::circle([2.0, 2.0], 2.0),
            ]
        };
        for how in [Break::Chamfer(1.0), Break::Round(1.0), Break::Chamfer(5.0)] {
            for tool_side in [ToolSide::Inside, ToolSide::Outside] {
                for outline in outlines() {
                    let u = V3::new(0.6, 0.8, 0.0);
                    let v = V3::new(0.0, 0.0, 1.0);
                    let sharp =
                        Extrude::of(P3::new(1.0, 2.0, 3.0), u, v, outline, 1.0, 6.0, tool_side)
                            .expect("walls");
                    let broken = sharp.clone().with_break(how).expect("broken");
                    let place = |i: usize, j: usize, k: usize| {
                        let uv = [-1.5 + 0.35 * i as f64, -1.5 + 0.35 * j as f64];
                        broken.at(uv, 0.0 + 0.3 * k as f64)
                    };
                    let mut before: Option<(P3, f64)> = None;
                    for i in 0..21 {
                        for j in 0..21 {
                            for k in 0..25 {
                                let p = place(i, j, k);
                                let (was, is) =
                                    (sharp.distance_tool_side(p), broken.distance_tool_side(p));
                                assert!(is <= was + 1e-12, "{how:?} gives back at {p:?}");
                                // Away from the high end's edge nothing
                                // has changed.
                                let (_, h) = broken.locate(p);
                                if h < 6.0 - how.size() - was.abs() {
                                    assert!((is - was).abs() < 1e-12);
                                }
                                if let Some((q, at_q)) = before {
                                    assert!((is - at_q).abs() <= (p - q).length() + 1e-12);
                                }
                                before = Some((p, is));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_break_that_is_no_length_or_more_than_the_walls_are_high_is_refused() {
        let walls = || walls(ToolSide::Outside);
        for how in [
            Break::Chamfer(0.0),
            Break::Round(-1.0),
            Break::Chamfer(f64::NAN),
            Break::Round(5.5),
        ] {
            assert_eq!(walls().with_break(how), Err(ExtrudeError::Break));
        }
        assert!(walls().with_break(Break::Round(5.0)).is_ok());
        assert_eq!(Break::Chamfer(2.0).word(), "chamfer");
        assert_eq!(Break::Round(2.0).word(), "round");
    }

    /// A pocket 20 by 12 from 1 to 6 above a leaning plane, and a round
    /// boss of radius 3 about 6 6 that stands in it.
    fn pocket() -> Outline {
        Outline::polygon(vec![[0.0, 0.0], [20.0, 0.0], [20.0, 12.0], [0.0, 12.0]])
    }

    fn boss() -> Outline {
        Outline::circle([6.0, 6.0], 3.0)
    }

    /// A second boss in the same pocket, 2 square.
    fn post() -> Outline {
        Outline::polygon(vec![[14.0, 5.0], [16.0, 5.0], [16.0, 7.0], [14.0, 7.0]])
    }

    fn sharp(outline: Outline, tool_side: ToolSide) -> Extrude {
        let u = V3::new(0.6, 0.8, 0.0);
        let v = V3::new(0.0, 0.0, 1.0);
        Extrude::of(P3::new(1.0, 2.0, 3.0), u, v, outline, 1.0, 6.0, tool_side).expect("walls")
    }

    /// The pocket's walls with the boss left standing, and the boss's
    /// walls inside the pocket.
    fn bounded_pair() -> (Extrude, Extrude) {
        let walls = sharp(pocket(), ToolSide::Inside)
            .bounded(None, vec![boss()])
            .expect("a pocket round a boss");
        let stands = sharp(boss(), ToolSide::Outside)
            .bounded(Some(pocket()), vec![])
            .expect("a boss in a pocket");
        (walls, stands)
    }

    #[test]
    fn bounded_walls_take_the_space_between_their_loop_and_the_loops_that_bound_it() {
        let (walls, stands) = bounded_pair();
        assert_eq!(walls.less().len(), 1);
        assert!(walls.within().is_none());
        assert!(stands.within().is_some() && stands.less().is_empty());
        assert_eq!(walls.bounding().count(), 1);
        assert_eq!(stands.bounding().count(), 1);
        assert!(walls.axis().z.abs() < 0.95, "the frame really leans");
        for w in [&walls, &stands] {
            let d = |uv, h| w.distance_tool_side(w.at(uv, h));
            // In the boss, which is kept: from its wall.
            near(d([6.0, 6.0], 3.5), 3.0);
            near(d([7.0, 6.0], 3.5), 2.0);
            // Between the boss and the pocket's wall, which is taken: the
            // nearest of the two walls and the two ends.
            near(d([10.5, 6.0], 3.5), -1.5);
            near(d([9.5, 6.0], 3.5), -0.5);
            near(d([1.0, 6.0], 3.5), -1.0);
            near(d([12.0, 6.0], 1.25), -0.25);
            near(d([12.0, 6.0], 5.5), -0.5);
            near(d([9.0, 6.0], 3.5), 0.0);
            near(d([0.0, 6.0], 3.5), 0.0);
            // Outside the pocket, which is kept: from its wall.
            near(d([-2.0, 6.0], 3.5), 2.0);
            near(d([23.0, 16.0], 3.5), 5.0);
            // Above the high end and below the low one, which are kept.
            near(d([12.0, 6.0], 8.0), 2.0);
            near(d([12.0, 6.0], -1.0), 2.0);
            // Over the boss: across to its wall and along to the end.
            near(d([6.0, 6.0], 10.0), 5.0);
            near(d([6.0, 6.0], -3.0), 5.0);
            // Over the pocket's surround.
            near(d([-3.0, 6.0], 10.0), 5.0);
        }
    }

    #[test]
    fn a_space_is_the_same_said_from_either_of_the_loops_that_bound_it() {
        let (walls, stands) = bounded_pair();
        // Two bosses in one pocket, said three ways.
        let pit = sharp(pocket(), ToolSide::Inside)
            .bounded(None, vec![boss(), post()])
            .expect("a pocket round two");
        let round = sharp(boss(), ToolSide::Outside)
            .bounded(Some(pocket()), vec![post()])
            .expect("a boss beside a post");
        let square = sharp(post(), ToolSide::Outside)
            .bounded(Some(pocket()), vec![boss()])
            .expect("a post beside a boss");
        for i in 0..60 {
            for j in 0..44 {
                for k in 0..10 {
                    let uv = [-4.0 + 0.47 * i as f64, -4.0 + 0.47 * j as f64];
                    let p = walls.at(uv, -1.0 + 0.9 * k as f64);
                    assert_eq!(walls.distance_tool_side(p), stands.distance_tool_side(p));
                    let d = pit.distance_tool_side(p);
                    assert_eq!(d, round.distance_tool_side(p));
                    assert_eq!(d, square.distance_tool_side(p));
                    // The post takes its own out of what the one boss left.
                    assert!(d >= walls.distance_tool_side(p));
                }
            }
        }
        let d = |uv, h| pit.distance_tool_side(pit.at(uv, h));
        near(d([15.0, 6.0], 3.5), 1.0);
        near(d([12.0, 6.0], 3.5), -2.0);
        near(d([18.0, 6.0], 3.5), -2.0);
    }

    #[test]
    fn walls_with_all_they_may_state_change_by_no_more_than_the_way_gone() {
        let mut state = 17u64;
        let mut rng = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let (walls, stands) = bounded_pair();
        let crowded = sharp(pocket(), ToolSide::Inside)
            .bounded(None, vec![boss(), post()])
            .expect("a pocket round two");
        let shared = sharp(boss(), ToolSide::Outside)
            .bounded(Some(pocket()), vec![post()])
            .expect("a boss beside a post");
        let kinds = [
            sharp(pocket(), ToolSide::Inside),
            sharp(pocket(), ToolSide::Outside),
            sharp(boss(), ToolSide::Inside),
            sharp(boss(), ToolSide::Outside),
            walls,
            stands,
            crowded,
            shared,
        ];
        let breaks = [None, Some(Break::Chamfer(1.0)), Some(Break::Round(1.5))];
        for kind in &kinds {
            for how in breaks {
                for (own, others) in [(0.0, 0.0), (1.2, 0.0), (0.0, 1.0), (1.5, 0.8)] {
                    let mut is = kind.clone();
                    is.broken = how;
                    is.foot = own;
                    is.within_foot = others;
                    is.less_feet = is.less.iter().map(|_| others).collect();
                    for n in 0..4000 {
                        let uv = [rng() * 26.0 - 3.0, rng() * 18.0 - 3.0];
                        let mut p = is.at(uv, rng() * 9.0 - 1.0);
                        if n % 2 == 0 {
                            // Beside the space's edge, or on it.
                            let d = |p: P3| is.distance_tool_side(p);
                            let by = |w: V3| d(p + w * 1e-4) - d(p + w * -1e-4);
                            let out = V3::new(by(V3::X), by(V3::Y), by(V3::Z)).unit();
                            p = p + out.unwrap_or(V3::Z) * (0.02 * (rng() - 0.5) - d(p));
                        }
                        let way = V3::new(rng() - 0.5, rng() - 0.5, rng() - 0.5);
                        let way = way.unit().unwrap_or(V3::X);
                        let q = p + way * 10f64.ppowf(rng() * 5.0 - 4.0);
                        let changed = is.distance_tool_side(q) - is.distance_tool_side(p);
                        assert!(
                            changed.abs() <= (q - p).length() + 1e-9,
                            "{p:?} {q:?} {changed} of {is:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn bounded_walls_measure_no_farther_than_points_lie_apart_broken_or_not() {
        let breaks = [None, Some(Break::Chamfer(1.0)), Some(Break::Round(1.5))];
        for how in breaks {
            let (walls, stands) = bounded_pair();
            for (was, plain) in [
                (walls, sharp(pocket(), ToolSide::Inside)),
                (stands, sharp(boss(), ToolSide::Outside)),
            ] {
                let (is, plain) = match how {
                    None => (was.clone(), plain),
                    Some(how) => (
                        was.clone().with_break(how).expect("broken"),
                        plain.with_break(how).expect("broken"),
                    ),
                };
                assert_eq!(is.bounding().count(), 1, "a break keeps the bounds");
                let size = how.map_or(0.0, Break::size);
                let mut before: Option<(P3, f64)> = None;
                for i in 0..58 {
                    for j in 0..40 {
                        for k in 0..23 {
                            let uv = [-3.0 + 0.45 * i as f64, -3.0 + 0.45 * j as f64];
                            let h = -0.5 + 0.35 * k as f64;
                            let p = is.at(uv, h);
                            let d = is.distance_tool_side(p);
                            let (sharp, free) =
                                (was.distance_tool_side(p), plain.distance_tool_side(p));
                            // A break takes more than the sharp edge, and
                            // bounds take less than none.
                            assert!(d <= sharp + 1e-12, "{how:?} gives back at {uv:?} {h}");
                            assert!(d >= free - 1e-12, "bounds take at {uv:?} {h}");
                            // Where the edge at the high end is farther
                            // off than the sharp walls, they decide.
                            let edge = {
                                let across = match was.tool_side() {
                                    ToolSide::Inside => -was.true_outline().depth(uv),
                                    ToolSide::Outside => was.true_outline().depth(uv),
                                };
                                across.phypot(h - 6.0) - size
                            };
                            if sharp > 0.0 && edge >= sharp {
                                assert!((d - sharp).abs() < 1e-12, "{uv:?} {h}");
                            }
                            if let Some((q, at_q)) = before {
                                assert!((d - at_q).abs() <= (p - q).length() + 1e-12);
                            }
                            before = Some((p, d));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_break_on_bounded_walls_is_along_their_own_loop() {
        let half = 0.5f64.sqrt();
        let (_, stands) = bounded_pair();
        let chamfered = stands.with_break(Break::Chamfer(1.0)).expect("broken");
        let d = |uv, h| chamfered.distance_tool_side(chamfered.at(uv, h));
        // On the flat, in the material under it, and in what it takes.
        near(d([6.0 + 2.5, 6.0], 5.5), 0.0);
        near(d([6.0 + 2.0, 6.0], 5.0), half);
        near(d([6.0 + 2.9, 6.0], 5.9), -0.1);
        // The pocket's edge is sharp: these walls say nothing of it.
        near(d([-0.5, 6.0], 5.9), 0.5);
        near(d([0.5, 6.0], 5.9), -0.1);
        let (walls, _) = bounded_pair();
        let rounded = walls.with_break(Break::Round(1.0)).expect("broken");
        let d = |uv, h| rounded.distance_tool_side(rounded.at(uv, h));
        near(d([-(1.0 - half), 6.0], 5.0 + half), 0.0);
        near(d([-1.0, 6.0], 5.0), 1.0);
        // The boss's edge is sharp.
        near(d([6.0 + 2.5, 6.0], 5.9), 0.5);
        near(d([6.0 + 3.5, 6.0], 5.9), -0.1);
    }

    #[test]
    fn loops_that_cannot_bound_the_space_are_refused() {
        let inside = || sharp(pocket(), ToolSide::Inside);
        let outside = || sharp(boss(), ToolSide::Outside);
        let block = |lo: [f64; 2], hi: [f64; 2]| {
            Outline::polygon(vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]])
        };
        let err = |made: Result<Extrude, ExtrudeError>| made.err();
        // Nothing to bound it leaves the walls as they were.
        assert_eq!(inside().bounded(None, vec![]), Ok(inside()));
        assert_eq!(outside().bounded(None, vec![]), Ok(outside()));
        assert_eq!(
            err(inside().bounded(Some(block([-5.0, -5.0], [30.0, 30.0])), vec![])),
            Some(ExtrudeError::WithinInside)
        );
        assert_eq!(
            err(outside().bounded(None, vec![post()])),
            Some(ExtrudeError::LessUnbounded)
        );
        // With the tool inside: outside the loop, across it, touching
        // it, round it, and no loop.
        let less = |l: Outline| err(inside().bounded(None, vec![l]));
        let no = |why| Some(ExtrudeError::Less(0, why));
        assert_eq!(less(block([22.0, 2.0], [24.0, 4.0])), no(BoundError::Apart));
        assert_eq!(
            less(block([18.0, 2.0], [24.0, 4.0])),
            no(BoundError::Crosses)
        );
        assert_eq!(
            less(block([18.0, 2.0], [20.0, 4.0])),
            no(BoundError::Crosses)
        );
        assert_eq!(
            less(block([-2.0, -2.0], [22.0, 14.0])),
            no(BoundError::Apart)
        );
        assert_eq!(less(block([2.0, 2.0], [2.0, 4.0])), no(BoundError::NoArea));
        assert_eq!(
            less(Outline::polygon(vec![[2.0, 2.0], [3.0, 2.0]])),
            no(BoundError::TooFewPoints)
        );
        assert_eq!(
            less(Outline::polygon(vec![
                [2.0, 2.0],
                [3.0, f64::NAN],
                [3.0, 3.0]
            ])),
            no(BoundError::Point(1))
        );
        // Two that cross, and one inside another.
        for second in [
            block([8.0, 5.0], [11.0, 7.0]),
            Outline::circle([6.0, 6.0], 1.0),
            Outline::circle([6.0, 6.0], 4.0),
        ] {
            assert_eq!(
                err(inside().bounded(None, vec![boss(), second])),
                Some(ExtrudeError::Less(1, BoundError::Meets(0)))
            );
        }
        // With the tool outside: a loop that does not hold the walls',
        // crosses it or is no loop.
        let within = |w: Outline| err(outside().bounded(Some(w), vec![]));
        let no = |why| Some(ExtrudeError::Within(why));
        assert_eq!(
            within(block([12.0, 2.0], [18.0, 10.0])),
            no(BoundError::Apart)
        );
        assert_eq!(
            within(Outline::circle([6.0, 6.0], 2.0)),
            no(BoundError::Apart)
        );
        assert_eq!(
            within(block([6.0, 0.0], [18.0, 12.0])),
            no(BoundError::Crosses)
        );
        assert_eq!(
            within(block([3.0, 0.0], [18.0, 12.0])),
            no(BoundError::Crosses)
        );
        assert_eq!(
            within(block([2.0, 2.0], [2.0, 4.0])),
            no(BoundError::NoArea)
        );
        // And beside the walls, a loop inside theirs, round theirs,
        // outside the loop they stand inside, or across it.
        let less = |l: Outline| err(outside().bounded(Some(pocket()), vec![l]));
        let no = |why| Some(ExtrudeError::Less(0, why));
        assert_eq!(
            less(Outline::circle([6.0, 6.0], 1.0)),
            no(BoundError::Apart)
        );
        assert_eq!(
            less(Outline::circle([6.0, 6.0], 5.0)),
            no(BoundError::Apart)
        );
        assert_eq!(
            less(Outline::circle([6.0, 6.0], 3.0)),
            no(BoundError::Crosses)
        );
        assert_eq!(
            less(block([22.0, 2.0], [24.0, 4.0])),
            no(BoundError::Leaves)
        );
        assert_eq!(
            less(block([18.0, 2.0], [24.0, 4.0])),
            no(BoundError::Leaves)
        );
        assert!(outside()
            .bounded(
                Some(pocket()),
                vec![post(), block([14.0, 9.0], [16.0, 11.0])]
            )
            .is_ok());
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
