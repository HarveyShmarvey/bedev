//! Runs proposed for a project's surfaces and holes, from the tools and
//! presets a library keeps: the `tool` statements and `run` statements to
//! add, each run with every field it has written out, and every surface
//! and hole left out with why.
//!
//! Nothing is made up. A tool is one of the library's or the project's
//! own, chosen by what the project's facts say of what it cuts, and every
//! value of a run is a fact of the project or a value a preset gives. A
//! run a preset gives too little for is left out, not filled in, and with
//! it the runs proposed beside it for the same surface: a finishing run
//! is never proposed without the roughing run it was to follow. What is
//! proposed is read and planned before it is given, so it reads and plans
//! as it is written, and each run of it is followed with what its tool
//! has above its flutes: a run the text or the planner refuses, or whose
//! tool goes into material there, is proposed with the next tool that
//! fits, or left out with the refusal.

use std::fmt;

use bedev_machine::Machine;
use bedev_math::{Portable as _, Said, P3, V3};
use bedev_ops::{spot_depth, OpsError, SpotTo};
use bedev_path::{Path, Pose};
use bedev_stock::{side_by_side, Blank, Stock};
use bedev_surface::{Break, Outline, ToolSide};
use bedev_tool::{Kind, Silhouette, Tool};
use bedev_verify::{leftover, BodyChecked, BodyPart, Leftover, Touch, Touched, VerifyError};

use crate::report::{Checks, RunReport};
use crate::sound::{as_wide, drill_reaches, fits_loops, spot_fits, SAME};
use crate::takes::LEAVES;
use crate::{
    article, insert_after, Bottom, EditError, Fault, Library, Line, PlanError, Planned, Preset,
    PresetTool, Project, ProjectError, Run, SurfaceFacts, SurfaceKind, Takes, Thread, Unfit,
    UnitsDiffer, Why, TAKES, TOLERANCE,
};

/// How far past a surface the finished part is looked for, in
/// millimetres: near enough to find what stands at the surface's edge,
/// far enough to be clear of the surface itself.
const NEAR: f64 = 0.05;

/// How far inside the finished part a point must be to be taken to stand
/// in it, in millimetres.
const IN_PART: f64 = 1e-3;

/// How far the tip of a drill's point may stand from the tip of the cone
/// a hole states, along its axis, in millimetres.
const POINT_WITHIN: f64 = 0.005;

/// How near a corner rounder's radius must make a round's, in
/// millimetres, as reading an `Edge` run asks.
const ROUND_WITHIN: f64 = 0.01;

/// How near a chamfer mill's angle must make 90 degrees, in degrees.
const SQUARE_WITHIN: f64 = 1e-6;

/// How far apart the chords a loop is looked along by may lie from its
/// arcs, in millimetres.
const LOOKED_ALONG: f64 = 0.1;

/// How many heights between a surface and the blank's top the finished
/// part is looked for at.
const HEIGHTS: usize = 4;

/// The least and the most that the points the finished part is looked
/// for at round a region lie apart, in millimetres: half the tool's
/// width between the two.
const GRID: (f64, f64) = (0.5, 2.0);

/// What runs are proposed for.
#[derive(Debug, Clone, PartialEq)]
pub enum Scope {
    /// Every surface and hole of the project.
    Project,
    /// Those a setup, by its name, is the first to reach.
    Setup(String),
    /// These surfaces and holes, by their names.
    Named(Vec<String>),
}

/// What runs are proposed with, besides the project, its machine and the
/// library.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub scope: Scope,
    /// The material the part is cut from, as the library's presets name
    /// it. Presets for another material are not used, and with none only
    /// presets for no material are.
    pub material: Option<String>,
}

/// Runs proposed for a project, and what is left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    /// The `tool` statements to add: the library's tools the runs use
    /// that the project does not have, in the order of their numbers.
    pub tools: Vec<String>,
    /// The runs to add, in the order they are cut.
    pub runs: Vec<ProposedRun>,
    /// What runs are not proposed for, in the order of the project's
    /// surfaces and then its holes. A hole that is drilled is here too
    /// for each run down it that is not proposed and could be said why.
    pub skipped: Vec<Skipped>,
}

/// One run to add.
#[derive(Debug, Clone, PartialEq)]
pub struct ProposedRun {
    /// The setup it is cut in, by its name.
    pub setup: String,
    /// The kind of run, as `Pocket`.
    pub kind: &'static str,
    /// The tool it is cut with, by the name its text gives it: the
    /// project's own, or the one a library tool is given in `tools`.
    pub tool: String,
    /// The preset its values are taken from, by its name.
    pub preset: String,
    /// The surfaces it cuts, by their names: for a run down holes, the
    /// walls of its holes, or of the holes it opens narrower.
    pub surfaces: Vec<String>,
    /// The `run` statement.
    pub text: String,
}

/// What a proposed `Pocket` or `Side` run leaves standing in the space
/// on the tool's side of the surface it is pointed at, in the stock as
/// the run leaves it. Where a surface is roughed and then finished, it
/// is said of the run that finishes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    /// Which of the proposal's runs, from zero.
    pub run: usize,
    /// The surface's name.
    pub surface: String,
    /// What stands there, counted and measured as [`leftover`] does
    /// against that surface alone: its volume, and the thickest place
    /// found. Something always stands: a run that leaves nothing has no
    /// note.
    ///
    /// `deepest` says how thick that place stands as a report says it
    /// of a place on the surface: along the surface's normal where that
    /// is the surface's to measure, and otherwise by its least distance
    /// to air. The one place listed, the same place, keeps the least
    /// distance.
    pub standing: Leftover,
}

/// Says what a run leaves standing over its surface: the volume, the
/// thickest place found and how thick it stands there along the surface's
/// normal, and whether it may be thicker where it was not measured.
impl fmt::Display for Left {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.1} cubic mm of rest material over `{}`",
            Said(self.standing.volume),
            self.surface
        )?;
        if let Some(deepest) = self.standing.deepest {
            write!(
                f,
                ", the thickest {:.3} mm at ({:.3}, {:.3}, {:.3})",
                Said(deepest.thickness),
                Said(deepest.at.x),
                Said(deepest.at.y),
                Said(deepest.at.z)
            )?;
        }
        if self.standing.unprobed > 0 {
            write!(f, ", and it may be thicker where it was not measured")?;
        }
        Ok(())
    }
}

/// A proposal, with what its pockets and sides leave standing.
#[derive(Debug, Clone, PartialEq)]
pub struct Noted {
    pub proposal: Proposal,
    /// What each `Pocket` or `Side` run that leaves something standing
    /// over its own surface leaves, in the runs' order.
    pub left: Vec<Left>,
}

impl Noted {
    /// The proposal's text, as [`Proposal::text`] gives it, with what a
    /// run leaves standing said in a comment under it.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for line in &self.proposal.tools {
            out.push_str(line);
            out.push('\n');
        }
        for (at, run) in self.proposal.runs.iter().enumerate() {
            out.push_str(&run.text);
            out.push('\n');
            for left in self.left.iter().filter(|left| left.run == at) {
                out.push_str(&format!("# Leaves: {left}\n"));
            }
        }
        for s in &self.proposal.skipped {
            out.push_str(&format!("# Not proposed: {s}\n"));
        }
        out
    }
}

/// A surface or a hole no run is proposed for.
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    /// The surface's name, or the hole's curve's.
    pub name: String,
    /// The surfaces it would have cut: the surface itself, or a hole's
    /// walls where it has them.
    pub surfaces: Vec<String>,
    pub why: Skip,
    /// Where it is, in the part's frame: for a hole the centre of its
    /// mouth, and for a surface a point of it, chosen by why it is left
    /// out.
    ///
    /// For [`Skip::Corner`], the corner: the middle of the first arc of
    /// that radius that curves round the tool, or the first sharp inside
    /// corner where the radius is nothing, on a region's plane, at the
    /// low end of walls, and on the loop of ruled walls that has it. For
    /// [`Skip::Gap`], the point of its loop where the gap is: where a
    /// region's loop or island comes nearest another of them, on its
    /// plane, or where walls' loop comes nearest a loop that bounds the
    /// space on the tool's side of them, at their low end. For
    /// [`Skip::Overhung`], the first point round the walls' loop, at
    /// their high end, that the part is found standing over. For
    /// [`Skip::FootRound`], the first corner of the walls' loop, the
    /// round's radius above their low end, where the round meets them.
    ///
    /// For any other reason: the middle of the box round a region's loop
    /// where the region holds it, and otherwise the first corner of its
    /// loop; the first corner of walls' loop, half way up them; and half
    /// way up the ruling that leaves the first corner of ruled walls'
    /// low loop.
    pub place: P3,
    /// The direction a tool cutting it stands along, of unit length: a
    /// hole's axis, out of its mouth, or the surface's, as
    /// [`crate::Surface::axis`] gives it.
    pub axis: V3,
    /// The tool that came nearest to cutting it, where the reason it is
    /// left out is that every tool fails one test and the test measures
    /// by how much: the tool that fails it by least. Of two that fail it
    /// by as much, the one tried first: the project's own before the
    /// library's, each in the order it is kept, but for end mills and
    /// cutters on a neck, which are tried widest first, of two as wide
    /// those with no corner first, and for tools that spot, those a
    /// `Spot` preset names first.
    ///
    /// - [`Skip::Corner`] with a radius: the narrowest tool, which is
    ///   wider than the arc by least. None for a sharp corner, which no
    ///   tool is measured against.
    /// - [`Skip::Gap`]: the narrowest tool, which fits the arcs and is
    ///   wider than the gap by least.
    /// - [`Skip::Overhung`]: where every cutter on a neck is thicker than
    ///   the walls are high, the thinnest; and where one is thin enough
    ///   and each is too wide for the walls' loops, the narrowest, as
    ///   for [`Skip::Corner`] and [`Skip::Gap`]. None where there is no
    ///   such cutter, or none states how thick it is.
    /// - [`Skip::FootRound`]: of the tools that would cut the walls, the
    ///   one whose corner's radius, nothing where it states none, is
    ///   nearest the round's.
    /// - [`Skip::TooDeep`]: of the drills of the hole's diameter and
    ///   point, the one whose flutes fall short by least of how deep the
    ///   hole and its own point go. One that states no flutes falls
    ///   short by more than any that does. The depth the reason says is
    ///   the hole's with this drill's point.
    /// - [`Skip::NoDrill`]: the drill nearest the hole's diameter, and
    ///   of those as near, the one whose point's length is nearest that
    ///   of the cone the hole states; a drill that states no point is
    ///   farther than any that does.
    /// - [`Skip::NoSpotTool`]: of the tools with a `Spot` preset whose
    ///   cone is as wide as the mouth at every hole, the one whose tip
    ///   goes past the tip of a hole's own point by least; and where
    ///   there is none, the one whose cone is narrower than the mouth by
    ///   least. None where every such tool is refused for something
    ///   else: no cone, or one of another angle than a chamfer takes.
    ///
    /// None for every other reason.
    pub nearest: Option<Nearest>,
}

/// Says what is left out by its name and why, and after that the tool
/// that came nearest, where there is one, as [`Tried`] says a tool.
impl fmt::Display for Skipped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.why)?;
        match &self.nearest {
            Some(nearest) => write!(f, ", and {nearest} came nearest"),
            None => Ok(()),
        }
    }
}

/// The tool that came nearest to cutting what is left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Nearest {
    /// The tool, said as [`Tried::tool`] is.
    pub tool: String,
    /// Whether the tool is the library's and not the project's.
    pub library: bool,
}

impl fmt::Display for Nearest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", whose(self.library), self.tool)
    }
}

/// Why something is left out, with the tool that came nearest where the
/// reason has one.
#[derive(Debug, Clone)]
struct Out {
    why: Skip,
    nearest: Option<Nearest>,
}

impl From<Skip> for Out {
    fn from(why: Skip) -> Out {
        Out { why, nearest: None }
    }
}

impl Out {
    /// A surface or a hole left out for this, by where it comes among
    /// what is left out, its name and the surfaces it would have cut.
    fn leaves(&self, project: &Project, key: usize, name: &str, surfaces: &[String]) -> Skipped {
        let (place, axis) = place::of(project, key, &self.why);
        Skipped {
            name: name.to_string(),
            surfaces: surfaces.to_vec(),
            why: self.why.clone(),
            place,
            axis,
            nearest: self.nearest.clone(),
        }
    }
}

