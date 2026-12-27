//! A machine as data, and G-code written for it from poses.
//!
//! A machine is a chain of joints, the direction its spindle holds the
//! tool along, and a table of the words its control reads. Nothing here
//! names a machine or a control: what one needs is said in that data.
//!
//! [`emit`] turns paths into a program. Each pose becomes joint values by
//! inverse kinematics, the values are written with the machine's words,
//! and the text is then read back with the same words, turned into poses
//! again by forward kinematics and compared with the paths. A program
//! that does not read back to the poses it was written from is refused.
//!
//! Where the machine's words have an arc, the chords of a path that lie
//! on one are written as that arc. The paths are not changed: an arc is
//! read back as where it goes and held against the poses it stands for.
//!
//! Where a path's axis turns as the tool moves, the joints that turn
//! follow it from pose to pose, and each such move is written in as many
//! lines as keep the tool, from its tip up to where it stops cutting,
//! near where the path means it between its poses, each fed in inverse
//! time.
//!
//! A program is given with how long each of its paths takes, a
//! [`PathTime`], from the moves it is written with and the rates the
//! machine states. What the machine does not state is not known, and no
//! rate is assumed. It is given too with how long each step of each
//! path takes, a [`StepTimes`], which a path's time is the sums of, and
//! with where each step takes each joint as the program writes it, a
//! [`StepJoints`].

mod arcs;
#[cfg(test)]
mod called_tests;
#[cfg(test)]
mod cycle_tests;
mod cycles;
#[cfg(test)]
mod ending_tests;
#[cfg(test)]
mod hole_tests;
mod orbit;
#[cfg(test)]
mod orbit_tests;
mod program;
#[cfg(test)]
mod reach_tests;
#[cfg(test)]
mod restate_tests;
#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod time_tests;
#[cfg(test)]
mod travel_tests;
#[cfg(test)]
mod turn_tests;
mod turning;
#[cfg(test)]
mod turning_tests;
#[cfg(test)]
mod unit_tests;
mod words;

use std::fmt;

use bedev_math::{Portable, P3, V3};
use bedev_path::Pose;

pub use arcs::Arc;
pub use cycles::Cycles;
pub use orbit::{Orbit, Reposition, Repositions};
pub use program::{
    clock, emit, emit_lines, emit_lines_in, emit_reached_in, emit_said_in, read, read_lines,
    Differs, EmitError, Emitted, Fault, JointValue, LeftOut, Lines, Move, Moved, PathTime, Rapid,
    Reached, ReadError, Restate, Run, Says, Section, SectionLines, Shift, StepJoints, StepTime,
    StepTimes, Time, ToolChange,
};
pub use words::{
    ArcPlane, Arcs, Brake, Centre, Comment, Held, Turning, Unit, Wearing, Words, Writes,
};

/// How far a direction may be from unit length, and two directions from
/// the same.
const DIR_EPS: f64 = 1e-9;

/// What a joint moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carried {
    /// The spindle and the tool in it.
    Tool,
    /// The table and the part on it.
    Part,
}

/// One joint of a machine.
#[derive(Debug, Clone, PartialEq)]
pub enum Joint {
    /// A slide. A value of `v` moves what it carries `v` millimetres
    /// along the unit `direction`, in the machine's frame.
    Linear {
        /// The word the control knows this joint's value by.
        word: String,
        carries: Carried,
        direction: V3,
        /// The least and greatest values the joint reaches.
        min: f64,
        max: f64,
    },
    /// A turn. A value of `v` turns what it carries `v` degrees about the
    /// line through `through` along the unit `axis`, in the machine's
    /// frame, the way a right-handed screw turns to go along `axis`.
    Rotary {
        /// The word the control knows this joint's value by.
        word: String,
        carries: Carried,
        axis: V3,
        through: P3,
        /// The least and greatest values the joint reaches.
        min: f64,
        max: f64,
    },
}

impl Joint {
    /// The word the control knows this joint's value by.
    pub fn word(&self) -> &str {
        match self {
            Joint::Linear { word, .. } | Joint::Rotary { word, .. } => word,
        }
    }

    /// How far the joint's value can change, end to end.
    pub fn travel(&self) -> f64 {
        match self {
            Joint::Linear { min, max, .. } | Joint::Rotary { min, max, .. } => max - min,
        }
    }

    /// What the joint moves.
    pub fn carries(&self) -> Carried {
        match self {
            Joint::Linear { carries, .. } | Joint::Rotary { carries, .. } => *carries,
        }
    }

    /// Whether the joint turns what it carries.
    pub fn turns(&self) -> bool {
        matches!(self, Joint::Rotary { .. })
    }

    /// How the tool's tip moves in the machine's frame, seen from what
    /// the part is fixed to, for each unit of a slide's value. Nothing
    /// for a joint that turns.
    fn tip_moves(&self) -> V3 {
        match self {
            Joint::Linear {
                carries: Carried::Tool,
                direction,
                ..
            } => *direction,
            Joint::Linear {
                carries: Carried::Part,
                direction,
                ..
            } => -*direction,
            Joint::Rotary { .. } => V3::new(0.0, 0.0, 0.0),
        }
    }
}

/// A machine: its joints, the way its spindle points and its words.
///
/// A setup's frame is the machine's frame moved to the setup's origin,
/// with every joint at nothing: there the tool's tip is at the origin and
/// the two frames' directions are the same. The slides are brought there
/// at the machine, as a work offset. A joint that turns is not: its value
/// is its own, and where its line lies from the setup is said by where
/// the setup's origin is in the machine's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    /// The joints, from the machine's base outward.
    pub joints: Vec<Joint>,
    /// The unit direction from the tool's tip toward the spindle.
    pub spindle: V3,
    pub words: Words,
    /// The fingerprint of the text the machine was read from, which a
    /// program says so that it can be traced to that text. `None` for a
    /// machine that was not read from a text.
    pub fingerprint: Option<u64>,
}

