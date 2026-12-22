//! Outlines whose edges may be arcs, and the paths a round tool's centre
//! takes beside them.
//!
//! An outline with no arc is handed to `outline`. One with an arc is
//! followed here the same way: the path beside a line is a line, the
//! path beside an arc is an arc about the same centre, and the path
//! round a corner that points at the tool is an arc about the corner.
//! Each arc is written as chords on the side of it away from the wall
//! before anything is cut, so what is cut and joined is straight pieces
//! and what is measured is the true outline.

use std::f64::consts::{PI, TAU};

use bedev_math::Portable;
use bedev_surface::{carriers_meet, Edge, Outline, Piece, ToolSide};

use crate::outline::{self, closed, stretches, LINK, SAME};
use crate::{OpsError, EPS};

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

/// The point `far` from a point along a unit direction.
fn out(p: [f64; 2], way: [f64; 2], far: f64) -> [f64; 2] {
    [p[0] + way[0] * far, p[1] + way[1] * far]
}

/// The unit direction square to a unit direction, on its left.
fn left(d: [f64; 2]) -> [f64; 2] {
    [-d[1], d[0]]
}

/// An arc of the path beside walls that run with the places a tool's
/// centre may be on their left, and the chords it is written as.
///
/// An arc that turns counter-clockwise has those places inside its
/// circle. Its chords join points of it, so they lie within it. An arc
/// that turns clockwise has them outside its circle. Its chords touch
/// it and lie beyond it, the first carrying on from where the arc starts
/// along the line that touches it there, and the last to where it ends.
/// A whole circle has nowhere to carry on from: a corner of its chords
/// stands out from where it starts. Either way each chord spans the same
/// angle, the corners between
/// chords lie on one circle about the arc's centre, and no chord is
/// farther from the arc than the tolerance.
///
/// The arc stands `by` off the wall it is beside: an arc of the wall
/// about the same centre, or the corner it goes round.
struct Bow {
    centre: [f64; 2],
    radius: f64,
    /// How far from the centre the wall is: the arc's radius less `by`.
    wall: f64,
    /// Where the arc starts and ends.
    from: [f64; 2],
    to: [f64; 2],
    /// The unit direction from the centre to where the arc starts.
    start: [f64; 2],
    /// The angle the arc turns through, positive counter-clockwise: no
    /// more than a whole turn either way.
    turn: f64,
    /// The angle one chord spans, of the same sign.
    span: f64,
    chords: usize,
}

impl Bow {
    /// The arc written as chords within `chord` of it.
    #[allow(clippy::too_many_arguments)]
    fn new(
        centre: [f64; 2],
        radius: f64,
        by: f64,
        (from, to): ([f64; 2], [f64; 2]),
        start: [f64; 2],
        turn: f64,
        chord: f64,
    ) -> Result<Bow, OpsError> {
        // Half the angle a chord may span and stay within the tolerance.
        let (half, least) = if turn > 0.0 {
            let half = (1.0 - chord / radius).max(-1.0).pacos();
            (half, if turn >= TAU { 3.0 } else { 1.0 })
        } else {
            ((radius / (radius + chord)).pacos(), 1.0)
        };
        // A tolerance too small to change the radius it is set against
        // is none.
        if half <= 0.0 {
            return Err(OpsError::Chord);
        }
        let chords = (turn.abs() / (2.0 * half) - SAME).ceil().max(least);
        Ok(Bow {
            centre,
            radius,
            wall: radius - by,
            from,
            to,
            start,
            turn,
            span: turn / chords,
            chords: chords as usize,
        })
    }

    /// Whether the arc is a whole circle.
    fn whole(&self) -> bool {
        self.turn.abs() >= TAU
    }

    /// The unit direction from the centre at an angle along the arc.
    fn spoke(&self, angle: f64) -> [f64; 2] {
        let (s, c) = angle.psin_cos();
        [
            self.start[0] * c - self.start[1] * s,
            self.start[0] * s + self.start[1] * c,
        ]
    }

    /// The corners of the chords, from where the arc starts to where it
    /// ends. Those of a whole circle are a closed path, and its start is
    /// not given twice.
    fn corners(&self) -> Vec<[f64; 2]> {
        let mut corners = Vec::with_capacity(self.chords + 2);
        if self.turn > 0.0 {
            corners.push(self.from);
            for k in 1..self.chords {
                let d = self.spoke(k as f64 * self.span);
                corners.push(out(self.centre, d, self.radius));
            }
        } else {
            let reach = self.radius / (0.5 * self.span).pcos();
            // Where the first corner stands, in chords along the arc.
            let first = if self.whole() {
                0.0
            } else {
                corners.push(self.from);
                0.5
            };
            for k in 0..self.chords {
                let d = self.spoke((k as f64 + first) * self.span);
                corners.push(out(self.centre, d, reach));
            }
        }
        if !self.whole() {
            corners.push(self.to);
        }
        corners
    }