/// Why no run is proposed for a surface or a hole. Lengths are
/// millimetres.
#[derive(Debug, Clone, PartialEq)]
pub enum Skip {
    /// A run of the project already cuts it.
    Cut,
    /// No setup holds a tool along the axis it is cut along on the
    /// machine.
    NoSetup,
    /// Nothing of the blank stands over it: the blank's top along its
    /// axis is no higher than it, so there is nothing to cut.
    NothingStands,
    /// Neither the library nor the project has a tool of a kind that
    /// cuts it.
    NoTool(&'static str),
    /// Every tool of the kind that cuts it is wider than its narrowest
    /// inside arc, of this radius, or it has a sharp inside corner that
    /// no tool goes into, where the radius is nothing.
    Corner { radius: f64 },
    /// Every tool that fits its inside arcs is wider than the narrowest
    /// gap between its loops, of this width, which a tool goes through to
    /// cut all of it.
    Gap { gap: f64 },
    /// The flutes of every drill that fits the hole are shorter than it
    /// and the drill's point go below the blank's top, which is this deep
    /// with the drill whose flutes fall short by least.
    TooDeep { depth: f64 },
    /// No drill is of the hole's diameter, or with a point that leaves
    /// the cone the hole states.
    NoDrill { dia: f64 },
    /// The hole has no walls, which say how deep it goes.
    NoWalls,
    /// The hole is drilled and not spotted first: the library keeps
    /// `Spot` presets, and no tool one of them is for has a cone this
    /// wide at the hole's mouth that stays inside the hole.
    NoSpotTool { mouth: f64 },
    /// The hole is drilled and not tapped: a tap goes into a hole of its
    /// diameter, this one, and nothing in a project's text says a hole
    /// has a thread. The tool is said as [`Tried::tool`] is.
    NoThread { tool: String, library: bool },
    /// The hole is drilled and not tapped: it states a thread of this
    /// diameter and pitch, and neither the library nor the project has a
    /// tap that cuts it.
    NoTap { dia: f64, pitch: f64 },
    /// The hole is drilled and not tapped: a tap cuts the thread it
    /// states and goes into a hole of this diameter, which the hole is
    /// not. The tool is said as [`Tried::tool`] is.
    TapHole {
        tool: String,
        library: bool,
        into: f64,
    },
    /// The hole is drilled and not reamed or bored: a reamer or a boring
    /// bar is of its diameter, this one, and no narrower circle at its
    /// centre says it is opened for one. The tool is said as
    /// [`Tried::tool`] is.
    NoNarrower { tool: String, library: bool },
    /// The part stands over the walls, so only a cutter on a neck comes
    /// to them, and no `TSlotCutter` fits them.
    Overhung,
    /// No end mill has a corner the radius of the round at the walls'
    /// foot.
    FootRound { radius: f64 },
    /// No tool cuts the break at the walls' high end: a chamfer mill whose
    /// angle makes 90 degrees, or a corner rounder of the round's radius.
    NoBreakTool(Break),
    /// No preset is for this kind of run with the tool, by its name, and
    /// the material asked for. `materials` are those presets for both are
    /// for besides.
    NoPreset {
        run: &'static str,
        tool: String,
        materials: Vec<String>,
    },
    /// The preset for the run gives no value for fields the run needs.
    /// Where it is a roughing run's, the finishing run is left out with
    /// it.
    PresetLacks {
        run: &'static str,
        preset: String,
        fields: Vec<&'static str>,
    },
    /// The run is refused with every tool that fits, by the text, by the
    /// planner, or because the tool above its flutes goes into material.
    /// This is why the first whose run was planned is refused, if one
    /// was, for what it touches; and otherwise why the first is: the
    /// widest, which would have been proposed.
    Refused(Refusal),
}

/// Why a proposed run was refused.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    /// The text with it does not read.
    Read(Tried<Fault>),
    /// It reads, and its path cannot be planned.
    Plan(Tried<Why>),
    /// It is planned, and the tool above its flutes goes into material.
    Touches(Tried<Touches>),
}

/// The tool above its flutes going into material in a run that was
/// tried: the deepest it went.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touches {
    /// Which part of the tool.
    pub part: BodyPart,
    /// What it went into.
    pub into: Touched,
    /// How deep, in millimetres.
    pub depth: f64,
    /// Whether the tool's flutes, and its neck where it is a cutter on
    /// one, reach as far below the blank's top as what the run cuts
    /// goes. Where they do not, that is said with the touch.
    pub flutes_reach: bool,
    /// The deepest point found, in the part's frame, as
    /// [`Touch::at`] says it.
    pub at: P3,
    /// Where the tool stood, in the part's frame: of the two poses that
    /// the step of the run's path on which it went deepest goes between,
    /// the one whose tip is lower along the axis of the pose the step
    /// arrives at, and where neither is lower, the pose it arrives at.
    pub stood: Pose,
}

impl fmt::Display for Touches {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let into = match self.into {
            Touched::Stock => "the stock",
            Touched::FinishedPart => "the finished part",
            Touched::Fixture(_) => "a fixture",
        };
        if !self.flutes_reach {
            write!(f, "its flutes do not reach all the way down, and ")?;
        }
        write!(
            f,
            "the tool's {} goes {:.3} mm into {into}",
            self.part,
            Said(self.depth)
        )
    }
}

/// A run that was tried and refused, and why. It is said by what it was,
/// since it stands on no line of the project's file.
#[derive(Debug, Clone, PartialEq)]
pub struct Tried<E> {
    /// The kind of run, as `Pocket`.
    pub run: &'static str,
    /// The tool it was tried with: by its name in the project, or by the
    /// library's name for it where it is the library's.
    pub tool: String,
    /// Whether the tool is the library's and not the project's.
    pub library: bool,
    /// The preset its values were taken from, by its name.
    pub preset: String,
    pub why: E,
}

impl<E: fmt::Display> fmt::Display for Tried<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} `{}` run with {}{} and preset {}: {}",
            article(self.run),
            self.run,
            whose(self.library),
            self.tool,
            self.preset,
            self.why
        )
    }
}

/// What is said before the name of a tool that is the library's and not
/// the project's.
fn whose(library: bool) -> &'static str {
    match library {
        true => "the library's ",
        false => "",
    }
}

/// Why nothing could be proposed.
#[derive(Debug, Clone, PartialEq)]
pub enum ProposeError {
    /// The project's text does not read.
    Read(ProjectError),
    /// The library and the project are written in different units.
    Units(UnitsDiffer),
    /// A run the project already has cannot be planned, so nothing after
    /// it can be.
    Plan(PlanError),
    /// What is proposed could not be put into the text.
    Edit(EditError),
    /// A run that was planned could not be checked above its tool's
    /// flutes.
    Check(VerifyError),
    /// The setup the scope names is not the project's.
    NoSetup(String),
}

impl fmt::Display for Skip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Skip::Cut => write!(f, "a run already cuts it"),
            Skip::NoSetup => write!(f, "no setup holds a tool along its axis on the machine"),
            Skip::NothingStands => write!(f, "nothing of the blank stands over it"),
            Skip::NoTool(kind) => write!(f, "there is no `{kind}`"),
            Skip::Corner { radius } if *radius > 0.0 => write!(
                f,
                "every tool that would cut it is wider than its inside arc of radius {}",
                written(*radius)
            ),
            Skip::Corner { .. } => write!(f, "no tool goes into its sharp inside corner"),
            Skip::Gap { gap } => write!(
                f,
                "every tool that would cut it is wider than the gap of {} between its loops",
                written(*gap)
            ),
            Skip::TooDeep { depth } => write!(
                f,
                "no drill that fits it has flutes {} long, as deep as it and its point go",
                written(*depth)
            ),
            Skip::NoDrill { dia } => write!(
                f,
                "no drill is {} across with a point that leaves its bottom",
                written(*dia)
            ),
            Skip::NoWalls => write!(f, "no walls say how deep the hole goes"),
            Skip::NoSpotTool { mouth } => write!(
                f,
                "no tool with a `Spot` preset has a cone {} across at its mouth that stays inside it",
                written(*mouth)
            ),
            Skip::NoThread { tool, library } => write!(
                f,
                "nothing says it has a thread, which {}{tool} would cut",
                whose(*library)
            ),
            Skip::NoTap { dia, pitch } => write!(
                f,
                "no `Tap` cuts its thread {} across with a pitch of {}",
                written(*dia),
                written(*pitch)
            ),
            Skip::TapHole {
                tool,
                library,
                into,
            } => write!(
                f,
                "{}{tool} cuts its thread and goes into a hole {} across, which it is not",
                whose(*library),
                written(*into)
            ),
            Skip::NoNarrower { tool, library } => write!(
                f,
                "no narrower `Circle` at its centre says it is opened for {}{tool}",
                whose(*library)
            ),
            Skip::Overhung => write!(
                f,
                "the part stands over them and no `TSlotCutter` fits them"
            ),
            Skip::FootRound { radius } => write!(
                f,
                "no end mill has a corner of radius {}, the round at their foot",
                written(*radius)
            ),
            Skip::NoBreakTool(Break::Chamfer(_)) => {
                write!(f, "no `ChamferMill` cuts its chamfer at 45 degrees")
            }
            Skip::NoBreakTool(Break::Round(radius)) => write!(
                f,
                "no `CornerRounder` cuts its round of radius {}",
                written(*radius)
            ),
            Skip::NoPreset {
                run,
                tool,
                materials,
            } => {
                write!(
                    f,
                    "no preset is for {} `{run}` run with {tool}",
                    article(run)
                )?;
                match materials.as_slice() {
                    [] => Ok(()),
                    _ => write!(
                        f,
                        " and this material; there are for {}",
                        materials.join(", ")
                    ),
                }
            }
            Skip::PresetLacks {
                run,
                preset,
                fields,
            } => write!(
                f,
                "preset {preset} gives {} `{run}` run no {}",
                article(run),
                fields
                    .iter()
                    .map(|field| format!("`{field}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Skip::Refused(Refusal::Read(tried)) => write!(f, "the text refuses it as {tried}"),
            Skip::Refused(Refusal::Plan(tried)) => write!(f, "it cannot be planned as {tried}"),
            Skip::Refused(Refusal::Touches(tried)) => write!(f, "it cannot be cut as {tried}"),
        }
    }
}

impl fmt::Display for ProposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProposeError::Read(e) => write!(f, "{e}"),
            ProposeError::Units(e) => write!(f, "{e}"),
            ProposeError::Plan(e) => write!(f, "the project's own runs cannot be planned: {e}"),
            ProposeError::Edit(e) => write!(f, "{e}"),
            ProposeError::Check(e) => write!(f, "{e}"),
            ProposeError::NoSetup(name) => write!(f, "the project has no setup `{name}`"),
        }
    }
}

impl std::error::Error for ProposeError {}

/// A length as a project writes it: to a ten-thousandth, with no more
/// decimals than it needs.
pub(crate) fn written(v: f64) -> String {
    let snapped = (v * 1e4).round() / 1e4;
    let text = format!("{snapped:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".to_string(),
        text => text.to_string(),
    }
}

/// A tool a run may be proposed with: one of the project's, or one of
/// the library's that the project does not have.
#[derive(Debug, Clone)]
struct Kept {
    tool: Tool,
    /// The library's own name for it, where it is the library's.
    library: Option<String>,
    /// Its kind word and fields, as the library writes them, to be given
    /// to the project.
    given: Option<(String, Vec<(String, String)>)>,
    /// Its number in the project: its own, or the one it is to be given.
    number: u32,
}

impl Kept {
    fn name(&self) -> String {
        format!("T{}", self.number)
    }

    /// What the tool is said by where no text names it: the library's
    /// name for it and that it is the library's, or its name in the
    /// project.
    fn said(&self) -> (String, bool) {
        match (&self.library, self.given.is_some()) {
            (Some(name), true) => (name.clone(), true),
            _ => (self.name(), false),
        }
    }

    /// The tool as the one that came nearest.
    fn nearest(&self) -> Nearest {
        let (tool, library) = self.said();
        Nearest { tool, library }
    }

    /// A run of a draft that was refused with this tool, and why.
    fn tried<E>(&self, draft: &Draft, why: E) -> Tried<E> {
        let (tool, library) = self.said();
        Tried {
            run: draft.kind,
            tool,
            library,
            preset: draft.preset.clone(),
            why,
        }
    }

    fn line(&self) -> Option<String> {
        let (kind, fields) = self.given.as_ref()?;
        let fields: Vec<String> = fields.iter().map(|(n, v)| format!("{n}={v}")).collect();
        Some(format!(
            "tool {} {kind}({})",
            self.name(),
            fields.join(", ")
        ))
    }
}

/// The tools of the project and then those of the library it does not
/// have, each library tool numbered as the library gives it: its own
/// number where neither the project nor a library tool before it has
/// taken it, and otherwise the smallest number not taken.
fn kept_tools(project: &Project, library: &Library) -> Vec<Kept> {
    let mut kept: Vec<Kept> = project
        .tools
        .iter()
        .map(|t| Kept {
            tool: t.tool.clone(),
            library: library
                .tools
                .iter()
                .find(|l| l.tool.tool == t.tool)
                .map(|l| l.tool.name.clone()),
            given: None,
            number: t.id.0,
        })
        .collect();
    for l in &library.tools {
        if project.tools.iter().any(|t| t.tool == l.tool.tool) {
            continue;
        }
        let number = free(&kept, l.tool.id.0);
        kept.push(Kept {
            tool: l.tool.tool.clone(),
            library: Some(l.tool.name.clone()),
            given: Some((l.kind.clone(), l.fields.clone())),
            number,
        });
    }
    kept
}

/// A tool's own number where no tool has it, and otherwise the smallest
/// that none has.
fn free(kept: &[Kept], own: u32) -> u32 {
    let taken = |n: u32| kept.iter().any(|k| k.number == n);
    match taken(own) {
        false => own,
        true => (1..).find(|n| !taken(*n)).unwrap_or(own),
    }
}

