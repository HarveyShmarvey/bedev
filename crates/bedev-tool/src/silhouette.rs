//! The tool's solid: its outline revolved about the tool axis.

use crate::tool::{GroundArc, GroundCone, Kind, Pt, Rounder, Tool};
use bedev_math::Portable as _;

/// The greatest distance, in millimetres, a chord of a corner rounder's
/// outline may stand off the arc it replaces. The stock is cut with the
/// chords, so this is how much more than the arc a rounder may be found
/// to take, and it is well under what checking a path reports.
pub const CHORD_TOL: f64 = 0.001;

/// The declared body above a rod's flutes. It stands beside the cutting
/// outline instead of inside it, because whether a tool narrows going up is
/// a question about what cuts: a shank narrower than the flutes removes
/// nothing, and must not read as an undercut.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyLadder {
    /// Where the flutes end and the shank above them. `None` when a holder
    /// is declared without a flute length: the rod then keeps its cutting
    /// radius up to the holder's nose face.
    pub shank: Option<ShankRung>,
    /// The declared holder, from the stickout plane up.
    pub holder: Option<HolderRungs>,
}

/// Where the flutes end and what stands above them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShankRung {
    /// The height at which the flutes end.
    pub flute_top: f64,
    /// The shank's radius from there up. With a flute length declared and
    /// no shank diameter, this is the cutting radius.
    pub shank_r: f64,
    /// A relieved neck between the flutes and the shank, as (top, radius).
    /// Its bottom is `flute_top`, so a neck anywhere else, or with no
    /// flutes under it, cannot be written down.
    pub neck: Option<(f64, f64)>,
}

/// How far apart, at most, the steps are that stand for a stretch of a
/// drawn holder whose diameter changes along it. Each step is as wide as
/// the stretch is at its wider end, so the holder is never taken to be
/// narrower than it is drawn.
const HOLDER_STEP: f64 = 1.0;

/// The declared holder, from its nose face at the stickout plane up: a
/// stack of steps, each of one radius from its bottom to the next one's.
/// The last goes on without end.
#[derive(Clone, Debug, PartialEq)]
pub struct HolderRungs {
    /// The height of the nose face: the declared stickout.
    pub nose_face: f64,
    /// Each step's bottom and its radius, going up. The first is at the
    /// nose face.
    pub steps: Vec<(f64, f64)>,
}

impl HolderRungs {
    /// The holder's radius at height `h`, or `None` under its nose face.
    pub fn radius_at(&self, h: f64) -> Option<f64> {
        let under = self.steps.iter().rev().find(|(bottom, _)| h >= *bottom);
        under.map(|(_, r)| *r)
    }

    /// The heights at which the holder's radius can change: the bottoms of
    /// its steps.
    pub fn rung_heights(&self) -> Vec<f64> {
        self.steps.iter().map(|(bottom, _)| *bottom).collect()
    }

    /// The holder's widest radius.
    pub fn max_radius(&self) -> f64 {
        self.steps.iter().map(|(_, r)| *r).fold(0.0, f64::max)
    }

    /// The holder a tool declares: none without a stickout, and none
    /// without either a drawn outline or a nose.
    fn of(tool: &Tool) -> Option<HolderRungs> {
        let so = tool.stickout?;
        let mut steps: Vec<(f64, f64)> = Vec::new();
        let mut step = |bottom: f64, r: f64| match steps.last() {
            Some((_, last)) if *last == r => {}
            _ => steps.push((bottom, r)),
        };
        if tool.holder_outline.is_empty() {
            step(so, tool.holder_nose_dia? / 2.0);
            if let (Some(nl), Some(bd)) = (tool.holder_nose_len, tool.holder_body_dia) {
                step(so + nl, bd / 2.0);
            }
        } else {
            for pair in tool.holder_outline.windows(2) {
                let ((d0, dia0), (d1, dia1)) = (pair[0], pair[1]);
                let long = d1 - d0;
                if long <= 0.0 {
                    continue;
                }
                let parts = match dia0 == dia1 {
                    true => 1,
                    false => (long / HOLDER_STEP).ceil().max(1.0) as usize,
                };
                for part in 0..parts {
                    let at = |n: usize| dia0 + (dia1 - dia0) * n as f64 / parts as f64;
                    let wide = at(part).max(at(part + 1));
                    step(so + d0 + long * part as f64 / parts as f64, wide / 2.0);
                }
            }
            if let Some((back, dia)) = tool.holder_outline.last() {
                step(so + back, dia / 2.0);
            }
        }
        Some(HolderRungs {
            nose_face: so,
            steps,
        })
    }
}

