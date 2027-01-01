//! Project text files: what a `.part` file and a `.machine` file say, read
//! into values.
//!
//! A project says what the stock is, which tools there are, what surfaces
//! the part has and which paths cut which surfaces. A surface is drawn in
//! the file: a frame to draw in, a curve drawn in the frame, and the
//! surface the curve makes, which is the flat inside it, the walls it
//! makes when it is carried along the frame's normal, or the walls ruled
//! between it and a second curve. Every choice a path
//! is cut with is written on its own `run` line, and nothing has a
//! default.
//!
//! Only what something can plan is read. Every other word is refused with
//! the line it stands on.

mod compare;
mod edit;
mod facing;
mod facts;
mod fineness;
mod fixture;
mod given;
mod header;
mod holder;
mod kept;
mod library;
mod machine;
mod makers;
mod nearby;
mod orbit;
mod propose;
mod read;
mod report;
mod sheet;
mod sound;
mod standing;
mod takes;
#[cfg(test)]
mod tests;
mod text;
mod through;
mod unsteady;
mod warned;

use std::fmt;
use std::ops::Range;

use bedev_machine::{emit_said_in, EmitError, Emitted, Machine, MachineError, Says};

pub use bedev_machine::{
    clock, JointValue, LeftOut, Lines, Moved, Orbit, PathTime, Reached, Reposition, Repositions,
    Restate, StepJoints, StepTime, StepTimes, Time, ToolChange, Unit,
};
use bedev_math::{Portable as _, Said, P3, V3};
use bedev_ops::{
    approached, bore, bore_sound, drill, drill_sound, edge, edge_sound, face, face_less_air,
    face_sound, face_trimmed, pocket_entered, pocket_less_air, pocket_sound, pocket_trimmed,
    side_less_air, side_passes, side_ruled, side_ruled_sound, side_sound, side_trimmed, side_under,
    side_under_sound, side_worn, side_worn_less_air, side_worn_sound, Cutting, Direction, Drilling,
    Entry, Feeds, Hole, OpsError, Pass, Peck, Siding, DRILL_WITHIN,
};
use bedev_ops::{spot, spot_sound, tap, tap_sound, Boring, SpotTo, Spotting, Tapping};
pub use bedev_ops::{Approach, Rapid};
pub use bedev_path::between;
use bedev_path::{Dwell, Path, Pose, SetupId, ToolId, Wear};
use bedev_stock::{Blank, Stock, StockError};
use bedev_surface::{
    BoundError, Extrude, ExtrudeError, FootError, Outline, OutlineError, Region, RegionError,
    Ruled, RuledError,
};
pub use bedev_surface::{Break, Edge, ToolSide};
use bedev_tool::{Kind, Silhouette, Tool, ToolError};
use bedev_verify::{check_cut, Finding, VerifyError};
pub use compare::{
    compare, Changed, CompareError, Compared, FeedsDiffer, How, MovesDiffer, Place, RunCompared,
    Which,
};
pub use edit::{
    insert_after, insert_before, insert_field, insert_row, is_row, is_value, move_after,
    move_before, remove_field, remove_row, remove_setup, remove_statement, set, set_fields,
    EditError, Spot,
};
pub use facing::{facing, Facing};
pub use facts::{Bottom, FactsError, Heights, HoleFacts, InsideCorners, SurfaceFacts, WallFacts};
pub use fineness::{Fineness, CELLS, TOLERANCE};
pub use fixture::Fixture;
pub use header::{fingerprint, Source, WrittenFrom};
pub use holder::{Held, Holder, HolderFault, SeatFault};
pub use kept::{kept_findings, kept_runs};
pub use library::{
    library_place, settings_place, Library, LibraryError, LibraryFault, LibraryMachine,
    LibraryTool, Preset, PresetTool, UnitsDiffer, LIBRARY_PLACE,
};
pub use machine::machine;
pub use makers::{
    Caution, ForLibrary, MakerTool, MakerTools, NotTaken, Source as MakerSource, Taken, UnfitRow,
    WhyUnfit,
};
use nearby::Nearby;
pub use orbit::{During, TurnTouch};
pub use propose::{
    propose, propose_noted, Asked, Left, Nearest, Noted, Proposal, ProposeError, ProposedRun,
    Refusal, Scope, Skip, Skipped, Touches, Tried,
};
pub use report::{Checks, Report, RunReport};
pub use sheet::{Sheet, SheetError, SheetRun, SheetSetup, SheetTool, Turn};
pub use sound::{sound, Unfit, Unsound};
pub use standing::{Stands, WhyLeft};
pub use takes::{Holds, Names, Takes, TAKES};
pub use through::through;
pub use unsteady::Unsteady;
pub use warned::Warning;

/// A tool a project declares.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedTool {
    /// The name the file gives it: `T` and its number.
    pub name: String,
    pub id: ToolId,
    pub tool: Tool,
    /// How it says it is in a holder the project declares, if it names
    /// one. The tool states what is worked out from that already.
    pub held: Option<Held>,
}

/// How the part is held on the machine for a group of paths. Everything
/// a project draws, its stock and its paths are in one frame, the part's,
/// whichever setup a path is cut in. A setup says where that frame is on
/// the machine: its origin is the part's, and its directions are the
/// machine's.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    pub name: String,
    /// The machine's word for the work offset the setup is at.
    pub offset: String,
    /// Where the setup's origin sits in the machine's frame, with every
    /// joint at nothing.
    pub sits: P3,
    /// How the part is turned on the machine. With none the part's
    /// directions are the machine's.
    pub turned: Option<Turned>,
    /// Where the setup's program says again everything in force.
    pub restate: Restate,
    /// Whether the setup's program has a header: what it holds said at
    /// its top, and each run said where its lines begin. What the
    /// program was written from is said with it or without.
    pub header: bool,
    /// Whether the setup's `Face`, `Pocket` and `Side` runs leave out
    /// their passes that meet no material in the stock the runs before
    /// left, to within [`TOLERANCE`]. Ruled walls, a cutter on a neck
    /// and every other kind of run are cut whole.
    pub skips_air: bool,
    /// Whether those runs leave out the stretches inside a pass that
    /// meet no material as well, the tool lifting over each. Only with
    /// `skips_air`. A `Side` run cut with wear compensation is not
    /// trimmed inside a pass.
    pub trims_air: bool,
    /// How the tools of the setup's `Face`, `Pocket`, `Side` and `Edge`
    /// runs come down to material and leave it. With none a way down is
    /// at the plunge feed from the height the run travels at, and a lift
    /// is made without cutting. Runs that make holes come down by their
    /// own `lift` and are what they are without it.
    pub approach: Option<Approach>,
    /// What holds the part while the setup's runs are cut, in the order
    /// it is written.
    pub fixtures: Vec<Fixture>,
}

impl Setup {
    /// Whether `sits` is exactly `0 0 0`, which is what is written where
    /// the place is not known: where a slide stands as the machine
    /// counts it is then as good as not known.
    pub fn stand_in(&self) -> bool {
        self.sits.x == 0.0 && self.sits.y == 0.0 && self.sits.z == 0.0
    }
}

/// How a part is turned on a machine: the directions the part frame's
/// three axes have in the machine's frame, with every joint at nothing.
/// They are of unit length, square to each other and right-handed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turned {
    pub x: V3,
    pub y: V3,
    pub z: V3,
}

impl Turned {
    /// A direction of the part's frame, in the machine's.
    pub fn on_machine(&self, v: V3) -> V3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    /// A direction of the machine's frame, in the part's.
    pub fn on_part(&self, v: V3) -> V3 {
        V3::new(self.x.dot(v), self.y.dot(v), self.z.dot(v))
    }
}

impl Setup {
    /// A pose of the part's frame as the machine sees it in this setup:
    /// in the setup's frame, whose origin is the part's and whose
    /// directions are the machine's.
    pub fn on_machine(&self, pose: &Pose) -> Pose {
        match &self.turned {
            None => *pose,
            Some(turned) => Pose {
                tip: P3::ORIGIN + turned.on_machine(pose.tip - P3::ORIGIN),
                axis: turned.on_machine(pose.axis),
            },
        }
    }

    /// A pose the machine sees in this setup, in the part's frame.
    pub fn on_part(&self, pose: &Pose) -> Pose {
        match &self.turned {
            None => *pose,
            Some(turned) => Pose {
                tip: P3::ORIGIN + turned.on_part(pose.tip - P3::ORIGIN),
                axis: turned.on_part(pose.axis),
            },
        }
    }

    /// A path of the part's frame as the machine sees it in this setup.
    /// `None` when the part is not turned, and the path is that already.
    fn path_on_machine(&self, path: &Path) -> Option<Path> {
        self.turned.as_ref()?;
        let mut seen = path.clone();
        for step in &mut seen.steps {
            step.pose = self.on_machine(&step.pose);
        }
        Some(seen)
    }
}

/// A plane to draw in. Its normal and its direction across are of unit
/// length and square to each other, whatever lengths the file gives them.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub name: String,
    pub origin: P3,
    /// The direction a tool stands along.
    pub normal: V3,
    /// One direction across the plane.
    pub u: V3,
}

impl Frame {
    /// The second direction across the plane: the normal crossed with
    /// `u`.
    pub fn v(&self) -> V3 {
        self.normal.cross(self.u)
    }

    /// Where a point drawn in the frame is.
    pub fn at(&self, [u, v]: [f64; 2]) -> P3 {
        self.origin + self.u * u + self.v() * v
    }
}

/// A closed curve whose sides are straight lines or arcs, drawn in a
/// frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub name: String,
    /// Which of the project's frames.
    pub frame: usize,
    /// The corners in the order they are written, each measured along
    /// the frame's two directions.
    pub corners: Vec<[f64; 2]>,
    /// The side that leaves each corner for the next, the last going
    /// back to the first: a line or an arc. One for each corner.
    pub edges: Vec<Edge>,
    /// The thread of the hole a circle is, where the curve says one.
    pub thread: Option<Thread>,
}

/// The thread a hole is cut with: its diameter, which is wider than the
/// hole as it is drilled, and how far it goes along the hole's axis in
/// one turn, both in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thread {
    pub dia: f64,
    pub pitch: f64,
}

/// The thread a hole states and the thread the tap pointed at it cuts,
/// which is another: the curve's name and its thread, the tool's name
/// and its diameter and pitch, and how far apart each two may be, all
/// in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadDiffers {
    pub hole: String,
    pub thread: Thread,
    pub tool: String,
    pub tap: Thread,
    pub within: f64,
}

impl Thread {
    /// Whether a tap cuts this thread: its diameter and its pitch are
    /// the thread's, to within what a drill may differ from its hole by.
    pub fn cut_by(&self, tap: &Tool) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= DRILL_WITHIN;
        near(tap.dia, self.dia) && tap.pitch.is_some_and(|pitch| near(pitch, self.pitch))
    }
}

impl Curve {
    /// The curve as an outline: its corners and the side that leaves
    /// each.
    pub fn outline(&self) -> Result<Outline, OutlineError> {
        Outline::new(self.corners.clone(), self.edges.clone())
    }