    /// The chords, each as a straight piece.
    fn pieces(&self, raw: &mut Vec<outline::Piece>) {
        let corners = self.corners();
        let n = corners.len();
        let last = if self.whole() { n } else { n - 1 };
        for k in 0..last {
            let (a, b) = (corners[k], corners[(k + 1) % n]);
            if a != b {
                raw.push([a, b]);
            }
        }
    }

    /// Whether a point is between the arc and its chords, more than
    /// `SAME` short of the chords: where the tool's centre might be by
    /// the arc and may not be by the chords that stand for it. For an
    /// arc with the tool outside its circle, all the circle holds out to
    /// the wall is between it and the chords too. What is nearer the
    /// centre than the wall is beyond the wall, and none of it.
    fn covers(&self, p: [f64; 2]) -> bool {
        let w = sub(p, self.centre);
        if self.turn < 0.0 && length(w) < self.wall - SAME {
            return false;
        }
        let way = self.turn.signum();
        let mut angle = (way * cross(self.start, w)).patan2(dot(self.start, w));
        if angle < 0.0 && self.turn.abs() > PI {
            angle += TAU;
        }
        if !(0.0..=self.turn.abs()).contains(&angle) {
            return false;
        }
        let part = (angle / self.span.abs())
            .floor()
            .min(self.chords as f64 - 1.0);
        if self.turn > 0.0 {
            let middle = self.spoke((part + 0.5) * self.span);
            let chord = self.radius * (0.5 * self.span).pcos();
            length(w) <= self.radius + SAME && dot(w, middle) > chord + SAME
        } else if self.whole() {
            // The one chord over this part of the circle touches it
            // midway.
            dot(w, self.spoke((part + 0.5) * self.span)) < self.radius - SAME
        } else {
            [part, part + 1.0]
                .iter()
                .all(|k| dot(w, self.spoke(k * self.span)) < self.radius - SAME)
        }
    }
}

/// An outline's edges that have length, in order.
fn pieces(outline: &Outline) -> Vec<Piece> {
    outline
        .pieces()
        .filter(|piece| matches!(piece.edge, Edge::Arc { .. }) || piece.length() > SAME)
        .collect()
}

/// Whether an outline neither crosses nor touches itself: no two of its
/// edges meet, but for neighbours at the corner they share.
fn is_simple(outline: &Outline) -> bool {
    let all = pieces(outline);
    let n = all.len();
    if n > 1 && all.iter().any(|p| p.from == p.to) {
        return false;
    }
    for i in 0..n {
        for j in i + 1..n {
            let (one, other) = (&all[i], &all[j]);
            let mut shared = Vec::new();
            if j == i + 1 {
                shared.push(one.to);
            }
            if (j + 1) % n == i {
                shared.push(one.from);
            }
            if shared.is_empty() {
                if one.apart(other) <= SAME {
                    return false;
                }
                continue;
            }
            let elsewhere = |q: [f64; 2]| shared.iter().all(|&s| length(sub(q, s)) > LINK);
            let meets = carriers_meet(one, other, 0.0)
                .into_iter()
                .any(|q| one.holds(q) && other.holds(q) && elsewhere(q));
            // Neighbours that fold back on each other.
            let (a, b) = (one.arrives(), other.leaves());
            let folds = j == i + 1 && dot(a, b) < 0.0 && cross(a, b).abs() <= SAME;
            if meets || folds {
                return false;
            }
        }
    }
    true
}

