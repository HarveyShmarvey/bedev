//! Walls ruled between two loops: straight lines that join a low loop to a
//! high one.

use std::f64::consts::TAU;

use bedev_math::{Portable as _, P3, V3};

use crate::outline::depth_in;
use crate::{both, Drawn, DrawnError, Edge, Outline, OutlineError, Piece, ToolSide, FRAME_EPS};

/// How far apart, in radians, the angles two paired arcs turn through may
/// be and still be taken as the same: then every loop between them is an
/// arc as well.
const SWEEP_EPS: f64 = 1e-12;

/// How many loops between the two, and how many points along each piece,
/// the walls look at to find how far a loop between them may be from the
/// lines and arcs it is measured as.
const SLACK_LOOPS: u32 = 8;
const SLACK_POINTS: u32 = 32;

/// A loop drawn in a frame: the plane through `origin`, the two directions
/// `u` and `v` that measure across it, and the outline drawn in them.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub origin: P3,
    pub u: V3,
    pub v: V3,
    pub outline: Outline,
}

/// Why a loop cannot be one end of ruled walls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LoopError {
    /// The origin or a direction is not finite, a direction is not of unit
    /// length, or the two are not square to each other.
    Frame,
    /// The outline has fewer than three points and no arc.
    TooFewPoints,
    /// The outline's point with this number, from zero, is not finite.
    Point(usize),
    /// The edge that leaves the outline's point with this number, from
    /// zero, is no arc.
    Arc(usize),
    /// The outline encloses no area.
    NoArea,
}

impl From<DrawnError> for LoopError {
    fn from(e: DrawnError) -> LoopError {
        match e {
            DrawnError::Frame => LoopError::Frame,
            DrawnError::TooFewPoints => LoopError::TooFewPoints,
            DrawnError::Point(i) => LoopError::Point(i),
            DrawnError::Arc(i) => LoopError::Arc(i),
            DrawnError::NoArea => LoopError::NoArea,
        }
    }
}

impl From<OutlineError> for LoopError {
    fn from(e: OutlineError) -> LoopError {
        DrawnError::from(e).into()
    }
}

impl std::fmt::Display for LoopError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let drawn = match *self {
            LoopError::Frame => DrawnError::Frame,
            LoopError::TooFewPoints => DrawnError::TooFewPoints,
            LoopError::Point(i) => DrawnError::Point(i),
            LoopError::Arc(i) => DrawnError::Arc(i),
            LoopError::NoArea => DrawnError::NoArea,
        };
        drawn.fmt(f)
    }
}

/// Why two loops do not make ruled walls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RuledError {
    /// The low loop is no loop.
    Low(LoopError),
    /// The high loop is no loop.
    High(LoopError),
    /// The two loops' planes are not parallel.
    Parallel,
    /// The high loop's plane is not above the low loop's, along the low
    /// loop's normal.
    Above,
    /// The two loops have these numbers of pieces, the low loop's first.
    Pieces { low: usize, high: usize },
    /// The piece with this number, from zero, is a line in one loop and an
    /// arc in the other, or an arc that turns one way in one and the other
    /// way in the other.
    Piece(usize),
    /// The two loops run opposite ways round, seen along the low loop's
    /// normal.
    Way,
}

impl std::fmt::Display for RuledError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            RuledError::Low(why) => write!(f, "the low loop: {why}"),
            RuledError::High(why) => write!(f, "the high loop: {why}"),
            RuledError::Parallel => write!(f, "the two loops are drawn in planes that are not parallel"),
            RuledError::Above => write!(
                f,
                "the high loop is not above the low loop, along the low loop's normal"
            ),
            RuledError::Pieces { low, high } => write!(
                f,
                "the low loop has {low} pieces and the high loop {high}: each piece of one is joined to the piece of the other in the same place"
            ),
            RuledError::Piece(i) => write!(
                f,
                "piece {i} is not of the same kind in both loops: a line in both, or an arc that turns the same way in both"
            ),
            RuledError::Way => write!(f, "the two loops run opposite ways round"),
        }
    }
}

impl std::error::Error for RuledError {}

fn lerp(a: [f64; 2], b: [f64; 2], s: f64) -> [f64; 2] {
    [(1.0 - s) * a[0] + s * b[0], (1.0 - s) * a[1] + s * b[1]]
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn length(a: [f64; 2]) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}

/// One piece of a loop as a point that runs along it, from nought at its
/// start to one at its end. Along an arc it goes round evenly.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Track {
    from: [f64; 2],
    to: [f64; 2],
    /// An arc's centre and the angle it turns through, counter-clockwise
    /// more than nothing. None for a line.
    turn: Option<([f64; 2], f64)>,
}

impl Track {
    fn of(piece: Piece) -> Track {
        let turn = match piece.edge {
            Edge::Line => None,
            Edge::Arc { centre, ccw } => {
                let sweep = piece.sweep();
                Some((centre, if ccw { sweep } else { -sweep }))
            }
        };
        Track {
            from: piece.from,
            to: piece.to,
            turn,
        }
    }

    /// Where the point is at `t` along.
    fn at(&self, t: f64) -> [f64; 2] {
        match self.turn {
            None => lerp(self.from, self.to, t),
            Some((centre, turn)) => {
                let d = sub(self.from, centre);
                let (s, c) = (t * turn).psin_cos();
                [
                    centre[0] + d[0] * c - d[1] * s,
                    centre[1] + d[0] * s + d[1] * c,
                ]
            }
        }
    }