/// What a run proposed is: its kind, tool and preset, and its fields.
#[derive(Debug, Clone)]
struct Draft {
    kind: &'static str,
    setup: usize,
    /// Which of the kept tools.
    tool: usize,
    preset: String,
    /// The field that names what it cuts, and the names.
    target: (&'static str, String),
    /// Values that are facts of the project, as a drill's depth.
    facts: Vec<(&'static str, String)>,
    /// What the preset gives.
    fields: Vec<(&'static str, String)>,
    surfaces: Vec<usize>,
    /// Whether the tool's flutes do not reach as far below the blank's
    /// top as the run cuts, which is said of it where its tool touches.
    short: bool,
}

/// Something runs are proposed for: a surface, or holes alike drilled by
/// one run.
#[derive(Debug, Clone)]
struct Job {
    /// Where it comes among a setup's runs: its kind of run, how high it
    /// stands, and its place in the project.
    order: (usize, usize, f64, usize),
    /// What it is named by when it is left out: where that comes among
    /// what is left out, its name and the surfaces it would cut.
    names: Vec<(usize, String, Vec<String>)>,
    /// The runs to try, best first: each the runs that cut it with one
    /// tool, roughing before finishing.
    tries: Vec<Vec<Draft>>,
    /// Why none is proposed when none of the tries is left.
    otherwise: Out,
    /// What is said of its holes where runs are proposed for it: what
    /// else the library could do to them and the project does not say.
    notes: Vec<(usize, Skipped)>,
    /// The `holes` of the `Drill` run its own runs come before. They are
    /// proposed only where that run is.
    before: Option<String>,
    /// The circles its holes are opened at, which its first tries
    /// drill, each by where it comes among what is left out and its
    /// name; and why they are left out where the runs proposed do not
    /// drill them and none was refused.
    opened_at: Vec<(usize, String)>,
    unopened: Out,
    /// Where its holes state a thread, why they are not tapped where the
    /// runs proposed do not tap them and none was refused.
    untapped: Option<Out>,
}

impl Job {
    /// A job that says nothing more of what it cuts and comes before no
    /// run.
    fn of(
        order: (usize, usize, f64, usize),
        names: Vec<(usize, String, Vec<String>)>,
        tries: Vec<Vec<Draft>>,
        otherwise: impl Into<Out>,
    ) -> Job {
        Job {
            order,
            names,
            tries,
            otherwise: otherwise.into(),
            notes: Vec::new(),
            before: None,
            opened_at: Vec::new(),
            unopened: Skip::NoWalls.into(),
            untapped: None,
        }
    }
}

/// The kinds of run, in the order a setup's runs are cut in. A `Ream` or
/// a `Bore` comes with the `Drill` that opens its holes.
const PHASES: [&str; 6] = ["Face", "Pocket", "Side", "Spot", "Drill", "Edge"];

fn phase(kind: &str) -> usize {
    PHASES
        .iter()
        .position(|k| *k == kind)
        .unwrap_or(PHASES.len())
}

/// What a kind of run is written with.
fn run_takes(kind: &str) -> &'static Takes {
    TAKES
        .iter()
        .find(|t| t.line == Line::Run && t.kind == Some(kind))
        .expect("every kind of run is in TAKES")
}

/// Proposes runs for a project's surfaces and holes that no run cuts yet,
/// as far as the scope asks, with the library's tools and presets and the
/// machine the project is cut on.
///
/// For each surface and hole with something of the blank over it, in
/// the setup that first reaches it: a
/// `Face` for a region with nothing of the part beyond its edges, and a
/// `Pocket` for any other region; a `Side` for walls, with a
/// `TSlotCutter` where the part stands over them; a `Drill` for holes
/// that go through or end in a point, those alike in one run; and an
/// `Edge` for walls that state a chamfer or a round. A `Face`, a `Pocket`
/// and a `Side` are roughed with a preset that leaves stock, where the
/// library has one, and finished with one that does not. A setup's runs
/// are cut in that order of kinds, the higher before the lower.
///
/// Where the library keeps a `Spot` preset, a hole that is drilled is
/// spotted first, in a `Spot` before the setup's `Drill` runs: to the
/// chamfer its walls state, or to a mouth of its own diameter. A hole
/// that goes through and has a narrower circle with no walls at its
/// centre is opened there, where a reamer or a boring bar is of its
/// diameter: a `Drill` at the circle and then a `Ream` or a `Bore`. A
/// hole whose circle states a thread is drilled and then tapped, in a
/// `Tap` with a tap of that diameter and pitch that goes into a hole of
/// its diameter, to the depth its walls go; where none is proposed the
/// hole is drilled and why is said of it. No `Tap` is proposed for a
/// hole that states no thread; a tap that would go into such a hole,
/// and a reamer or a boring bar as wide as a hole with no circle to
/// open it at, are said of the hole among what is left out, though the
/// hole is drilled.
///
/// An end mill is the widest whose radius fits the narrowest inside arc
/// of what it cuts and that is no wider than the narrowest gap between
/// its loops: of those, the widest whose flutes reach as far below the
/// blank's top as what it cuts goes, and where planning takes none of
/// them, the widest of the rest. How long flutes must be is planning's
/// to say, which asks that they be as long as one level of the run is
/// deep: a tool planning refuses gives way to the next. A drill is one of
/// the hole's diameter and point whose flutes reach its depth and point.
/// Of two alike, the project's own comes first, then the library's in its
/// order.
///
/// What is proposed is read and planned, the project's own runs with it,
/// in the order the text will cut them, and each run proposed is
/// followed with what its tool has above its flutes, against the stock
/// the runs before it leave: none is proposed whose neck, shank or
/// holder goes into material. So the proposal plans: planning takes as
/// long as it takes, and the window asks for one off the thread that
/// draws.
pub fn propose(
    text: &str,
    machine: &Machine,
    library: &Library,
    asked: &Asked,
) -> Result<Proposal, ProposeError> {
    let (proposal, _) = proposed(text, machine, library, asked)?;
    Ok(proposal)
}

/// Proposes as [`propose`] does, the same runs, and says what each
/// `Pocket` or `Side` run proposed leaves standing in the space on the
/// tool's side of its own surface: an arm narrower than the tool, a gap
/// the tool cannot enter, a corner it does not turn in, or stock past
/// its one pass round walls. A later run meets what stands there. It is
/// measured in the stock the proposal was planned through, as the run
/// leaves it, so nothing is planned again; how finely is the stock's
/// cell and [`TOLERANCE`], as [`Project::fineness`] says them.
pub fn propose_noted(
    text: &str,
    machine: &Machine,
    library: &Library,
    asked: &Asked,
) -> Result<Noted, ProposeError> {
    let (proposal, ends) = proposed(text, machine, library, asked)?;
    let project = Project::read(text).map_err(ProposeError::Read)?;
    // Each surface a pocket or a side is the last to cut, with the run
    // and the stock it leaves.
    let mut asked_of: Vec<(usize, usize, &Stock)> = Vec::new();
    for (at, planned) in ends.iter().enumerate() {
        let (Some(planned), run) = (planned, &proposal.runs[at]) else {
            continue;
        };
        if !matches!(run.kind, "Pocket" | "Side") {
            continue;
        }
        for name in &run.surfaces {
            if let Some(surface) = project.surfaces.iter().position(|s| &s.name == name) {
                asked_of.push((at, surface, &planned.after));
            }
        }
    }
    let measured = side_by_side(asked_of.len(), |n| {
        let (_, at, stock) = asked_of[n];
        let surface = &project.surfaces[at];
        // The blank less the space on the tool's side of this surface
        // alone: what stands in that space is all that is left over.
        let kept = |p: P3| {
            project
                .stock
                .distance(p)
                .max(-surface.distance_tool_side(p))
        };
        let mut standing = leftover(&kept, stock, TOLERANCE, 1)?;
        if let Some(deepest) = &mut standing.deepest {
            deepest.thickness = project.thickness_on(at, stock, deepest, TOLERANCE);
        }
        Ok(standing)
    });
    let mut left = Vec::new();
    for ((run, surface, _), standing) in asked_of.iter().zip(measured) {
        let standing = standing.map_err(ProposeError::Check)?;
        if standing.cells > 0 {
            left.push(Left {
                run: *run,
                surface: project.surfaces[*surface].name.clone(),
                standing,
            });
        }
    }
    Ok(Noted { proposal, left })
}

/// The proposal, and for each of its runs that is the last of the runs
/// proposed for what it cuts, what was planned of it.
fn proposed(
    text: &str,
    machine: &Machine,
    library: &Library,
    asked: &Asked,
) -> Result<(Proposal, Vec<Option<Planned>>), ProposeError> {
    let project = Project::read(text).map_err(ProposeError::Read)?;
    if library.units != project.units {
        return Err(ProposeError::Units(UnitsDiffer {
            library: library.units,
            project: project.units,
        }));
    }
    if let Scope::Setup(name) = &asked.scope {
        if !project.setups.iter().any(|s| &s.name == name) {
            return Err(ProposeError::NoSetup(name.clone()));
        }
    }
    let kept = kept_tools(&project, library);
    // The project with every tool of the library it may be given, so the
    // fields a run needs are asked of the tools it names.
    let lines: Vec<String> = kept.iter().filter_map(Kept::line).collect();
    let tooled = with_tools(text, &lines).map_err(ProposeError::Edit)?;
    let with = Project::read(&tooled).map_err(ProposeError::Read)?;
    let mut ask = Ask {
        project: &project,
        with: &with,
        machine,
        library,
        kept: &kept,
        material: asked.material.as_deref(),
        skipped: Vec::new(),
    };
    let mut jobs = ask.jobs(&asked.scope);
    jobs.sort_by(|a, b| {
        (a.order.0, a.order.1)
            .cmp(&(b.order.0, b.order.1))
            .then(b.order.2.total_cmp(&a.order.2))
            .then(a.order.3.cmp(&b.order.3))
    });
    let unasked = std::mem::take(&mut ask.skipped);
    // A job whose runs come before a `Drill` run is tried with it, and
    // where that run is not proposed, the rest is tried again without
    // the job: what is proposed is planned as it is proposed.
    let (tried, skipped) = loop {
        let mut skipped = unasked.clone();
        let tried = tried(&tooled, machine, &kept, &jobs, &mut skipped)?;
        let drilled: Vec<&str> = tried
            .iter()
            .flatten()
            .flat_map(|(drafts, _)| drafts)
            .filter(|draft| draft.kind == "Drill")
            .map(|draft| draft.target.1.as_str())
            .collect();
        let stays = |job: &Job| match &job.before {
            Some(holes) => drilled.contains(&holes.as_str()),
            None => true,
        };
        let stay: Vec<bool> = jobs.iter().map(stays).collect();
        if stay.iter().all(|stays| *stays) {
            break (tried, skipped);
        }
        let mut stay = stay.into_iter();
        jobs.retain(|_| stay.next().unwrap_or(true));
    };
    let mut ends = Vec::new();
    let mut chosen = Vec::new();
    for (drafts, planned) in tried.into_iter().flatten() {
        ends.extend(drafts.iter().skip(1).map(|_| None));
        ends.extend(drafts.last().map(|_| planned));
        chosen.push(drafts);
    }
    Ok((finished(&project, &with, &kept, chosen, skipped), ends))
}

/// What proposing asks of the project and the library.
struct Ask<'a> {
    project: &'a Project,
    /// The project with every library tool it may be given.
    with: &'a Project,
    machine: &'a Machine,
    library: &'a Library,
    kept: &'a [Kept],
    material: Option<&'a str>,
    skipped: Vec<(usize, Skipped)>,
}

impl Ask<'_> {
    /// A job for each surface and hole the scope asks for, and what is
    /// left out before any run is tried.
    fn jobs(&mut self, scope: &Scope) -> Vec<Job> {
        let p = self.project;
        let holes = self.holes();
        // Hole walls are cut by the drill that makes the hole.
        let drilled: Vec<usize> = holes.iter().filter_map(|h| h.walls).collect();
        let cut_surfaces: Vec<usize> = p.runs.iter().filter_map(|r| r.cut.surface()).collect();
        let cut_holes: Vec<usize> = p.runs.iter().flat_map(|r| r.cut.holes().to_vec()).collect();
        let first_setup =
            |setups: &Option<Vec<usize>>| setups.as_ref().and_then(|s| s.first().copied());
        let in_scope = |name: &str, setup: Option<usize>| match scope {
            Scope::Project => true,
            Scope::Setup(wanted) => setup.is_some_and(|s| &p.setups[s].name == wanted),
            Scope::Named(names) => names.iter().any(|n| n == name),
        };
        let mut jobs = Vec::new();
        for (at, s) in p.surfaces.iter().enumerate() {
            if drilled.contains(&at) {
                continue;
            }
            let facts = p
                .surface_facts(at, Some(self.machine))
                .expect("every surface of the project has facts");
            let setup = first_setup(&facts.setups);
            if !in_scope(&s.name, setup) {
                continue;
            }
            let skip = |why: Skip| {
                let surfaces = [s.name.clone()];
                (at, Out::from(why).leaves(p, at, &s.name, &surfaces))
            };
            if cut_surfaces.contains(&at) {
                self.skipped.push(skip(Skip::Cut));
                continue;
            }
            let Some(setup) = setup else {
                self.skipped.push(skip(Skip::NoSetup));
                continue;
            };
            if facts.heights.below_top <= SAME {
                self.skipped.push(skip(Skip::NothingStands));
                continue;
            }
            let made = match &s.kind {
                SurfaceKind::Region(_) => vec![self.region(at, setup, &facts)],
                SurfaceKind::Extrude(walls) => {
                    let mut made = vec![self.walls(at, setup, &facts)];
                    if let Some(broken) = walls.broken() {
                        made.push(self.edge(at, setup, &facts, broken));
                    }
                    made
                }
                SurfaceKind::Ruled(_) => vec![self.walls(at, setup, &facts)],
            };
            jobs.extend(made);
        }
        let hole_base = p.surfaces.len();
        let opened: Vec<Option<usize>> = (0..holes.len())
            .map(|i| self.opened_at(&holes, i))
            .collect();
        let cut = |i: usize| cut_holes.contains(&holes[i].curve);
        let mut grouped: Vec<usize> = Vec::new();
        // The circles holes are opened at that a job drills, or leaves
        // out with why.
        let mut taken: Vec<usize> = Vec::new();
        // The holes with walls first: one may take a circle with none
        // that comes before it.
        let (walled, bare): (Vec<usize>, Vec<usize>) =
            (0..holes.len()).partition(|&i| holes[i].walls.is_some());
        for i in walled.into_iter().chain(bare) {
            let hole = &holes[i];
            if grouped.contains(&i) || taken.contains(&i) {
                continue;
            }
            let name = p.curves[hole.curve].name.clone();
            let walls: Vec<usize> = hole.walls.into_iter().collect();
            let setup = first_setup(&hole.facts.setups);
            if !in_scope(&name, setup)
                && !walls.iter().any(|&w| in_scope(&p.surfaces[w].name, setup))
            {
                continue;
            }
            let names = |w: &[usize]| w.iter().map(|&w| p.surfaces[w].name.clone()).collect();
            let skip = |why: Skip| {
                let (key, surfaces): (usize, Vec<String>) = (hole_base + hole.curve, names(&walls));
                (key, Out::from(why).leaves(p, key, &name, &surfaces))
            };
            if cut(i) {
                self.skipped.push(skip(Skip::Cut));
                continue;
            }
            if hole.walls.is_none() {
                self.skipped.push(skip(Skip::NoWalls));
                continue;
            }
            let Some(setup) = setup else {
                self.skipped.push(skip(Skip::NoSetup));
                continue;
            };
            if hole.facts.heights.below_top <= SAME {
                self.skipped.push(skip(Skip::NothingStands));
                continue;
            }
            // Holes are opened alike at circles as wide as each other
            // that are all drilled already or all still to drill, or at
            // none.
            let opened_alike = |j: usize| match (opened[i], opened[j]) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    as_wide(holes[a].facts.dia, holes[b].facts.dia) && cut(a) == cut(b)
                }
                _ => false,
            };
            // The holes alike that are not cut yet and are first reached
            // in the same setup go with it.
            let alike: Vec<usize> = (i..holes.len())
                .filter(|&j| j == i || hole.facts.alike.contains(&holes[j].curve))
                .filter(|&j| !grouped.contains(&j) && !cut(j))
                .filter(|&j| first_setup(&holes[j].facts.setups) == Some(setup))
                .filter(|&j| {
                    let other = &p.curves[holes[j].curve].name;
                    j == i || in_scope(other, Some(setup))
                })
                .filter(|&j| opened_alike(j))
                .collect();
            grouped.extend(&alike);
            let group: Vec<&Hole> = alike.iter().map(|&j| &holes[j]).collect();
            let at: Vec<usize> = alike.iter().filter_map(|&j| opened[j]).collect();
            let drilled = at.first().is_some_and(|&a| cut(a));
            if !drilled {
                taken.extend(&at);
            }
            let at: Vec<&Hole> = at.iter().map(|&a| &holes[a]).collect();
            jobs.extend(self.down_holes(&group, &at, drilled, setup));
        }
        jobs
    }

    /// The circle a hole is opened at, among the project's holes: where
    /// the hole goes through, states no thread and a reamer or a boring
    /// bar is of its diameter, the widest narrower circle with no walls
    /// at its centre, on its mouth's plane and along its axis.
    fn opened_at(&self, holes: &[Hole], hole: usize) -> Option<usize> {
        let p = self.project;
        let fit = &holes[hole];
        let through = matches!(fit.facts.bottom, Some(Bottom::Through));
        let threaded = p.curves[fit.curve].thread.is_some();
        if !through || threaded || self.finishers(fit.facts.dia).is_empty() {
            return None;
        }
        let axis = |h: &Hole| p.frames[p.curves[h.curve].frame].normal;
        let narrower = |other: &Hole| {
            other.walls.is_none()
                && other.facts.dia < fit.facts.dia - SAME
                && (other.facts.mouth - fit.facts.mouth).length() <= SAME
                && (axis(other) - axis(fit)).length() <= SAME
        };
        let found = (0..holes.len()).filter(|&at| narrower(&holes[at]));
        found.max_by(|&a, &b| holes[a].facts.dia.total_cmp(&holes[b].facts.dia))
    }

    /// The reamers and then the boring bars as wide as a hole of this
    /// diameter, each in the order they are kept.
    fn finishers(&self, dia: f64) -> Vec<usize> {
        let of = |kind: Kind| {
            (0..self.kept.len()).filter(move |&k| {
                let tool = &self.kept[k].tool;
                tool.kind == kind && as_wide(tool.dia, dia)
            })
        };
        of(Kind::Reamer).chain(of(Kind::BoringBar)).collect()
    }

    /// The project's holes: `Circle` curves with round walls inside them
    /// that go through the part or end in a point, and `Circle` curves no
    /// surface is made from, which are holes whose walls are not said.
    fn holes(&self) -> Vec<Hole> {
        let p = self.project;
        let mut holes = Vec::new();
        for (curve, c) in p.curves.iter().enumerate() {
            if c.circle().is_none() {
                continue;
            }
            let used = p.surfaces.iter().any(|s| {
                s.curve == curve
                    || s.less.contains(&curve)
                    || s.within == Some(curve)
                    || s.high == Some(curve)
            });
            let facts = p
                .hole_facts(curve, Some(self.machine))
                .expect("a circle has the facts of a hole");
            let hole = match facts.walls {
                None if used => continue,
                None => Hole {
                    curve,
                    walls: None,
                    facts,
                },
                Some(walls) => {
                    let s = &p.surfaces[walls];
                    let through = matches!(facts.bottom, Some(Bottom::Through));
                    let pointed = matches!(facts.bottom, Some(Bottom::Point(_)));
                    if !(through || pointed) || !s.less.is_empty() || s.within.is_some() {
                        continue;
                    }
                    Hole {
                        curve,
                        walls: Some(walls),
                        facts,
                    }
                }
            };
            holes.push(hole);
        }
        holes
    }

    /// The tools of a kind, widest first; of two as wide, those with no
    /// corner first, and then in the order they are kept.
    fn of_kind(&self, kind: Kind) -> Vec<usize> {
        let mut found: Vec<usize> = (0..self.kept.len())
            .filter(|&k| self.kept[k].tool.kind == kind)
            .collect();
        found.sort_by(|&a, &b| {
            let (a_tool, b_tool) = (&self.kept[a].tool, &self.kept[b].tool);
            b_tool
                .dia
                .total_cmp(&a_tool.dia)
                .then(
                    a_tool
                        .corner_radius
                        .is_some()
                        .cmp(&b_tool.corner_radius.is_some()),
                )
                .then(a.cmp(&b))
        });
        found
    }

    /// The presets for a kind of run with a tool and the material asked
    /// for: those for the material before those for none, and of those
    /// the ones for the tool by its name before those for its kind and
    /// then those for any tool, each in the library's order.
    fn presets(&self, run: &str, tool: &Tool) -> Vec<&Preset> {
        let mut fit: Vec<&Preset> = self
            .library
            .presets_for(run, tool)
            .into_iter()
            .filter(|p| match (&p.material, self.material) {
                (None, _) => true,
                (Some(m), Some(want)) => m == want,
                (Some(_), None) => false,
            })
            .collect();
        fit.sort_by_key(|p| {
            let by_tool = match p.tool {
                Some(PresetTool::Named(_)) => 0,
                Some(PresetTool::Kind(_)) => 1,
                None => 2,
            };
            (p.material.is_none(), by_tool)
        });
        fit
    }

    /// The materials the presets for a kind of run with a tool are for,
    /// each once, in order.
    fn materials(&self, run: &str, tool: &Tool) -> Vec<String> {
        let mut found: Vec<String> = self
            .library
            .presets_for(run, tool)
            .into_iter()
            .filter_map(|p| p.material.clone())
            .collect();
        found.sort();
        found.dedup();
        found
    }

    /// The runs that cut one target with each tool, in the order the
    /// tools are given, and why none does where none of them can: each
    /// tool's presets, a roughing one that leaves stock where there is
    /// one, and a finishing one that leaves none. A tool whose roughing
    /// or finishing preset gives too little for its run cuts nothing:
    /// the finishing run alone would cut all the roughing run was to
    /// take, at values chosen for what that would have left.
    fn tries(
        &self,
        kind: &'static str,
        tools: &[usize],
        draft: &dyn Fn(usize, &Preset) -> Draft,
        one: bool,
    ) -> (Vec<Vec<Draft>>, Option<Skip>) {
        let mut tries = Vec::new();
        let mut why = None;
        for &tool in tools {
            let presets = self.presets(kind, &self.kept[tool].tool);
            let leaves = |p: &Preset| p.fields.iter().any(|(f, _)| LEAVES.contains(f));
            let finish = presets.iter().find(|p| one || !leaves(p));
            let Some(finish) = finish else {
                why.get_or_insert(Skip::NoPreset {
                    run: kind,
                    tool: self.kept[tool].name(),
                    materials: self.materials(kind, &self.kept[tool].tool),
                });
                continue;
            };
            let rough = (!one).then(|| presets.iter().find(|p| leaves(p))).flatten();
            let mut runs = Vec::new();
            let mut lacking = None;
            for preset in rough.into_iter().chain(std::iter::once(finish)) {
                let made = draft(tool, preset);
                match self.lacks(&made) {
                    None => runs.push(made),
                    Some(fields) => {
                        lacking.get_or_insert(Skip::PresetLacks {
                            run: kind,
                            preset: preset.name.clone(),
                            fields,
                        });
                    }
                }
            }
            match lacking {
                None => tries.push(runs),
                Some(lacking) => {
                    why.get_or_insert(lacking);
                }
            }
        }
        (tries, why)
    }

    /// The fields a run needs that it is not given, if any.
    fn lacks(&self, draft: &Draft) -> Option<Vec<&'static str>> {
        let takes = run_takes(draft.kind);
        let given = self.given(draft);
        let pairs: Vec<(&str, &str)> = given.iter().map(|(f, v)| (*f, v.as_str())).collect();
        let needs = takes
            .needs
            .iter()
            .copied()
            .chain(takes.needs_given(self.with, &pairs));
        let mut missing: Vec<&'static str> = Vec::new();
        for field in needs {
            if !given.iter().any(|(g, _)| *g == field) && !missing.contains(&field) {
                missing.push(field);
            }
        }
        (!missing.is_empty()).then_some(missing)
    }

    /// The fields a run is written with.
    fn given(&self, draft: &Draft) -> Vec<(&'static str, String)> {
        given_fields(self.with, self.kept, draft)
    }

    fn draft(
        &self,
        kind: &'static str,
        setup: usize,
        tool: usize,
        preset: &Preset,
        target: (&'static str, String),
        surfaces: Vec<usize>,
    ) -> Draft {
        Draft {
            kind,
            setup,
            tool,
            preset: preset.name.clone(),
            target,
            facts: Vec::new(),
            fields: preset.fields.clone(),
            surfaces,
            short: false,
        }
    }

    /// The runs that cut a region: a `Face` where nothing of the part
    /// stands beyond its edges as far as the tool reaches past them, and
    /// otherwise a `Pocket`.
    fn region(&self, at: usize, setup: usize, facts: &SurfaceFacts) -> Job {
        let p = self.project;
        let s = &p.surfaces[at];
        let region = s.region().expect("a region");
        let name = s.name.clone();
        let order = |kind| (setup, phase(kind), facts.heights.low, at);
        let names = vec![(at, name.clone(), vec![name.clone()])];
        let mills = self.of_kind(Kind::Endmill);
        if mills.is_empty() {
            return Job::of(order("Pocket"), names, Vec::new(), Skip::NoTool("Endmill"));
        }
        // A face runs past the edges of its region, which has no round
        // at its own loop to run past.
        let faced: Vec<usize> = match region.foot() > 0.0 {
            true => Vec::new(),
            false => mills
                .iter()
                .copied()
                .filter(|&k| clear_beyond(p, region, facts, self.kept[k].tool.dia))
                .collect(),
        };
        let (kind, field) = match faced.is_empty() {
            true => ("Pocket", "floor"),
            false => ("Face", "on"),
        };
        let (fitting, why) = match kind {
            "Face" => (faced, None),
            _ => self.fitting(&mills, facts, false),
        };
        let draft = |tool: usize, preset: &Preset| {
            let mut made = self.draft(kind, setup, tool, preset, (field, name.clone()), vec![at]);
            // A face is given any tool, however long its flutes.
            made.short = kind == "Pocket" && !self.reaches(tool, facts, false);
            made
        };
        let (tries, lacking) = self.tries(kind, &fitting, &draft, false);
        let lacking = lacking.map(Out::from);
        let otherwise = why.or(lacking).unwrap_or(Skip::NoTool("Endmill").into());
        Job::of(order(kind), names, tries, otherwise)
    }

    /// The tools of a list that go where the loops of what the facts
    /// are of let one, as [`fits_loops`] says. And why none does where
    /// none of them does: the gap where a tool that fits the narrowest
    /// inside arc is too wide for it, and otherwise the arc.
    ///
    /// Those whose flutes, and the neck for a cutter on one, reach as far
    /// below the blank's top as it goes come first, in the order given,
    /// and the rest after them: none is left out for its flutes, since
    /// planning refuses a run with a level deeper than they are long and
    /// nothing else of how deep it goes, but a tool that cuts all the way
    /// down with its flutes is the better one where both are planned.
    fn fitting(
        &self,
        tools: &[usize],
        facts: &SurfaceFacts,
        neck: bool,
    ) -> (Vec<usize>, Option<Out>) {
        let asked: Vec<(usize, Result<(), Unfit>)> = tools
            .iter()
            .map(|&k| (k, fits_loops(&self.kept[k].tool, facts)))
            .collect();
        let fits: Vec<usize> = asked
            .iter()
            .filter(|(_, fit)| fit.is_ok())
            .map(|(k, _)| *k)
            .collect();
        if fits.is_empty() {
            let gap = asked.iter().find_map(|(_, fit)| match fit {
                Err(Unfit::Gap { gap }) => Some(Skip::Gap { gap: *gap }),
                _ => None,
            });
            // The arc is asked first, so a tool the gap refuses is
            // narrower than any the arc does: the narrowest of all is
            // wider by least than whichever refuses it.
            let narrowest = tools.iter().copied().min_by(|&a, &b| {
                let dia = |k: usize| self.kept[k].tool.dia;
                dia(a).total_cmp(&dia(b))
            });
            let radius = facts.corners.radius.unwrap_or(f64::INFINITY);
            let why = Out {
                why: gap.unwrap_or(Skip::Corner { radius }),
                nearest: narrowest.map(|k| self.kept[k].nearest()),
            };
            return (fits, Some(why));
        }
        let (mut ordered, short): (Vec<usize>, Vec<usize>) = fits
            .into_iter()
            .partition(|&k| self.reaches(k, facts, neck));
        ordered.extend(short);
        (ordered, None)
    }

    /// Whether a tool's flutes, and its neck where it is a cutter on one,
    /// reach as far below the blank's top as what the facts are of goes.
    fn reaches(&self, tool: usize, facts: &SurfaceFacts, neck: bool) -> bool {
        let tool = &self.kept[tool].tool;
        let neck = tool.neck_len.filter(|_| neck).unwrap_or(0.0);
        tool.flute_len
            .is_some_and(|flutes| flutes + neck >= facts.heights.below_top - SAME)
    }

    /// The runs that cut walls: a `Side` with an end mill, or with a
    /// `TSlotCutter` where the part stands over them.
    fn walls(&self, at: usize, setup: usize, facts: &SurfaceFacts) -> Job {
        let p = self.project;
        let s = &p.surfaces[at];
        let name = s.name.clone();
        let order = (setup, phase("Side"), facts.heights.high, at);
        let names = vec![(at, name.clone(), vec![name.clone()])];
        let job = |tries, otherwise: Out| Job::of(order, names.clone(), tries, otherwise);
        let overhung = s.extrude().is_some_and(|w| stands_over(p, w).is_some());
        let ruled = s.ruled().is_some();
        if ruled && facts.corners.sharp > 0 {
            return job(Vec::new(), Skip::Corner { radius: 0.0 }.into());
        }
        let (kind, missing) = match overhung {
            true => (Kind::TSlotCutter, Skip::Overhung),
            false => (Kind::Endmill, Skip::NoTool("Endmill")),
        };
        let mut tools = self.of_kind(kind);
        if tools.is_empty() {
            return job(Vec::new(), missing.into());
        }
        if overhung {
            // A cutter thicker than the walls are high cuts what is over
            // them or under them.
            let high = facts.heights.high - facts.heights.low;
            let thick = |k: usize| self.kept[k].tool.flute_len;
            let thinnest = tools
                .iter()
                .filter_map(|&k| thick(k).map(|thick| (k, thick)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            tools.retain(|&k| thick(k).is_some_and(|t| t <= high + SAME));
            if tools.is_empty() {
                let nearest = thinnest.map(|(k, _)| self.kept[k].nearest());
                let why = Skip::Overhung;
                return job(Vec::new(), Out { why, nearest });
            }
        }
        let foot = facts.walls.and_then(|w| w.foot_round);
        if let Some(foot) = foot {
            let off = |k: usize| (self.kept[k].tool.corner_radius.unwrap_or(0.0) - foot).abs();
            let nearest = tools
                .iter()
                .copied()
                .min_by(|&a, &b| off(a).total_cmp(&off(b)));
            tools.retain(|&k| off(k) <= SAME);
            if tools.is_empty() {
                let nearest = nearest.map(|k| self.kept[k].nearest());
                let why = Skip::FootRound { radius: foot };
                return job(Vec::new(), Out { why, nearest });
            }
        }
        let (fitting, why) = self.fitting(&tools, facts, overhung);
        // Walls the part stands over are said to be so, whatever keeps
        // every cutter on a neck from them.
        let why = why.map(|out| match overhung {
            true => Out {
                why: Skip::Overhung,
                nearest: out.nearest,
            },
            false => out,
        });
        let draft = |tool: usize, preset: &Preset| {
            let mut made = self.draft(
                "Side",
                setup,
                tool,
                preset,
                ("walls", name.clone()),
                vec![at],
            );
            made.short = !self.reaches(tool, facts, overhung);
            made
        };
        let (tries, lacking) = self.tries("Side", &fitting, &draft, false);
        let lacking = lacking.map(Out::from);
        job(tries, why.or(lacking).unwrap_or(missing.into()))
    }

    /// The run that breaks the edge at the high end of walls: an `Edge`
    /// with a chamfer mill or a corner rounder that cuts the break.
    fn edge(&self, at: usize, setup: usize, facts: &SurfaceFacts, broken: Break) -> Job {
        let s = &self.project.surfaces[at];
        let name = s.name.clone();
        let kind = match broken {
            Break::Chamfer(_) => Kind::ChamferMill,
            Break::Round(_) => Kind::CornerRounder,
        };
        let cuts = |tool: &Tool| match broken {
            Break::Chamfer(_) => tool
                .chamfer
                .as_ref()
                .is_some_and(|c| (c.angle + c.angle_error - 90.0).abs() <= SQUARE_WITHIN),
            Break::Round(radius) => tool
                .rounder
                .as_ref()
                .is_some_and(|r| (r.radius + r.radius_error - radius).abs() <= ROUND_WITHIN),
        };
        let tools: Vec<usize> = self
            .of_kind(kind)
            .into_iter()
            .filter(|&k| cuts(&self.kept[k].tool))
            .collect();
        let draft = |tool: usize, preset: &Preset| {
            self.draft(
                "Edge",
                setup,
                tool,
                preset,
                ("walls", name.clone()),
                vec![at],
            )
        };
        let (tries, lacking) = self.tries("Edge", &tools, &draft, true);
        Job::of(
            (setup, phase("Edge"), facts.heights.high, at),
            vec![(at, name.clone(), vec![name.clone()])],
            tries,
            lacking.unwrap_or(Skip::NoBreakTool(broken)),
        )
    }

    /// The run that drills holes alike: a `Drill` with a drill of their
    /// diameter whose point leaves the cone they end in, if they end in
    /// one, and whose flutes reach their depth and its point.
    fn drill(&self, holes: &[&Hole], setup: usize) -> Job {
        let p = self.project;
        let first = holes[0];
        let names: Vec<(usize, String, Vec<String>)> = holes
            .iter()
            .map(|h| {
                let walls = h.walls.iter().map(|&w| p.surfaces[w].name.clone());
                (
                    p.surfaces.len() + h.curve,
                    p.curves[h.curve].name.clone(),
                    walls.collect(),
                )
            })
            .collect();
        let mouth = first.facts.heights.high;
        let order = (setup, phase("Drill"), mouth, p.surfaces.len() + first.curve);
        let job = |tries, otherwise: Out| Job::of(order, names.clone(), tries, otherwise);
        let dia = first.facts.dia;
        let depth = first.facts.depth.unwrap_or(0.0);
        let cone = match first.facts.bottom {
            Some(Bottom::Point(angle)) => Some(dia / 2.0 / (angle / 2.0).to_radians().ptan()),
            _ => None,
        };
        let drills = self.of_kind(Kind::Drill);
        if drills.is_empty() {
            return job(Vec::new(), Skip::NoTool("Drill").into());
        }
        let sized: Vec<usize> = drills
            .iter()
            .copied()
            .filter(|&k| {
                let tool = &self.kept[k].tool;
                let point = tool.point_len();
                (tool.dia - dia).abs() <= SAME
                    && match (cone, point) {
                        (Some(cone), Some(point)) => (point - cone).abs() <= POINT_WITHIN,
                        (None, Some(_)) => true,
                        (_, None) => false,
                    }
            })
            .collect();
        if sized.is_empty() {
            let why = Skip::NoDrill { dia };
            let nearest = self.nearest_drill(&drills, dia, cone);
            return job(Vec::new(), Out { why, nearest });
        }
        let reaches = |k: usize| drill_reaches(&self.kept[k].tool, &first.facts);
        let reaching: Vec<usize> = sized
            .iter()
            .copied()
            .filter(|&k| reaches(k).is_ok())
            .collect();
        if reaching.is_empty() {
            return job(Vec::new(), self.too_deep(&sized, &first.facts));
        }
        let curves: Vec<String> = holes
            .iter()
            .map(|h| p.curves[h.curve].name.clone())
            .collect();
        let surfaces: Vec<usize> = holes.iter().filter_map(|h| h.walls).collect();
        let depth = written(depth / p.units.mm());
        let draft = |tool: usize, preset: &Preset| {
            let mut made = self.draft(
                "Drill",
                setup,
                tool,
                preset,
                ("holes", curves.join(" ")),
                surfaces.clone(),
            );
            // How deep a hole goes is the hole's to say, not a preset's.
            made.facts.push(("depth", depth.clone()));
            made.fields.retain(|(f, _)| *f != "depth");
            made
        };
        let (tries, lacking) = self.tries("Drill", &reaching, &draft, true);
        job(tries, lacking.unwrap_or(Skip::NoDrill { dia }).into())
    }

    /// Of drills, the one nearest a diameter, and of those as near, the
    /// one whose point's length is nearest a cone's, where there is one:
    /// a drill that states no point is farther than any that does. Of
    /// two as near, the first.
    fn nearest_drill(&self, drills: &[usize], dia: f64, cone: Option<f64>) -> Option<Nearest> {
        let off = |k: usize| {
            let tool = &self.kept[k].tool;
            let point = match (cone, tool.point_len()) {
                (Some(cone), Some(point)) => (point - cone).abs(),
                (None, Some(_)) => 0.0,
                (_, None) => f64::INFINITY,
            };
            ((tool.dia - dia).abs(), point)
        };
        let nearer = |a: &usize, b: &usize| {
            let (a, b) = (off(*a), off(*b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        };
        let found = drills.iter().copied().min_by(nearer);
        found.map(|k| self.kept[k].nearest())
    }

    /// That a hole is too deep for drills that fit it, none of whose
    /// flutes reach as deep as the hole and its own point go: with the
    /// one whose flutes fall short by least, and how deep it and its
    /// point go. One that states no flutes falls short by more than any
    /// that does. Of two as short, the first.
    fn too_deep(&self, drills: &[usize], hole: &crate::HoleFacts) -> Out {
        let depth = |k: usize| match drill_reaches(&self.kept[k].tool, hole) {
            Err(Unfit::TooDeep { depth }) => depth,
            Ok(()) | Err(_) => hole.heights.below_top,
        };
        let short = |k: usize| {
            let flutes = self.kept[k].tool.flute_len;
            flutes.map_or(f64::INFINITY, |flutes| depth(k) - flutes)
        };
        let found = drills
            .iter()
            .copied()
            .min_by(|&a, &b| short(a).total_cmp(&short(b)));
        Out {
            why: Skip::TooDeep {
                depth: found.map_or(hole.heights.below_top, depth),
            },
            nearest: found.map(|k| self.kept[k].nearest()),
        }
    }

    /// The jobs for holes alike: the spots that come before their
    /// drill, where the library keeps a `Spot` preset, and the run that
    /// drills them. Where the holes are opened at narrower circles,
    /// `at`, one for each, the job first tries drilling those and
    /// reaming or boring the holes, and with `drilled` the circles are
    /// drilled already and it tries the reamer or the boring bar alone.
    /// Where the holes state a thread, the job first tries drilling them
    /// and tapping them. With the drill come what is said of the holes
    /// where they are drilled: a tap that would go into holes that state
    /// no thread, and a reamer or a boring bar of their diameter with no
    /// circle to open them at.
    fn down_holes(&self, holes: &[&Hole], at: &[&Hole], drilled: bool, setup: usize) -> Vec<Job> {
        let p = self.project;
        let mut job = self.drill(holes, setup);
        let name = |h: &Hole| p.curves[h.curve].name.clone();
        let named = |hs: &[&Hole]| hs.iter().map(|h| name(h)).collect::<Vec<_>>().join(" ");
        let dia = holes[0].facts.dia;
        let mut jobs = Vec::new();
        let spotted = self
            .library
            .presets
            .iter()
            .any(|preset| preset.run == "Spot");
        // The holes as they are drilled, spotted where they are.
        if spotted && !job.tries.is_empty() {
            jobs.extend(self.spots(holes, holes, setup, named(holes)));
        }
        if !at.is_empty() {
            let (tries, why) = self.opened(holes, at, drilled, setup);
            if !drilled {
                if spotted && !tries.is_empty() {
                    jobs.extend(self.spots(holes, at, setup, named(at)));
                }
                job.opened_at = at
                    .iter()
                    .map(|h| (p.surfaces.len() + h.curve, name(h)))
                    .collect();
                job.unopened = why;
            }
            job.tries.splice(0..0, tries);
        }
        let through = matches!(holes[0].facts.bottom, Some(Bottom::Through));
        let finisher = self.finishers(dia).first().copied();
        let tap = (0..self.kept.len()).find(|&k| {
            let tool = &self.kept[k].tool;
            tool.kind == Kind::Tap && tool.hole_dia.is_some_and(|into| as_wide(into, dia))
        });
        let thread = p.curves[holes[0].curve].thread;
        let mut notes = Vec::new();
        match (thread, tap) {
            (Some(thread), _) => {
                let (taps, why) = self.tapped(holes, thread, setup);
                // Each drill with each tap, before the drill alone.
                let mut both = Vec::new();
                for tap in &taps {
                    both.extend(job.tries.iter().map(|drill| {
                        let runs = drill.iter().chain(tap);
                        runs.cloned().collect::<Vec<Draft>>()
                    }));
                }
                job.tries.splice(0..0, both);
                job.untapped = Some(why.into());
            }
            (None, Some(tap)) => {
                let (tool, library) = self.kept[tap].said();
                notes.push(Skip::NoThread { tool, library });
            }
            (None, None) => {}
        }
        let plain = thread.is_none() && at.is_empty();
        if let (Some(finisher), true, true) = (finisher, through, plain) {
            let (tool, library) = self.kept[finisher].said();
            notes.push(Skip::NoNarrower { tool, library });
        }
        for why in notes {
            let why = Out::from(why);
            for (key, name, surfaces) in &job.names {
                job.notes.push((*key, why.leaves(p, *key, name, surfaces)));
            }
        }
        jobs.push(job);
        jobs
    }

    /// The runs that tap holes alike that state this thread, best first:
    /// a `Tap` with a tap of the thread's diameter and pitch that goes
    /// into a hole of the holes' diameter, to the depth the holes' walls
    /// go. And why the holes are not tapped where nothing is tried or
    /// nothing tried is taken: no tap cuts the thread, the holes are not
    /// as wide as the hole one that does goes into, or what keeps a
    /// preset from the run.
    fn tapped(&self, holes: &[&Hole], thread: Thread, setup: usize) -> (Vec<Vec<Draft>>, Skip) {
        let p = self.project;
        let first = holes[0];
        let none = Skip::NoTap {
            dia: thread.dia,
            pitch: thread.pitch,
        };
        let cutting: Vec<usize> = (0..self.kept.len())
            .filter(|&k| thread.cut_by(&self.kept[k].tool))
            .filter(|&k| self.kept[k].tool.kind == Kind::Tap)
            .collect();
        let Some(&nearest) = cutting.first() else {
            return (Vec::new(), none);
        };
        let into = |k: usize| self.kept[k].tool.hole_dia;
        let fitting: Vec<usize> = cutting
            .iter()
            .copied()
            .filter(|&k| into(k).is_some_and(|into| as_wide(into, first.facts.dia)))
            .collect();
        if fitting.is_empty() {
            let (tool, library) = self.kept[nearest].said();
            let into = into(nearest).unwrap_or(0.0);
            return (
                Vec::new(),
                Skip::TapHole {
                    tool,
                    library,
                    into,
                },
            );
        }
        let names = holes.iter().map(|h| p.curves[h.curve].name.clone());
        let names = names.collect::<Vec<_>>().join(" ");
        let surfaces: Vec<usize> = holes.iter().filter_map(|h| h.walls).collect();
        let depth = written(first.facts.depth.unwrap_or(0.0) / p.units.mm());
        let draft = |tool: usize, preset: &Preset| {
            let target = ("holes", names.clone());
            let mut made = self.draft("Tap", setup, tool, preset, target, surfaces.clone());
            // How deep a thread goes is the hole's to say.
            made.facts.push(("depth", depth.clone()));
            made.fields.retain(|(f, _)| *f != "depth");
            made
        };
        let (tries, lacking) = self.tries("Tap", &fitting, &draft, true);
        (tries, lacking.unwrap_or(none))
    }

    /// The runs that open holes alike at narrower circles and bring
    /// them to size, best first: a `Drill` at the circles, with a drill
    /// of their diameter whose flutes reach as deep as the holes and its
    /// point go, and then a `Ream` with a reamer of the holes' diameter,
    /// or failing that a `Bore` with a boring bar, each to the depth the
    /// holes' walls go; with `drilled`, the `Ream` or the `Bore` alone.
    /// And why the circles are not drilled where nothing is tried or
    /// nothing tried is taken: what keeps a drill from them, or a preset
    /// from any of the runs.
    fn opened(
        &self,
        holes: &[&Hole],
        at: &[&Hole],
        drilled: bool,
        setup: usize,
    ) -> (Vec<Vec<Draft>>, Out) {
        let p = self.project;
        let first = holes[0];
        let names = |hs: &[&Hole]| {
            let names = hs.iter().map(|h| p.curves[h.curve].name.clone());
            names.collect::<Vec<_>>().join(" ")
        };
        let surfaces: Vec<usize> = holes.iter().filter_map(|h| h.walls).collect();
        let depth = written(first.facts.depth.unwrap_or(0.0) / p.units.mm());
        let down = |kind: &'static str, target: String| {
            let (depth, surfaces) = (depth.clone(), surfaces.clone());
            move |tool: usize, preset: &Preset| {
                let target = ("holes", target.clone());
                let mut made = self.draft(kind, setup, tool, preset, target, surfaces.clone());
                // How deep a hole goes is the hole's to say.
                made.facts.push(("depth", depth.clone()));
                made.fields.retain(|(f, _)| *f != "depth");
                made
            }
        };
        let mut why: Option<Out> = None;
        let mut openings: Vec<Vec<Draft>> = Vec::new();
        if !drilled {
            let dia = at[0].facts.dia;
            let drills = self.of_kind(Kind::Drill);
            let sized: Vec<usize> = drills
                .iter()
                .copied()
                .filter(|&k| {
                    let tool = &self.kept[k].tool;
                    as_wide(tool.dia, dia) && tool.point_len().is_some()
                })
                .collect();
            // The circles have no walls: the holes say how deep.
            let reaches = |k: usize| drill_reaches(&self.kept[k].tool, &first.facts);
            let reaching: Vec<usize> = sized
                .iter()
                .copied()
                .filter(|&k| reaches(k).is_ok())
                .collect();
            match (sized.first(), reaching.is_empty()) {
                (None, _) => {
                    why = Some(Out {
                        why: Skip::NoDrill { dia },
                        nearest: self.nearest_drill(&drills, dia, None),
                    });
                }
                (Some(_), true) => why = Some(self.too_deep(&sized, &first.facts)),
                _ => {
                    let draft = down("Drill", names(at));
                    let (tries, lacking) = self.tries("Drill", &reaching, &draft, true);
                    openings = tries;
                    why = lacking.map(Out::from);
                }
            }
        }
        let mut finishes: Vec<Vec<Draft>> = Vec::new();
        for finisher in self.finishers(first.facts.dia) {
            let kind = match self.kept[finisher].tool.kind {
                Kind::Reamer => "Ream",
                _ => "Bore",
            };
            let draft = down(kind, names(holes));
            let (tries, lacking) = self.tries(kind, &[finisher], &draft, true);
            finishes.extend(tries);
            why = why.or(lacking.map(Out::from));
        }
        let mut tries = Vec::new();
        for finish in &finishes {
            match drilled {
                true => tries.push(finish.clone()),
                false => tries.extend(openings.iter().map(|opening| {
                    let both = opening.iter().chain(finish);
                    both.cloned().collect::<Vec<Draft>>()
                })),
            }
        }
        (tries, why.unwrap_or(Skip::NoWalls.into()))
    }

    /// The jobs that spot holes alike before the `Drill` run whose
    /// `holes` are `before`, each hole spotted at the circle of `at`
    /// that stands for it, which is drilled first: a hole whose walls
    /// state a chamfer to that chamfer, on its own circle, and any other
    /// to a mouth as wide as the circle at `at`, where the cone is
    /// inside the hole. Those spotted alike are one run.
    fn spots(&self, holes: &[&Hole], at: &[&Hole], setup: usize, before: String) -> Vec<Job> {
        let p = self.project;
        let chamfer = |h: &Hole| {
            let walls = h.walls.and_then(|w| p.surfaces[w].extrude());
            match walls.and_then(|w| w.broken()) {
                Some(Break::Chamfer(width)) => Some(width),
                _ => None,
            }
        };
        // Each hole with the circle it is spotted at and how deep.
        let each = holes
            .iter()
            .zip(at)
            .map(|(&hole, &at)| match chamfer(hole) {
                Some(width) => (hole, hole, SpotTo::Chamfer(width)),
                None => (hole, at, SpotTo::Mouth(at.facts.dia)),
            });
        let mut alike: Vec<(SpotTo, Vec<(&Hole, &Hole)>)> = Vec::new();
        for (hole, at, to) in each {
            let same = |other: &SpotTo| match (to, *other) {
                (SpotTo::Chamfer(a), SpotTo::Chamfer(b)) | (SpotTo::Mouth(a), SpotTo::Mouth(b)) => {
                    as_wide(a, b)
                }
                _ => false,
            };
            match alike.iter_mut().find(|(other, _)| same(other)) {
                Some((_, found)) => found.push((hole, at)),
                None => alike.push((to, vec![(hole, at)])),
            }
        }
        alike
            .into_iter()
            .map(|(to, spotted)| self.spot(&spotted, to, setup, before.clone()))
            .collect()
    }

    /// The run that spots holes alike to one mouth or one chamfer: a
    /// `Spot` with a tool the library keeps a `Spot` preset for, a drill
    /// with a point or a chamfer mill, whose cone makes it and stays
    /// inside each hole, as [`spot_fits`] says. Those a preset names come
    /// first, and then in the order they are kept. Each of `spotted` is
    /// a hole and the circle it is spotted at.
    fn spot(&self, spotted: &[(&Hole, &Hole)], to: SpotTo, setup: usize, before: String) -> Job {
        let p = self.project;
        let (first, first_at) = spotted[0];
        let down = |at: &Hole| bedev_ops::Hole {
            mouth: at.facts.mouth,
            axis: p.frames[p.curves[at.curve].frame].normal,
            dia: at.facts.dia,
        };
        // How deep below its mouth a hole that ends in a point goes, to
        // the tip of the cone it ends in.
        let deepest = |hole: &Hole| match (hole.facts.bottom, hole.facts.depth) {
            (Some(Bottom::Point(angle)), Some(depth)) => {
                Some(depth + hole.facts.dia / 2.0 / (angle / 2.0).to_radians().ptan())
            }
            _ => None,
        };
        let named = |tool: &Tool| {
            let presets = self.library.presets_for("Spot", tool);
            (
                !presets.is_empty(),
                presets
                    .iter()
                    .any(|preset| matches!(preset.tool, Some(PresetTool::Named(_)))),
            )
        };
        let mut spotters: Vec<usize> = (0..self.kept.len())
            .filter(|&k| {
                let tool = &self.kept[k].tool;
                matches!(tool.kind, Kind::Drill | Kind::ChamferMill) && named(tool).0
            })
            .collect();
        spotters.sort_by_key(|&k| !named(&self.kept[k].tool).1);
        let fits = |k: usize| {
            let tool = &self.kept[k].tool;
            let mut each = spotted.iter();
            each.all(|(hole, at)| spot_fits(tool, &down(at), to, deepest(hole)))
        };
        let tools: Vec<usize> = spotters.iter().copied().filter(|&k| fits(k)).collect();
        // How far a tool is from spotting every hole: whether its cone
        // is narrower than the mouth at one, and then the most it is
        // narrower by, or the most its tip goes past the tip of a hole's
        // own point. None for a tool refused for anything else.
        let misses = |k: usize| {
            let tool = &self.kept[k].tool;
            let mut worst = (false, 0.0_f64);
            for (hole, at) in spotted {
                let miss = match spot_depth(&down(at), tool, to) {
                    Ok(depth) => {
                        let past = deepest(hole).map_or(0.0, |most| depth - most);
                        (false, past.max(0.0))
                    }
                    Err(OpsError::SpotTooWide { mouth, reaches }) => (true, mouth - reaches),
                    Err(_) => return None,
                };
                worst = match (miss.0 == worst.0, miss.0) {
                    (true, _) => (miss.0, miss.1.max(worst.1)),
                    (false, true) => miss,
                    (false, false) => worst,
                };
            }
            Some(worst)
        };
        let nearest = spotters
            .iter()
            .filter_map(|&k| misses(k).map(|miss| (k, miss)))
            .min_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|(k, _)| self.kept[k].nearest());
        let per = p.units.mm();
        let (field, value, mouth) = match to {
            SpotTo::Chamfer(width) => ("chamfer", width, first_at.facts.dia + 2.0 * width),
            SpotTo::Mouth(mouth) | SpotTo::Depth(mouth) => ("mouth", mouth, mouth),
        };
        let name = |h: &Hole| p.curves[h.curve].name.clone();
        let curves: Vec<String> = spotted.iter().map(|(_, at)| name(at)).collect();
        let walls = |h: &Hole| -> Vec<String> {
            let walls = h.walls.iter().map(|&w| p.surfaces[w].name.clone());
            walls.collect()
        };
        let surfaces: Vec<usize> = spotted.iter().filter_map(|(hole, _)| hole.walls).collect();
        let draft = |tool: usize, preset: &Preset| {
            let target = ("holes", curves.join(" "));
            let mut made = self.draft("Spot", setup, tool, preset, target, surfaces.clone());
            // How deep a spot goes is the hole's to say, not a preset's.
            made.facts.push((field, written(value / per)));
            made.fields
                .retain(|(f, _)| !matches!(*f, "depth" | "mouth" | "chamfer"));
            made
        };
        let (tries, lacking) = self.tries("Spot", &tools, &draft, true);
        let key = |h: &Hole| p.surfaces.len() + h.curve;
        let mut job = Job::of(
            (setup, phase("Spot"), first.facts.heights.high, key(first)),
            spotted
                .iter()
                .map(|(hole, at)| (key(at), name(at), walls(hole)))
                .collect(),
            tries,
            match lacking {
                Some(lacking) => lacking.into(),
                None => Out {
                    why: Skip::NoSpotTool { mouth },
                    nearest,
                },
            },
        );
        job.before = Some(before);
        job
    }
}

/// A hole: a `Circle` curve, the walls that say it if any, and its facts.
struct Hole {
    curve: usize,
    walls: Option<usize>,
    facts: crate::HoleFacts,
}

/// Whether the finished part stands at a point.
fn stands(project: &Project, p: P3) -> bool {
    project.finished(p) < -IN_PART
}

/// Points along a loop, `LOOKED_ALONG` apart at most along its arcs and
/// at the corners and quarters of its sides, each with the direction
/// square to it out of what it encloses.
fn along(outline: &Outline) -> Vec<([f64; 2], [f64; 2])> {
    let corners = outline.chords(LOOKED_ALONG);
    let ccw = outline.twice_area() > 0.0;
    let n = corners.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b) = (corners[i], corners[(i + 1) % n]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].phypot(d[1]);
        if length <= 0.0 {
            continue;
        }
        let outward = match ccw {
            true => [d[1] / length, -d[0] / length],
            false => [-d[1] / length, d[0] / length],
        };
        for t in [0.0, 0.25, 0.5, 0.75] {
            out.push(([a[0] + d[0] * t, a[1] + d[1] * t], outward));
        }
    }
    out
}

