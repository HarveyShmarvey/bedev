//! Path generators. Pure functions of geometry, tool, parameters and stock.
//!
//! Each takes a surface, the tool, the choices that are the user's to make
//! and the stock as it is when the path starts, and gives a path of poses
//! or a reason it cannot. Every pose stands along the surface's own axis:
//! nothing here knows which way is up. Ruled walls are the one surface
//! with no one axis to stand along: a tool laid along them stands along
//! each ruling it lies on.
//!
//! A drill is given no surface. It is given holes, each a circle on a
//! plane with the direction out of the material, and stands along that.
//! So is every tool that goes down a hole: one that spots it, a tap, a
//! reamer and a boring bar. Where such a tool waits at its depth is given
//! beside its path, since a path's steps are motion.
//!
//! Two things are read from the stock and never asked for: how much
//! material stands where the tool goes, over a flat region or above the
//! low end of walls, which says how deep the cut is, and where its top
//! is, which says how high the tool travels between cuts.
//!
//! What stands is cut in levels from the top down. The levels are evenly
//! deep, none deeper than the stepdown, and the last is at the surface,
//! or the stock to leave short of it. A path is refused only when one
//! level is deeper than the tool's flutes are long. A cut deeper in all
//! than the flutes is planned: whether the shank or the holder then
//! touches anything is for checking to find, not for planning to guess.
//! Every level is the whole pattern again, and between levels the tool
//! lifts to its travel height and comes down, as it does between passes.
//!
//! Walls the part stands over are come to from beside them, with a cutter
//! wider than its neck. It comes down and lifts beside all that stands,
//! and never under the part.

mod air;
mod approach;
mod curved;
mod drill;
mod edge;
mod entry;
mod face;
#[cfg(test)]
mod feet;
mod holes;
#[cfg(test)]
mod islands;
mod open;
mod outline;
mod pocket;
#[cfg(test)]
mod rounds;
mod ruled;
mod side;
mod sound;
mod under;

use std::fmt;

use bedev_math::{Said, P3, V3};
use bedev_path::{Contact, Motion, Pose, Step};
use bedev_stock::Stock;
use bedev_surface::{Extrude, Region, Ruled};
use bedev_tool::{Kind, Silhouette, Tool, ToolError};

pub use air::Rapid;
pub use approach::{approached, Approach};
pub use drill::{drill, Drilling, Hole, Peck, DRILL_WITHIN};
pub use edge::{edge, Feeds, ANGLE_WITHIN, ROUND_WITHIN};
pub use entry::Entry;
pub use face::{face, face_less_air, face_trimmed};
pub use holes::{bore, spot, spot_depth, tap, tap_feed, Boring, SpotTo, Spotting, Tapping};
pub use pocket::{pocket, pocket_entered, pocket_less_air, pocket_round, pocket_trimmed};
pub use ruled::side_ruled;
pub use side::{
    side, side_led, side_less_air, side_passes, side_trimmed, side_worn, side_worn_less_air,
};
pub use sound::{
    bore_sound, drill_sound, edge_sound, face_sound, pocket_sound, side_ruled_sound, side_sound,
    side_under_sound, side_worn_sound, spot_sound, tap_sound,
};
pub use under::side_under;

/// Lengths nearer than this are the same length.
const EPS: f64 = 1e-9;

/// The choices a path of several passes is cut with. None has a default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cutting {
    /// The most that neighbouring passes may lie apart, in millimetres.
    /// No more than the tool's diameter.
    pub stepover: f64,
    /// The feed along a pass, in millimetres a minute.
    pub feed: f64,
    /// The feed coming down along the tool axis, in millimetres a minute.
    pub plunge: f64,
    /// How far above the stock's top, along the tool axis, the tool
    /// travels between cuts, in millimetres.
    pub lift: f64,
    /// The most the tool takes along its axis in one level, in
    /// millimetres.
    pub stepdown: f64,
    /// The stock to leave on the surface: how far above its plane the
    /// path stops, in millimetres. With none the surface is cut to
    /// itself.
    pub leave: Option<f64>,
    /// The stock to leave on the walls a pocket's floor ends at: how far
    /// off them the tool's side stays, in millimetres. With none they
    /// are cut to themselves. A face states none.
    pub leave_wall: Option<f64>,
}

/// The choices a pass round walls is cut with. None has a default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pass {
    /// The feed along the pass, in millimetres a minute.
    pub feed: f64,
    /// The feed coming down along the tool axis, in millimetres a minute.
    pub plunge: f64,
    /// How far above the stock's top, along the tool axis, the tool
    /// travels between cuts, in millimetres.
    pub lift: f64,
    /// The most the tool takes along its axis in one level, in
    /// millimetres.
    pub stepdown: f64,
    /// The stock to leave: how far off the walls the pass stays, in
    /// millimetres. With none the walls are cut to themselves.
    pub leave: Option<f64>,
}

/// What more a `Side` run round walls may be cut with than [`Pass`] says.
/// With none of it stated the tool goes round once at each level, at the
/// walls, comes straight down and takes its tip to the walls' low end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Siding {
    /// The most the tool takes across at a time, in millimetres: it goes
    /// round farther from the walls first. No more than the tool's
    /// diameter. With none it goes round once.
    pub stepover: Option<f64>,
    /// How far from the walls the stock to take stands, in millimetres.
    /// With none, and a stepover, it is read from the stock. It has no
    /// place without a stepover.
    pub width: Option<f64>,
    /// How many times more the pass at the walls is gone round at each
    /// level, taking nothing further. One or more.
    pub spring: Option<usize>,
    /// How the tool comes down into material.
    pub entry: Entry,
    /// The stock to leave on the floor: how far above the walls' low end
    /// the tip stops, in millimetres. With none it goes to the low end.
    pub leave_floor: Option<f64>,
}

