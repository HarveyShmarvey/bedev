//! Outlines: closed curves drawn in a plane's two directions, whose
//! edges are straight lines or arcs of circles.
//!
//! An arc is kept as its two ends, its centre and the way it turns, and
//! everything asked of an outline is answered from the true arc: how far
//! a point is from it, which side of it a point is on, what it encloses.

use std::f64::consts::TAU;

use bedev_math::Portable;

/// How far an arc's two ends may differ in their distance from its
/// centre, for each millimetre of its radius and at least for one.
const ARC_EPS: f64 = 1e-9;

/// How far a corner between two edges may turn inward and still be
/// taken not to turn, as the sine of the angle.
const TURN_EPS: f64 = 1e-9;

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn length(a: [f64; 2]) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: [f64; 2]) -> [f64; 2] {
    let len = length(a);
    if len > 0.0 {
        [a[0] / len, a[1] / len]
    } else {
        a
    }
}

/// How an outline goes from one of its corners to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edge {
    /// Straight.
    Line,
    /// Round a centre, both corners the same distance from it. `ccw`
    /// says whether it turns counter-clockwise, seen from the side the
    /// plane's first direction crossed with its second points to. An arc
    /// from a corner to itself is the whole circle.
    Arc { centre: [f64; 2], ccw: bool },
}

impl Edge {
    /// The same edge gone along the other way.
    fn turned(self) -> Edge {
        match self {
            Edge::Line => Edge::Line,
            Edge::Arc { centre, ccw } => Edge::Arc { centre, ccw: !ccw },
        }
    }
}

/// One edge of an outline with the two corners it joins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub edge: Edge,
}