/// Whether nothing of the finished part stands beyond a region's edges,
/// from its plane up to the blank's top, anywhere a tool this wide may go
/// when its rows run past them: the box round the region's loop, and the
/// tool's width past it all round.
fn clear_beyond(
    project: &Project,
    region: &bedev_surface::Region,
    facts: &SurfaceFacts,
    dia: f64,
) -> bool {
    let outline = region.true_outline();
    let up = (facts.heights.top - facts.heights.low).max(NEAR);
    let heights: Vec<f64> = (0..=HEIGHTS)
        .map(|k| NEAR + (up - NEAR) * k as f64 / HEIGHTS as f64)
        .collect();
    let reach = dia + NEAR;
    let mut beyond: Vec<[f64; 2]> = along(outline)
        .into_iter()
        .map(|(q, n)| [q[0] + n[0] * NEAR, q[1] + n[1] * NEAR])
        .collect();
    let (lo, hi) = outline.bounds();
    let step = (dia / 2.0).clamp(GRID.0, GRID.1);
    let count = |k: usize| ((hi[k] - lo[k] + 2.0 * reach) / step).ceil() as usize;
    for i in 0..=count(0) {
        for j in 0..=count(1) {
            let q = [
                (lo[0] - reach + i as f64 * step).min(hi[0] + reach),
                (lo[1] - reach + j as f64 * step).min(hi[1] + reach),
            ];
            if !outline.holds(q) {
                beyond.push(q);
            }
        }
    }
    !beyond
        .iter()
        .any(|&q| heights.iter().any(|&h| stands(project, region.at(q, h))))
}