impl Siding {
    /// Nothing stated: once round at each level, straight down, to the
    /// walls' low end.
    pub const ONCE: Siding = Siding {
        stepover: None,
        width: None,
        spring: None,
        entry: Entry::Plunge,
        leave_floor: None,
    };
}

/// Which way the cutting edge meets the material, for a cutter that turns
/// clockwise seen from the spindle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The edge enters at full chip and leaves at none.
    Climb,
    /// The edge enters at no chip and leaves at full.
    Conventional,
}

/// Why a path could not be planned.
#[derive(Debug, Clone, PartialEq)]
pub enum OpsError {
    /// The tool's own numbers do not describe one possible tool.
    BadTool(ToolError),
    /// This path is not planned for this kind of tool.
    Tool(Kind),
    /// The stepover is not a length between nothing and the tool's
    /// diameter.
    Stepover,
    /// A feed is not a positive speed.
    Feed,
    /// The lift is not a positive length.
    Lift,
    /// How far above material the plunge feed begins is not a positive
    /// length.
    FeedHeight,
    /// The stepdown is not a positive length.
    Stepdown,
    /// The stock to leave is not a length, or is less than nothing.
    Leave,
    /// Stock to leave on walls is stated for a face, which goes out over
    /// its edges and has no walls to leave it on.
    LeaveWall,
    /// The chord tolerance is not a positive length, or the path goes
    /// round a corner, along an arc or down a helix and none was stated.
    Chord,
    /// The outline crosses or touches itself.
    Crosses,
    /// The walls stand too near each other somewhere for the tool to
    /// pass, so no one pass follows the whole of them.
    Parted,
    /// No material stands over the surface, so there is nothing to cut.
    NothingStands,
    /// One level of the path is deeper than the tool's flutes are long.
    TooDeep { level: f64, cuts: f64 },
    /// The tool does not fit inside the outline.
    NoRoom,
    /// The angle a tool comes down at is not between nothing and a right
    /// angle.
    Ramp,
    /// The loop a tool would ramp down along is shorter round than the
    /// tool is wide.
    NoRamp,
    /// The diameter of the helix a tool comes down is not a positive
    /// length.
    Helix,
    /// The helix a tool would come down does not fit between the walls
    /// where it must.
    NoHelix,
    /// The lead is not a positive length.
    Lead,
    /// The width of the stock beside walls is not a positive length, or
    /// no stepover is stated to take it by.
    Width,
    /// The count of spring passes is nothing.
    Spring,
    /// The tool cannot go from one time round the walls to the next
    /// without cutting the walls.
    NoWayAcross,
    /// A choice is stated that the path has no place for. Holds the
    /// choice and the path, each in words.
    NoPlace {
        what: &'static str,
        path: &'static str,
    },
    /// The drill states no point, so how far its tip stands beyond its
    /// full diameter is not known.
    NoPoint,
    /// The depth of a hole is not a positive length.
    Depth,
    /// The peck is not a positive length.
    Peck,
    /// How far above where it left off a drill comes back down to is not
    /// a positive length.
    Back,
    /// There is no hole to drill.
    NoHoles,
    /// The hole with this number, from zero, does not stand along the
    /// direction the first does.
    Axes { hole: usize },
    /// The hole with this number, from zero, is `dia` across and the
    /// drill is `drill`.
    Diameter { hole: usize, dia: f64, drill: f64 },
    /// A dwell is not a positive time.
    Dwell,
    /// The spindle's speed is not a positive number of turns a minute.
    Speed,
    /// How wide a spot is at a hole's mouth, or the chamfer it leaves,
    /// is not a positive length, or is no wider than the flat at the
    /// tool's tip.
    Mouth,
    /// A spot is `depth` deep and the tool's cone is `cone` long, so the
    /// tool's body would go into the hole.
    SpotPastCone { depth: f64, cone: f64 },
    /// A spot is to be `mouth` across at a hole's mouth and the tool's
    /// cone is `reaches` across where it is widest.
    SpotTooWide { mouth: f64, reaches: f64 },
    /// The hole with this number, from zero, has `stands` millimetres of
    /// material on its axis or near it above where the tool's end goes,
    /// and the tool does not cut at its end.
    NotOpened { hole: usize, stands: f64 },
    /// The hole with this number, from zero, is `dia` across, and the
    /// tool goes into a hole that is `needs`.
    Fits { hole: usize, dia: f64, needs: f64 },
    /// The tool cannot stand a lead off the pass's start, or go from
    /// there to the start, without cutting the walls.
    NoLead,
    /// Wear compensation is asked for and no lead is stated, so the pass
    /// has no straight move off the walls for the shift to come on and
    /// go off during.
    WearLead,
    /// The walls state no chamfer and no round at their high end, so
    /// there is no edge to break.
    NoBreak,
    /// The tool cuts one kind of break and the walls state the other.
    /// Holds the tool's kind, the word for what it cuts and the word for
    /// what the walls state.
    EdgeTool {
        tool: Kind,
        cuts: &'static str,
        edge: &'static str,
    },
    /// A chamfer is cut by a mill of 90 degrees included, and this one's
    /// included angle, in degrees, is not that.
    ChamferAngle { angle: f64 },
    /// The chamfer is wider than the tool's cone reaches across, from the
    /// rim of its tip flat to its body. Both in millimetres.
    ChamferTooWide { width: f64, reaches: f64 },
    /// The radius of the tool's arc is not the radius of the round the
    /// walls state. Both in millimetres.
    RoundRadius { tool: f64, edge: f64 },
    /// Set on the edge, the tool goes into the finished part somewhere
    /// off the edge. Holds how deep, in millimetres, and where it goes
    /// deepest.
    Touches { depth: f64, at: P3 },
    /// The tool does not fit between the walls and a loop that bounds
    /// the space on the tool's side of them. Holds which of the walls'
    /// bounding loops, from zero in the order the walls give them, where
    /// along the pass the tool comes nearest it, at the walls' high end,
    /// no less than how wide the gap between the two is there and how
    /// wide the tool needs it, both in millimetres.
    Gap {
        bound: usize,
        at: P3,
        gap: f64,
        needs: f64,
    },
    /// The walls have a round at their foot, and the corner of the tool's
    /// end is tighter than it by more than the stock to leave, so where
    /// the tool must go it would cut into the round. Holds the radius of
    /// each, nothing for a sharp corner, in millimetres.
    Foot { corner: f64, foot: f64 },
    /// A facing path runs past the region's outline, and walls with a
    /// round of this radius, in millimetres, stand on it.
    FacedFoot { foot: f64 },
    /// A cutter on a neck is thicker than the walls it is to cut are
    /// high, so it would cut into the part over them. Both in
    /// millimetres.
    Thick { cutter: f64, walls: f64 },
    /// A cutter on a neck is thicker than the stepdown, and takes its own
    /// thickness at once. Both in millimetres.
    Bite { cutter: f64, stepdown: f64 },
    /// The part over the walls stands out from them as far as the tool's
    /// neck or farther. Holds how far it stands out, how far from the
    /// walls the neck is, both in millimetres, and where.
    Overhang { depth: f64, clears: f64, at: P3 },
    /// There is no place from which a cutter on a neck can come in to the
    /// walls where it comes down clear of the stock: none at the end of
    /// the lead stated, or with none stated none at all.
    NoWayDown { lead: Option<f64> },
    /// Walls the tool lies along have an inside corner it does not fit:
    /// a round whose radius somewhere between the walls' two ends is less
    /// than the tool's radius and the stock to leave, or a sharp corner,
    /// whose radius is nothing. Holds the corner's radius where it is
    /// least, what the tool needs, both in millimetres, and where.
    InsideCorner { radius: f64, needs: f64, at: P3 },
}