impl BodyLadder {
    /// The body's radius at height `h`, or `None` below every rung, where
    /// the cutting outline answers. The holder is asked first: from the
    /// stickout plane up it covers whatever of the tool is inside it.
    pub fn radius_at(&self, h: f64) -> Option<f64> {
        if let Some(r) = self.holder.as_ref().and_then(|hr| hr.radius_at(h)) {
            return Some(r);
        }
        match self.shank {
            // The neck fills [flute_top, neck_top) and the shank takes over
            // above it.
            Some(s) if h >= s.flute_top => Some(match s.neck {
                Some((neck_top, neck_r)) if h < neck_top => neck_r,
                _ => s.shank_r,
            }),
            _ => None,
        }
    }

    /// The heights at which the body's radius can change: the bottoms of
    /// its rungs.
    pub fn rung_heights(&self) -> Vec<f64> {
        let mut hs = Vec::new();
        if let Some(s) = self.shank {
            hs.push(s.flute_top);
            if let Some((neck_top, _)) = s.neck {
                hs.push(neck_top);
            }
        }
        hs.extend(self.holder.iter().flat_map(HolderRungs::rung_heights));
        hs
    }

    /// The widest declared rung.
    pub fn max_radius(&self) -> f64 {
        // A neck is narrower than the flutes but may be wider than a
        // reduced shank, so it is taken into the maximum.
        let shank = self.shank.map_or(0.0, |s| {
            s.shank_r.max(s.neck.map_or(0.0, |(_, neck_r)| neck_r))
        });
        shank.max(self.holder.as_ref().map_or(0.0, |hr| hr.max_radius()))
    }
}

/// What a tool is as a solid: its outline as radius against height.
/// Everything that asks how wide the tool is at a height, or where it stops
/// cutting, asks here, so that no two answers can disagree.
#[derive(Clone, Debug, PartialEq)]
pub enum Silhouette {
    /// A flat-ended rod of constant radius. `body` is the declared ladder
    /// above the flutes, when there is one.
    Flat { r: f64, body: Option<BodyLadder> },
    /// A flat-ended rod whose end meets its side in a quarter round of
    /// radius `corner`, which is less than `r`. `body` as on `Flat`.
    Cornered {
        r: f64,
        corner: f64,
        body: Option<BodyLadder>,
    },
    /// A ball-ended rod: below the ball's equator it is narrower than its
    /// radius. `body` as on `Flat`.
    Ball { r: f64, body: Option<BodyLadder> },
    /// A drill: a rod whose end is a cone, `point_len` long from the tip
    /// on the axis to where the rod's full radius begins. `body` as on
    /// `Flat`.
    Pointed {
        r: f64,
        point_len: f64,
        body: Option<BodyLadder>,
    },
    /// A drawn outline: points sorted by height with straight segments
    /// between them. `pts` is the part that cuts; above its top point the
    /// tool goes on at `shank_r`.
    Profile { pts: Vec<Pt>, shank_r: f64 },
    /// A corner rounder's solid: the relieved pilot, then the ground arc in
    /// chords, with the shank above at `shank_r`: everything from where
    /// the cutting edge runs out, `cut_top`, up to the holder's nose face,
    /// or without end when no holder is declared. The chords are a volume
    /// model only; the exact arc is `Tool::ground_arc`.
    Rounder {
        pts: Vec<Pt>,
        shank_r: f64,
        cut_top: f64,
        holder: Option<HolderRungs>,
    },
    /// A chamfer mill's solid: the tip flat, any land, then the straight
    /// flank out to the body. A flank is straight, so the outline is exact.
    /// `cut_top` is where the flank runs out, and the shank and holder
    /// stand above it as on `Rounder`.
    Chamfer {
        pts: Vec<Pt>,
        shank_r: f64,
        cut_top: f64,
        holder: Option<HolderRungs>,
    },
}

impl Silhouette {
    /// The silhouette of a tool that passed `Tool::check`. The ground forms
    /// decide first, then a drawn outline, then the kind.
    pub fn of(tool: &Tool) -> Silhouette {
        let r = tool.solid_dia() / 2.0;
        let shank_or = |default: f64| tool.shank_dia.map_or(default, |d| d / 2.0);
        let holder = HolderRungs::of(tool);
        // A declared shank on a ground tool is at least as wide as its
        // body, so it can only widen what stands above the form.
        if let (Some(rd), Some(arc)) = (&tool.rounder, tool.ground_arc()) {
            return Silhouette::Rounder {
                pts: rounder_body(rd, &arc),
                shank_r: shank_or(r),
                cut_top: arc.cutting_top(),
                holder,
            };
        }
        if let Some(cone) = tool.ground_cone() {
            return Silhouette::Chamfer {
                pts: chamfer_body(&cone),
                shank_r: shank_or(cone.body_r),
                cut_top: cone.flank_top(),
                holder,
            };
        }
        if let Some(pts) = &tool.profile {
            let top = pts[pts.len() - 1];
            return match tool.cut_top {
                // A declared top clips the outline to the part that cuts.
                // The relief drawn above it stays in the solid, as the
                // shank radius, at the relief's widest.
                Some(ct) if ct < top.h - 1e-12 => Silhouette::Profile {
                    shank_r: shank_or(profile_max_radius_from(pts, ct).max(r)),
                    pts: clip_profile_at(pts, ct),
                },
                _ => Silhouette::Profile {
                    shank_r: shank_or(top.r.max(r)),
                    pts: pts.clone(),
                },
            };
        }
        // A rod. Only a declared flute length gives the shank a bottom.
        let shank = tool.flute_len.map(|fl| ShankRung {
            flute_top: fl,
            shank_r: shank_or(r),
            neck: match (tool.neck_dia, tool.neck_len) {
                (Some(nd), Some(nl)) => Some((fl + nl, nd / 2.0)),
                _ => None,
            },
        });
        let body = (shank.is_some() || holder.is_some()).then_some(BodyLadder { shank, holder });
        match (tool.kind, tool.point_len()) {
            (Kind::Ballmill, _) => Silhouette::Ball { r, body },
            (Kind::Drill, Some(point_len)) => Silhouette::Pointed { r, point_len, body },
            _ => match tool.corner_radius {
                Some(corner) => Silhouette::Cornered { r, corner, body },
                None => Silhouette::Flat { r, body },
            },
        }
    }

