//! Outlines as points in a flat region's two directions, running
//! counter-clockwise, and the paths a round tool's centre takes beside
//! them.

use bedev_math::Portable;
use bedev_surface::ToolSide;

use crate::OpsError;

/// Points closer than this are one point.
pub(crate) const SAME: f64 = 1e-9;

/// Ends of pieces of a path nearer than this are joined into one corner.
pub(crate) const LINK: f64 = 1e-7;

/// The part of an outline on the side of a line where `p . n >= d`.
pub(crate) fn keep(outline: &[[f64; 2]], n: [f64; 2], d: f64) -> Vec<[f64; 2]> {
    let side = |p: [f64; 2]| p[0] * n[0] + p[1] * n[1] - d;
    let mut out = Vec::with_capacity(outline.len() + 1);
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let (sa, sb) = (side(a), side(b));
        if sa >= 0.0 {
            out.push(a);
        }
        if (sa >= 0.0) != (sb >= 0.0) {
            let t = sa / (sa - sb);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

/// An outline without the points that repeat their neighbour.
pub(crate) fn tidy(mut outline: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let near =
        |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() <= SAME && (a[1] - b[1]).abs() <= SAME;
    outline.dedup_by(|b, a| near(*a, *b));
    while outline.len() > 1 && near(outline[0], outline[outline.len() - 1]) {
        outline.pop();
    }
    outline
}

/// Each edge of an outline as a point on it and the unit direction square
/// to it that points inward. Edges of no length are left out.
fn edges(outline: &[[f64; 2]]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    (0..outline.len()).filter_map(move |i| {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        (len > SAME).then(|| (a, [-dy / len, dx / len]))
    })
}

/// The outline every point of which is `by` inside the given one, which
/// never turns inward. Empty when nothing is that far inside.
pub(crate) fn inset(outline: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    let mut inner = outline.to_vec();
    for (a, n) in edges(outline) {
        inner = keep(&inner, n, a[0] * n[0] + a[1] * n[1] + by);
        if inner.is_empty() {
            break;
        }
    }
    tidy(inner)
}

/// The same closed outline, begun from its corner nearest to `to`.
pub(crate) fn from_nearest(mut outline: Vec<[f64; 2]>, to: [f64; 2]) -> Vec<[f64; 2]> {
    let near = |p: &[f64; 2]| (p[0] - to[0]).powi(2) + (p[1] - to[1]).powi(2);
    let mut first = 0;
    for i in 1..outline.len() {
        if near(&outline[i]) < near(&outline[first]) {
            first = i;
        }
    }
    outline.rotate_left(first);
    outline
}

/// The closed path the centre of a round tool of radius `by` takes with
/// its side on the outside of an outline that never turns inward,
/// counter-clockwise.
///
/// It begins `by` off the outline's first point, square to the edge that
/// leaves it, and runs `by` off each edge. Round a corner the true path is
/// an arc of radius `by` about the corner. It is written as straight
/// chords that touch that arc and lie outside it, so the centre is never
/// nearer the corner than `by`, and never farther than `by + chord`. The
/// first and last chords of a corner carry on the lines of the edges
/// either side.
pub(crate) fn outset(outline: &[[f64; 2]], by: f64, chord: f64) -> Vec<[f64; 2]> {
    let pts = tidy(outline.to_vec());
    let n = pts.len();
    // The unit direction square to the edge leaving a point, outward.
    let out = |i: usize| {
        let (a, b) = (pts[i % n], pts[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        [dy / len, -dx / len]
    };
    // Half the angle a chord may span and stay within the tolerance.
    let half = (by / (by + chord)).pacos();
    let first = out(0);
    let mut path = vec![[pts[0][0] + first[0] * by, pts[0][1] + first[1] * by]];
    for k in 1..=n {
        let (corner, a, b) = (pts[k % n], out(k - 1), out(k));
        let turn = (a[0] * b[1] - a[1] * b[0]).patan2(a[0] * b[0] + a[1] * b[1]);
        if turn <= SAME {
            continue;
        }
        let chords = (turn / (2.0 * half) - SAME).ceil().max(1.0);
        let span = turn / chords;
        let reach = by / (0.5 * span).pcos();
        for j in 0..chords as usize {
            let (s, c) = ((j as f64 + 0.5) * span).psin_cos();
            let d = [a[0] * c - a[1] * s, a[0] * s + a[1] * c];
            path.push([corner[0] + d[0] * reach, corner[1] + d[1] * reach]);
        }
    }
    path
}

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

/// Twice the area an outline goes round, positive counter-clockwise.
pub(crate) fn twice_area(outline: &[[f64; 2]]) -> f64 {
    let n = outline.len();
    (0..n)
        .map(|i| cross(outline[i], outline[(i + 1) % n]))
        .sum()
}

/// Whether an outline never turns inward.
fn never_turns_inward(outline: &[[f64; 2]]) -> bool {
    let n = outline.len();
    (0..n).all(|i| {
        let (a, b, c) = (outline[i], outline[(i + 1) % n], outline[(i + 2) % n]);
        cross(sub(b, a), sub(c, b)) >= 0.0
    })
}

/// How far a point is from the nearest point of the straight line
/// between two others.
pub(crate) fn off_edge(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (e, w) = (sub(b, a), sub(p, a));
    let len2 = dot(e, e);
    let along = if len2 > 0.0 {
        (dot(w, e) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length([w[0] - e[0] * along, w[1] - e[1] * along])
}

/// Whether an outline of points that do not repeat neither crosses nor
/// touches itself: no two edges meet, but for neighbours at the one
/// corner they share.
fn is_simple(pts: &[[f64; 2]]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let (a, b, c) = (pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        let (u, v) = (sub(b, a), sub(c, b));
        // Neighbours that fold back on each other.
        if dot(u, v) < 0.0 && cross(u, v).abs() <= SAME * length(u) * length(v) {
            return false;
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (pts[j], pts[(j + 1) % n]);
            let w = sub(d, c);
            let crosses = (cross(u, sub(c, a)) > 0.0) != (cross(u, sub(d, a)) > 0.0)
                && (cross(w, sub(a, c)) > 0.0) != (cross(w, sub(b, c)) > 0.0);
            let apart = off_edge(a, c, d)
                .min(off_edge(b, c, d))
                .min(off_edge(c, a, b))
                .min(off_edge(d, a, b));
            if crosses || apart <= SAME {
                return false;
            }
        }
    }
    true
}

/// A corner of an outline that points at the tool, and the chords the
/// tool's centre goes round it on.
///
/// The true path round the corner is an arc of radius `by` about it,
/// from the direction square to the edge that arrives to the direction
/// square to the edge that leaves. The chords touch that arc and lie
/// beyond it, and each spans the same angle.
struct Round {
    at: [f64; 2],
    by: f64,
    /// The unit direction from the corner to where the arc begins.
    from: [f64; 2],
    /// The angle the arc turns through, positive counter-clockwise.
    turn: f64,
    /// The angle one chord spans, of the same sign.
    span: f64,
    chords: usize,
}

impl Round {
    /// The unit direction from the corner at an angle along the arc.
    fn spoke(&self, angle: f64) -> [f64; 2] {
        let (s, c) = angle.psin_cos();
        [
            self.from[0] * c - self.from[1] * s,
            self.from[0] * s + self.from[1] * c,
        ]
    }

    /// Where two chords meet, or the first or last meets the line of the
    /// edge beside it: the point of the path beyond the middle of the
    /// part of the arc with this number, from zero.
    fn point(&self, part: usize) -> [f64; 2] {
        let d = self.spoke((part as f64 + 0.5) * self.span);
        let reach = self.by / (0.5 * self.span).pcos();
        [self.at[0] + d[0] * reach, self.at[1] + d[1] * reach]
    }

    /// Whether a point is between the corner and the chords, and more
    /// than `SAME` short of them.
    fn covers(&self, p: [f64; 2]) -> bool {
        let w = sub(p, self.at);
        let way = self.turn.signum();
        let angle = (way * cross(self.from, w)).patan2(dot(self.from, w));
        if !(0.0..=self.turn.abs()).contains(&angle) {
            return false;
        }
        let part = (angle / self.span.abs())
            .floor()
            .min(self.chords as f64 - 1.0);
        [part, part + 1.0]
            .iter()
            .all(|k| dot(w, self.spoke(k * self.span)) < self.by - SAME)
    }
}

/// A straight piece of a path, from one point to another.
pub(crate) type Piece = [[f64; 2]; 2];

/// The straight pieces the path `by` off an outline is made from, before
/// any is found too near another part of the outline, each running the
/// way the outline does. With them, the corners that point at the tool.
///
/// Round such a corner the pieces are its chords, and the line beside
/// each of its edges runs on to meet the first or the last of them.
/// Elsewhere the line beside an edge runs from one end of the edge to the
/// other, so at a corner that points away from the tool two lines cross,
/// and what lies beyond the crossing is found too near the other edge.
fn beside(
    pts: &[[f64; 2]],
    by: f64,
    side: ToolSide,
    chord: Option<f64>,
) -> Result<(Vec<Piece>, Vec<Round>), OpsError> {
    let n = pts.len();
    let sign = match side {
        ToolSide::Inside => 1.0,
        ToolSide::Outside => -1.0,
    };
    // The unit direction square to each edge, towards the tool.
    let square: Vec<[f64; 2]> = (0..n)
        .map(|k| {
            let d = sub(pts[(k + 1) % n], pts[k]);
            let len = length(d);
            [-d[1] / len * sign, d[0] / len * sign]
        })
        .collect();

    // The corners that point at the tool, by the number of each among
    // the outline's points.
    let mut rounds: Vec<Round> = Vec::new();
    let mut round_at: Vec<Option<usize>> = Vec::with_capacity(n);
    for k in 0..n {
        let (a, b) = (square[(k + n - 1) % n], square[k]);
        let turn = cross(a, b).patan2(dot(a, b));
        if -sign * turn <= SAME {
            round_at.push(None);
            continue;
        }
        let chord = chord.ok_or(OpsError::Chord)?;
        // A tolerance too small to change the radius it is added to is
        // none.
        if by + chord <= by {
            return Err(OpsError::Chord);
        }
        // Half the angle a chord may span and stay within the tolerance.
        let half = (by / (by + chord)).pacos();
        let chords = (turn.abs() / (2.0 * half) - SAME).ceil().max(1.0);
        round_at.push(Some(rounds.len()));
        rounds.push(Round {
            at: pts[k],
            by,
            from: a,
            turn,
            span: turn / chords,
            chords: chords as usize,
        });
    }

    let mut raw = Vec::new();
    for k in 0..n {
        let next = (k + 1) % n;
        let off = |p: [f64; 2]| [p[0] + square[k][0] * by, p[1] + square[k][1] * by];
        let from = match round_at[k] {
            Some(i) => {
                let round = &rounds[i];
                for part in 1..round.chords {
                    raw.push([round.point(part - 1), round.point(part)]);
                }
                round.point(round.chords - 1)
            }
            None => off(pts[k]),
        };
        let to = match round_at[next] {
            Some(i) => rounds[i].point(0),
            None => off(pts[next]),
        };
        raw.push([from, to]);
    }
    Ok((raw, rounds))
}

/// A stretch of a straight piece between the places other pieces cross
/// it, and the unit direction it runs in.
pub(crate) struct Stretch {
    from: [f64; 2],
    to: [f64; 2],
    along: [f64; 2],
}

/// The straight pieces cut where they cross each other, less the
/// stretches whose middle is not `allowed`.
pub(crate) fn stretches(raw: &[Piece], allowed: impl Fn([f64; 2]) -> bool) -> Vec<Stretch> {
    // Where each piece is cut: how far along it, as a part of its
    // length, and the point. Two pieces that cross are cut at one point.
    let mut cuts: Vec<Vec<(f64, [f64; 2])>> =
        raw.iter().map(|s| vec![(0.0, s[0]), (1.0, s[1])]).collect();
    for i in 0..raw.len() {
        for j in i + 1..raw.len() {
            let (u, v) = (sub(raw[i][1], raw[i][0]), sub(raw[j][1], raw[j][0]));
            let (lu, lv) = (length(u), length(v));
            let denom = cross(u, v);
            if denom.abs() <= 1e-12 * lu * lv {
                continue;
            }
            let w = sub(raw[j][0], raw[i][0]);
            let (t, s) = (cross(w, v) / denom, cross(w, u) / denom);
            let (near_t, near_s) = (LINK / lu, LINK / lv);
            if t < -near_t || t > 1.0 + near_t || s < -near_s || s > 1.0 + near_s {
                continue;
            }
            let (t, s) = (t.clamp(0.0, 1.0), s.clamp(0.0, 1.0));
            let at = [raw[i][0][0] + u[0] * t, raw[i][0][1] + u[1] * t];
            cuts[i].push((t, at));
            cuts[j].push((s, at));
        }
    }
    let mut out = Vec::new();
    for (piece, mut cuts) in raw.iter().zip(cuts) {
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let u = sub(piece[1], piece[0]);
        let len = length(u);
        let along = [u[0] / len, u[1] / len];
        for pair in cuts.windows(2) {
            let (from, to) = (pair[0].1, pair[1].1);
            let middle = [0.5 * (from[0] + to[0]), 0.5 * (from[1] + to[1])];
            if allowed(middle) {
                out.push(Stretch { from, to, along });
            }
        }
    }
    out
}

/// The closed paths a set of stretches makes, each as its corners in the
/// order the stretches run.
///
/// Where more than one stretch leaves a corner, the path takes the one
/// that turns most towards the side the tool may be on: `left` says
/// whether that is the left of the way the stretches run. So two paths
/// that touch at a point stay two paths. A stretch that leads to no
/// closed path is one that lay along the edge of where the tool may be
/// without bounding it, and is left out.
pub(crate) fn closed(stretches: &[Stretch], left: bool) -> Vec<Vec<[f64; 2]>> {
    let mut corners: Vec<[f64; 2]> = Vec::new();
    let mut corner = |p: [f64; 2]| {
        let found = corners
            .iter()
            .position(|c| (c[0] - p[0]).abs() <= LINK && (c[1] - p[1]).abs() <= LINK);
        found.unwrap_or_else(|| {
            corners.push(p);
            corners.len() - 1
        })
    };
    let ends: Vec<(usize, usize)> = stretches
        .iter()
        .map(|s| (corner(s.from), corner(s.to)))
        .collect();
    let mut leaving: Vec<Vec<usize>> = vec![Vec::new(); corners.len()];
    for (i, &(from, to)) in ends.iter().enumerate() {
        if from != to {
            leaving[from].push(i);
        }
    }
    // How far towards the tool's side the path turns from one stretch to
    // the next. Turning straight back is the farthest.
    let turn = |from: usize, to: usize| {
        let (a, b) = (stretches[from].along, stretches[to].along);
        let (c, d) = (cross(a, b), dot(a, b));
        if d < 0.0 && c.abs() <= SAME {
            std::f64::consts::PI
        } else if left {
            c.patan2(d)
        } else {
            (-c).patan2(d)
        }
    };

    let mut used = vec![false; stretches.len()];
    let mut loops = Vec::new();
    for start in 0..stretches.len() {
        if used[start] || ends[start].0 == ends[start].1 {
            continue;
        }
        used[start] = true;
        // The stretches gone along since the start, none yet part of a
        // closed path.
        let mut trail = vec![start];
        while let Some(&last) = trail.last() {
            let mut best: Option<(f64, usize)> = None;
            for &next in &leaving[ends[last].1] {
                if used[next] && !trail.contains(&next) {
                    continue;
                }
                let turn = turn(last, next);
                if best.is_none_or(|(most, _)| turn > most) {
                    best = Some((turn, next));
                }
            }
            match best {
                // Nowhere to go: this stretch bounds nothing.
                None => {
                    trail.pop();
                }
                Some((_, next)) => match trail.iter().position(|&s| s == next) {
                    // Back onto the trail: what lies after that place
                    // has closed.
                    Some(since) => loops.push(trail.split_off(since)),
                    None => {
                        used[next] = true;
                        trail.push(next);
                    }
                },
            }
        }
    }
    loops
        .into_iter()
        .map(|closed| {
            let path: Vec<[f64; 2]> = closed.iter().map(|&s| corners[ends[s].0]).collect();
            straightened(&path)
        })
        .filter(|path| path.len() >= 3 && twice_area(path).abs() > SAME)
        .collect()
}

/// A closed path without the corners at which it does not turn.
fn straightened(path: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let n = path.len();
    (0..n)
        .filter(|&i| {
            let (a, b, c) = (path[(i + n - 1) % n], path[i], path[(i + 1) % n]);
            let (u, v) = (sub(b, a), sub(c, b));
            !(dot(u, v) > 0.0 && cross(u, v).abs() <= SAME * length(sub(c, a)))
        })
        .map(|i| path[i])
        .collect()
}

/// The closed paths the centre of a round tool of radius `by` may take
/// with its side on an outline, on one side of it: every path along
/// which the tool touches the outline and nowhere cuts into it, however
/// the outline turns. There may be none, where the tool does not fit, or
/// several, where it cannot pass from one part to another.
///
/// Along an edge the path runs `by` off it. At a corner that points away
/// from the tool the lines off its two edges meet in a point. Round a
/// corner that points at the tool the true path is an arc of radius `by`
/// about the corner. It is written as straight chords that touch that arc
/// and lie beyond it, so the centre is never nearer the corner than `by`,
/// and never farther than `by + chord`. An outline with such a corner
/// needs a `chord`.
///
/// Inside the outline each path runs counter-clockwise. Outside, each
/// runs the way the outline does beside it, which for the path round the
/// whole outline is counter-clockwise. The paths come in the order the
/// outline first reaches them, and none begins anywhere in particular.
///
/// An outline that never turns inward gives what `inset` and `outset`
/// give. For any other, the lines off the edges and the chords round the
/// corners are cut where they cross each other, the stretches whose
/// middle is nearer the outline than `by` or short of a corner's chords
/// are dropped, and the rest are joined end to end.
pub(crate) fn offset(
    outline: &[[f64; 2]],
    by: f64,
    side: ToolSide,
    chord: Option<f64>,
) -> Result<Vec<Vec<[f64; 2]>>, OpsError> {
    let mut pts = outline.to_vec();
    if twice_area(&pts) < 0.0 {
        pts[1..].reverse();
    }
    if never_turns_inward(&pts) {
        return Ok(match side {
            ToolSide::Inside => {
                let inner = inset(&pts, by);
                if inner.len() < 3 {
                    Vec::new()
                } else {
                    vec![inner]
                }
            }
            ToolSide::Outside => vec![outset(&pts, by, chord.ok_or(OpsError::Chord)?)],
        });
    }
    let pts = tidy(pts);
    if !is_simple(&pts) {
        return Err(OpsError::Crosses);
    }
    traced(&pts, by, side, chord)
}

/// The closed paths `by` off an outline that neither repeats a point nor
/// meets itself, found by cutting and joining the lines off its edges.
fn traced(
    pts: &[[f64; 2]],
    by: f64,
    side: ToolSide,
    chord: Option<f64>,
) -> Result<Vec<Vec<[f64; 2]>>, OpsError> {
    let (raw, rounds) = beside(pts, by, side, chord)?;
    let inside = side == ToolSide::Inside;
    let allowed = |p: [f64; 2]| {
        holds(pts, p) == inside && off(pts, p) >= by - SAME && !rounds.iter().any(|r| r.covers(p))
    };
    Ok(closed(&stretches(&raw, allowed), inside))
}

/// The closed paths the centre of a round tool of radius `by` may take
/// inside an outline with islands in it: every path along which the tool
/// touches the outline or an island and nowhere cuts into either. Each
/// island lies inside the outline, apart from it and from the others.
///
/// The paths bound the places the centre may be, which are `by` or more
/// inside the outline and `by` or more outside every island. A path that
/// has those places within it runs counter-clockwise. A path round an
/// island, or round several the tool cannot pass between, has them
/// outside it and runs clockwise. Where the tool cannot pass between an
/// island and the outline the two are bounded by one path, which goes
/// round the island as a bay of the outline. So the places the centre
/// may be are always on a path's left.
///
/// A corner of an island points at the tool, and a path goes round it
/// in chords as `offset` describes, so islands need a `chord`. With no
/// island the paths are those of `offset` inside the outline.
pub(crate) fn offset_within(
    outline: &[[f64; 2]],
    islands: &[Vec<[f64; 2]>],
    by: f64,
    chord: Option<f64>,
) -> Result<Vec<Vec<[f64; 2]>>, OpsError> {
    if islands.is_empty() {
        return offset(outline, by, ToolSide::Inside, chord);
    }
    // Each wall as points that do not repeat, running with the region on
    // its left: the outline counter-clockwise and an island clockwise.
    let wall = |outline: &[[f64; 2]], clockwise: bool| {
        let mut pts = outline.to_vec();
        if (twice_area(&pts) < 0.0) != clockwise {
            pts[1..].reverse();
        }
        let pts = tidy(pts);
        if is_simple(&pts) {
            Ok(pts)
        } else {
            Err(OpsError::Crosses)
        }
    };
    let mut walls = vec![wall(outline, false)?];
    for island in islands {
        walls.push(wall(island, true)?);
    }
    let (mut raw, mut rounds) = (Vec::new(), Vec::new());
    for pts in &walls {
        // Left of the way a wall runs is inside the outline and outside
        // an island.
        let (pieces, corners) = beside(pts, by, ToolSide::Inside, chord)?;
        raw.extend(pieces);
        rounds.extend(corners);
    }
    let allowed = |p: [f64; 2]| {
        holds(&walls[0], p)
            && !walls[1..].iter().any(|island| holds(island, p))
            && walls.iter().all(|wall| off(wall, p) >= by - SAME)
            && !rounds.iter().any(|r| r.covers(p))
    };
    Ok(closed(&stretches(&raw, allowed), true))
}

/// How far inside a region a point is: its distance to the nearest point
/// of the outline or of an island, negative outside the outline and
/// inside an island.
#[cfg(test)]
pub(crate) fn depth_within(outline: &[[f64; 2]], islands: &[Vec<[f64; 2]>], p: [f64; 2]) -> f64 {
    islands
        .iter()
        .fold(depth_inside(outline, p), |depth, island| {
            depth.min(distance_outside(island, p))
        })
}

/// The part of one straight edge within a band of the second direction,
/// as the stretch of the first direction it covers, low then high, and
/// where the edge crosses the band's low side and its high side.
pub(crate) fn edge_in_band(
    edge: &[[f64; 2]; 2],
    low: f64,
    high: f64,
) -> (Option<(f64, f64)>, Option<f64>, Option<f64>) {
    // The part of a line between two points on the side of another line
    // where `p . n >= d`, and the end of it that was cut there, if one
    // was.
    let clip = |a: [f64; 2], b: [f64; 2], n: [f64; 2], d: f64| {
        let (sa, sb) = (dot(a, n) - d, dot(b, n) - d);
        if (sa >= 0.0) == (sb >= 0.0) {
            return (sa >= 0.0).then_some((a, b, None));
        }
        let t = sa / (sa - sb);
        let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        Some(if sa >= 0.0 {
            (a, at, Some(at))
        } else {
            (at, b, Some(at))
        })
    };
    let Some((a, b, cut)) = clip(edge[0], edge[1], [0.0, 1.0], low) else {
        return (None, None, None);
    };
    let at_low = cut.map(|at: [f64; 2]| at[0]);
    let Some((a, b, cut)) = clip(a, b, [0.0, -1.0], -high) else {
        return (None, at_low, None);
    };
    let at_high = cut.map(|at: [f64; 2]| at[0]);
    (Some((a[0].min(b[0]), a[0].max(b[0]))), at_low, at_high)
}

/// The stretches of the first direction an outline covers within a band
/// of the second, each low then high, in order and apart from each
/// other, from the stretch each of its edges covers there and from where
/// it crosses the band's low side and its high side.
pub(crate) fn spans_apart(
    mut spans: Vec<(f64, f64)>,
    mut at_low: Vec<f64>,
    mut at_high: Vec<f64>,
) -> Vec<(f64, f64)> {
    // Between one crossing of a side and the next the outline holds that
    // side of the band.
    for crossings in [&mut at_low, &mut at_high] {
        crossings.sort_by(f64::total_cmp);
        spans.extend(
            crossings
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| (pair[0], pair[1])),
        );
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut apart: Vec<(f64, f64)> = Vec::new();
    for span in spans {
        match apart.last_mut() {
            Some(last) if span.0 <= last.1 + SAME => last.1 = last.1.max(span.1),
            _ => apart.push(span),
        }
    }
    apart
}

/// The stretches of the first direction an outline covers within a band
/// of the second, each low then high, in order and apart from each
/// other. An outline that turns inward may cover more than one.
pub(crate) fn spans_in_band(outline: &[[f64; 2]], low: f64, high: f64) -> Vec<(f64, f64)> {
    let mut spans = Vec::new();
    // Where the outline crosses the band's low side and its high side.
    let (mut at_low, mut at_high) = (Vec::new(), Vec::new());
    let n = outline.len();
    for i in 0..n {
        let edge = [outline[i], outline[(i + 1) % n]];
        let (within, low_at, high_at) = edge_in_band(&edge, low, high);
        spans.extend(within);
        at_low.extend(low_at);
        at_high.extend(high_at);
    }
    spans_apart(spans, at_low, at_high)
}

/// How far a point is from the nearest point of the outline.
fn off(outline: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let n = outline.len();
    (0..n)
        .map(|i| off_edge(p, outline[i], outline[(i + 1) % n]))
        .fold(f64::INFINITY, f64::min)
}

/// Whether the outline goes round a point, whichever way it turns.
fn holds(outline: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = outline.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        // A line from the point along the first direction crosses this
        // edge.
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            inside = !inside;
        }
    }
    inside
}

/// How far outside the outline a point is: its distance to the nearest
/// point of the outline, negative inside.
#[cfg(test)]
pub(crate) fn distance_outside(outline: &[[f64; 2]], p: [f64; 2]) -> f64 {
    -depth_inside(outline, p)
}

/// How far inside the outline a point is: its distance to the nearest
/// point of the outline, negative outside.
pub(crate) fn depth_inside(outline: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let off = off(outline, p);
    if holds(outline, p) {
        off
    } else {
        -off
    }
}

/// The farthest inside an outline that never turns inward any point is.
pub(crate) fn deepest(outline: &[[f64; 2]]) -> f64 {
    let (lo, hi) = bounds(outline);
    let (mut inside, mut outside) = (0.0, (hi[0] - lo[0]).max(hi[1] - lo[1]));
    for _ in 0..64 {
        let mid = 0.5 * (inside + outside);
        if inset(outline, mid).is_empty() {
            outside = mid;
        } else {
            inside = mid;
        }
    }
    inside
}

/// The low and high corners of the box round an outline.
pub(crate) fn bounds(outline: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in outline {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// How far an outline that never turns inward reaches along the first
/// direction, low then high, within a band of the second. `None` when the
/// band misses it.
pub(crate) fn reach_in_band(outline: &[[f64; 2]], low: f64, high: f64) -> Option<(f64, f64)> {
    let band = keep(&keep(outline, [0.0, 1.0], low), [0.0, -1.0], -high);
    if band.is_empty() {
        return None;
    }
    let (lo, hi) = bounds(&band);
    Some((lo[0], hi[0]))
}

/// Points over a box at most `gap` apart, both edges included.
pub(crate) fn grid(lo: [f64; 2], hi: [f64; 2], gap: f64) -> impl Iterator<Item = [f64; 2]> {
    let count = |k: usize| ((hi[k] - lo[k]) / gap).ceil().max(1.0) as usize;
    let (nu, nv) = (count(0), count(1));
    (0..=nu).flat_map(move |i| {
        (0..=nv).map(move |j| {
            [
                lo[0] + (hi[0] - lo[0]) * i as f64 / nu as f64,
                lo[1] + (hi[1] - lo[1]) * j as f64 / nv as f64,
            ]
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn square() -> Vec<[f64; 2]> {
        vec![[20.0, 20.0], [80.0, 20.0], [80.0, 80.0], [20.0, 80.0]]
    }

    fn close(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(p, q)| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9)
    }

    #[test]
    fn a_square_set_in_is_a_smaller_square_from_the_same_corner() {
        let inner = inset(&square(), 5.0);
        assert!(close(
            &inner,
            &[[25.0, 25.0], [75.0, 25.0], [75.0, 75.0], [25.0, 75.0]]
        ));
    }

    #[test]
    fn setting_in_past_the_middle_leaves_nothing() {
        assert!((deepest(&square()) - 30.0).abs() < 1e-9);
        assert!(inset(&square(), 30.5).is_empty());
        assert!(!inset(&square(), 29.5).is_empty());
    }

    #[test]
    fn a_corner_sharper_than_square_is_cut_back_by_its_neighbours() {
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        let inner = inset(&triangle, 1.0);
        assert_eq!(inner.len(), 3);
        for p in &inner {
            assert!((depth_inside(&triangle, *p) - 1.0).abs() < 1e-9);
        }
        // The largest circle inside a right triangle with legs of ten.
        assert!((deepest(&triangle) - (10.0 - 50.0_f64.sqrt())).abs() < 1e-9);
    }

    #[test]
    fn depth_inside_is_negative_outside() {
        assert!((depth_inside(&square(), [50.0, 23.0]) - 3.0).abs() < 1e-12);
        assert!((depth_inside(&square(), [50.0, 18.0]) + 2.0).abs() < 1e-12);
    }

    #[test]
    fn distance_outside_is_to_the_nearest_edge_or_corner_and_negative_inside() {
        assert!((distance_outside(&square(), [50.0, 18.0]) - 2.0).abs() < 1e-12);
        assert!((distance_outside(&square(), [83.0, 84.0]) - 5.0).abs() < 1e-12);
        assert!((distance_outside(&square(), [50.0, 23.0]) + 3.0).abs() < 1e-12);
    }

    #[test]
    fn an_outline_begun_from_its_nearest_corner_keeps_its_order() {
        let from = from_nearest(square(), [79.0, 82.0]);
        assert_eq!(
            from,
            [[80.0, 80.0], [20.0, 80.0], [20.0, 20.0], [80.0, 20.0]]
        );
    }

    #[test]
    fn a_path_set_out_touches_each_corners_arc_and_stays_within_the_tolerance() {
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        for outline in [&square()[..], &triangle[..]] {
            for (by, chord) in [(5.0, 0.01), (5.0, 0.5), (0.5, 0.001), (3.0, 100.0)] {
                let path = outset(outline, by, chord);
                let first = outline[0];
                assert!(
                    (path[0][0] - first[0]).abs() < 1e-12,
                    "square off the first edge"
                );
                assert!((path[0][1] - (first[1] - by)).abs() < 1e-12);
                let n = path.len();
                let mut touches = 0;
                for i in 0..n {
                    let (a, b) = (path[i], path[(i + 1) % n]);
                    assert!((b[0] - a[0]).phypot(b[1] - a[1]) > 1e-9, "no point repeats");
                    let mut nearest = f64::INFINITY;
                    for k in 0..=64 {
                        let t = k as f64 / 64.0;
                        let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                        let off = distance_outside(outline, p);
                        assert!(off >= by - 1e-9 && off <= by + chord + 1e-9, "{off}");
                        nearest = nearest.min(off);
                    }
                    if nearest < by + 1e-3 * chord.min(by) {
                        touches += 1;
                    }
                }
                assert_eq!(touches, n, "every chord comes down to the radius");
                // Counter-clockwise, as the outline runs.
                let area: f64 = (0..n)
                    .map(|i| {
                        let (a, b) = (path[i], path[(i + 1) % n]);
                        a[0] * b[1] - b[0] * a[1]
                    })
                    .sum();
                assert!(area > 0.0);
            }
        }
        // A square corner within a tolerance of 0.01 at radius 5: each
        // chord may span twice the angle whose cosine is 5 / 5.01.
        let chords = (std::f64::consts::FRAC_PI_2 / (2.0 * (5.0_f64 / 5.01).pacos())).ceil();
        assert_eq!(outset(&square(), 5.0, 0.01).len(), 1 + 4 * chords as usize);
        // A tolerance wide enough puts one point at each corner.
        assert_eq!(outset(&square(), 3.0, 100.0).len(), 5);
    }

    fn l() -> Vec<[f64; 2]> {
        vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [8.0, 8.0],
            [8.0, 20.0],
            [0.0, 20.0],
        ]
    }

    fn u() -> Vec<[f64; 2]> {
        vec![
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 20.0],
            [20.0, 20.0],
            [20.0, 8.0],
            [10.0, 8.0],
            [10.0, 20.0],
            [0.0, 20.0],
        ]
    }

    fn t() -> Vec<[f64; 2]> {
        vec![
            [0.0, 12.0],
            [10.0, 12.0],
            [10.0, 0.0],
            [18.0, 0.0],
            [18.0, 12.0],
            [28.0, 12.0],
            [28.0, 20.0],
            [0.0, 20.0],
        ]
    }

    fn plus() -> Vec<[f64; 2]> {
        vec![
            [8.0, 0.0],
            [16.0, 0.0],
            [16.0, 8.0],
            [24.0, 8.0],
            [24.0, 16.0],
            [16.0, 16.0],
            [16.0, 24.0],
            [8.0, 24.0],
            [8.0, 16.0],
            [0.0, 16.0],
            [0.0, 8.0],
            [8.0, 8.0],
        ]
    }

    /// Two squares of sixteen joined by a neck twelve long and six wide.
    fn dumbbell() -> Vec<[f64; 2]> {
        vec![
            [0.0, 0.0],
            [16.0, 0.0],
            [16.0, 5.0],
            [28.0, 5.0],
            [28.0, 0.0],
            [44.0, 0.0],
            [44.0, 16.0],
            [28.0, 16.0],
            [28.0, 11.0],
            [16.0, 11.0],
            [16.0, 16.0],
            [0.0, 16.0],
        ]
    }

    /// A square of thirty with a hollow of fourteen by twelve in it that
    /// opens to the outside through a mouth eight long and four wide.
    fn keyhole() -> Vec<[f64; 2]> {
        vec![
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 30.0],
            [0.0, 30.0],
            [0.0, 17.0],
            [8.0, 17.0],
            [8.0, 21.0],
            [22.0, 21.0],
            [22.0, 9.0],
            [8.0, 9.0],
            [8.0, 13.0],
            [0.0, 13.0],
        ]
    }

    /// How far a point is from the outline on the tool's side of it,
    /// negative on the other side.
    fn clear(outline: &[[f64; 2]], side: ToolSide, p: [f64; 2]) -> f64 {
        match side {
            ToolSide::Inside => depth_inside(outline, p),
            ToolSide::Outside => distance_outside(outline, p),
        }
    }

    /// The paths `by` off an outline, once each has been found to be a
    /// loop that does not meet itself, to stay between `by` and
    /// `by + chord` off the whole outline all along, and, together with
    /// the others, to go round exactly the places a tool's centre may be.
    fn paths(outline: &[[f64; 2]], by: f64, side: ToolSide, chord: f64) -> Vec<Vec<[f64; 2]>> {
        let paths = offset(outline, by, side, Some(chord)).expect("paths");
        for path in &paths {
            assert!(is_simple(path), "{path:?} meets itself");
            let n = path.len();
            for i in 0..n {
                let (a, b) = (path[i], path[(i + 1) % n]);
                for k in 0..=32 {
                    let t = k as f64 / 32.0;
                    let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let off = clear(outline, side, p);
                    assert!(off >= by - 1e-9 && off <= by + chord + 1e-9, "{p:?}: {off}");
                }
            }
            if side == ToolSide::Inside {
                assert!(twice_area(path) > 0.0, "counter-clockwise");
            }
        }
        // Inside, the tool may be within any of the paths. Outside, it
        // may be beyond the path round the whole outline, which is the
        // one that goes round the most, or within any other.
        let widest = paths
            .iter()
            .map(|p| twice_area(p).abs())
            .fold(0.0, f64::max);
        let may = |p: [f64; 2]| match side {
            ToolSide::Inside => paths.iter().any(|path| holds(path, p)),
            ToolSide::Outside => paths
                .iter()
                .any(|path| holds(path, p) != (twice_area(path).abs() == widest)),
        };
        let (lo, hi) = bounds(outline);
        let reach = 2.0 * by + chord;
        for p in grid(
            [lo[0] - reach, lo[1] - reach],
            [hi[0] + reach, hi[1] + reach],
            0.23,
        ) {
            let off = clear(outline, side, p);
            if off >= by + chord + 1e-6 {
                assert!(may(p), "{p:?} is {off} off and left out");
            } else if off <= by - 1e-6 {
                assert!(!may(p), "{p:?} is {off} off and let in");
            }
        }
        paths
    }

    #[test]
    fn paths_off_outlines_that_turn_inward_keep_their_distance_all_along() {
        for outline in [l(), u(), t(), plus(), dumbbell(), keyhole()] {
            for side in [ToolSide::Inside, ToolSide::Outside] {
                for (by, chord) in [
                    (0.5, 0.001),
                    (1.0, 0.01),
                    (2.0, 0.05),
                    (3.5, 0.01),
                    (6.0, 0.01),
                    (3.0, 100.0),
                ] {
                    let found = paths(&outline, by, side, chord);
                    if side == ToolSide::Outside {
                        assert!(!found.is_empty(), "there is always room outside");
                    }
                }
            }
        }
    }

    /// Numbers from nought up to one that look scattered and are the
    /// same every time.
    fn scattered(seed: u64) -> impl FnMut() -> f64 {
        let mut state = seed;
        move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    #[test]
    fn paths_off_outlines_of_every_shape_keep_their_distance_all_along() {
        let mut next = scattered(7);
        // Spokes of scattered lengths about a point, joined in order.
        for _ in 0..40 {
            let n = 5 + (next() * 9.0) as usize;
            let outline: Vec<[f64; 2]> = (0..n)
                .map(|i| {
                    let (s, c) = (std::f64::consts::TAU * i as f64 / n as f64).psin_cos();
                    let reach = 4.0 + 8.0 * next();
                    [reach * c, reach * s]
                })
                .collect();
            for side in [ToolSide::Inside, ToolSide::Outside] {
                for by in [0.3, 1.0, 2.5, 4.0] {
                    paths(&outline, by, side, 0.02);
                }
            }
        }
        // Towers of whole widths and heights on one base, which a tool
        // of a whole or half radius fits exactly between here and there.
        for _ in 0..40 {
            let mut outline = vec![[0.0, 0.0]];
            let mut x = 0.0;
            let mut tops = Vec::new();
            let mut last = 0.0;
            for _ in 0..3 + (next() * 4.0) as usize {
                let mut height = 1.0 + (next() * 8.0).floor();
                if height == last {
                    height += 1.0;
                }
                last = height;
                tops.push([x, height]);
                x += 1.0 + (next() * 6.0).floor();
                tops.push([x, height]);
            }
            outline.push([x, 0.0]);
            outline.extend(tops.into_iter().rev());
            for side in [ToolSide::Inside, ToolSide::Outside] {
                for by in [0.5, 1.0, 1.5, 2.0, 3.0] {
                    paths(&outline, by, side, 0.02);
                }
            }
        }
    }

    #[test]
    fn a_path_has_a_sharp_corner_where_the_outline_points_away_and_chords_where_it_points_at_the_tool(
    ) {
        // Inside an L the one corner that turns inward points at the
        // tool, and a chord wide enough makes one point of its arc.
        let inside = paths(&l(), 2.0, ToolSide::Inside, 100.0);
        assert_eq!(inside.len(), 1);
        let want = [
            [2.0, 2.0],
            [18.0, 2.0],
            [18.0, 6.0],
            [6.0, 6.0],
            [6.0, 18.0],
            [2.0, 18.0],
        ];
        assert!(close(&from_nearest(inside[0].clone(), [0.0, 0.0]), &want));
        // Outside it that corner points away, and the other five at the
        // tool.
        let outside = paths(&l(), 2.0, ToolSide::Outside, 100.0);
        assert_eq!(outside.len(), 1);
        let want = [
            [-2.0, -2.0],
            [22.0, -2.0],
            [22.0, 10.0],
            [10.0, 10.0],
            [10.0, 22.0],
            [-2.0, 22.0],
        ];
        assert!(close(
            &from_nearest(outside[0].clone(), [-2.0, -2.0]),
            &want
        ));
        // A tighter tolerance goes round each in more chords.
        let chords = (FRAC_PI_2 / (2.0 * (2.0_f64 / 2.01).pacos())).ceil() as usize;
        assert_eq!(
            paths(&l(), 2.0, ToolSide::Inside, 0.01)[0].len(),
            5 + chords
        );
        assert_eq!(
            paths(&l(), 2.0, ToolSide::Outside, 0.01)[0].len(),
            1 + 5 * chords
        );
    }

    #[test]
    fn a_tool_too_wide_for_a_neck_has_a_path_either_side_of_it_and_one_too_wide_for_all_has_none() {
        // The neck is six wide and each square sixteen.
        assert_eq!(paths(&dumbbell(), 2.0, ToolSide::Inside, 0.01).len(), 1);
        let apart = paths(&dumbbell(), 3.5, ToolSide::Inside, 0.01);
        assert_eq!(apart.len(), 2);
        // In the order the outline reaches them, each in its own square.
        let (first, second) = (bounds(&apart[0]), bounds(&apart[1]));
        assert!(first.1[0] < 16.0 && second.0[0] > 28.0);
        assert_eq!(paths(&dumbbell(), 8.5, ToolSide::Inside, 0.01).len(), 0);
        // An edge shorter than the tool is wide leaves no line of its
        // own: inside the plus sign's arms nothing is three from both
        // sides, and the path is the square between them.
        let middle = paths(&plus(), 4.0, ToolSide::Inside, 0.01);
        assert_eq!(middle.len(), 1);
        let (lo, hi) = bounds(&middle[0]);
        assert!(lo[0] > 8.0 && hi[0] < 16.0 && lo[1] > 8.0 && hi[1] < 16.0);
    }

    #[test]
    fn a_tool_outside_that_cannot_pass_a_mouth_has_a_path_round_the_outline_and_one_within_the_hollow(
    ) {
        assert_eq!(paths(&keyhole(), 1.5, ToolSide::Outside, 0.01).len(), 1);
        let apart = paths(&keyhole(), 3.0, ToolSide::Outside, 0.01);
        assert_eq!(apart.len(), 2);
        let (lo, hi) = bounds(&apart[1]);
        // It reaches a little into the mouth, between the corners there.
        assert!(lo[0] > 10.2 && lo[0] < 11.0, "{lo:?}");
        assert!(hi[0] <= 19.0 + 1e-9, "{hi:?}");
        assert!(
            lo[1] >= 12.0 - 1e-9 && hi[1] <= 18.0 + 1e-9,
            "{lo:?} {hi:?}"
        );
        // A tool too wide for the hollow has only the path round it all.
        assert_eq!(paths(&keyhole(), 6.5, ToolSide::Outside, 0.01).len(), 1);
    }

    #[test]
    fn a_neck_exactly_as_wide_as_the_tool_is_one_the_tool_does_not_pass() {
        let apart = paths(&dumbbell(), 3.0, ToolSide::Inside, 0.01);
        assert_eq!(apart.len(), 2);
    }

    #[test]
    fn an_outline_drawn_clockwise_gives_the_paths_of_the_same_outline_turned_round() {
        for outline in [l(), dumbbell()] {
            let mut clockwise = outline.clone();
            clockwise[1..].reverse();
            for side in [ToolSide::Inside, ToolSide::Outside] {
                assert_eq!(
                    offset(&clockwise, 3.5, side, Some(0.01)),
                    offset(&outline, 3.5, side, Some(0.01))
                );
            }
        }
    }

    #[test]
    fn cutting_and_joining_gives_an_outline_that_never_turns_inward_what_setting_it_in_and_out_does(
    ) {
        let triangle = vec![[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        let slab = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 3.0], [0.0, 3.0]];
        for outline in [square(), triangle, slab] {
            for by in [0.5, 1.0, 1.4, 2.0] {
                // Inside, the same corners. The slab is too thin for
                // the last, and has none.
                let within = traced(&outline, by, ToolSide::Inside, None).expect("paths");
                let inner = inset(&outline, by);
                if inner.is_empty() {
                    assert_eq!(within.len(), 0);
                } else {
                    assert_eq!(within.len(), 1);
                    assert!(
                        close(&from_nearest(within[0].clone(), inner[0]), &inner),
                        "{within:?} {inner:?}"
                    );
                }
                assert_eq!(
                    offset(&outline, by, ToolSide::Inside, None).expect("paths"),
                    if inner.is_empty() {
                        vec![]
                    } else {
                        vec![inner]
                    }
                );
                // Outside, the same corners after the first, which
                // stands on a straight line and is no corner.
                for chord in [0.01, 0.5, 100.0] {
                    let round =
                        traced(&outline, by, ToolSide::Outside, Some(chord)).expect("paths");
                    let outer = outset(&outline, by, chord);
                    assert_eq!(round.len(), 1);
                    assert!(
                        close(&from_nearest(round[0].clone(), outer[1]), &outer[1..]),
                        "{round:?} {outer:?}"
                    );
                    assert_eq!(
                        offset(&outline, by, ToolSide::Outside, Some(chord)),
                        Ok(vec![outer])
                    );
                }
            }
        }
    }

    fn block(lo: [f64; 2], hi: [f64; 2]) -> Vec<[f64; 2]> {
        vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
    }

    /// The paths `by` inside an outline and outside its islands, once
    /// each has been found to be a loop that does not meet itself, to
    /// stay between `by` and `by + chord` off every wall all along, and,
    /// together with the others, to bound exactly the places a tool's
    /// centre may be, on its left.
    fn paths_within(
        outline: &[[f64; 2]],
        islands: &[Vec<[f64; 2]>],
        by: f64,
        chord: f64,
    ) -> Vec<Vec<[f64; 2]>> {
        let paths = offset_within(outline, islands, by, Some(chord)).expect("paths");
        for path in &paths {
            assert!(is_simple(path), "{path:?} meets itself");
            let n = path.len();
            for i in 0..n {
                let (a, b) = (path[i], path[(i + 1) % n]);
                for k in 0..=32 {
                    let t = k as f64 / 32.0;
                    let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let off = depth_within(outline, islands, p);
                    assert!(off >= by - 1e-9 && off <= by + chord + 1e-9, "{p:?}: {off}");
                }
            }
        }
        // The centre may be where one more counter-clockwise path than
        // clockwise goes round it.
        let may = |p: [f64; 2]| {
            let round = |ccw: bool| {
                paths
                    .iter()
                    .filter(|path| (twice_area(path) > 0.0) == ccw && holds(path, p))
                    .count()
            };
            round(true) == round(false) + 1
        };
        let (lo, hi) = bounds(outline);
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

    #[test]
    fn paths_inside_an_outline_keep_their_distance_from_it_and_from_every_island() {
        let big = block([0.0, 0.0], [40.0, 30.0]);
        let post = block([15.0, 10.0], [25.0, 20.0]);
        let triangle = vec![[5.0, 4.0], [11.0, 5.0], [6.0, 11.0]];
        let near = block([30.0, 3.0], [36.0, 27.0]);
        for (outline, islands) in [
            (big.clone(), vec![post.clone()]),
            (big.clone(), vec![post.clone(), triangle.clone()]),
            (
                big.clone(),
                vec![post.clone(), triangle.clone(), near.clone()],
            ),
            (l(), vec![block([2.0, 2.0], [5.0, 5.0])]),
            (
                u(),
                vec![
                    block([3.0, 12.0], [6.0, 16.0]),
                    block([13.0, 2.0], [17.0, 5.0]),
                ],
            ),
            (keyhole(), vec![block([24.0, 3.0], [27.0, 27.0])]),
        ] {
            for (by, chord) in [
                (0.5, 0.001),
                (1.0, 0.01),
                (2.0, 0.05),
                (3.0, 0.01),
                (3.5, 0.01),
                (5.0, 0.01),
                (7.5, 0.01),
                (3.0, 100.0),
            ] {
                paths_within(&outline, &islands, by, chord);
            }
        }
        // Islands scattered over a field, of whole and half sizes that a
        // tool of a whole or half radius fits exactly between here and
        // there.
        let mut next = scattered(11);
        let field = block([0.0, 0.0], [48.0, 48.0]);
        for _ in 0..12 {
            let mut islands = Vec::new();
            for i in 0..3 {
                for j in 0..3 {
                    let lo = [
                        2.0 + 16.0 * i as f64 + (next() * 8.0).floor() * 0.5,
                        2.0 + 16.0 * j as f64 + (next() * 8.0).floor() * 0.5,
                    ];
                    let size = [
                        1.0 + (next() * 14.0).floor() * 0.5,
                        1.0 + (next() * 14.0).floor() * 0.5,
                    ];
                    if next() < 0.8 {
                        islands.push(block(lo, [lo[0] + size[0], lo[1] + size[1]]));
                    }
                }
            }
            for by in [0.5, 1.0, 1.5, 2.0, 3.0] {
                paths_within(&field, &islands, by, 0.02);
            }
        }
    }

    #[test]
    fn a_path_round_an_island_runs_clockwise_and_joins_the_wall_where_the_tool_cannot_pass() {
        let big = block([0.0, 0.0], [40.0, 30.0]);
        let post = block([15.0, 10.0], [25.0, 20.0]);
        // Round the walls counter-clockwise, round the post clockwise.
        let found = paths_within(&big, std::slice::from_ref(&post), 3.0, 100.0);
        assert_eq!(found.len(), 2);
        assert!(close(
            &from_nearest(found[0].clone(), [0.0, 0.0]),
            &[[3.0, 3.0], [37.0, 3.0], [37.0, 27.0], [3.0, 27.0]]
        ));
        // One point for each of the post's corners, at this tolerance.
        assert!(close(
            &from_nearest(found[1].clone(), [0.0, 0.0]),
            &[[12.0, 7.0], [12.0, 23.0], [28.0, 23.0], [28.0, 7.0]]
        ));
        assert!(twice_area(&found[0]) > 0.0 && twice_area(&found[1]) < 0.0);
        // A tool that cannot pass above or below the post has a path
        // either side of it.
        let apart = paths_within(&big, std::slice::from_ref(&post), 5.5, 0.01);
        assert_eq!(apart.len(), 2);
        assert!(apart.iter().all(|path| twice_area(path) > 0.0));
        let (left, right) = (bounds(&apart[0]), bounds(&apart[1]));
        assert!(left.1[0] < 15.0 && right.0[0] > 25.0, "{left:?} {right:?}");
        // A post 4 from one wall: a tool of 6 goes round the other three
        // sides of it on one path.
        let near = block([26.0, 10.0], [36.0, 20.0]);
        let bay = paths_within(&big, std::slice::from_ref(&near), 3.0, 0.01);
        assert_eq!(bay.len(), 1);
        assert!(twice_area(&bay[0]) > 0.0);
        // A tool of 3 passes, and goes round both.
        assert_eq!(paths_within(&big, &[near], 1.5, 0.01).len(), 2);
        // Two posts the tool cannot pass between are gone round as one.
        let pair = [
            block([10.0, 10.0], [16.0, 20.0]),
            block([20.0, 10.0], [26.0, 20.0]),
        ];
        let round = paths_within(&big, &pair, 3.0, 0.01);
        assert_eq!(round.len(), 2);
        assert_eq!(paths_within(&big, &pair, 1.5, 0.01).len(), 3);
        // With no island, the paths inside the outline.
        assert_eq!(
            offset_within(&big, &[], 3.0, None),
            offset(&big, 3.0, ToolSide::Inside, None)
        );
        // An island's corners point at the tool.
        assert_eq!(
            offset_within(&big, std::slice::from_ref(&post), 3.0, None),
            Err(OpsError::Chord)
        );
        // An island drawn clockwise is the same island.
        let mut clockwise = post.clone();
        clockwise[1..].reverse();
        assert_eq!(
            offset_within(&big, &[clockwise], 3.0, Some(0.01)),
            offset_within(&big, &[post], 3.0, Some(0.01))
        );
        let bow = vec![[10.0, 10.0], [20.0, 20.0], [20.0, 10.0], [10.0, 22.0]];
        assert_eq!(
            offset_within(&big, &[bow], 3.0, Some(0.01)),
            Err(OpsError::Crosses)
        );
    }

    #[test]
    fn a_path_round_a_corner_needs_a_chord_tolerance() {
        for side in [ToolSide::Inside, ToolSide::Outside] {
            assert_eq!(offset(&l(), 2.0, side, None), Err(OpsError::Chord));
            assert_eq!(offset(&l(), 2.0, side, Some(1e-300)), Err(OpsError::Chord));
        }
        assert_eq!(
            offset(&square(), 2.0, ToolSide::Outside, None),
            Err(OpsError::Chord)
        );
        assert!(offset(&square(), 2.0, ToolSide::Inside, None).is_ok());
    }

    #[test]
    fn an_outline_that_crosses_or_touches_itself_is_refused() {
        // Two triangles that meet at a point, drawn as one loop that
        // crosses itself there.
        let bow = [[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 12.0]];
        // An L whose inner corner reaches its own outer edge.
        let touching = [
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [0.0, 8.0],
            [8.0, 20.0],
            [0.0, 20.0],
        ];
        // A spike that goes out and comes back along itself.
        let spike = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [5.0, 10.0],
            [5.0, 14.0],
            [5.0, 10.0],
            [0.0, 10.0],
        ];
        for outline in [&bow[..], &touching[..], &spike[..]] {
            for side in [ToolSide::Inside, ToolSide::Outside] {
                assert_eq!(
                    offset(outline, 1.0, side, Some(0.01)),
                    Err(OpsError::Crosses),
                    "{outline:?}"
                );
            }
        }
    }

    #[test]
    fn points_that_repeat_or_stand_on_a_straight_edge_change_nothing() {
        let mut more = l();
        more.insert(1, [10.0, 0.0]);
        more.insert(1, [10.0, 0.0]);
        more.insert(5, [14.0, 8.0]);
        for side in [ToolSide::Inside, ToolSide::Outside] {
            let (plain, same) = (paths(&l(), 2.0, side, 0.01), paths(&more, 2.0, side, 0.01));
            assert_eq!(plain.len(), 1);
            assert_eq!(same.len(), 1);
            assert!(close(
                &from_nearest(same[0].clone(), plain[0][0]),
                &plain[0]
            ));
        }
    }

    #[test]
    fn depth_and_distance_are_to_the_nearest_point_of_an_outline_that_turns_inward() {
        // In the notch of an L, outside it.
        assert!((depth_inside(&l(), [12.0, 11.0]) + 3.0).abs() < 1e-12);
        assert!((distance_outside(&l(), [12.0, 12.0]) - 4.0).abs() < 1e-12);
        // Inside it, nearest the corner that turns inward.
        assert!((depth_inside(&l(), [6.0, 6.0]) - 8.0_f64.sqrt()).abs() < 1e-12);
        assert!((depth_inside(&l(), [5.0, 4.0]) - 4.0).abs() < 1e-12);
    }

    #[test]
    fn a_band_across_an_outline_that_turns_inward_meets_it_in_stretches() {
        // Across the two arms of a U, and across its foot.
        let across = spans_in_band(&u(), 12.0, 16.0);
        assert_eq!(across, [(0.0, 10.0), (20.0, 30.0)]);
        assert_eq!(spans_in_band(&u(), 2.0, 6.0), [(0.0, 30.0)]);
        // A band that reaches the foot holds its whole width.
        assert_eq!(spans_in_band(&u(), 7.0, 11.0), [(0.0, 30.0)]);
        assert_eq!(spans_in_band(&u(), 21.0, 25.0), []);
        // Where the outline never turns inward, its reach.
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        assert_eq!(
            spans_in_band(&triangle, 4.0, 6.0),
            [reach_in_band(&triangle, 4.0, 6.0).expect("crosses")]
        );
    }

    #[test]
    fn a_band_across_a_triangle_reaches_as_far_as_its_widest_part() {
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        let (lo, hi) = reach_in_band(&triangle, 4.0, 6.0).expect("crosses");
        assert!(lo.abs() < 1e-12 && (hi - 6.0).abs() < 1e-12);
        assert_eq!(reach_in_band(&triangle, 11.0, 12.0), None);
    }

    #[test]
    fn a_grid_includes_both_edges_and_keeps_its_gap() {
        let pts: Vec<[f64; 2]> = grid([0.0, 0.0], [1.0, 2.5], 1.0).collect();
        assert_eq!(pts.len(), 2 * 4);
        assert!(pts.contains(&[0.0, 0.0]) && pts.contains(&[1.0, 2.5]));
    }
}