/// Why a machine's data does not describe a machine this crate can write
/// for.
#[derive(Debug, Clone, PartialEq)]
pub enum MachineError {
    /// The spindle's direction is not of unit length.
    Spindle,
    /// The joint with this word has a direction that is not of unit
    /// length, a point that is not finite, or limits that are not a least
    /// and a greater value.
    Joint(String),
    /// The joints are not three slides that between them reach every
    /// point, with two joints that turn, one or none.
    Chain,
    /// The joint with this word turns the tool, has a slide that carries
    /// the part riding on it, or is the first joint that turns and turns
    /// about the spindle's own direction.
    Rotary(String),
    /// The joint with this word turns about the direction the joint that
    /// turns before it turns about, so the two lean the tool one way.
    SameTurn(String),
    /// A word is empty, does not begin with a letter, or holds a digit, a
    /// sign, a point or a space.
    Word(String),
    /// One word is the start of another, so a line could be read two
    /// ways.
    Words(String, String),
    /// The first line that stops a program for the part to be moved is
    /// also the first that readies a tool or that ends a program, so a
    /// program could be read two ways.
    SetupChange(String),
    /// More decimal places than a number keeps.
    Decimals,
    /// No work offset is listed, or one is listed twice or is empty.
    Offsets,
    /// A line of the table begins with a word that moves the tool.
    LineMoves(String),
    /// A line of the table holds a blank this crate does not fill, two
    /// blanks with nothing between them, or a blank where none may be.
    Blank(String),
    /// The lines that ready a tool do not hold this blank, so a program
    /// could not say it.
    Missing(&'static str),
    /// How far an arc may lie from the poses is not a length above
    /// nothing.
    ArcWithin,
    /// How far apart an arc's two ends may be in their distance from its
    /// centre is not a length of nothing or more.
    ArcEnds,
    /// The most one line goes round is not above nothing and no more
    /// than a full circle.
    ArcLargest,
    /// The plane of these two words is not spanned by two different
    /// slides of the machine, or is listed twice.
    ArcPlane(String, String),
    /// No plane is listed for arcs, or of several planes one has no line
    /// that chooses it.
    ArcPlanes,
    /// A unit the machine's programs may be written in is stated twice,
    /// has no word or another unit's, or no line that begins every
    /// program holds `{units}` for the word to stand in.
    Units,
    /// Programs are to end with the joint of this word at a value, and it
    /// is no joint that turns, is named twice, or the value is not within
    /// its limits.
    EndAt(String),
    /// The slides are said to stand at a value of the joint of this word
    /// while the part turns, and it is no slide, is named twice, or the
    /// value is not within its limits.
    OrbitAt(String),
    /// A brake is stated for the joint of this word, and it is no joint
    /// that turns, is stated twice, or has no line that clamps it or none
    /// that releases it.
    Brake(String),
    /// A line that clamps or releases a brake is also the first line of
    /// another of the table's kinds, or of the brake's other kind, so a
    /// program could be read two ways.
    BrakeLine(String),
    /// How far the tip may stray while the joints that turn move is not
    /// a length above nothing.
    TurnWithin,
    /// A most rate is stated for the joint of this word, and it is no
    /// joint that turns, is stated twice, or is not above nothing.
    TurnRate(String),
    /// A rapid rate is stated for this word, and it is no joint, is
    /// stated twice or is not above nothing; or rates are stated and the
    /// joint of this word has none.
    RapidRate(String),
    /// A rapid acceleration is stated for this word, and it is no joint,
    /// is stated twice or is not above nothing; or one is stated on a
    /// machine that states no rapid rates.
    RapidAcceleration(String),
    /// The time a tool change takes is not a number of seconds, nothing
    /// or more.
    ToolChangeTime,
    /// The way a comment is written cannot be written with or told from
    /// another line.
    Comment,
    /// This line of the table is written as a comment is, and would be
    /// left out when a program is read.
    CommentLine(String),
    /// The line a wait is written with does not hold `{seconds}` or
    /// `{milliseconds}` once, after something that is no move.
    Dwell,
    /// This line of a cycle cannot be written with and told from the
    /// others: it lacks a blank, holds one it has no place for or one
    /// twice, begins with a blank, begins as another line of a cycle or
    /// the line a wait is written with does, or is a move.
    Cycle(String),
    /// Cycles are stated, and the machine has not one slide alone along
    /// its spindle and another across it.
    CycleSlide,
    /// These words for wear compensation cannot be written on a move's
    /// line and told from its other words: they are nothing, begin or
    /// end with a space, hold a blank that is not `{tool}`, or begin as
    /// a move, a joint's value or the other words for it do.
    Wear(String),
    /// The least length of a move wear compensation comes on or goes
    /// off during is not a length more than nothing.
    WearLead,
    /// Words for wear compensation are stated, and no plane for arcs:
    /// nothing says which plane the control shifts the tool in.
    WearPlane,
}

impl fmt::Display for MachineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MachineError::Spindle => write!(f, "the spindle's direction must be of unit length"),
            MachineError::Units => write!(
                f,
                "a machine that states the units of its programs states each once, with a word of its own, and has a `start` line that holds {{units}}"
            ),
            MachineError::Joint(word) => write!(
                f,
                "joint {word} needs a direction of unit length and a least limit below its greatest"
            ),
            MachineError::Chain => write!(
                f,
                "the machine needs three slides that between them reach every point, and may have one or two joints that turn"
            ),
            MachineError::Rotary(word) => write!(
                f,
                "joint {word} must turn the part, with no slide that carries the part after it, and the first joint that turns must not turn about the spindle's direction"
            ),
            MachineError::SameTurn(word) => write!(
                f,
                "joint {word} turns about the same direction as the joint that turns before it"
            ),
            MachineError::Word(word) => write!(
                f,
                "`{word}` is not a word: it must begin with a letter and hold no digit, sign, point or space"
            ),
            MachineError::Words(a, b) => {
                write!(f, "the word `{a}` is the start of the word `{b}`")
            }
            MachineError::SetupChange(line) => write!(
                f,
                "the line `{line}` both stops for the part to be moved and begins what readies a tool or ends a program"
            ),
            MachineError::Decimals => write!(f, "no more than nine decimal places are written"),
            MachineError::Offsets => write!(
                f,
                "the work offsets must be at least one word, none empty and none twice"
            ),
            MachineError::LineMoves(line) => write!(
                f,
                "the line `{line}` begins with a word that moves the tool"
            ),
            MachineError::Blank(line) => {
                write!(f, "the line `{line}` holds a blank that cannot be filled")
            }
            MachineError::Missing(blank) => write!(
                f,
                "the lines that ready a tool never say {{{blank}}}"
            ),
            MachineError::ArcWithin => write!(
                f,
                "how far an arc may lie from the poses must be a length above nothing"
            ),
            MachineError::ArcEnds => write!(
                f,
                "how far apart an arc's two ends may be in their distance from its centre must be a length of nothing or more"
            ),
            MachineError::ArcLargest => write!(
                f,
                "the most one line goes round must be above nothing and no more than 360 degrees"
            ),
            MachineError::ArcPlane(a, b) => write!(
                f,
                "the plane of {a} and {b} must be of two different slides and listed once"
            ),
            MachineError::ArcPlanes => write!(
                f,
                "arcs need a plane, and of several planes each needs a line that chooses it"
            ),
            MachineError::EndAt(word) => write!(
                f,
                "a program may end with {word} at a value only if {word} is a joint that turns, named once, and the value is within its limits"
            ),
            MachineError::OrbitAt(word) => write!(
                f,
                "{word} may stand at a value while the part turns only if {word} is a slide, named once, and the value is within its limits"
            ),
            MachineError::Brake(word) => write!(
                f,
                "a brake is stated only for a joint that turns, with lines that clamp it and lines that release it, and {word} is not so"
            ),
            MachineError::BrakeLine(line) => write!(
                f,
                "the line `{line}` that clamps or releases a brake is also the first of other lines, so a program could be read two ways"
            ),
            MachineError::TurnWithin => write!(
                f,
                "how far the tip may stray while the part turns must be a length above nothing"
            ),
            MachineError::Comment => write!(
                f,
                "a comment must begin with something that is not a space, hold no brace at either end, and have room for at least one character in its longest line"
            ),
            MachineError::CommentLine(line) => write!(
                f,
                "the line `{line}` is written as a comment is, and a comment is left out when a program is read"
            ),
            MachineError::TurnRate(word) => write!(
                f,
                "a most rate is stated once for a joint that turns, in degrees a minute above nothing, and {word} is not so"
            ),
            MachineError::RapidRate(word) => write!(
                f,
                "a rapid rate is stated once for each joint, above nothing, or for none, and {word} is not so"
            ),
            MachineError::RapidAcceleration(word) => write!(
                f,
                "a rapid acceleration is stated once for a joint, above nothing, on a machine that states its rapid rates, and {word} is not so"
            ),
            MachineError::ToolChangeTime => write!(
                f,
                "the time a tool change takes must be seconds, nothing or more"
            ),
            MachineError::Dwell => write!(
                f,
                "the line a wait is written with holds {{seconds}} or {{milliseconds}} once, after something that is no move"
            ),
            MachineError::Cycle(line) => write!(
                f,
                "`{line}` cannot be written with and told from the other lines of the cycles: a cycle's line begins with its own words and holds {{bottom}} and {{clear}}, its feed unless `cycle_feed` says it, the blanks of its own kind and no other's, and {{hole}} only where no `cycle_modal` is stated; and a cycle that goes on after its line needs `cycle_cancel`"
            ),
            MachineError::CycleSlide => write!(
                f,
                "a cycle goes down one slide along the spindle and across with another, and the machine has not both"
            ),
            MachineError::Wear(text) => write!(
                f,
                "`{text}` cannot be written on a move's line for wear compensation and told from its other words: it is words that begin with one of its own, and may hold {{tool}}"
            ),
            MachineError::WearLead => write!(
                f,
                "the least length of a move wear compensation comes on or goes off during must be more than nothing"
            ),
            MachineError::WearPlane => write!(
                f,
                "words for wear compensation are stated and no `arc_plane`, so nothing says which plane the tool is shifted in"
            ),
        }
    }
}

