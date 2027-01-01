//! What holds the part: solids that no part of a tool may touch and that
//! nothing cuts.
//!
//! A fixture is a box or a cylinder, and each part of a tool, moved from
//! one pose to the next, is taken as the least convex solid that holds it
//! at both. Whether two convex solids meet is asked of the points of each
//! farthest along a direction, so nothing here looks at the stock or at
//! its cells: a fixture may stand anywhere, and what is found is found to
//! the tolerance, however thin.

use std::collections::BTreeMap;

use bedev_math::{Portable as _, P3, V3};
use bedev_path::{between, Path, Pose};
use bedev_stock::Blank;
use bedev_tool::Silhouette;

use crate::body::{rungs_of, BodyPart, Touch, Touched};
use crate::VerifyError;

/// The most degrees a tool's axis turns between two places it is stood
/// at within one step. Between them a part of the tool is taken as the
/// least convex solid that holds it at both, which a point of the tool
/// 300 mm from its tip leaves by 0.003 mm.
const TURN_STEP: f64 = 0.5;

/// Two solids nearer than this, in millimetres, meet.
const MEET: f64 = 1e-9;

/// How many times, at most, two solids are asked for a point farther
/// along a direction before what is known of them is taken.
const LOOKS: usize = 64;

/// The least a direction leans from an axis, as a share of its length,
/// that is a lean. What is left of a direction once its part along the
/// axis is taken away is wrong by a few parts in 1e16 of its length by
/// rounding alone, and may then point any way, even along the axis: the
/// point of a disc's rim that way is one the disc does not have. A lean
/// of this much is several hundred thousand times that rounding, so its
/// rim is where it is said to be to a few millionths of the radius. A
/// lean of less is taken as none, and the disc's middle, which it does
/// have, is then short of its farthest point by no more than this share
/// of the radius.
const LEANS: f64 = 1e-10;

/// The space four corners span, as a share of the cube of how far the
/// farthest of them is, that is taken as none: rounding alone may give
/// nearly as much to four that lie flat. Which side of a face the fourth
/// is on is then not known, and they are not taken to hold anything
/// inside them.
const FLAT: f64 = 1e-12;

/// How near the depth said is to the deepest a tool's part goes, in
/// millimetres.
const DEPTH_WITHIN: f64 = 1e-5;

/// How far past a fixture, in millimetres, a part of the tool that goes
/// on up without end is followed.
const PAST: f64 = 1.0;

/// A solid that holds the part, in the part's frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Solid {
    /// A box about its `centre`, half as long as `half` says along each
    /// of three directions of unit length, square to one another.
    Box {
        centre: P3,
        along: [V3; 3],
        half: [f64; 3],
    },
    /// A cylinder from the centre of its base along a unit `axis`.
    Cylinder {
        base: P3,
        axis: V3,
        radius: f64,
        height: f64,
    },
}

impl Solid {
    /// The solid a blank's shape is when it is written in a frame that
    /// shares the part's origin and whose three axes point along `axes`
    /// in the part's frame: directions of unit length, square to one
    /// another.
    pub fn placed(shape: &Blank, axes: [V3; 3]) -> Solid {
        let turned = |v: V3| axes[0] * v.x + axes[1] * v.y + axes[2] * v.z;
        match shape {
            Blank::Box { min, max } => {
                let middle = (*min - P3::ORIGIN) * 0.5 + (*max - P3::ORIGIN) * 0.5;
                let size = *max - *min;
                Solid::Box {
                    centre: P3::ORIGIN + turned(middle),
                    along: axes,
                    half: [size.x * 0.5, size.y * 0.5, size.z * 0.5],
                }
            }
            Blank::Cylinder {
                base,
                axis,
                radius,
                height,
            } => Solid::Cylinder {
                base: P3::ORIGIN + turned(*base - P3::ORIGIN),
                axis: turned(*axis),
                radius: *radius,
                height: *height,
            },
        }
    }

    /// Signed distance to the solid, negative inside.
    pub fn distance(&self, p: P3) -> f64 {
        let gaps: [f64; 3] = match self {
            Solid::Box {
                centre,
                along,
                half,
            } => {
                let v = p - *centre;
                [0, 1, 2].map(|i| v.dot(along[i]).abs() - half[i])
            }
            Solid::Cylinder {
                base,
                axis,
                radius,
                height,
            } => {
                let v = p - *base;
                let h = v.dot(*axis);
                let rho = (v.dot(v) - h * h).max(0.0).sqrt();
                [rho - radius, (-h).max(h - height), f64::NEG_INFINITY]
            }
        };
        if gaps.iter().all(|g| *g <= 0.0) {
            gaps.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        } else {
            let out = gaps.map(|g| g.max(0.0));
            (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt()
        }
    }

    /// How far inside the solid its deepest point is.
    fn deepest(&self) -> f64 {
        match self {
            Solid::Box { half, .. } => half[0].min(half[1]).min(half[2]),
            Solid::Cylinder { radius, height, .. } => radius.min(height * 0.5),
        }
    }

    /// The centre of a ball that holds the solid, and its radius.
    fn ball(&self) -> (P3, f64) {
        match self {
            Solid::Box { centre, half, .. } => {
                let reach = half[0] * half[0] + half[1] * half[1] + half[2] * half[2];
                (*centre, reach.sqrt())
            }
            Solid::Cylinder {
                base,
                axis,
                radius,
                height,
            } => {
                let half = height * 0.5;
                (*base + *axis * half, (half * half + radius * radius).sqrt())
            }
        }
    }

    /// How far inside this solid the deepest point of another is, where
    /// that is deeper than `within`, and that point as nearly as it was
    /// found. Never more than is so.
    pub fn depth_of(&self, other: &Solid, within: f64) -> Option<(f64, P3)> {
        let whole = Shrunk {
            solid: other,
            by: 0.0,
        };
        depth_in(&whole, self, within)
    }

    /// Whether the two solids go deeper into one another than `within`.
    pub fn meets(&self, other: &Solid, within: f64) -> bool {
        if within >= self.deepest() {
            return false;
        }
        let less = Shrunk {
            solid: self,
            by: within,
        };
        let whole = Shrunk {
            solid: other,
            by: 0.0,
        };
        matches!(gap(&less, &whole), Gap::Meet(_))
    }
}

/// A convex solid, by the point of it farthest along a direction of any
/// length but none.
trait Convex {
    fn farthest(&self, along: V3) -> P3;
}

/// What is left of a solid when everything nearer its outside than `by`
/// is taken away. `by` is no more than the solid is deep.
struct Shrunk<'a> {
    solid: &'a Solid,
    by: f64,
}