/// The straight pieces the path `by` to the left of a wall is made from,
/// before any is found too near another part of the walls, each running
/// the way the wall does. With them, the arcs among them.
///
/// Beside a line the piece is a line. Beside an arc the pieces are the
/// chords of an arc about the same centre, `by` shorter in radius where
/// the centre is on the left and `by` longer where it is on the right;
/// an arc with no radius left has none. Round a corner at which the wall
/// turns to its right, which points at the tool, they are the chords of
/// an arc of radius `by` about the corner.
fn beside(
    wall: &[Piece],
    by: f64,
    chord: Option<f64>,
    raw: &mut Vec<outline::Piece>,
    bows: &mut Vec<Bow>,
) -> Result<(), OpsError> {
    let n = wall.len();
    let mut bow = |bow: Bow, raw: &mut Vec<outline::Piece>| {
        bow.pieces(raw);
        bows.push(bow);
    };
    for k in 0..n {
        let (before, piece) = (&wall[(k + n - 1) % n], &wall[k]);
        let (a, b) = (before.arrives(), piece.leaves());
        let turn = cross(a, b).patan2(dot(a, b));
        if turn < -SAME {
            let ends = (out(piece.from, left(a), by), out(piece.from, left(b), by));
            let chord = chord.ok_or(OpsError::Chord)?;
            bow(
                Bow::new(piece.from, by, by, ends, left(a), turn, chord)?,
                raw,
            );
        }
        match piece.edge {
            Edge::Line => {
                let (from, to) = (out(piece.from, left(b), by), out(piece.to, left(b), by));
                raw.push([from, to]);
            }
            Edge::Arc { centre, ccw } => {
                let r = piece.radius();
                let radius = if ccw { r - by } else { r + by };
                if radius <= SAME {
                    continue;
                }
                let spoke = |p: [f64; 2]| {
                    let d = sub(p, centre);
                    let len = length(d);
                    [d[0] / len, d[1] / len]
                };
                let start = spoke(piece.from);
                let from = out(centre, start, radius);
                let to = if piece.from == piece.to {
                    from
                } else {
                    out(centre, spoke(piece.to), radius)
                };
                let sweep = piece.sweep();
                let turn = if ccw { sweep } else { -sweep };
                let chord = chord.ok_or(OpsError::Chord)?;
                bow(
                    Bow::new(centre, radius, by, (from, to), start, turn, chord)?,
                    raw,
                );
            }
        }
    }
    Ok(())
}

/// The closed paths `by` to the left of walls, each of which runs with
/// the places a tool's centre may be on its left, where `within` says
/// whether a point is on that side of every wall.
///
/// The pieces beside the walls are cut where they cross each other, the
/// stretches whose middle is nearer a true wall than `by`, or between an
/// arc and its chords, are dropped, and the rest are joined end to end.
fn traced(
    walls: &[Outline],
    by: f64,
    chord: Option<f64>,
    within: impl Fn([f64; 2]) -> bool,
) -> Result<Vec<Vec<[f64; 2]>>, OpsError> {
    let (mut raw, mut bows) = (Vec::new(), Vec::new());
    for wall in walls {
        beside(&pieces(wall), by, chord, &mut raw, &mut bows)?;
    }
    let allowed = |p: [f64; 2]| {
        within(p)
            && walls.iter().all(|wall| wall.off(p) >= by - SAME)
            && !bows.iter().any(|bow| bow.covers(p))
    };
    Ok(closed(&stretches(&raw, allowed), true))
}

/// An outline running counter-clockwise, once it has been found to
/// neither cross nor touch itself.
fn wall(outline: &Outline) -> Result<Outline, OpsError> {
    let outline = if outline.twice_area() < 0.0 {
        outline.reversed()
    } else {
        outline.clone()
    };
    if is_simple(&outline) {
        Ok(outline)
    } else {
        Err(OpsError::Crosses)
    }
}

/// The closed paths the centre of a round tool of radius `by` may take
/// with its side on an outline, on one side of it, as `outline::offset`
/// gives them for an outline with straight edges.
///
/// Beside an arc of the outline the true path is an arc about the same
/// centre, and round a corner that points at the tool it is an arc about
/// the corner. Each is written as chords on the side of it away from the
/// wall and no farther from it than `chord`, the corners between them on
/// a circle about the arc's centre. So the tool's centre is never nearer
/// the outline than `by` and never farther than `by + chord`. An arc of
/// the outline set in by its whole radius or more leaves no path beside
/// it. An outline with an arc needs a `chord`.
pub(crate) fn offset(
    outline: &Outline,
    by: f64,
    side: ToolSide,
    chord: Option<f64>,
) -> Result<Vec<Vec<[f64; 2]>>, OpsError> {
    if !outline.has_arc() {
        return outline::offset(outline.corners(), by, side, chord);
    }
    let round = wall(outline)?;
    match side {
        ToolSide::Inside => traced(std::slice::from_ref(&round), by, chord, |p| round.holds(p)),
        ToolSide::Outside => {
            // Run clockwise, the outline has what is outside it on its
            // left. Each path is then turned to run the way the outline
            // does.
            let mut paths = traced(&[round.reversed()], by, chord, |p| !round.holds(p))?;
            for path in &mut paths {
                path.reverse();
            }
            Ok(paths)
        }
    }
}

