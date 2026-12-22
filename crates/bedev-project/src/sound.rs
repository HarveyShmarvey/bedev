//! What is refused of a project's runs before anything is planned: what
//! each run's path would be refused for before the stock is looked at,
//! and a run in a setup that does not reach what it is pointed at. It is
//! asked of a text before the text is written, and of a tool before the
//! tool is offered to a run.
//!
//! Nothing here judges a run by rules of its own. A run is handed to the
//! code that plans it, with no stock, and that code stops where it would
//! first look at the stock. So what is refused here is refused by
//! planning for the same reason, and what passes may still be refused
//! once the stock is looked at.

use std::fmt;

use bedev_machine::Machine;
use bedev_ops::{Direction, Entry, Pass};

use crate::{Cut, FactsError, NamedTool, PlanError, Project, ProjectError, Run, Why};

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
}

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unfit::NoRun(kind) => write!(f, "there is no `{kind}` run"),
            Unfit::NoTarget => write!(f, "the run is pointed at nothing"),
            Unfit::NoSurface(at) => write!(f, "{}", FactsError::NoSurface(*at)),
            Unfit::NoCurve(at) => write!(f, "{}", FactsError::NoCurve(*at)),
            Unfit::Refused(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for Unfit {}

/// Reads a text and asks of it what [`Project::sound`] asks, without
/// planning anything: the project it says, or why it would be refused.
/// With the machine the project is cut on, a run in a setup that does
/// not reach what it is pointed at is refused too.
///
/// It is for a text that is about to be written, so that one that reads
/// and would stop its runs being planned is never in the file.
pub fn sound(text: &str, machine: Option<&Machine>) -> Result<Project, Unsound> {
    let project = Project::read(text).map_err(Unsound::Read)?;
    project.sound(machine).map_err(Unsound::Plan)?;
    Ok(project)
}

impl Project {
    /// Whether planning would refuse a run before it looks at the stock,
    /// asked of every run in order with nothing planned: a tool of the
    /// wrong kind or one that is not sound, a choice that is no feed,
    /// lift, depth or length a tool can move with, a hole that is not of
    /// its drill's diameter, and whatever else each kind of run refuses
    /// first. With a machine, a run in a setup that does not reach what
    /// it is pointed at is refused as [`Project::reached`] refuses it.
    /// The first run refused is the one said.
    ///
    /// A project that passes may still not plan: what depends on the
    /// stock, or on going round the surface, is found by planning.
    pub fn sound(&self, machine: Option<&Machine>) -> Result<(), PlanError> {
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
    pub fn tool_fits(&self, kind: &str, target: &[usize], tool: &NamedTool) -> Result<(), Unfit> {
        let run = self.asked(kind, target)?;
        self.made(&run, tool, None)
            .map(drop)
            .map_err(Unfit::Refused)
    }

    /// The project's tools a kind of run pointed at `target` may take, by
    /// their places, in order: those [`Project::tool_fits`] passes.
    pub fn tools_for(&self, kind: &str, target: &[usize]) -> Result<Vec<usize>, Unfit> {
        let run = self.asked(kind, target)?;
        let fits = |tool: &usize| self.made(&run, &self.tools[*tool], None).is_ok();
        Ok((0..self.tools.len()).filter(fits).collect())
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
            },
            "Side" => Cut::Side {
                walls: surface()?,
                direction,
                chord: None,
                lead: None,
                stepover: None,
            },
            "Edge" => Cut::Edge {
                walls: surface()?,
                direction,
                chord: None,
                lead: None,
            },
            "Drill" => {
                if target.is_empty() {
                    return Err(Unfit::NoTarget);
                }
                if let Some(&at) = target.iter().find(|&&at| at >= self.curves.len()) {
                    return Err(Unfit::NoCurve(at));
                }
                Cut::Drill {
                    holes: target.to_vec(),
                    depth: 1.0,
                    peck: None,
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