    /// Every height at which the radius can change: the ladder's rungs, or
    /// an outline's own points and the top of its cut.
    pub fn rung_heights(&self) -> Vec<f64> {
        match self {
            Silhouette::Flat { body, .. } | Silhouette::Ball { body, .. } => {
                body.as_ref().map(|b| b.rung_heights()).unwrap_or_default()
            }
            Silhouette::Cornered {
                corner: end, body, ..
            }
            | Silhouette::Pointed {
                point_len: end,
                body,
                ..
            } => {
                let mut hs = vec![*end];
                hs.extend(body.iter().flat_map(|b| b.rung_heights()));
                hs
            }
            Silhouette::Profile { pts, .. } => pts.iter().map(|p| p.h).collect(),
            Silhouette::Rounder {
                pts,
                cut_top,
                holder,
                ..
            }
            | Silhouette::Chamfer {
                pts,
                cut_top,
                holder,
                ..
            } => {
                let mut hs: Vec<f64> = pts.iter().map(|p| p.h).collect();
                hs.push(*cut_top);
                hs.extend(holder.iter().flat_map(HolderRungs::rung_heights));
                hs
            }
        }
    }

    /// The outline's points and the shank radius above them, short of any
    /// holder. `None` for the rods, which have a closed form instead.
    pub fn body_pts(&self) -> Option<(&[Pt], f64)> {
        match self {
            Silhouette::Flat { .. }
            | Silhouette::Cornered { .. }
            | Silhouette::Ball { .. }
            | Silhouette::Pointed { .. } => None,
            Silhouette::Profile { pts, shank_r }
            | Silhouette::Rounder { pts, shank_r, .. }
            | Silhouette::Chamfer { pts, shank_r, .. } => Some((pts, *shank_r)),
        }
    }

    /// How wide the tool is at height `h`. On a rod with a declared body,
    /// the ladder answers from the flute top up: the neck, the shank, then
    /// the holder's nose and body from the stickout plane. On a ground
    /// tool a declared holder answers from the stickout plane up.
    pub fn radius_at(&self, h: f64) -> f64 {
        match self {
            Silhouette::Flat { r, body } => {
                body.as_ref().and_then(|b| b.radius_at(h)).unwrap_or(*r)
            }
            Silhouette::Cornered { r, corner, body } => {
                body.as_ref().and_then(|b| b.radius_at(h)).unwrap_or({
                    if h < *corner {
                        let below = corner - h.max(0.0);
                        r - corner + (corner * corner - below * below).max(0.0).sqrt()
                    } else {
                        *r
                    }
                })
            }
            Silhouette::Ball { r, body } => body.as_ref().and_then(|b| b.radius_at(h)).unwrap_or({
                if h < *r {
                    (r * r - (r - h) * (r - h)).max(0.0).sqrt()
                } else {
                    *r
                }
            }),
            Silhouette::Pointed { r, point_len, body } => {
                body.as_ref().and_then(|b| b.radius_at(h)).unwrap_or({
                    if h < *point_len {
                        r * h.max(0.0) / point_len
                    } else {
                        *r
                    }
                })
            }
            Silhouette::Profile { pts, shank_r } => outline_radius_at(pts, *shank_r, h),
            Silhouette::Rounder {
                pts,
                shank_r,
                holder,
                ..
            }
            | Silhouette::Chamfer {
                pts,
                shank_r,
                holder,
                ..
            } => holder
                .as_ref()
                .and_then(|hr| hr.radius_at(h))
                .unwrap_or_else(|| outline_radius_at(pts, *shank_r, h)),
        }
    }