/// Where the part stands over walls at their high end, on the side the
/// tool is on, so that no tool comes down to them: the first point round
/// their loop that it is found standing beside, along the two directions
/// the loop is drawn in. None where it stands over them nowhere.
fn stands_over(project: &Project, walls: &bedev_surface::Extrude) -> Option<[f64; 2]> {
    let outline = walls.true_outline();
    let toward = match walls.tool_side() {
        ToolSide::Inside => -1.0,
        ToolSide::Outside => 1.0,
    };
    let over = |&(q, n): &([f64; 2], [f64; 2])| {
        [NEAR, 1.0].iter().any(|&d| {
            let uv = [q[0] + n[0] * d * toward, q[1] + n[1] * d * toward];
            stands(project, walls.at(uv, walls.high() + NEAR))
        })
    };
    along(outline).iter().find(|at| over(at)).map(|(q, _)| *q)
}

/// A project's text with tool statements put in after its last tool, or
/// after its stock where it has none.
fn with_tools(text: &str, lines: &[String]) -> Result<String, EditError> {
    let mut out = text.to_string();
    for line in lines {
        let project = Project::read(&out).map_err(EditError::Read)?;
        let after = match project.tools.len() {
            0 => project
                .statements
                .iter()
                .position(|s| s.line == Line::Stock),
            n => project.statement(Line::Tool, n - 1),
        };
        out = match after {
            Some(after) => insert_after(&out, after, line)?,
            None => insert_after(&out, project.statements.len().saturating_sub(1), line)?,
        };
    }
    Ok(out)
}

