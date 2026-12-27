//! What is left standing, a place at a time: which surface of the project
//! it stands on, how thick it stands there along that surface's own
//! normal, and why it was left, where the project's text can say.

use std::fmt;

use bedev_math::{Portable as _, Said, P3, V3};
use bedev_stock::Stock;
use bedev_surface::{Outline, ToolSide};
use bedev_verify::Standing;

use bedev_ops::Entry;
use bedev_tool::Kind;

use crate::{Cut, Project, Report, Run, Surface, SurfaceKind};

/// How much thicker than a run's stock to leave what stands may be and
/// still be what the run left, in tolerances: what its chords and the
/// measuring put in.
const LEAVE_SLACK: f64 = 2.0;

/// The fewest places along a surface's normal at which what stands there
/// is asked which surface it is nearest.
const MEASURE_LOOKS: usize = 16;

/// How many times a tool's centre is moved off what it may not cut, to
/// find where it would stand to cut a place.
const FIT_MOVES: usize = 4;

/// Why something is left standing on a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WhyLeft {
    /// No run is pointed at the surface.
    NoRun,
    /// The last run pointed at the surface states stock to leave on it,
    /// and air is no farther from the place than that. `run` is its
    /// place among the project's runs and `leave` what it states, in
    /// millimetres.
    Leave { run: usize, leave: f64 },
    /// The last run pointed at the surface states stock to leave on
    /// what the surface meets at the foot of walls, a pocket on the
    /// walls its floor ends at and a pass round walls on the floor
    /// under them, and the place is in that: a plinth. `leave` is what
    /// the run leaves there, in millimetres. Where it leaves stock on
    /// the surface as well, air is as far from the place as the two
    /// together put it.
    Plinth { run: usize, leave: f64 },
    /// The tool of the last run pointed at the surface, `dia` across,
    /// cannot stand where it would cut the place without cutting the
    /// surface elsewhere: the place is in a corner narrower than the
    /// tool.
    Corner { run: usize, dia: f64 },
    /// Every run pointed at the walls is a `Side` run that goes round
    /// them and clears nothing between them, and the place is farther
    /// from the walls than any of them cuts going round. `run` is the
    /// last of them and `reach` the farthest from the walls that any of
    /// them may cut so, in millimetres. `led` is whether that run has a
    /// `lead`, along which alone it cuts farther out.
    Beyond { run: usize, reach: f64, led: bool },
    /// A run is pointed at the surface, and the text does not say why
    /// it left this.
    NotKnown,
}

/// Says why, of a surface already named: a run is said as the last
/// pointed at it. [`Project::why_said`] says the run by its line.
impl fmt::Display for WhyLeft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WhyLeft::NoRun => write!(f, "no run is pointed at it"),
            WhyLeft::Leave { leave, .. } => {
                write!(
                    f,
                    "the last run pointed at it leaves {:.3} mm",
                    Said(*leave)
                )
            }
            WhyLeft::Plinth { leave, .. } => {
                write!(
                    f,
                    "the last run pointed at it leaves a plinth of {:.3} mm at the foot of the walls",
                    Said(*leave)
                )
            }
            WhyLeft::Corner { dia, .. } => write!(
                f,
                "the tool of the last run pointed at it is {:.3} mm across and does not fit the corner",
                Said(*dia)
            ),
            WhyLeft::Beyond { reach, led, .. } => write!(
                f,
                "the last run pointed at it goes round the walls and clears nothing farther than {:.3} mm from them{}",
                Said(*reach),
                but_the_lead(*led)
            ),
            WhyLeft::NotKnown => write!(f, "why is not known"),
        }
    }
}

/// What is said after how far from its walls a run clears, where it
/// leads in and out and so cuts farther along its lead.
fn but_the_lead(led: bool) -> &'static str {
    match led {
        true => " but where it leads in and out",
        false => "",
    }
}

/// A place where material stands on the finished part, with the surface
/// of the project it stands on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stands {
    /// A point of the finished part's surface, to the tolerance.
    pub at: P3,
    /// The surface it is on, by its place among the project's, as
    /// [`Project::surface_at`] says it to within a cell. None on a face
    /// of the blank that no surface cuts.
    pub surface: Option<usize>,
    /// How far material stands from the point along the surface's normal
    /// there, into the space on the tool's side, in millimetres, where
    /// all of that is nearer this surface than another and no nearer
    /// another part of this one. Otherwise, and on no surface, `least`.
    pub thickness: f64,
    /// The least distance from the point to air, in millimetres: no more
    /// than `thickness`.
    pub least: f64,
    /// Why it was left. On no surface, not known.
    pub why: WhyLeft,
}