    /// How fast the point goes at `t` along, as `t` goes from nought to
    /// one.
    fn heading(&self, t: f64) -> [f64; 2] {
        match self.turn {
            None => sub(self.to, self.from),
            Some((centre, turn)) => {
                let d = sub(self.at(t), centre);
                [-d[1] * turn, d[0] * turn]
            }
        }
    }

    /// How many straight lines between evenly spaced points of it keep
    /// every line within `within` of it.
    fn parts(&self, within: f64) -> u32 {
        let Some((centre, turn)) = self.turn else {
            return 1;
        };
        let r = length(sub(self.from, centre));
        let half = (1.0 - within / r).clamp(-1.0, 1.0).pacos();
        let least = if turn.abs() >= TAU { 3.0 } else { 1.0 };
        let parts = if half > 0.0 {
            (turn.abs() / (2.0 * half) - 1e-9).ceil().max(least)
        } else {
            least
        };
        parts.min(f64::from(u32::MAX)) as u32
    }
}

/// A piece of the low loop and the piece of the high loop it is joined
/// to.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pair {
    low: Track,
    high: Track,
    /// Whether the two are arcs that turn through the same angle, or
    /// lines: then the piece of every loop between them is a line or an
    /// arc too.
    even: bool,
    /// Where each piece starts, is half way along and ends, the low one's
    /// first.
    places: [([f64; 2], [f64; 2]); 3],
}

impl Pair {
    fn of(low: Track, high: Track) -> Pair {
        let even = match (low.turn, high.turn) {
            (Some((_, a)), Some((_, b))) => (a - b).abs() <= SWEEP_EPS,
            _ => true,
        };
        Pair {
            low,
            high,
            even,
            places: [0.0, 0.5, 1.0].map(|t| (low.at(t), high.at(t))),
        }
    }

    /// The point `at` says for `places` of this number, in the loop `s` of
    /// the way from the low loop to the high one.
    fn place(&self, number: usize, s: f64) -> [f64; 2] {
        let (low, high) = self.places[number];
        lerp(low, high, s)
    }

    /// The point at `t` along the piece of the loop `s` of the way from
    /// the low loop to the high one.
    fn at(&self, t: f64, s: f64) -> [f64; 2] {
        lerp(self.low.at(t), self.high.at(t), s)
    }

    /// The centre of the arc that stands for the piece of the loop `s` of
    /// the way from the low loop to the high one. Where the two arcs turn
    /// through the same angle it is that piece's own centre. Elsewhere it
    /// is the centre of the circle through the piece's two ends and its
    /// middle.
    fn centre(&self, s: f64) -> Option<[f64; 2]> {
        let ((low, _), (high, _)) = (self.low.turn?, self.high.turn?);
        let between = lerp(low, high, s);
        if self.even {
            return Some(between);
        }
        let (a, b, c) = (self.place(0, s), self.place(1, s), self.place(2, s));
        let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
        let (aa, bb, cc) = (
            a[0] * a[0] + a[1] * a[1],
            b[0] * b[0] + b[1] * b[1],
            c[0] * c[0] + c[1] * c[1],
        );
        let x = (aa * (b[1] - c[1]) + bb * (c[1] - a[1]) + cc * (a[1] - b[1])) / d;
        let y = (aa * (c[0] - b[0]) + bb * (a[0] - c[0]) + cc * (b[0] - a[0])) / d;
        Some(if x.is_finite() && y.is_finite() {
            [x, y]
        } else {
            between
        })
    }

    /// The most a ruling of the pair goes across, from its low end to its
    /// high end. For arcs, no less.
    fn across(&self) -> f64 {
        match (self.low.turn, self.high.turn) {
            (Some((cl, tl)), Some((ch, th))) => {
                // A ruling is the step from one centre to the other and
                // the step between the two spokes, which differ by their
                // lengths and by the angle between them.
                let (sl, sh) = (sub(self.low.from, cl), sub(self.high.from, ch));
                let start = (sl[0] * sh[1] - sl[1] * sh[0]).patan2(sl[0] * sh[0] + sl[1] * sh[1]);
                let end = start + (th - tl);
                let (rl, rh) = (length(sl), length(sh));
                let angle = start.abs().max(end.abs()).min(2.0);
                length(sub(ch, cl)) + (rh - rl).abs() + rh * angle
            }
            _ => {
                let start = length(sub(self.high.from, self.low.from));
                start.max(length(sub(self.high.to, self.low.to)))
            }
        }
    }
}

/// Walls ruled between two loops: a low loop and a high loop, each drawn
/// in its own plane, the two planes parallel. Each loop has the same
/// number of pieces, of the same kinds in the same order, and a straight
/// line, a ruling, joins each point of a piece of the low loop to the
/// point of the high loop's piece that is the same share of the way along
/// it. Along an arc a point goes round evenly.
///
/// The tool that cuts them is beside them, on the side `tool_side()`
/// says. Its axis may lean: a swarf cut lays the tool's side along the
/// rulings.
///
/// Everything is measured in the low loop's frame: the high loop is drawn
/// in it at `height()` above the low loop's plane.
#[derive(Debug, Clone, PartialEq)]
pub struct Ruled {
    drawn: Drawn,
    /// The high loop, in the low loop's frame, running the same way.
    high: Outline,
    pairs: Vec<Pair>,
    height: f64,
    tool_side: ToolSide,
    /// The cosine of the most a ruling may lean from the axis, or less.
    lean: f64,
    /// The most a loop between the two may be from the lines and arcs it
    /// is measured as, or more.
    slack: f64,
}