impl fmt::Display for OpsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpsError::BadTool(e) => write!(f, "{e}"),
            OpsError::Tool(kind) => {
                // Of the kinds of tool, only `Endmill` begins with a vowel.
                let article = match kind {
                    Kind::Endmill => "an",
                    _ => "a",
                };
                write!(f, "this path is not planned for {article} {}", kind.name())
            }
            OpsError::Stepover => write!(
                f,
                "the stepover must be more than nothing and no more than the tool's diameter"
            ),
            OpsError::Feed => write!(f, "a feed must be a positive speed"),
            OpsError::Lift => write!(f, "the lift must be a positive length"),
            OpsError::FeedHeight => write!(
                f,
                "how far above material the plunge feed begins must be a positive length"
            ),
            OpsError::Stepdown => write!(f, "the stepdown must be a positive length"),
            OpsError::Leave => write!(
                f,
                "the stock to leave must be a length, and no less than nothing"
            ),
            OpsError::LeaveWall => write!(
                f,
                "a face goes out over its edges, and has no walls to leave stock on"
            ),
            OpsError::Chord => write!(
                f,
                "a path that goes round a corner, along an arc or down a helix needs a chord tolerance, a positive length"
            ),
            OpsError::Crosses => write!(f, "the outline crosses or touches itself"),
            OpsError::Parted => write!(
                f,
                "the walls stand too near each other somewhere for the tool to pass, so it cannot follow the whole of them"
            ),
            OpsError::NothingStands => write!(f, "no material stands over the surface"),
            OpsError::TooDeep { level, cuts } => write!(
                f,
                "one level of the path is {level:.3} mm deep and the tool cuts {cuts:.3} mm deep",
                level = Said(*level),
                cuts = Said(*cuts)
            ),
            OpsError::NoRoom => write!(f, "the tool does not fit inside the outline"),
            OpsError::Ramp => write!(
                f,
                "the angle the tool comes down at must be more than nothing and less than 90 degrees"
            ),
            OpsError::NoRamp => write!(
                f,
                "a loop the tool must ramp down along is shorter round than the tool is wide"
            ),
            OpsError::Helix => write!(f, "the helix's diameter must be a positive length"),
            OpsError::NoHelix => write!(
                f,
                "the helix does not fit between the walls where the tool must come down"
            ),
            OpsError::Lead => write!(f, "the lead must be a positive length"),
            OpsError::Width => write!(
                f,
                "the width of the stock beside the walls must be a positive length, and needs a stepover to be taken by"
            ),
            OpsError::Spring => write!(
                f,
                "the count of spring passes must be one or more"
            ),
            OpsError::NoWayAcross => write!(
                f,
                "the tool cannot go from one time round the walls to the next without cutting the walls"
            ),
            OpsError::NoPlace { what, path } => {
                write!(f, "{what} is stated, and {path} has no place for it")
            }
            OpsError::NoPoint => write!(
                f,
                "a drill that drills must state its point, the angle between its lips"
            ),
            OpsError::Depth => write!(f, "the depth must be a positive length"),
            OpsError::Peck => write!(f, "the peck must be a positive length"),
            OpsError::Back => write!(
                f,
                "how far above where it left off the drill comes back down to must be a positive length"
            ),
            OpsError::NoHoles => write!(f, "there is no hole to drill"),
            OpsError::Axes { hole } => write!(
                f,
                "hole {} does not stand along the direction the first hole does",
                hole + 1
            ),
            OpsError::Diameter { hole, dia, drill } => write!(
                f,
                "hole {} is {dia} mm across and the drill is {drill} mm: a drill makes a hole of its own diameter",
                hole + 1
            ),
            OpsError::Dwell => write!(f, "a dwell must be a positive time"),
            OpsError::Speed => write!(f, "the spindle's speed must be positive"),
            OpsError::Mouth => write!(
                f,
                "a spot's mouth or chamfer must be a positive length, and its mouth wider than the flat at the tool's tip"
            ),
            OpsError::SpotPastCone { depth, cone } => write!(
                f,
                "the spot is {depth:.3} mm deep and the tool's cone is {cone:.3} mm long: a spot is cut with the cone alone",
                depth = Said(*depth),
                cone = Said(*cone)
            ),
            OpsError::SpotTooWide { mouth, reaches } => write!(
                f,
                "the spot is to be {mouth:.3} mm across at the hole's mouth and the tool's cone reaches {reaches:.3} mm across",
                mouth = Said(*mouth),
                reaches = Said(*reaches)
            ),
            OpsError::NotOpened { hole, stands } => write!(
                f,
                "hole {} is not opened: {stands:.3} mm stands on its axis above where the tool's end goes, and the tool does not cut there",
                hole + 1, stands = Said(*stands)
            ),
            OpsError::Fits { hole, dia, needs } => write!(
                f,
                "hole {} is {dia} mm across and the tool goes into a hole of {needs} mm",
                hole + 1
            ),
            OpsError::NoLead => write!(
                f,
                "the tool cannot come in from a lead off the pass's start without cutting the walls"
            ),
            OpsError::WearLead => write!(
                f,
                "wear compensation needs a lead: a straight move off the walls for it to come on and go off during"
            ),
            OpsError::NoBreak => write!(
                f,
                "the walls state no chamfer and no round, so there is no edge to break"
            ),
            OpsError::EdgeTool { tool, cuts, edge } => write!(
                f,
                "a {} cuts a {cuts}, and the walls state a {edge}",
                tool.name()
            ),
            OpsError::ChamferAngle { angle } => write!(
                f,
                "a chamfer is cut by a chamfer mill of 90 degrees included, and this one is {angle} degrees"
            ),
            OpsError::ChamferTooWide { width, reaches } => write!(
                f,
                "the chamfer is {width:.3} mm wide and the tool's cone reaches {reaches:.3} mm across, from its tip flat to its body",
                width = Said(*width),
                reaches = Said(*reaches)
            ),
            OpsError::RoundRadius { tool, edge } => write!(
                f,
                "the tool's arc has a radius of {tool:.3} mm and the round is {edge:.3} mm, and the two must be within {} mm of each other",
                edge::ROUND_WITHIN, tool = Said(*tool), edge = Said(*edge)
            ),
            OpsError::Touches { depth, at } => write!(
                f,
                "set on the edge, the tool goes {depth:.3} mm into the finished part at ({:.3}, {:.3}, {:.3})",
                Said(at.x), Said(at.y), Said(at.z), depth = Said(*depth)
            ),
            OpsError::Gap { at, gap, needs, .. } => write!(
                f,
                "the gap between the walls and a loop that bounds their space is {gap:.3} mm at ({:.3}, {:.3}, {:.3}), and the tool needs {needs:.3} mm",
                Said(at.x), Said(at.y), Said(at.z), gap = Said(*gap), needs = Said(*needs)
            ),
            OpsError::Foot { corner, foot } => write!(
                f,
                "the round at the foot of the walls has a radius of {foot:.3} mm and the corner of the tool's end one of {corner:.3} mm, so the tool would cut into the round",
                foot = Said(*foot),
                corner = Said(*corner)
            ),
            OpsError::FacedFoot { foot } => write!(
                f,
                "a facing path runs past the region's edge, and walls with a round of {foot:.3} mm at their foot stand on it",
                foot = Said(*foot)
            ),
            OpsError::Thick { cutter, walls } => write!(
                f,
                "the cutter is {cutter:.3} mm thick and the walls are {walls:.3} mm high, so it would cut into the part over them",
                cutter = Said(*cutter),
                walls = Said(*walls)
            ),
            OpsError::Bite { cutter, stepdown } => write!(
                f,
                "the cutter is {cutter:.3} mm thick and takes that at once, and the stepdown is {stepdown:.3} mm",
                cutter = Said(*cutter),
                stepdown = Said(*stepdown)
            ),
            OpsError::Overhang { depth, clears, at } => write!(
                f,
                "the part stands {depth:.3} mm out over the walls at ({:.3}, {:.3}, {:.3}), and the tool's neck goes {clears:.3} mm from them",
                Said(at.x), Said(at.y), Said(at.z), depth = Said(*depth), clears = Said(*clears)
            ),
            OpsError::NoWayDown { lead: Some(lead) } => write!(
                f,
                "a lead of {lead:.3} mm off the walls does not bring the tool clear of the stock to come down beside it",
                lead = Said(*lead)
            ),
            OpsError::NoWayDown { lead: None } => write!(
                f,
                "there is no place beside the walls where the tool can come down its lift clear of the stock and feed in to them"
            ),
            OpsError::InsideCorner { radius, needs, at } => write!(
                f,
                "an inside corner of the walls is rounded to {radius:.3} mm at ({:.3}, {:.3}, {:.3}), and the tool's radius and the stock to leave come to {needs:.3} mm",
                Said(at.x), Said(at.y), Said(at.z), radius = Said(*radius), needs = Said(*needs)
            ),
        }
    }
}