/// The closed paths the centre of a round tool of radius `by` may take
/// inside an outline with islands in it, as `outline::offset_within`
/// gives them for straight edges, with arcs followed as `offset` follows
/// them. An arc of the outline or of an island needs a `chord`.
pub(crate) fn offset_within(
    outline: &Outline,
    islands: &[Outline],
    by: f64,
    chord: Option<f64>,
) -> Result<Vec<Vec<[f64; 2]>>, OpsError> {
    if !outline.has_arc() && !islands.iter().any(Outline::has_arc) {
        let islands: Vec<Vec<[f64; 2]>> = islands.iter().map(|i| i.corners().to_vec()).collect();
        return outline::offset_within(outline.corners(), &islands, by, chord);
    }
    // Each wall running with the region on its left: the outline
    // counter-clockwise and an island clockwise.
    let mut walls = vec![wall(outline)?];
    for island in islands {
        walls.push(wall(island)?.reversed());
    }
    let within = |p: [f64; 2]| walls[0].holds(p) && !walls[1..].iter().any(|i| i.holds(p));
    traced(&walls, by, chord, within)
}

/// How far inside a region a point is: its distance to the nearest point
/// of the outline or of an island, negative outside the outline and
/// inside an island.
pub(crate) fn depth_within(outline: &Outline, islands: &[Outline], p: [f64; 2]) -> f64 {
    islands.iter().fold(outline.depth(p), |depth, island| {
        depth.min(-island.depth(p))
    })
}

/// Whether the straight way between two points, neither of them nearer
/// than `by` to any of these outlines, comes nowhere nearer than `by` to
/// one and meets none.
pub(crate) fn clear_between(walls: &[&Outline], a: [f64; 2], b: [f64; 2], by: f64) -> bool {
    let way = Piece::line(a, b);
    walls.iter().all(|wall| {
        wall.pieces().all(|piece| {
            let near = piece.apart(&way);
            near > 0.0 && near >= by - EPS
        })
    })
}