/// The direction of unit length across `axis` that `along` leans toward,
/// if it leans.
fn across(along: V3, axis: V3) -> Option<V3> {
    let out = along - axis * along.dot(axis);
    if out.dot(out) <= LEANS * LEANS * along.dot(along) {
        return None;
    }
    out.unit()
}

impl Convex for Shrunk<'_> {
    fn farthest(&self, along: V3) -> P3 {
        match self.solid {
            Solid::Box {
                centre,
                along: sides,
                half,
            } => (0..3).fold(*centre, |p, i| {
                let reach = half[i] - self.by;
                let side = if along.dot(sides[i]) < 0.0 {
                    -reach
                } else {
                    reach
                };
                p + sides[i] * side
            }),
            Solid::Cylinder {
                base,
                axis,
                radius,
                height,
            } => {
                let up = if along.dot(*axis) > 0.0 {
                    height - self.by
                } else {
                    self.by
                };
                let end = *base + *axis * up;
                match across(along, *axis) {
                    Some(out) => end + out * (radius - self.by),
                    None => end,
                }
            }
        }
    }
}

/// A disc across an axis, made thicker all round by `round`.
#[derive(Debug, Clone, Copy)]
struct Disc {
    centre: P3,
    axis: V3,
    radius: f64,
    round: f64,
}

/// The least convex solid that holds these discs.
struct Hull(Vec<Disc>);

impl Convex for Hull {
    fn farthest(&self, along: V3) -> P3 {
        let toward = along.unit().unwrap_or(V3::X);
        let mut best: Option<(f64, P3)> = None;
        for disc in &self.0 {
            let rim = match across(toward, disc.axis) {
                Some(out) => disc.centre + out * disc.radius,
                None => disc.centre,
            };
            let p = rim + toward * disc.round;
            let far = (p - P3::ORIGIN).dot(toward);
            if best.is_none_or(|(most, _)| far > most) {
                best = Some((far, p));
            }
        }
        best.map_or(P3::ORIGIN, |(_, p)| p)
    }
}

/// How two convex solids stand to one another.
enum Gap {
    /// They meet, at this point of the first, which is of the second as
    /// well, as nearly as it was found.
    Meet(P3),
    /// They are apart.
    Apart,
}

/// A point of one solid less a point of another, with the first's.
#[derive(Clone, Copy)]
struct Corner {
    w: V3,
    on_first: P3,
}

/// How two convex solids stand to one another. Two that are never known
/// to be apart are taken to meet.
fn gap(first: &dyn Convex, second: &dyn Convex) -> Gap {
    let corner = |along: V3| {
        let on_first = first.farthest(along);
        Corner {
            w: on_first - second.farthest(-along),
            on_first,
        }
    };
    let mut held = vec![corner(V3::X)];
    let mut shares = vec![1.0];
    let mut v = held[0].w;
    let nearest = |held: &[Corner], shares: &[f64]| {
        let mut p = V3::new(0.0, 0.0, 0.0);
        for (corner, share) in held.iter().zip(shares) {
            p = p + (corner.on_first - P3::ORIGIN) * *share;
        }
        P3::ORIGIN + p
    };
    for _ in 0..LOOKS {
        let near = v.dot(v);
        if near <= MEET * MEET {
            return Gap::Meet(nearest(&held, &shares));
        }
        let next = corner(-v);
        // No point of the first less a point of the second is nearer
        // nothing, along `v`, than this.
        let short = v.dot(next.w);
        if short > 0.0 {
            return Gap::Apart;
        }
        held.push(next);
        let Some(found) = nearest_shares(&held) else {
            return Gap::Meet(nearest(&held, &shares_about(&held)));
        };
        let mut kept = Vec::with_capacity(4);
        let mut kept_shares = Vec::with_capacity(4);
        let mut to = V3::new(0.0, 0.0, 0.0);
        for (corner, share) in held.iter().zip(found) {
            if share > 0.0 {
                to = to + corner.w * share;
                kept.push(*corner);
                kept_shares.push(share);
            }
        }
        let nearer = to.dot(to) < near;
        (held, shares, v) = (kept, kept_shares, to);
        if !nearer {
            // The numbers have no more to give.
            break;
        }
    }
    Gap::Meet(nearest(&held, &shares))
}