impl std::error::Error for MachineError {}

/// A point measured in a unit that is `per` millimetres.
pub(crate) fn scaled(p: P3, per: f64) -> P3 {
    P3::new(p.x / per, p.y / per, p.z / per)
}

fn is_unit(v: V3) -> bool {
    let len = v.length();
    len.is_finite() && (len - 1.0).abs() <= DIR_EPS
}

/// `v` turned `degrees` about the unit direction `n`, the way a
/// right-handed screw turns to go along `n`.
fn turned(v: V3, n: V3, degrees: f64) -> V3 {
    let (sin, cos) = degrees.to_radians().psin_cos();
    v * cos + n.cross(v) * sin + n * (n.dot(v) * (1.0 - cos))
}

/// How far a direction may lean from the line of the second joint that
/// turns and still be along it, where that joint's value does not change
/// the direction.
const FREE_EPS: f64 = DIR_EPS / 4.0;

/// How many degrees apart two ways of turning to one axis may move and
/// still move as far.
const TIE_EPS: f64 = 1e-6;

/// The part of `v` that lies across the unit direction `n`.
fn across(n: V3, v: V3) -> V3 {
    v - n * n.dot(v)
}

/// The degrees `from` is turned about the unit direction `n` to lie
/// along `to`, seen across `n`.
fn about(n: V3, from: V3, to: V3) -> f64 {
    let (from, to) = (across(n, from), across(n, to));
    n.dot(from.cross(to)).patan2(from.dot(to)).to_degrees()
}

/// A joint of a machine that turns, as the kinematics use it.
#[derive(Clone, Copy)]
struct Turn {
    /// Which joint it is.
    joint: usize,
    axis: V3,
    through: P3,
    min: f64,
    max: f64,
}