/// How far a point is from the nearest point of the straight line
/// between two others, squared.
fn off_line2(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (e, w) = (sub(b, a), sub(p, a));
    let len2 = dot(e, e);
    let along = if len2 > 0.0 {
        (dot(w, e) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let off = [w[0] - e[0] * along, w[1] - e[1] * along];
    dot(off, off)
}

impl Piece {
    /// The straight piece from one point to another.
    pub fn line(from: [f64; 2], to: [f64; 2]) -> Piece {
        Piece {
            from,
            to,
            edge: Edge::Line,
        }
    }

    /// The radius of an arc: how far it starts from its centre. Nothing
    /// for a straight piece.
    pub fn radius(&self) -> f64 {
        match self.edge {
            Edge::Line => 0.0,
            Edge::Arc { centre, .. } => length(sub(self.from, centre)),
        }
    }

    /// The angle an arc goes round, in radians: more than nothing and no
    /// more than a whole turn. Nothing for a straight piece.
    pub fn sweep(&self) -> f64 {
        match self.edge {
            Edge::Line => 0.0,
            Edge::Arc { centre, ccw } => {
                if self.from == self.to {
                    return TAU;
                }
                let (a, b) = (sub(self.from, centre), sub(self.to, centre));
                let turn = cross(a, b).patan2(dot(a, b));
                let turn = if ccw { turn } else { -turn };
                if turn <= 0.0 {
                    turn + TAU
                } else {
                    turn
                }
            }
        }
    }

    /// The piece's length.
    pub fn length(&self) -> f64 {
        match self.edge {
            Edge::Line => length(sub(self.to, self.from)),
            Edge::Arc { .. } => self.radius() * self.sweep(),
        }
    }

    /// The same piece gone along the other way.
    pub fn reversed(&self) -> Piece {
        Piece {
            from: self.to,
            to: self.from,
            edge: self.edge.turned(),
        }
    }

    /// An arc's ends as directions from its centre, the one a
    /// counter-clockwise turn starts from first.
    fn spokes(&self, centre: [f64; 2], ccw: bool) -> ([f64; 2], [f64; 2]) {
        let (a, b) = (sub(self.from, centre), sub(self.to, centre));
        if ccw {
            (a, b)
        } else {
            (b, a)
        }
    }

    /// Whether an arc passes through the direction `d` from its centre,
    /// its ends included. Always for a straight piece.
    pub fn passes(&self, d: [f64; 2]) -> bool {
        let Edge::Arc { centre, ccw } = self.edge else {
            return true;
        };
        if self.from == self.to {
            return true;
        }
        let (a, b) = self.spokes(centre, ccw);
        let (turn, same) = (cross(a, b), dot(a, b));
        if turn > 0.0 || (turn == 0.0 && same < 0.0) {
            // No more than half a turn.
            cross(a, d) >= 0.0 && cross(d, b) >= 0.0
        } else if turn == 0.0 {
            true
        } else {
            // More than half a turn: everything but what lies strictly
            // between its end and its start.
            !(cross(b, d) > 0.0 && cross(d, a) > 0.0)
        }
    }

    /// How far a point is from the nearest point of the piece, squared.
    pub fn off2(&self, p: [f64; 2]) -> f64 {
        match self.edge {
            Edge::Line => off_line2(p, self.from, self.to),
            Edge::Arc { centre, .. } => {
                let d = sub(p, centre);
                if self.passes(d) {
                    let short = length(d) - self.radius();
                    short * short
                } else {
                    let (a, b) = (sub(p, self.from), sub(p, self.to));
                    dot(a, a).min(dot(b, b))
                }
            }
        }
    }

    /// How far a point is from the nearest point of the piece.
    pub fn off(&self, p: [f64; 2]) -> f64 {
        self.off2(p).sqrt()
    }

    /// An arc cut where it is highest and lowest along the plane's second
    /// direction: its parts, each of which only rises or only falls. Each
    /// is its two ends in the order a counter-clockwise turn reaches
    /// them, and whether it is of the half of the circle farther along
    /// the first direction, where such a turn rises. A straight piece has
    /// no parts.
    pub fn rising_and_falling(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2], bool)> {
        // The arc's start, up to two turns and its end, and how many.
        let (mut stops, mut count, mut rises) = ([[0.0; 2]; 4], 0, false);
        if let Edge::Arc { centre, ccw } = self.edge {
            (count, rises) = self.stops(centre, ccw, &mut stops);
        }
        (1..count).map(move |k| (stops[k - 1], stops[k], rises == (k % 2 == 1)))
    }

    /// Puts an arc's start, the places it turns from rising to falling or
    /// back, and its end in `stops`, in the order a counter-clockwise turn
    /// reaches them. Gives how many there are and whether it rises first.
    fn stops(&self, centre: [f64; 2], ccw: bool, stops: &mut [[f64; 2]; 4]) -> (usize, bool) {
        let r = self.radius();
        let (s, e) = if ccw {
            (self.from, self.to)
        } else {
            (self.to, self.from)
        };
        let (top, bottom) = ([centre[0], centre[1] + r], [centre[0], centre[1] - r]);
        let rises = s[0] > centre[0] || (s[0] == centre[0] && s[1] < centre[1]);
        let turns = if rises { [top, bottom] } else { [bottom, top] };
        let start = sub(s, centre);
        stops[0] = s;
        let mut count = 1;
        for stop in turns {
            let d = sub(stop, centre);
            // The arc's own start, come round to again, is no turn.
            let again = cross(start, d) == 0.0 && dot(start, d) > 0.0;
            if again || !self.passes(d) {
                break;
            }
            stops[count] = stop;
            count += 1;
        }
        stops[count] = e;
        (count + 1, rises)
    }

    /// Whether a line from a point along the plane's first direction
    /// crosses the piece an odd number of times. A piece that ends level
    /// with the point is crossed when its other end is above, so that
    /// pieces joined end to end are crossed once where they join.
    fn crossed_from(&self, p: [f64; 2]) -> bool {
        let centre = match self.edge {
            Edge::Line => {
                let (a, b) = (self.from, self.to);
                return (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            }
            Edge::Arc { centre, .. } => centre,
        };
        let r = self.radius();
        // Level with the point the arc has nothing: it is all above, or
        // none of it is.
        let (low, high) = (centre[1] - r, centre[1] + r);
        let (from, to) = (self.from[1], self.to[1]);
        if p[1] >= high.max(from).max(to) || p[1] < low.min(from).min(to) {
            return false;
        }
        let mut crossed = false;
        for (a, b, right) in self.rising_and_falling() {
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let dy = p[1] - centre[1];
                let half = (r * r - dy * dy).max(0.0).sqrt();
                let x = if right {
                    centre[0] + half
                } else {
                    centre[0] - half
                };
                if p[0] < x {
                    crossed = !crossed;
                }
            }
        }
        crossed
    }

    /// The direction the piece leaves its start in, of unit length.
    pub fn leaves(&self) -> [f64; 2] {
        self.heading(self.from)
    }

    /// The direction the piece arrives at its end in, of unit length.
    pub fn arrives(&self) -> [f64; 2] {
        self.heading(self.to)
    }

    /// The direction the piece runs in at a point of it.
    fn heading(&self, at: [f64; 2]) -> [f64; 2] {
        match self.edge {
            Edge::Line => unit(sub(self.to, self.from)),
            Edge::Arc { centre, ccw } => {
                let d = unit(sub(at, centre));
                if ccw {
                    [-d[1], d[0]]
                } else {
                    [d[1], -d[0]]
                }
            }
        }
    }

    /// The low and high corners of the box round the piece.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut lo = [self.from[0].min(self.to[0]), self.from[1].min(self.to[1])];
        let mut hi = [self.from[0].max(self.to[0]), self.from[1].max(self.to[1])];
        if let Edge::Arc { centre, .. } = self.edge {
            let r = self.radius();
            for (k, way) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
                let mut d = [0.0, 0.0];
                d[k] = way;
                if self.passes(d) {
                    lo[k] = lo[k].min(centre[k] + way * r);
                    hi[k] = hi[k].max(centre[k] + way * r);
                }
            }
        }
        (lo, hi)
    }

    /// What the piece adds to twice the area of the outline it is part
    /// of, positive where the outline runs counter-clockwise.
    fn twice_area(&self) -> f64 {
        let chord = cross(self.from, self.to);
        match self.edge {
            Edge::Line => chord,
            Edge::Arc { ccw, .. } => {
                // What lies between the arc and the straight line from
                // its start to its end.
                let (r, sweep) = (self.radius(), self.sweep());
                let bow = r * r * (sweep - sweep.psin());
                if ccw {
                    chord + bow
                } else {
                    chord - bow
                }
            }
        }
    }

    /// Whether a point of the piece's whole line or whole circle is on
    /// the piece itself.
    pub fn holds(&self, p: [f64; 2]) -> bool {
        match self.edge {
            Edge::Line => {
                let e = sub(self.to, self.from);
                let along = dot(sub(p, self.from), e);
                (0.0..=dot(e, e)).contains(&along)
            }
            Edge::Arc { centre, .. } => self.passes(sub(p, centre)),
        }
    }

    /// How far apart two pieces are at their nearest: nothing when they
    /// cross or touch.
    pub fn apart(&self, other: &Piece) -> f64 {
        let ends = self
            .off2(other.from)
            .min(self.off2(other.to))
            .min(other.off2(self.from))
            .min(other.off2(self.to));
        match (self.edge, other.edge) {
            (Edge::Line, Edge::Line) => {
                let (a, b, c, d) = (self.from, self.to, other.from, other.to);
                let side = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| cross(sub(p, o), sub(q, o));
                let crosses = (side(a, b, c) > 0.0) != (side(a, b, d) > 0.0)
                    && (side(c, d, a) > 0.0) != (side(c, d, b) > 0.0);
                if crosses {
                    0.0
                } else {
                    ends.sqrt()
                }
            }
            _ => {
                if carriers_meet(self, other, 0.0)
                    .into_iter()
                    .any(|q| self.holds(q) && other.holds(q))
                {
                    return 0.0;
                }
                ends.min(self.between2(other)).sqrt()
            }
        }
    }

    /// The least distance, squared, between a point within one piece and
    /// a point within the other where neither is an end: where the line
    /// from an arc's centre square to a straight piece, or through the
    /// other arc's centre, meets both. Infinite when there is no such
    /// place.
    fn between2(&self, other: &Piece) -> f64 {
        let none = f64::INFINITY;
        match (self.edge, other.edge) {
            (Edge::Line, Edge::Line) => none,
            (Edge::Arc { .. }, Edge::Line) => other.between2(self),
            (Edge::Line, Edge::Arc { centre, .. }) => {
                let e = sub(self.to, self.from);
                let len2 = dot(e, e);
                if len2 <= 0.0 {
                    return none;
                }
                let along = dot(sub(centre, self.from), e) / len2;
                if !(0.0..=1.0).contains(&along) {
                    return none;
                }
                let foot = [self.from[0] + e[0] * along, self.from[1] + e[1] * along];
                let d = sub(foot, centre);
                let gap = length(d) - other.radius();
                if gap >= 0.0 && other.passes(d) {
                    gap * gap
                } else {
                    none
                }
            }
            (Edge::Arc { centre: c1, .. }, Edge::Arc { centre: c2, .. }) => {
                let d = sub(c2, c1);
                let far = length(d);
                let (r1, r2) = (self.radius(), other.radius());
                let back = [-d[0], -d[1]];
                // Each circle outside the other, or one within the
                // other: the first arc's point and the second's, as
                // directions from their centres.
                let (gap, from1, from2) = if far >= r1 + r2 {
                    (far - r1 - r2, d, back)
                } else if far > 0.0 && far <= r1 - r2 {
                    (r1 - r2 - far, d, d)
                } else if far > 0.0 && far <= r2 - r1 {
                    (r2 - r1 - far, back, back)
                } else {
                    return none;
                };
                if self.passes(from1) && other.passes(from2) {
                    gap * gap
                } else {
                    none
                }
            }
        }
    }
}

