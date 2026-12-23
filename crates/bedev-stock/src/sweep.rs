//! The solid a tool's cutting part sweeps in one step of a path, as a signed
//! distance: negative inside the sweep, positive outside.
//!
//! A tool is a solid of revolution about its axis, so whether a point is in
//! it depends on two numbers: how far the point stands from the axis, and
//! how high it stands along it. A step that keeps one axis is measured in a
//! frame built on that axis, where the step is a straight line with a run
//! across the axis and a rise along it:
//!
//! - no run: the tool moves along its own axis, and the sweep is the tool
//!   at its lowest with its top lifted by the travel. A cutter that gets
//!   narrower going up leaves an undercut that this would fill, so it is
//!   measured as a step with both run and rise
//! - no rise: the sweep is the tool's outline carried along the run
//! - both: the sign is exact and the magnitude is a bound from sampled
//!   instances that never overstates on either side
//!
//! A step that turns the axis is sampled along the turn. Its distance
//! understates by at most the stamp's `eps`, and a point closer than that
//! to the outside of the sweep reads as outside.
//!
//! Every distance here is 1-Lipschitz, which the octree's culling leans on.

use bedev_math::{Portable as _, P3, V3};
use bedev_path::Pose;
use bedev_tool::{Pt, Silhouette};
use std::sync::Arc;

/// Below this run a step moves along the axis; below this rise it moves
/// across it. A classification guard, far under any distance that matters.
const PATH_EPS: f64 = 1e-9;

/// Two axes closer than this are one axis.
pub(crate) const AXIS_EPS: f64 = 1e-12;

/// Instances sampled along a step with both run and rise, ends included.
const SLOPE_SAMPLES: usize = 9;

/// More than what `least_along` may miss and rounding puts into a
/// distance, in millimetres.
const SEARCH_SLACK: f64 = 1e-5;

/// The most intervals a turning step is sampled at.
const MAX_TURN_INTERVALS: f64 = 4096.0;

fn dist2d(px: f64, py: f64, qx: f64, qy: f64) -> f64 {
    (px - qx).phypot(py - qy)
}

fn dist2d_seg(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let (ex, ey) = (bx - ax, by - ay);
    let len2 = ex * ex + ey * ey;
    let t = if len2 > 0.0 {
        (((px - ax) * ex + (py - ay) * ey) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist2d(px, py, ax + t * ex, ay + t * ey)
}

fn dist3d_seg(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let e = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len2 = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1] + (p[2] - a[2]) * e[2]) / len2)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = [a[0] + t * e[0], a[1] + t * e[1], a[2] + t * e[2]];
    let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// How wide an outline's cross-section is `h` above the tip, with its top
/// cap lifted by `lift`.
fn meridian_r(pts: &[Pt], lift: f64, h: f64) -> f64 {
    let top = pts[pts.len() - 1];
    if h > top.h {
        return if h <= top.h + lift { top.r } else { 0.0 };
    }
    if h < 0.0 {
        return 0.0;
    }
    if h <= pts[0].h {
        return pts[0].r;
    }
    for pair in pts.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        if h <= hi.h {
            return lo.r + (hi.r - lo.r) * (h - lo.h) / (hi.h - lo.h);
        }
    }
    top.r
}

/// Signed distance from `(rho, h)` to an outline's cross-section. The
/// boundary is walked from the axis along the tip disc, up the outline,
/// up the lifted cap and back to the axis. The axis itself is inside the
/// solid of revolution and is no wall of it.
fn meridian_d(pts: &[Pt], lift: f64, rho: f64, h: f64) -> f64 {
    let top = pts[pts.len() - 1];
    let cap_h = top.h + lift;
    let mut best = dist2d_seg(rho, h, 0.0, 0.0, pts[0].r, 0.0);
    let mut prev = (pts[0].r, 0.0);
    for p in pts.iter().filter(|p| p.h > 0.0) {
        best = best.min(dist2d_seg(rho, h, prev.0, prev.1, p.r, p.h));
        prev = (p.r, p.h);
    }
    if lift > 0.0 {
        best = best.min(dist2d_seg(rho, h, prev.0, prev.1, top.r, cap_h));
        prev = (top.r, cap_h);
    }
    best = best.min(dist2d_seg(rho, h, prev.0, prev.1, 0.0, cap_h));
    let inside = h >= 0.0 && h <= cap_h && rho <= meridian_r(pts, lift, h);
    if inside {
        -best
    } else {
        best
    }
}

/// Whether the local point `p` is inside the sweep of an outline along the
/// step `t * e`, `t` in [0, 1], where `e` has a run along the first axis
/// and a rise along the third. Exact.
///
/// Over one segment of the outline the height above the tip is linear in
/// `t`, so the segment is the active one on an interval of `t` and its
/// radius is linear there. Membership on that interval is one quadratic,
/// whose least value is at an end of the interval or at its vertex.
fn outline_slope_inside(p: [f64; 3], e: [f64; 3], pts: &[Pt]) -> bool {
    let a_xy = e[0] * e[0] + e[1] * e[1];
    let b_xy = p[0] * e[0] + p[1] * e[1];
    let c_xy = p[0] * p[0] + p[1] * p[1];
    let h0 = p[2];
    let ez = e[2];

    let n = pts.len();
    // An outline that starts above the tip plane has the tip disc's column
    // under its first point.
    let bottom = pts[0].h > 0.0;
    let bands = if bottom { n } else { n - 1 };
    for k in 0..bands {
        let (h_lo, h_hi, r_lo, r_hi) = match (bottom, k) {
            (true, 0) => (0.0, pts[0].h, pts[0].r, pts[0].r),
            (true, k) => (pts[k - 1].h, pts[k].h, pts[k - 1].r, pts[k].r),
            (false, k) => (pts[k].h, pts[k + 1].h, pts[k].r, pts[k + 1].r),
        };
        if h_hi <= h_lo {
            // A radial step has no height, and its neighbours bound it.
            continue;
        }
        let (mut lo, mut hi) = if ez.abs() <= PATH_EPS {
            if h0 < h_lo || h0 > h_hi {
                continue;
            }
            (0.0, 1.0)
        } else {
            let (t_a, t_b) = ((h0 - h_lo) / ez, (h0 - h_hi) / ez);
            (t_a.min(t_b), t_a.max(t_b))
        };
        lo = lo.max(0.0);
        hi = hi.min(1.0);
        if lo > hi {
            continue;
        }
        let slope = (r_hi - r_lo) / (h_hi - h_lo);
        let alpha = r_lo + slope * (h0 - h_lo);
        let beta = -slope * ez;
        let (qp, qq, qr) = (
            a_xy - beta * beta,
            -2.0 * (b_xy + alpha * beta),
            c_xy - alpha * alpha,
        );
        let g = |t: f64| qp * t * t + qq * t + qr;
        if g(lo) <= 0.0 || g(hi) <= 0.0 {
            return true;
        }
        if qp > 0.0 {
            let vertex = -qq / (2.0 * qp);
            if vertex > lo && vertex < hi && g(vertex) <= 0.0 {
                return true;
            }
        }
    }
    false
}

