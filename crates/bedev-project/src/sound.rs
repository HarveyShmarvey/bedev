//! What is refused of a project's runs before anything is planned: what
//! each run's path would be refused for before the stock is looked at,
//! and a run in a setup that does not reach what it is pointed at. It is
//! asked of a text before the text is written, and of a tool before the
//! tool is offered to a run.
//!
//! A text is judged by no rules of its own. A run is handed to the code
//! that plans it, with no stock, and that code stops where it would
//! first look at the stock. So what is refused of a text is refused by
//! planning for the same reason, and what passes may still be refused
//! once the stock is looked at.
//!
//! A tool is asked two things more, which planning does not refuse and
//! which leave a run that does not cut what it is pointed at: whether it
//! goes where the loops of a surface let a tool go, and whether a
//! drill's flutes reach as deep as its hole. Proposing runs asks the
//! same of every tool it tries, here, so a tool is offered to a run
//! only where one would be proposed for it. What else proposing asks of
//! a tool that goes down a hole is here too: whether it is as wide as
//! the hole, and whether its cone spots the hole and stays inside it.

use std::fmt;

use bedev_machine::Machine;
use bedev_ops::{spot_depth, Direction, Entry, Hole, Pass, SpotTo};
use bedev_tool::Tool;

use crate::propose::written;
use crate::{
    Cut, FactsError, HoleFacts, NamedTool, PlanError, Project, ProjectError, Run, SurfaceFacts, Why,
};

/// How near two lengths must be to be taken as one, in millimetres: a
/// tool's radius and an inside arc's, a tool's width and a gap's, or a
/// drill's flutes and the depth they reach.
pub(crate) const SAME: f64 = 0.001;

/// Why a text is refused before it is planned.
#[derive(Debug, Clone, PartialEq)]
pub enum Unsound {
    /// It does not read.
    Read(ProjectError),
    /// It reads, and a run of it cannot be planned or cannot be written.
    Plan(PlanError),
}

impl fmt::Display for Unsound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unsound::Read(e) => write!(f, "{e}"),
            Unsound::Plan(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Unsound {}

/// Why a tool is not one a kind of run may take for what it is pointed
/// at.
#[derive(Debug, Clone, PartialEq)]
pub enum Unfit {
    /// No kind of run is written with this word.
    NoRun(String),
    /// The run is pointed at nothing.
    NoTarget,
    /// The project has no surface at this place.
    NoSurface(usize),
    /// The project has no curve at this place.
    NoCurve(usize),
    /// Planning would refuse the run with the tool, and this is why.
    Refused(Why),
    /// The tool is wider than the narrowest inside arc of the surface, of
    /// this radius in millimetres, so it leaves material in the arc.
    Corner { radius: f64 },
    /// The tool is wider than the narrowest gap between the surface's
    /// loops, of this width in millimetres, so it leaves material
    /// standing there.
    Gap { gap: f64 },
    /// The tool states no flutes as long as a hole and the tool's point
    /// go below the blank's top, which is this deep in millimetres.
    TooDeep { depth: f64 },
}

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unfit::NoRun(kind) => write!(f, "there is no `{kind}` run"),
            Unfit::NoTarget => write!(f, "the run is pointed at nothing"),
            Unfit::NoSurface(at) => write!(f, "{}", FactsError::NoSurface(*at)),
            Unfit::NoCurve(at) => write!(f, "{}", FactsError::NoCurve(*at)),
            Unfit::Refused(why) => write!(f, "{why}"),
            Unfit::Corner { radius } => write!(
                f,
                "the tool is wider than the inside arc of radius {} mm",
                written(*radius)
            ),
            Unfit::Gap { gap } => write!(
                f,
                "the tool is wider than the gap of {} mm between the loops",
                written(*gap)
            ),
            Unfit::TooDeep { depth } => write!(
                f,
                "the tool has no flutes {} mm long, as deep as the hole and its point go",
                written(*depth)
            ),
        }
    }
}

impl std::error::Error for Unfit {}

/// What a tool is asked for what a run is pointed at, once planning
/// takes it.
enum Beside {
    /// Whether it goes where a surface's loops let one.
    Loops(SurfaceFacts),
    /// Whether its flutes reach as deep as each of these holes.
    Holes(Vec<HoleFacts>),
    Nothing,
}

impl Beside {
    fn fits(&self, tool: &Tool) -> Result<(), Unfit> {
        match self {
            Beside::Loops(facts) => fits_loops(tool, facts),
            Beside::Holes(holes) => holes.iter().try_for_each(|h| drill_reaches(tool, h)),
            Beside::Nothing => Ok(()),
        }
    }
}