/// Where the whole line or whole circle of one piece meets that of
/// another: no point, one or two. Two that only touch, or come within
/// `slack` of touching, meet in the one point between them. Lines that
/// run the same way, and circles about one centre, meet nowhere.
pub fn carriers_meet(one: &Piece, other: &Piece, slack: f64) -> Vec<[f64; 2]> {
    match (one.edge, other.edge) {
        (Edge::Line, Edge::Line) => {
            let (u, v) = (sub(one.to, one.from), sub(other.to, other.from));
            let denom = cross(u, v);
            if denom.abs() <= 1e-12 * length(u) * length(v) {
                return Vec::new();
            }
            let t = cross(sub(other.from, one.from), v) / denom;
            vec![[one.from[0] + u[0] * t, one.from[1] + u[1] * t]]
        }
        (Edge::Arc { .. }, Edge::Line) => carriers_meet(other, one, slack),
        (Edge::Line, Edge::Arc { centre, .. }) => {
            let along = unit(sub(one.to, one.from));
            let r = other.radius();
            let w = sub(centre, one.from);
            // How far the centre is off the line, and where on the line
            // it is nearest.
            let (off, near) = (cross(along, w), dot(along, w));
            if off.abs() > r + slack {
                return Vec::new();
            }
            let foot = [one.from[0] + along[0] * near, one.from[1] + along[1] * near];
            let half = (r * r - off * off).max(0.0).sqrt();
            if half <= 0.0 {
                return vec![foot];
            }
            vec![
                [foot[0] - along[0] * half, foot[1] - along[1] * half],
                [foot[0] + along[0] * half, foot[1] + along[1] * half],
            ]
        }
        (Edge::Arc { centre: c1, .. }, Edge::Arc { centre: c2, .. }) => {
            let d = sub(c2, c1);
            let far = length(d);
            let (r1, r2) = (one.radius(), other.radius());
            if far <= 0.0 || far > r1 + r2 + slack || far < (r1 - r2).abs() - slack {
                return Vec::new();
            }
            let way = [d[0] / far, d[1] / far];
            let near = ((far * far + r1 * r1 - r2 * r2) / (2.0 * far)).clamp(-r1, r1);
            let foot = [c1[0] + way[0] * near, c1[1] + way[1] * near];
            let half = (r1 * r1 - near * near).max(0.0).sqrt();
            if half <= 0.0 {
                return vec![foot];
            }
            vec![
                [foot[0] + way[1] * half, foot[1] - way[0] * half],
                [foot[0] - way[1] * half, foot[1] + way[0] * half],
            ]
        }
    }
}