    /// The widest the cutting part of the tool gets, whatever its shank
    /// and its holder are.
    pub fn cutting_radius(&self) -> f64 {
        match self {
            Silhouette::Flat { r, .. }
            | Silhouette::Cornered { r, .. }
            | Silhouette::Ball { r, .. }
            | Silhouette::Pointed { r, .. } => *r,
            Silhouette::Profile { pts, .. }
            | Silhouette::Rounder { pts, .. }
            | Silhouette::Chamfer { pts, .. } => pts.iter().map(|p| p.r).fold(0.0, f64::max),
        }
    }

    /// The widest the tool gets, its shank and its holder with it.
    pub fn max_radius(&self) -> f64 {
        match self {
            Silhouette::Flat { r, body }
            | Silhouette::Cornered { r, body, .. }
            | Silhouette::Ball { r, body }
            | Silhouette::Pointed { r, body, .. } => {
                body.as_ref().map_or(*r, |b| r.max(b.max_radius()))
            }
            Silhouette::Profile { pts, shank_r } => {
                pts.iter().map(|p| p.r).fold(*shank_r, f64::max)
            }
            Silhouette::Rounder {
                pts,
                shank_r,
                holder,
                ..
            }
            | Silhouette::Chamfer {
                pts,
                shank_r,
                holder,
                ..
            } => pts
                .iter()
                .map(|p| p.r)
                .fold(*shank_r, f64::max)
                .max(holder.as_ref().map_or(0.0, |hr| hr.max_radius())),
        }
    }

    /// Whether this is a rod, flat, cornered, ball or pointed, which has a
    /// closed form, and not an outline of points. A rod may still stop
    /// cutting at a declared height: `cutting_top` says so.
    pub fn is_rod(&self) -> bool {
        matches!(
            self,
            Silhouette::Flat { .. }
                | Silhouette::Cornered { .. }
                | Silhouette::Ball { .. }
                | Silhouette::Pointed { .. }
        )
    }

    /// The height up to which the tool cuts. `None` for a rod with no
    /// declared flute length, which cuts as far up as it reaches. A drawn
    /// outline cuts to its top point, a rod to its declared flute top, a
    /// ground form to where its arc or flank runs out. Above this height
    /// the tool removes nothing.
    pub fn cutting_top(&self) -> Option<f64> {
        match self {
            Silhouette::Flat { body, .. }
            | Silhouette::Cornered { body, .. }
            | Silhouette::Ball { body, .. }
            | Silhouette::Pointed { body, .. } => {
                body.as_ref().and_then(|b| b.shank.map(|s| s.flute_top))
            }
            Silhouette::Profile { pts, .. } => Some(pts[pts.len() - 1].h),
            Silhouette::Rounder { cut_top, .. } | Silhouette::Chamfer { cut_top, .. } => {
                Some(*cut_top)
            }
        }
    }

    /// The first place the cutting outline narrows going up, as
    /// (height, radius below, radius above). A tool that narrows where it
    /// cuts, such as a T-slot or dovetail cutter that was drawn, can cut an
    /// undercut.
    ///
    /// Only a drawn outline can answer. A ball and a round corner widen and then hold; a
    /// flat rod is constant; a rounder below the top of its cut is a pilot
    /// and then an arc flaring outward; a chamfer mill is a flat and then a
    /// widening flank. Relief above the cut, a shank or a neck removes
    /// nothing, so none of them is a narrowing.
    pub fn narrowing(&self) -> Option<(f64, f64, f64)> {
        let Silhouette::Profile { pts, .. } = self else {
            return None;
        };
        pts.windows(2).find_map(|pair| {
            let (lo, hi) = (pair[0], pair[1]);
            (hi.r < lo.r - 1e-12).then_some((hi.h, lo.r, hi.r))
        })
    }
}

/// The radius at `h` of an outline sorted by height, with `shank_r` above
/// its top point.
fn outline_radius_at(pts: &[Pt], shank_r: f64, h: f64) -> f64 {
    let first = pts[0];
    if h <= first.h {
        return first.r;
    }
    // A relieved surface meets a ground form in a radial step, two points
    // at one height, so more than one segment can hold `h`. The solid is
    // their union, so the widest answers: taking the first would give the
    // relieved side of the step and understate the solid.
    let mut widest: Option<f64> = None;
    for pair in pts.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        if h < lo.h {
            break;
        }
        if h > hi.h {
            continue;
        }
        let r = if (hi.h - lo.h).abs() < 1e-12 {
            lo.r.max(hi.r)
        } else {
            lo.r + (hi.r - lo.r) * (h - lo.h) / (hi.h - lo.h)
        };
        widest = Some(widest.map_or(r, |w: f64| w.max(r)));
    }
    widest.unwrap_or(shank_r)
}