/// A project's text with runs put in, each after the last run of its
/// setup, or at the end where its setup has none yet. Where one cannot
/// be put in, which of them it is and why.
fn with_runs(text: &str, runs: &[(usize, String)]) -> Result<String, (usize, EditError)> {
    let mut out = text.to_string();
    for (at, (setup, line)) in runs.iter().enumerate() {
        let project = Project::read(&out).map_err(|e| (at, EditError::Read(e)))?;
        let last = project.runs.iter().rposition(|r| r.setup == *setup);
        let after = match last.and_then(|run| project.statement(Line::Run, run)) {
            Some(statement) => statement,
            None => project.statements.len().saturating_sub(1),
        };
        out = insert_after(&out, after, line).map_err(|e| (at, e))?;
    }
    Ok(out)
}

/// A run as planning sees it, wherever it is written.
fn unplaced(run: &Run) -> Run {
    Run {
        line: 0,
        ..run.clone()
    }
}

/// The fields a run is written with: the setup, the tool, what it cuts,
/// the facts and the preset's values, less those the run has no place
/// for given the others, in the order the run is best written in. `with`
/// is the project with every tool the library may give it.
fn given_fields(with: &Project, kept: &[Kept], draft: &Draft) -> Vec<(&'static str, String)> {
    let mut given: Vec<(&'static str, String)> = vec![
        ("setup", with.setups[draft.setup].name.clone()),
        ("tool", kept[draft.tool].name()),
        (draft.target.0, draft.target.1.clone()),
    ];
    given.extend(draft.facts.iter().cloned());
    for (field, value) in &draft.fields {
        if !given.iter().any(|(g, _)| g == field) {
            given.push((field, value.clone()));
        }
    }
    // A preset for a pass round walls is for walls of either kind, and
    // what it leaves on them is said as the walls it is given say it.
    if draft.kind == "Side" {
        let walls = with.surfaces.iter().find(|s| s.name == draft.target.1);
        let (other, said) = match walls.map(|s| &s.kind) {
            Some(SurfaceKind::Ruled(_)) => ("leave_wall", "leave"),
            _ => ("leave", "leave_wall"),
        };
        if !given.iter().any(|(f, _)| *f == said) {
            for (field, _) in given.iter_mut().filter(|(f, _)| *f == other) {
                *field = said;
            }
        }
    }
    let takes = run_takes(draft.kind);
    let pairs: Vec<(&str, &str)> = given.iter().map(|(f, v)| (*f, v.as_str())).collect();
    let refused = takes.refuses_given(with, &pairs);
    given.retain(|(f, _)| !refused.contains(f));
    let place = |f: &str| {
        takes
            .needs
            .iter()
            .chain(takes.may)
            .position(|n| *n == f)
            .unwrap_or(usize::MAX)
    };
    given.sort_by_key(|(f, _)| place(f));
    given
}