/// The stretches of the first direction an outline covers within a band
/// of the second, each low then high, in order and apart from each
/// other, as `outline::spans_in_band` gives them for straight edges.
pub(crate) fn spans_in_band(outline: &Outline, low: f64, high: f64) -> Vec<(f64, f64)> {
    if !outline.has_arc() {
        return outline::spans_in_band(outline.corners(), low, high);
    }
    let mut spans = Vec::new();
    // Where the outline crosses the band's low side and its high side.
    let (mut at_low, mut at_high) = (Vec::new(), Vec::new());
    for piece in outline.pieces() {
        let Edge::Arc { centre, .. } = piece.edge else {
            let corners = [piece.from, piece.to];
            let (within, low_at, high_at) = outline::edge_in_band(&corners, low, high);
            spans.extend(within);
            at_low.extend(low_at);
            at_high.extend(high_at);
            continue;
        };
        let r = piece.radius();
        // How far the circle reaches either side of its centre at a
        // height.
        let half = |v: f64| (r * r - (v - centre[1]) * (v - centre[1])).max(0.0).sqrt();
        for (a, b, right) in piece.rising_and_falling() {
            let on = |v: f64| {
                if right {
                    centre[0] + half(v)
                } else {
                    centre[0] - half(v)
                }
            };
            if (a[1] >= low) != (b[1] >= low) {
                at_low.push(on(low));
            } else if a[1] < low {
                continue;
            }
            if (a[1] <= high) != (b[1] <= high) {
                at_high.push(on(high));
            } else if a[1] > high {
                continue;
            }
            // The part of it within the band reaches farthest from the
            // centre's line where it is nearest the centre's height.
            let (v0, v1) = (a[1].min(b[1]).max(low), a[1].max(b[1]).min(high));
            let (near, far) = (
                half(v0).min(half(v1)),
                half(centre[1].clamp(v0, v1.max(v0))),
            );
            spans.push(if right {
                (centre[0] + near, centre[0] + far)
            } else {
                (centre[0] - far, centre[0] - near)
            });
        }
    }
    outline::spans_apart(spans, at_low, at_high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::{bounds, grid, twice_area};

    fn arc(centre: [f64; 2], ccw: bool) -> Edge {
        Edge::Arc { centre, ccw }
    }

    fn made(corners: Vec<[f64; 2]>, edges: Vec<Edge>) -> Outline {
        Outline::new(corners, edges).expect("outline")
    }

    /// A slot 20 between the centres of its round ends, 5 in radius.
    fn slot() -> Outline {
        made(
            vec![[-10.0, -5.0], [10.0, -5.0], [10.0, 5.0], [-10.0, 5.0]],
            vec![
                Edge::Line,
                arc([10.0, 0.0], true),
                Edge::Line,
                arc([-10.0, 0.0], true),
            ],
        )
    }

    /// A half disc of radius 8 with its straight side on the second
    /// direction.
    fn d_shape() -> Outline {
        made(
            vec![[0.0, -8.0], [0.0, 8.0]],
            vec![arc([0.0, 0.0], true), Edge::Line],
        )
    }

    /// A 24 by 16 rectangle with corners rounded to a radius of `r`.
    fn filleted(r: f64) -> Outline {
        let (w, h) = (24.0, 16.0);
        made(
            vec![
                [r, 0.0],
                [w - r, 0.0],
                [w, r],
                [w, h - r],
                [w - r, h],
                [r, h],
                [0.0, h - r],
                [0.0, r],
            ],
            vec![
                Edge::Line,
                arc([w - r, r], true),
                Edge::Line,
                arc([w - r, h - r], true),
                Edge::Line,
                arc([r, h - r], true),
                Edge::Line,
                arc([r, r], true),
            ],
        )
    }

    /// A circle of radius 8 about the origin with a neck 6 wide and 10
    /// long leaving it along the first direction.
    fn keyhole() -> Outline {
        let x = 55.0_f64.sqrt();
        made(
            vec![[x, 3.0], [x, -3.0], [18.0, -3.0], [18.0, 3.0]],
            vec![arc([0.0, 0.0], true), Edge::Line, Edge::Line, Edge::Line],
        )
    }

    /// A square of 20 with a bite of radius 5 out of the middle of one
    /// side.
    fn bitten() -> Outline {
        made(
            vec![
                [0.0, 0.0],
                [20.0, 0.0],
                [20.0, 5.0],
                [20.0, 15.0],
                [20.0, 20.0],
                [0.0, 20.0],
            ],
            vec![
                Edge::Line,
                Edge::Line,
                arc([20.0, 10.0], false),
                Edge::Line,
                Edge::Line,
                Edge::Line,
            ],
        )
    }

    /// A ring between radii 8 and 20 about the origin, cut by two lines
    /// 20 degrees either side of y+: its arcs meet its lines at corners,
    /// and their centre is beyond the far side of each from the other.
    fn sector() -> Outline {
        let (s, c) = (20.0_f64.to_radians().psin(), 20.0_f64.to_radians().pcos());
        made(
            vec![
                [-20.0 * s, 20.0 * c],
                [-8.0 * s, 8.0 * c],
                [8.0 * s, 8.0 * c],
                [20.0 * s, 20.0 * c],
            ],
            vec![
                Edge::Line,
                arc([0.0, 0.0], false),
                Edge::Line,
                arc([0.0, 0.0], true),
            ],
        )
    }

    /// A square of 10 whose top bulges out on an arc about a centre 20
    /// under its bottom, meeting its sides at corners.
    fn domed() -> Outline {
        made(
            vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
            vec![Edge::Line, Edge::Line, arc([5.0, -10.0], true), Edge::Line],
        )
    }

    fn shapes() -> Vec<Outline> {
        vec![
            Outline::circle([1.0, -2.0], 9.0),
            slot(),
            d_shape(),
            sector(),
            domed(),
            filleted(2.0),
            filleted(5.0),
            keyhole(),
            bitten(),
        ]
    }

    /// Whether an outline of straight lines goes round a point.
    fn holds(path: &[[f64; 2]], p: [f64; 2]) -> bool {
        Outline::polygon(path.to_vec()).holds(p)
    }

    /// The paths `by` inside an outline and outside its islands, once
    /// each has been found to stay between `by` and `by + chord` off
    /// every true wall all along and, together with the others, to bound
    /// exactly the places a tool's centre may be, on its left.
    fn paths_within(
        outline: &Outline,
        islands: &[Outline],
        by: f64,
        chord: f64,
    ) -> Vec<Vec<[f64; 2]>> {
        let paths = offset_within(outline, islands, by, Some(chord)).expect("paths");
        for path in &paths {
            let n = path.len();
            for i in 0..n {
                let (a, b) = (path[i], path[(i + 1) % n]);
                assert!(length(sub(b, a)) > 1e-9, "no point repeats");
                for k in 0..=16 {
                    let t = k as f64 / 16.0;
                    let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let off = depth_within(outline, islands, p);
                    assert!(off >= by - 1e-9 && off <= by + chord + 1e-9, "{p:?}: {off}");
                }
            }
        }
        let may = |p: [f64; 2]| {
            let round = |ccw: bool| {
                paths
                    .iter()
                    .filter(|path| (twice_area(path) > 0.0) == ccw && holds(path, p))
                    .count()
            };
            round(true) == round(false) + 1
        };
        let (lo, hi) = outline.bounds();
        for p in grid(lo, hi, 0.23) {
            let off = depth_within(outline, islands, p);
            if off >= by + chord + 1e-6 {
                assert!(may(p), "{p:?} is {off} off and left out");
            } else if off <= by - 1e-6 {
                assert!(!may(p), "{p:?} is {off} off and let in");
            }
        }
        paths
    }

    /// The paths `by` outside an outline, held to the same.
    fn paths_outside(outline: &Outline, by: f64, chord: f64) -> Vec<Vec<[f64; 2]>> {
        let paths = offset(outline, by, ToolSide::Outside, Some(chord)).expect("paths");
        for path in &paths {
            let n = path.len();
            for i in 0..n {
                let (a, b) = (path[i], path[(i + 1) % n]);
                for k in 0..=16 {
                    let t = k as f64 / 16.0;
                    let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let off = -outline.depth(p);
                    assert!(off >= by - 1e-9 && off <= by + chord + 1e-9, "{p:?}: {off}");
                }
            }
        }
        let widest = paths
            .iter()
            .map(|p| twice_area(p).abs())
            .fold(0.0, f64::max);
        let may = |p: [f64; 2]| {
            paths
                .iter()
                .any(|path| holds(path, p) != (twice_area(path).abs() == widest))
        };
        let (lo, hi) = outline.bounds();
        let reach = 2.0 * by + chord;
        for p in grid(
            [lo[0] - reach, lo[1] - reach],
            [hi[0] + reach, hi[1] + reach],
            0.23,
        ) {
            let off = -outline.depth(p);
            if off >= by + chord + 1e-6 {
                assert!(may(p), "{p:?} is {off} off and left out");
            } else if off <= by - 1e-6 {
                assert!(!may(p), "{p:?} is {off} off and let in");
            }
        }
        paths
    }

    #[test]
    fn paths_beside_arcs_keep_their_distance_from_the_true_outline_all_along() {
        for outline in shapes() {
            for (by, chord) in [
                (0.5, 0.001),
                (1.0, 0.01),
                (2.0, 0.05),
                (2.5, 0.01),
                (3.5, 0.01),
                (6.0, 0.01),
                (3.0, 100.0),
            ] {
                paths_within(&outline, &[], by, chord);
                let outside = paths_outside(&outline, by, chord);
                assert!(!outside.is_empty(), "there is always room outside");
            }
        }
    }

    #[test]
    fn paths_keep_their_distance_from_round_islands_and_islands_in_round_outlines() {
        let field = Outline::polygon(vec![[0.0, 0.0], [48.0, 0.0], [48.0, 36.0], [0.0, 36.0]]);
        let post = Outline::circle([20.0, 18.0], 6.0);
        let small = Outline::circle([38.0, 8.0], 2.0);
        let block = Outline::polygon(vec![[30.0, 22.0], [40.0, 22.0], [40.0, 30.0], [30.0, 30.0]]);
        let bore = Outline::circle([24.0, 18.0], 22.0);
        let moved = |outline: &Outline, by: [f64; 2]| {
            let corners = outline
                .corners()
                .iter()
                .map(|c| [c[0] + by[0], c[1] + by[1]]);
            let edges = outline.edges().iter().map(|edge| match *edge {
                Edge::Line => Edge::Line,
                Edge::Arc { centre, ccw } => Edge::Arc {
                    centre: [centre[0] + by[0], centre[1] + by[1]],
                    ccw,
                },
            });
            made(corners.collect(), edges.collect())
        };
        for (outline, islands) in [
            (field.clone(), vec![post.clone()]),
            (
                field.clone(),
                vec![post.clone(), small.clone(), block.clone()],
            ),
            (field.clone(), vec![moved(&slot(), [24.0, 18.0])]),
            (bore.clone(), vec![post.clone()]),
            (bore.clone(), vec![block.clone(), small.clone()]),
            (
                moved(&filleted(5.0), [0.0, 0.0]),
                vec![Outline::circle([12.0, 8.0], 3.0)],
            ),
        ] {
            for (by, chord) in [
                (0.5, 0.001),
                (1.0, 0.01),
                (2.0, 0.05),
                (3.0, 0.01),
                (4.5, 0.01),
                (7.5, 0.01),
                (3.0, 100.0),
            ] {
                paths_within(&outline, &islands, by, chord);
            }
        }
    }

    #[test]
    fn the_path_beside_a_circle_is_a_circle_about_the_same_centre() {
        let circle = Outline::circle([1.0, -2.0], 9.0);
        // Inside it, corners on the circle a radius in.
        let inside = paths_within(&circle, &[], 3.0, 0.01);
        assert_eq!(inside.len(), 1);
        for p in &inside[0] {
            assert!((length(sub(*p, [1.0, -2.0])) - 6.0).abs() < 1e-12);
        }
        assert!(twice_area(&inside[0]) > 0.0);
        // Outside it, corners on one circle, beyond the true one by no
        // more than the tolerance, and each chord touching the true one.
        let outside = paths_outside(&circle, 3.0, 0.01);
        assert_eq!(outside.len(), 1);
        let reach = length(sub(outside[0][0], [1.0, -2.0]));
        assert!(reach > 12.0 && reach <= 12.01 + 1e-12);
        for p in &outside[0] {
            assert!((length(sub(*p, [1.0, -2.0])) - reach).abs() < 1e-12);
        }
        assert!(twice_area(&outside[0]) > 0.0, "the way the outline runs");
        // Set in by its radius or more, nothing.
        assert_eq!(offset_within(&circle, &[], 9.0, Some(0.01)), Ok(vec![]));
        assert_eq!(offset_within(&circle, &[], 11.0, Some(0.01)), Ok(vec![]));
        // A tolerance wide enough makes a triangle of it.
        assert_eq!(paths_within(&circle, &[], 3.0, 100.0)[0].len(), 3);
    }

    #[test]
    fn an_arc_set_in_past_its_radius_leaves_the_corner_its_neighbours_make() {
        // Fillets of 2 and a tool of 3: the path is a plain rectangle.
        let sharp = paths_within(&filleted(2.0), &[], 3.0, 0.01);
        assert_eq!(sharp.len(), 1);
        let want = [[3.0, 3.0], [21.0, 3.0], [21.0, 13.0], [3.0, 13.0]];
        let from = outline::from_nearest(sharp[0].clone(), [0.0, 0.0]);
        assert_eq!(from.len(), 4);
        for (p, q) in from.iter().zip(&want) {
            assert!(length(sub(*p, *q)) < 1e-9, "{from:?}");
        }
        // Fillets of 5 and a tool of 3: each corner is an arc of 2.
        let round = paths_within(&filleted(5.0), &[], 3.0, 0.01);
        assert_eq!(round.len(), 1);
        assert!(round[0].len() > 8);
        // A slot as wide as the tool has no path in it, and a narrower
        // tool has one.
        assert_eq!(offset_within(&slot(), &[], 5.0, Some(0.01)), Ok(vec![]));
        assert_eq!(paths_within(&slot(), &[], 4.0, 0.01).len(), 1);
    }

    #[test]
    fn a_tool_too_wide_for_a_keyholes_neck_stays_in_its_circle() {
        // The neck is 6 wide.
        let both = paths_within(&keyhole(), &[], 2.0, 0.01);
        assert_eq!(both.len(), 1);
        let (_, hi) = bounds(&both[0]);
        assert!((hi[0] - 16.0).abs() < 1e-9);
        let round = paths_within(&keyhole(), &[], 3.5, 0.01);
        assert_eq!(round.len(), 1);
        // Its circle a radius in, and as far into the mouth as the two
        // corners there let it, within the tolerance.
        let (lo, hi) = bounds(&round[0]);
        assert!((lo[0] + 4.5).abs() < 1e-9, "{lo:?}");
        let mouth = 55.0_f64.sqrt() - (3.5_f64 * 3.5 - 9.0).sqrt();
        assert!(hi[0] <= mouth + 1e-9 && hi[0] > mouth - 0.01, "{hi:?}");
    }

    #[test]
    fn a_path_beside_an_arc_needs_a_chord_tolerance() {
        for outline in shapes() {
            for side in [ToolSide::Inside, ToolSide::Outside] {
                assert_eq!(offset(&outline, 1.0, side, None), Err(OpsError::Chord));
            }
            assert_eq!(
                offset_within(&outline, &[], 1.0, Some(1e-300)),
                Err(OpsError::Chord)
            );
        }
        let field = Outline::polygon(vec![[0.0, 0.0], [48.0, 0.0], [48.0, 36.0], [0.0, 36.0]]);
        assert!(offset_within(&field, &[], 1.0, None).is_ok());
    }

    #[test]
    fn an_outline_with_no_arc_is_planned_as_its_corners_are() {
        let l = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [8.0, 8.0],
            [8.0, 20.0],
            [0.0, 20.0],
        ];
        let post = vec![[2.0, 2.0], [5.0, 2.0], [5.0, 5.0], [2.0, 5.0]];
        let (outline, island) = (Outline::polygon(l.clone()), Outline::polygon(post.clone()));
        for side in [ToolSide::Inside, ToolSide::Outside] {
            assert_eq!(
                offset(&outline, 2.0, side, Some(0.01)),
                outline::offset(&l, 2.0, side, Some(0.01))
            );
        }
        assert_eq!(
            offset_within(&outline, std::slice::from_ref(&island), 1.0, Some(0.01)),
            outline::offset_within(&l, std::slice::from_ref(&post), 1.0, Some(0.01))
        );
        assert_eq!(
            spans_in_band(&outline, 10.0, 14.0),
            outline::spans_in_band(&l, 10.0, 14.0)
        );
        for p in grid([-3.0, -3.0], [23.0, 23.0], 0.7) {
            assert_eq!(
                depth_within(&outline, std::slice::from_ref(&island), p),
                outline::depth_within(&l, std::slice::from_ref(&post), p)
            );
        }
    }

    #[test]
    fn an_outline_with_arcs_that_meets_itself_is_refused() {
        // A circle with a line across it.
        let crossed = made(
            vec![[5.0, 0.0], [-5.0, 0.0], [8.0, 1.0]],
            vec![arc([0.0, 0.0], true), Edge::Line, Edge::Line],
        );
        assert_eq!(
            offset(&crossed, 1.0, ToolSide::Inside, Some(0.01)),
            Err(OpsError::Crosses)
        );
        for outline in shapes() {
            assert!(is_simple(&outline));
        }
    }

    #[test]
    fn a_band_across_arcs_meets_the_true_outline() {
        let circle = Outline::circle([0.0, 0.0], 5.0);
        let close = |found: Vec<(f64, f64)>, want: &[(f64, f64)]| {
            assert_eq!(found.len(), want.len(), "{found:?}");
            for (a, b) in found.iter().zip(want) {
                assert!(
                    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9,
                    "{found:?}"
                );
            }
        };
        // Across the middle, the whole width. Off the middle, as wide as
        // the band's nearer side.
        close(spans_in_band(&circle, -1.0, 1.0), &[(-5.0, 5.0)]);
        close(spans_in_band(&circle, 3.0, 4.0), &[(-4.0, 4.0)]);
        close(spans_in_band(&circle, -4.5, -3.0), &[(-4.0, 4.0)]);
        close(spans_in_band(&circle, 4.0, 9.0), &[(-3.0, 3.0)]);
        close(spans_in_band(&circle, 6.0, 9.0), &[]);
        // A slot, across its round ends.
        close(spans_in_band(&slot(), 3.0, 4.0), &[(-14.0, 14.0)]);
        close(spans_in_band(&slot(), -2.0, 2.0), &[(-15.0, 15.0)]);
        // A bite out of a side: the band across it stops at the arc.
        close(
            spans_in_band(&bitten(), 9.0, 11.0),
            &[(0.0, 20.0 - 24.0_f64.sqrt())],
        );
        close(spans_in_band(&bitten(), 1.0, 2.0), &[(0.0, 20.0)]);
        // A band that reaches both a bite and the side beside it holds
        // the whole width.
        close(spans_in_band(&bitten(), 4.0, 6.0), &[(0.0, 20.0)]);
        // An island: where the band meets it.
        let post = Outline::circle([10.0, 10.0], 3.0);
        close(spans_in_band(&post, 9.0, 12.0), &[(7.0, 13.0)]);
        close(
            spans_in_band(&post, 12.0, 14.0),
            &[(10.0 - 5.0_f64.sqrt(), 10.0 + 5.0_f64.sqrt())],
        );
    }

    #[test]
    fn the_straight_way_is_clear_when_it_keeps_its_distance_from_the_true_walls() {
        let circle = Outline::circle([0.0, 0.0], 10.0);
        let post = Outline::circle([0.0, 0.0], 3.0);
        let walls = [&circle, &post];
        // A chord of the ring that passes 5 from the centre.
        assert!(clear_between(&walls, [-5.0, -5.0], [5.0, -5.0], 2.0));
        assert!(!clear_between(&walls, [-5.0, -5.0], [5.0, -5.0], 2.1));
        // Across the post.
        assert!(!clear_between(&walls, [-5.0, 0.0], [5.0, 0.0], 1.0));
        // Out through the outline.
        assert!(!clear_between(&walls, [5.0, -5.0], [12.0, -5.0], 1.0));
        assert!(clear_between(&[&circle], [-5.0, 0.0], [5.0, 0.0], 5.0));
        assert!(!clear_between(&[&circle], [-5.0, 0.0], [5.5, 0.0], 5.0));
    }
}