/// Signed distance to a region across the axis extended from a floor up
/// without end, given the signed distance to the region and how far the
/// point is below the floor. Exact: the outside corner is the region's rim
/// at the floor.
fn rod_d(plan_d: f64, below: f64) -> f64 {
    if plan_d > 0.0 && below > 0.0 {
        plan_d.phypot(below)
    } else {
        plan_d.max(below)
    }
}

/// `rod_d` with a ceiling: `above` is how far the point is above it. The
/// two gaps cannot both be positive, so the greater is the live one.
fn rod_d_capped(plan_d: f64, below: f64, above: f64) -> f64 {
    let dz = below.max(above);
    if plan_d > 0.0 && dz > 0.0 {
        plan_d.phypot(dz)
    } else {
        plan_d.max(dz)
    }
}

/// The least of `of` over [0, 1], for a function that falls and then
/// rises, and how far it may be over the true least of a function that
/// changes no faster than the distance a step travels, in millimetres,
/// for a step as long as any machine's.
///
/// The distance to a solid with no hollow, read from a point while the
/// solid moves along a line, is such a function.
fn least_along(of: impl Fn(f64) -> f64) -> (f64, f64) {
    const GOLDEN: f64 = 0.618_033_988_749_894_9;
    let (mut lo, mut hi) = (0.0, 1.0);
    let mut a = hi - GOLDEN * (hi - lo);
    let mut b = lo + GOLDEN * (hi - lo);
    let (mut at_a, mut at_b) = (of(a), of(b));
    let mut least = of(lo).min(of(hi)).min(at_a).min(at_b);
    for _ in 0..52 {
        if at_a <= at_b {
            (hi, b, at_b) = (b, a, at_a);
            a = hi - GOLDEN * (hi - lo);
            at_a = of(a);
            least = least.min(at_a);
        } else {
            (lo, a, at_a) = (a, b, at_b);
            b = lo + GOLDEN * (hi - lo);
            at_b = of(b);
            least = least.min(at_b);
        }
    }
    (least, 1e-6)
}

/// The least of `at` over the whole numbers from nought to `last`, for a
/// function that changes by no more than `rate` from one to the next, give
/// or take `slack`.
///
/// Between two of them it is no less than the mean of what it is there
/// less half of what it may change by from the one to the other, so where
/// that is no less than the least found none of those between is asked.
fn least_of(last: usize, rate: f64, slack: f64, at: &dyn Fn(usize) -> f64) -> f64 {
    fn between(
        (a, at_a): (usize, f64),
        (b, at_b): (usize, f64),
        bound: &dyn Fn(f64, usize) -> f64,
        at: &dyn Fn(usize) -> f64,
        least: f64,
    ) -> f64 {
        if b - a < 2 || bound(at_a + at_b, b - a) >= least {
            return least;
        }
        let middle = a + (b - a) / 2;
        let half = (middle, at(middle));
        let least = between((a, at_a), half, bound, at, least.min(half.1));
        between(half, (b, at_b), bound, at, least)
    }
    let ends = (at(0), at(last));
    let bound = |sum: f64, apart: usize| 0.5 * (sum - apart as f64 * rate) - slack;
    between((0, ends.0), (last, ends.1), &bound, at, ends.0.min(ends.1))
}

/// The part of a tool that removes material, measured from its reference
/// point on the axis: the tip, or a ball's centre.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Cutter {
    /// A rod of radius `r`, flat or ball ended. `corner` is the radius of
    /// the round between a flat end and the side, nothing when the corner
    /// is sharp, and no more than the height of the cap. `cap` is the height above
    /// the reference point at which it stops cutting; without one it cuts
    /// as far up as it reaches. `base` is how far above the tip its foot
    /// stands: nothing for a cutter, and the height a rung of the tool's
    /// body begins at.
    Rod {
        r: f64,
        ball: bool,
        corner: f64,
        cap: Option<f64>,
        base: f64,
    },
    /// An outline of points sorted by height, cutting up to its top point.
    Outline { pts: Vec<Pt> },
}

impl Cutter {
    pub(crate) fn of(tool: &Silhouette) -> Cutter {
        match tool {
            Silhouette::Flat { r, .. } => Cutter::Rod {
                r: *r,
                ball: false,
                corner: 0.0,
                cap: tool.cutting_top(),
                base: 0.0,
            },
            Silhouette::Cornered { r, corner, .. } => Cutter::Rod {
                r: *r,
                ball: false,
                corner: *corner,
                cap: tool.cutting_top(),
                base: 0.0,
            },
            Silhouette::Ball { r, .. } => Cutter::Rod {
                r: *r,
                ball: true,
                corner: 0.0,
                cap: tool.cutting_top().map(|top| top - r),
                base: 0.0,
            },
            // The cone of the point, and the rod above it as far as it
            // cuts.
            Silhouette::Pointed { r, point_len, .. } => {
                let mut pts = vec![
                    Pt { r: 0.0, h: 0.0 },
                    Pt {
                        r: *r,
                        h: *point_len,
                    },
                ];
                pts.extend(
                    tool.cutting_top()
                        .filter(|top| top > point_len)
                        .map(|top| Pt { r: *r, h: top }),
                );
                Cutter::Outline { pts }
            }
            Silhouette::Profile { pts, .. }
            | Silhouette::Rounder { pts, .. }
            | Silhouette::Chamfer { pts, .. } => Cutter::Outline { pts: pts.clone() },
        }
    }

    /// A flat-ended rod of radius `r` that stands from `bottom` above the
    /// tip to `top` above it, or without end.
    pub(crate) fn rung(r: f64, bottom: f64, top: Option<f64>) -> Cutter {
        Cutter::Rod {
            r,
            ball: false,
            corner: 0.0,
            cap: top.map(|top| top - bottom),
            base: bottom,
        }
    }