impl Ruled {
    /// The walls ruled between these two loops, with the tool on
    /// `tool_side` of them. The loops are kept running counter-clockwise
    /// seen along the low loop's normal, and both are turned round if they
    /// were given the other way.
    pub fn of(low: Drawing, high: Drawing, tool_side: ToolSide) -> Result<Ruled, RuledError> {
        let drawn = Drawn::new(low.origin, low.u, low.v, low.outline.clone())
            .map_err(|e| RuledError::Low(e.into()))?;
        Drawn::new(high.origin, high.u, high.v, high.outline.clone())
            .map_err(|e| RuledError::High(e.into()))?;
        let (axis, up) = (low.u.cross(low.v), high.u.cross(high.v));
        if axis.cross(up).length() > FRAME_EPS {
            return Err(RuledError::Parallel);
        }
        let height = (high.origin - low.origin).dot(axis);
        if height.is_nan() || height <= 0.0 {
            return Err(RuledError::Above);
        }
        // The high loop drawn in the low loop's frame. Seen from the other
        // side of its own plane, an arc turns the other way.
        let flipped = up.dot(axis) < 0.0;
        let to_low = |p: [f64; 2]| {
            let q = high.origin + high.u * p[0] + high.v * p[1] - low.origin;
            [q.dot(low.u), q.dot(low.v)]
        };
        let corners = high.outline.corners().iter().map(|c| to_low(*c)).collect();
        let edges = high.outline.edges().iter().map(|e| match *e {
            Edge::Line => Edge::Line,
            Edge::Arc { centre, ccw } => Edge::Arc {
                centre: to_low(centre),
                ccw: ccw != flipped,
            },
        });
        let mut high = Outline::unchecked(corners, edges.collect());
        let mut low = low.outline;
        let (count, other) = (low.corners().len(), high.corners().len());
        if count != other {
            return Err(RuledError::Pieces {
                low: count,
                high: other,
            });
        }
        let (a, b) = (low.twice_area(), high.twice_area());
        if (a > 0.0) != (b > 0.0) {
            return Err(RuledError::Way);
        }
        for (i, (a, b)) in low.edges().iter().zip(high.edges()).enumerate() {
            let same = match (a, b) {
                (Edge::Line, Edge::Line) => true,
                (Edge::Arc { ccw: a, .. }, Edge::Arc { ccw: b, .. }) => a == b,
                _ => false,
            };
            if !same {
                return Err(RuledError::Piece(i));
            }
        }
        if a < 0.0 {
            // Each turned round from its first corner: the pieces that
            // were paired still are.
            (low, high) = (low.reversed(), high.reversed());
        }
        let pairs: Vec<Pair> = low
            .pieces()
            .zip(high.pieces())
            .map(|(l, h)| Pair::of(Track::of(l), Track::of(h)))
            .collect();
        let steepest = pairs.iter().map(Pair::across).fold(0.0, f64::max) / height;
        let mut ruled = Ruled {
            drawn: Drawn {
                outline: low,
                ..drawn
            },
            high,
            pairs,
            height,
            tool_side,
            lean: 1.0 / (1.0 + steepest * steepest).sqrt(),
            slack: 0.0,
        };
        ruled.slack = 2.0 * ruled.farthest();
        Ok(ruled)
    }

    /// The most a loop between the two is found to be from the lines and
    /// arcs it is measured as, looked at in many places.
    fn farthest(&self) -> f64 {
        let mut most: f64 = 0.0;
        for pair in self.pairs.iter().filter(|pair| !pair.even) {
            for k in 1..SLACK_LOOPS {
                let s = f64::from(k) / f64::from(SLACK_LOOPS);
                let Some(centre) = pair.centre(s) else {
                    continue;
                };
                let radius = length(sub(pair.at(0.0, s), centre));
                for j in 0..=SLACK_POINTS {
                    let t = f64::from(j) / f64::from(SLACK_POINTS);
                    let off = length(sub(pair.at(t, s), centre)) - radius;
                    most = most.max(off.abs());
                }
            }
        }
        most
    }

    /// The direction from the low loop's plane to the high loop's: the
    /// low loop's normal.
    pub fn axis(&self) -> V3 {
        self.drawn.axis()
    }

    /// How far the high loop's plane is above the low loop's.
    pub fn height(&self) -> f64 {
        self.height
    }

    /// Which side of the walls the tool is on.
    pub fn tool_side(&self) -> ToolSide {
        self.tool_side
    }

    /// The low loop, counter-clockwise seen along the axis, in its own
    /// frame.
    pub fn low(&self) -> &Outline {
        &self.drawn.outline
    }

    /// The high loop, running the same way as the low loop, drawn in the
    /// low loop's frame.
    pub fn high(&self) -> &Outline {
        &self.high
    }