impl std::error::Error for OpsError {}

/// A surface drawn in a frame: where its points are and which way the
/// tool that cuts it stands.
trait Framed {
    fn axis(&self) -> V3;
    fn at(&self, uv: [f64; 2], height: f64) -> P3;
}

impl Framed for Region {
    fn axis(&self) -> V3 {
        Region::axis(self)
    }
    fn at(&self, uv: [f64; 2], height: f64) -> P3 {
        Region::at(self, uv, height)
    }
}

impl Framed for Extrude {
    fn axis(&self) -> V3 {
        Extrude::axis(self)
    }
    fn at(&self, uv: [f64; 2], height: f64) -> P3 {
        Extrude::at(self, uv, height)
    }
}

impl Framed for Ruled {
    fn axis(&self) -> V3 {
        Ruled::axis(self)
    }
    fn at(&self, uv: [f64; 2], height: f64) -> P3 {
        Ruled::at(self, uv, height)
    }
}

fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// The end of a flat-ended tool these paths are planned for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct End {
    /// The tool's radius.
    r: f64,
    /// The radius of the round between its end and its side, nothing when
    /// the corner is sharp.
    corner: f64,
}

impl End {
    /// The radius of the flat inside the corner: how far from its axis
    /// the tool leaves a floor flat.
    fn flat(self) -> f64 {
        self.r - self.corner
    }