/// The run statement of a draft, its tool named `tool`.
fn statement(with: &Project, kept: &[Kept], draft: &Draft, tool: &str) -> String {
    let fields: Vec<String> = given_fields(with, kept, draft)
        .into_iter()
        .map(|(f, v)| match f {
            "tool" => format!("tool={tool}"),
            _ => format!("{f}={v}"),
        })
        .collect();
    format!("run {}({})", draft.kind, fields.join(", "))
}

/// What was planned of the runs tried last.
#[derive(Default)]
struct Plans {
    /// The runs, as planning sees them.
    runs: Vec<Run>,
    planned: Vec<Planned>,
}

/// Why planning a project's runs stopped at one of them.
enum Stopped {
    /// It cannot be planned.
    Plan(PlanError),
    /// It is planned, and its tool goes into material above its flutes:
    /// the deepest it goes, and where the tool stood.
    Touches(Touch, Pose),
    /// It is planned, and could not be followed above its tool's flutes.
    Check(VerifyError),
}

/// Plans a project's runs, keeping what was planned for the first of
/// them that are still what they were. Each run is planned from the
/// stock the one before it left, and each that `asked` says is one to
/// look at is followed, as soon as it is planned, with what its tool has
/// above its flutes. Where one cannot be planned, or its tool goes into
/// material there, which of the project's runs it is and why: nothing
/// after it is planned, and it is not kept.
fn plan_runs(
    p: &Project,
    plans: &mut Plans,
    asked: &dyn Fn(usize) -> bool,
) -> Result<(), (usize, Stopped)> {
    let same = plans
        .runs
        .iter()
        .zip(&p.runs)
        .take_while(|(was, run)| **was == unplaced(run))
        .count();
    plans.runs.truncate(same);
    plans.planned.truncate(same);
    let mut one = p.clone();
    for i in same..p.runs.len() {
        let kept: Vec<Planned> = plans.planned.last().cloned().into_iter().collect();
        one.runs = match kept.is_empty() {
            true => vec![p.runs[i].clone()],
            false => vec![p.runs[i - 1].clone(), p.runs[i].clone()],
        };
        let mut made = one.plan_from(kept).map_err(|e| (i, Stopped::Plan(e)))?;
        let last = made.pop().expect("a run planned");
        plans.planned.push(last);
        let found = match asked(i) {
            true => touch(p, &plans.planned),
            false => Ok(None),
        };
        let stopped = match found {
            Ok(None) => None,
            Ok(Some((touch, stood))) => Some(Stopped::Touches(touch, stood)),
            Err(e) => Some(Stopped::Check(e)),
        };
        if let Some(stopped) = stopped {
            plans.planned.pop();
            return Err((i, stopped));
        }
        plans.runs.push(unplaced(&p.runs[i]));
    }
    Ok(())
}

/// Where the tool of the last of a project's runs planned so far goes
/// deepest into material above its flutes, if it goes into any: into
/// the stock the runs before it left, or into the finished part, as
/// [`Project::report_from`] finds it, with where the tool stood, as
/// [`Touches::stood`] says it. Only that run is followed, and not even
/// it where its tool stays over the blank.
fn touch(p: &Project, planned: &[Planned]) -> Result<Option<(Touch, Pose)>, VerifyError> {
    let Some((last, before)) = planned.split_last() else {
        return Ok(None);
    };
    let run = before.len();
    let tool = &p.tools[p.runs[run].tool].tool;
    if stays_over(&p.stock, tool, &last.path) {
        return Ok(None);
    }
    // The runs before it are given as followed already.
    let followed = RunReport {
        body: Some(BodyChecked {
            touches: Vec::new(),
            unjudged: Vec::new(),
        }),
        ..RunReport::default()
    };
    let checks = Checks {
        body: true,
        ..Checks::NONE
    };
    let report = p.report_from(planned, vec![followed; run], checks, TOLERANCE)?;
    let body = report.runs.into_iter().nth(run).and_then(|said| said.body);
    let deepest = |body: BodyChecked| {
        let touches = body.touches.into_iter();
        touches.max_by(|a, b| a.depth.total_cmp(&b.depth))
    };
    // A touch is found on a step of the path that was followed: the
    // move from the pose before to the pose the step arrives at.
    let stood = |touch: Touch| {
        let steps = &last.path.steps;
        let to = steps[touch.step].pose;
        let from = touch.step.checked_sub(1).map(|before| steps[before].pose);
        let height = |pose: &Pose| (pose.tip - P3::ORIGIN).dot(to.axis);
        match from {
            Some(from) if height(&from) < height(&to) => (touch, from),
            _ => (touch, to),
        }
    };
    Ok(body.and_then(deepest).map(stood))
}