impl Machine {
    /// Whether the data describes a machine a program can be written for.
    pub fn check(&self) -> Result<(), MachineError> {
        if !is_unit(self.spindle) {
            return Err(MachineError::Spindle);
        }
        for joint in &self.joints {
            let (along, placed, min, max) = match joint {
                Joint::Linear {
                    direction,
                    min,
                    max,
                    ..
                } => (direction, true, min, max),
                Joint::Rotary {
                    axis,
                    through,
                    min,
                    max,
                    ..
                } => (
                    axis,
                    through.x.is_finite() && through.y.is_finite() && through.z.is_finite(),
                    min,
                    max,
                ),
            };
            if !(is_unit(*along) && placed && min.is_finite() && max.is_finite() && min < max) {
                return Err(MachineError::Joint(joint.word().to_string()));
            }
        }
        let slides = self.joints.iter().filter(|j| !j.turns()).count();
        let turns: Vec<Turn> = self.turns().collect();
        if slides != 3 || turns.len() > 2 || self.spread().abs() <= DIR_EPS {
            return Err(MachineError::Chain);
        }
        for (at, turn) in turns.iter().enumerate() {
            let joint = &self.joints[turn.joint];
            // A slide that rides on a turn would move the part a way that
            // changes as it turns.
            let ridden = self.joints[turn.joint + 1..]
                .iter()
                .any(|j| !j.turns() && j.carries() == Carried::Part);
            // The first turn's line stays where it is, so turning about
            // the spindle there never leans the tool.
            let spins = at == 0 && turn.axis.dot(self.spindle).abs() >= 1.0 - DIR_EPS;
            if joint.carries() == Carried::Tool || spins || ridden {
                return Err(MachineError::Rotary(joint.word().to_string()));
            }
            if at > 0 && turn.axis.dot(turns[0].axis).abs() >= 1.0 - DIR_EPS {
                return Err(MachineError::SameTurn(joint.word().to_string()));
            }
        }
        for (i, (word, value)) in self.words.end_at.iter().enumerate() {
            let within = self.joints.iter().any(|j| match j {
                Joint::Rotary {
                    word: w, min, max, ..
                } => w == word && value.is_finite() && min <= value && value <= max,
                Joint::Linear { .. } => false,
            });
            let twice = self.words.end_at[..i].iter().any(|(w, _)| w == word);
            if !within || twice {
                return Err(MachineError::EndAt(word.clone()));
            }
        }
        for (i, (word, value)) in self.words.orbit_at.iter().enumerate() {
            let within = self.joints.iter().any(|j| match j {
                Joint::Linear {
                    word: w, min, max, ..
                } => w == word && value.is_finite() && min <= value && value <= max,
                Joint::Rotary { .. } => false,
            });
            let twice = self.words.orbit_at[..i].iter().any(|(w, _)| w == word);
            if !within || twice {
                return Err(MachineError::OrbitAt(word.clone()));
            }
        }
        for (i, brake) in self.words.brakes.iter().enumerate() {
            let turns = self
                .joints
                .iter()
                .any(|j| j.turns() && j.word() == brake.joint);
            let twice = self.words.brakes[..i]
                .iter()
                .any(|b| b.joint == brake.joint);
            if !turns || twice || brake.clamp.is_empty() || brake.release.is_empty() {
                return Err(MachineError::Brake(brake.joint.clone()));
            }
        }
        let rates = self.words.turning.iter().flat_map(|t| &t.rates);
        for (i, (word, rate)) in rates.clone().enumerate() {
            let turns = self.joints.iter().any(|j| j.turns() && j.word() == word);
            let twice = rates.clone().take(i).any(|(w, _)| w == word);
            if !turns || twice || !(rate.is_finite() && *rate > 0.0) {
                return Err(MachineError::TurnRate(word.clone()));
            }
        }
        let rapids = &self.words.rapid_rates;
        for (i, (word, rate)) in rapids.iter().enumerate() {
            let joint = self.joints.iter().any(|j| j.word() == word);
            let twice = rapids[..i].iter().any(|(w, _)| w == word);
            if !joint || twice || !(rate.is_finite() && *rate > 0.0) {
                return Err(MachineError::RapidRate(word.clone()));
            }
        }
        if !rapids.is_empty() {
            let rated = |j: &&Joint| rapids.iter().any(|(w, _)| w == j.word());
            if let Some(without) = self.joints.iter().find(|j| !rated(j)) {
                return Err(MachineError::RapidRate(without.word().to_string()));
            }
        }
        let gains = &self.words.rapid_accelerations;
        for (i, (word, gain)) in gains.iter().enumerate() {
            let joint = self.joints.iter().any(|j| j.word() == word);
            let twice = gains[..i].iter().any(|(w, _)| w == word);
            if !joint || twice || rapids.is_empty() || !(gain.is_finite() && *gain > 0.0) {
                return Err(MachineError::RapidAcceleration(word.clone()));
            }
        }
        if let Some(seconds) = self.words.tool_change_time {
            if !(seconds.is_finite() && seconds >= 0.0) {
                return Err(MachineError::ToolChangeTime);
            }
        }
        let words: Vec<&str> = self.joints.iter().map(Joint::word).collect();
        let slides: Vec<&str> = self
            .joints
            .iter()
            .filter(|j| !j.turns())
            .map(Joint::word)
            .collect();
        self.words.check(&words, &slides)?;
        self.check_cycles()
    }

    /// The same machine measured in one of the units its programs may be
    /// written in, as a machine that states no units: every length of
    /// it in that unit, the unit's decimals, and the unit's word in the
    /// lines every program begins with. A program for it, from paths in
    /// that unit, is the program in that unit.
    pub(crate) fn in_unit(&self, writes: &Writes) -> Machine {
        let per = writes.unit.mm();
        let joints = self.joints.iter().cloned().map(|joint| match joint {
            Joint::Linear {
                word,
                carries,
                direction,
                min,
                max,
            } => Joint::Linear {
                word,
                carries,
                direction,
                min: min / per,
                max: max / per,
            },
            Joint::Rotary {
                word,
                carries,
                axis,
                through,
                min,
                max,
            } => Joint::Rotary {
                word,
                carries,
                axis,
                through: scaled(through, per),
                min,
                max,
            },
        });
        let mut words = self.words.clone();
        words.decimals = writes.decimals;
        words.speed_decimals = writes.speed_decimals;
        words.feed_decimals = writes.feed_decimals;
        words.start = self.words.start_in(writes);
        words.writes = Vec::new();
        if let Some(arcs) = &mut words.arcs {
            arcs.within /= per;
            if let Some(ends) = &mut arcs.ends {
                *ends /= per;
            }
        }
        if let Some(turning) = &mut words.turning {
            turning.within /= per;
        }
        if let Some(lead) = words.wear.as_mut().and_then(|w| w.lead.as_mut()) {
            *lead /= per;
        }
        for (_, value) in &mut words.orbit_at {
            *value /= per;
        }
        let rapids = words.rapid_rates.iter_mut();
        for (word, rate) in rapids.chain(&mut words.rapid_accelerations) {
            if self.joints.iter().any(|j| !j.turns() && j.word() == word) {
                *rate /= per;
            }
        }
        Machine {
            joints: joints.collect(),
            spindle: self.spindle,
            words,
            fingerprint: self.fingerprint,
        }
    }

    /// The line that takes the joints to where every program ends, after
    /// the last path's stop: a move that does not cut, with the joints
    /// that end at a value in the joints' order. `None` on a machine
    /// whose programs end wherever the last path left them.
    pub(crate) fn ending(&self) -> Option<String> {
        let words = &self.words;
        if words.end_at.is_empty() {
            return None;
        }
        let at: String = self
            .joints
            .iter()
            .filter_map(|joint| {
                let (word, value) = words.end_at.iter().find(|(w, _)| w == joint.word())?;
                Some(format!(" {word}{}", words.number(*value)))
            })
            .collect();
        Some(format!("{}{at}", words.rapid))
    }

    /// How fast each joint moves in a move that does not cut, in the
    /// joints' order: a slide's in the unit of the machine's lengths a
    /// minute, and that of a joint that turns in degrees a minute. `None`
    /// on a machine that does not say.
    pub(crate) fn rapid_rates(&self) -> Option<Vec<f64>> {
        let rate = |joint: &Joint| {
            let stated = self.words.rapid_rates.iter();
            stated.clone().find(|(w, _)| w == joint.word()).map(|r| r.1)
        };
        self.joints.iter().map(rate).collect()
    }