/// A closed curve: its corners, and how it goes from each to the next,
/// the last going back to the first.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    corners: Vec<[f64; 2]>,
    edges: Vec<Edge>,
}

/// Why corners and edges do not make an outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutlineError {
    /// There are fewer than three corners and no arc among the edges, no
    /// corner at all, or not one edge for each corner.
    TooFewPoints,
    /// The corner with this number, from zero, is not finite.
    Point(usize),
    /// The edge that leaves the corner with this number, from zero, is
    /// no arc: its centre is not finite, it has no radius, or its two
    /// ends are not the same distance from its centre.
    Arc(usize),
}

/// How far inside the outline of these pieces a point is, as
/// [`Outline::depth`] says it.
pub(crate) fn depth_in(pieces: impl Iterator<Item = Piece>, p: [f64; 2]) -> f64 {
    let (mut inside, mut off2) = (false, f64::INFINITY);
    for piece in pieces {
        inside ^= piece.crossed_from(p);
        off2 = off2.min(piece.off2(p));
    }
    if inside {
        off2.sqrt()
    } else {
        -off2.sqrt()
    }
}

impl Outline {
    /// The outline through these corners with straight edges, whatever
    /// the corners are.
    pub fn polygon(corners: Vec<[f64; 2]>) -> Outline {
        let edges = vec![Edge::Line; corners.len()];
        Outline { corners, edges }
    }

    /// The circle about a centre, counter-clockwise from the point of it
    /// farthest along the plane's first direction.
    pub fn circle(centre: [f64; 2], radius: f64) -> Outline {
        Outline {
            corners: vec![[centre[0] + radius, centre[1]]],
            edges: vec![Edge::Arc { centre, ccw: true }],
        }
    }

    /// The outline through these corners, the edge with each corner's
    /// number leaving it for the next.
    pub fn new(corners: Vec<[f64; 2]>, edges: Vec<Edge>) -> Result<Outline, OutlineError> {
        let n = corners.len();
        let round = edges.iter().any(|e| matches!(e, Edge::Arc { .. }));
        if n == 0 || edges.len() != n || (n < 3 && !round) {
            return Err(OutlineError::TooFewPoints);
        }
        if let Some(i) = corners
            .iter()
            .position(|p| !(p[0].is_finite() && p[1].is_finite()))
        {
            return Err(OutlineError::Point(i));
        }
        let outline = Outline { corners, edges };
        for (i, piece) in outline.pieces().enumerate() {
            let Edge::Arc { centre, .. } = piece.edge else {
                continue;
            };
            let (from, to) = (piece.radius(), length(sub(piece.to, centre)));
            let sound = centre[0].is_finite()
                && centre[1].is_finite()
                && from > 0.0
                && (from - to).abs() <= ARC_EPS * from.max(1.0);
            if !sound {
                return Err(OutlineError::Arc(i));
            }
        }
        Ok(outline)
    }

    /// The outline through these corners, the edge with each corner's
    /// number leaving it for the next, as they are: one edge for each
    /// corner and at least one corner, and nothing else asked of them.
    pub(crate) fn unchecked(corners: Vec<[f64; 2]>, edges: Vec<Edge>) -> Outline {
        debug_assert!(!corners.is_empty() && corners.len() == edges.len());
        Outline { corners, edges }
    }