/// Whether a tool goes where the loops of a surface let one: its radius
/// fits the narrowest inside arc, and it is no wider than the narrowest
/// gap between the loops, which a tool goes through to cut all of the
/// surface. The arc is asked first.
pub(crate) fn fits_loops(tool: &Tool, facts: &SurfaceFacts) -> Result<(), Unfit> {
    if let Some(radius) = facts.corners.radius {
        if tool.dia / 2.0 > radius + SAME {
            return Err(Unfit::Corner { radius });
        }
    }
    // A wider tool leaves material standing in the gap.
    match facts.gap {
        Some(gap) if tool.dia > gap + SAME => Err(Unfit::Gap { gap }),
        _ => Ok(()),
    }
}

/// Whether a drill's flutes reach as far below the blank's top as a hole
/// and the drill's point go.
pub(crate) fn drill_reaches(tool: &Tool, facts: &HoleFacts) -> Result<(), Unfit> {
    let depth = facts.heights.below_top + tool.point_len().unwrap_or(0.0);
    match tool.flute_len {
        Some(flutes) if flutes >= depth - SAME => Ok(()),
        _ => Err(Unfit::TooDeep { depth }),
    }
}

/// Whether two diameters are one: a tool's and the hole's it makes or
/// goes into, or two holes'.
pub(crate) fn as_wide(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME
}

/// Whether a tool spots a hole so: it has a cone that makes the spot, as
/// planning asks, and where the hole ends in a point whose tip is
/// `deepest` below its mouth, the cone's tip goes no deeper. The cone
/// and such a hole both narrow all the way down from the mouth, so a
/// cone no wider than the hole there with its tip inside it is inside
/// it.
pub(crate) fn spot_fits(tool: &Tool, hole: &Hole, to: SpotTo, deepest: Option<f64>) -> bool {
    match spot_depth(hole, tool, to) {
        Ok(depth) => deepest.is_none_or(|most| depth <= most + SAME),
        Err(_) => false,
    }
}

/// Reads a text and asks of it what [`Project::sound`] asks, without
/// planning anything: the project it says, or why it would be refused.
/// With the machine the project is cut on, a run in a setup that does
/// not reach what it is pointed at is refused too, and the project given
/// is the one to be planned for that machine, with its rates. Without it
/// the project knows no rates. What is asked here is the same with them.
///
/// It is for a text that is about to be written, so that one that reads
/// and would stop its runs being planned is never in the file.
pub fn sound(text: &str, machine: Option<&Machine>) -> Result<Project, Unsound> {
    let project = Project::read(text).map_err(Unsound::Read)?;
    project.sound(machine).map_err(Unsound::Plan)?;
    Ok(match machine {
        Some(machine) => project.planned_for(machine),
        None => project,
    })
}

impl Project {
    /// Whether planning would refuse a run before it looks at the stock,
    /// asked of every run in order with nothing planned: a tool of the
    /// wrong kind or one that is not sound, a choice that is no feed,
    /// speed, lift, depth or length a tool can move with, a hole that is not of
    /// its drill's diameter, and whatever else each kind of run refuses
    /// first. With a machine, a run in a setup that does not reach what
    /// it is pointed at is refused as [`Project::reached`] refuses it.
    /// A fixture that stands where the part is is refused first, as
    /// planning refuses it, and then the first run refused is the one
    /// said.
    ///
    /// A project that passes may still not plan: what depends on the
    /// stock, or on going round the surface, is found by planning.
    pub fn sound(&self, machine: Option<&Machine>) -> Result<(), PlanError> {
        self.fixtures_stand_clear()?;
        for (at, run) in self.runs.iter().enumerate() {
            let fail = |why| PlanError {
                line: run.line,
                why,
            };
            self.made(run, &self.tools[run.tool], None).map_err(fail)?;
            if let Some(machine) = machine {
                self.run_reached(machine, at)?;
            }
        }
        Ok(())
    }

    /// Whether a kind of run pointed at `target` may take a tool: whether
    /// planning would refuse such a run with it before looking at the
    /// stock, whatever the run's other choices. `kind` is the run's kind
    /// word, as `Drill`, and `target` what its target field names, by
    /// place: one of the project's surfaces, or for a `Drill` its curves
    /// in the order they are drilled. The tool need not be the project's.
    ///
    /// The run asked about has choices that refuse no tool: a stepover
    /// narrower than any tool, a stepdown deeper than any cutter and more
    /// stock to leave than any round at a foot. So a tool is refused for
    /// what it is and what it is pointed at: its kind, a drill's diameter
    /// and point, a break it does not cut, a cutter thicker than its
    /// walls are high.
    ///
    /// A tool planning takes is then asked what proposing a run asks of
    /// it: for a `Pocket` or a `Side`, whether it goes where the
    /// surface's loops let one, and for a `Drill`, whether its flutes
    /// reach as deep as each hole and its point go.
    pub fn tool_fits(&self, kind: &str, target: &[usize], tool: &NamedTool) -> Result<(), Unfit> {
        let run = self.asked(kind, target)?;
        self.made(&run, tool, None).map_err(Unfit::Refused)?;
        self.beside(&run)?.fits(&tool.tool)
    }