    /// How each joint moves in a move that does not cut, in the joints'
    /// order: what [`Machine::rapid_rates`] gives for it, with how fast
    /// it gains and loses speed where the machine says. `None` on a
    /// machine that states no rapid rates.
    pub(crate) fn rapids(&self) -> Option<Vec<Rapid>> {
        let rates = self.rapid_rates()?;
        let gain = |joint: &Joint| {
            let stated = self.words.rapid_accelerations.iter();
            stated.clone().find(|(w, _)| w == joint.word()).map(|a| a.1)
        };
        let rapid = |(joint, rate)| Rapid {
            rate,
            acceleration: gain(joint),
        };
        Some(self.joints.iter().zip(rates).map(rapid).collect())
    }

    /// A rate and an acceleration that no straight move without cutting
    /// is slower than, whichever way it goes while no joint turns: the
    /// least rapid rate of the slides, and the least acceleration of
    /// those that state one. A move of some length takes no longer than
    /// one slide would going that length so. `None` on a machine that
    /// states no rapid rates, that has no slide, or whose slides do not
    /// stand square to one another, where a slide may go farther than
    /// the tool does.
    pub fn slowest_slide(&self) -> Option<Rapid> {
        let rapids = self.rapids()?;
        let slides = || self.joints.iter().zip(&rapids).filter(|(j, _)| !j.turns());
        let ways: Vec<V3> = slides().map(|(j, _)| j.tip_moves()).collect();
        let square = (0..ways.len()).all(|i| (0..i).all(|j| ways[i].dot(ways[j]).abs() <= DIR_EPS));
        let least = |a: f64, b: f64| a.min(b);
        let rate = slides().map(|(_, r)| r.rate).reduce(least)?;
        let acceleration = slides().filter_map(|(_, r)| r.acceleration).reduce(least);
        square.then_some(Rapid { rate, acceleration })
    }

    /// The brakes the machine states, each with which of its joints it
    /// holds, in the joints' order.
    pub(crate) fn brakes(&self) -> Vec<(usize, &Brake)> {
        self.joints
            .iter()
            .enumerate()
            .filter_map(|(j, joint)| {
                let brake = self.words.brakes.iter().find(|b| b.joint == joint.word())?;
                Some((j, brake))
            })
            .collect()
    }