/// A corner rounder's cutting outline: the relieved pilot, then the ground
/// arc in chords.
///
/// The radial step at the arc's lower end is real: the pilot is relieved,
/// so the outline jumps outward from the pilot's radius to where the arc
/// starts. The shoulder above the arc is not a point of the outline: it is
/// relieved body, which removes nothing.
fn rounder_body(rd: &Rounder, arc: &GroundArc) -> Vec<Pt> {
    let pilot_r = rd.pilot / 2.0;
    let start = arc.at(rd.trail_wall);

    let mut pts = vec![Pt { r: pilot_r, h: 0.0 }];
    if start.h > 1e-12 {
        pts.push(Pt {
            r: pilot_r,
            h: start.h,
        });
    }
    pts.push(start);

    // For a chord that stands `t` off an arc of radius `r`, the angle it
    // spans is `2·acos(1 - t/r)`. At least one chord, so that a hair of
    // arc still makes a segment.
    let sweep = (90.0 - rd.trail_face - rd.trail_wall).max(0.0);
    let step = 2.0 * (1.0 - (CHORD_TOL / arc.r).min(1.0)).pacos().to_degrees();
    let n = if step > 1e-9 {
        (sweep / step).ceil().max(1.0) as usize
    } else {
        1
    };
    for i in 1..=n {
        pts.push(arc.at(rd.trail_wall + sweep * (i as f64) / (n as f64)));
    }
    pts
}

/// A chamfer mill's cutting outline: the tip flat, any land, then the
/// straight flank to the body.
fn chamfer_body(cone: &GroundCone) -> Vec<Pt> {
    let mut pts = vec![Pt {
        r: cone.tip_r,
        h: 0.0,
    }];
    let cb = cone.cutting_bottom();
    if cb > 1e-12 {
        // A flat wider than the cone at the tip leaves a short land before
        // the flank starts.
        pts.push(Pt {
            r: cone.tip_r,
            h: cb,
        });
    }
    pts.push(Pt {
        r: cone.body_r,
        h: cone.flank_top(),
    });
    pts
}

/// A drawn outline's widest radius at or above height `h`. The radius
/// interpolated at `h` counts with the points above it. Zero when `h` is
/// above the outline.
pub(crate) fn profile_max_radius_from(pts: &[Pt], h: f64) -> f64 {
    let mut widest = 0.0f64;
    for p in pts.iter().filter(|p| p.h >= h) {
        widest = widest.max(p.r);
    }
    for pair in pts.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        if lo.h <= h && h <= hi.h && hi.h - lo.h > 1e-12 {
            widest = widest.max(lo.r + (hi.r - lo.r) * (h - lo.h) / (hi.h - lo.h));
        }
    }
    widest
}