    /// How much farther than `leave` from walls the tool's side must stay
    /// to cut nothing of a round of radius `foot` at their foot, when its
    /// tip goes `leave` above the plane the round stands on.
    ///
    /// Grown by the stock to leave, the part has a round of as much less
    /// about the same middle. A corner no tighter than that lies in it
    /// against the walls, and one that is tighter lies in it once its own
    /// middle is under the round's.
    fn clears(self, foot: f64, leave: f64) -> f64 {
        (foot - leave - self.corner).max(0.0)
    }

    /// How far from walls the tool's side must stay to cut nothing of
    /// the stock to leave on them, `wall`, nor of a round of radius
    /// `foot` at their foot, when its tip goes `floor` above the plane
    /// the round stands on: the stock to leave on the floor.
    ///
    /// On the round it leaves no less than the lesser of the two. Grown
    /// by that, the round is one of as much less about the same middle.
    /// A corner whose own middle is no lower than the round's cuts
    /// nothing of it wherever the tool's side is. One whose middle is
    /// lower lies in the grown round while its middle is no farther from
    /// the round's than the grown round's radius less its own. With the
    /// two the same that is [`End::clears`] farther than the stock to
    /// leave.
    fn aside(self, foot: f64, wall: f64, floor: f64) -> f64 {
        // How far the corner's middle is under the round's.
        let under = foot - floor - self.corner;
        if under <= 0.0 {
            return wall;
        }
        let least = wall.min(floor);
        let reach = foot - least - self.corner;
        wall.max(least + reach - (reach * reach - under * under).max(0.0).sqrt())
    }
}

/// The end of the flat-ended tool these paths are planned for, once the
/// tool has been found sound.
fn flat_end(tool: &Tool) -> Result<End, OpsError> {
    tool.check().map_err(OpsError::BadTool)?;
    // A tool that goes down a hole cuts nothing with its end or across:
    // a drill too, whether or not it states the point it cuts with.
    let down_a_hole = [Kind::Drill, Kind::Tap, Kind::Reamer, Kind::BoringBar];
    if down_a_hole.contains(&tool.kind) {
        return Err(OpsError::Tool(tool.kind));
    }
    match Silhouette::of(tool) {
        Silhouette::Flat { r, .. } => Ok(End { r, corner: 0.0 }),
        Silhouette::Cornered { r, corner, .. } => Ok(End { r, corner }),
        _ => Err(OpsError::Tool(tool.kind)),
    }
}

/// Whether the two feeds, the lift, the stepdown and the stock to leave
/// are ones a tool can move with. Gives the stock to leave as a length,
/// which is nothing when none is stated.
fn moves(
    feed: f64,
    plunge: f64,
    lift: f64,
    stepdown: f64,
    leave: Option<f64>,
) -> Result<f64, OpsError> {
    if !(positive(feed) && positive(plunge)) {
        return Err(OpsError::Feed);
    }
    if !positive(lift) {
        return Err(OpsError::Lift);
    }
    if !positive(stepdown) {
        return Err(OpsError::Stepdown);
    }
    left(leave)
}

/// Stock to leave as a length, which is nothing when none is stated.
/// Refused when it is no length, or less than nothing.
fn left(leave: Option<f64>) -> Result<f64, OpsError> {
    match leave {
        None => Ok(0.0),
        Some(leave) if leave.is_finite() && leave >= 0.0 => Ok(leave),
        Some(_) => Err(OpsError::Leave),
    }
}

/// Whether a stepover is one a tool with this end can take: more than
/// nothing and no more than its diameter.
fn steps_over(stepover: f64, end: End) -> bool {
    positive(stepover) && stepover <= 2.0 * end.r + EPS
}

/// The end of the flat-ended tool a flat region is cut with and the
/// stock to leave as a length, once the tool and the choices have been
/// found sound.
fn flat_radius(tool: &Tool, how: &Cutting) -> Result<(End, f64), OpsError> {
    let end = flat_end(tool)?;
    if !steps_over(how.stepover, end) {
        return Err(OpsError::Stepover);
    }
    let leave = moves(how.feed, how.plunge, how.lift, how.stepdown, how.leave)?;
    Ok((end, leave))
}

/// How far the stock's top stands above a height over the surface's
/// plane, at most, over these points of it.
fn top(on: &dyn Framed, height: f64, stock: &Stock, over: impl Iterator<Item = [f64; 2]>) -> f64 {
    let axis = on.axis();
    over.map(|uv| stock.top_above(on.at(uv, height), axis))
        .fold(0.0, f64::max)
}

/// How far the stock's top stands above a height over the surface's
/// plane, at most, over these points of it: what the path must cut down
/// through. Refused when nothing stands there.
fn stands(
    on: &dyn Framed,
    height: f64,
    stock: &Stock,
    over: impl Iterator<Item = [f64; 2]>,
) -> Result<f64, OpsError> {
    let stands = top(on, height, stock, over);
    if stands <= EPS {
        return Err(OpsError::NothingStands);
    }
    Ok(stands)
}

/// How far above the height a path is cut down to each of its levels is,
/// the highest first, when `stands` is what stands above that height.
///
/// The levels are evenly deep and as few as leaves none deeper than the
/// stepdown. The last is at nothing: the height itself. A stepdown of
/// all that stands or more gives that one level. Refused when a level
/// is deeper than the tool's flutes are long, and for nothing else: what
/// stands in all may be more than the flutes.
fn levels(stands: f64, stepdown: f64, tool: &Tool) -> Result<Vec<f64>, OpsError> {
    let n = (stands / stepdown - EPS).ceil().max(1.0);
    let level = stands / n;
    if let Some(cuts) = Silhouette::of(tool).cutting_top() {
        if level > cuts + EPS {
            return Err(OpsError::TooDeep { level, cuts });
        }
    }
    let n = n as usize;
    Ok((1..=n)
        .map(|k| {
            if k == n {
                0.0
            } else {
                stands * (n - k) as f64 / n as f64
            }
        })
        .collect())
}