    /// The joints that turn, from the machine's base outward.
    fn turns(&self) -> impl Iterator<Item = Turn> + '_ {
        self.joints
            .iter()
            .enumerate()
            .filter_map(|(joint, j)| match j {
                Joint::Rotary {
                    axis,
                    through,
                    min,
                    max,
                    ..
                } => Some(Turn {
                    joint,
                    axis: *axis,
                    through: *through,
                    min: *min,
                    max: *max,
                }),
                Joint::Linear { .. } => None,
            })
    }

    /// The three ways the slides move the tip, once the chain is known
    /// to hold three.
    fn tip_moves(&self) -> [V3; 3] {
        let mut slides = self.joints.iter().filter(|j| !j.turns());
        [0, 1, 2].map(|_| {
            slides
                .next()
                .map_or(V3::new(0.0, 0.0, 0.0), Joint::tip_moves)
        })
    }

    /// The volume the three ways the slides move the tip span: nothing
    /// when they lie in one plane.
    fn spread(&self) -> f64 {
        let c = self.tip_moves();
        c[0].dot(c[1].cross(c[2]))
    }

    /// Forward kinematics: the pose the tool has, in the frame of a setup
    /// whose origin is at `origin` in the machine's frame, with the
    /// joints at these values. One value for each joint, in the joints'
    /// order, on a machine that passes [`Machine::check`].
    ///
    /// Each joint that turns carries the ones after it: its line is where
    /// it is with every joint at nothing, and is turned with the joints
    /// before it.
    pub fn pose(&self, values: &[f64], origin: P3) -> Pose {
        // Where the slides put the tip, from the setup's origin, before
        // the part is turned.
        let slid = self
            .joints
            .iter()
            .zip(values)
            .fold(V3::new(0.0, 0.0, 0.0), |at, (joint, v)| {
                at + joint.tip_moves() * *v
            });
        // Seen from the part, the tool turns the other way, by the turn
        // nearest the base first.
        let (mut tip, mut axis) = (slid, self.spindle);
        for turn in self.turns() {
            let back = -values[turn.joint];
            let centre = turn.through - origin;
            tip = centre + turned(tip - centre, turn.axis, back);
            axis = turned(axis, turn.axis, back);
        }
        Pose {
            tip: P3::ORIGIN + tip,
            axis,
        }
    }

    /// Inverse kinematics: the joint values that put the tool at a pose
    /// in the frame of a setup whose origin is at `origin` in the
    /// machine's frame, on a machine that passes [`Machine::check`].
    /// `None` when the pose stands along an axis the machine cannot hold
    /// the tool along, within its joints' limits.
    ///
    /// Where the joints that turn could be at more than one set of
    /// values, the one nearest every joint at nothing is given, as
    /// [`Machine::values_near`] chooses it.
    pub fn values(&self, pose: &Pose, origin: P3) -> Option<Vec<f64>> {
        self.values_near(pose, origin, &[])
    }

    /// The joint values [`Machine::values`] gives, with the joints that
    /// turn as near as they can be to their values in `near`, one for
    /// each joint in the joints' order. A joint `near` holds no value for
    /// is kept near nothing.
    ///
    /// Each joint that turns is at the value a whole number of turns from
    /// the one it needs that is nearest its own value in `near`. Of the
    /// two ways two joints can turn the tool to one axis, the one whose
    /// values together move least from `near` is taken, and of two as
    /// near, to a millionth of a degree, the one whose first value is
    /// greater, then the one whose second is. Where the axis lies along the second joint's line, that
    /// joint does not change it and is kept at its value in `near`, or at
    /// the limit nearest it.
    pub fn values_near(&self, pose: &Pose, origin: P3, near: &[f64]) -> Option<Vec<f64>> {
        self.ways(pose, origin, near).into_iter().next()
    }

    /// Every set of joint values that puts the tool at a pose, one for
    /// each way the joints that turn can bring its axis to the spindle,
    /// each joint a whole number of turns from what it needs nearest its
    /// value in `near`. The one [`Machine::values_near`] gives is first.
    /// Empty where the machine cannot hold the tool along the axis.
    pub(crate) fn ways(&self, pose: &Pose, origin: P3, near: &[f64]) -> Vec<Vec<f64>> {
        let turns: Vec<Turn> = self.turns().collect();
        let near = |turn: &Turn| near.get(turn.joint).copied().unwrap_or(0.0);
        let ways: Vec<Vec<f64>> = match turns.as_slice() {
            [] => {
                if (pose.axis - self.spindle).length() > DIR_EPS {
                    return Vec::new();
                }
                vec![Vec::new()]
            }
            [turn] => {
                let n = turn.axis;
                let whole = about(n, pose.axis, self.spindle);
                if (turned(pose.axis, n, whole) - self.spindle).length() > DIR_EPS {
                    return Vec::new();
                }
                within(whole, turn.min, turn.max, near(turn))
                    .into_iter()
                    .map(|one| vec![one])
                    .collect()
            }
            [first, second] => self.two_angles(first, second, pose.axis, near(first), near(second)),
            _ => return Vec::new(),
        };
        ways.into_iter()
            .map(|angles| self.with_slides(pose, origin, &turns, &angles))
            .collect()
    }

    /// Every joint's value, where the joints that turn are at `angles`
    /// and the slides put the tip at the pose's.
    fn with_slides(&self, pose: &Pose, origin: P3, turns: &[Turn], angles: &[f64]) -> Vec<f64> {
        let tip = pose.tip - P3::ORIGIN;
        // The tip is turned back by the turn farthest from the base first.
        let mut slid = tip;
        for (turn, value) in turns.iter().zip(angles).rev() {
            let centre = turn.through - origin;
            slid = centre + turned(slid - centre, turn.axis, *value);
        }
        let c = self.tip_moves();
        let spread = self.spread();
        let mut slides = [
            slid.dot(c[1].cross(c[2])) / spread,
            slid.dot(c[2].cross(c[0])) / spread,
            slid.dot(c[0].cross(c[1])) / spread,
        ]
        .into_iter();
        (0..self.joints.len())
            .map(|j| match turns.iter().position(|t| t.joint == j) {
                Some(at) => angles[at],
                None => slides.next().unwrap_or(0.0),
            })
            .collect()
    }

    /// The values of two joints that turn, the second carried by the
    /// first, that bring `axis` in the part's frame to the spindle, one
    /// pair for each way within their limits, the one
    /// [`Machine::values_near`] chooses first.
    fn two_angles(
        &self,
        first: &Turn,
        second: &Turn,
        axis: V3,
        near_first: f64,
        near_second: f64,
    ) -> Vec<Vec<f64>> {
        let (n1, n2, spindle) = (first.axis, second.axis, self.spindle);
        // The spindle turned back by the first joint is the axis turned
        // by the second: one direction, at the spindle's height along the
        // first line. As the second turns, the axis's height along that
        // line is `level + p cos + q sin`, which is the spindle's at two
        // values, one, or none. Each is a way the two can turn, the
        // second's value left free where the axis lies along its line.
        let flat = across(n2, axis);
        let ways: Vec<(f64, Option<f64>)> = if flat.length() <= FREE_EPS {
            vec![(about(n1, axis, spindle), None)]
        } else {
            let level = n1.dot(n2) * n2.dot(axis);
            let (p, q) = (n1.dot(flat), n1.dot(n2.cross(flat)));
            let ratio = (n1.dot(spindle) - level) / p.phypot(q);
            if ratio.abs() > 1.0 + DIR_EPS {
                return Vec::new();
            }
            let toward = q.patan2(p).to_degrees();
            let off = ratio.clamp(-1.0, 1.0).pacos().to_degrees();
            [toward + off, toward - off]
                .into_iter()
                .map(|two| {
                    let between = turned(axis, n2, two);
                    (about(n1, between, spindle), Some(two))
                })
                .collect()
        };
        let mut best: Option<(f64, f64, f64)> = None;
        let mut found = Vec::new();
        for (one, two) in ways {
            let Some(one) = within(one, first.min, first.max, near_first) else {
                continue;
            };
            let two = match two {
                Some(two) => match within(two, second.min, second.max, near_second) {
                    Some(two) => two,
                    None => continue,
                },
                None => near_second.clamp(second.min, second.max),
            };
            let reached = turned(turned(spindle, n1, -one), n2, -two);
            if (reached - axis).length() > DIR_EPS {
                continue;
            }
            found.push(vec![one, two]);
            let moves = (one - near_first).abs() + (two - near_second).abs();
            // Two ways within a sliver of a degree of each other move as
            // far, whatever the last digits of their values say.
            let better = best.is_none_or(|(least, b1, b2)| {
                let level = (moves - least).abs() <= TIE_EPS;
                (!level && moves < least) || (level && (one > b1 || (one == b1 && two > b2)))
            });
            if better {
                best = Some((moves, one, two));
            }
        }
        let Some((_, one, two)) = best else {
            return Vec::new();
        };
        let best = vec![one, two];
        let others = found.into_iter().filter(|way| *way != best);
        std::iter::once(best.clone()).chain(others).collect()
    }

    /// How far each joint's value as the machine counts it lies from
    /// its value in a program, in the joints' order, for a setup whose
    /// origin is at `origin` in the machine's frame and a tool whose tip
    /// is `gauge` from the spindle's gauge line.
    ///
    /// The machine's frame is the one the slides' own values are counted
    /// in: with every slide at nothing the spindle's gauge line is at
    /// its origin. A program's values put the tip at the setup's origin
    /// when they are nothing, so the two differ by where that origin is
    /// and, along the spindle, by the tool's length. A joint that turns
    /// has one value. `None` for a slide that moves the tool along the
    /// spindle at all where the tool's length is not known.
    pub(crate) fn past_offset(&self, origin: P3, gauge: Option<f64>) -> Vec<Option<f64>> {
        let c = self.tip_moves();
        let spread = self.spread();
        let shares = |v: V3| {
            [
                v.dot(c[1].cross(c[2])) / spread,
                v.dot(c[2].cross(c[0])) / spread,
                v.dot(c[0].cross(c[1])) / spread,
            ]
        };
        let (placed, along) = (shares(origin - P3::ORIGIN), shares(self.spindle));
        let mut slide = 0..3;
        self.joints
            .iter()
            .map(|joint| {
                if joint.turns() {
                    return Some(0.0);
                }
                let k = slide.next().unwrap_or(0);
                if along[k].abs() <= DIR_EPS {
                    Some(placed[k])
                } else {
                    gauge.map(|gauge| placed[k] + gauge * along[k])
                }
            })
            .collect()
    }

    /// Which joints move the tip along the spindle's direction and no
    /// other way.
    fn along_spindle(&self) -> Vec<bool> {
        self.joints
            .iter()
            .map(|j| j.tip_moves().dot(self.spindle).abs() >= 1.0 - DIR_EPS)
            .collect()
    }
}