    /// The corners, in the order the outline runs.
    pub fn corners(&self) -> &[[f64; 2]] {
        &self.corners
    }

    /// How the outline leaves each corner for the next, in the corners'
    /// order.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// The edge that leaves the corner with this number, with its ends.
    pub fn piece(&self, i: usize) -> Piece {
        Piece {
            from: self.corners[i],
            to: self.corners[(i + 1) % self.corners.len()],
            edge: self.edges[i],
        }
    }

    /// Every edge with its ends, in order.
    pub fn pieces(&self) -> impl Iterator<Item = Piece> + '_ {
        (0..self.corners.len()).map(|i| self.piece(i))
    }

    /// Whether any edge is an arc.
    pub fn has_arc(&self) -> bool {
        self.edges.iter().any(|e| matches!(e, Edge::Arc { .. }))
    }

    /// Twice the area the outline encloses, positive when it runs
    /// counter-clockwise.
    pub fn twice_area(&self) -> f64 {
        self.pieces().map(|piece| piece.twice_area()).sum()
    }

    /// The same outline run the other way round from the same first
    /// corner.
    pub fn reversed(&self) -> Outline {
        let n = self.corners.len();
        let mut corners = self.corners.clone();
        corners[1..].reverse();
        let edges = (0..n).map(|k| self.edges[n - 1 - k].turned()).collect();
        Outline { corners, edges }
    }

    /// Whether the outline, which runs counter-clockwise, never turns
    /// inward: no corner of it points into what it encloses and every
    /// arc of it bulges outward.
    pub fn is_convex(&self) -> bool {
        let n = self.corners.len();
        if !self.has_arc() {
            return (0..n).all(|i| {
                let (a, b, c) = (
                    self.corners[i],
                    self.corners[(i + 1) % n],
                    self.corners[(i + 2) % n],
                );
                cross(sub(b, a), sub(c, b)) >= 0.0
            });
        }
        (0..n).all(|i| {
            let (arrives, leaves) = (self.piece((i + n - 1) % n), self.piece(i));
            !matches!(leaves.edge, Edge::Arc { ccw: false, .. })
                && cross(arrives.arrives(), leaves.leaves()) >= -TURN_EPS
        })
    }

    /// How far a point is from the nearest point of the outline.
    pub fn off(&self, p: [f64; 2]) -> f64 {
        self.pieces()
            .map(|piece| piece.off2(p))
            .fold(f64::INFINITY, f64::min)
            .sqrt()
    }

    /// Whether the outline goes round a point, whichever way it runs.
    pub fn holds(&self, p: [f64; 2]) -> bool {
        self.pieces()
            .fold(false, |inside, piece| inside != piece.crossed_from(p))
    }

    /// How far inside the outline a point is: its distance to the
    /// nearest point of the outline, negative outside.
    pub fn depth(&self, p: [f64; 2]) -> f64 {
        depth_in(self.pieces(), p)
    }

    /// The low and high corners of the box round the outline.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for piece in self.pieces() {
            let (low, high) = piece.bounds();
            for k in 0..2 {
                lo[k] = lo[k].min(low[k]);
                hi[k] = hi[k].max(high[k]);
            }
        }
        (lo, hi)
    }

    /// How far apart two outlines are where they come nearest: nothing
    /// when they cross or touch.
    pub fn apart(&self, other: &Outline) -> f64 {
        let mut least = f64::INFINITY;
        for one in self.pieces() {
            for piece in other.pieces() {
                least = least.min(one.apart(&piece));
            }
        }
        least
    }

    /// The outline as corners joined by straight lines: its own corners,
    /// and along each arc as many points of it as keep every line within
    /// `within` of the arc. For showing an outline; nothing is measured
    /// from it.
    pub fn chords(&self, within: f64) -> Vec<[f64; 2]> {
        let mut out = Vec::new();
        for piece in self.pieces() {
            out.push(piece.from);
            let Edge::Arc { centre, ccw } = piece.edge else {
                continue;
            };
            let (r, sweep) = (piece.radius(), piece.sweep());
            // Half the angle a line may span and stay that near.
            let half = (1.0 - within / r).clamp(-1.0, 1.0).pacos();
            let least = if sweep >= TAU { 3.0 } else { 1.0 };
            let parts = if half > 0.0 {
                (sweep / (2.0 * half) - 1e-9).ceil().max(least)
            } else {
                least
            };
            let span = if ccw { sweep / parts } else { -sweep / parts };
            let d = sub(piece.from, centre);
            for k in 1..parts as usize {
                let (s, c) = (k as f64 * span).psin_cos();
                out.push([
                    centre[0] + d[0] * c - d[1] * s,
                    centre[1] + d[0] * s + d[1] * c,
                ]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn arc(centre: [f64; 2], ccw: bool) -> Edge {
        Edge::Arc { centre, ccw }
    }

    /// A slot 20 between the centres of its round ends, which are 5 in
    /// radius, about the origin.
    fn slot() -> Outline {
        Outline::new(
            vec![[-10.0, -5.0], [10.0, -5.0], [10.0, 5.0], [-10.0, 5.0]],
            vec![
                Edge::Line,
                arc([10.0, 0.0], true),
                Edge::Line,
                arc([-10.0, 0.0], true),
            ],
        )
        .expect("slot")
    }

    /// A half disc of radius 6 whose straight side is on the second
    /// direction, bulging along the first.
    fn d_shape() -> Outline {
        Outline::new(
            vec![[0.0, -6.0], [0.0, 6.0]],
            vec![arc([0.0, 0.0], true), Edge::Line],
        )
        .expect("d")
    }

    /// A 20 by 12 rectangle with corners rounded to a radius of 3.
    fn filleted() -> Outline {
        Outline::new(
            vec![
                [3.0, 0.0],
                [17.0, 0.0],
                [20.0, 3.0],
                [20.0, 9.0],
                [17.0, 12.0],
                [3.0, 12.0],
                [0.0, 9.0],
                [0.0, 3.0],
            ],
            vec![
                Edge::Line,
                arc([17.0, 3.0], true),
                Edge::Line,
                arc([17.0, 9.0], true),
                Edge::Line,
                arc([3.0, 9.0], true),
                Edge::Line,
                arc([3.0, 3.0], true),
            ],
        )
        .expect("filleted")
    }

    /// A square of 10 with a bite of radius 3 taken out of the middle
    /// of its right side.
    fn bitten() -> Outline {
        Outline::new(
            vec![
                [0.0, 0.0],
                [10.0, 0.0],
                [10.0, 2.0],
                [10.0, 8.0],
                [10.0, 10.0],
                [0.0, 10.0],
            ],
            vec![
                Edge::Line,
                Edge::Line,
                arc([10.0, 5.0], false),
                Edge::Line,
                Edge::Line,
                Edge::Line,
            ],
        )
        .expect("bitten")
    }

    #[test]
    fn an_arc_says_how_far_round_it_goes_and_what_it_passes() {
        let quarter = Piece {
            from: [5.0, 0.0],
            to: [0.0, 5.0],
            edge: arc([0.0, 0.0], true),
        };
        assert!((quarter.sweep() - PI / 2.0).abs() < 1e-12);
        assert!((quarter.length() - 2.5 * PI).abs() < 1e-12);
        assert!(quarter.passes([1.0, 1.0]) && quarter.passes([1.0, 0.0]));
        assert!(!quarter.passes([-1.0, 1.0]) && !quarter.passes([1.0, -0.01]));
        // The same ends the other way round are the other three
        // quarters.
        let rest = Piece {
            edge: arc([0.0, 0.0], false),
            ..quarter
        };
        assert!((rest.sweep() - 1.5 * PI).abs() < 1e-12);
        assert!(rest.passes([-1.0, -1.0]) && rest.passes([1.0, -0.01]));
        assert!(!rest.passes([1.0, 1.0]));
        assert_eq!(quarter.reversed().reversed(), quarter);
        assert!((quarter.reversed().sweep() - PI / 2.0).abs() < 1e-12);
        // From a point to itself, the whole circle.
        let whole = Piece {
            from: [5.0, 0.0],
            to: [5.0, 0.0],
            edge: arc([0.0, 0.0], true),
        };
        assert_eq!(whole.sweep(), TAU);
        assert!(whole.passes([-1.0, -1.0]));
        assert_eq!(whole.bounds(), ([-5.0, -5.0], [5.0, 5.0]));
        assert_eq!(quarter.bounds(), ([0.0, 0.0], [5.0, 5.0]));
        // Its headings are square to its spokes.
        assert_eq!(quarter.leaves(), [0.0, 1.0]);
        assert_eq!(quarter.arrives(), [-1.0, 0.0]);
    }

    #[test]
    fn a_point_is_measured_to_the_true_arc() {
        let circle = Outline::circle([2.0, -1.0], 5.0);
        assert!((circle.depth([2.0, -1.0]) - 5.0).abs() < 1e-12);
        assert!((circle.depth([5.0, 3.0])).abs() < 1e-12);
        assert!((circle.depth([2.0, 2.0]) - 2.0).abs() < 1e-12);
        assert!((circle.depth([10.0, -1.0]) + 3.0).abs() < 1e-12);
        assert!((circle.depth([8.0, 7.0]) + 5.0).abs() < 1e-12);
        assert!((circle.twice_area() - 2.0 * PI * 25.0).abs() < 1e-9);
        assert!(circle.is_convex());

        let slot = slot();
        assert!((slot.depth([0.0, 0.0]) - 5.0).abs() < 1e-12);
        assert!((slot.depth([12.0, 0.0]) - 3.0).abs() < 1e-12);
        assert!((slot.depth([16.0, 0.0]) + 1.0).abs() < 1e-12);
        // Off the round end, on the line through its centre.
        assert!((slot.depth([13.0, 4.0]) - 0.0).abs() < 1e-12);
        assert!((slot.depth([16.0, 8.0]) + 5.0).abs() < 1e-12);
        // Beside the straight side, and beyond where it ends.
        assert!((slot.depth([0.0, 7.0]) + 2.0).abs() < 1e-12);
        assert!((slot.depth([10.0, 4.0]) - 1.0).abs() < 1e-12);
        assert!((slot.twice_area() - 2.0 * (200.0 + PI * 25.0)).abs() < 1e-9);
        assert!(slot.is_convex());
        assert_eq!(slot.bounds(), ([-15.0, -5.0], [15.0, 5.0]));

        let d = d_shape();
        assert!((d.depth([3.0, 0.0]) - 3.0).abs() < 1e-12);
        assert!((d.depth([1.0, 0.0]) - 1.0).abs() < 1e-12);
        assert!((d.depth([-2.0, 0.0]) + 2.0).abs() < 1e-12);
        assert!((d.depth([8.0, 0.0]) + 2.0).abs() < 1e-12);
        // Past the end of the arc, the corner is nearest.
        assert!((d.depth([-3.0, 10.0]) + 5.0).abs() < 1e-12);
        assert!((d.twice_area() - PI * 36.0).abs() < 1e-9);
        assert!(d.is_convex());

        let f = filleted();
        assert!((f.depth([10.0, 6.0]) - 6.0).abs() < 1e-12);
        // Toward a rounded corner: to the arc, not to where the sides
        // would have met.
        let to_corner = 3.0 - 2.0 * 2.0_f64.sqrt();
        assert!((f.depth([1.0, 1.0]) - to_corner).abs() < 1e-12);
        assert!((f.depth([0.0, 0.0]) + (18.0_f64.sqrt() - 3.0)).abs() < 1e-12);
        assert!(f.is_convex());
        assert!((f.twice_area() - 2.0 * (240.0 - 36.0 + PI * 9.0)).abs() < 1e-9);

        let b = bitten();
        assert!(!b.is_convex());
        assert!((b.depth([8.0, 5.0]) + 1.0).abs() < 1e-12);
        assert!((b.depth([6.0, 5.0]) - 1.0).abs() < 1e-12);
        assert!((b.depth([12.0, 5.0]) + 13.0_f64.sqrt()).abs() < 1e-12);
        assert!((b.depth([9.5, 1.0]) - 0.5).abs() < 1e-12);
        assert!((b.twice_area() - 2.0 * (100.0 - PI * 4.5)).abs() < 1e-9);
    }

    #[test]
    fn an_outline_run_the_other_way_encloses_the_same_and_keeps_its_first_corner() {
        for outline in [slot(), d_shape(), filleted(), bitten()] {
            let back = outline.reversed();
            assert_eq!(back.corners()[0], outline.corners()[0]);
            assert!((back.twice_area() + outline.twice_area()).abs() < 1e-9);
            assert_eq!(back.reversed(), outline);
            let (lo, hi) = outline.bounds();
            for i in 0..=30 {
                for j in 0..=30 {
                    let p = [
                        lo[0] - 2.0 + (hi[0] - lo[0] + 4.0) * i as f64 / 30.0,
                        lo[1] - 2.0 + (hi[1] - lo[1] + 4.0) * j as f64 / 30.0,
                    ];
                    assert!((back.depth(p) - outline.depth(p)).abs() < 1e-12, "{p:?}");
                }
            }
        }
    }

    #[test]
    fn the_distance_to_an_outline_changes_by_no_more_than_the_way_gone() {
        let step = 0.31;
        for outline in [
            slot(),
            d_shape(),
            filleted(),
            bitten(),
            Outline::circle([1.0, 1.0], 4.0),
        ] {
            let (lo, hi) = outline.bounds();
            for i in 0..=60 {
                for j in 0..=60 {
                    // Points that stand level with corners and centres
                    // among them.
                    let p = [
                        lo[0] - 3.0 + (hi[0] - lo[0] + 6.0) * i as f64 / 60.0,
                        lo[1] - 3.0 + (hi[1] - lo[1] + 6.0) * j as f64 / 60.0,
                    ];
                    let here = outline.depth(p);
                    assert!((here.abs() - outline.off(p)).abs() < 1e-12);
                    for way in [[step, 0.0], [0.0, step], [-0.6 * step, 0.8 * step]] {
                        let there = outline.depth([p[0] + way[0], p[1] + way[1]]);
                        assert!((there - here).abs() <= step + 1e-9, "{p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn arcs_as_chords_enclose_what_the_outline_does() {
        for outline in [slot(), d_shape(), filleted(), bitten()] {
            let chords = outline.chords(1e-4);
            let polygon = Outline::polygon(chords.clone());
            assert!((polygon.twice_area() - outline.twice_area()).abs() < 0.05);
            for p in &chords {
                assert!(outline.off(*p) < 1e-9);
            }
            let (lo, hi) = outline.bounds();
            for i in 0..=40 {
                for j in 0..=40 {
                    let p = [
                        lo[0] - 1.0 + (hi[0] - lo[0] + 2.0) * i as f64 / 40.0,
                        lo[1] - 1.0 + (hi[1] - lo[1] + 2.0) * j as f64 / 40.0,
                    ];
                    assert!((polygon.depth(p) - outline.depth(p)).abs() < 2e-4, "{p:?}");
                }
            }
        }
        // A whole circle is never fewer than three lines.
        assert_eq!(Outline::circle([0.0, 0.0], 1.0).chords(100.0).len(), 3);
    }

    #[test]
    fn pieces_are_as_far_apart_as_their_nearest_points() {
        let line = |a, b| Piece::line(a, b);
        let round = |from, to, centre, ccw| Piece {
            from,
            to,
            edge: arc(centre, ccw),
        };
        let quarter = round([5.0, 0.0], [0.0, 5.0], [0.0, 0.0], true);
        // A line that crosses it, one that touches it, one beside it,
        // and one off its end.
        assert_eq!(quarter.apart(&line([0.0, 0.0], [6.0, 6.0])), 0.0);
        assert!(quarter.apart(&line([5.0, -3.0], [5.0, 3.0])) < 1e-12);
        let beside = line([8.0, 0.0], [0.0, 8.0]);
        assert!((quarter.apart(&beside) - (32.0_f64.sqrt() - 5.0)).abs() < 1e-12);
        assert!((beside.apart(&quarter) - (32.0_f64.sqrt() - 5.0)).abs() < 1e-12);
        assert!((quarter.apart(&line([-4.0, 0.0], [-4.0, 9.0])) - 4.0).abs() < 1e-12);
        // A chord within the circle, which the arc's far part is not
        // nearest: its ends are.
        let chord = line([1.0, 1.0], [2.0, 1.0]);
        assert!((quarter.apart(&chord) - (5.0 - 5.0_f64.sqrt())).abs() < 1e-12);
        // Arcs of circles apart, one within the other, and crossing.
        let far = round([12.0, 0.0], [9.0, 3.0], [12.0, 3.0], false);
        assert!((quarter.apart(&far) - (153.0_f64.sqrt() - 8.0)).abs() < 1e-9);
        let within = round([2.0, 0.0], [0.0, 2.0], [0.0, 0.0], true);
        assert!((quarter.apart(&within) - 3.0).abs() < 1e-12);
        let nested = round([4.0, 1.0], [1.0, 4.0], [1.0, 1.0], true);
        assert!((quarter.apart(&nested) - (5.0 - 3.0 - 2.0_f64.sqrt())).abs() < 1e-12);
        let crossing = round([5.0, 2.0], [2.0, 5.0], [5.0, 5.0], false);
        assert_eq!(quarter.apart(&crossing), 0.0);
        // The parts of two crossing circles that do not cross.
        let misses = round([8.0, 5.0], [5.0, 8.0], [5.0, 5.0], true);
        assert!((quarter.apart(&misses) - (89.0_f64.sqrt() - 5.0)).abs() < 1e-9);
    }

    #[test]
    fn what_is_no_outline_is_refused() {
        let square = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]];
        assert!(Outline::new(square.clone(), vec![Edge::Line; 4]).is_ok());
        assert_eq!(
            Outline::new(square.clone(), vec![Edge::Line; 3]),
            Err(OutlineError::TooFewPoints)
        );
        assert_eq!(
            Outline::new(square[..2].to_vec(), vec![Edge::Line; 2]),
            Err(OutlineError::TooFewPoints)
        );
        assert_eq!(
            Outline::new(vec![], vec![]),
            Err(OutlineError::TooFewPoints)
        );
        // Ends that are not the same distance from the centre.
        let mut edges = vec![Edge::Line; 4];
        edges[1] = arc([4.0, 1.0], true);
        assert_eq!(
            Outline::new(square.clone(), edges.clone()),
            Err(OutlineError::Arc(1))
        );
        edges[1] = arc([4.0, 1.5], true);
        assert!(Outline::new(square.clone(), edges.clone()).is_ok());
        edges[1] = arc([f64::NAN, 1.5], true);
        assert_eq!(
            Outline::new(square.clone(), edges),
            Err(OutlineError::Arc(1))
        );
        // A circle of no radius.
        assert_eq!(
            Outline::new(vec![[1.0, 1.0]], vec![arc([1.0, 1.0], true)]),
            Err(OutlineError::Arc(0))
        );
        assert_eq!(
            Outline::new(vec![[1.0, f64::INFINITY]], vec![arc([1.0, 1.0], true)]),
            Err(OutlineError::Point(0))
        );
    }
}