    /// The centre and the diameter of the curve, if it is one circle.
    pub fn circle(&self) -> Option<([f64; 2], f64)> {
        match (&self.corners[..], &self.edges[..]) {
            ([corner], [Edge::Arc { centre, .. }]) => {
                let radius = (corner[0] - centre[0]).phypot(corner[1] - centre[1]);
                Some((*centre, 2.0 * radius))
            }
            _ => None,
        }
    }

    /// The curve as corners joined by straight lines: its own corners,
    /// and along each arc as many points of it as keep every line within
    /// `within` of the arc, in millimetres. For showing the curve;
    /// nothing is planned or checked from it. A curve that is no outline
    /// gives its corners.
    pub fn chords(&self, within: f64) -> Vec<[f64; 2]> {
        match self.outline() {
            Ok(outline) => outline.chords(within),
            Err(_) => self.corners.clone(),
        }
    }
}

/// A surface of the part. The tool that cuts it is on the side its
/// normal points to.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub name: String,
    /// Which of the project's curves it is made from.
    pub curve: usize,
    /// Which of the project's curves are left out of it, in the order
    /// they are named: a region's islands, or the loops that stand in
    /// the space on the tool's side of walls.
    pub less: Vec<usize>,
    /// Which of the project's curves walls with the tool outside them
    /// stand inside, where the surface says one. None for a region.
    pub within: Option<usize>,
    /// Which of the project's curves ruled walls run up to: their high
    /// loop. Their low loop is `curve`. None for any other surface.
    pub high: Option<usize>,
    /// The cone a drill's point leaves under round walls with the tool
    /// inside them, where the surface says one. None for a region.
    pub point: Option<Pointed>,
    pub kind: SurfaceKind,
}

/// The cone under the low end of round walls: what a drill's point
/// leaves at the bottom of a hole that does not go through.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pointed {
    /// The cone's included angle, in degrees.
    pub angle: f64,
    /// The centre of the walls' circle, measured along their frame's two
    /// directions.
    pub centre: [f64; 2],
    /// The circle's radius, in millimetres.
    pub radius: f64,
}

impl Pointed {
    /// How far the cone's tip is below the walls' low end.
    pub fn length(&self) -> f64 {
        self.radius / (self.angle / 2.0).to_radians().ptan()
    }
}

/// What a surface is made of its loop.
#[derive(Debug, Clone, PartialEq)]
pub enum SurfaceKind {
    /// The flat inside the loop, less its islands.
    Region(Region),
    /// The walls the loop makes when it is carried along its frame's
    /// normal.
    Extrude(Extrude),
    /// The walls ruled between the loop and a high loop.
    Ruled(Ruled),
}

impl SurfaceKind {
    /// The kind word a surface of this kind is written with.
    pub fn word(&self) -> &'static str {
        match self {
            SurfaceKind::Region(_) => "Region",
            SurfaceKind::Extrude(_) => "Extrude",
            SurfaceKind::Ruled(_) => "Ruled",
        }
    }
}

impl Surface {
    /// The flat inside a loop, if the surface is one.
    pub fn region(&self) -> Option<&Region> {
        match &self.kind {
            SurfaceKind::Region(region) => Some(region),
            SurfaceKind::Extrude(_) | SurfaceKind::Ruled(_) => None,
        }
    }

    /// The walls a loop makes, if the surface is those.
    pub fn extrude(&self) -> Option<&Extrude> {
        match &self.kind {
            SurfaceKind::Extrude(walls) => Some(walls),
            SurfaceKind::Region(_) | SurfaceKind::Ruled(_) => None,
        }
    }

    /// The walls ruled between two loops, if the surface is those.
    pub fn ruled(&self) -> Option<&Ruled> {
        match &self.kind {
            SurfaceKind::Ruled(walls) => Some(walls),
            SurfaceKind::Region(_) | SurfaceKind::Extrude(_) => None,
        }
    }

    /// The direction a tool cutting the surface stands along: for ruled
    /// walls, the one from their low loop's plane to their high loop's,
    /// which a tool laid along a ruling leans from.
    pub fn axis(&self) -> V3 {
        match &self.kind {
            SurfaceKind::Region(region) => region.axis(),
            SurfaceKind::Extrude(walls) => walls.axis(),
            SurfaceKind::Ruled(walls) => walls.axis(),
        }
    }

    /// Whether `distance_tool_side` changes by no more than the distance
    /// moved, as it does for all but some ruled walls ([`Ruled::steady`]).
    pub fn steady(&self) -> bool {
        self.ruled().is_none_or(Ruled::steady)
    }

    /// The most `distance_tool_side` may change by over the distance
    /// moved, in millimetres: nothing where it is steady
    /// ([`Ruled::unsteady_by`]).
    pub fn unsteady_by(&self) -> f64 {
        self.ruled().map_or(0.0, Ruled::unsteady_by)
    }

    /// The signed distance from a point to the space on the tool's side
    /// of the surface, negative inside that space. The finished part
    /// keeps none of it.
    pub fn distance_tool_side(&self, p: P3) -> f64 {
        match &self.kind {
            SurfaceKind::Region(region) => region.distance_above(p),
            SurfaceKind::Ruled(walls) => walls.distance_tool_side(p),
            SurfaceKind::Extrude(walls) => match &self.point {
                None => walls.distance_tool_side(p),
                Some(point) => {
                    // The hole and its cone in the plane of how far a
                    // point is from the hole's axis and how high it is:
                    // the wall, the high end, and the cone's flank from
                    // the low end's rim to its tip. What the three hold
                    // has no hollow, so the greatest of them is the
                    // distance inside it and never more than the
                    // distance outside.
                    let (uv, height) = walls.locate(p);
                    let off = (uv[0] - point.centre[0]).phypot(uv[1] - point.centre[1]);
                    let (wall, length) = (off - point.radius, point.length());
                    let flank = (wall * length + (walls.low() - height) * point.radius)
                        / length.phypot(point.radius);
                    flank.max(wall).max(height - walls.high())
                }
            },
        }
    }
}

/// What a run cuts, and how its path is planned.
#[derive(Debug, Clone, PartialEq)]
pub enum Cut {
    /// A region cut down to, its edges open.
    Face {
        /// Which of the project's surfaces.
        on: usize,
        /// The most that neighbouring passes may lie apart, in
        /// millimetres.
        stepover: f64,
    },
    /// A region cut down to, its edges walls, but for those with no
    /// material beyond them.
    Pocket {
        /// Which of the project's surfaces.
        floor: usize,
        /// The most that neighbouring passes may lie apart, in
        /// millimetres.
        stepover: f64,
        direction: Direction,
        /// How far the chords an arc is written as may lie from it, in
        /// millimetres. Stated when the floor's outline turns inward or
        /// has an arc, the floor has an island or the tool comes down a
        /// helix, and only then.
        chord: Option<f64>,
        /// How the tool comes down into material.
        entry: Entry,
        /// The stock to leave on the walls the floor ends at: how far
        /// off them the tool's side stays, in millimetres. With none
        /// they are cut to themselves. What the run leaves on the floor
        /// is its `how`'s.
        leave_wall: Option<f64>,
    },
    /// Walls cut with the tool's flank, in a pass round them at each
    /// level. A cutter on a neck, a `TSlotCutter`, comes to them from
    /// beside the stock, so that the part may stand over them. Ruled
    /// walls are cut with the tool's side laid along their rulings.
    Side {
        /// Which of the project's surfaces.
        walls: usize,
        direction: Direction,
        /// How far the chords a corner's arc is written as may lie from
        /// it, in millimetres. Stated when the tool goes round a corner
        /// or along an arc: when it is outside the walls, or inside walls
        /// whose outline turns inward or has an arc, or ruled walls one
        /// of whose loops does. Only then.
        chord: Option<f64>,
        /// How far from the pass's start the tool comes down and feeds
        /// in from, and feeds out to after the pass, in millimetres.
        /// With none it comes straight down onto the start, and a cutter
        /// on a neck as near as is clear of the stock by the lift.
        lead: Option<f64>,
        /// The most the tool takes across at a time, in millimetres: it
        /// goes round farther from the walls first, and last at the
        /// walls. With none it goes round once.
        stepover: Option<f64>,
        /// How far from the walls the stock to take stands, in
        /// millimetres. With none, and a stepover, it is read from the
        /// stock. A cutter on a neck states none.
        width: Option<f64>,
        /// How many times more the pass at the walls is gone round at
        /// each level, taking nothing further. A cutter on a neck states
        /// none.
        spring: Option<usize>,
        /// How the tool comes down into material. With none it comes
        /// straight down. A cutter on a neck states none.
        entry: Option<Entry>,
        /// The stock to leave on the floor: how far above the walls' low
        /// end the tip stops, in millimetres. With none it goes to the
        /// low end. A cutter on a neck states none.
        leave_floor: Option<f64>,
        /// Whether the pass at the walls is cut with wear compensation:
        /// the machine shifts the tool off the walls by what the
        /// operator enters in the tool's wear register, which is
        /// nothing until they do. The path is planned and written with
        /// nothing entered. It needs a lead, and has no place on ruled
        /// walls or for a cutter on a neck.
        wear: bool,
    },
    /// Round holes drilled down their axes, in the order they are named.
    Drill {
        /// Which of the project's curves, each a circle.
        holes: Vec<usize>,
        /// How far below its mouth each hole's full diameter goes, in
        /// millimetres.
        depth: f64,
        /// How the drill comes out between bites. With none it feeds to
        /// depth in one go.
        peck: Option<Peck>,
    },
    /// Round holes spotted down their axes with a tool's cone, in the
    /// order they are named: before they are drilled, or to chamfer
    /// their mouths.
    Spot {
        /// Which of the project's curves, each a circle.
        holes: Vec<usize>,
        /// How deep: the tip's depth, how wide the cone is at each
        /// mouth, or the chamfer it leaves round each mouth, in
        /// millimetres.
        to: SpotTo,
        /// How long the tool waits at its depth, in seconds.
        dwell: Option<f64>,
    },
    /// A thread tapped into round holes down their axes, in the order
    /// they are named. Such a run states no feed: its `how` holds the
    /// tap's pitch for each turn of the spindle.
    Tap {
        /// Which of the project's curves, each a circle.
        holes: Vec<usize>,
        /// How far below its mouth the tap's end goes in each hole, in
        /// millimetres.
        depth: f64,
    },
    /// The walls of round holes reamed down their axes, in the order
    /// they are named.
    Ream {
        /// Which of the project's curves, each a circle.
        holes: Vec<usize>,
        /// How far below its mouth the tool's end goes in each hole, in
        /// millimetres.
        depth: f64,
        /// The feed coming out, in millimetres a minute. With none the
        /// tool comes out at the feed it went down at.
        out: Option<f64>,
        /// How long the tool waits at its depth, in seconds.
        dwell: Option<f64>,
    },
    /// The walls of round holes bored down their axes, in the order
    /// they are named. As `Ream`, with a boring bar.
    Bore {
        holes: Vec<usize>,
        depth: f64,
        out: Option<f64>,
        dwell: Option<f64>,
    },
    /// The edge at the high end of walls broken, as the walls state it,
    /// in one pass along it with a chamfer mill or a corner rounder. Such
    /// a run has no stepdown and leaves no stock: its `how` holds a
    /// stepdown without end, which is one level whatever stands, and no
    /// stock to leave.
    Edge {
        /// Which of the project's surfaces.
        walls: usize,
        direction: Direction,
        /// How far the chords an arc of the pass is written as may lie
        /// from it, in millimetres. Stated when a `Side` run round the
        /// same walls states one, and only then.
        chord: Option<f64>,
        /// How far from the pass's start the tool comes down and feeds
        /// in from, and feeds out to after the pass, in millimetres.
        /// With none it comes straight down onto the start.
        lead: Option<f64>,
    },
}