    /// How far the reference point stands above the tip.
    fn offset(&self) -> f64 {
        match self {
            Cutter::Rod { base, .. } => base + self.nose(),
            Cutter::Outline { .. } => 0.0,
        }
    }

    /// How far the cutter reaches below its reference point.
    fn nose(&self) -> f64 {
        match self {
            Cutter::Rod { r, ball: true, .. } => *r,
            _ => 0.0,
        }
    }

    /// The widest the cutting part gets.
    fn radius(&self) -> f64 {
        match self {
            Cutter::Rod { r, .. } => *r,
            Cutter::Outline { pts } => pts.iter().map(|p| p.r).fold(0.0, f64::max),
        }
    }

    /// The height above the reference point at which cutting stops.
    fn top(&self) -> Option<f64> {
        match self {
            Cutter::Rod { cap, .. } => *cap,
            Cutter::Outline { pts } => Some(pts[pts.len() - 1].h),
        }
    }

    /// Whether the cutting part gets narrower going up anywhere.
    fn narrows(&self) -> bool {
        match self {
            Cutter::Rod { .. } => false,
            Cutter::Outline { pts } => pts.windows(2).any(|w| w[1].r < w[0].r - 1e-12),
        }
    }

    /// Signed distance to the cutter standing still, from a point `rho`
    /// off its axis and `h` above its reference point. `lift` raises the
    /// top of a cutter that has one, which is the sweep of a move up the
    /// axis by that much for a cutter that never narrows going up.
    fn at_rest(&self, rho: f64, h: f64, lift: f64) -> f64 {
        match self {
            // Under the round of a corner and outside its centre the
            // nearest of the cutter is the round. A cap stands above all
            // of the round.
            Cutter::Rod { r, corner, cap, .. }
                if *corner > 0.0 && rho > r - corner && h < *corner =>
            {
                let round = (rho - (r - corner)).phypot(corner - h) - corner;
                cap.map_or(round, |c| round.max(h - (lift + c)))
            }
            Cutter::Rod { r, ball, cap, .. } => {
                let plan = rho - r;
                match cap {
                    None => {
                        let rod = rod_d(plan, -h);
                        if *ball {
                            rod.min(rho.phypot(h) - r)
                        } else {
                            rod
                        }
                    }
                    Some(c) => {
                        let above = h - (lift + c);
                        let rod = rod_d_capped(plan, -h, above);
                        if *ball {
                            // The sphere is kept under the cap: with flutes
                            // shorter than the ball it would otherwise
                            // claim what stands above them.
                            rod.min((rho.phypot(h) - r).max(above))
                        } else {
                            rod
                        }
                    }
                }
            }
            Cutter::Outline { pts } => meridian_d(pts, lift, rho, h),
        }
    }
}

/// A frame with its third axis along a tool axis.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame {
    o: P3,
    e1: V3,
    e2: V3,
    u: V3,
}

impl Frame {
    /// A frame at `o` with third axis `u` and first axis along the part of
    /// `toward` that is across `u`, or any direction across `u` when there
    /// is no such part.
    fn new(o: P3, u: V3, toward: V3) -> Frame {
        let across = |v: V3| v - u * v.dot(u);
        let run = across(toward);
        let e1 = run.unit().filter(|_| run.length() > PATH_EPS);
        let e1 = e1.unwrap_or_else(|| {
            // The world axis the tool axis leans on least is never along it.
            let (ax, ay, az) = (u.x.abs(), u.y.abs(), u.z.abs());
            let world = if ax <= ay && ax <= az {
                V3::X
            } else if ay <= az {
                V3::Y
            } else {
                V3::Z
            };
            across(world).unit().unwrap_or(V3::X)
        });
        Frame {
            o,
            e1,
            e2: u.cross(e1),
            u,
        }
    }

    fn local(&self, p: P3) -> [f64; 3] {
        let v = p - self.o;
        [v.dot(self.e1), v.dot(self.e2), v.dot(self.u)]
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Motion {
    /// One axis throughout. In `frame`, whose origin is the reference point
    /// at the start, the step runs `run` along the first axis and rises
    /// `rise` along the third.
    Fixed { frame: Frame, run: f64, rise: f64 },
    /// The axis turns by `angle` radians, and the step is sampled at
    /// `intervals + 1` instances.
    Turning {
        from: Pose,
        to: Pose,
        angle: f64,
        intervals: usize,
    },
}

/// The field a stamp will be read in: a ball that holds every point it
/// will be asked about, and the cell size.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    pub centre: P3,
    pub radius: f64,
    pub cell: f64,
}

/// One step's sweep.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stamp {
    /// Which cut of the stock this step belongs to, and which step of that
    /// cut's path it is.
    pub cut: usize,
    pub step: usize,
    cutter: Arc<Cutter>,
    motion: Motion,
    /// A box holding the sweep wherever the field reaches.
    lo: [f64; 3],
    hi: [f64; 3],
    /// How far `distance` may understate the true distance.
    pub eps: f64,
}

impl Stamp {
    /// The sweep of `cutter` from pose `from` to pose `to`. `None` when
    /// the axis turns too far to sample at the field's cell size.
    pub(crate) fn new(
        cut: usize,
        step: usize,
        cutter: Arc<Cutter>,
        from: &Pose,
        to: &Pose,
        reach: &Reach,
    ) -> Option<Stamp> {
        let drop = cutter.offset();
        let travel = to.tip - from.tip;
        let far = (from.tip - reach.centre)
            .length()
            .max((to.tip - reach.centre).length())
            + reach.radius;

        let (motion, eps, stretch) = if (to.axis - from.axis).length() <= AXIS_EPS {
            let u = from.axis;
            let frame = Frame::new(from.tip + u * drop, u, travel);
            let rise = travel.dot(u);
            let run = (travel - u * rise).length();
            let sloped = (run > PATH_EPS && rise.abs() > PATH_EPS)
                || (cutter.narrows() && rise.abs() > PATH_EPS);
            let eps = if sloped {
                run.phypot(rise) / (2.0 * (SLOPE_SAMPLES - 1) as f64)
            } else {
                0.0
            };
            (Motion::Fixed { frame, run, rise }, eps, 1.0)
        } else {
            let cos = from.axis.dot(to.axis).clamp(-1.0, 1.0);
            if cos < 0.0 {
                return None;
            }
            let angle = cos.pacos();
            // How fast a point of the field moves in the tool's own frame
            // over the step: the travel, plus the turn at the point's
            // distance from the reference point.
            let rate = travel.length() + angle * (far + 3.0 * drop);
            let intervals = (rate / (reach.cell / 2.0)).ceil().max(1.0);
            if intervals > MAX_TURN_INTERVALS {
                return None;
            }
            let motion = Motion::Turning {
                from: *from,
                to: *to,
                angle,
                intervals: intervals as usize,
            };
            // An axis part way through the turn is a sum of the two end
            // axes whose weights add up to at most this.
            let stretch = 1.0 / (angle / 2.0).pcos();
            (motion, rate / (2.0 * intervals), stretch)
        };

        // The sweep lies within the cutter's radius of the points its axis
        // passes through: the tips, and each tip carried up either end's
        // axis to the top of the cut, or to the edge of the field where
        // the cut has no top.
        let r = cutter.radius();
        let height = (drop + cutter.top().unwrap_or(far + r)) * stretch;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for tip in [from.tip, to.tip] {
            for p in [tip, tip + from.axis * height, tip + to.axis * height] {
                for (a, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                    lo[a] = lo[a].min(v - r);
                    hi[a] = hi[a].max(v + r);
                }
            }
        }
        Some(Stamp {
            cut,
            step,
            cutter,
            motion,
            lo,
            hi,
            eps,
        })
    }