/// The shares of up to four corners that make the point nearest nothing
/// of what they span, one for each corner, nought for a corner the point
/// does not rest on. `None` when four corners hold nothing inside them.
fn nearest_shares(held: &[Corner]) -> Option<Vec<f64>> {
    let w: Vec<V3> = held.iter().map(|c| c.w).collect();
    match w[..] {
        [_] => Some(vec![1.0]),
        [a, b] => Some(on_edge(a, b).to_vec()),
        [a, b, c] => Some(on_face(a, b, c).to_vec()),
        [a, b, c, d] => {
            let corners = [a, b, c, d];
            let far = corners.iter().map(|w| w.length()).fold(0.0, f64::max);
            let none = FLAT * far * far * far;
            let mut best: Option<(f64, [f64; 4])> = None;
            for left in 0..4 {
                let face: Vec<usize> = (0..4).filter(|i| *i != left).collect();
                let (p, q, r) = (corners[face[0]], corners[face[1]], corners[face[2]]);
                let normal = (q - p).cross(r - p);
                let nothing = -normal.dot(p);
                let fourth = normal.dot(corners[left] - p);
                // Nothing is on the fourth corner's side of this face, and
                // the four are not flat.
                if nothing * fourth > 0.0 && fourth.abs() > none {
                    continue;
                }
                let on = on_face(p, q, r);
                let at = p * on[0] + q * on[1] + r * on[2];
                let far = at.dot(at);
                if best.is_none_or(|(least, _)| far < least) {
                    let mut shares = [0.0; 4];
                    for (i, share) in face.iter().zip(on) {
                        shares[*i] = share;
                    }
                    best = Some((far, shares));
                }
            }
            best.map(|(_, shares)| shares.to_vec())
        }
        _ => None,
    }
}

/// The shares of four corners that hold nothing inside them that make
/// nothing: for each corner, how far nothing is from the face of the
/// other three, as a share of how far the corner is.
fn shares_about(held: &[Corner]) -> Vec<f64> {
    let far = |left: usize| {
        let mut face = (0..held.len()).filter(|i| *i != left).map(|i| held[i].w);
        let (Some(p), Some(q), Some(r)) = (face.next(), face.next(), face.next()) else {
            return 1.0;
        };
        let normal = (q - p).cross(r - p);
        -normal.dot(p) / normal.dot(held[left].w - p)
    };
    let shares: Vec<f64> = (0..held.len()).map(far).collect();
    let whole: f64 = shares.iter().sum();
    shares.iter().map(|share| share / whole).collect()
}

/// The shares of an edge's two ends that make its point nearest nothing.
fn on_edge(a: V3, b: V3) -> [f64; 2] {
    let ab = b - a;
    let long = ab.dot(ab);
    if long <= 0.0 {
        return [1.0, 0.0];
    }
    let t = (-a.dot(ab) / long).clamp(0.0, 1.0);
    [1.0 - t, t]
}

/// The shares of a face's three corners that make its point nearest
/// nothing.
fn on_face(a: V3, b: V3, c: V3) -> [f64; 3] {
    let (ab, ac) = (b - a, c - a);
    let (d1, d2) = (-ab.dot(a), -ac.dot(a));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let (d3, d4) = (-ab.dot(b), -ac.dot(b));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let t = d1 / (d1 - d3);
        return [1.0 - t, t, 0.0];
    }
    let (d5, d6) = (-ab.dot(c), -ac.dot(c));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let t = d2 / (d2 - d6);
        return [1.0 - t, 0.0, t];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let t = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - t, t];
    }
    let whole = va + vb + vc;
    if whole <= 0.0 || !whole.is_finite() {
        // The three are on one line: the nearest is on an edge.
        let edges = [
            (0, 1, on_edge(a, b)),
            (1, 2, on_edge(b, c)),
            (0, 2, on_edge(a, c)),
        ];
        let corners = [a, b, c];
        let mut best = (f64::INFINITY, [1.0, 0.0, 0.0]);
        for (i, j, on) in edges {
            let at = corners[i] * on[0] + corners[j] * on[1];
            if at.dot(at) < best.0 {
                let mut shares = [0.0; 3];
                (shares[i], shares[j]) = (on[0], on[1]);
                best = (at.dot(at), shares);
            }
        }
        return best.1;
    }
    let (v, w) = (vb / whole, vc / whole);
    [1.0 - v - w, v, w]
}

/// A ring of a tool's part: a disc across the tool axis at a height
/// above the tip, made thicker all round by `round`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ring {
    h: f64,
    radius: f64,
    round: f64,
}

/// A part of a tool as the least convex solid that holds its rings. For
/// a part whose outline turns inward that is more than the part.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    part: BodyPart,
    rings: Vec<Ring>,
    /// The radius the part goes on up at without end, where it has no
    /// top.
    open: Option<f64>,
}

/// The parts of a tool, from its tip up: what cuts, and each rod above
/// it that the tool states.
fn pieces_of(tool: &Silhouette) -> Vec<Piece> {
    let flat = |h: f64, radius: f64| Ring {
        h,
        radius,
        round: 0.0,
    };
    let mut rings = match tool {
        Silhouette::Flat { r, .. } => vec![flat(0.0, *r)],
        Silhouette::Cornered { r, corner, .. } => vec![Ring {
            h: *corner,
            radius: r - corner,
            round: *corner,
        }],
        Silhouette::Ball { r, .. } => vec![Ring {
            h: *r,
            radius: 0.0,
            round: *r,
        }],
        Silhouette::Pointed { r, point_len, .. } => {
            vec![flat(0.0, 0.0), flat(*point_len, *r)]
        }
        Silhouette::Profile { pts, .. }
        | Silhouette::Rounder { pts, .. }
        | Silhouette::Chamfer { pts, .. } => pts.iter().map(|p| flat(p.h, p.r)).collect(),
    };
    // A rod cuts up to where its flutes end, or where it goes into its
    // holder, or without end.
    let open = match tool {
        Silhouette::Flat { r, body }
        | Silhouette::Cornered { r, body, .. }
        | Silhouette::Ball { r, body }
        | Silhouette::Pointed { r, body, .. } => {
            let top = body.as_ref().and_then(|b| {
                b.shank
                    .map(|s| s.flute_top)
                    .or(b.holder.as_ref().map(|h| h.nose_face))
            });
            match top {
                Some(top) => {
                    rings.push(flat(top, *r));
                    None
                }
                None => Some(*r),
            }
        }
        _ => None,
    };
    let mut pieces = vec![Piece {
        part: BodyPart::Flutes,
        rings,
        open,
    }];
    for rung in rungs_of(tool).0 {
        let mut rings = vec![flat(rung.bottom, rung.radius)];
        rings.extend(rung.top.map(|top| flat(top, rung.radius)));
        pieces.push(Piece {
            part: rung.part,
            rings,
            open: rung.top.is_none().then_some(rung.radius),
        });
    }
    pieces
}