impl Cut {
    /// The kind word a run that cuts this way is written with.
    pub fn word(&self) -> &'static str {
        match self {
            Cut::Face { .. } => "Face",
            Cut::Pocket { .. } => "Pocket",
            Cut::Side { .. } => "Side",
            Cut::Drill { .. } => "Drill",
            Cut::Spot { .. } => "Spot",
            Cut::Tap { .. } => "Tap",
            Cut::Ream { .. } => "Ream",
            Cut::Bore { .. } => "Bore",
            Cut::Edge { .. } => "Edge",
        }
    }

    /// Which of the project's surfaces the run cuts. None for a run that
    /// is pointed at curves.
    pub fn surface(&self) -> Option<usize> {
        match *self {
            Cut::Face { on, .. } => Some(on),
            Cut::Pocket { floor, .. } => Some(floor),
            Cut::Side { walls, .. } | Cut::Edge { walls, .. } => Some(walls),
            Cut::Drill { .. }
            | Cut::Spot { .. }
            | Cut::Tap { .. }
            | Cut::Ream { .. }
            | Cut::Bore { .. } => None,
        }
    }

    /// Which of the project's curves the run drills, or spots, taps,
    /// reams or bores, in the order it goes down them. None for a run
    /// that is pointed at a surface.
    pub fn holes(&self) -> &[usize] {
        match self {
            Cut::Drill { holes, .. }
            | Cut::Spot { holes, .. }
            | Cut::Tap { holes, .. }
            | Cut::Ream { holes, .. }
            | Cut::Bore { holes, .. } => holes,
            _ => &[],
        }
    }

    /// The kind words of what a run that cuts this way may be pointed
    /// at: surfaces', or a curve's.
    pub fn cuts(&self) -> &'static [&'static str] {
        match self {
            Cut::Face { .. } | Cut::Pocket { .. } => &["Region"],
            Cut::Side { .. } => &["Extrude", "Ruled"],
            Cut::Edge { .. } => &["Extrude"],
            Cut::Drill { .. }
            | Cut::Spot { .. }
            | Cut::Tap { .. }
            | Cut::Ream { .. }
            | Cut::Bore { .. } => &["Circle"],
        }
    }

    /// The kinds of tool a run that cuts this way down holes is cut
    /// with, by its kind word. None for a run that is pointed at a
    /// surface, which says what tool it takes where it is planned.
    pub fn tools(word: &str) -> Option<&'static [Kind]> {
        Some(match word {
            "Drill" => &[Kind::Drill],
            "Spot" => &[Kind::Drill, Kind::ChamferMill],
            "Tap" => &[Kind::Tap],
            "Ream" => &[Kind::Reamer],
            "Bore" => &[Kind::BoringBar],
            _ => return None,
        })
    }
}

/// A run pointed at a surface, or a curve, of a kind it does not cut.
#[derive(Debug, Clone, PartialEq)]
pub struct WrongKind {
    /// The run's kind word.
    pub run: &'static str,
    /// The kind words of the surfaces such a run cuts.
    pub cuts: &'static [&'static str],
    /// The surface the run is pointed at, and its kind word.
    pub surface: String,
    pub kind: &'static str,
}

/// The article a word takes where a sentence says one of its kind: `an`
/// before a vowel, as `an Edge`, and `a` before anything else.
pub(crate) fn article(word: &str) -> &'static str {
    match word.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

impl fmt::Display for WrongKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cuts: Vec<String> = self.cuts.iter().map(|kind| format!("`{kind}`")).collect();
        write!(
            f,
            "{} `{}` run cuts a surface that is {}, and `{}` is `{}`",
            article(self.run),
            self.run,
            cuts.join(" or "),
            self.surface,
            self.kind
        )
    }
}

/// What is wrong with a run pointed at a surface it does not cut.
pub(crate) fn wrong_kind(cut: &Cut, surface: &Surface) -> WrongKind {
    WrongKind {
        run: cut.word(),
        cuts: cut.cuts(),
        surface: surface.name.clone(),
        kind: surface.kind.word(),
    }
}

/// Refuses a run that states a choice its path has no place for: the
/// first of these that is stated, each a choice in words with whether it
/// is. `path` is the path, in words.
fn no_place(stated: &[(&'static str, bool)], path: &'static str) -> Result<(), Why> {
    match stated.iter().find(|(_, is)| *is) {
        Some(&(what, _)) => Err(Why::Plan(OpsError::NoPlace { what, path })),
        None => Ok(()),
    }
}

/// One path a project asks for, with every choice it is cut with.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// The line the run begins on, from one.
    pub line: usize,
    /// Which of the project's setups.
    pub setup: usize,
    /// Which of the project's tools.
    pub tool: usize,
    pub cut: Cut,
    /// The feeds, the lift, the stepdown and the stock to leave the path
    /// is cut with. A `Drill` run has a feed and a lift and no more of
    /// these: its plunge and its stepdown are nothing, and how deep it
    /// goes at a time is its cut's.
    pub how: Pass,
    /// The spindle's speed, in turns a minute.
    pub spindle: f64,
    pub coolant: bool,
}

/// A project, as its text says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    /// The name of the file the text was read from, without the folders
    /// it is in, for a program to say. `None` where the text was read
    /// from no file, or nothing has said which.
    pub file: Option<String>,
    /// The fingerprint of the text, which a program says so that it can
    /// be traced to that text.
    pub fingerprint: u64,
    /// The unit every length of the text is written in, and every feed
    /// by the minute. What is read from the text is millimetres whatever
    /// it is: each length and feed is turned into them once, as it is
    /// read. The program is written in this unit on a machine that
    /// states it among the units its programs may be written in.
    pub units: Unit,
    /// The file the project names for its machine, if it names one.
    /// Nothing opens it yet.
    pub machine: Option<String>,
    /// How fast the machine the project is planned for goes where it
    /// does not cut, as [`Project::planned_for`] takes it from the
    /// machine. `None` for a project just read, which knows no machine,
    /// and for a machine that does not say. Only the runs of a setup
    /// that says `skip=stretches` are planned with it.
    pub rapid: Option<Rapid>,
    /// The blank the stock starts as.
    pub stock: Blank,
    pub holders: Vec<Holder>,
    pub tools: Vec<NamedTool>,
    pub setups: Vec<Setup>,
    pub frames: Vec<Frame>,
    pub curves: Vec<Curve>,
    pub surfaces: Vec<Surface>,
    /// The runs, in the order they are cut.
    pub runs: Vec<Run>,
    /// Every statement of the text and the lines it stands on, in the
    /// order they are written.
    pub statements: Vec<Placed>,
    /// The comment written just above each statement, one for each of
    /// `statements` in their order: the lines that hold nothing but a
    /// comment and stand right above the statement's first line, with no
    /// line of another kind between, each without its `#` and the spaces
    /// round what it says. Empty for a statement with none. What the text
    /// says and how it is written are the same with them or without.
    pub comments: Vec<Vec<String>>,
}

/// The kinds of statement a project holds, in the order they are read:
/// each kind names only things of the kinds before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Line {
    Units,
    Machine,
    Stock,
    Holder,
    Tool,
    Setup,
    Fixture,
    Frame,
    Curve,
    Surface,
    Run,
}

impl Line {
    /// Every kind, in the order they are read.
    pub const ALL: [Line; 11] = [
        Line::Units,
        Line::Machine,
        Line::Stock,
        Line::Holder,
        Line::Tool,
        Line::Setup,
        Line::Fixture,
        Line::Frame,
        Line::Curve,
        Line::Surface,
        Line::Run,
    ];

    /// The word that begins a statement of this kind.
    pub fn word(self) -> &'static str {
        match self {
            Line::Units => "units",
            Line::Machine => "machine",
            Line::Stock => "stock",
            Line::Holder => "holder",
            Line::Tool => "tool",
            Line::Setup => "setup",
            Line::Fixture => "fixture",
            Line::Frame => "frame",
            Line::Curve => "curve",
            Line::Surface => "surface",
            Line::Run => "run",
        }
    }

    /// The kind of statement a word begins, if it begins one.
    pub fn of(word: &str) -> Option<Line> {
        Line::ALL.into_iter().find(|line| line.word() == word)
    }

    /// True for a kind of statement a project has no more than one of.
    pub fn once(self) -> bool {
        matches!(self, Line::Units | Line::Machine | Line::Stock)
    }
}

/// The text of the smallest project there is: its version, its units and
/// a block of stock, which every project has. It reads, and has nothing to plan.
pub const NEW: &str = "version 1\nunits mm\nstock Box(w=100, l=100, h=20, x=0, y=0, z=0)\n";

/// A piece of a project's text that is one value.
#[derive(Debug, Clone, PartialEq)]
pub struct Value {
    /// The value exactly as it is written.
    pub text: String,
    /// The bytes of the project's text it stands on.
    pub at: Range<usize>,
}

/// One `name=value` of a statement's bracket.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub value: Value,
}

/// Where one statement stands in a project's text, and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub line: Line,
    /// The name the statement declares, if its kind declares one.
    pub name: Option<String>,
    /// The first and last lines it stands on, from one.
    pub first: usize,
    pub last: usize,
    /// How many statements of its kind are written above it. That is the
    /// place of what it declares in the project's list for its kind:
    /// `tools`, `setups`, `frames`, `curves`, `surfaces` or `runs`.
    pub index: usize,
    /// The kind word before the bracket, such as `Box`, `Endmill`, `Loop`,
    /// `Region` or `Pocket`. A setup and a frame have none.
    pub kind: Option<Value>,
    /// What a statement with no bracket says after its first word.
    pub value: Option<Value>,
    /// The bracket's fields, in the order they are written.
    pub fields: Vec<Field>,
    /// The bracket's rows, in the order they are written.
    pub rows: Vec<Value>,
}

/// One run's path, and the stock once it has been cut.
#[derive(Debug, Clone)]
pub struct Planned {
    pub path: Path,
    /// Where in the path the tool waits, and how long.
    pub dwells: Vec<Dwell>,
    /// Where in the path the machine shifts the tool by what its wear
    /// register holds.
    pub wear: Vec<Wear>,
    pub after: Stock,
}

/// Why a project's text could not be read.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectError {
    /// The line, from one.
    pub line: usize,
    pub fault: Fault,
}