/// The angle a whole number of turns from `degrees` that lies between
/// two limits and is nearest `near`. Of two as near, the one above.
fn within(degrees: f64, min: f64, max: f64, near: f64) -> Option<f64> {
    let first = ((min - DIR_EPS - degrees) / 360.0).ceil();
    let last = ((max + DIR_EPS - degrees) / 360.0).floor();
    let mut best: Option<f64> = None;
    let mut k = first;
    while k <= last {
        let v = degrees + 360.0 * k;
        let nearer = |b: f64| {
            let (from, was) = ((v - near).abs(), (b - near).abs());
            from < was || (from == was && v > b)
        };
        if best.is_none_or(nearer) {
            best = Some(v);
        }
        k += 1.0;
    }
    best
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn words() -> Words {
        let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Words {
            decimals: 3,
            speed_decimals: None,
            feed_decimals: None,
            writes: Vec::new(),
            rapid: "G00".to_string(),
            feed: "G01".to_string(),
            feed_rate: "F".to_string(),
            offsets: lines(&["G54", "G55", "G56"]),
            start: lines(&["%", "G21", "G90 G17"]),
            ready: lines(&[
                "G53 G00 Z0",
                "M06 T{tool}",
                "{offset}",
                "M03 S{speed}",
                "G43 H{tool}",
            ]),
            coolant: lines(&["M08"]),
            setup_change: Vec::new(),
            stop: lines(&["M09", "M05", "G53 G00 Z0"]),
            end: lines(&["M30", "%"]),
            end_at: Vec::new(),
            orbit_at: Vec::new(),
            brakes: Vec::new(),
            arcs: None,
            turning: None,
            rapid_rates: Vec::new(),
            rapid_accelerations: Vec::new(),
            tool_change_time: None,
            comment: None,
            dwell: None,
            cycles: None,
            wear: None,
        }
    }

    /// The same words with arcs in the three planes of slides named X,
    /// Y and Z, a full circle to a line and no helix.
    pub(crate) fn arc_words() -> Words {
        let plane = |slides: [&str; 2], select: &str, centre: [&str; 2]| ArcPlane {
            slides: slides.map(str::to_string),
            select: Some(select.to_string()),
            centre: Centre::FromStart(centre.map(str::to_string)),
        };
        Words {
            arcs: Some(Arcs {
                clockwise: "G02".to_string(),
                counter: "G03".to_string(),
                within: 0.01,
                ends: None,
                largest: 360.0,
                helix: false,
                planes: vec![
                    plane(["X", "Y"], "G17", ["I", "J"]),
                    plane(["Z", "X"], "G18", ["K", "I"]),
                    plane(["Y", "Z"], "G19", ["J", "K"]),
                ],
            }),
            ..words()
        }
    }

    fn slide(word: &str, carries: Carried, direction: V3, min: f64, max: f64) -> Joint {
        Joint::Linear {
            word: word.to_string(),
            carries,
            direction,
            min,
            max,
        }
    }

    /// A mill whose spindle stands up and whose three slides all carry
    /// the tool.
    pub(crate) fn upright() -> Machine {
        Machine {
            joints: vec![
                slide("X", Carried::Tool, V3::X, 0.0, 500.0),
                slide("Y", Carried::Tool, V3::Y, 0.0, 400.0),
                slide("Z", Carried::Tool, V3::Z, -300.0, 0.0),
            ],
            spindle: V3::Z,
            words: words(),
            fingerprint: None,
        }
    }

    /// A mill whose spindle lies along a direction that is no frame
    /// axis, with a table that carries the part on two slides and a
    /// quill that slides along the spindle.
    pub(crate) fn lying() -> Machine {
        let spindle = V3::new(0.6, 0.0, 0.8);
        let a = V3::Y;
        let b = spindle.cross(a);
        Machine {
            joints: vec![
                slide("U", Carried::Part, a, -200.0, 200.0),
                slide("V", Carried::Part, b, -200.0, 200.0),
                slide("W", Carried::Tool, spindle, -150.0, 150.0),
            ],
            spindle,
            words: words(),
            fingerprint: None,
        }
    }

    fn turn(word: &str, carries: Carried, axis: V3, through: P3, min: f64, max: f64) -> Joint {
        Joint::Rotary {
            word: word.to_string(),
            carries,
            axis,
            through,
            min,
            max,
        }
    }

    /// The upright mill with a table that turns the part about a line
    /// along its first slide.
    pub(crate) fn tilting() -> Machine {
        let mut machine = upright();
        machine.joints.push(turn(
            "A",
            Carried::Part,
            V3::X,
            P3::new(0.0, 20.0, -60.0),
            -120.0,
            120.0,
        ));
        machine
    }

    /// Where a setup's origin is on the tilting mill, in these tests.
    pub(crate) const SITS: P3 = P3::new(100.0, -10.0, -25.0);

    #[test]
    fn a_turned_part_is_reached_along_the_axis_the_turn_brings_to_the_spindle() {
        let machine = tilting();
        machine.check().expect("sound");
        // A setup whose origin is on the turn's line.
        let on_line = P3::new(0.0, 20.0, -60.0);
        // Turned a quarter turn, what stood along Y stands along the
        // spindle, and a point 10 along Y is 10 up the spindle.
        let pose = Pose {
            tip: P3::new(3.0, 10.0, 0.0),
            axis: V3::Y,
        };
        let values = machine.values(&pose, on_line).expect("reached");
        for (v, expected) in values.iter().zip([3.0, 0.0, 10.0, 90.0]) {
            assert!((v - expected).abs() < 1e-12, "{values:?}");
        }
        // Not turned, the values are the coordinates wherever the setup is.
        let level = Pose {
            tip: P3::new(12.5, -7.25, 3.125),
            axis: V3::Z,
        };
        assert_eq!(
            machine.values(&level, SITS),
            Some(vec![12.5, -7.25, 3.125, 0.0])
        );
    }

    #[test]
    fn a_point_on_the_turns_line_stays_where_it_is_however_the_part_is_turned() {
        let machine = tilting();
        let centre = P3::new(0.0, 20.0, -60.0) - SITS;
        for degrees in [-120.0, -30.0, 0.0, 45.0, 120.0] {
            let pose = machine.pose(&[centre.x, centre.y, centre.z, degrees], SITS);
            assert!((pose.tip - (P3::ORIGIN + centre)).length() < 1e-12);
            assert!((pose.axis.length() - 1.0).abs() < 1e-12);
            assert_eq!(pose.axis.x, 0.0);
        }
    }

    #[test]
    fn a_tilted_pose_comes_back_from_its_joint_values() {
        let machine = tilting();
        for degrees in [-110.0_f64, -30.0, 12.5, 90.0] {
            let (sin, cos) = degrees.to_radians().psin_cos();
            let pose = Pose {
                tip: P3::new(12.5, -7.25, 3.125),
                axis: V3::new(0.0, sin, cos),
            };
            let values = machine.values(&pose, SITS).expect("reached");
            assert!((values[3] - degrees).abs() < 1e-9, "{values:?}");
            let back = machine.pose(&values, SITS);
            assert!((back.tip - pose.tip).length() < 1e-12);
            assert!((back.axis - pose.axis).length() < 1e-12);
        }
    }

    #[test]
    fn an_axis_the_turn_cannot_bring_to_the_spindle_has_no_joint_values() {
        let machine = tilting();
        let pose = |axis: V3| Pose {
            tip: P3::ORIGIN,
            axis,
        };
        // Leaning along the turn's own line.
        assert_eq!(machine.values(&pose(V3::new(0.6, 0.0, 0.8)), SITS), None);
        // Past the joint's limits.
        assert_eq!(machine.values(&pose(V3::new(0.0, 0.0, -1.0)), SITS), None);
        assert!(machine
            .values(&pose(V3::new(0.0, -1.0, 0.0)), SITS)
            .is_some());
    }

    #[test]
    fn a_turn_is_given_at_the_value_within_its_limits_nearest_nothing() {
        assert_eq!(within(-90.0, -120.0, 120.0, 0.0), Some(-90.0));
        assert_eq!(within(-90.0, 0.0, 360.0, 0.0), Some(270.0));
        assert_eq!(within(-90.0, -720.0, 720.0, 0.0), Some(-90.0));
        assert_eq!(within(180.0, -360.0, 360.0, 0.0), Some(180.0));
        assert_eq!(within(-180.0, -360.0, 360.0, 0.0), Some(180.0));
        assert_eq!(within(150.0, -120.0, 120.0, 0.0), None);
        // Near another value, the one nearest that.
        assert_eq!(within(-90.0, -720.0, 720.0, 500.0), Some(630.0));
        assert_eq!(within(-90.0, -720.0, 720.0, 90.0), Some(270.0));
    }

    #[test]
    fn a_turn_this_crate_cannot_write_for_is_refused() {
        let with = |change: fn(&mut Machine)| {
            let mut m = tilting();
            change(&mut m);
            m.check()
        };
        assert_eq!(with(|_| {}), Ok(()));
        assert_eq!(
            with(|m| m.joints[3] = turn("A", Carried::Tool, V3::X, P3::ORIGIN, -90.0, 90.0)),
            Err(MachineError::Rotary("A".to_string()))
        );
        assert_eq!(
            with(|m| m.joints[3] = turn("C", Carried::Part, V3::Z, P3::ORIGIN, -90.0, 90.0)),
            Err(MachineError::Rotary("C".to_string()))
        );
        assert_eq!(
            with(|m| {
                m.joints.remove(1);
                m.joints.push(slide("Y", Carried::Part, V3::Y, 0.0, 400.0));
            }),
            Err(MachineError::Rotary("A".to_string()))
        );
        assert_eq!(
            with(|m| {
                m.joints
                    .push(turn("B", Carried::Part, V3::Y, P3::ORIGIN, -90.0, 90.0));
                m.joints
                    .push(turn("C", Carried::Part, V3::Z, P3::ORIGIN, -90.0, 90.0));
            }),
            Err(MachineError::Chain)
        );
        assert_eq!(
            with(|m| m.joints[3] = turn(
                "A",
                Carried::Part,
                V3::new(1.0, 1.0, 0.0),
                P3::ORIGIN,
                -90.0,
                90.0
            )),
            Err(MachineError::Joint("A".to_string()))
        );
        assert_eq!(
            with(|m| m.joints[3] = turn(
                "A",
                Carried::Part,
                V3::X,
                P3::new(0.0, f64::NAN, 0.0),
                -90.0,
                90.0
            )),
            Err(MachineError::Joint("A".to_string()))
        );
    }

    #[test]
    fn joint_values_put_the_tool_back_at_the_pose_they_were_found_for() {
        for machine in [upright(), lying()] {
            machine.check().expect("sound");
            let pose = Pose {
                tip: P3::new(12.5, -7.25, 3.125),
                axis: machine.spindle,
            };
            let values = machine.values(&pose, P3::ORIGIN).expect("reached");
            let back = machine.pose(&values, P3::ORIGIN);
            assert!((back.tip - pose.tip).length() < 1e-12);
            assert_eq!(back.axis, pose.axis);
        }
        // On the upright machine the values are the coordinates.
        let pose = Pose {
            tip: P3::new(12.5, -7.25, 3.125),
            axis: V3::Z,
        };
        assert_eq!(
            upright().values(&pose, P3::ORIGIN),
            Some(vec![12.5, -7.25, 3.125])
        );
    }

    #[test]
    fn a_slide_that_carries_the_part_moves_the_tip_the_other_way() {
        let machine = lying();
        let tip = machine.pose(&[10.0, 0.0, 0.0], P3::ORIGIN).tip;
        assert!((tip - P3::new(0.0, -10.0, 0.0)).length() < 1e-12);
        let tip = machine.pose(&[0.0, 0.0, 10.0], P3::ORIGIN).tip;
        assert!((tip - P3::new(6.0, 0.0, 8.0)).length() < 1e-12);
    }

    #[test]
    fn a_pose_the_spindle_cannot_stand_along_has_no_joint_values() {
        let pose = Pose {
            tip: P3::ORIGIN,
            axis: V3::new(0.0, 0.6, 0.8),
        };
        assert_eq!(upright().values(&pose, P3::ORIGIN), None);
        assert_eq!(lying().values(&pose, P3::ORIGIN), None);
    }

    #[test]
    fn only_the_slide_along_the_spindle_is_along_it() {
        assert_eq!(upright().along_spindle(), vec![false, false, true]);
        assert_eq!(lying().along_spindle(), vec![false, false, true]);
    }

    #[test]
    fn data_that_is_not_a_machine_is_refused() {
        let with = |change: fn(&mut Machine)| {
            let mut m = upright();
            change(&mut m);
            m.check()
        };
        assert_eq!(with(|_| {}), Ok(()));
        assert_eq!(
            with(|m| m.spindle = V3::new(0.0, 0.0, 2.0)),
            Err(MachineError::Spindle)
        );
        assert_eq!(
            with(|m| m.joints[1] = slide("Y", Carried::Tool, V3::Y, 5.0, 5.0)),
            Err(MachineError::Joint("Y".to_string()))
        );
        assert_eq!(
            with(|m| m.joints[1] = slide("Y", Carried::Tool, V3::X, 0.0, 5.0)),
            Err(MachineError::Chain)
        );
        assert_eq!(
            with(|m| {
                m.joints.pop();
            }),
            Err(MachineError::Chain)
        );
        assert_eq!(
            with(|m| m.joints[0] = slide("Y", Carried::Tool, V3::X, 0.0, 5.0)),
            Err(MachineError::Words("Y".to_string(), "Y".to_string()))
        );
    }
}