/// Whether what a tool has above its flutes stays over the blank all
/// along a path: the tool keeps one axis, of unit length, and the lowest
/// of what it has there is never lower along that axis than the blank's
/// highest point, to within `TOLERANCE`. Material stands only where the blank was, so
/// nothing above the flutes of such a tool goes deeper into any than
/// following the path would say, and the path need not be followed to
/// know it. A tool that states nothing above its flutes has nothing to
/// follow a path with.
fn stays_over(blank: &Blank, tool: &Tool, path: &Path) -> bool {
    let Some(from) = above_flutes(&Silhouette::of(tool)) else {
        return true;
    };
    let Some(first) = path.steps.first() else {
        return true;
    };
    if !path.has_fixed_axis() {
        return false;
    }
    let axis = [first.pose.axis.x, first.pose.axis.y, first.pose.axis.z];
    // The highest corner of a box that holds the blank.
    let (low, high) = blank.bounds();
    let top: f64 = (0..3)
        .map(|k| (axis[k] * low[k]).max(axis[k] * high[k]))
        .sum();
    path.steps.iter().all(|step| {
        let tip = [step.pose.tip.x, step.pose.tip.y, step.pose.tip.z];
        let height: f64 = (0..3).map(|k| tip[k] * axis[k]).sum();
        height + from >= top - TOLERANCE
    })
}

/// The lowest height above a tool's tip at which it has anything that
/// removes nothing: its neck or its shank, where its flutes end, or its
/// holder's nose where that comes lower. None for a tool that states
/// neither.
fn above_flutes(tool: &Silhouette) -> Option<f64> {
    let lower = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    match tool {
        Silhouette::Flat { body, .. }
        | Silhouette::Cornered { body, .. }
        | Silhouette::Ball { body, .. }
        | Silhouette::Pointed { body, .. } => {
            let shank = body.as_ref().and_then(|b| b.shank).map(|s| s.flute_top);
            let holder = body
                .as_ref()
                .and_then(|b| b.holder.as_ref())
                .map(|h| h.nose_face);
            lower(shank, holder)
        }
        Silhouette::Rounder {
            cut_top, holder, ..
        }
        | Silhouette::Chamfer {
            cut_top, holder, ..
        } => lower(Some(*cut_top), holder.as_ref().map(|h| h.nose_face)),
        Silhouette::Profile { .. } => tool.cutting_top(),
    }
}

/// Leaves out every surface and hole of a job.
fn push_skips(project: &Project, skipped: &mut Vec<(usize, Skipped)>, job: &Job, why: &Out) {
    for (key, name, surfaces) in &job.names {
        skipped.push((*key, why.leaves(project, *key, name, surfaces)));
    }
}

/// The runs proposed for a job, and what was planned of the last of them.
type Chosen = (Vec<Draft>, Option<Planned>);

/// Tries each job's runs in the order they are cut, with the project's
/// own runs, and gives the runs of each job the text and the planner
/// take and whose tools touch nothing above their flutes. A job whose
/// runs are refused with one tool is tried with the next, and one
/// refused with every tool is left out with the refusal of the first it
/// was tried with. That is the tool that would have been proposed; a
/// narrower one is as often refused only because a preset's values do
/// not suit it, as a stepover wider than it is.
///
/// Every run tried is followed with what its tool has above its flutes
/// as soon as it is planned, against the stock the runs before it left,
/// and refused where the tool goes into material there. So a run is
/// judged by the stock it will meet, and the runs after one that gives
/// way are planned once, from what is cut before them. Such a refusal
/// is the one a job is left out with, before one of the text or the
/// planner: its run was the nearest to being proposed.
///
/// Each is planned for the machine, with its rates, as the program of
/// the text will be.
///
/// What is given is one for each job, none for a job left out. With
/// each job's runs comes what was planned of the last of them. What a job says of its holes where runs are proposed for it
/// is left out with them, and so is each circle its holes are opened at
/// that the runs proposed do not drill, or none are proposed to: with
/// the job's refusal where it has one, and otherwise with why nothing
/// that drills it was tried. So are holes that state a thread where the
/// runs proposed for them do not tap them: with the job's refusal, or
/// with why no tap was tried.
fn tried(
    tooled: &str,
    machine: &Machine,
    kept: &[Kept],
    jobs: &[Job],
    skipped: &mut Vec<(usize, Skipped)>,
) -> Result<Vec<Option<Chosen>>, ProposeError> {
    let with = Project::read(tooled).map_err(ProposeError::Read)?;
    let mut at: Vec<usize> = vec![0; jobs.len()];
    let mut refused: Vec<Option<Refusal>> = vec![None; jobs.len()];
    let mut plans = Plans::default();
    // Which of the project's runs is the last of each job's, once all
    // are planned.
    let mut last: Vec<Option<usize>> = vec![None; jobs.len()];
    loop {
        // The runs each job proposes now, in the order they are cut, each
        // with its text, its job and what it is.
        let mut runs: Vec<(String, usize, &Draft)> = Vec::new();
        for (j, job) in jobs.iter().enumerate() {
            for d in job.tries.get(at[j]).into_iter().flatten() {
                let tool = kept[d.tool].name();
                runs.push((statement(&with, kept, d, &tool), j, d));
            }
        }
        let placed: Vec<(usize, String)> =
            runs.iter().map(|(t, _, d)| (d.setup, t.clone())).collect();
        // The first job whose runs are refused, with why.
        let refusal: Option<(usize, Refusal)> = match with_runs(tooled, &placed) {
            Err((run, EditError::Read(e))) => {
                let (_, j, d) = &runs[run];
                Some((*j, Refusal::Read(kept[d.tool].tried(d, e.fault))))
            }
            Err((_, e)) => return Err(ProposeError::Edit(e)),
            Ok(text) => {
                let p = Project::read(&text).map_err(ProposeError::Read)?;
                let p = p.planned_for(machine);
                // Which of the runs tried a run of the project is, by the
                // line it is written on: none for one the project already
                // has.
                let tried = |run: usize| {
                    let first = p.statement(Line::Run, run).map(|s| p.statements[s].first);
                    let line = first.and_then(|n| text.lines().nth(n - 1));
                    runs.iter().find(|(t, _, _)| Some(t.as_str()) == line)
                };
                let asked = |run: usize| tried(run).is_some();
                match plan_runs(&p, &mut plans, &asked) {
                    Ok(()) => {
                        last = vec![None; jobs.len()];
                        for run in 0..p.runs.len() {
                            if let Some((_, j, _)) = tried(run) {
                                last[*j] = Some(run);
                            }
                        }
                        None
                    }
                    Err((_, Stopped::Check(e))) => return Err(ProposeError::Check(e)),
                    Err((run, Stopped::Plan(e))) => match tried(run) {
                        Some((_, j, d)) => Some((*j, Refusal::Plan(kept[d.tool].tried(d, e.why)))),
                        None => return Err(ProposeError::Plan(e)),
                    },
                    Err((run, Stopped::Touches(touch, stood))) => {
                        let (_, j, d) = tried(run).expect("a run followed is one tried");
                        let why = Touches {
                            part: touch.part,
                            into: touch.into,
                            depth: touch.depth,
                            flutes_reach: !d.short,
                            at: touch.at,
                            stood,
                        };
                        Some((*j, Refusal::Touches(kept[d.tool].tried(d, why))))
                    }
                }
            }
        };
        let Some((j, refusal)) = refusal else {
            break;
        };
        let stands = matches!(
            (&refused[j], &refusal),
            (Some(Refusal::Touches(_)), _) | (Some(_), Refusal::Read(_) | Refusal::Plan(_))
        );
        if !stands {
            refused[j] = Some(refusal);
        }
        at[j] += 1;
    }
    let mut chosen = Vec::new();
    for (j, job) in jobs.iter().enumerate() {
        let drafts = job.tries.get(at[j]);
        let opens = |draft: &Draft| matches!(draft.kind, "Ream" | "Bore");
        if !drafts.is_some_and(|drafts| drafts.iter().any(opens)) {
            let why = match refused[j].clone() {
                Some(r) => Skip::Refused(r).into(),
                None => job.unopened.clone(),
            };
            for (key, name) in &job.opened_at {
                skipped.push((*key, why.leaves(&with, *key, name, &[])));
            }
        }
        let taps = |draft: &Draft| draft.kind == "Tap";
        if let (Some(drafts), Some(untapped)) = (drafts, &job.untapped) {
            if !drafts.iter().any(taps) {
                let why = match refused[j].clone() {
                    Some(r) => Skip::Refused(r).into(),
                    None => untapped.clone(),
                };
                push_skips(&with, skipped, job, &why);
            }
        }
        match drafts {
            Some(drafts) => {
                let planned = last[j].and_then(|run| plans.planned.get(run)).cloned();
                skipped.extend(job.notes.iter().cloned());
                chosen.push(Some((drafts.clone(), planned)));
            }
            None => {
                let why = match refused[j].clone() {
                    Some(r) => Skip::Refused(r).into(),
                    None => job.otherwise.clone(),
                };
                push_skips(&with, skipped, job, &why);
                chosen.push(None);
            }
        }
    }
    Ok(chosen)
}

/// The proposal: the library's tools the runs use numbered as the
/// library gives them, the runs written with those numbers, and what is
/// left out in the order of the project's surfaces and then its holes.
fn finished(
    project: &Project,
    with: &Project,
    kept: &[Kept],
    chosen: Vec<Vec<Draft>>,
    mut skipped: Vec<(usize, Skipped)>,
) -> Proposal {
    let drafts: Vec<Draft> = chosen.into_iter().flatten().collect();
    let mut numbered: Vec<Kept> = kept.iter().filter(|k| k.given.is_none()).cloned().collect();
    let mut names: Vec<String> = kept.iter().map(Kept::name).collect();
    for (k, tool) in kept.iter().enumerate() {
        let used = drafts.iter().any(|d| d.tool == k);
        if tool.given.is_none() || !used {
            continue;
        }
        let own = tool
            .library
            .as_ref()
            .and_then(|name| name.strip_prefix('T'))
            .and_then(|n| n.parse().ok())
            .unwrap_or(tool.number);
        let mut given = tool.clone();
        given.number = free(&numbered, own);
        names[k] = given.name();
        numbered.push(given);
    }
    let mut tools: Vec<(u32, String)> = numbered
        .iter()
        .filter_map(|k| k.line().map(|line| (k.number, line)))
        .collect();
    tools.sort();
    let runs = drafts
        .iter()
        .map(|d| ProposedRun {
            setup: project.setups[d.setup].name.clone(),
            kind: d.kind,
            tool: names[d.tool].clone(),
            preset: d.preset.clone(),
            surfaces: d
                .surfaces
                .iter()
                .map(|&s| project.surfaces[s].name.clone())
                .collect(),
            text: statement(with, kept, d, &names[d.tool]),
        })
        .collect();
    skipped.sort_by_key(|(key, _)| *key);
    Proposal {
        tools: tools.into_iter().map(|(_, line)| line).collect(),
        runs,
        skipped: skipped.into_iter().map(|(_, s)| s).collect(),
    }
}

impl Proposal {
    /// A project's text with the proposal put in: its tools after the
    /// project's last tool, or after its stock where it has none, and
    /// each run after the last run of its setup, or at the end where its
    /// setup has none. Every other byte stays as it was, and the text
    /// that comes back reads. `text` is the text it was proposed for.
    pub fn applied(&self, text: &str) -> Result<String, EditError> {
        let tooled = with_tools(text, &self.tools)?;
        let project = Project::read(&tooled).map_err(EditError::Read)?;
        let mut runs = Vec::new();
        for run in &self.runs {
            let setup = project
                .setups
                .iter()
                .position(|s| s.name == run.setup)
                .ok_or(EditError::NotOneStatement)?;
            runs.push((setup, run.text.clone()));
        }
        with_runs(&tooled, &runs).map_err(|(_, e)| e)
    }

    /// The lines the proposal puts in, the tools before the runs, and
    /// what it leaves out, each as a comment that says why and the tool
    /// that came nearest, where there is one.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for line in self.tools.iter().chain(self.runs.iter().map(|r| &r.text)) {
            out.push_str(line);
            out.push('\n');
        }
        for s in &self.skipped {
            out.push_str(&format!("# Not proposed: {s}\n"));
        }
        out
    }
}

mod place;

#[cfg(test)]
mod tests;