/// The poses a tool is stood at within the step that ends at `to`: where
/// the step begins and ends, and as many between as keep its axis from
/// turning more than [`TURN_STEP`] from one to the next. A path's first
/// step has the one pose.
fn stood(from: Option<&Pose>, to: &Pose) -> Vec<Pose> {
    let Some(from) = from else {
        return vec![*to];
    };
    let turn = from.axis.dot(to.axis).clamp(-1.0, 1.0).pacos().to_degrees();
    let pieces = (turn / TURN_STEP).ceil().max(1.0) as usize;
    (0..=pieces)
        .map(|k| match k {
            0 => *from,
            k if k == pieces => *to,
            k => between(from, to, k as f64 / pieces as f64),
        })
        .collect()
}

/// Follows `path` with every part of `tool`, its flutes, neck, shank and
/// holder, and reports where one went into a fixture. Every step is
/// followed, cut or reposition, and the first as the tool standing at
/// its pose: how it came there is no step of the path. Nothing shallower
/// than `tolerance`, in millimetres, is reported.
///
/// A touch names the fixture by its place in `fixtures`. Its depth is
/// how far inside the fixture the deepest point of the tool's part is,
/// to less than a micron and never more than that beyond what is so, and
/// its place a point of the part that is as deep in it, as nearly as one was
/// found. At most one is given for a step, a part of the tool and a
/// fixture.
///
/// Between two poses a part of the tool is the least convex solid that
/// holds it at both: where the tool's axis keeps its direction, just
/// what the part sweeps. A step that turns the axis is followed in
/// pieces of half a degree. A part whose outline turns inward, as a
/// corner rounder's does, is taken as the least convex solid that holds
/// it, so such a tool may be said to touch from as far off as its
/// outline is hollow.
///
/// A part the tool does not state is not followed, and
/// [`crate::check_body`] says which those are.
pub fn check_fixtures(
    fixtures: &[Solid],
    tool: &Silhouette,
    path: &Path,
    tolerance: f64,
) -> Result<Vec<Touch>, VerifyError> {
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err(VerifyError::Tolerance);
    }
    if fixtures.is_empty() {
        return Ok(Vec::new());
    }
    let pieces = pieces_of(tool);
    let widest = pieces
        .iter()
        .flat_map(|piece| {
            let rings = piece.rings.iter().map(|ring| ring.radius + ring.round);
            rings.chain(piece.open)
        })
        .fold(0.0, f64::max);
    let balls: Vec<(P3, f64)> = fixtures.iter().map(Solid::ball).collect();
    let mut found: BTreeMap<(usize, BodyPart, usize), (f64, P3)> = BTreeMap::new();
    for (step, to) in path.steps.iter().enumerate() {
        let from = step.checked_sub(1).map(|before| &path.steps[before].pose);
        let poses = stood(from, &to.pose);
        // A step that keeps its axis is two poses; one that turns it is
        // followed from each pose to the next.
        let moves: Vec<&[Pose]> = match poses.len() {
            1 => vec![&poses[..]],
            _ => poses.windows(2).collect(),
        };
        for ends in moves {
            for (at, fixture) in fixtures.iter().enumerate() {
                let (centre, reach) = balls[at];
                if clear_of(ends, centre, reach + widest) {
                    continue;
                }
                for piece in &pieces {
                    let Some(hull) = hull_of(piece, ends, centre, reach) else {
                        continue;
                    };
                    let Some((depth, place)) = depth_in(&hull, fixture, tolerance) else {
                        continue;
                    };
                    let entry = found
                        .entry((step, piece.part, at))
                        .or_insert((depth, place));
                    if depth > entry.0 {
                        *entry = (depth, place);
                    }
                }
            }
        }
    }
    Ok(found
        .into_iter()
        .map(|((step, part, fixture), (depth, at))| Touch {
            step,
            part,
            into: Touched::Fixture(fixture),
            at,
            depth,
        })
        .collect())
}