    /// The project's tools a kind of run pointed at `target` may take, by
    /// their places, in order: those [`Project::tool_fits`] passes.
    pub fn tools_for(&self, kind: &str, target: &[usize]) -> Result<Vec<usize>, Unfit> {
        let run = self.asked(kind, target)?;
        let beside = self.beside(&run)?;
        let fits = |tool: &usize| {
            let tool = &self.tools[*tool];
            self.made(&run, tool, None).is_ok() && beside.fits(&tool.tool).is_ok()
        };
        Ok((0..self.tools.len()).filter(fits).collect())
    }

    /// What a tool is asked for what a run is pointed at, besides what
    /// planning asks: of a `Pocket` or a `Side` its surface's loops, and
    /// of a `Drill` its holes. A curve that is no circle is no hole,
    /// which planning says of any tool.
    fn beside(&self, run: &Run) -> Result<Beside, Unfit> {
        Ok(match &run.cut {
            Cut::Pocket { floor: at, .. } | Cut::Side { walls: at, .. } => {
                let facts = self.surface_facts(*at, None);
                Beside::Loops(facts.map_err(|_| Unfit::NoSurface(*at))?)
            }
            Cut::Drill { holes, .. } => Beside::Holes(
                holes
                    .iter()
                    .filter_map(|&curve| self.hole_facts(curve, None).ok())
                    .collect(),
            ),
            _ => Beside::Nothing,
        })
    }

    /// A run of a kind pointed at a target, with choices that refuse no
    /// tool, to ask a tool of.
    fn asked(&self, kind: &str, target: &[usize]) -> Result<Run, Unfit> {
        // Narrower than any tool, and deeper and more than any length.
        let (least, most) = (f64::MIN_POSITIVE, f64::MAX);
        let surface = || {
            let at = *target.first().ok_or(Unfit::NoTarget)?;
            match at < self.surfaces.len() {
                true => Ok(at),
                false => Err(Unfit::NoSurface(at)),
            }
        };
        let direction = Direction::Climb;
        let cut = match kind {
            "Face" => Cut::Face {
                on: surface()?,
                stepover: least,
            },
            "Pocket" => Cut::Pocket {
                floor: surface()?,
                stepover: least,
                direction,
                chord: None,
                entry: Entry::Plunge,
                leave_wall: None,
            },
            "Side" => Cut::Side {
                walls: surface()?,
                direction,
                chord: None,
                lead: None,
                stepover: None,
                width: None,
                spring: None,
                entry: None,
                leave_floor: None,
                wear: false,
            },
            "Edge" => Cut::Edge {
                walls: surface()?,
                direction,
                chord: None,
                lead: None,
            },
            "Drill" | "Spot" | "Tap" | "Ream" | "Bore" => {
                if target.is_empty() {
                    return Err(Unfit::NoTarget);
                }
                if let Some(&at) = target.iter().find(|&&at| at >= self.curves.len()) {
                    return Err(Unfit::NoCurve(at));
                }
                let (holes, depth) = (target.to_vec(), 1.0);
                match kind {
                    "Drill" => Cut::Drill {
                        holes,
                        depth,
                        peck: None,
                    },
                    // No deeper than any cone is long.
                    "Spot" => Cut::Spot {
                        holes,
                        to: SpotTo::Depth(least),
                        dwell: None,
                    },
                    "Tap" => Cut::Tap { holes, depth },
                    "Ream" => Cut::Ream {
                        holes,
                        depth,
                        out: None,
                        dwell: None,
                    },
                    _ => Cut::Bore {
                        holes,
                        depth,
                        out: None,
                        dwell: None,
                    },
                }
            }
            _ => return Err(Unfit::NoRun(kind.to_string())),
        };
        Ok(Run {
            line: 0,
            setup: 0,
            tool: 0,
            cut,
            how: Pass {
                feed: 1.0,
                plunge: 1.0,
                lift: 1.0,
                stepdown: most,
                leave: Some(most),
            },
            spindle: 1.0,
            coolant: false,
        })
    }
}