impl Surface {
    /// The direction out of the part into the space on the tool's side
    /// of the surface, at a point on the edge of that space: on a region
    /// its axis, on walls square to them. It is the way the distance to
    /// that space falls fastest, read over `h` either side of the point.
    /// None where the distance does not change.
    pub fn normal_at(&self, p: P3, h: f64) -> Option<V3> {
        let slope =
            |d: V3| self.distance_tool_side(p + d * h) - self.distance_tool_side(p + d * -h);
        (-V3::new(slope(V3::X), slope(V3::Y), slope(V3::Z))).unit()
    }

    /// How far a point in the space on the tool's side of the surface is
    /// from the surface itself: over a region, its height; beside walls,
    /// how far it is from them across their loop's plane. The ends of the
    /// space, where it meets another surface's or the air, are no part
    /// of the surface. None for a point outside that space.
    fn off(&self, p: P3) -> Option<f64> {
        let edge = self.distance_tool_side(p);
        if edge >= 0.0 {
            return None;
        }
        match &self.kind {
            SurfaceKind::Region(region) => Some(region.locate(p).1.abs()),
            SurfaceKind::Extrude(walls) => self.inside(walls.locate(p).0).map(|d| d.max(0.0)),
            SurfaceKind::Ruled(_) => Some(-edge),
        }
    }

    /// How far inside the space on the tool's side of the surface a
    /// point of the plane its loop is drawn in lies, measured in that
    /// plane: negative outside it. None for ruled walls, whose loop
    /// changes with the height.
    fn inside(&self, uv: [f64; 2]) -> Option<f64> {
        let out = |loops: &mut dyn Iterator<Item = &Outline>| {
            loops.fold(f64::INFINITY, |least, standing| {
                least.min(-standing.depth(uv))
            })
        };
        match &self.kind {
            SurfaceKind::Region(region) => Some(
                region
                    .true_outline()
                    .depth(uv)
                    .min(out(&mut region.true_islands().iter())),
            ),
            SurfaceKind::Extrude(walls) => {
                let own = match walls.tool_side() {
                    ToolSide::Inside => walls.true_outline().depth(uv),
                    ToolSide::Outside => -walls.true_outline().depth(uv),
                };
                let within = walls.within().map_or(f64::INFINITY, |w| w.depth(uv));
                Some(own.min(within).min(out(&mut walls.less().iter())))
            }
            SurfaceKind::Ruled(_) => None,
        }
    }

    /// Where a point lies in the plane the surface's loop is drawn in.
    fn across(&self, p: P3) -> Option<[f64; 2]> {
        match &self.kind {
            SurfaceKind::Region(region) => Some(region.locate(p).0),
            SurfaceKind::Extrude(walls) => Some(walls.locate(p).0),
            SurfaceKind::Ruled(_) => None,
        }
    }

    /// Whether a round tool of a radius, standing along the surface's
    /// axis, can cut a point of the surface without its centre coming
    /// nearer than its radius to the edge of the space on the tool's
    /// side. The centre is moved from the point straight off the nearest
    /// edge until it is a radius inside, and the tool fits where that
    /// leaves the point under it. None where the surface cannot say.
    fn fits(&self, at: P3, radius: f64, slack: f64) -> Option<bool> {
        let uv = self.across(at)?;
        let h = 1e-6 * radius.max(1.0);
        let mut centre = uv;
        for _ in 0..FIT_MOVES {
            let depth = self.inside(centre)?;
            if depth >= radius - slack {
                break;
            }
            let slope = |du: f64, dv: f64| -> Option<f64> {
                Some(
                    self.inside([centre[0] + du, centre[1] + dv])?
                        - self.inside([centre[0] - du, centre[1] - dv])?,
                )
            };
            let (gu, gv) = (slope(h, 0.0)?, slope(0.0, h)?);
            let steep = gu.phypot(gv);
            if steep.is_nan() || steep <= 0.0 {
                return None;
            }
            let go = (radius - depth) / steep;
            centre = [centre[0] + gu * go, centre[1] + gv * go];
        }
        let off = (centre[0] - uv[0]).phypot(centre[1] - uv[1]);
        Some(self.inside(centre)? >= radius - slack && off <= radius + slack)
    }
}