    /// How many pieces each loop has.
    pub fn pieces(&self) -> usize {
        self.pairs.len()
    }

    /// The point at these distances along the low loop's two directions
    /// and this height above its plane.
    pub fn at(&self, uv: [f64; 2], height: f64) -> P3 {
        self.drawn.at(uv, height)
    }

    /// Where a point lies: its distances along the low loop's two
    /// directions, and its height above the low loop's plane.
    pub fn locate(&self, p: P3) -> ([f64; 2], f64) {
        self.drawn.locate(p)
    }

    /// The pair of pieces with this number, the count of them wrapped
    /// round.
    fn pair(&self, piece: usize) -> &Pair {
        &self.pairs[piece % self.pairs.len()]
    }

    /// The point of the walls on the ruling that leaves the low loop
    /// `along` the way along the piece with this number, from nought at
    /// its start to one at its end, at `height` above the low loop's
    /// plane.
    pub fn point(&self, piece: usize, along: f64, height: f64) -> P3 {
        let uv = self.pair(piece).at(along, height / self.height);
        self.drawn.at(uv, height)
    }

    /// The ruling that leaves the low loop `along` the way along the piece
    /// with this number: its low end and its high end.
    pub fn ruling(&self, piece: usize, along: f64) -> (P3, P3) {
        (
            self.point(piece, along, 0.0),
            self.point(piece, along, self.height),
        )
    }

    /// The direction square to the walls at the point `point` gives,
    /// pointing to the tool's side, of unit length. None where the walls
    /// have no one direction there: where a piece has no length.
    pub fn normal(&self, piece: usize, along: f64, height: f64) -> Option<V3> {
        let pair = self.pair(piece);
        let s = height / self.height;
        let heading = lerp(pair.low.heading(along), pair.high.heading(along), s);
        let ruling = sub(pair.high.at(along), pair.low.at(along));
        // The heading crossed with the ruling, which runs up the height
        // as well: it points away from what a loop that runs
        // counter-clockwise encloses.
        let h = self.height;
        let out = self.drawn.u * (heading[1] * h)
            + self.drawn.v * (-heading[0] * h)
            + self.axis() * (heading[0] * ruling[1] - heading[1] * ruling[0]);
        let out = out.unit()?;
        Some(match self.tool_side {
            ToolSide::Outside => out,
            ToolSide::Inside => -out,
        })
    }

    /// How far inside the loop `s` of the way from the low loop to the high
    /// one a point is, negative outside. The loop is taken as lines and
    /// arcs: where a pair of arcs turn through different angles, the arc
    /// through the ends and the middle of the piece between them.
    fn depth_between(&self, s: f64, uv: [f64; 2]) -> f64 {
        if s <= 0.0 {
            return self.drawn.outline.depth(uv);
        }
        if s >= 1.0 {
            return self.high.depth(uv);
        }
        let count = self.pairs.len();
        let pieces = self.pairs.iter().enumerate().map(|(i, pair)| Piece {
            from: pair.place(0, s),
            to: self.pairs[(i + 1) % count].place(0, s),
            edge: match pair.centre(s) {
                None => Edge::Line,
                Some(centre) => Edge::Arc {
                    centre,
                    ccw: pair.low.turn.is_some_and(|(_, turn)| turn > 0.0),
                },
            },
        });
        depth_in(pieces, uv)
    }

    /// Whether `distance_tool_side` changes by no more than the distance
    /// moved.
    ///
    /// Up the height the loop moves across by no more than the steepest
    /// ruling leans, and the cosine the distance across is made shorter by
    /// takes a step across and such a move together to the step's own
    /// length. That holds of the loop itself. Where two paired arcs turn
    /// through different angles the loop is measured as other arcs, which
    /// may move faster.
    pub fn steady(&self) -> bool {
        self.pairs.iter().all(|pair| pair.even)
    }

    /// The most `distance_tool_side` may change by over the distance
    /// moved, in millimetres: nothing where the walls are steady.
    ///
    /// Measured on the loop itself the distance changes by no more than
    /// the distance moved. Where two paired arcs turn through different
    /// angles it is measured on arcs that are no farther from the loop
    /// than half the slack, so at each end of a move it is within half
    /// the slack of one that does.
    pub fn unsteady_by(&self) -> f64 {
        self.slack
    }

    /// The signed distance from `p` to the space the tool's side of the
    /// walls takes, between the two loops' planes: all that lies inside
    /// the loop at a point's height for a tool inside, and all that lies
    /// outside it for a tool outside. Negative inside that space.
    ///
    /// It is measured in the plane of the loop at the point's height, or
    /// at the nearer end beyond them, and that distance across is made
    /// shorter by the cosine of the most a ruling leans. It is never more
    /// than the true distance, and is within a share of it as small as
    /// that cosine is near one. Where two paired arcs turn through
    /// different angles, the loop between them is measured as arcs, and
    /// the distance across is made shorter by as much as those may be
    /// off.
    pub fn distance_tool_side(&self, p: P3) -> f64 {
        let (uv, height) = self.locate(p);
        let depth = self.depth_between(height / self.height, uv);
        let across = self.lean
            * match self.tool_side {
                ToolSide::Inside => -depth,
                ToolSide::Outside => depth,
            };
        let across = if across > 0.0 {
            (across - self.slack).max(0.0)
        } else {
            (across + self.slack).min(0.0)
        };
        both(across, (-height).max(height - self.height))
    }