/// The steps of a path being laid over a surface, at heights above its
/// plane. A place given by where it is across the surface and how high
/// stands along the surface's axis; a pose given whole stands along its
/// own.
struct Steps<'a> {
    on: &'a dyn Framed,
    steps: Vec<Step>,
}

impl Steps<'_> {
    fn pose(&self, uv: [f64; 2], height: f64) -> Pose {
        Pose {
            tip: self.on.at(uv, height),
            axis: self.on.axis(),
        }
    }

    /// Move to a place without cutting.
    fn go(&mut self, uv: [f64; 2], height: f64) {
        let pose = self.pose(uv, height);
        self.go_to(pose);
    }

    /// Move to a place at a feed.
    fn cut(&mut self, uv: [f64; 2], height: f64, contact: Contact, feed: f64) {
        let pose = self.pose(uv, height);
        self.cut_to(pose, contact, feed);
    }

    /// Move to a pose without cutting.
    fn go_to(&mut self, pose: Pose) {
        self.steps.push(Step {
            pose,
            motion: Motion::Reposition,
        });
    }

    /// Move to a pose at a feed.
    fn cut_to(&mut self, pose: Pose, contact: Contact, feed: f64) {
        self.steps.push(Step {
            pose,
            motion: Motion::Cut { contact, feed },
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bedev_math::{P3, V3};
    use bedev_path::Motion;
    use bedev_stock::Blank;

    pub(crate) fn endmill(dia: f64) -> Tool {
        Tool::new(Kind::Endmill, dia)
    }

    pub(crate) const HOW: Cutting = Cutting {
        stepover: 3.0,
        feed: 800.0,
        plunge: 300.0,
        lift: 5.0,
        stepdown: 10.0,
        leave: None,
        leave_wall: None,
    };

    /// A frame that stands along nothing in particular.
    pub(crate) fn leaning() -> (P3, V3, V3) {
        let u = V3::new(0.6, 0.8, 0.0);
        let w = V3::new(0.0, 0.6, 0.8);
        let v = w.cross(u).unit().expect("not parallel");
        let u = v.cross(u.cross(v)).unit().expect("square");
        (P3::new(3.0, -2.0, 7.0), u, v)
    }

    /// A round blank about a flat region's axis: `under` below its plane
    /// and `over` above, wide enough to hold a region within `reach` of
    /// the origin.
    pub(crate) fn round_blank(flat: &Region, reach: f64, under: f64, over: f64) -> Stock {
        let blank = Blank::Cylinder {
            base: flat.at([0.0, 0.0], -under),
            axis: flat.axis(),
            radius: reach,
            height: under + over,
        };
        Stock::new(blank, Some(0.5)).expect("stock")
    }

    /// An L about the origin whose arms are 8 wide and 20 long.
    pub(crate) fn l_shape() -> Vec<[f64; 2]> {
        vec![
            [-8.0, -8.0],
            [12.0, -8.0],
            [12.0, 0.0],
            [0.0, 0.0],
            [0.0, 12.0],
            [-8.0, 12.0],
        ]
    }

    /// A U about the origin: a foot 30 by 8 and two arms 10 wide, 10
    /// apart, that stand 12 above it.
    pub(crate) fn u_shape() -> Vec<[f64; 2]> {
        vec![
            [-15.0, -10.0],
            [15.0, -10.0],
            [15.0, 10.0],
            [5.0, 10.0],
            [5.0, -2.0],
            [-5.0, -2.0],
            [-5.0, 10.0],
            [-15.0, 10.0],
        ]
    }

    /// Two squares of 16 either side of the origin, joined by a neck 12
    /// long and twice `half` wide.
    pub(crate) fn dumbbell(half: f64) -> Vec<[f64; 2]> {
        vec![
            [-22.0, -8.0],
            [-6.0, -8.0],
            [-6.0, -half],
            [6.0, -half],
            [6.0, -8.0],
            [22.0, -8.0],
            [22.0, 8.0],
            [6.0, 8.0],
            [6.0, half],
            [-6.0, half],
            [-6.0, 8.0],
            [-22.0, 8.0],
        ]
    }

    /// What checking a path against a finished part finds.
    pub(crate) fn findings(
        part: &dyn bedev_verify::Target,
        tool: &Tool,
        stock: &Stock,
        path: &bedev_path::Path,
    ) -> Vec<bedev_verify::Finding> {
        bedev_verify::check(part, stock, &Silhouette::of(tool), path, 0.01)
            .expect("checked")
            .findings
    }

    /// What checking a path finds when each of its cuts that goes down
    /// steeper than `angle`, in degrees from the plane square to `axis`,
    /// is held to what a reposition is held to: that it meets no
    /// material, as the stock is when the step begins.
    pub(crate) fn steep_in_material(
        part: &dyn bedev_verify::Target,
        tool: &Tool,
        stock: &Stock,
        path: &bedev_path::Path,
        angle: f64,
        axis: V3,
    ) -> Vec<bedev_verify::Finding> {
        use bedev_math::Portable;
        let slope = angle.to_radians().ptan();
        let mut held = path.clone();
        for i in 1..path.steps.len() {
            let moved = path.steps[i].pose.tip - path.steps[i - 1].pose.tip;
            let down = -moved.dot(axis);
            let across = (moved + axis * down).length();
            if down > 1e-9 && down > across * slope * (1.0 + 1e-9) + 1e-9 {
                held.steps[i].motion = Motion::Reposition;
            }
        }
        findings(part, tool, stock, &held)
    }

    /// A path's levels, each as a path of its own with the height it
    /// cuts at: the steps that cut at one height, from the move that
    /// brings the tool over the first of them. `height` says how high a
    /// point is.
    pub(crate) fn by_level(
        path: &bedev_path::Path,
        height: impl Fn(P3) -> f64,
    ) -> Vec<(f64, bedev_path::Path)> {
        let mut starts: Vec<(usize, f64)> = Vec::new();
        for (i, step) in path.steps.iter().enumerate() {
            if step.motion == Motion::Reposition {
                continue;
            }
            let h = height(step.pose.tip);
            if starts.last().is_none_or(|&(_, at)| (at - h).abs() > 1e-9) {
                starts.push((i - 1, h));
            }
        }
        let ends = starts[1..]
            .iter()
            .map(|&(i, _)| i)
            .chain([path.steps.len()]);
        starts
            .iter()
            .zip(ends)
            .map(|(&(from, h), to)| {
                let level = bedev_path::Path {
                    setup: path.setup,
                    tool: path.tool,
                    steps: path.steps[from..to].to_vec(),
                };
                (h, level)
            })
            .collect()
    }

    /// Whether one level of a path is another path's steps, each cut of
    /// them `higher` up. `locate` says where a point is across a surface
    /// and how high.
    pub(crate) fn raised(
        level: &bedev_path::Path,
        one: &bedev_path::Path,
        higher: f64,
        locate: impl Fn(P3) -> ([f64; 2], f64),
    ) -> bool {
        level.steps.len() == one.steps.len()
            && level.steps.iter().zip(&one.steps).all(|(a, b)| {
                let ((at, h), (was, low)) = (locate(a.pose.tip), locate(b.pose.tip));
                let up = match a.motion {
                    Motion::Reposition => 0.0,
                    Motion::Cut { .. } => higher,
                };
                a.motion == b.motion
                    && a.pose.axis == b.pose.axis
                    && (at[0] - was[0]).abs() < 1e-9
                    && (at[1] - was[1]).abs() < 1e-9
                    && (h - low - up).abs() < 1e-6
            })
    }

    /// Cuts a path through the stock a level at a time and gives the
    /// most any level took, along `axis`, from under the stock's top as
    /// it was when that level began, over these points. With it, the
    /// stock once every level is cut.
    pub(crate) fn deepest_bite(
        stock: &Stock,
        tool: &Tool,
        levels: &[(f64, bedev_path::Path)],
        axis: V3,
        over: &[P3],
    ) -> (f64, Stock) {
        let mut stock = stock.clone();
        let mut most: f64 = 0.0;
        for (_, level) in levels {
            let after = stock.cut(&Silhouette::of(tool), level).expect("cut");
            for &p in over {
                most = most.max(stock.top_above(p, axis) - after.top_above(p, axis));
            }
            stock = after;
        }
        (most, stock)
    }

    #[test]
    fn levels_are_even_no_deeper_than_the_stepdown_and_end_at_the_height_cut_to() {
        let tool = endmill(6.0);
        assert_eq!(levels(4.0, 10.0, &tool), Ok(vec![0.0]));
        assert_eq!(levels(4.0, 4.0, &tool), Ok(vec![0.0]));
        assert_eq!(levels(12.0, 5.0, &tool), Ok(vec![8.0, 4.0, 0.0]));
        assert_eq!(levels(12.0, 4.0, &tool), Ok(vec![8.0, 4.0, 0.0]));
        assert_eq!(levels(12.0, 3.9, &tool), Ok(vec![9.0, 6.0, 3.0, 0.0]));
        for (stands, stepdown) in [(7.3, 2.0), (0.4, 0.15), (31.0, 30.9), (5.0, 0.01)] {
            let found = levels(stands, stepdown, &tool).expect("levels");
            let n = found.len() as f64;
            assert!(stands / n <= stepdown + 1e-9, "none deeper");
            assert!(
                n == 1.0 || stands / (n - 1.0) > stepdown,
                "no more than needed"
            );
            assert_eq!(found[found.len() - 1], 0.0);
            let mut above = stands;
            for at in found {
                assert!((above - at - stands / n).abs() < 1e-9, "even");
                above = at;
            }
        }
    }

    #[test]
    fn a_refusal_never_says_a_number_is_negative_nothing() {
        let refused = OpsError::TooDeep {
            level: -0.0001,
            cuts: -0.0,
        };
        assert_eq!(
            refused.to_string(),
            "one level of the path is 0.000 mm deep and the tool cuts 0.000 mm deep"
        );
    }

    #[test]
    fn a_level_deeper_than_the_flutes_is_refused_and_a_cut_deeper_in_all_is_not() {
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        assert_eq!(levels(9.0, 3.0, &short), Ok(vec![6.0, 3.0, 0.0]));
        assert_eq!(levels(9.0, 4.0, &short), Ok(vec![6.0, 3.0, 0.0]));
        assert_eq!(levels(3.0, 50.0, &short), Ok(vec![0.0]));
        assert_eq!(
            levels(9.0, 5.0, &short),
            Err(OpsError::TooDeep {
                level: 4.5,
                cuts: 3.0
            })
        );
        assert_eq!(
            levels(4.0, 50.0, &short),
            Err(OpsError::TooDeep {
                level: 4.0,
                cuts: 3.0
            })
        );
    }

    #[test]
    fn a_tool_a_path_is_not_planned_for_is_said_with_its_article() {
        assert_eq!(
            OpsError::Tool(Kind::Endmill).to_string(),
            "this path is not planned for an Endmill"
        );
        assert_eq!(
            OpsError::Tool(Kind::Drill).to_string(),
            "this path is not planned for a Drill"
        );
    }

    #[test]
    fn a_tools_side_stays_as_far_off_walls_as_their_stock_and_the_round_at_their_foot_need() {
        use bedev_math::Portable;
        // Across the walls and up from the floor: the walls' plane at
        // nothing across, the floor's at nothing up, and the round about
        // the point `foot` from both. What the tool takes nearest them
        // is its side, its corner and its flat end.
        let outline = |end: End, aside: f64, tip: f64| {
            let c = end.corner;
            let up = (0..=40).map(move |k| [aside, tip + c + 0.1 * k as f64]);
            let round = (0..=90).map(move |k| {
                let (sin, cos) = (k as f64).to_radians().psin_cos();
                [aside + c - c * cos, tip + c - c * sin]
            });
            let along = (0..=40).map(move |k| [aside + c + 0.1 * k as f64, tip]);
            up.chain(round).chain(along)
        };
        // How much the least of the round a tool there leaves standing
        // is, measured from the round, or no number where it comes
        // nowhere under it.
        let on_round = |end: End, foot: f64, aside: f64, tip: f64| {
            outline(end, aside, tip)
                .filter(|p| p[0] < foot && p[1] < foot)
                .map(|p| foot - (foot - p[0]).phypot(foot - p[1]))
                .fold(f64::INFINITY, f64::min)
        };
        let lengths = [0.0, 0.2, 0.5, 1.0, 1.5, 3.0];
        let mut tight = 0;
        for foot in lengths {
            for corner in lengths {
                for wall in lengths {
                    for floor in lengths {
                        let end = End { r: 5.0, corner };
                        let aside = end.aside(foot, wall, floor);
                        let said = format!("{foot} {corner} {wall} {floor}: {aside}");
                        assert!(aside >= wall, "{said}");
                        let least = wall.min(floor);
                        let left = on_round(end, foot, aside, floor);
                        assert!(left >= least - 1e-9, "{said} leaves {left}");
                        // No farther than that needs: a little nearer,
                        // the tool is in the walls' stock or the round's.
                        if aside > wall {
                            let left = on_round(end, foot, aside - 1e-3, floor);
                            assert!(left < least, "{said} could be nearer");
                            tight += 1;
                        }
                        // With the same stock on both it is what one
                        // length for both gave, to the last bit.
                        if wall == floor {
                            assert_eq!(aside, wall + end.clears(foot, wall), "{said}");
                        }
                    }
                }
            }
        }
        assert!(tight > 100, "{tight}");
        // A tip no lower than the round is high leaves the side at the
        // walls' stock, whatever the corner.
        let sharp = End {
            r: 5.0,
            corner: 0.0,
        };
        assert_eq!(sharp.aside(1.0, 0.0, 1.0), 0.0);
        assert_eq!(sharp.aside(1.0, 0.25, 2.0), 0.25);
        // A sharp corner under the round stands off by what keeps its
        // point on the round grown by the lesser stock.
        assert_eq!(sharp.aside(1.0, 0.0, 0.0), 1.0);
        assert_eq!(sharp.aside(1.0, 0.5, 0.0), 1.0);
        assert!((sharp.aside(1.0, 0.0, 0.4) - 0.2).abs() < 1e-12);
    }

    #[test]
    fn choices_that_make_no_sense_are_refused() {
        let with = |change: fn(&mut Cutting)| {
            let mut how = HOW;
            change(&mut how);
            flat_radius(&endmill(6.0), &how).map(|(end, leave)| (end.r, leave))
        };
        assert_eq!(with(|_| {}), Ok((3.0, 0.0)));
        assert_eq!(with(|h| h.leave = Some(0.0)), Ok((3.0, 0.0)));
        assert_eq!(with(|h| h.leave = Some(0.25)), Ok((3.0, 0.25)));
        assert_eq!(with(|h| h.stepdown = 0.0), Err(OpsError::Stepdown));
        assert_eq!(with(|h| h.stepdown = -2.0), Err(OpsError::Stepdown));
        assert_eq!(with(|h| h.stepdown = f64::NAN), Err(OpsError::Stepdown));
        assert_eq!(
            with(|h| h.stepdown = f64::INFINITY),
            Err(OpsError::Stepdown)
        );
        assert_eq!(with(|h| h.leave = Some(-0.1)), Err(OpsError::Leave));
        assert_eq!(with(|h| h.leave = Some(f64::NAN)), Err(OpsError::Leave));
        assert_eq!(
            with(|h| h.leave = Some(f64::INFINITY)),
            Err(OpsError::Leave)
        );
        assert_eq!(with(|h| h.stepover = 0.0), Err(OpsError::Stepover));
        assert_eq!(with(|h| h.stepover = 6.5), Err(OpsError::Stepover));
        assert_eq!(with(|h| h.feed = -1.0), Err(OpsError::Feed));
        assert_eq!(with(|h| h.plunge = f64::NAN), Err(OpsError::Feed));
        assert_eq!(with(|h| h.lift = 0.0), Err(OpsError::Lift));
        assert_eq!(
            flat_radius(&Tool::new(Kind::Ballmill, 6.0), &HOW),
            Err(OpsError::Tool(Kind::Ballmill))
        );
        // A tool that goes down a hole is flat at its end as a solid,
        // and mills nothing.
        let tap = Tool {
            pitch: Some(1.0),
            hole_dia: Some(5.0),
            flute_len: Some(10.0),
            ..Tool::new(Kind::Tap, 6.0)
        };
        assert_eq!(flat_end(&tap).err(), Some(OpsError::Tool(Kind::Tap)));
        for kind in [Kind::Reamer, Kind::BoringBar] {
            let tool = Tool {
                flute_len: Some(10.0),
                ..Tool::new(kind, 6.0)
            };
            assert_eq!(flat_end(&tool).err(), Some(OpsError::Tool(kind)));
        }
        // So is a drill that states no point, and it mills as little as
        // one that states it.
        let pointed = Tool {
            point: Some(118.0),
            flute_len: Some(10.0),
            ..Tool::new(Kind::Drill, 6.0)
        };
        for drill in [Tool::new(Kind::Drill, 6.0), pointed] {
            assert_eq!(flat_end(&drill).err(), Some(OpsError::Tool(Kind::Drill)));
        }
        assert!(matches!(
            flat_radius(&endmill(-6.0), &HOW),
            Err(OpsError::BadTool(_))
        ));
    }
}