impl Project {
    /// The surface a place of the finished part lies on, by its place
    /// among the project's surfaces: the one the place is nearest, the
    /// first of them where several are as near. A place is as far from
    /// walls as from the edge of the space on the tool's side of them,
    /// and from a region as from the edge of its space or from its plane,
    /// whichever is farther: so a place on walls that stand on a region
    /// is on the walls. Where no surface is within `within`, the one
    /// whose space the place is nearest the edge of, which for a region
    /// with no walls stated is the side of the space over it. None when
    /// that too is farther than `within`, as a place on a face of the
    /// blank that no surface cuts is.
    pub fn surface_at(&self, at: P3, within: f64) -> Option<usize> {
        self.surface_near(at, within).map(|(surface, _)| surface)
    }

    /// The surface [`Project::surface_at`] gives, and whether the place
    /// is on the surface itself, and not only on the edge of its space.
    fn surface_near(&self, at: P3, within: f64) -> Option<(usize, bool)> {
        let edge = |surface: &Surface| surface.distance_tool_side(at).abs();
        let off = |surface: &Surface| match &surface.kind {
            SurfaceKind::Region(region) => edge(surface).max(region.locate(at).1.abs()),
            SurfaceKind::Extrude(_) | SurfaceKind::Ruled(_) => edge(surface),
        };
        let nearest = |off: &dyn Fn(&Surface) -> f64| {
            let offs = self.surfaces.iter().map(off).enumerate();
            offs.min_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|nearest| nearest.1 <= within)
                .map(|nearest| nearest.0)
        };
        let on = nearest(&off).map(|surface| (surface, true));
        on.or_else(|| nearest(&edge).map(|surface| (surface, false)))
    }

    /// How thick material stands in `stock` at a place of leftover on a
    /// surface, by its place among the project's: how far it goes on
    /// along the surface's normal there, to within a tenth of
    /// `tolerance`, where all of that is nearer this surface than any
    /// other and no nearer another part of this one. Where it is not, as
    /// in a corner, or low on walls whose floor has material on it, or
    /// where the place is on the side of a region's space and not on the
    /// region, what stands is not this surface's alone to measure, and
    /// the place's least distance to air is given.
    pub(crate) fn thickness_on(
        &self,
        surface: usize,
        stock: &Stock,
        place: &Standing,
        tolerance: f64,
    ) -> f64 {
        let cell = stock.cell();
        let on = self.surface_near(place.at, cell.max(tolerance));
        if on != Some((surface, true)) {
            return place.thickness;
        }
        let Some(normal) = self.surfaces[surface].normal_at(place.at, cell * 1e-3) else {
            return place.thickness;
        };
        let fine = 0.1 * tolerance;
        let along = stock.stands_along(place.at, normal, fine);
        // Looked at as often along the way as the stock has cells there,
        // and no less than a few times.
        let looks = ((along / cell) as usize).clamp(MEASURE_LOOKS, 16 * MEASURE_LOOKS);
        let own = (1..=looks).all(|n| {
            let t = along * n as f64 / looks as f64;
            let q = place.at + normal * t;
            let offs = self.surfaces.iter().filter_map(|other| other.off(q));
            offs.fold(f64::INFINITY, f64::min) >= t - fine.max(1e-6 * t)
        });
        if own {
            along.max(place.thickness)
        } else {
            place.thickness
        }
    }

    /// The last run pointed at a surface, by its place among the runs:
    /// one that names it, or one that goes down the circle walls are
    /// made from.
    fn last_run_at(&self, surface: usize) -> Option<usize> {
        let s = self.surfaces.get(surface)?;
        let walls = matches!(s.kind, SurfaceKind::Extrude(_));
        self.runs.iter().rposition(|run| {
            run.cut.surface() == Some(surface) || (walls && run.cut.holes().contains(&s.curve))
        })
    }

    /// Why something stands at a place on a surface, `least` from air.
    pub(crate) fn why_left(&self, surface: usize, at: P3, least: f64, tolerance: f64) -> WhyLeft {
        let Some(at_run) = self.last_run_at(surface) else {
            return WhyLeft::NoRun;
        };
        let run = &self.runs[at_run];
        // What it leaves on the surface, and what a pocket leaves on the
        // walls its floor ends at or a pass round walls on the floor
        // under them, which stands over the surface too, as a plinth:
        // the least of them that says it, and of two as much, what is
        // left on the surface.
        let beside = match run.cut {
            Cut::Pocket { leave_wall, .. } => leave_wall,
            Cut::Side { leave_floor, .. } => leave_floor,
            _ => None,
        };
        let says = |leave: Option<f64>| {
            leave.filter(|&leave| leave > 0.0 && least <= leave + LEAVE_SLACK * tolerance)
        };
        match (says(run.how.leave), says(beside)) {
            (Some(leave), Some(beside)) if beside < leave => {
                return WhyLeft::Plinth {
                    run: at_run,
                    leave: beside,
                }
            }
            (Some(leave), _) => return WhyLeft::Leave { run: at_run, leave },
            (None, Some(leave)) => return WhyLeft::Plinth { run: at_run, leave },
            (None, None) => {}
        }
        if let Some(leave) = self.left_beside(surface, run, at, least, tolerance) {
            return WhyLeft::Plinth { run: at_run, leave };
        }
        // Only a tool that goes round the surface with its axis along
        // the surface's is asked whether it fits: one that faces it goes
        // out over its edges.
        let round = matches!(run.cut, Cut::Pocket { .. } | Cut::Side { .. });
        let dia = self.tools[run.tool].tool.dia;
        let fits = round
            .then(|| self.surfaces[surface].fits(at, 0.5 * dia, tolerance))
            .flatten();
        match fits {
            Some(false) => WhyLeft::Corner { run: at_run, dia },
            _ => self
                .beyond(surface, at, tolerance)
                .map_or(WhyLeft::NotKnown, |reach| WhyLeft::Beyond {
                    run: at_run,
                    reach,
                    led: matches!(run.cut, Cut::Side { lead: Some(_), .. }),
                }),
        }
    }

    /// What a run leaves on what stands beside a surface, where a place
    /// on the surface lies in that and what the run leaves on the two
    /// together puts air as far from it: a place on a pocket's floor at
    /// the foot of its walls, or low on walls whose pass leaves stock on
    /// the floor. The nearest air is over the one and beside the other,
    /// so farther than either. None where the part does not stand beside
    /// the floor there, as at an edge the tool may run past.
    fn left_beside(
        &self,
        surface: usize,
        run: &Run,
        at: P3,
        least: f64,
        tolerance: f64,
    ) -> Option<f64> {
        let s = &self.surfaces[surface];
        let own = run.how.leave.map_or(0.0, |leave| leave.max(0.0));
        let (leave, off) = match (&run.cut, &s.kind) {
            (Cut::Pocket { leave_wall, .. }, SurfaceKind::Region(region)) => {
                let (uv, _) = region.locate(at);
                let off = self.walls_beside(s, uv, own + tolerance, tolerance)?;
                ((*leave_wall)?, off)
            }
            (Cut::Side { leave_floor, .. }, SurfaceKind::Extrude(walls)) => {
                ((*leave_floor)?, walls.locate(at).1 - walls.low())
            }
            _ => return None,
        };
        let far = own.phypot(leave - off.max(0.0));
        (off < leave && least <= far + LEAVE_SLACK * tolerance).then_some(leave)
    }

    /// How far a point of a floor's plane is from the nearest edge of the
    /// floor, where the finished part stands just past that edge, `up`
    /// over the floor. None where it does not.
    fn walls_beside(&self, floor: &Surface, uv: [f64; 2], up: f64, slack: f64) -> Option<f64> {
        let off = floor.inside(uv)?;
        let h = 1e-6;
        let along = |du: f64, dv: f64| -> Option<f64> {
            Some(floor.inside([uv[0] + du, uv[1] + dv])? - floor.inside([uv[0] - du, uv[1] - dv])?)
        };
        let (gu, gv) = (along(h, 0.0)?, along(0.0, h)?);
        let steep = gu.phypot(gv);
        if steep.is_nan() || steep <= 0.0 {
            return None;
        }
        let past = (off + slack) / steep;
        let SurfaceKind::Region(region) = &floor.kind else {
            return None;
        };
        let beside = region.at([uv[0] - gu * past, uv[1] - gv * past], up);
        (self.finished(beside) < 0.0).then_some(off)
    }

    /// The farthest from its walls a `Side` run may cut going round them,
    /// in millimetres, where the text says it: the stock it leaves on
    /// them, the tool's width and the width of stock it is stated to
    /// take. A `lead` cuts farther, along itself alone. None for any other run, for ruled walls, for a cutter on
    /// a neck, for a run that reads the width to take from the stock, and
    /// for one that comes down a helix, which stands where the text does
    /// not say.
    fn side_reach(&self, run: &Run) -> Option<f64> {
        let Cut::Side {
            walls,
            stepover,
            width,
            entry,
            ..
        } = &run.cut
        else {
            return None;
        };
        let tool = &self.tools.get(run.tool)?.tool;
        let extrude = matches!(self.surfaces.get(*walls)?.kind, SurfaceKind::Extrude(_));
        let read = stepover.is_some() && width.is_none();
        let helix = matches!(entry, Some(Entry::Helix { .. }));
        if !extrude || tool.kind == Kind::TSlotCutter || read || helix {
            return None;
        }
        let leave = run.how.leave.map_or(0.0, |leave| leave.max(0.0));
        Some(leave + tool.dia + width.unwrap_or(0.0))
    }

    /// How far from its walls the runs going round a surface may cut, when
    /// a place on it is farther from the walls than that and every run
    /// pointed at it is a `Side` run whose reach the text says: the
    /// greatest of their reaches. None otherwise.
    fn beyond(&self, surface: usize, at: P3, tolerance: f64) -> Option<f64> {
        let s = self.surfaces.get(surface)?;
        let mut reach: Option<f64> = None;
        for run in &self.runs {
            let pointed = run.cut.surface() == Some(surface) || run.cut.holes().contains(&s.curve);
            if pointed {
                let one = self.side_reach(run)?;
                reach = Some(reach.map_or(one, |most| most.max(one)));
            }
        }
        let reach = reach?;
        let off = s.inside(s.across(at)?)?;
        (off > reach + LEAVE_SLACK * tolerance).then_some(reach)
    }

    /// What stands at a place of leftover, as [`bedev_verify::leftover`]
    /// found it in `stock`: the surface it is on, to within a cell of the
    /// stock, how thick it stands along that surface's normal where that
    /// is the surface's to measure, and why it was left.
    pub fn stands(&self, stock: &Stock, place: &Standing, tolerance: f64) -> Stands {
        let surface = self.surface_at(place.at, stock.cell().max(tolerance));
        let thickness = surface.map_or(place.thickness, |s| {
            self.thickness_on(s, stock, place, tolerance)
        });
        Stands {
            at: place.at,
            surface,
            thickness,
            least: place.thickness,
            why: surface.map_or(WhyLeft::NotKnown, |s| {
                self.why_left(s, place.at, place.thickness, tolerance)
            }),
        }
    }

    /// Why something was left, as [`WhyLeft`] says it, with the run by
    /// the line it begins on.
    pub fn why_said(&self, why: &WhyLeft) -> String {
        let line = |run: usize| self.runs.get(run).map(|run| run.line);
        match *why {
            WhyLeft::Leave { run, leave } => match line(run) {
                Some(line) => format!("the run at line {line} leaves {:.3} mm", Said(leave)),
                None => why.to_string(),
            },
            WhyLeft::Plinth { run, leave } => match line(run) {
                Some(line) => format!(
                    "the run at line {line} leaves a plinth of {:.3} mm at the foot of the walls",
                    Said(leave)
                ),
                None => why.to_string(),
            },
            WhyLeft::Corner { run, dia } => match line(run) {
                Some(line) => format!(
                    "the tool of the run at line {line} is {:.3} mm across and does not fit the corner",
                    Said(dia)
                ),
                None => why.to_string(),
            },
            WhyLeft::Beyond { run, reach, led } => match line(run) {
                Some(line) => format!(
                    "the run at line {line} goes round the walls and clears nothing farther than {:.3} mm from them{}",
                    Said(reach),
                    but_the_lead(led)
                ),
                None => why.to_string(),
            },
            WhyLeft::NoRun | WhyLeft::NotKnown => why.to_string(),
        }
    }

    /// What a place of leftover says, with its surface by its name: how
    /// thick it stands along the surface's normal, where, and why. A
    /// place on no surface is said as [`Standing`] says it, by its least
    /// distance to air.
    pub fn stands_said(&self, stands: &Stands) -> String {
        let at = stands.at;
        match stands.surface.and_then(|s| self.surfaces.get(s)) {
            Some(surface) => format!(
                "{:.3} mm of rest material on `{}` at ({:.3}, {:.3}, {:.3}): {}",
                Said(stands.thickness),
                surface.name,
                Said(at.x),
                Said(at.y),
                Said(at.z),
                self.why_said(&stands.why)
            ),
            None => Standing {
                at,
                thickness: stands.least,
            }
            .to_string(),
        }
    }

    /// What a report says is left standing, a line each: how much, and
    /// whether it may be thicker where it was not measured, and then each
    /// place as [`Project::stands_said`] says it, the thickest by its
    /// least distance to air first. Nothing where nothing is left, or
    /// the leftover was not asked for.
    pub fn left_said(&self, report: &Report) -> Vec<String> {
        let Some(left) = report.leftover.as_ref().filter(|left| left.cells > 0) else {
            return Vec::new();
        };
        // The thickest place is said with the places, by its surface.
        let mut much = left.clone();
        much.deepest = None;
        let mut said = vec![much.to_string()];
        let stands = report.stands.iter().flatten();
        said.extend(stands.map(|stands| self.stands_said(stands)));
        said
    }
}