    /// The two loops as points joined by straight lines, each point of
    /// the low loop with the point of the high loop on its ruling: every
    /// corner, and along each pair of arcs as many evenly spaced points as
    /// keep the lines of both within `within` of them. For showing the
    /// walls; nothing is measured from them.
    pub fn rings(&self, within: f64) -> (Vec<P3>, Vec<P3>) {
        let (mut low, mut high) = (Vec::new(), Vec::new());
        for (i, pair) in self.pairs.iter().enumerate() {
            let parts = pair.low.parts(within).max(pair.high.parts(within));
            for j in 0..parts {
                let (a, b) = self.ruling(i, f64::from(j) / f64::from(parts));
                low.push(a);
                high.push(b);
            }
        }
        (low, high)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Extrude;

    fn near(got: f64, want: f64, within: f64) {
        assert!((got - want).abs() <= within, "{got} is not {want}");
    }

    /// A slot 20 by 10 with round ends, about the origin, and a square 4
    /// across with corners rounded to 1.
    fn slot() -> Outline {
        let arc = |centre| Edge::Arc { centre, ccw: true };
        Outline::new(
            vec![[-10.0, -5.0], [10.0, -5.0], [10.0, 5.0], [-10.0, 5.0]],
            vec![Edge::Line, arc([10.0, 0.0]), Edge::Line, arc([-10.0, 0.0])],
        )
        .expect("a slot")
    }

    /// A square of `2 a` about the origin, its corners rounded to `r`,
    /// moved by `by`.
    fn rounded(a: f64, r: f64, by: [f64; 2]) -> Outline {
        let p = |x: f64, y: f64| [x + by[0], y + by[1]];
        let arc = |x, y| Edge::Arc {
            centre: p(x, y),
            ccw: true,
        };
        let b = a - r;
        Outline::new(
            vec![
                p(-b, -a),
                p(b, -a),
                p(a, -b),
                p(a, b),
                p(b, a),
                p(-b, a),
                p(-a, b),
                p(-a, -b),
            ],
            vec![
                Edge::Line,
                arc(b, -b),
                Edge::Line,
                arc(b, b),
                Edge::Line,
                arc(-b, b),
                Edge::Line,
                arc(-b, -b),
            ],
        )
        .expect("a rounded square")
    }

    /// A frame that stands along nothing in particular, and the same
    /// frame moved `by` along its normal and turned in its plane by a
    /// quarter.
    fn frames(by: f64) -> ((P3, V3, V3), (P3, V3, V3)) {
        let (u, v) = (V3::new(0.6, 0.8, 0.0), V3::new(0.0, 0.0, 1.0));
        let origin = P3::new(1.0, 2.0, 3.0);
        let n = u.cross(v);
        ((origin, u, v), (origin + n * by, v, -u))
    }

    fn drawing((origin, u, v): (P3, V3, V3), outline: Outline) -> Drawing {
        Drawing {
            origin,
            u,
            v,
            outline,
        }
    }

    /// An outline drawn in the turned frame that is the same as this one
    /// drawn in the first.
    fn turned(outline: &Outline) -> Outline {
        // A point `x y` of the first frame is `y -x` of the turned one.
        let turn = |p: [f64; 2]| [p[1], -p[0]];
        let corners = outline.corners().iter().map(|c| turn(*c)).collect();
        let edges = outline
            .edges()
            .iter()
            .map(|e| match *e {
                Edge::Line => Edge::Line,
                Edge::Arc { centre, ccw } => Edge::Arc {
                    centre: turn(centre),
                    ccw,
                },
            })
            .collect();
        Outline::new(corners, edges).expect("turned")
    }

    #[test]
    fn walls_ruled_between_a_loop_and_itself_straight_above_are_its_extrude() {
        for outline in [
            slot(),
            rounded(6.0, 1.5, [0.0, 0.0]),
            Outline::circle([1.0, 2.0], 4.0),
            Outline::polygon(vec![
                [0.0, 0.0],
                [4.0, 0.0],
                [4.0, 1.0],
                [1.0, 1.0],
                [1.0, 3.0],
                [0.0, 3.0],
            ]),
        ] {
            for side in [ToolSide::Inside, ToolSide::Outside] {
                let (low, high) = frames(5.0);
                let ruled = Ruled::of(
                    drawing(low, outline.clone()),
                    drawing(high, turned(&outline)),
                    side,
                )
                .expect("ruled");
                assert_eq!(ruled.lean, 1.0);
                assert_eq!(ruled.slack, 0.0);
                near(ruled.height(), 5.0, 1e-12);
                let (o, u, v) = low;
                let walls = Extrude::of(o, u, v, outline.clone(), 0.0, 5.0, side).expect("walls");
                assert_eq!(ruled.axis(), walls.axis());
                // The same distance everywhere about them.
                let (lo, hi) = outline.bounds();
                for i in 0..=24 {
                    for j in 0..=24 {
                        for k in 0..=8 {
                            let uv = [
                                lo[0] - 3.0 + (hi[0] - lo[0] + 6.0) * f64::from(i) / 24.0,
                                lo[1] - 3.0 + (hi[1] - lo[1] + 6.0) * f64::from(j) / 24.0,
                            ];
                            let p = walls.at(uv, -2.0 + f64::from(k));
                            near(
                                ruled.distance_tool_side(p),
                                walls.distance_tool_side(p),
                                1e-12,
                            );
                        }
                    }
                }
                // The normal is the way the walls' distance falls fastest.
                let step = 1e-6;
                for piece in 0..ruled.pieces() {
                    for along in [0.1, 0.5, 0.9] {
                        let p = ruled.point(piece, along, 2.5);
                        near(walls.distance_tool_side(p), 0.0, 1e-12);
                        let n = ruled.normal(piece, along, 2.5).expect("a normal");
                        let fall = |w: V3| {
                            (walls.distance_tool_side(p + w * (-step))
                                - walls.distance_tool_side(p + w * step))
                                / (2.0 * step)
                        };
                        let falls = V3::new(fall(V3::X), fall(V3::Y), fall(V3::Z));
                        assert!((falls - n).length() < 1e-6, "{falls:?} {n:?}");
                    }
                }
            }
        }
    }

    /// The low loop rounded, and a high loop drawn in a turned frame 8
    /// above that is smaller, set off to one side and rounded more.
    fn leaning(side: ToolSide) -> Ruled {
        let (low, high) = frames(8.0);
        Ruled::of(
            drawing(low, rounded(6.0, 1.5, [0.0, 0.0])),
            drawing(high, turned(&rounded(4.5, 2.0, [0.7, -0.4]))),
            side,
        )
        .expect("ruled")
    }

    #[test]
    fn a_point_of_a_ruling_is_on_the_walls_and_the_normal_is_square_to_the_ruling() {
        for side in [ToolSide::Inside, ToolSide::Outside] {
            let ruled = leaning(side);
            assert!(ruled.lean < 1.0 && ruled.slack == 0.0);
            for piece in 0..ruled.pieces() {
                for along in [0.0, 0.2, 0.5, 0.75, 1.0] {
                    let (a, b) = ruled.ruling(piece, along);
                    let way = b - a;
                    for k in 0..=10 {
                        let height = 0.8 * f64::from(k);
                        let p = ruled.point(piece, along, height);
                        // On the straight line between the ruling's ends.
                        let off = (p - a) - way * (f64::from(k) / 10.0);
                        assert!(off.length() < 1e-12);
                        near(ruled.distance_tool_side(p), 0.0, 1e-12);
                        let n = ruled.normal(piece, along, height).expect("a normal");
                        near(n.length(), 1.0, 1e-12);
                        near(n.dot(way), 0.0, 1e-12);
                        // Toward the tool, off the walls, is the tool's side,
                        // and away from it is not.
                        if k > 0 && k < 10 {
                            assert!(ruled.distance_tool_side(p + n * 0.05) < 0.0);
                            assert!(ruled.distance_tool_side(p + n * -0.05) > 0.0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_distance_to_leaning_walls_is_never_more_than_the_true_one() {
        for side in [ToolSide::Inside, ToolSide::Outside] {
            let ruled = leaning(side);
            // Points of the walls, near enough to each other that the
            // nearest of them is within 0.2 of the nearest point of the
            // walls.
            let mut on = Vec::new();
            for piece in 0..ruled.pieces() {
                for i in 0..=48 {
                    for k in 0..=32 {
                        let along = f64::from(i) / 48.0;
                        on.push(ruled.point(piece, along, 0.25 * f64::from(k)));
                    }
                }
            }
            for i in 0..=10 {
                for j in 0..=10 {
                    for k in 0..=4 {
                        let uv = [-9.0 + 1.8 * f64::from(i), -9.0 + 1.8 * f64::from(j)];
                        let height = 0.5 + 1.75 * f64::from(k);
                        let p = ruled.at(uv, height);
                        let d = ruled.distance_tool_side(p);
                        let nearest = on
                            .iter()
                            .map(|q| (*q - p).length())
                            .fold(f64::MAX, f64::min);
                        assert!(d.abs() <= nearest + 1e-9, "{uv:?} {k}: {d} {nearest}");
                        // And short of the true one by no more than the
                        // lean's share. On the tool's side an end may be
                        // nearer than the walls.
                        let bound = if d < 0.0 {
                            nearest.min(height).min(8.0 - height)
                        } else {
                            nearest
                        };
                        assert!(
                            d.abs() >= ruled.lean * bound - 0.2,
                            "{uv:?} {k}: {d} {bound}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_distance_changes_by_no_more_than_the_way_gone() {
        let ruled = leaning(ToolSide::Outside);
        let step = 0.37;
        for i in 0..30 {
            for j in 0..30 {
                for k in 0..12 {
                    let uv = [-10.0 + 0.7 * f64::from(i), -10.0 + 0.7 * f64::from(j)];
                    let p = ruled.at(uv, -1.5 + 0.9 * f64::from(k));
                    let here = ruled.distance_tool_side(p);
                    for way in [V3::X, V3::Y, V3::Z, V3::new(0.6, 0.0, 0.8)] {
                        let there = ruled.distance_tool_side(p + way * step);
                        assert!((there - here).abs() <= step + 1e-12, "{uv:?} {k}");
                    }
                }
            }
        }
    }

    /// The most any of many random pairs of points, near and far, differ
    /// in what is said of them past how far apart they are.
    fn past_the_way_gone(ruled: &Ruled, seed: u64) -> f64 {
        let mut state = seed;
        let mut rng = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut most = 0.0_f64;
        for _ in 0..40_000 {
            let uv = [(rng() - 0.5) * 24.0, (rng() - 0.5) * 24.0];
            let mut p = ruled.at(uv, (rng() * 1.4 - 0.2) * ruled.height());
            if rng() < 0.5 {
                // Beside the walls, or on them.
                let piece = (rng() * ruled.pieces() as f64) as usize;
                p = ruled.point(piece, rng(), rng() * ruled.height());
                p = p + V3::new(rng() - 0.5, rng() - 0.5, rng() - 0.5) * 0.02;
            }
            let way = V3::new(rng() - 0.5, rng() - 0.5, rng() - 0.5);
            let Some(way) = way.unit() else { continue };
            let far = 10f64.ppowf(rng() * 5.0 - 4.0);
            let q = p + way * far;
            let changed = ruled.distance_tool_side(q) - ruled.distance_tool_side(p);
            most = most.max(changed.abs() - (q - p).length());
        }
        most
    }

    /// Pairs of loops to rule walls between, some of arcs that turn
    /// through different angles: a name, the low loop and the high one.
    fn loops_that_twist_and_lean() -> Vec<(&'static str, Outline, Outline)> {
        let slice = |r: f64, half: f64, turn: f64| {
            let at = |a: f64| [r * (a + turn).pcos(), r * (a + turn).psin()];
            let centre = [0.0, 0.0];
            Outline::new(
                vec![at(half), at(-half)],
                vec![Edge::Line, Edge::Arc { centre, ccw: true }],
            )
            .expect("a loop")
        };
        let square = |a: f64, turn: f64, by: f64| {
            let corner = |k: f64| {
                let t = turn + k * TAU / 4.0;
                [a * t.pcos() + by, a * t.psin() - by]
            };
            Outline::polygon([0.0, 1.0, 2.0, 3.0].map(corner).to_vec())
        };
        let loops = [
            (
                "a square turned",
                square(6.0, 0.0, 0.0),
                square(6.0, 0.7, 0.0),
            ),
            (
                "a square moved",
                square(6.0, 0.2, 0.0),
                square(3.0, 0.4, 2.0),
            ),
            ("even arcs", slice(5.0, 1.0, 0.0), slice(3.0, 1.0, 0.0)),
            (
                "even arcs turned",
                slice(5.0, 1.0, 0.0),
                slice(6.0, 1.0, 0.6),
            ),
            ("uneven arcs", slice(5.0, 1.0, 0.0), slice(4.0, 0.8, 0.0)),
            (
                "very uneven arcs",
                slice(5.0, 1.4, 0.0),
                slice(3.0, 0.5, 0.0),
            ),
            (
                "uneven arcs turned",
                slice(5.0, 1.2, 0.0),
                slice(5.0, 0.6, 0.5),
            ),
        ];
        let mut loops = loops.to_vec();
        // Arcs that end as another share of a turn than they start as,
        // from a sliver to nearly the whole of one.
        for low in [0.05, 0.4, 1.0, 2.0, 3.0] {
            for high in [0.05, 0.4, 1.0, 2.0, 3.0] {
                let arcs = (slice(5.0, low, 0.0), slice(4.0, high, 0.3));
                loops.push(("arcs of any two sweeps", arcs.0, arcs.1));
            }
        }
        loops
    }

    #[test]
    fn walls_that_twist_and_lean_change_by_no_more_than_the_way_gone() {
        let loops = loops_that_twist_and_lean();
        let mut said = Vec::new();
        let (mut steady, mut not) = (0, 0);
        for (name, low, high) in &loops {
            for height in [2.0, 10.0] {
                for side in [ToolSide::Inside, ToolSide::Outside] {
                    let (one, other) = frames(height);
                    let ruled = Ruled::of(
                        drawing(one, low.clone()),
                        drawing(other, turned(high)),
                        side,
                    )
                    .expect("ruled");
                    if !ruled.steady() {
                        assert!(name.contains("uneven") || name.contains("any two"));
                        not += 1;
                        continue;
                    }
                    steady += 1;
                    let past = past_the_way_gone(&ruled, 9);
                    if past > 1e-9 {
                        said.push(format!("{name} {height} {side:?}: {past:e}"));
                    }
                }
            }
        }
        assert!(said.is_empty(), "{said:#?}");
        assert!(steady >= 32 && not >= 80, "{steady} steady, {not} not");
    }

    #[test]
    fn uneven_walls_change_by_no_more_than_the_way_gone_and_what_they_are_unsteady_by() {
        let (mut most, mut past_the_way) = (0.0_f64, 0);
        for (name, low, high) in &loops_that_twist_and_lean() {
            for height in [2.0, 10.0] {
                for side in [ToolSide::Inside, ToolSide::Outside] {
                    let (one, other) = frames(height);
                    let ruled = Ruled::of(
                        drawing(one, low.clone()),
                        drawing(other, turned(high)),
                        side,
                    )
                    .expect("ruled");
                    if ruled.steady() {
                        assert_eq!(ruled.unsteady_by(), 0.0, "{name}");
                        continue;
                    }
                    let past = past_the_way_gone(&ruled, 5);
                    let by = ruled.unsteady_by();
                    assert!(past <= by, "{name} {height} {side:?}: {past:e} past {by:e}");
                    most = most.max(past);
                    past_the_way += usize::from(past > 1e-6);
                }
            }
        }
        // Some of them are past the way gone, by hundredths of a
        // millimetre.
        assert!(past_the_way >= 10 && most > 1e-2, "{past_the_way} {most:e}");
    }

    #[test]
    fn arcs_that_turn_through_different_angles_are_measured_within_their_slack() {
        // A loop of a line and an arc, and above it one whose arc turns
        // through less.
        let d = |r: f64, half: f64| {
            let (s, c) = half.psin_cos();
            let (a, b) = ([r * c, -r * s], [r * c, r * s]);
            Outline::new(
                vec![b, a],
                vec![
                    Edge::Line,
                    Edge::Arc {
                        centre: [0.0, 0.0],
                        ccw: true,
                    },
                ],
            )
            .expect("a loop")
        };
        let (low, high) = frames(10.0);
        let ruled = Ruled::of(
            drawing(low, d(5.0, 1.0)),
            drawing(high, turned(&d(4.0, 0.8))),
            ToolSide::Outside,
        )
        .expect("ruled");
        assert!(ruled.slack > 0.0 && ruled.slack < 0.05, "{}", ruled.slack);
        for along in [0.1, 0.3, 0.5, 0.7, 0.9] {
            for height in [1.0, 3.0, 5.0, 7.0, 9.0] {
                let p = ruled.point(1, along, height);
                assert!(
                    ruled.distance_tool_side(p).abs() <= ruled.slack,
                    "{along} {height}"
                );
            }
        }
    }

    #[test]
    fn rings_pair_each_point_of_the_low_loop_with_one_on_its_ruling() {
        let ruled = leaning(ToolSide::Inside);
        let (low, high) = ruled.rings(0.01);
        assert_eq!(low.len(), high.len());
        assert!(low.len() > 8 * 2);
        for (a, b) in low.iter().zip(&high) {
            near(ruled.locate(*a).1, 0.0, 1e-12);
            near(ruled.locate(*b).1, 8.0, 1e-12);
            let middle = *a + (*b - *a) * 0.5;
            near(ruled.distance_tool_side(middle), 0.0, 1e-12);
        }
    }

    #[test]
    fn loops_that_do_not_make_ruled_walls_are_refused() {
        let (low, high) = frames(5.0);
        let square = || rounded(6.0, 1.5, [0.0, 0.0]);
        let make = |a: Drawing, b: Drawing| Ruled::of(a, b, ToolSide::Inside).err();
        assert_eq!(
            make(
                drawing(low, square()),
                drawing(high, Outline::circle([0.0, 0.0], 3.0))
            ),
            Some(RuledError::Pieces { low: 8, high: 1 })
        );
        let mut edges = square().edges().to_vec();
        edges[1] = Edge::Line;
        let lined = Outline::new(square().corners().to_vec(), edges).expect("lined");
        assert_eq!(
            make(drawing(low, square()), drawing(high, turned(&lined))),
            Some(RuledError::Piece(1))
        );
        assert_eq!(
            make(
                drawing(low, square()),
                drawing(high, turned(&square().reversed()))
            ),
            Some(RuledError::Way)
        );
        // Below, and in the same plane.
        let (under, _) = frames(0.0);
        let below = (under.0 + under.1.cross(under.2) * -1.0, under.1, under.2);
        assert_eq!(
            make(drawing(low, square()), drawing(below, square())),
            Some(RuledError::Above)
        );
        assert_eq!(
            make(drawing(low, square()), drawing(under, square())),
            Some(RuledError::Above)
        );
        // A plane that leans.
        let leans = (high.0, V3::X, V3::new(0.0, 0.6, 0.8));
        assert_eq!(
            make(drawing(low, square()), drawing(leans, square())),
            Some(RuledError::Parallel)
        );
        assert_eq!(
            make(
                drawing(low, Outline::polygon(vec![[0.0, 0.0], [1.0, 1.0]])),
                drawing(high, square())
            ),
            Some(RuledError::Low(LoopError::TooFewPoints))
        );
        let bad = (high.0, high.1 * 2.0, high.2);
        assert_eq!(
            make(drawing(low, square()), drawing(bad, square())),
            Some(RuledError::High(LoopError::Frame))
        );
        // A high plane seen from below is still above.
        let flipped = (high.0, high.2, high.1);
        let mirror = |p: [f64; 2]| [p[1], p[0]];
        let outline = turned(&square());
        let corners = outline.corners().iter().map(|c| mirror(*c)).collect();
        let edges = outline
            .edges()
            .iter()
            .map(|e| match *e {
                Edge::Line => Edge::Line,
                Edge::Arc { centre, ccw } => Edge::Arc {
                    centre: mirror(centre),
                    ccw: !ccw,
                },
            })
            .collect();
        let seen = Outline::new(corners, edges).expect("mirrored");
        let ruled = Ruled::of(
            drawing(low, square()),
            drawing(flipped, seen),
            ToolSide::Inside,
        )
        .expect("ruled");
        assert_eq!(ruled.lean, 1.0);
        near(ruled.height(), 5.0, 1e-12);
    }
}