/// Whether a tool no wider than its parts are, moved between these
/// poses, stays farther than `reach` from a point: under its tip at both
/// poses, or, where its axis keeps its direction, farther across the
/// axis than that from the line its tip moves along.
fn clear_of(ends: &[Pose], centre: P3, reach: f64) -> bool {
    let up = |pose: &Pose| (centre - pose.tip).dot(pose.axis);
    if ends.iter().all(|pose| up(pose) < -reach) {
        return true;
    }
    let (first, last) = (&ends[0], &ends[ends.len() - 1]);
    if first.axis != last.axis {
        return false;
    }
    let flat = |v: V3| v - first.axis * v.dot(first.axis);
    let (to, along) = (flat(centre - first.tip), flat(last.tip - first.tip));
    let long = along.dot(along);
    let share = if long > 0.0 {
        (to.dot(along) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (to - along * share).length() > reach
}

/// A part of the tool between these poses, as near a fixture as may
/// matter: a part with no top is followed up to just past the ball that
/// holds the fixture. `None` where the part cannot reach that ball.
fn hull_of(piece: &Piece, ends: &[Pose], centre: P3, reach: f64) -> Option<Hull> {
    let mut rings = piece.rings.clone();
    if let Some(radius) = piece.open {
        let up = |pose: &Pose| (centre - pose.tip).dot(pose.axis);
        let top = ends.iter().map(up).fold(f64::NEG_INFINITY, f64::max) + reach + PAST;
        if rings.last().is_some_and(|last| top <= last.h) {
            return None;
        }
        rings.push(Ring {
            h: top,
            radius,
            round: 0.0,
        });
    }
    let discs: Vec<Disc> = ends
        .iter()
        .flat_map(|pose| {
            rings.iter().map(|ring| Disc {
                centre: pose.tip + pose.axis * ring.h,
                axis: pose.axis,
                radius: ring.radius,
                round: ring.round,
            })
        })
        .collect();
    // A ball about the first disc's centre that holds them all.
    let middle = discs.first()?.centre;
    let out = |disc: &Disc| (disc.centre - middle).length() + disc.radius + disc.round;
    let far = discs.iter().map(out).fold(0.0, f64::max);
    ((centre - middle).length() <= far + reach).then_some(Hull(discs))
}

/// How far into a fixture a convex solid goes, where that is deeper
/// than `tolerance`, and a point of it that is as deep: one of the solid
/// and of what is left of the fixture that far inside it.
fn depth_in(hull: &dyn Convex, fixture: &Solid, tolerance: f64) -> Option<(f64, P3)> {
    let most = fixture.deepest();
    let meets = |by: f64| match gap(hull, &Shrunk { solid: fixture, by }) {
        Gap::Meet(at) => Some(at),
        Gap::Apart => None,
    };
    if tolerance >= most {
        return None;
    }
    let mut place = meets(tolerance)?;
    if let Some(at) = meets(most) {
        return Some((most, at));
    }
    let (mut in_at, mut out_at) = (tolerance, most);
    while out_at - in_at > DEPTH_WITHIN {
        let half = 0.5 * (in_at + out_at);
        match meets(half) {
            Some(at) => (in_at, place) = (half, at),
            None => out_at = half,
        }
    }
    Some((in_at, place))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_path::{Contact, Motion, SetupId, Step, ToolId};
    use bedev_tool::{Kind, Tool};

    const TOLERANCE: f64 = 0.01;

    /// A jaw 40 by 20 by 30 whose side toward the tool is the plane
    /// x = 0 and whose top is z = 0.
    fn jaw() -> Solid {
        Solid::placed(
            &Blank::Box {
                min: P3::new(0.0, -10.0, -30.0),
                max: P3::new(40.0, 10.0, 0.0),
            },
            [V3::X, V3::Y, V3::Z],
        )
    }

    fn path(spots: &[(P3, bool)], axis: V3) -> Path {
        Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps: spots
                .iter()
                .map(|&(tip, cut)| Step {
                    pose: Pose { tip, axis },
                    motion: if cut {
                        Motion::Cut {
                            contact: Contact::Flank,
                            feed: 500.0,
                        }
                    } else {
                        Motion::Reposition
                    },
                })
                .collect(),
        }
    }

    /// An endmill 10 across with flutes 12 long, a shank 16 across and a
    /// holder 40 across from 30 above its tip.
    fn held() -> Silhouette {
        Silhouette::of(&Tool {
            flute_len: Some(12.0),
            shank_dia: Some(16.0),
            stickout: Some(30.0),
            holder_nose_dia: Some(40.0),
            ..Tool::new(Kind::Endmill, 10.0)
        })
    }

    fn check(fixtures: &[Solid], tool: &Silhouette, path: &Path) -> Vec<Touch> {
        check_fixtures(fixtures, tool, path, TOLERANCE).expect("checked")
    }

    /// A pass along the jaw's side, 5 below its top, with the tool's
    /// side `clear` from it.
    fn beside(clear: f64, cut: bool) -> Path {
        let x = -5.0 - clear;
        path(
            &[
                (P3::new(x, -30.0, -5.0), false),
                (P3::new(x, 30.0, -5.0), cut),
            ],
            V3::Z,
        )
    }

    #[test]
    fn flutes_that_pass_clear_of_a_jaw_are_clean_and_ones_that_go_in_are_found() {
        for cut in [true, false] {
            assert_eq!(check(&[jaw()], &held(), &beside(0.02, cut)), vec![]);
            let found = check(&[jaw()], &held(), &beside(-0.02, cut));
            let [touch] = found[..] else {
                panic!("{found:?}");
            };
            assert_eq!(
                (touch.step, touch.part, touch.into),
                (1, BodyPart::Flutes, Touched::Fixture(0))
            );
            assert!((touch.depth - 0.02).abs() < 1e-4, "{touch:?}");
            // The deepest point is on the tool's side, in the jaw.
            assert!((touch.at.x - 0.02).abs() < 1e-3, "{touch:?}");
            assert!(touch.at.y.abs() <= 10.0 + 1e-6 && touch.at.z <= 1e-6);
        }
        // Nothing is found shallower than the tolerance.
        assert_eq!(check(&[jaw()], &held(), &beside(-0.005, true)), vec![]);
        assert_eq!(
            check_fixtures(&[jaw()], &held(), &beside(0.0, true), 0.0),
            Err(VerifyError::Tolerance)
        );
        assert_eq!(check(&[], &held(), &beside(-1.0, true)), vec![]);
    }

    #[test]
    fn each_part_of_the_tool_is_found_by_its_name() {
        // The tip far enough below the jaw's top for each part in turn,
        // each as near the jaw's side as clears the part under it.
        for (x, z, part) in [
            (-7.0, -20.0, BodyPart::Shank),
            (-19.0, -35.0, BodyPart::Holder),
        ] {
            let spots = [(P3::new(x, -30.0, z), false), (P3::new(x, 30.0, z), true)];
            let found = check(&[jaw()], &held(), &path(&spots, V3::Z));
            let parts: Vec<BodyPart> = found.iter().map(|t| t.part).collect();
            assert_eq!(parts, vec![part], "{found:?}");
            assert!((found[0].depth - 1.0).abs() < 1e-4, "{found:?}");
        }
        // A neck narrower than the flutes clears where a shank would not.
        let necked = Silhouette::of(&Tool {
            flute_len: Some(3.0),
            neck_dia: Some(6.0),
            neck_len: Some(40.0),
            ..Tool::new(Kind::TSlotCutter, 20.0)
        });
        let under = [
            (P3::new(-4.0, -30.0, -34.0), false),
            (P3::new(-4.0, 30.0, -34.0), true),
        ];
        // The disc goes 6 under the jaw and the neck stands 1 off its
        // side.
        assert_eq!(check(&[jaw()], &necked, &path(&under, V3::Z)), vec![]);
        let nearer = [
            (P3::new(-2.5, -30.0, -34.0), false),
            (P3::new(-2.5, 30.0, -34.0), true),
        ];
        let found = check(&[jaw()], &necked, &path(&nearer, V3::Z));
        let [touch] = found[..] else {
            panic!("{found:?}");
        };
        assert_eq!(touch.part, BodyPart::Neck);
        assert!((touch.depth - 0.5).abs() < 1e-4, "{touch:?}");
    }

    #[test]
    fn a_tool_that_stands_in_a_fixture_at_its_first_pose_is_found_at_the_first_step() {
        let spots = [(P3::new(20.0, 0.0, -10.0), false)];
        let found = check(&[jaw()], &held(), &path(&spots, V3::Z));
        assert!(found.iter().all(|t| t.step == 0), "{found:?}");
        let flutes = found.iter().find(|t| t.part == BodyPart::Flutes);
        // The jaw is 20 wide, so nothing is deeper in it than 10.
        assert!((flutes.expect("found").depth - 10.0).abs() < 1e-4);
    }

    #[test]
    fn a_round_end_is_judged_as_round() {
        let ball = Silhouette::of(&Tool::new(Kind::Ballmill, 10.0));
        // The ball's centre 5 above the jaw's top edge and 4 out from
        // its side: its nearest point is 6.403 from the edge.
        let over = |out: f64, up: f64| {
            let spots = [
                (P3::new(-out, -30.0, up - 5.0), false),
                (P3::new(-out, 30.0, up - 5.0), true),
            ];
            check(&[jaw()], &ball, &path(&spots, V3::Z))
        };
        assert_eq!(over(4.0, 5.0), vec![]);
        // A flat end of that radius would be 1 into the jaw's top edge.
        assert_eq!(over(4.0, 3.1), vec![]);
        let found = over(3.0, 3.9);
        assert_eq!(found.len(), 1, "{found:?}");
        let deep = 5.0 - (3.0_f64 * 3.0 + 3.9 * 3.9).sqrt();
        // The edge is a corner of the jaw: no point of the ball is as
        // deep in the jaw as the ball is past the edge.
        assert!(found[0].depth > TOLERANCE && found[0].depth <= deep + 1e-6);
    }

    #[test]
    fn a_touch_is_the_same_wherever_the_jaw_and_the_path_are_turned_together() {
        // Any three directions square to one another.
        let u = V3::new(0.6, 0.8, 0.0);
        let w = V3::new(-0.48, 0.36, 0.8);
        let v = w.cross(u);
        let turn = |p: V3| u * p.x + v * p.y + w * p.z;
        let block = Blank::Box {
            min: P3::new(0.0, -10.0, -30.0),
            max: P3::new(40.0, 10.0, 0.0),
        };
        let turned_jaw = Solid::placed(&block, [u, v, w]);
        for clear in [0.02, -0.02, -1.5] {
            let straight = beside(clear, true);
            let mut turned = straight.clone();
            for step in &mut turned.steps {
                step.pose = Pose {
                    tip: P3::ORIGIN + turn(step.pose.tip - P3::ORIGIN),
                    axis: turn(step.pose.axis),
                };
            }
            let was = check(&[jaw()], &held(), &straight);
            let is = check(std::slice::from_ref(&turned_jaw), &held(), &turned);
            assert_eq!(was.len(), is.len(), "{clear}");
            for (was, is) in was.iter().zip(&is) {
                assert_eq!((was.step, was.part, was.into), (is.step, is.part, is.into));
                assert!((was.depth - is.depth).abs() < 1e-4, "{was:?} {is:?}");
                let moved = P3::ORIGIN + turn(was.at - P3::ORIGIN);
                assert!((moved - is.at).length() < 0.05, "{was:?} {is:?}");
            }
        }
    }

    #[test]
    fn a_step_that_turns_the_axis_is_followed_through_the_turn() {
        // A tool that leans over the jaw's top between two poses that
        // both stand clear of it.
        let rod = Silhouette::of(&Tool {
            flute_len: Some(60.0),
            ..Tool::new(Kind::Endmill, 4.0)
        });
        let lean = |x: f64| V3::new(x, 0.0, 1.0).unit().expect("a direction");
        let tip = P3::new(-30.0, 0.0, -20.0);
        let step = |axis: V3, cut: bool| Step {
            pose: Pose { tip, axis },
            motion: if cut {
                Motion::Cut {
                    contact: Contact::Flank,
                    feed: 500.0,
                }
            } else {
                Motion::Reposition
            },
        };
        let swing = |to: f64| Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps: vec![step(lean(0.0), false), step(lean(to), true)],
        };
        // Leaning 45 degrees the tool's side passes 5.9 from the jaw's
        // top edge.
        assert_eq!(check(&[jaw()], &rod, &swing(1.0)), vec![]);
        // Leaning past the edge, 60 long, it comes down on the jaw.
        let found = check(&[jaw()], &rod, &swing(4.0));
        // The flutes, and the shank that goes on up from them.
        let parts: Vec<BodyPart> = found.iter().map(|t| t.part).collect();
        assert_eq!(parts, vec![BodyPart::Flutes, BodyPart::Shank]);
        assert!(found.iter().all(|t| t.step == 1));
        let turns = stood(Some(&swing(4.0).steps[0].pose), &swing(4.0).steps[1].pose);
        assert_eq!(turns.len(), 153);
    }

    #[test]
    fn a_round_fixture_is_judged_as_round() {
        // A chuck 100 across and 40 high whose top is z = 0.
        let chuck = Solid::Cylinder {
            base: P3::new(0.0, 0.0, -40.0),
            axis: V3::Z,
            radius: 50.0,
            height: 40.0,
        };
        let pass = |from_centre: f64| {
            // Along a line that comes that near the chuck's axis.
            let spots = [
                (P3::new(-80.0, from_centre, -5.0), false),
                (P3::new(80.0, from_centre, -5.0), true),
            ];
            check(std::slice::from_ref(&chuck), &held(), &path(&spots, V3::Z))
        };
        assert_eq!(pass(55.02), vec![]);
        let found = pass(54.98);
        let [touch] = found[..] else {
            panic!("{found:?}");
        };
        assert_eq!(touch.part, BodyPart::Flutes);
        assert!((touch.depth - 0.02).abs() < 1e-4, "{touch:?}");
        assert!((chuck.distance(touch.at) + 0.02).abs() < 1e-3, "{touch:?}");
    }

    #[test]
    fn a_touch_is_at_a_point_of_the_tools_part_as_deep_in_the_fixture_as_it_says() {
        let unit = |x: f64, y: f64, z: f64| V3::new(x, y, z).unit().expect("a direction");
        let block = |w: f64, l: f64, h: f64| Blank::Box {
            min: P3::new(-0.5 * w, -0.5 * l, -0.5 * h),
            max: P3::new(0.5 * w, 0.5 * l, 0.5 * h),
        };
        let upright = [V3::X, V3::Y, V3::Z];
        let (u, w) = (V3::new(0.6, 0.8, 0.0), V3::new(-0.48, 0.36, 0.8));
        let round = |axis: V3, radius: f64, height: f64| Solid::Cylinder {
            base: P3::ORIGIN + axis * (-0.5 * height),
            axis,
            radius,
            height,
        };
        let fixtures = [
            Solid::placed(&block(300.0, 300.0, 8.0), upright),
            Solid::placed(&block(300.0, 300.0, 8.0), [u, w.cross(u), w]),
            Solid::placed(&block(300.0, 8.0, 300.0), upright),
            Solid::placed(&block(8.0, 8.0, 8.0), upright),
            round(V3::Z, 150.0, 8.0),
            round(V3::X, 5.0, 60.0),
            round(w, 5.0, 60.0),
        ];
        // Each part of the tool as the rod it is.
        let (tool, top) = (held(), 1000.0);
        let rod = |part: BodyPart, pose: &Pose| {
            let (radius, from, to) = match part {
                BodyPart::Flutes => (5.0, 0.0, 12.0),
                BodyPart::Shank => (8.0, 12.0, 30.0),
                BodyPart::Holder => (20.0, 30.0, top),
                other => panic!("{other:?}"),
            };
            Solid::Cylinder {
                base: pose.tip + pose.axis * from,
                axis: pose.axis,
                radius,
                height: to - from,
            }
        };
        let axes = [
            V3::Z,
            unit(1.0, 0.0, 2.0),
            unit(-1.0, 3.0, 1.0),
            unit(2.0, 1.0, -1.0),
        ];
        let tips = [
            P3::new(0.0, 0.0, -20.0),
            P3::new(3.0, -2.0, 0.0),
            P3::new(-60.0, 45.0, -1.5),
            P3::new(-6.0, 5.0, 3.0),
            P3::new(2.0, 7.0, -33.0),
        ];
        let mut seen = 0;
        for (at, fixture) in fixtures.iter().enumerate() {
            for axis in axes {
                for (first, tip) in tips.iter().enumerate() {
                    let to = tips[(first + 1) % tips.len()];
                    let spots = [(*tip, false), (to, false)];
                    let made = path(&spots, axis);
                    for touch in check(std::slice::from_ref(fixture), &tool, &made) {
                        let of = format!("fixture {at}, axis {axis:?}, tip {tip:?}: {touch:?}");
                        seen += 1;
                        // As deep in the fixture as is said.
                        let inside = -fixture.distance(touch.at);
                        assert!(inside >= touch.depth - 1e-3, "{inside}: {of}");
                        // On the part, at a place the step takes it to:
                        // its own pose for a path's first. How far the
                        // point is from a part that goes straight falls
                        // and then rises.
                        let off = |share: f64| {
                            let tip = *tip + (to - *tip) * share;
                            rod(touch.part, &Pose { tip, axis }).distance(touch.at)
                        };
                        let (mut low, mut high) = (0.0, f64::from(u8::from(touch.step > 0)));
                        for _ in 0..80 {
                            let third = (high - low) / 3.0;
                            if off(low + third) <= off(high - third) {
                                high -= third;
                            } else {
                                low += third;
                            }
                        }
                        let off = off(low).min(off(high));
                        assert!(off <= TOLERANCE, "{off}: {of}");
                    }
                }
            }
        }
        assert!(seen > 200, "{seen}");
    }

    #[test]
    fn a_leaning_holder_goes_no_deeper_into_a_rods_end_than_its_own_end_does() {
        // A rod 10 across along x, from -30 to 30, under a holder whose
        // end face passes just over the end of the rod's axis.
        let rod = Solid::Cylinder {
            base: P3::new(-30.0, 0.0, 0.0),
            axis: V3::X,
            radius: 5.0,
            height: 60.0,
        };
        let axis = V3::new(1.0, 0.0, 2.0).unit().expect("a direction");
        let spots = [(P3::new(0.0, 0.0, -20.0), false)];
        let found = check(&[rod], &held(), &path(&spots, axis));
        let holder = found.iter().find(|t| t.part == BodyPart::Holder);
        // The end face is the plane x + 2 (z + 20) = 30 root 5. A point of
        // it over the axis is 5 - z from the rod's side and 30 - x from
        // its end, and is deepest where the two are the same.
        let deep = (80.0 - 30.0 * 5.0_f64.sqrt()) / 3.0;
        let depth = holder.expect("found").depth;
        assert!((depth - deep).abs() < 2e-5, "{depth} {deep}");
    }

    #[test]
    fn an_end_flat_or_all_but_flat_to_a_face_is_found_as_deep_as_it_is_driven() {
        let (u, w) = (V3::new(0.6, 0.8, 0.0), V3::new(-0.48, 0.36, 0.8));
        let v = w.cross(u);
        let block = Blank::Box {
            min: P3::new(-20.0, -20.0, -20.0),
            max: P3::new(20.0, 20.0, 20.0),
        };
        let bar = Solid::Cylinder {
            base: P3::ORIGIN + w * -20.0,
            axis: w,
            radius: 20.0,
            height: 40.0,
        };
        // Every way out of the block square to a face, and out of the bar
        // along its axis and across it, comes out 20 from the middle.
        for fixture in [Solid::placed(&block, [u, v, w]), bar] {
            for (out, aside) in [(u, v), (v, w), (w, u), (-u, w), (-v, u), (-w, v)] {
                for lean in [0.0, 1e-12, 1e-10, 1e-8, 1e-6] {
                    let axis = (out + aside * lean).unit().expect("a direction");
                    for deep in [-0.02, 0.005, 0.02, 0.5, 3.0] {
                        let spots = [(P3::ORIGIN + out * (20.0 - deep), false)];
                        let made = path(&spots, axis);
                        let found = check(std::slice::from_ref(&fixture), &held(), &made);
                        let of = format!("{out:?} {lean} {deep}: {found:?}");
                        if deep < TOLERANCE {
                            assert_eq!(found, vec![], "{of}");
                            continue;
                        }
                        assert_eq!(found.len(), 1, "{of}");
                        assert_eq!(found[0].part, BodyPart::Flutes, "{of}");
                        assert!((found[0].depth - deep).abs() < 3e-5, "{of}");
                        // The point is on the tool's end face, or behind
                        // it, and that deep in the fixture.
                        let at = found[0].at - spots[0].0;
                        let up = at.dot(axis);
                        assert!((at - axis * up).length() < 5.0 + 1e-3, "{of}");
                        assert!(up > -1e-3, "{of}");
                        let inside = -fixture.distance(found[0].at);
                        assert!(inside > deep - 1e-3, "{of}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_holder_that_lies_all_but_flat_on_a_wide_plate_touches_it_where_both_are() {
        // A plate 300 square and 8 thick, and a holder that comes 0.7
        // into its top with its side, leaning from it by about a ten
        // millionth: the corners the search holds lie all but flat.
        let (u, w) = (V3::new(0.6, 0.8, 0.0), V3::new(-0.48, 0.36, 0.8));
        let block = Blank::Box {
            min: P3::new(-150.0, -150.0, -4.0),
            max: P3::new(150.0, 150.0, 4.0),
        };
        let plate = Solid::placed(&block, [u, w.cross(u), w]);
        let tip = P3::new(122.70000009543911, 119.60000262470061, 19.800001997958486);
        let leans = V3::new(
            -0.6400000028920944,
            0.47999992046361806,
            -0.6000000605441965,
        );
        let axis = leans.unit().expect("a direction");
        let spots = [(tip, false)];
        let found = check(std::slice::from_ref(&plate), &held(), &path(&spots, axis));
        let holder = found.iter().find(|t| t.part == BodyPart::Holder);
        let touch = holder.expect("found");
        assert!((touch.depth - 0.7).abs() < 1e-3, "{touch:?}");
        assert!(-plate.distance(touch.at) > touch.depth - 1e-3, "{touch:?}");
        let up = (touch.at - tip).dot(axis);
        let out = (touch.at - tip - axis * up).length();
        assert!(up > 30.0 - 1e-3 && out < 20.0 + 1e-3, "{touch:?}");
    }

    #[test]
    fn solids_that_go_into_one_another_meet_and_ones_that_touch_do_not() {
        let block = |from: f64| {
            Solid::placed(
                &Blank::Box {
                    min: P3::new(from, 0.0, 0.0),
                    max: P3::new(from + 10.0, 10.0, 10.0),
                },
                [V3::X, V3::Y, V3::Z],
            )
        };
        assert!(!block(0.0).meets(&block(10.0), 0.001));
        assert!(!block(0.0).meets(&block(9.9995), 0.001));
        assert!(block(0.0).meets(&block(9.99), 0.001));
        assert!(block(0.0).meets(&block(2.0), 0.001));
        assert!(!block(0.0).meets(&block(20.0), 0.001));
    }

    #[test]
    fn the_distance_to_a_solid_is_its_own_whichever_way_it_is_turned() {
        let block = Blank::Box {
            min: P3::new(-1.0, -2.0, -3.0),
            max: P3::new(1.0, 2.0, 3.0),
        };
        let straight = Solid::placed(&block, [V3::X, V3::Y, V3::Z]);
        for p in [
            P3::new(0.0, 0.0, 0.0),
            P3::new(3.0, 0.0, 0.0),
            P3::new(4.0, 6.0, 3.0),
            P3::new(0.5, -1.0, 2.5),
        ] {
            assert!((straight.distance(p) - block.distance(p)).abs() < 1e-12);
        }
        // Turned a quarter about z, its x is the part's y.
        let turned = Solid::placed(&block, [V3::Y, -V3::X, V3::Z]);
        assert!((turned.distance(P3::new(0.0, 3.0, 0.0)) - 2.0).abs() < 1e-12);
        assert!((turned.distance(P3::new(3.0, 0.0, 0.0)) - 1.0).abs() < 1e-12);
    }
}