    /// How far `p` is from the box that holds the sweep: nothing inside.
    pub(crate) fn box_distance(&self, p: [f64; 3]) -> f64 {
        let off = [0, 1, 2].map(|a| (self.lo[a] - p[a]).max(p[a] - self.hi[a]).max(0.0));
        (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt()
    }

    /// From any point `away` from `p`, `distance` says no less than this
    /// less `away`.
    ///
    /// `distance` keeps within `eps` of one that changes by no more than
    /// the distance moved, but for what a search along a step may miss.
    pub(crate) fn least_from(&self, p: P3) -> f64 {
        self.distance(p) - 2.0 * self.eps - SEARCH_SLACK
    }

    /// Whether the cutter has a top, so that the sweep's box holds it
    /// everywhere and not only in the field.
    pub(crate) fn ends(&self) -> bool {
        self.cutter.top().is_some()
    }

    /// Whether the sweep's box, grown by `pad`, meets the box `lo..hi`.
    pub(crate) fn intersects(&self, lo: [f64; 3], hi: [f64; 3], pad: f64) -> bool {
        (0..3).all(|a| self.lo[a] - pad <= hi[a] && self.hi[a] + pad >= lo[a])
    }

    /// Signed distance from `p` to the sweep.
    pub(crate) fn distance(&self, p: P3) -> f64 {
        match &self.motion {
            Motion::Fixed { frame, run, rise } => {
                let q = frame.local(p);
                let axial = *run <= PATH_EPS;
                if axial && !(self.cutter.narrows() && rise.abs() > PATH_EPS) {
                    let lowest = rise.min(0.0);
                    self.cutter
                        .at_rest(q[0].phypot(q[1]), q[2] - lowest, rise.abs())
                } else if !axial && rise.abs() <= PATH_EPS {
                    let rho = dist2d_seg(q[0], q[1], 0.0, 0.0, *run, 0.0);
                    self.cutter.at_rest(rho, q[2], 0.0)
                } else {
                    self.slope(q, [*run, 0.0, *rise])
                }
            }
            Motion::Turning {
                from,
                to,
                angle,
                intervals,
            } => {
                let at = self.instances(p, from, to, *angle, *intervals);
                // In the tool's own frame the point moves by the travel,
                // and by the turn at its distance from the tip.
                let far = (p - from.tip).length().max((p - to.tip).length());
                let rate = (to.tip - from.tip).length() + angle * far;
                // How far the point is off the axis is found less finely the
                // farther up the axis it is.
                let slack = SEARCH_SLACK + 1e-7 * far;
                let best = least_of(*intervals, rate / *intervals as f64, slack, &at);
                if best <= 0.0 {
                    best.min(-f64::EPSILON)
                } else {
                    (best - self.eps).max(f64::EPSILON)
                }
            }
        }
    }

    /// The signed distance from `p` to the cutter at each instance of a
    /// step that turns its axis by `angle`, by the instance's number from
    /// nought to `intervals`.
    fn instances<'a>(
        &'a self,
        p: P3,
        from: &'a Pose,
        to: &'a Pose,
        angle: f64,
        intervals: usize,
    ) -> impl Fn(usize) -> f64 + 'a {
        let drop = self.cutter.offset();
        let sin = angle.psin();
        move |i| {
            let t = i as f64 / intervals as f64;
            let wa = ((1.0 - t) * angle).psin() / sin;
            let wb = (t * angle).psin() / sin;
            let axis = (from.axis * wa + to.axis * wb).unit().unwrap_or(from.axis);
            let reference = from.tip + (to.tip - from.tip) * t + axis * drop;
            let v = p - reference;
            let h = v.dot(axis);
            let rho = (v.dot(v) - h * h).max(0.0).sqrt();
            self.cutter.at_rest(rho, h, 0.0)
        }
    }

    /// A step with both run and rise, from the local origin by `e`.
    ///
    /// The sign is exact. The magnitude is the least over sampled
    /// instances: each instance's distance is 1-Lipschitz in the distance
    /// travelled, so the least over even samples misses the true least by
    /// at most `eps`, which is taken off outside. Inside, a missed deeper
    /// instance only makes the claim shallower.
    fn slope(&self, p: [f64; 3], e: [f64; 3]) -> f64 {
        let inst = |t: f64| -> f64 {
            let rho = dist2d(p[0], p[1], t * e[0], t * e[1]);
            self.cutter.at_rest(rho, p[2] - t * e[2], 0.0)
        };
        let mut best = f64::INFINITY;
        for i in 0..SLOPE_SAMPLES {
            best = best.min(inst(i as f64 / (SLOPE_SAMPLES - 1) as f64));
        }
        let plan = dist2d_seg(p[0], p[1], 0.0, 0.0, e[0], e[1]);
        let (z_lo, z_hi) = (e[2].min(0.0), e[2].max(0.0));

        let (inside, hull) = match &*self.cutter {
            Cutter::Outline { pts } => {
                // The sweep is inside the widest radius about the run,
                // between the lowest tip and the highest top.
                let top = pts[pts.len() - 1].h;
                let wide = (plan - self.cutter.radius()).max(0.0);
                let gap = (z_lo - p[2]).max(p[2] - (z_hi + top)).max(0.0);
                (outline_slope_inside(p, e, pts), wide.phypot(gap))
            }
            Cutter::Rod {
                r,
                ball,
                corner,
                cap,
                ..
            } => {
                // The instances whose rod covers the point across the axis
                // are one interval of the step, from one quadratic. The
                // reference height is linear over it, so the lowest floor
                // and the highest ceiling are at its ends.
                let qa = e[0] * e[0] + e[1] * e[1];
                let qb = -2.0 * (p[0] * e[0] + p[1] * e[1]);
                let qc = p[0] * p[0] + p[1] * p[1] - r * r;
                let disc = qb * qb - 4.0 * qa * qc;
                let mut interval = None;
                if qa > 0.0 && disc >= 0.0 {
                    let s = disc.sqrt();
                    let t0 = ((-qb - s) / (2.0 * qa)).max(0.0);
                    let t1 = ((-qb + s) / (2.0 * qa)).min(1.0);
                    if t0 <= t1 {
                        interval = Some((t0, t1));
                    }
                }
                let inside_rod = interval.is_some_and(|(t0, t1)| {
                    let (za, zb) = (t0 * e[2], t1 * e[2]);
                    // Under a cap an instance cuts a slab `c` thick, and
                    // nothing where the cap is below its reference point.
                    p[2] >= za.min(zb) && cap.is_none_or(|c| c >= 0.0 && p[2] <= za.max(zb) + c)
                });
                let inside_ball = *ball
                    && match cap {
                        None => dist3d_seg(p, [0.0; 3], e) <= *r,
                        // Under a cap the sphere's upper half is the
                        // rod's, and with flutes shorter than the ball the
                        // cap cuts the lower half too. An instance must
                        // both reach the point and hold it under the lower
                        // of its centre and its cap.
                        Some(c) => {
                            let aa = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
                            let bb = -2.0 * (p[0] * e[0] + p[1] * e[1] + p[2] * e[2]);
                            let cc = p[0] * p[0] + p[1] * p[1] + p[2] * p[2] - r * r;
                            let disc = bb * bb - 4.0 * aa * cc;
                            if aa > 0.0 && disc >= 0.0 {
                                let s = disc.sqrt();
                                let s0 = ((-bb - s) / (2.0 * aa)).max(0.0);
                                let s1 = ((-bb + s) / (2.0 * aa)).min(1.0);
                                s0 <= s1 && (s0 * e[2]).max(s1 * e[2]) + c.min(0.0) >= p[2]
                            } else {
                                false
                            }
                        }
                    };
                // The ends of the covering interval join the samples, so a
                // point inside always sees an instance that covers it.
                if let Some((t0, t1)) = interval {
                    best = best.min(inst(t0)).min(inst(t1)).min(inst(0.5 * (t0 + t1)));
                }
                let bottom = z_lo - self.cutter.nose();
                let hull = match cap {
                    None => rod_d((plan - r).max(0.0), bottom - p[2]),
                    Some(c) => rod_d_capped((plan - r).max(0.0), bottom - p[2], p[2] - (z_hi + c)),
                };
                if inside_rod && *corner > 0.0 {
                    // Inside the sweep with the corner sharp, and perhaps
                    // not with it round.
                    let (least, within) = least_along(inst);
                    best = best.min(least);
                    let outside = (least - within).max(hull).max(f64::EPSILON);
                    return if best > 0.0 { outside } else { best };
                }
                (inside_rod || inside_ball, hull)
            }
        };
        if inside {
            // A sampled least that came out positive at a point that is
            // inside must still not flip the sign.
            best.min(-f64::EPSILON)
        } else {
            (best - self.eps).max(hull).max(f64::EPSILON)
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A repeatable stream of numbers in [0, 1).
    pub(crate) fn lcg(state: &mut u64) -> f64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((*state >> 11) as f64) / ((1u64 << 53) as f64)
    }

    pub(crate) fn flat(r: f64) -> Silhouette {
        Silhouette::Flat { r, body: None }
    }

    pub(crate) fn ball(r: f64) -> Silhouette {
        Silhouette::Ball { r, body: None }
    }

    /// A rod whose flutes end `fl` above the tip.
    pub(crate) fn fluted(r: f64, is_ball: bool, fl: f64) -> Silhouette {
        let body = Some(bedev_tool::BodyLadder {
            shank: Some(bedev_tool::ShankRung {
                flute_top: fl,
                shank_r: r,
                neck: None,
            }),
            holder: None,
        });
        if is_ball {
            Silhouette::Ball { r, body }
        } else {
            Silhouette::Flat { r, body }
        }
    }

    /// A flat-ended rod with a round corner, whose flutes may end `fl`
    /// above the tip.
    pub(crate) fn cornered(r: f64, corner: f64, fl: Option<f64>) -> Silhouette {
        let body = fl.map(|flute_top| bedev_tool::BodyLadder {
            shank: Some(bedev_tool::ShankRung {
                flute_top,
                shank_r: r,
                neck: None,
            }),
            holder: None,
        });
        Silhouette::Cornered { r, corner, body }
    }

    fn outline(pts: &[(f64, f64)]) -> Silhouette {
        Silhouette::Profile {
            pts: pts.iter().map(|&(r, h)| Pt { r, h }).collect(),
            shank_r: 1.0,
        }
    }

    fn cone() -> Silhouette {
        outline(&[(0.0, 0.0), (5.0, 5.0), (5.0, 10.0)])
    }

    /// A drawn cutter with a wide head under a narrow neck.
    fn mushroom() -> Silhouette {
        outline(&[(4.0, 0.0), (4.0, 2.0), (1.5, 2.0), (1.5, 8.0)])
    }

    const REACH: Reach = Reach {
        centre: P3::ORIGIN,
        radius: 40.0,
        cell: 0.5,
    };

    pub(crate) fn pose(tip: [f64; 3], axis: V3) -> Pose {
        Pose {
            tip: P3::new(tip[0], tip[1], tip[2]),
            axis: axis.unit().unwrap(),
        }
    }

    fn stamp(tool: &Silhouette, from: Pose, to: Pose) -> Stamp {
        Stamp::new(0, 0, Arc::new(Cutter::of(tool)), &from, &to, &REACH).unwrap()
    }

    /// The least distance over many instances of the tool along the step:
    /// the sweep's distance, to within the spacing of the instances.
    fn dense(tool: &Silhouette, from: Pose, to: Pose, p: P3) -> f64 {
        let cutter = Arc::new(Cutter::of(tool));
        let n = 2000;
        let mut best = f64::INFINITY;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let axis = (from.axis * (1.0 - t) + to.axis * t).unit().unwrap();
            let at = Pose {
                tip: from.tip + (to.tip - from.tip) * t,
                axis,
            };
            let still = Stamp::new(0, 0, cutter.clone(), &at, &at, &REACH).unwrap();
            best = best.min(still.distance(p));
        }
        best
    }

    /// The stamp agrees with the dense union in sign, and never claims
    /// more distance than it on either side.
    /// What of the dense union a stamp is held to beyond its sign.
    #[derive(Clone, Copy, PartialEq)]
    enum Hold {
        /// Distance outside and depth inside.
        Both,
        /// Distance outside only. A closed form reads the depth of the
        /// whole sweep, which is more than any one instance's.
        Outside,
        /// The sign only. A ball under short flutes reads less than its
        /// true distance above them, so the dense union is no measure.
        Sign,
    }

    fn never_overclaims(
        tool: &Silhouette,
        from: Pose,
        to: Pose,
        seed: u64,
        slack: f64,
        hold: Hold,
    ) {
        let s = stamp(tool, from, to);
        let mut state = seed;
        for _ in 0..200 {
            let p = P3::new(
                (lcg(&mut state) - 0.5) * 36.0,
                (lcg(&mut state) - 0.5) * 36.0,
                (lcg(&mut state) - 0.5) * 36.0,
            );
            let claimed = s.distance(p);
            let truth = dense(tool, from, to, p);
            if truth > slack {
                assert!(
                    claimed > 0.0,
                    "outside reads inside at {p:?}: {claimed} vs {truth}"
                );
                assert!(
                    hold == Hold::Sign || claimed <= truth + 1e-6,
                    "too far at {p:?}: {claimed} vs {truth}"
                );
            } else if truth < -slack {
                assert!(
                    claimed < 0.0,
                    "inside reads outside at {p:?}: {claimed} vs {truth}"
                );
                // The dense union can miss the deepest instance by its
                // own spacing, so depth is compared to within that.
                assert!(
                    hold != Hold::Both || claimed >= truth - 0.01,
                    "too deep at {p:?}: {claimed} vs {truth}"
                );
            }
            assert!(
                s.intersects([p.x, p.y, p.z], [p.x, p.y, p.z], truth.max(0.0) + 1e-9),
                "the box does not hold the sweep near {p:?}"
            );
        }
    }

    fn tilted() -> V3 {
        V3::new(0.36, -0.48, 0.8)
    }

    #[test]
    fn rod_distance_is_the_exact_distance_to_a_half_infinite_prism() {
        assert_eq!(rod_d(3.0, 4.0), 5.0);
        assert_eq!(rod_d(-1.0, 4.0), 4.0);
        assert_eq!(rod_d(3.0, -2.0), 3.0);
        assert_eq!(rod_d(-1.0, -2.0), -1.0);
        assert_eq!(rod_d_capped(3.0, -9.0, 4.0), 5.0);
        assert_eq!(rod_d_capped(-2.0, -1.0, -3.0), -1.0);
    }

    #[test]
    fn a_ball_standing_still_is_a_sphere_under_a_rod() {
        let s = stamp(
            &ball(3.0),
            pose([1.0, 2.0, 0.0], tilted()),
            pose([1.0, 2.0, 0.0], tilted()),
        );
        let u = tilted();
        let centre = P3::new(1.0, 2.0, 0.0) + u * 3.0;
        // Below the centre the distance is the sphere's, in any direction.
        let down = (V3::new(1.0, 0.0, 0.0) - u * 1.5).unit().unwrap();
        assert!(down.dot(u) < 0.0);
        for reach in [1.0, 3.0, 7.5] {
            let d = s.distance(centre + down * reach);
            assert!((d - (reach - 3.0)).abs() < 1e-12, "{d}");
        }
        // The tip is on the surface, and above the centre it is a rod.
        assert!(s.distance(P3::new(1.0, 2.0, 0.0)).abs() < 1e-12);
        assert!((s.distance(centre + u * 50.0) + 3.0).abs() < 1e-12);
    }

    #[test]
    fn a_step_measures_the_same_whichever_way_the_axis_points() {
        // The same step and the same points, once about +Z and once
        // carried into a frame on a tilted axis.
        let u = tilted();
        let e1 = V3::new(0.8, 0.6, 0.0);
        let e2 = u.cross(e1);
        let carry = |q: [f64; 3]| P3::new(3.0, -2.0, 1.0) + e1 * q[0] + e2 * q[1] + u * q[2];
        let tools = [
            flat(3.0),
            ball(3.0),
            fluted(3.0, true, 5.0),
            cornered(3.0, 1.0, Some(5.0)),
            cone(),
            mushroom(),
        ];
        let steps = [
            ([0.0, 0.0, 4.0], [0.0, 0.0, -3.0]),
            ([-4.0, 1.0, 0.5], [6.0, -2.0, 0.5]),
            ([-4.0, 1.0, 3.0], [6.0, -2.0, -2.0]),
        ];
        for tool in &tools {
            for (a, b) in steps {
                let up = stamp(tool, pose(a, V3::Z), pose(b, V3::Z));
                let over = Stamp::new(
                    0,
                    0,
                    Arc::new(Cutter::of(tool)),
                    &Pose {
                        tip: carry(a),
                        axis: u,
                    },
                    &Pose {
                        tip: carry(b),
                        axis: u,
                    },
                    &REACH,
                )
                .unwrap();
                let mut state = 7u64;
                for _ in 0..200 {
                    let q = [0, 1, 2].map(|_| (lcg(&mut state) - 0.5) * 24.0);
                    let (d_up, d_over) = (
                        up.distance(P3::new(q[0], q[1], q[2])),
                        over.distance(carry(q)),
                    );
                    assert!(
                        (d_up - d_over).abs() < 1e-9,
                        "{tool:?} {a:?}: {d_up} vs {d_over}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_step_across_the_axis_is_exact() {
        // With no rise the stamp is a closed form, so it equals the dense
        // union to within the spacing of the union's instances.
        let (from, to) = (pose([-5.0, 0.0, 1.0], V3::Z), pose([7.0, 4.0, 1.0], V3::Z));
        for tool in [
            flat(3.0),
            ball(3.0),
            fluted(3.0, false, 4.0),
            cornered(3.0, 2.0, None),
            cornered(3.0, 1.0, Some(4.0)),
            cone(),
            mushroom(),
        ] {
            let s = stamp(&tool, from, to);
            assert_eq!(s.eps, 0.0);
            let mut state = 99u64;
            for _ in 0..200 {
                let p = P3::new(
                    (lcg(&mut state) - 0.5) * 30.0,
                    (lcg(&mut state) - 0.5) * 30.0,
                    (lcg(&mut state) - 0.5) * 30.0,
                );
                let (claimed, truth) = (s.distance(p), dense(&tool, from, to, p));
                assert!(
                    (claimed - truth).abs() < 0.01,
                    "{tool:?} {p:?}: {claimed} vs {truth}"
                );
            }
        }
    }

    #[test]
    fn a_step_along_the_axis_lifts_the_top_of_the_cut_by_its_travel() {
        let (from, to) = (
            pose([0.0, 0.0, 6.0], tilted()),
            pose([0.0, 0.0, 6.0], tilted()),
        );
        let to = Pose {
            tip: to.tip + tilted() * -8.0,
            ..to
        };
        for tool in [
            fluted(3.0, false, 4.0),
            cornered(3.0, 1.0, Some(4.0)),
            cone(),
        ] {
            assert_eq!(stamp(&tool, from, to).eps, 0.0, "a closed form");
            never_overclaims(&tool, from, to, 5, 0.01, Hold::Outside);
            never_overclaims(&tool, to, from, 6, 0.01, Hold::Outside);
        }
    }

    #[test]
    fn a_ball_with_short_flutes_plunging_cuts_a_column_no_higher_than_its_flutes_went() {
        // Flutes 4 long on a ball of radius 3, from a tip at 6 down to 0:
        // the sweep is a ball end at the bottom and a column up to 10.
        let (from, to) = (pose([0.0, 0.0, 6.0], V3::Z), pose([0.0, 0.0, 0.0], V3::Z));
        let s = stamp(&fluted(3.0, true, 4.0), from, to);
        assert!(s.distance(P3::new(0.0, 0.0, 0.01)) < 0.0);
        assert!(s.distance(P3::new(2.9, 0.0, 9.9)) < 0.0);
        assert!(
            s.distance(P3::new(2.9, 0.0, 10.1)) > 0.0,
            "above where the flutes went"
        );
        assert!(
            s.distance(P3::new(2.9, 0.0, 0.5)) > 0.0,
            "beside the ball end"
        );
        assert_eq!(s.distance(P3::new(0.0, 0.0, 12.5)), 2.5);
        // Going up cuts what going down cut.
        let back = stamp(&fluted(3.0, true, 4.0), to, from);
        for q in [[0.5, 1.0, 3.0], [4.0, 0.0, 11.0], [2.0, 2.0, -1.0]] {
            let q = P3::new(q[0], q[1], q[2]);
            assert!((s.distance(q) - back.distance(q)).abs() < 1e-12);
        }
    }

    #[test]
    fn a_cutter_that_narrows_going_up_keeps_its_undercut_when_it_plunges() {
        // The head's sweep is a column of the head's radius only as high
        // as the head went. Above that the neck's radius is all that cut.
        let (from, to) = (pose([0.0, 0.0, 6.0], V3::Z), pose([0.0, 0.0, 0.0], V3::Z));
        let s = stamp(&mushroom(), from, to);
        assert!(
            s.distance(P3::new(3.0, 0.0, 7.0)) < 0.0,
            "the head passed here"
        );
        assert!(
            s.distance(P3::new(3.0, 0.0, 9.0)) > 0.0,
            "only the neck passed here"
        );
        assert!(s.distance(P3::new(1.0, 0.0, 9.0)) < 0.0);
        never_overclaims(&mushroom(), from, to, 21, 0.02, Hold::Both);
    }

    #[test]
    fn a_sloped_step_never_overclaims() {
        let cases = [
            (
                pose([-6.0, -2.0, 5.0], V3::Z),
                pose([7.0, 3.0, -4.0], V3::Z),
            ),
            (
                pose([-6.0, -2.0, 5.0], tilted()),
                pose([7.0, 3.0, -4.0], tilted()),
            ),
        ];
        for (from, to) in cases {
            for (n, tool) in [
                flat(3.0),
                ball(3.0),
                fluted(3.0, false, 4.0),
                fluted(3.0, true, 2.0),
                cone(),
                mushroom(),
                cornered(3.0, 1.0, None),
                cornered(3.0, 2.5, Some(3.0)),
            ]
            .iter()
            .enumerate()
            {
                // Tool 3 is the ball under short flutes.
                let hold = if n == 3 { Hold::Sign } else { Hold::Both };
                never_overclaims(tool, from, to, 40 + n as u64, 0.02, hold);
            }
        }
    }

    #[test]
    fn a_turning_step_never_overclaims_and_misses_less_than_its_eps() {
        let from = pose([-3.0, 0.0, 2.0], V3::Z);
        let to = pose([4.0, 1.0, 1.0], V3::new(0.3, 0.1, 1.0));
        for (n, tool) in [
            flat(3.0),
            ball(3.0),
            fluted(3.0, true, 6.0),
            cone(),
            cornered(3.0, 1.0, None),
        ]
        .iter()
        .enumerate()
        {
            let s = stamp(tool, from, to);
            assert!(
                s.eps > 0.0 && s.eps <= REACH.cell / 4.0 + 1e-12,
                "{}",
                s.eps
            );
            // The dense union turns the axis at a slightly different rate
            // than the stamp does, which moves a point of the tool by far
            // less than the slack.
            let hold = if n == 2 { Hold::Sign } else { Hold::Both };
            never_overclaims(tool, from, to, 60 + n as u64, s.eps + 0.02, hold);
        }
    }

    #[test]
    fn a_turning_step_is_as_far_as_the_nearest_of_all_its_instances() {
        let from = pose([-3.0, 0.0, 2.0], V3::Z);
        let to = pose([4.0, 1.0, 1.0], V3::new(0.9, 0.2, 1.0));
        let mut state = 5u64;
        for tool in [
            flat(3.0),
            ball(3.0),
            fluted(3.0, true, 6.0),
            fluted(3.0, true, 2.0),
            cone(),
            mushroom(),
            cornered(3.0, 1.0, Some(4.0)),
        ] {
            let s = stamp(&tool, from, to);
            let Motion::Turning {
                angle, intervals, ..
            } = s.motion
            else {
                panic!("the step turns");
            };
            let (asked, mut inside) = (std::cell::Cell::new(0), 0);
            for _ in 0..2000 {
                let mut off = || (lcg(&mut state) - 0.5) * 16.0;
                let p = P3::new(off(), off(), off());
                let at = s.instances(p, &from, &to, angle, intervals);
                let least = (0..=intervals).map(&at).fold(f64::INFINITY, f64::min);
                let far = (p - from.tip).length().max((p - to.tip).length());
                let rate = ((to.tip - from.tip).length() + angle * far) / intervals as f64;
                let counted = |i: usize| {
                    asked.set(asked.get() + 1);
                    at(i)
                };
                let found = least_of(intervals, rate, SEARCH_SLACK, &counted);
                assert_eq!(found.to_bits(), least.to_bits(), "{p:?} of {tool:?}");
                let whole = if least <= 0.0 {
                    least.min(-f64::EPSILON)
                } else {
                    (least - s.eps).max(f64::EPSILON)
                };
                assert_eq!(
                    s.distance(p).to_bits(),
                    whole.to_bits(),
                    "{p:?} of {tool:?}"
                );
                inside += usize::from(least < 0.0);
            }
            assert!(inside > 20, "{inside} points in the sweep of {tool:?}");
            // Most instances are never asked.
            assert!(asked.get() < 2000 * intervals / 2, "{}", asked.get());
        }
    }

    #[test]
    fn a_sweep_is_no_nearer_than_what_is_said_from_another_point_less_the_way_there() {
        let still = pose([-3.0, 0.0, 2.0], tilted());
        let ends = [
            still,
            // Up the axis, across it, both, and both with a turn.
            pose(
                [
                    -3.0 + tilted().x * 4.0,
                    tilted().y * 4.0,
                    2.0 + tilted().z * 4.0,
                ],
                tilted(),
            ),
            pose([6.0, -4.0, 1.0], tilted()),
            pose([-4.0, 1.0, -7.0], tilted()),
            pose([4.0, 1.0, 1.0], V3::new(0.9, 0.2, 1.0)),
            pose([-3.0, 0.0, 2.0], V3::new(0.0, 1.0, 0.8)),
        ];
        let tools = [
            flat(3.0),
            ball(3.0),
            fluted(3.0, true, 2.0),
            fluted(3.0, false, 5.0),
            cone(),
            mushroom(),
            cornered(3.0, 1.0, None),
            cornered(3.0, 2.5, Some(4.0)),
        ];
        let mut state = 21u64;
        for tool in &tools {
            for to in ends {
                let s = stamp(tool, still, to);
                for n in 0..4000 {
                    let mut off = |by: f64| (lcg(&mut state) - 0.5) * by;
                    let mut p = P3::new(off(24.0), off(24.0), off(24.0));
                    if n % 2 == 0 {
                        // Beside the sweep's surface, or on it.
                        let by = |d: V3| s.distance(p + d * 1e-4) - s.distance(p + d * -1e-4);
                        let out = V3::new(by(V3::X), by(V3::Y), by(V3::Z)).unit();
                        p = p + out.unwrap_or(V3::Z) * (off(0.1) - s.distance(p));
                    }
                    let way = V3::new(off(1.0), off(1.0), off(1.0))
                        .unit()
                        .unwrap_or(V3::X);
                    let q = p + way * 10f64.ppowf(off(5.0) - 1.5);
                    let least = s.least_from(p) - (q - p).length();
                    assert!(s.distance(q) >= least, "{p:?} {q:?} {to:?} {tool:?}");
                    if let Motion::Turning {
                        angle, intervals, ..
                    } = s.motion
                    {
                        // No instance is farther from another than the rate
                        // allows, give or take the slack.
                        let at = s.instances(p, &still, &to, angle, intervals);
                        let far = (p - still.tip).length().max((p - to.tip).length());
                        let rate = (to.tip - still.tip).length() + angle * far;
                        let [a, b] =
                            [0, 1].map(|_| (lcg(&mut state) * (intervals + 1) as f64) as usize);
                        for (a, b) in [(a, b), (a, (a + 1).min(intervals))] {
                            let most = a.abs_diff(b) as f64 * rate / intervals as f64;
                            assert!((at(a) - at(b)).abs() <= most + SEARCH_SLACK);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_sloped_step_of_a_round_corner_leaves_its_round() {
        // What the dense union has between the sharp corner and the round
        // one is outside the sweep, and what it has in the round is in it,
        // however shallow.
        let (from, to) = (
            pose([-6.0, -2.0, 2.0], tilted()),
            pose([7.0, 3.0, -1.0], tilted()),
        );
        let tool = cornered(3.0, 2.0, None);
        let (round, sharp) = (stamp(&tool, from, to), stamp(&flat(3.0), from, to));
        let (mut between, mut state) = (0, 11u64);
        for _ in 0..4000 {
            let p = P3::ORIGIN
                + V3::new(1.0, 0.0, 0.0) * ((lcg(&mut state) - 0.5) * 20.0)
                + V3::new(0.0, 1.0, 0.0) * ((lcg(&mut state) - 0.5) * 12.0)
                + V3::Z * ((lcg(&mut state) - 0.5) * 8.0);
            if sharp.distance(p) >= 0.0 {
                assert!(round.distance(p) > 0.0);
                continue;
            }
            let truth = dense(&tool, from, to, p);
            if truth.abs() > 0.005 {
                assert_eq!(round.distance(p) > 0.0, truth > 0.0, "{p:?} {truth}");
                between += usize::from(truth > 0.0);
            }
        }
        assert!(between > 20, "{between} in the corner");
    }

    #[test]
    fn a_turn_too_far_to_sample_is_refused() {
        let cutter = Arc::new(Cutter::of(&flat(3.0)));
        let up = pose([0.0, 0.0, 0.0], V3::Z);
        let flipped = pose([0.0, 0.0, 0.0], V3::new(0.1, 0.0, -1.0));
        assert!(Stamp::new(0, 0, cutter.clone(), &up, &flipped, &REACH).is_none());
        let fine = Reach {
            cell: 1e-4,
            ..REACH
        };
        let leaning = pose([0.0, 0.0, 0.0], V3::new(0.3, 0.0, 1.0));
        assert!(Stamp::new(0, 0, cutter, &up, &leaning, &fine).is_none());
    }
}