/// A drawn outline clipped at `cut_top`. A top that lands inside a segment
/// gains an interpolated point there, so the outline still says how wide it
/// is where it ends.
fn clip_profile_at(pts: &[Pt], cut_top: f64) -> Vec<Pt> {
    let mut out: Vec<Pt> = pts
        .iter()
        .copied()
        .filter(|p| p.h <= cut_top + 1e-12)
        .collect();
    if let Some(last) = out.last().copied() {
        if last.h < cut_top - 1e-12 {
            if let Some(w) = pts
                .windows(2)
                .find(|w| w[0].h <= cut_top && w[1].h > cut_top)
            {
                let (lo, hi) = (w[0], w[1]);
                let r = lo.r + (hi.r - lo.r) * (cut_top - lo.h) / (hi.h - lo.h);
                out.push(Pt { r, h: cut_top });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::tests::{chamfer_mill, rounder};

    fn near(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-9, "{got} is not {want}");
    }

    fn pts(rh: &[(f64, f64)]) -> Vec<Pt> {
        rh.iter().map(|&(r, h)| Pt { r, h }).collect()
    }

    /// A 10mm endmill with every rung declared: flutes to 20, a neck of 8
    /// to 30, a 12 shank, and from 40 a holder nose of 30 then a body of
    /// 50 from 55.
    fn reach_endmill() -> Tool {
        Tool {
            flute_len: Some(20.0),
            neck_dia: Some(8.0),
            neck_len: Some(10.0),
            shank_dia: Some(12.0),
            stickout: Some(40.0),
            holder_nose_dia: Some(30.0),
            holder_nose_len: Some(15.0),
            holder_body_dia: Some(50.0),
            ..Tool::new(Kind::Endmill, 10.0)
        }
    }

    /// A drawn T-slot shape: a disc of radius 8 to height 4, a stem of
    /// radius 3 above it to 20.
    fn drawn_disc() -> Tool {
        Tool {
            profile: Some(pts(&[(8.0, 0.0), (8.0, 4.0), (3.0, 4.0), (3.0, 20.0)])),
            ..Tool::new(Kind::FormTool, 16.0)
        }
    }

    fn samples() -> Vec<Tool> {
        vec![
            Tool::new(Kind::Endmill, 10.0),
            Tool::new(Kind::Ballmill, 6.0),
            Tool {
                corner_radius: Some(1.5),
                ..Tool::new(Kind::Endmill, 10.0)
            },
            reach_endmill(),
            drawn_disc(),
            rounder(),
            chamfer_mill(),
            held(rounder()),
            held(chamfer_mill()),
            drill(),
        ]
    }

    /// A tool out of a holder from 20, with a nose of 30 and a body of 50
    /// from 35.
    fn held(tool: Tool) -> Tool {
        Tool {
            stickout: Some(20.0),
            holder_nose_dia: Some(30.0),
            holder_nose_len: Some(15.0),
            holder_body_dia: Some(50.0),
            ..tool
        }
    }

    #[test]
    fn the_sample_tools_are_possible_tools() {
        for tool in samples() {
            assert_eq!(tool.check(), Ok(()), "{tool:?}");
        }
    }

    #[test]
    fn a_bare_rod_is_its_radius_all_the_way_up_and_never_stops_cutting() {
        let sil = Silhouette::of(&Tool::new(Kind::Endmill, 10.0));
        assert_eq!(sil, Silhouette::Flat { r: 5.0, body: None });
        assert_eq!(sil.radius_at(0.0), 5.0);
        assert_eq!(sil.radius_at(500.0), 5.0);
        assert_eq!(sil.cutting_top(), None);
        assert!(sil.is_rod() && sil.rung_heights().is_empty());
    }

    #[test]
    fn a_ball_is_a_sphere_below_its_equator() {
        let sil = Silhouette::of(&Tool::new(Kind::Ballmill, 6.0));
        assert_eq!(sil.radius_at(0.0), 0.0);
        near(sil.radius_at(1.0), 5.0f64.sqrt()); // sqrt(3² - 2²)
        assert_eq!(sil.radius_at(3.0), 3.0);
        assert_eq!(sil.radius_at(30.0), 3.0);
        assert_eq!(sil.narrowing(), None);
    }

    /// A 6mm drill with a 90° point, so the point is 3 long, flutes to 30
    /// and a holder from 40.
    fn drill() -> Tool {
        Tool {
            point: Some(90.0),
            flute_len: Some(30.0),
            stickout: Some(40.0),
            holder_nose_dia: Some(20.0),
            ..Tool::new(Kind::Drill, 6.0)
        }
    }

    #[test]
    fn a_drill_is_a_cone_to_its_full_diameter_and_a_rod_above() {
        let tool = drill();
        assert_eq!(tool.check(), Ok(()));
        near(tool.point_len().unwrap(), 3.0);
        let sil = Silhouette::of(&tool);
        assert!(sil.is_rod());
        assert_eq!(sil.radius_at(0.0), 0.0);
        near(sil.radius_at(1.0), 1.0);
        near(sil.radius_at(3.0), 3.0);
        assert_eq!(sil.radius_at(29.0), 3.0);
        assert_eq!(sil.radius_at(45.0), 10.0);
        assert_eq!(sil.cutting_top(), Some(30.0));
        let rungs = sil.rung_heights();
        near(rungs[0], 3.0);
        assert_eq!(rungs[1..], [30.0, 40.0]);
        assert_eq!(sil.max_radius(), 10.0);
        assert_eq!(sil.narrowing(), None);
        // A 118° point on the same drill is 3 / tan 59° long.
        let common = Tool {
            point: Some(118.0),
            ..drill()
        };
        near(common.point_len().unwrap(), 3.0 / 59f64.to_radians().ptan());
    }

    #[test]
    fn a_round_corner_widens_from_the_flat_to_the_side() {
        let tool = Tool {
            corner_radius: Some(1.0),
            ..reach_endmill()
        };
        assert_eq!(tool.check(), Ok(()));
        let sil = Silhouette::of(&tool);
        assert!(sil.is_rod());
        near(sil.radius_at(0.0), 4.0);
        // On the round, a millimetre from its centre at (4, 1).
        for h in [0.1, 0.4, 0.9] {
            near((sil.radius_at(h) - 4.0).phypot(h - 1.0), 1.0);
        }
        near(sil.radius_at(1.0), 5.0);
        // From there up it is the same tool with a sharp corner.
        let sharp = Silhouette::of(&reach_endmill());
        for h in [1.0, 5.0, 20.0, 35.0, 45.0, 60.0] {
            assert_eq!(sil.radius_at(h), sharp.radius_at(h));
        }
        assert_eq!(sil.rung_heights()[0], 1.0);
        assert_eq!(sil.rung_heights()[1..], sharp.rung_heights());
        assert_eq!(sil.max_radius(), sharp.max_radius());
        assert_eq!(sil.cutting_top(), sharp.cutting_top());
        assert_eq!(sil.narrowing(), None);
        assert!(sil.body_pts().is_none());
    }

    #[test]
    fn a_drill_that_states_no_point_is_a_flat_rod() {
        let sil = Silhouette::of(&Tool::new(Kind::Drill, 6.0));
        assert_eq!(sil, Silhouette::Flat { r: 3.0, body: None });
    }

    #[test]
    fn the_ladder_answers_from_the_flute_top_up() {
        let sil = Silhouette::of(&reach_endmill());
        assert_eq!(sil.radius_at(5.0), 5.0); // flutes
        assert_eq!(sil.radius_at(20.0), 4.0); // the neck starts at the flute top
        assert_eq!(sil.radius_at(29.9), 4.0);
        assert_eq!(sil.radius_at(30.0), 6.0); // shank
        assert_eq!(sil.radius_at(40.0), 15.0); // holder nose, from its face
        assert_eq!(sil.radius_at(55.0), 25.0); // holder body
        assert_eq!(sil.rung_heights(), [20.0, 30.0, 40.0, 55.0]);
        assert_eq!(sil.max_radius(), 25.0);
        assert_eq!(sil.cutting_top(), Some(20.0));
        // A neck and a narrow shank remove nothing: not an undercut.
        assert_eq!(sil.narrowing(), None);
    }

    #[test]
    fn a_holder_without_a_flute_length_leaves_the_rod_cutting_to_the_nose() {
        let tool = Tool {
            stickout: Some(40.0),
            holder_nose_dia: Some(30.0),
            ..Tool::new(Kind::Ballmill, 6.0)
        };
        assert_eq!(tool.check(), Ok(()));
        let sil = Silhouette::of(&tool);
        assert_eq!(sil.cutting_top(), None);
        assert_eq!(sil.radius_at(39.0), 3.0);
        assert_eq!(sil.radius_at(40.0), 15.0);
        assert_eq!(sil.radius_at(400.0), 15.0);
    }

    #[test]
    fn a_drawn_outline_that_narrows_where_it_cuts_says_where() {
        let sil = Silhouette::of(&drawn_disc());
        assert_eq!(sil.narrowing(), Some((4.0, 8.0, 3.0)));
        // At the step the solid is the union of both sides.
        assert_eq!(sil.radius_at(4.0), 8.0);
        assert_eq!(sil.radius_at(10.0), 3.0);
        assert_eq!(sil.cutting_top(), Some(20.0));
        // Above the drawing the tool goes on at its top radius or its
        // nominal radius, whichever is wider.
        assert_eq!(sil.radius_at(25.0), 8.0);
    }

    #[test]
    fn a_declared_shank_replaces_the_guess_above_a_drawn_outline() {
        let tool = Tool {
            shank_dia: Some(6.0),
            ..drawn_disc()
        };
        assert_eq!(tool.check(), Ok(()));
        assert_eq!(Silhouette::of(&tool).radius_at(25.0), 3.0);
    }

    #[test]
    fn a_cut_top_clips_the_outline_and_keeps_the_relief_in_the_solid() {
        // A cone widening to radius 6 at height 6, then relieved back to 4.
        let drawn = pts(&[(0.0, 0.0), (6.0, 6.0), (4.0, 10.0)]);
        let bare = Tool {
            profile: Some(drawn.clone()),
            ..Tool::new(Kind::FormTool, 12.0)
        };
        assert!(Silhouette::of(&bare).narrowing().is_some());

        let banded = Tool {
            cut_top: Some(3.0),
            ..bare.clone()
        };
        assert_eq!(banded.check(), Ok(()));
        let sil = Silhouette::of(&banded);
        let (cutting, shank_r) = sil.body_pts().unwrap();
        // The top lands inside a segment and gains a point there.
        assert_eq!(cutting, pts(&[(0.0, 0.0), (3.0, 3.0)]));
        assert_eq!(sil.cutting_top(), Some(3.0));
        // Above the cut the solid is the relief at its widest.
        assert_eq!(shank_r, 6.0);
        assert_eq!(sil.radius_at(8.0), 6.0);
        // Relief removes nothing, so the narrowing above the cut is gone.
        assert_eq!(sil.narrowing(), None);
        for h in [0.0, 1.0, 2.9, 3.0] {
            near(sil.radius_at(h), Silhouette::of(&bare).radius_at(h));
        }
    }

    #[test]
    fn the_rounder_outline_is_the_pilot_then_chords_of_the_exact_arc() {
        let tool = rounder();
        let arc = tool.ground_arc().unwrap();
        let sil = Silhouette::of(&tool);
        assert_eq!(sil.cutting_top(), Some(6.0));
        assert!(!sil.is_rod());
        near(sil.radius_at(0.0), 5.94 / 2.0);
        near(sil.radius_at(1.5), 5.94 / 2.0);
        near(sil.radius_at(9.0), 6.0);
        near(sil.max_radius(), 6.0);

        let (outline, _) = sil.body_pts().unwrap();
        let from_centre = |p: Pt| (p.r - arc.rc).phypot(p.h - arc.hc);
        let on_arc: Vec<Pt> = outline
            .iter()
            .copied()
            .filter(|p| p.h >= arc.hc - 1e-9 && p.r >= arc.effective_radius() - 1e-9)
            .collect();
        assert!(on_arc.len() >= 4, "{} points on the arc", on_arc.len());
        for &p in &on_arc {
            near(from_centre(p), arc.r);
        }
        // Each chord stands off the arc by no more than the tolerance.
        for pair in on_arc.windows(2) {
            let mid = Pt {
                r: (pair[0].r + pair[1].r) / 2.0,
                h: (pair[0].h + pair[1].h) / 2.0,
            };
            let off = arc.r - from_centre(mid);
            assert!((0.0..=CHORD_TOL).contains(&off), "chord stands off {off}");
        }
        // The arc is concave, so the chords are outside the true solid:
        // the outline never understates it.
        for i in 0..=40 {
            let exact = arc.at(90.0 * (i as f64) / 40.0);
            assert!(sil.radius_at(exact.h) >= exact.r - 1e-12);
        }
    }

    #[test]
    fn a_rounder_shoulder_inside_the_arc_is_relief_not_a_narrowing() {
        let tool = Tool {
            dia: 11.0,
            ..rounder()
        };
        assert_eq!(tool.check(), Ok(()));
        let sil = Silhouette::of(&tool);
        near(sil.radius_at(9.0), 5.5);
        assert_eq!(sil.narrowing(), None);
    }

    #[test]
    fn the_chamfer_outline_is_the_flat_then_the_exact_flank() {
        let tool = chamfer_mill();
        let cone = tool.ground_cone().unwrap();
        let sil = Silhouette::of(&tool);
        near(sil.cutting_top().unwrap(), 5.75);
        near(sil.radius_at(0.0), 0.25);
        for h in [0.5, 2.0, 3.75, 5.0] {
            near(sil.radius_at(h), cone.radius_at(h));
        }
        near(sil.radius_at(9.0), 6.0);
        assert_eq!(sil.narrowing(), None);
    }

    #[test]
    fn a_ground_tool_is_its_form_then_its_shank_then_its_holder() {
        for tool in [rounder(), chamfer_mill()] {
            let bare = Silhouette::of(&tool);
            let sil = Silhouette::of(&held(tool));
            let cut_top = sil.cutting_top().unwrap();
            assert_eq!(cut_top, bare.cutting_top().unwrap());
            assert_eq!(sil.body_pts(), bare.body_pts());
            // The form and the shank are the bare tool's up to the nose
            // face.
            for h in [0.0, cut_top / 2.0, cut_top, 10.0, 19.9] {
                assert_eq!(sil.radius_at(h), bare.radius_at(h), "{h}");
            }
            assert_eq!(sil.radius_at(10.0), 6.0);
            assert_eq!(sil.radius_at(20.0), 15.0);
            assert_eq!(sil.radius_at(35.0), 25.0);
            assert_eq!(sil.radius_at(400.0), 25.0);
            assert_eq!(sil.max_radius(), 25.0);
            let mut rungs = bare.rung_heights();
            rungs.extend([20.0, 35.0]);
            assert_eq!(sil.rung_heights(), rungs);
            assert_eq!(sil.narrowing(), None);
        }
    }

    #[test]
    fn a_flat_wider_than_the_cone_leaves_a_land_under_the_flank() {
        let mut tool = chamfer_mill();
        tool.chamfer.as_mut().unwrap().tip_dia = 2.0;
        assert_eq!(tool.check(), Ok(()));
        let cone = tool.ground_cone().unwrap();
        let sil = Silhouette::of(&tool);
        near(cone.cutting_bottom(), 0.75);
        near(sil.radius_at(0.4), 1.0);
        near(sil.radius_at(0.75), 1.0);
        near(sil.radius_at(2.0), cone.radius_at(2.0));
    }

    #[test]
    fn no_tool_is_wider_anywhere_than_its_widest() {
        for tool in samples() {
            let sil = Silhouette::of(&tool);
            let widest = sil.max_radius();
            let mut heights = sil.rung_heights();
            heights.extend((0..=600).map(|i| i as f64 * 0.1));
            for h in heights {
                let r = sil.radius_at(h);
                assert!((0.0..=widest + 1e-12).contains(&r), "{r} at {h}: {tool:?}");
            }
        }
    }

    #[test]
    fn the_radius_changes_only_at_a_rung_of_a_rod() {
        let sil = Silhouette::of(&reach_endmill());
        let rungs = sil.rung_heights();
        for pair in rungs.windows(2) {
            let (lo, hi) = (pair[0], pair[1]);
            let at_bottom = sil.radius_at(lo);
            for k in 1..10 {
                let h = lo + (hi - lo) * k as f64 / 10.0;
                assert_eq!(sil.radius_at(h), at_bottom, "between {lo} and {hi}");
            }
        }
    }
}