/// What is wrong on a line.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// A bracket opens twice, closes twice, or has something after it.
    Bracket,
    /// A statement's bracket is never closed. Holds the line below that
    /// opens another, if one does.
    Open { by: Option<usize> },
    /// The statement is of no kind there is. Holds what it should be a
    /// kind of, the word it has, and the kinds there are.
    Kind {
        what: &'static str,
        name: String,
        kinds: &'static str,
    },
    /// A field the statement must have is absent, and one it does not
    /// have is nearly named as it is.
    Misspelt { name: String, meant: &'static str },
    /// The line begins with a word that begins no line of a project.
    Line(String),
    /// The statement is not written the way its kind is. Holds the way.
    Written(&'static str),
    /// A word a project may hold that nothing reads yet.
    NotRead(String),
    /// A field, or a line a project has one of, is given twice.
    Twice(String),
    /// A `version` line names a version later than the newest this
    /// build reads. Holds the version as it is written, and that newest.
    Newer { version: String, newest: u32 },
    /// A field the statement must have is absent.
    Missing(&'static str),
    /// A field's value is not what the field holds.
    Value(&'static str),
    /// A field the statement does not have.
    Field(String),
    /// A row where the statement has none, or one that is not its
    /// numbers.
    Row(String),
    /// A row that says an arc, with no corner on the row above it for
    /// the arc to leave.
    ArcFrom(String),
    /// An arc whose two ends are not the same distance from its centre.
    /// Holds how far each is, the end above first, and how far apart the
    /// two may be, all in the unit the text is written in.
    ArcEnds { above: f64, below: f64, within: f64 },
    /// A name is given to two things of one kind.
    Named(String),
    /// A statement names something the project does not declare.
    NoSuch { what: &'static str, name: String },
    /// The project ends without this line, which every project has.
    Lacks(&'static str),
    /// A tool's name is not `T` and a number.
    ToolName(String),
    /// A tool's numbers do not describe one possible tool.
    Tool(ToolError),
    /// A holder that is none.
    Holder(HolderFault),
    /// A tool that is not in its holder as it says.
    Seat(SeatFault),
    /// A tool states `seated` and names no holder the project declares.
    Seated,
    /// A direction has no length.
    Direction(&'static str),
    /// A frame's normal or direction has no length, or the direction is
    /// not square to the normal.
    Frame,
    /// A setup's `x` or `z` has no length, or the two are not square to
    /// each other.
    Turned,
    /// A loop does not bound a flat region.
    Region(RegionError),
    /// A curve cannot be left out of a region as an island.
    Island { name: String, why: Islanded },
    /// A loop and two heights do not make walls.
    Extrude(ExtrudeError),
    /// Two loops do not make ruled walls.
    Ruled(RuledError),
    /// A curve cannot bound the space on the tool's side of walls.
    Bound { name: String, why: Bounded },
    /// `within` is given on walls whose `side` is `inside`.
    WithinInside,
    /// `less` is given on walls whose `side` is `outside` and that state
    /// no `within`.
    LessUnbounded,
    /// `less` is given on walls that state a `point`.
    PointedLess,
    /// `foot_round` is given on walls that state a `point`.
    PointedFoot,
    /// Walls state a round at their foot, and another surface that stands
    /// on the plane of their low end does not keep it. Holds the names of
    /// the two.
    Foot {
        walls: String,
        surface: String,
        why: FootError,
    },
    /// A run is pointed at a surface of a kind it does not cut.
    WrongKind(WrongKind),
    /// A surface states both of two things it may state one of. Holds
    /// the two fields.
    NotBoth {
        one: &'static str,
        other: &'static str,
    },
    /// A run that breaks an edge is pointed at walls that state no
    /// chamfer and no round. Holds the walls' name.
    NoBreak(String),
    /// A run states a chord tolerance and its path holds no arc: its
    /// tool is inside an outline with straight sides that never turns
    /// inward, with no island in it, and comes down no helix.
    NoCorner,
    /// A run states a field that belongs to another way of coming down
    /// than the one it states. Holds the field and the run's entry.
    NotWith {
        field: &'static str,
        entry: &'static str,
    },
    /// A `Drill` run names a tool that is no drill. Holds the tool's name
    /// and its kind word.
    NotDrill { tool: String, kind: &'static str },
    /// A run down holes names a tool of a kind it is not cut with.
    /// Holds the run's kind word, the kinds of tool it is cut with as a
    /// sentence says them, and the tool's name and kind.
    NotTool {
        run: &'static str,
        takes: &'static str,
        tool: String,
        kind: Kind,
    },
    /// A `Spot` run states how deep it is in two ways.
    SpotTwice {
        one: &'static str,
        other: &'static str,
    },
    /// A `Drill` run names a curve that is not a `Circle`.
    NotCircle(String),
    /// `point` is given on walls that are not a `Circle`'s with the tool
    /// inside them.
    Pointed,
    /// The stock's numbers do not describe a blank.
    Stock(StockError),
    /// A fixture's numbers describe no solid: one of its sizes is
    /// nothing or less. Holds its name.
    NoSolid(String),
    /// A machine's file reads, and what it says is not a machine a
    /// program can be written for.
    Machine(MachineError),
}

/// Why a curve cannot be left out of a region as an island.
#[derive(Debug, Clone, PartialEq)]
pub enum Islanded {
    /// It is drawn in another frame than the region's loop.
    OtherFrame,
    /// It lies outside the region's loop.
    Outside,
    /// It crosses or touches the region's loop.
    Crosses,
    /// It crosses, touches, holds or lies within this other island of
    /// the same region.
    Meets(String),
    /// It bounds no area of its own.
    Loop(RegionError),
}

/// Why a curve cannot bound the space on the tool's side of walls: stand
/// in it and be left out of it, or be the loop the walls stand inside.
#[derive(Debug, Clone, PartialEq)]
pub enum Bounded {
    /// It is drawn in another frame than the walls' loop.
    OtherFrame,
    /// It crosses or touches the walls' loop, or is that loop.
    Crosses,
    /// It is left out of the space on the tool's side of walls and is
    /// not on that side of them: outside a loop the tool is inside, or
    /// inside or round a loop the tool is outside.
    Apart,
    /// It is the loop the walls should stand inside, and their loop is
    /// not inside it.
    Holds,
    /// It is left out of the space and is not wholly inside this loop,
    /// which the walls stand inside.
    Leaves(String),
    /// It crosses, touches, holds or lies within this other loop left
    /// out of the same space.
    Meets(String),
    /// It bounds no area of its own.
    Loop(BoundError),
}

impl Fault {
    /// The field of its statement the fault is about, where the fault
    /// says which. A field that is missing is one: it is the field to
    /// give. A fault about something the statement names says the name,
    /// as [`Fault::named`] gives it, and a field only where one field of
    /// its kind of statement names such things.
    pub fn field(&self) -> Option<&str> {
        let field: &str = match self {
            Fault::Missing(name) | Fault::Value(name) | Fault::Direction(name) => name,
            Fault::Field(name) | Fault::Misspelt { name, .. } => name,
            Fault::NotWith { field, .. } => field,
            Fault::NotBoth { other, .. } | Fault::SpotTwice { other, .. } => other,
            Fault::NoCorner => "chord",
            Fault::WithinInside => "within",
            Fault::LessUnbounded | Fault::PointedLess | Fault::Island { .. } => "less",
            Fault::Pointed => "point",
            Fault::PointedFoot => "foot_round",
            Fault::NotDrill { .. } | Fault::NotTool { .. } => "tool",
            Fault::NotCircle(_) => "holes",
            Fault::NoBreak(_) => "walls",
            Fault::WrongKind(wrong) => {
                let run = TAKES
                    .iter()
                    .find(|takes| takes.line == Line::Run && takes.kind == Some(wrong.run))?;
                run.target()?.0
            }
            Fault::Tool(e) => {
                let field = tool_field(e)?;
                let takes = TAKES.iter().filter(|takes| takes.line == Line::Tool);
                takes
                    .flat_map(|takes| takes.needs.iter().chain(takes.may))
                    .copied()
                    .find(|said| *said == field)?
            }
            _ => return None,
        };
        Some(field)
    }

    /// The name of something declared that the fault is about, which a
    /// field of its statement holds; or the word that is given twice,
    /// which is a field's, a name a field holds, or the first word of a
    /// line a project has one of.
    pub fn named(&self) -> Option<&str> {
        let name: &str = match self {
            Fault::NoSuch { name, .. }
            | Fault::NotCircle(name)
            | Fault::NoBreak(name)
            | Fault::NotDrill { tool: name, .. }
            | Fault::NotTool { tool: name, .. }
            | Fault::Island { name, .. }
            | Fault::Bound { name, .. }
            | Fault::Twice(name) => name,
            Fault::WrongKind(wrong) => &wrong.surface,
            _ => return None,
        };
        Some(name)
    }
}

/// The field of a tool a fault of its numbers is about, as the tool names
/// it, where it names one.
fn tool_field(e: &ToolError) -> Option<&'static str> {
    match *e {
        ToolError::NotFinite { field }
        | ToolError::NotPositive { field, .. }
        | ToolError::Negative { field, .. }
        | ToolError::Needs { field, .. }
        | ToolError::Conflicts { field, .. }
        | ToolError::ErrorSwallowsNominal { field, .. }
        | ToolError::TrailOutOfRange { field, .. }
        | ToolError::BodyNarrowerThanForm { field, .. } => Some(field),
        _ => None,
    }
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.fault)
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Bracket => write!(
                f,
                "a bracket must open once, close once and end its statement"
            ),
            Fault::Open { by: Some(line) } => write!(
                f,
                "the bracket that opens here is not closed before line {line} opens another"
            ),
            Fault::Open { by: None } => write!(f, "the bracket that opens here is never closed"),
            Fault::Kind { what, name, kinds } => {
                write!(f, "there is no {what} `{name}`: the kinds are {kinds}")
            }
            Fault::Misspelt { name, meant } => {
                write!(f, "there is no `{name}` here: is it `{meant}`?")
            }
            Fault::Line(word) => write!(f, "no line of a project begins with `{word}`"),
            Fault::Written(way) => write!(f, "this is written `{way}`"),
            Fault::NotRead(word) => write!(f, "`{word}` is not read yet"),
            Fault::Twice(name) => write!(f, "`{name}` is given twice"),
            Fault::Newer { version, newest } => write!(
                f,
                "this is written as version {version}, and this build reads no later than version {newest}"
            ),
            Fault::Missing(name) => write!(f, "`{name}` is not given"),
            Fault::Value(name) => write!(f, "the value of `{name}` is not what it holds"),
            Fault::Field(name) => write!(f, "there is no `{name}` here"),
            Fault::Row(row) => write!(f, "`{row}` is not a row of numbers that belongs here"),
            Fault::ArcFrom(row) => write!(
                f,
                "`{row}` says an arc, and the row above it is no corner for the arc to leave"
            ),
            Fault::ArcEnds { above, below, within } => write!(
                f,
                "the arc's centre is {above} from the corner above it and {below} from the corner it goes to, and the two must be within {within} of each other and more than nothing"
            ),
            Fault::Named(name) => write!(f, "the name `{name}` is already taken"),
            Fault::NoSuch { what, name } => {
                write!(f, "no {what} named `{name}` is declared")
            }
            Fault::Lacks(word) => write!(f, "the project has no `{word}` line"),
            Fault::ToolName(name) => {
                write!(f, "a tool is named `T` and its number, not `{name}`")
            }
            Fault::Tool(e) => write!(f, "{e}"),
            Fault::Holder(e) => write!(f, "{e}"),
            Fault::Seat(e) => write!(f, "{e}"),
            Fault::Seated => write!(
                f,
                "`seated` is how far a tool's shank is in a holder the project declares, and the tool names none: `holder=` and the holder's name"
            ),
            Fault::Direction(name) => write!(f, "`{name}` is a direction and has no length"),
            Fault::Frame => write!(
                f,
                "a frame needs a normal and a direction square to it, both with length"
            ),
            Fault::Turned => write!(
                f,
                "a setup that is turned needs `x` and `z` square to each other, both with length"
            ),
            Fault::Region(e) => write!(f, "{e}"),
            Fault::Island { name, why } => match why {
                Islanded::OtherFrame => write!(
                    f,
                    "`{name}` is left out of a loop drawn in another frame"
                ),
                Islanded::Outside => write!(
                    f,
                    "`{name}` is left out of a loop it lies outside"
                ),
                Islanded::Crosses => write!(
                    f,
                    "`{name}` crosses or touches the loop it is left out of"
                ),
                Islanded::Meets(other) => write!(
                    f,
                    "`{name}` touches or overlaps `{other}`, and both are left out of one region"
                ),
                Islanded::Loop(e) => write!(f, "`{name}` is left out of a region: {e}"),
            },
            Fault::Extrude(e) => write!(f, "{e}"),
            Fault::Ruled(e) => write!(f, "{e}"),
            Fault::Bound { name, why } => match why {
                Bounded::OtherFrame => write!(
                    f,
                    "`{name}` bounds walls whose loop is drawn in another frame"
                ),
                Bounded::Crosses => write!(
                    f,
                    "`{name}` crosses or touches the loop of the walls it bounds"
                ),
                Bounded::Apart => write!(
                    f,
                    "`{name}` is left out of the space beside walls, and is not on the side of them the tool is on"
                ),
                Bounded::Holds => write!(
                    f,
                    "the walls stand within `{name}`, and their loop is not inside it"
                ),
                Bounded::Leaves(within) => write!(
                    f,
                    "`{name}` is not wholly inside `{within}`, which the walls stand within"
                ),
                Bounded::Meets(other) => write!(
                    f,
                    "`{name}` touches or overlaps `{other}`, and both are left out of the space beside the same walls"
                ),
                Bounded::Loop(e) => write!(f, "`{name}` bounds walls: {e}"),
            },
            Fault::WithinInside => write!(
                f,
                "`within` is the loop walls stand inside, and goes with walls whose `side` is `outside`"
            ),
            Fault::LessUnbounded => write!(
                f,
                "`less` is given on walls whose `side` is `outside` without `within`: what stands outside them is left out of the space a loop they stand inside bounds"
            ),
            Fault::PointedLess => write!(
                f,
                "`less` is given on walls that state a `point`, and nothing stands in a drilled hole"
            ),
            Fault::PointedFoot => write!(
                f,
                "`foot_round` is given on walls that state a `point`, which says what is at the foot of a drilled hole"
            ),
            Fault::Foot {
                walls,
                surface,
                why,
            } => write!(
                f,
                "`{walls}` has a round at its foot, and `{surface}` stands on the same plane there: {why}"
            ),
            Fault::WrongKind(e) => write!(f, "{e}"),
            Fault::NotBoth { one, other } => write!(
                f,
                "`{one}` and `{other}` are both given, and an edge is broken one way"
            ),
            Fault::NoBreak(name) => write!(
                f,
                "an `Edge` run breaks an edge, and `{name}` states no `chamfer` and no `round`"
            ),
            Fault::NoCorner => write!(
                f,
                "`chord` is given, and nothing in the path is an arc: the tool is inside an outline with straight sides that never turns inward, and comes down no helix"
            ),
            Fault::NotWith { field, entry } => write!(
                f,
                "`{field}` is given, and a tool that comes down by `{entry}` has none"
            ),
            Fault::NotTool {
                run,
                takes,
                tool,
                kind,
            } => write!(
                f,
                "{} `{run}` run is cut with {takes}, and `{tool}` is `{}`",
                article(run),
                kind.name()
            ),
            Fault::SpotTwice { one, other } => write!(
                f,
                "`{one}` and `{other}` are both given, and a spot states how deep it is once: its `depth`, or in its place `mouth` or `chamfer`"
            ),
            Fault::NotDrill { tool, kind } => write!(
                f,
                "a `Drill` run is cut with a `Drill`, and `{tool}` is `{kind}`"
            ),
            Fault::NotCircle(name) => write!(
                f,
                "a `Drill` run drills curves that are `Circle`, and `{name}` is not one"
            ),
            Fault::Pointed => write!(
                f,
                "`point` is the cone a drill leaves under a hole: it goes with walls whose loop is a `Circle` and whose `side` is `inside`"
            ),
            Fault::Stock(e) => write!(f, "{e}"),
            Fault::NoSolid(name) => write!(f, "fixture `{name}` has no volume"),
            Fault::Machine(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ProjectError {}

/// Why a project's paths could not be planned.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanError {
    /// The line of the run that failed, from one, or of the fixture.
    /// Nothing for the stock.
    pub line: usize,
    pub why: Why,
}

/// What stopped a plan.
#[derive(Debug, Clone, PartialEq)]
pub enum Why {
    /// The stock could not be made, or a path could not be cut through
    /// it.
    Stock(StockError),
    /// The run's path could not be planned.
    Plan(OpsError),
    /// The run is pointed at a surface of a kind it does not cut.
    WrongKind(WrongKind),
    /// A hole is not as wide as the drill it is to be drilled with. Holds
    /// the curve's name and its diameter, the tool's name and its
    /// diameter, and how far apart the two may be, all in millimetres.
    Diameter {
        hole: String,
        dia: f64,
        tool: String,
        drill: f64,
        within: f64,
    },
    /// A hole is not as wide as the hole the tool that goes into it
    /// states: a tap's `hole_dia`, or a reamer's or a boring bar's own
    /// diameter. Holds the curve's name and its diameter, the tool's
    /// name and the diameter it needs, and how far apart the two may
    /// be, all in millimetres.
    Fits {
        hole: String,
        dia: f64,
        tool: String,
        needs: f64,
        within: f64,
    },
    /// A hole states a thread that the tap of a `Tap` run pointed at it
    /// does not cut.
    Thread(Box<ThreadDiffers>),
    /// A hole is not opened where a tool that does not cut at its end
    /// goes down it. Holds the curve's name and how much stands on its
    /// axis above where the tool's end goes, in millimetres.
    NotOpened { hole: String, stands: f64 },
    /// A hole of a `Drill` run is drawn in a frame whose normal is not
    /// the normal of the frame the run's first hole is drawn in. Holds
    /// the hole's name and the first's.
    Normals { hole: String, first: String },
    /// The tool does not fit between the run's walls and a curve that
    /// bounds the space on the tool's side of them. Holds the curve's
    /// name, where along the pass the tool comes nearest the curve, at
    /// the walls' high end, no less than how wide the gap between the
    /// two is there and how wide the tool needs it, in millimetres.
    Gap {
        bound: String,
        at: P3,
        gap: f64,
        needs: f64,
    },
    /// The run is in a setup that does not reach what it is pointed at:
    /// the machine cannot hold the tool, in that setup, along the axis
    /// the run stands it along, so the run's path cannot be written.
    /// Holds the setup's name and the names of what the run is pointed
    /// at. Planning knows no machine and never says this:
    /// [`Project::reached`] does.
    NotReached { setup: String, target: String },
    /// A fixture stands where the finished part is. Holds its name, how
    /// far inside both the deepest place found is, in millimetres, and
    /// that place.
    FixtureInPart { fixture: String, depth: f64, at: P3 },
    /// A fixture of the setup the first run is cut in stands where the
    /// blank is. Holds its name, its setup's, how far inside the blank
    /// its deepest point is, in millimetres, and that point.
    FixtureInBlank {
        fixture: String,
        setup: String,
        depth: f64,
        at: P3,
    },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.why)
    }
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::Stock(e) => write!(f, "{e}"),
            Why::Plan(e) => write!(f, "{e}"),
            Why::WrongKind(e) => write!(f, "{e}"),
            Why::Diameter {
                hole,
                dia,
                tool,
                drill,
                within,
            } => write!(
                f,
                "`{hole}` is {} mm across and `{tool}` is {} mm: a drill makes a hole of its own diameter, to within {} mm",
                propose::written(*dia),
                propose::written(*drill),
                propose::written(*within)
            ),
            Why::Fits {
                hole,
                dia,
                tool,
                needs,
                within,
            } => write!(
                f,
                "`{hole}` is {dia} mm across and `{tool}` goes into a hole of {needs} mm, to within {within} mm"
            ),
            Why::Thread(differs) => write!(
                f,
                "`{}` states a thread {} mm across with a pitch of {} mm, and `{}` cuts one {} mm across with a pitch of {} mm: a tap cuts the thread its hole states, to within {} mm",
                differs.hole,
                propose::written(differs.thread.dia),
                propose::written(differs.thread.pitch),
                differs.tool,
                propose::written(differs.tap.dia),
                propose::written(differs.tap.pitch),
                propose::written(differs.within)
            ),
            Why::NotOpened { hole, stands } => write!(
                f,
                "`{hole}` is not opened: {stands:.3} mm stands on its axis above where the tool's end goes, and the tool does not cut there",
                stands = Said(*stands)
            ),
            Why::Normals { hole, first } => write!(
                f,
                "`{hole}` is drawn in a frame whose normal is not that of `{first}`'s frame, and one run drills along one direction"
            ),
            Why::Gap {
                bound,
                at,
                gap,
                needs,
            } => write!(
                f,
                "the gap between the walls and `{bound}` is {gap:.3} mm at ({:.3}, {:.3}, {:.3}), and the tool needs {needs:.3} mm",
                Said(at.x), Said(at.y), Said(at.z), gap = Said(*gap), needs = Said(*needs)
            ),
            Why::NotReached { setup, target } => write!(
                f,
                "setup `{setup}` does not reach `{target}`: the machine cannot hold the tool along its axis there"
            ),
            Why::FixtureInPart { fixture, depth, at } => write!(
                f,
                "fixture `{fixture}` is {depth:.3} mm inside the finished part at ({:.3}, {:.3}, {:.3}): what holds the part stands outside it",
                Said(at.x), Said(at.y), Said(at.z), depth = Said(*depth)
            ),
            Why::FixtureInBlank {
                fixture,
                setup,
                depth,
                at,
            } => write!(
                f,
                "fixture `{fixture}` is {depth:.3} mm inside the blank at ({:.3}, {:.3}, {:.3}), and setup `{setup}` begins with the blank: what holds the part stands outside it",
                Said(at.x), Said(at.y), Said(at.z), depth = Said(*depth)
            ),
        }
    }
}

impl std::error::Error for PlanError {}

/// Why a project's paths were not written as a program.
#[derive(Debug, Clone, PartialEq)]
pub enum ProgramError {
    /// There is not one path for each run.
    Paths {
        runs: usize,
        paths: usize,
    },
    /// The setup of the run on this line is at a work offset the machine
    /// does not list.
    Offset {
        line: usize,
        word: String,
    },
    /// The run on this line is in another setup than the run before it,
    /// and the machine states no lines that stop a program for the part
    /// to be moved.
    SetupChange {
        line: usize,
        setup: String,
    },
    /// The run on this line is in a setup that runs before it already
    /// left for another. A setup's runs are one program, so they follow
    /// one another.
    Returns {
        line: usize,
        setup: String,
    },
    Emit(EmitError),
}

/// The program of one setup: the G-code for the runs cut while the part
/// is held that way, from the machine's first lines to its last.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// Which of the project's setups.
    pub setup: usize,
    /// Which of the project's runs it cuts, in their order.
    pub runs: Range<usize>,
    pub text: String,
    /// The lines of it each of its runs wrote, one for each in `runs`.
    pub lines: Vec<Lines>,
    /// What it is warned of that rests on where the setup is on the
    /// machine: none of it stops the program.
    pub warnings: Vec<Warning>,
    /// Whether it says what it was written from. A program of a machine
    /// that states no way to write a comment cannot, and says nothing of
    /// itself.
    pub versions: bool,
    /// How long each of its runs takes, one for each in `runs`, from
    /// the moves the program is written with.
    pub times: Vec<PathTime>,
    /// How long each step of each of its runs takes, one for each in
    /// `runs`, with the turns of the part that a run's time counts and
    /// that are no step of it: what `times` holds the sums of.
    pub step_times: Vec<StepTimes>,
    /// Where each step of each of its runs takes each of the machine's
    /// joints, as the program writes it, one for each in `runs`.
    pub joints: Vec<StepJoints>,
    /// The turn of the part written before each of its runs, one for
    /// each in `runs`, as the tool is seen from the part while it is
    /// made, in the setup's frame.
    pub orbits: Vec<Orbit>,
    /// The turn that ends it, after its last run.
    pub orbit_ends: Orbit,
    /// The moves of the tool to each of its runs' first pose and from
    /// its last, one for each in `runs`, as the tool is seen from the
    /// part, in the setup's frame.
    pub repositions: Vec<Repositions>,
    /// Where each of its runs takes each of the machine's joints, one
    /// list for each in `runs`, each in the joints' order.
    pub reached: Vec<Vec<Reached>>,
    /// What the lines of each of its runs leave out that the lines
    /// before them said, one for each in `runs`.
    pub left_out: Vec<LeftOut>,
    /// The words each of its runs turns wear compensation on with, as
    /// the program holds them, one list for each in `runs`: none for a
    /// run cut without it.
    pub worn: Vec<Vec<String>>,
}

impl Program {
    /// How long the whole program takes: the sum of its runs' times.
    pub fn time(&self) -> Time {
        Time::of(&self.times)
    }
}

/// The program of the whole part: the G-code for every run of a
/// project, which stops between two setups for the part to be moved.
#[derive(Debug, Clone, PartialEq)]
pub struct WholeProgram {
    pub text: String,
    /// The lines of it each run wrote, one for each run in their order.
    pub lines: Vec<Lines>,
    /// How long each run takes, one for each run in their order, from
    /// the moves the program is written with.
    pub times: Vec<PathTime>,
    /// How long each step of each run takes, one for each run in their
    /// order: what `times` holds the sums of.
    pub step_times: Vec<StepTimes>,
    /// Where each step of each run takes each of the machine's joints,
    /// as the program writes it, one for each run in their order.
    pub joints: Vec<StepJoints>,
}

impl WholeProgram {
    /// How long the whole program takes: the sum of its runs' times.
    /// How long the part takes to be moved between setups is not in it.
    pub fn time(&self) -> Time {
        Time::of(&self.times)
    }
}

impl fmt::Display for ProgramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProgramError::Paths { runs, paths } => {
                write!(f, "there are {paths} paths for {runs} runs")
            }
            ProgramError::Offset { line, word } => {
                write!(f, "line {line}: the machine lists no work offset `{word}`")
            }
            ProgramError::SetupChange { line, setup } => write!(
                f,
                "line {line}: the part is moved to setup `{setup}` here, and the machine has no `setup_change` line to stop for it"
            ),
            ProgramError::Returns { line, setup } => write!(
                f,
                "line {line}: the part is held in setup `{setup}` again here, after another setup; each setup is one program, so its runs must follow one another"
            ),
            ProgramError::Emit(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ProgramError {}

/// A run's path, where the tool waits in it, and where the machine
/// shifts it by what a wear register holds.
pub(crate) type Made = (Path, Vec<Dwell>, Vec<Wear>);

impl Project {
    /// Reads a project's text.
    pub fn read(text: &str) -> Result<Project, ProjectError> {
        read::project(text)
    }

    /// The same project, read from the file of this name. Only the name
    /// is kept, and not the folders before it: they differ from one
    /// computer to the next, and a program says the name.
    pub fn from_file(mut self, name: &str) -> Project {
        self.file = Some(header::file_name(name).to_string());
        self
    }

    /// The same project, to be planned for this machine: with the rate
    /// and the acceleration no straight move of the machine without
    /// cutting is slower than, where its file states them. The runs of a
    /// setup that says `skip=stretches` are then planned with them, and
    /// with nothing else of the machine; every other run's path is what
    /// it is with no machine known.
    pub fn planned_for(mut self, machine: &Machine) -> Project {
        self.rapid = Project::rapid_of(machine);
        self
    }

    /// What [`Project::planned_for`] takes from a machine.
    pub fn rapid_of(machine: &Machine) -> Option<Rapid> {
        machine.slowest_slide().map(|slowest| Rapid {
            rate: slowest.rate,
            acceleration: slowest.acceleration,
        })
    }

    /// Whether a path of the project would be another were it planned
    /// for this machine, or for none, in the place of the one it is
    /// planned for: a setup of it leaves out stretches of a pass, and
    /// the rates it is planned with are not that machine's.
    pub fn rates_differ(&self, machine: Option<&Machine>) -> bool {
        let trims = self.setups.iter().any(|setup| setup.trims_air);
        trims && self.rapid != machine.and_then(Project::rapid_of)
    }

    /// Whether the paths of a setup are planned with the machine's
    /// rates: it leaves out stretches of a pass that meet no material,
    /// and the project is planned for a machine that states its rates.
    pub fn planned_at_rates(&self, setup: usize) -> bool {
        self.rapid.is_some() && self.setups[setup].trims_air
    }

    /// Writes these runs, as the machine is told them, as one program
    /// that says of itself what [`Project::said`] gives for them.
    fn emit(
        &self,
        machine: &Machine,
        runs: Range<usize>,
        told: &[bedev_machine::Run],
    ) -> Result<Emitted, EmitError> {
        let said = self.said(machine, runs);
        let says = Says {
            first: &said.first,
            paths: &said.runs,
        };
        emit_said_in(machine, told, self.units, &says)
    }

    /// Which of the statements declares the `index`th thing of a kind:
    /// for [`Line::Run`], the statement of that run.
    pub fn statement(&self, line: Line, index: usize) -> Option<usize> {
        self.statements
            .iter()
            .position(|s| s.line == line && s.index == index)
    }

    /// The stock before any path.
    pub fn stock(&self) -> Result<Stock, StockError> {
        Stock::new(self.stock.clone(), None)
    }

    /// Plans every run's path, in order, one for each run. Each is
    /// planned against the stock the runs before it left.
    pub fn plan(&self) -> Result<Vec<Planned>, PlanError> {
        self.plan_from(Vec::new())
    }

    /// Plans the runs that come after the ones already planned. It knows
    /// of the machine only what [`Project::planned_for`] took from it,
    /// so a run in a setup that does not reach what it is
    /// pointed at is planned and cut from the stock like any other:
    /// [`Project::reached`] refuses such a project, and is asked first
    /// wherever the machine is known. `kept`
    /// is what [`Project::plan`] gave for the first runs of a project
    /// whose stock and first runs are still what they were; the runs
    /// after them are planned from the stock the last of them left.
    pub fn plan_from(&self, mut kept: Vec<Planned>) -> Result<Vec<Planned>, PlanError> {
        let fail = |line: usize, why: Why| PlanError { line, why };
        self.fixtures_stand_clear()?;
        kept.truncate(self.runs.len());
        let mut stock = match kept.last() {
            Some(last) => last.after.clone(),
            None => self.stock().map_err(|e| fail(0, Why::Stock(e)))?,
        };
        let mut planned = kept;
        let part = Nearby::new(self);
        for run in &self.runs[planned.len()..] {
            let named = &self.tools[run.tool];
            let (path, dwells, wear) = self
                .made(run, named, Some((&stock, &part)))
                .map_err(|why| fail(run.line, why))?
                .expect("a run planned through stock has a path");
            stock = stock
                .cut(&Silhouette::of(&named.tool), &path)
                .map_err(|e| fail(run.line, Why::Stock(e)))?;
            planned.push(Planned {
                path,
                dwells,
                wear,
                after: stock.clone(),
            });
        }
        Ok(planned)
    }

    /// One run's path and what is said beside it, cut with a tool
    /// through the stock the runs before it left, with the finished part
    /// beside it. With no stock, nothing is planned and no path is
    /// given: the run is asked only what its path's generator refuses
    /// before it looks at the stock.
    ///
    /// A spindle speed that is not positive is refused first, of a run of
    /// any kind: no program can be written for a run that has one.
    pub(crate) fn made(
        &self,
        run: &Run,
        named: &NamedTool,
        through: Option<(&Stock, &Nearby)>,
    ) -> Result<Option<Made>, Why> {
        if !(run.spindle.is_finite() && run.spindle > 0.0) {
            return Err(Why::Plan(OpsError::Speed));
        }
        let setup = SetupId(run.setup as u32);
        let skips = self.setups[run.setup].skips_air;
        let trims = self.setups[run.setup].trims_air;
        let approach = self.setups[run.setup].approach;
        let (tool, id) = (&named.tool, named.id);
        let several = |stepover, leave_wall| Cutting {
            stepover,
            feed: run.how.feed,
            plunge: run.how.plunge,
            lift: run.how.lift,
            stepdown: run.how.stepdown,
            leave: run.how.leave,
            leave_wall,
        };
        // Where a tool waits is said only by the paths down a hole, and
        // where it is shifted only by a pass round walls.
        let unshifted = |made: Option<(Path, Vec<Dwell>)>| {
            made.map(|(path, dwells)| (path, dwells, Vec::new()))
        };
        let mut worn: Vec<Wear> = Vec::new();
        let made = match run.cut {
            Cut::Spot { to, dwell, .. } => {
                let holes = self.holes(&run.cut).map_err(Why::WrongKind)?;
                let how = Spotting {
                    to,
                    dwell,
                    feed: run.how.feed,
                    lift: run.how.lift,
                };
                return match through {
                    Some((stock, _)) => spot(&holes, tool, stock, &how, setup, id).map(Some),
                    None => spot_sound(&holes, tool, &how).map(|()| None),
                }
                .map(unshifted)
                .map_err(|e| self.unmade(run, named, e));
            }
            Cut::Tap { depth, .. } => {
                let holes = self.holes(&run.cut).map_err(Why::WrongKind)?;
                self.taps_its_threads(run, named)?;
                let how = Tapping {
                    depth,
                    speed: run.spindle,
                    lift: run.how.lift,
                };
                match through {
                    Some((stock, _)) => tap(&holes, tool, stock, &how, setup, id).map(Some),
                    None => tap_sound(&holes, tool, &how).map(|()| None),
                }
            }
            Cut::Ream {
                depth, out, dwell, ..
            }
            | Cut::Bore {
                depth, out, dwell, ..
            } => {
                let holes = self.holes(&run.cut).map_err(Why::WrongKind)?;
                let with = match run.cut {
                    Cut::Ream { .. } => Kind::Reamer,
                    _ => Kind::BoringBar,
                };
                let how = Boring {
                    depth,
                    feed: run.how.feed,
                    out,
                    dwell,
                    lift: run.how.lift,
                };
                return match through {
                    Some((stock, _)) => bore(&holes, tool, with, stock, &how, setup, id).map(Some),
                    None => bore_sound(&holes, tool, with, &how).map(|()| None),
                }
                .map(unshifted)
                .map_err(|e| self.unmade(run, named, e));
            }
            Cut::Drill { depth, peck, .. } => {
                let holes = self.holes(&run.cut).map_err(Why::WrongKind)?;
                let how = Drilling {
                    depth,
                    peck,
                    feed: run.how.feed,
                    lift: run.how.lift,
                };
                match through {
                    Some((stock, _)) => drill(&holes, tool, stock, &how, setup, id).map(Some),
                    None => drill_sound(&holes, tool, &how).map(|()| None),
                }
            }
            Cut::Face { stepover, .. } => {
                let flat = self.region(&run.cut).map_err(Why::WrongKind)?;
                let how = several(stepover, None);
                match through {
                    Some((stock, _)) if trims => face_trimmed(
                        flat, tool, stock, &how, setup, id, TOLERANCE, self.rapid, approach,
                    )
                    .map(Some),
                    Some((stock, _)) if skips => {
                        face_less_air(flat, tool, stock, &how, setup, id, TOLERANCE).map(Some)
                    }
                    Some((stock, _)) => face(flat, tool, stock, &how, setup, id).map(Some),
                    None => face_sound(flat, tool, &how).map(|()| None),
                }
            }
            Cut::Pocket {
                stepover,
                direction,
                chord,
                entry,
                leave_wall,
                ..
            } => {
                let flat = self.region(&run.cut).map_err(Why::WrongKind)?;
                let how = several(stepover, leave_wall);
                match through {
                    Some((stock, _)) if trims => pocket_trimmed(
                        flat, tool, stock, &how, direction, chord, entry, setup, id, TOLERANCE,
                        self.rapid, approach,
                    )
                    .map(Some),
                    Some((stock, _)) if skips => pocket_less_air(
                        flat, tool, stock, &how, direction, chord, entry, setup, id, TOLERANCE,
                    )
                    .map(Some),
                    Some((stock, _)) => {
                        pocket_entered(flat, tool, stock, &how, direction, chord, entry, setup, id)
                            .map(Some)
                    }
                    None => pocket_sound(tool, &how, chord, entry).map(|()| None),
                }
            }
            Cut::Side {
                direction,
                chord,
                lead,
                stepover,
                width,
                spring,
                entry,
                leave_floor,
                wear,
                ..
            } if self.aimed(&run.cut).is_ok_and(|s| s.ruled().is_some()) => {
                let walls = self.ruled(&run.cut).map_err(Why::WrongKind)?;
                let stated = [
                    ("a stepover", stepover.is_some()),
                    ("a width", width.is_some()),
                    ("a spring pass", spring.is_some()),
                    ("an entry", entry.is_some()),
                    ("stock to leave on the floor", leave_floor.is_some()),
                    ("wear compensation", wear),
                ];
                no_place(&stated, "a pass along ruled walls")?;
                match through {
                    Some((stock, _)) => side_ruled(
                        walls, tool, stock, &run.how, chord, lead, direction, setup, id,
                    )
                    .map(Some),
                    None => side_ruled_sound(tool, &run.how, chord, lead).map(|()| None),
                }
            }
            Cut::Side {
                direction,
                chord,
                lead,
                stepover,
                width,
                spring,
                entry,
                leave_floor,
                wear,
                ..
            } if tool.kind == Kind::TSlotCutter => {
                let walls = self.walls(&run.cut).map_err(Why::WrongKind)?;
                let stated = [
                    ("a width", width.is_some()),
                    ("a spring pass", spring.is_some()),
                    ("an entry", entry.is_some()),
                    ("stock to leave on the floor", leave_floor.is_some()),
                    ("wear compensation", wear),
                ];
                no_place(&stated, "a pass with a cutter on a neck")?;
                match through {
                    Some((stock, _)) => side_under(
                        walls,
                        tool,
                        stock,
                        &|p| self.finished(p),
                        &run.how,
                        stepover,
                        chord,
                        lead,
                        direction,
                        setup,
                        id,
                    )
                    .map(Some),
                    None => side_under_sound(walls, tool, &run.how, stepover, chord, lead)
                        .map(|()| None),
                }
            }
            Cut::Side {
                direction,
                chord,
                lead,
                stepover,
                width,
                spring,
                entry,
                leave_floor,
                wear,
                ..
            } => {
                let walls = self.walls(&run.cut).map_err(Why::WrongKind)?;
                let more = Siding {
                    stepover,
                    width,
                    spring,
                    entry: entry.unwrap_or(Entry::Plunge),
                    leave_floor,
                };
                match through {
                    Some((stock, _)) if wear && skips => side_worn_less_air(
                        walls, tool, stock, &run.how, &more, chord, lead, direction, setup, id,
                        TOLERANCE,
                    )
                    .map(|(path, said)| {
                        worn = said;
                        Some(path)
                    }),
                    Some((stock, _)) if wear => side_worn(
                        walls, tool, stock, &run.how, &more, chord, lead, direction, setup, id,
                    )
                    .map(|(path, said)| {
                        worn = said;
                        Some(path)
                    }),
                    Some((stock, _)) if trims => side_trimmed(
                        walls, tool, stock, &run.how, &more, chord, lead, direction, setup, id,
                        TOLERANCE, self.rapid, approach,
                    )
                    .map(Some),
                    Some((stock, _)) if skips => side_less_air(
                        walls, tool, stock, &run.how, &more, chord, lead, direction, setup, id,
                        TOLERANCE,
                    )
                    .map(Some),
                    Some((stock, _)) => side_passes(
                        walls, tool, stock, &run.how, &more, chord, lead, direction, setup, id,
                    )
                    .map(Some),
                    None if wear => {
                        side_worn_sound(walls, tool, &run.how, &more, chord, lead).map(|()| None)
                    }
                    None => side_sound(walls, tool, &run.how, &more, chord, lead).map(|()| None),
                }
            }
            Cut::Edge {
                direction,
                chord,
                lead,
                ..
            } => {
                let walls = self.walls(&run.cut).map_err(Why::WrongKind)?;
                let how = Feeds {
                    feed: run.how.feed,
                    plunge: run.how.plunge,
                    lift: run.how.lift,
                };
                match through {
                    Some((stock, part)) => edge(
                        walls,
                        tool,
                        stock,
                        &|p| part.finished(p),
                        &how,
                        chord,
                        lead,
                        direction,
                        setup,
                        id,
                    )
                    .map(Some),
                    None => edge_sound(walls, tool, &how, lead).map(|()| None),
                }
            }
        };
        // Once a path's steps are settled, its ways down and its lifts
        // are made as the setup says.
        let comes_down = matches!(
            run.cut,
            Cut::Face { .. } | Cut::Pocket { .. } | Cut::Side { .. } | Cut::Edge { .. }
        );
        let made = match (made, through, approach) {
            (Ok(Some(path)), Some((stock, _)), Some(how)) if comes_down => {
                approached(stock, tool, path, &worn, &how, TOLERANCE).map(|(path, said)| {
                    worn = said;
                    Some(path)
                })
            }
            (made, _, _) => made,
        };
        made.map(|path| path.map(|path| (path, Vec::new(), worn)))
            .map_err(|e| self.unmade(run, named, e))
    }

    /// Why a run's path was not planned, with what the path's generator
    /// knows by number said by name.
    fn unmade(&self, run: &Run, named: &NamedTool, e: OpsError) -> Why {
        // A hole a drill refuses is named, and so is the drill.
        let curve = |hole: usize| self.curves[run.cut.holes()[hole]].name.clone();
        match e {
            OpsError::Diameter { hole, dia, drill } => Why::Diameter {
                hole: curve(hole),
                dia,
                tool: named.name.clone(),
                drill,
                within: DRILL_WITHIN,
            },
            OpsError::Fits { hole, dia, needs } => Why::Fits {
                hole: curve(hole),
                dia,
                tool: named.name.clone(),
                needs,
                within: DRILL_WITHIN,
            },
            OpsError::NotOpened { hole, stands } => Why::NotOpened {
                hole: curve(hole),
                stands,
            },
            OpsError::Axes { hole } => Why::Normals {
                hole: curve(hole),
                first: curve(0),
            },
            // A loop the tool does not fit beside is named: the
            // loops left out of the walls' space come first, as
            // the walls give them.
            OpsError::Gap {
                bound,
                at,
                gap,
                needs,
            } => match run.cut.surface().map(|s| &self.surfaces[s]) {
                Some(walls) => Why::Gap {
                    bound: walls
                        .less
                        .iter()
                        .chain(&walls.within)
                        .nth(bound)
                        .map(|&c| self.curves[c].name.clone())
                        .unwrap_or_default(),
                    at,
                    gap,
                    needs,
                },
                None => Why::Plan(e),
            },
            e => Why::Plan(e),
        }
    }

    /// The surface a run is pointed at, or what is wrong with a run that
    /// is pointed at none.
    fn aimed(&self, cut: &Cut) -> Result<&Surface, WrongKind> {
        cut.surface()
            .map(|at| &self.surfaces[at])
            .ok_or_else(|| WrongKind {
                run: cut.word(),
                cuts: cut.cuts(),
                surface: self.cut_names(cut),
                kind: cut.cuts()[0],
            })
    }

    /// The region a run cuts down to.
    fn region(&self, cut: &Cut) -> Result<&Region, WrongKind> {
        let surface = self.aimed(cut)?;
        surface.region().ok_or_else(|| wrong_kind(cut, surface))
    }

    /// The walls a run cuts.
    fn walls(&self, cut: &Cut) -> Result<&Extrude, WrongKind> {
        let surface = self.aimed(cut)?;
        surface.extrude().ok_or_else(|| wrong_kind(cut, surface))
    }

    /// The ruled walls a run cuts.
    fn ruled(&self, cut: &Cut) -> Result<&Ruled, WrongKind> {
        let surface = self.aimed(cut)?;
        surface.ruled().ok_or_else(|| wrong_kind(cut, surface))
    }

    /// Refuses a `Tap` run whose tap does not cut the thread a hole of
    /// it states. A hole that states none takes any tap that goes into
    /// it, and a tool that is no tap is refused where the path is made.
    fn taps_its_threads(&self, run: &Run, named: &NamedTool) -> Result<(), Why> {
        let tool = &named.tool;
        let (Kind::Tap, Some(pitch)) = (tool.kind, tool.pitch) else {
            return Ok(());
        };
        for &at in run.cut.holes() {
            let curve = &self.curves[at];
            match curve.thread {
                Some(thread) if !thread.cut_by(tool) => {
                    return Err(Why::Thread(Box::new(ThreadDiffers {
                        hole: curve.name.clone(),
                        thread,
                        tool: named.name.clone(),
                        tap: Thread {
                            dia: tool.dia,
                            pitch,
                        },
                        within: DRILL_WITHIN,
                    })));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The curves a run drills as holes: each circle's centre on its
    /// frame's plane, the frame's normal and the circle's diameter.
    fn holes(&self, cut: &Cut) -> Result<Vec<Hole>, WrongKind> {
        let hole = |&at: &usize| {
            let curve = &self.curves[at];
            let frame = &self.frames[curve.frame];
            let (centre, dia) = curve.circle().ok_or_else(|| WrongKind {
                run: cut.word(),
                cuts: cut.cuts(),
                surface: curve.name.clone(),
                kind: "Loop",
            })?;
            Ok(Hole {
                mouth: frame.at(centre),
                axis: frame.normal,
                dia,
            })
        };
        cut.holes().iter().map(hole).collect()
    }

    /// The names of what a run is pointed at, with spaces between them:
    /// its surface's, or its holes' in the order it drills them.
    pub fn cut_names(&self, cut: &Cut) -> String {
        match cut.surface() {
            Some(at) => self.surfaces[at].name.clone(),
            None => {
                let names: Vec<&str> = cut
                    .holes()
                    .iter()
                    .map(|&at| self.curves[at].name.as_str())
                    .collect();
                names.join(" ")
            }
        }
    }

    /// What checking each run's path finds, one list for each run:
    /// material the finished part keeps that was cut, a reposition
    /// through material, and stock that gained material. Nothing
    /// shallower than `tolerance`, in millimetres, is reported.
    pub fn check(
        &self,
        planned: &[Planned],
        tolerance: f64,
    ) -> Result<Vec<Vec<Finding>>, VerifyError> {
        self.check_from(planned, Vec::new(), tolerance)
    }

    /// Checks the runs that come after the ones already checked, and
    /// gives every run's findings as [`Project::check`] does. `kept` is
    /// what [`Project::check`] gave, at the same tolerance, for the first
    /// runs of a project whose stock, surfaces and first runs are still
    /// what they were: as many as [`kept_findings`] counts, or fewer.
    pub fn check_from(
        &self,
        planned: &[Planned],
        mut kept: Vec<Vec<Finding>>,
        tolerance: f64,
    ) -> Result<Vec<Vec<Finding>>, VerifyError> {
        let part = Nearby::new(self);
        kept.truncate(self.runs.len().min(planned.len()));
        let blank = self.stock().map_err(VerifyError::Stock)?;
        let mut found = kept;
        let checked = found.len();
        let count = self.runs.len().min(planned.len());
        let rest = bedev_stock::side_by_side(count - checked, |n| {
            let i = checked + n;
            let before = i.checked_sub(1).map_or(&blank, |last| &planned[last].after);
            let tool = Silhouette::of(&self.tools[self.runs[i].tool].tool);
            let cut = &planned[i];
            check_cut(&part, before, &cut.after, &tool, &cut.path, tolerance)
        });
        for did in rest {
            found.push(did?);
        }
        Ok(found)
    }

    /// The signed distance from a point to the finished part, negative
    /// inside it: the blank less everything on the tool's side of each
    /// surface.
    pub fn finished(&self, p: P3) -> f64 {
        self.surfaces.iter().fold(self.stock.distance(p), |d, s| {
            d.max(-s.distance_tool_side(p))
        })
    }

    /// The surface of the finished part as one closed mesh, drawn over
    /// the cells of `stock` as its own surface is drawn: over those of the
    /// stock before any path, as [`Project::stock`] gives it, the mesh the
    /// blank is drawn with. With no surfaces it is the blank's mesh.
    pub fn finished_surface(&self, stock: &Stock) -> bedev_stock::Surface {
        let nearby = Nearby::new(self);
        // The greatest of distances is no less steady than the least
        // steady of them.
        let unsteady_by = self.surfaces.iter().map(Surface::unsteady_by);
        stock.surface_of(&|p| nearby.finished(p), unsteady_by.fold(0.0, f64::max))
    }

    /// Writes the runs' paths, as [`Project::plan`] gives them, as a
    /// program for a machine.
    pub fn program(&self, machine: &Machine, planned: &[Planned]) -> Result<String, ProgramError> {
        self.program_lines(machine, planned).map(|(text, _)| text)
    }

    /// The program [`Project::program`] writes, with the lines of it each
    /// run wrote, one for each run in their order. The program's first
    /// and last lines are the machine's own and belong to no run, and so
    /// do the comments at its top that say what it was written from and
    /// what it holds, and the lines that stop it between two runs of
    /// different setups, for the part to be moved.
    ///
    /// The runs are written in their order. Each path's poses are turned
    /// from the part's frame into its setup's, as the machine sees them.
    pub fn program_lines(
        &self,
        machine: &Machine,
        planned: &[Planned],
    ) -> Result<(String, Vec<Lines>), ProgramError> {
        self.program_whole(machine, planned)
            .map(|whole| (whole.text, whole.lines))
    }

    /// The program [`Project::program_lines`] writes, with how long
    /// each run and each step of it takes and where each step takes the
    /// machine's joints.
    pub fn program_whole(
        &self,
        machine: &Machine,
        planned: &[Planned],
    ) -> Result<WholeProgram, ProgramError> {
        let seen = self.seen(planned)?;
        let mut runs = Vec::with_capacity(planned.len());
        let mut before = None;
        for ((run, cut), seen) in self.runs.iter().zip(planned).zip(&seen) {
            let moved = before.replace(run.setup).is_some_and(|b| b != run.setup);
            if moved && machine.words.setup_change.is_empty() {
                return Err(ProgramError::SetupChange {
                    line: run.line,
                    setup: self.setups[run.setup].name.clone(),
                });
            }
            let path = seen.as_ref().unwrap_or(&cut.path);
            runs.push(self.told(machine, run, path, &cut.dwells, &cut.wear)?);
        }
        self.emit(machine, 0..self.runs.len(), &runs)
            .map(|emitted| WholeProgram {
                text: emitted.text,
                lines: emitted.lines,
                times: emitted.times,
                step_times: emitted.step_times,
                joints: emitted.joints,
            })
            .map_err(ProgramError::Emit)
    }

    /// Writes the runs' paths, as [`Project::plan`] gives them, as one
    /// program for each setup that has runs, in the order the setups
    /// first appear among the runs. Each is a whole program, with the
    /// machine's first and last lines, and holds the runs of its setup in
    /// their order, with the lines each wrote. A project with one setup
    /// has the one program [`Project::program_lines`] writes.
    ///
    /// The runs of a setup follow one another: a run in a setup that the
    /// runs before it already left is refused, since its program would
    /// cut it before the runs between.
    pub fn programs(
        &self,
        machine: &Machine,
        planned: &[Planned],
    ) -> Result<Vec<Program>, ProgramError> {
        let seen = self.seen(planned)?;
        if self.runs.is_empty() {
            return Err(ProgramError::Emit(EmitError::Nothing));
        }
        let mut programs: Vec<Program> = Vec::new();
        let mut first = 0;
        while first < self.runs.len() {
            let setup = self.runs[first].setup;
            let held = self.runs[first..].iter().take_while(|r| r.setup == setup);
            let runs = first..first + held.count();
            if programs.iter().any(|p| p.setup == setup) {
                return Err(ProgramError::Returns {
                    line: self.runs[first].line,
                    setup: self.setups[setup].name.clone(),
                });
            }
            let told = runs
                .clone()
                .map(|i| {
                    let path = seen[i].as_ref().unwrap_or(&planned[i].path);
                    self.told(
                        machine,
                        &self.runs[i],
                        path,
                        &planned[i].dwells,
                        &planned[i].wear,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            let emitted = self
                .emit(machine, runs.clone(), &told)
                .map_err(|e| ProgramError::Emit(e.counted_from(first)))?;
            first = runs.end;
            let turns = emitted.orbits.iter().chain([&emitted.orbit_ends]);
            let turns: Vec<&Orbit> = turns.collect();
            let mut warnings = self.warned(
                machine,
                runs.clone(),
                &emitted.reached,
                &turns,
                &emitted.repositions,
            );
            if programs.is_empty() {
                warnings.extend(self.arcs_warned(machine));
                warnings.extend(Self::own_lines_warned(machine));
            }
            programs.push(Program {
                setup,
                runs,
                text: emitted.text,
                lines: emitted.lines,
                warnings,
                times: emitted.times,
                step_times: emitted.step_times,
                joints: emitted.joints,
                orbits: emitted.orbits,
                orbit_ends: emitted.orbit_ends,
                repositions: emitted.repositions,
                reached: emitted.reached,
                left_out: emitted.left_out,
                worn: emitted.worn,
                versions: machine.words.comment.is_some(),
            });
        }
        Ok(programs)
    }

    /// Each run's path as the machine sees it, where its setup turns the
    /// part: `None` where the setup does not turn it and the path is as
    /// planned.
    fn seen(&self, planned: &[Planned]) -> Result<Vec<Option<Path>>, ProgramError> {
        if planned.len() != self.runs.len() {
            return Err(ProgramError::Paths {
                runs: self.runs.len(),
                paths: planned.len(),
            });
        }
        Ok(self
            .runs
            .iter()
            .zip(planned)
            .map(|(run, cut)| self.setups[run.setup].path_on_machine(&cut.path))
            .collect())
    }

    /// A run as the machine is told it, with its path as the machine
    /// sees it.
    fn told<'a>(
        &self,
        machine: &Machine,
        run: &Run,
        path: &'a Path,
        dwells: &'a [Dwell],
        wear: &'a [Wear],
    ) -> Result<bedev_machine::Run<'a>, ProgramError> {
        let setup = &self.setups[run.setup];
        let offset = machine
            .words
            .offsets
            .iter()
            .position(|word| *word == setup.offset)
            .ok_or_else(|| ProgramError::Offset {
                line: run.line,
                word: setup.offset.clone(),
            })?;
        // How far up the tool cuts: to the top of its flutes, or of
        // what it cuts with; and a rod with no flute length cuts as far
        // up as it reaches out of its holder.
        let tool = &self.tools[run.tool].tool;
        let cutting = Silhouette::of(tool)
            .cutting_top()
            .or(tool.stickout)
            .or(tool.gauge_len);
        Ok(bedev_machine::Run {
            path,
            speed: run.spindle,
            coolant: run.coolant,
            offset,
            origin: setup.sits,
            cutting,
            gauge: tool.gauge_len,
            restate: setup.restate,
            dwells,
            pitch: match run.cut {
                Cut::Tap { .. } => tool.pitch,
                _ => None,
            },
            wear,
        })
    }
}
