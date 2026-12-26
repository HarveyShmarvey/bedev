//! Writing a program from paths, reading one back, and comparing the two.

use std::cell::Cell;
use std::fmt;

use bedev_math::P3;
use bedev_path::{Dwell, Motion, Path, Pose, ToolId, Wear};

use crate::arcs::{strays, Arc, Chain, Round};
use crate::cycles::{Hole, Said};
use crate::turning::{follow, minutes, sweep};
use crate::words::{pieces, Blank, Piece};
use crate::words::{with_places, Held, Unit, Writes, EDGE};
use crate::{scaled, Joint, Machine, MachineError, Orbit, Reposition, Repositions, DIR_EPS};

#[path = "time.rs"]
mod time;

pub use time::{clock, Moved, PathTime, Rapid, StepTime, StepTimes, Time, ToolChange};

#[path = "wear.rs"]
mod wear;

pub use wear::Shift;
use wear::{worn_at, Stretch};

/// Slack for arithmetic when a written number is compared with the one it
/// was written from.
const SLACK: f64 = 1e-6;

/// One path and what the machine must be told to run it that the path
/// does not hold.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    pub path: &'a Path,
    /// The spindle's speed, in turns a minute.
    pub speed: f64,
    /// Whether the coolant runs.
    pub coolant: bool,
    /// Which of the machine's work offsets the path's setup is at, the
    /// first being 0.
    pub offset: usize,
    /// Where the origin of the path's setup is in the machine's frame,
    /// with every joint at nothing. It tells a joint that turns where the
    /// part lies from its line, and a machine with no such joint writes
    /// the same program wherever it is.
    pub origin: P3,
    /// How far up its axis from its tip the path's tool cuts: every
    /// point of it to there is held near where the path means it to be
    /// while the part turns. `None` where that is not known, and then a
    /// path that turns the part as the tool moves is refused.
    pub cutting: Option<f64>,
    /// How far the tip of the path's tool is from the spindle's gauge
    /// point, which is where the slides' own values say the spindle is.
    /// `None` where the tool does not state it, and then where the path
    /// takes a slide that moves the tool along the spindle is not known.
    pub gauge: Option<f64>,
    /// Where the path's lines say again what is in force.
    pub restate: Restate,
    /// Where in the path the tool waits, and how long.
    pub dwells: &'a [Dwell],
    /// How far the path's tool goes along its axis for each turn of the
    /// spindle, where it is a tap: its feeds are that many for each
    /// turn and no others, and it comes out of a hole by the spindle
    /// turning the other way, which only the machine's own cycle does.
    /// `None` for every other tool.
    pub pitch: Option<f64>,
    /// Where in the path the machine shifts the tool to one side of its
    /// way by what the tool's wear register holds, in the path's order.
    pub wear: &'a [Wear],
}

/// Where a program says again everything in force, whether or not it
/// has changed. Whatever this says, nothing is left out of the first
/// path of a program or of the first after the part is moved, every
/// line that stops a tool and takes it clear is written, and the first
/// move after a line that is no move is written whole, its word and
/// every joint, with its feed if it cuts: what such a line leaves in
/// force is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Restate {
    /// At every line: each move holds its word and every joint, and its
    /// feed if it cuts.
    Line,
    /// Where each path begins: every line that readies its tool is
    /// written. Between two moves only what changes is: the word where
    /// it is another, a joint where its number is, and the feed.
    #[default]
    Run,
    /// Where the tool changes: a path cut with the tool of the path
    /// before it leaves out the lines that ready a tool whose blanks are
    /// the tool's number or the work offset, where they would be written
    /// exactly as they were. Between two moves, as [`Restate::Run`].
    Tool,
    /// Nowhere: such a line is left out wherever it would be written
    /// exactly as it was for the path before, though another tool was
    /// readied between. Between two moves, as [`Restate::Run`].
    Never,
}

impl Restate {
    /// Whether every move is written whole.
    fn whole(self) -> bool {
        self == Restate::Line
    }

    /// Whether a line that readies a tool is left out of a path that
    /// would write it exactly as the path before did, where `same_tool`
    /// says whether the two are cut with one tool.
    fn leaves(self, line: &str, same_tool: bool) -> bool {
        match self {
            Restate::Line | Restate::Run => false,
            Restate::Tool => same_tool && left_alone(line),
            Restate::Never => left_alone(line),
        }
    }
}

/// Whether a line that readies a tool may ever be left out: whether it
/// holds a blank and every blank it holds is the tool's number or the
/// work offset. A line with no blank, or with the spindle's speed, is
/// always written.
fn left_alone(line: &str) -> bool {
    let mut blanks = 0;
    // The table was checked, so every line cuts into pieces.
    for piece in pieces(line).unwrap_or_default() {
        match piece {
            Piece::Text(_) => {}
            Piece::Blank(Blank::Tool | Blank::Offset) => blanks += 1,
            Piece::Blank(_) => return false,
        }
    }
    blanks > 0
}

/// What a program says of itself in comments, on a machine that states
/// how a comment is written. A program of a machine that states no way
/// holds none of it. How each text is written, and what becomes of one
/// that is too long or holds what a comment may not, is
/// [`Comment::lines`](crate::Comment::lines).
#[derive(Debug, Clone, Copy, Default)]
pub struct Says<'a> {
    /// What is said after the lines every program begins with, one
    /// comment for each text, in their order.
    pub first: &'a [String],
    /// What is said where each path's lines begin, one text for each
    /// path in their order. Nothing is said for a path whose text is
    /// empty or that has none.
    pub paths: &'a [String],
}

/// Where one path takes one joint, as the machine counts it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reached {
    /// The least and greatest value the path takes the joint to. A
    /// slide's are its own, counted from where the machine counts them
    /// and not from the work offset, in millimetres whatever the program
    /// is written in. A joint that turns has one value, in degrees.
    Between { least: f64, greatest: f64 },
    /// The slide moves the tool along the spindle and the path's tool
    /// states no gauge length, so where the path takes it is not known.
    NoGauge,
}

/// A program as it was written, and what it asks of the machine.
#[derive(Debug, Clone, PartialEq)]
pub struct Emitted {
    pub text: String,
    /// The lines each path wrote, one for each path in their order.
    pub lines: Vec<Lines>,
    /// Where each path takes each joint, one list for each path in their
    /// order, each in the joints' order. Nothing here is held against a
    /// joint's limits: whether a path keeps within them rests on where
    /// its setup's origin is said to be, which the caller knows the
    /// worth of.
    pub reached: Vec<Vec<Reached>>,
    /// How long each path takes, one for each path in their order.
    pub times: Vec<PathTime>,
    /// How long each step of each path takes, one for each path in
    /// their order: what `times` holds the sums of.
    pub step_times: Vec<StepTimes>,
    /// Where each step of each path takes each joint, as the program
    /// writes it, one for each path in their order.
    pub joints: Vec<StepJoints>,
    /// The turn of the part written before each path, one for each path
    /// in their order, as the tool is seen from the part while it is
    /// made.
    pub orbits: Vec<Orbit>,
    /// The turn that ends the program, after its last path.
    pub orbit_ends: Orbit,
    /// The moves of the tool to each path's first pose and from its last,
    /// one for each path in their order.
    pub repositions: Vec<Repositions>,
    /// What each path's lines leave out, one for each path in their
    /// order.
    pub left_out: Vec<LeftOut>,
    /// The words each path turns wear compensation on with, as they are
    /// written, the tool's number in them, one list for each path in
    /// their order: each of the words once, and none for a path that
    /// asks for no shift. They say which register of the machine the
    /// path's size is changed in.
    pub worn: Vec<Vec<String>>,
}

/// Where each step of one path takes each of the machine's joints, as
/// the program writes it: each value snapped and cut to the decimal
/// places of the machine's words, and so the number a line that says it
/// holds. A slide's are counted from the work offset, in the unit the
/// program is written in, and a joint that turns has degrees.
///
/// Not every step's values stand on a line of their own: the steps an
/// arc or a cycle stands for are written as that one line, and a line
/// says only the joints its kind of move says.
#[derive(Debug, Clone, PartialEq)]
pub struct StepJoints {
    /// The word of each joint, in the machine's order.
    words: Vec<String>,
    /// Whether each joint turns, in the machine's order.
    turns: Vec<bool>,
    /// The decimal places a value is written with.
    places: usize,
    /// Each step's values one after another, each step's in the joints'
    /// order.
    values: Vec<f64>,
    /// What is added to each joint's value to give it as the machine
    /// counts it, in the unit the program is written in: nothing for a
    /// joint that turns, and `None` for a slide that moves the tool
    /// along the spindle where the path's tool states no gauge length.
    past: Vec<Option<f64>>,
    /// How many millimetres one of the program's unit is.
    per: f64,
}

/// The value of one joint at one step of a path, as a program writes it.
/// Displayed, it is the joint's word and the number, as a line of the
/// program holds them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JointValue<'a> {
    /// The word the control knows the joint by.
    pub word: &'a str,
    /// Whether the joint turns what it carries. Its value is then in
    /// degrees, and otherwise a length in the unit the program is
    /// written in.
    pub turns: bool,
    /// The value, as the number written reads.
    pub value: f64,
    /// The decimal places the number is written with.
    places: usize,
}

impl JointValue<'_> {
    /// The number as the program writes it, without the joint's word.
    pub fn number(&self) -> String {
        with_places(self.places, self.value)
    }
}

impl fmt::Display for JointValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.word, self.number())
    }
}

impl StepJoints {
    /// The joints of `machine` at these values of `run`'s path, a list
    /// for each step, each in the joints' order.
    fn of(machine: &Machine, run: &Run, values: &[Vec<f64>]) -> StepJoints {
        let words = &machine.words;
        StepJoints {
            words: machine
                .joints
                .iter()
                .map(|j| j.word().to_string())
                .collect(),
            turns: machine.joints.iter().map(|j| j.turns()).collect(),
            places: words.decimals,
            values: values
                .iter()
                .flat_map(|step| step.iter().map(|v| words.written(*v)))
                .collect(),
            past: machine.past_offset(run.origin, run.gauge),
            per: 1.0,
        }
    }

    /// Where `step` takes each joint as the machine counts it, in the
    /// machine's order: a slide's value counted from where the machine
    /// counts it and not from the work offset, in millimetres whatever
    /// the program is written in, and a joint that turns in degrees.
    /// Each is of the number the program writes, so it lies within half
    /// of the last place written of what [`Reached`] is the least and
    /// greatest of. `None` for a slide that moves the tool along the
    /// spindle where the path's tool states no gauge length. Nothing
    /// for a step the path does not have.
    pub fn counted_at(&self, step: usize) -> impl Iterator<Item = Option<f64>> + '_ {
        let counted = self.at(step).zip(&self.past);
        counted.map(|(joint, past)| {
            let per = if joint.turns { 1.0 } else { self.per };
            past.map(|past| (joint.value + past) * per)
        })
    }

    /// How many steps the path has.
    pub fn steps(&self) -> usize {
        match self.words.len() {
            0 => 0,
            joints => self.values.len() / joints,
        }
    }

    /// The word of each joint, in the machine's order.
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// Every joint's value at `step`, in the machine's order. Nothing
    /// for a step the path does not have.
    pub fn at(&self, step: usize) -> impl Iterator<Item = JointValue<'_>> {
        let joints = self.words.len();
        let values = step
            .checked_mul(joints)
            .and_then(|first| self.values.get(first..first.checked_add(joints)?))
            .unwrap_or(&[]);
        let named = self.words.iter().zip(&self.turns).zip(values);
        named.map(|((word, turns), value)| JointValue {
            word,
            turns: *turns,
            value: *value,
            places: self.places,
        })
    }

    /// What the joints that turn are at `step`, as a line of the program
    /// says them: each one's word and number, a space between two.
    /// Nothing on a machine with no joint that turns.
    pub fn turned_at(&self, step: usize) -> String {
        let turned = self.at(step).filter(|joint| joint.turns);
        let said: Vec<String> = turned.map(|joint| joint.to_string()).collect();
        said.join(" ")
    }
}

/// What the lines of one path leave out that the lines before them said,
/// and so what a program begun at the path's first line would lack. The
/// lines every program begins with are not counted: they are said once,
/// at the program's top, for every path.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LeftOut {
    /// The lines that ready the path's tool and were not written, since
    /// [`Restate`] let them be left out, as they would have been written.
    pub ready: Vec<String>,
    /// The words of the joints whose brake the path's lines do not let
    /// go of before they give the joint its value: the brake is taken to
    /// be as the lines before left it, and the joint where they left it.
    pub brakes: Vec<String>,
    /// The word for a feed in a length a minute, where the program has
    /// lines fed in inverse time and no line that readies the path's
    /// tool says the word: the path's feeds are read as the lines before
    /// left the control reading them.
    pub feed_mode: Option<String>,
}

impl LeftOut {
    /// Whether the path's lines leave nothing out: begun at its first
    /// line, the program says all that its `ready` lines and its brakes
    /// say for the path.
    pub fn nothing(&self) -> bool {
        self.ready.is_empty() && self.brakes.is_empty() && self.feed_mode.is_none()
    }
}

/// The lines of a program that one path wrote, counted from one: from
/// the first line that readies its tool to the last that stops it, plus
/// the line written for each step of the path. Lines written once for
/// the stop of one path and the ready of the next are both paths'. The
/// comment that says what a path is stands among its lines, after any
/// it shares with the path before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines {
    pub first: usize,
    pub last: usize,
    /// The 1-based line number of the move or arc line each path step wrote,
    /// in the path's step order.
    pub steps: Vec<usize>,
}

impl Lines {
    /// The 1-based program line written for `step`, if `step` is within the path.
    pub fn line_of(&self, step: usize) -> Option<usize> {
        self.steps.get(step).copied()
    }

    /// The last path step written onto the 1-based program `line`, if `line`
    /// is one of this path's move or arc lines. For an arc covering several
    /// steps, this is the step at the arc's programmed endpoint.
    pub fn step_at(&self, line: usize) -> Option<usize> {
        self.steps.iter().rposition(|&at| at == line)
    }
}

/// One move read from a program.
#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    /// The value of every joint where the move ends, in the joints'
    /// order. [`Machine::pose`] gives the pose they put the tool at.
    pub values: Vec<f64>,
    /// The feed of a move that cuts. `None` for one that does not.
    pub feed: Option<f64>,
    /// The arc a move that cuts goes along from where the move before it
    /// ended. `None` for a straight move.
    pub arc: Option<Arc>,
    /// What the program had said of each joint's brake when the move is
    /// made, in the joints' order: [`Held::Unsaid`] for a joint with no
    /// brake.
    pub held: Vec<Held>,
    /// Whether the feed of a move that cuts is in inverse time: the
    /// inverse of the minutes the move takes, not a length a minute.
    pub inverse: bool,
    /// The seconds the tool waits once the move is made. `None` where
    /// it does not wait.
    pub dwell: Option<f64>,
    /// The shift the move is made with, where the lines before it or
    /// its own have turned one on. `None` for a move made with none,
    /// and for the move the shift goes off during.
    pub shift: Option<Shift>,
}

/// What a program says between readying a tool and stopping it.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub tool: ToolId,
    pub offset: usize,
    pub speed: f64,
    pub coolant: bool,
    /// Whether the program stops before the tool is readied, for the
    /// part to be moved to another setup.
    pub moved: bool,
    pub moves: Vec<Move>,
}

/// Why a program could not be read.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadError {
    /// The line, from one.
    pub line: usize,
    pub fault: Fault,
}

/// What is wrong with a line.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// The machine's own data is not sound, so nothing can be read with
    /// it.
    Machine(MachineError),
    /// The program ends where this line of the table was due.
    Ends(String),
    /// The line is not the line of the table that was due here.
    Expected(String),
    /// A word on a line that moves is not one of the machine's, or its
    /// number is not a number.
    Word(String),
    /// A word is given twice on one line.
    Twice(String),
    /// A move that does not cut gives a feed.
    FeedOnRapid,
    /// A move that cuts has no feed, on its line or before it.
    NoFeed,
    /// A move that cuts begins where not every joint's value is known.
    CutFromNowhere,
    /// A tool is stopped before every joint's value has been given.
    NeverArrives,
    /// A blank is filled with something that is not what it holds, or
    /// filled two ways in the lines that ready one tool.
    Filled(&'static str),
    /// An arc is written before any line has chosen the plane it lies
    /// in, on a machine whose planes are chosen.
    NoPlane,
    /// An arc does not say where its centre is along both of its plane's
    /// slides, or says it is where the arc starts.
    Centre,
    /// An arc gives a value to a joint that stays where it is as the
    /// tool goes round.
    ArcMoves(String),
    /// A line of a cycle, the line that ends one or a wait stands where
    /// it cannot: a cycle where the tool is not where its hole is come
    /// down to from, or while feeds are in inverse time; a move or a
    /// wait before a cycle is ended, but a move that does not cut to a
    /// hole of a cycle made after every move; an end with no cycle to
    /// end; a wait before any move or after another.
    Cycle,
    /// Words for wear compensation stand where they cannot: on a line
    /// that is no straight move that cuts, or before one; to turn the
    /// shift on where it is on, or off where it is off. Or something stands where the
    /// shift is on that cannot: a move that does not cut, a cycle, a
    /// wait, a line that chooses a plane or switches how a feed is
    /// given, or the lines that stop the tool.
    Wear,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.fault {
            Fault::Machine(e) => write!(f, "{e}"),
            Fault::Ends(due) => write!(f, "the program ends where `{due}` was due"),
            Fault::Expected(due) => write!(f, "`{due}` was due here"),
            Fault::Word(word) => write!(f, "`{word}` is not a word of this machine with a number"),
            Fault::Twice(word) => write!(f, "`{word}` is given twice"),
            Fault::FeedOnRapid => write!(f, "a move that does not cut gives a feed"),
            Fault::NoFeed => write!(f, "a move that cuts has no feed"),
            Fault::CutFromNowhere => write!(
                f,
                "a move that cuts begins before every joint's value is known"
            ),
            Fault::NeverArrives => write!(
                f,
                "the tool is stopped before every joint's value has been given"
            ),
            Fault::Filled(blank) => write!(f, "{{{blank}}} is filled with something else"),
            Fault::NoPlane => write!(f, "an arc is written before its plane is chosen"),
            Fault::Centre => write!(
                f,
                "an arc must say where its centre is, away from its start"
            ),
            Fault::ArcMoves(word) => write!(
                f,
                "`{word}` moves a joint that stays where it is through an arc"
            ),
            Fault::Cycle => write!(
                f,
                "a cycle, its end or a wait stands where the lines before it leave no place for it"
            ),
            Fault::Wear => write!(
                f,
                "wear compensation is turned on or off where it cannot be, or is on where this line cannot be"
            ),
        }
    }
}

impl std::error::Error for ReadError {}

/// How a program read back differs from the path it was written from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Differs {
    /// The tool, the offset, the speed or the coolant is another.
    Readied,
    /// The lines that move the tool to a pose are not as many read as
    /// were written.
    Steps { written: usize, read: usize },
    /// A step cuts and its move does not, or the other way round; or a
    /// straight move reads where an arc was written for several steps.
    Motion { step: usize },
    /// A move ends this far from its step's tip, in millimetres, or
    /// stands along another axis.
    Pose { step: usize, by: f64 },
    /// A move's feed is not its step's.
    Feed { step: usize },
    /// A step lies this far from the arc that was written for it, in
    /// millimetres, or the straight move that ends at it does.
    Arc { step: usize, by: f64 },
    /// A step is not where the tool comes to it going round its arc: it
    /// goes back, or the arc goes a turn more or less than the steps do.
    Order { step: usize },
    /// The program stops for the part to be moved where the setup is
    /// the one before, or does not where it is another.
    Moved,
    /// A move is made with the brake of a joint that turns not as its
    /// path needs: clamped where the path keeps the joint still, and
    /// released where it turns it.
    Brake { step: usize },
    /// The tip strays this far from the straight line between the step
    /// before and this one, in millimetres, while the joints that turn
    /// move on the way to it.
    Stray { step: usize, by: f64 },
    /// On the way to a step the joints that turn leap from one way of
    /// reaching the tool's axis to another, and do not follow it.
    Leaps { step: usize },
    /// The tool waits after a step's move and the path does not at that
    /// step, or the other way round, or not as long.
    Dwell { step: usize },
    /// A step's move is made with the tool shifted to a side by wear
    /// compensation where the path says no shift or the other side, or
    /// with none where the path says one.
    Wear { step: usize },
}

/// Why no program was written.
#[derive(Debug, Clone, PartialEq)]
pub enum EmitError {
    Machine(MachineError),
    /// There are no paths.
    Nothing,
    /// The path with this number, from zero, has no steps.
    Empty {
        path: usize,
    },
    /// A path's first step cuts. Where the tool comes from is not in the
    /// path, so there is nowhere to cut from.
    StartsCutting {
        path: usize,
    },
    /// A step's pose is not finite numbers.
    NotFinite {
        path: usize,
        step: usize,
    },
    /// A step stands along an axis the machine cannot hold the tool
    /// along.
    Axis {
        path: usize,
        step: usize,
    },
    /// A step turns the part as the tool moves, on a machine whose words
    /// have no feed in inverse time to write such a move with.
    Turns {
        path: usize,
        step: usize,
    },
    /// On the way to a step from the one before, the joints that turn
    /// cannot follow the tool's axis within their limits without leaping
    /// from one way of reaching it to another.
    Leaps {
        path: usize,
        step: usize,
    },
    /// A step turns the part as the tool moves, and has no feed for its
    /// tip or turns no joint whose most rate is stated, so there is
    /// nothing to time it by.
    Untimed {
        path: usize,
        step: usize,
    },
    /// A step turns the part as the tool moves, and how far up its axis
    /// the path's tool cuts is not known.
    Cutting {
        path: usize,
        step: usize,
    },
    /// A step's feed is not a positive speed.
    Feed {
        path: usize,
        step: usize,
    },
    /// A path's spindle speed is not a positive speed.
    Speed {
        path: usize,
    },
    /// A path's work offset is not one the machine lists.
    Offset {
        path: usize,
    },
    /// A path asks for coolant on a machine with none.
    NoCoolant {
        path: usize,
    },
    /// A path is in another setup than the path before it, on a machine
    /// with no lines that stop a program for the part to be moved.
    SetupChange {
        path: usize,
    },
    /// The program moves a joint farther within one setup, end to end,
    /// than the joint travels. A slide that moves the tool along the
    /// spindle is measured at the spindle's gauge line, over the paths
    /// whose tools state their length, and at the tip of one tool alone
    /// where that tool states none.
    Travel {
        word: String,
        needs: f64,
        has: f64,
        /// Whether `needs` is measured at the spindle's gauge line, and
        /// so may be more or less than the numbers the program writes
        /// for the joint spread.
        at_gauge: bool,
    },
    /// A path has the tool wait at a step, and the machine's words have
    /// no way to write that wait: no line for one, and no cycle whose
    /// steps the wait's hole is.
    NoDwell {
        path: usize,
    },
    /// A path's wait is at a step the path does not have, or is not a
    /// positive time.
    Dwell {
        path: usize,
        step: usize,
    },
    /// A path is cut with a tap, and the machine's words have no cycle
    /// that taps, or a cut of the path is no step of one: written as
    /// plain moves the spindle would not turn back on the way out, and
    /// the tap would break.
    NoTapping {
        path: usize,
    },
    /// A path asks for wear compensation, and the machine's file states
    /// no words for it.
    NoWear {
        path: usize,
    },
    /// A path's wear compensation is not a stretch of its steps: it
    /// comes on at this step, which is none of the path's, is not
    /// before the step it goes off at or is not after the stretch
    /// before it; or this step, within it, does not cut.
    WearSteps {
        path: usize,
        step: usize,
    },
    /// Wear compensation cannot be right at this step of a path: the
    /// tool does not stand square to a plane the machine states for
    /// arcs, or between coming on and going off the step moves a joint
    /// that is not one of that plane's two slides, so the tool leaves
    /// the plane or the part turns.
    WearPlane {
        path: usize,
        step: usize,
    },
    /// The move to this step, which wear compensation comes on or goes
    /// off during, is `long` millimetres, and the machine needs it to
    /// go somewhere and be `least` or more.
    WearLead {
        path: usize,
        step: usize,
        long: f64,
        least: f64,
    },
    /// The program written could not be read back.
    Unreadable(ReadError),
    /// The program written reads back as something else.
    ReadBack {
        path: usize,
        differs: Differs,
    },
}

impl fmt::Display for EmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EmitError::Machine(e) => write!(f, "{e}"),
            EmitError::Nothing => write!(f, "there are no paths to write"),
            EmitError::Empty { path } => write!(f, "path {path} has no steps"),
            EmitError::StartsCutting { path } => write!(
                f,
                "path {path} begins with a cut, and where the tool comes from is not known"
            ),
            EmitError::NotFinite { path, step } => {
                write!(
                    f,
                    "path {path}, step {step}: the pose is not finite numbers"
                )
            }
            EmitError::Axis { path, step } => write!(
                f,
                "path {path}, step {step}: the machine cannot hold the tool along this axis"
            ),
            EmitError::Turns { path, step } => write!(
                f,
                "path {path}, step {step}: the part turns as the tool moves, and the machine's file states no `inverse_time`, `per_minute` and `turn_within` lines to write such a move with"
            ),
            EmitError::Leaps { path, step } => write!(
                f,
                "path {path}, step {step}: the joints that turn cannot follow the tool's axis here from the step before within their limits"
            ),
            EmitError::Untimed { path, step } => write!(
                f,
                "path {path}, step {step}: the part turns as the tool moves, and there is nothing to time the move by: no feed for its tip, or no `turn_rate` for a turn about the tip"
            ),
            EmitError::Cutting { path, step } => write!(
                f,
                "path {path}, step {step}: the part turns as the tool moves, and how far up the tool cuts is not known: give it a `flute_len` or a `stickout`"
            ),
            EmitError::Feed { path, step } => {
                write!(
                    f,
                    "path {path}, step {step}: the feed must be a positive speed"
                )
            }
            EmitError::Speed { path } => {
                write!(f, "path {path}: the spindle speed must be a positive speed")
            }
            EmitError::Offset { path } => {
                write!(f, "path {path}: the machine lists no such work offset")
            }
            EmitError::NoCoolant { path } => {
                write!(f, "path {path} asks for coolant and the machine has none")
            }
            EmitError::SetupChange { path } => write!(
                f,
                "path {path} is in another setup than the path before it, and the machine has no lines that stop for the part to be moved"
            ),
            EmitError::Travel {
                word,
                needs,
                has,
                at_gauge,
            } => {
                let measured = if *at_gauge {
                    ", measured at the spindle's gauge line,"
                } else {
                    ""
                };
                write!(
                    f,
                    "the program moves {word} over {needs:.3} mm{measured} and the joint travels {has:.3} mm",
                    needs = bedev_math::Said(*needs),
                    has = bedev_math::Said(*has)
                )
            }
            EmitError::NoDwell { path } => write!(
                f,
                "path {path} has the tool wait, and the machine states no line a wait is written with"
            ),
            EmitError::Dwell { path, step } => write!(
                f,
                "path {path} waits at step {step}, which is no step of it or no positive time"
            ),
            EmitError::NoTapping { path } => write!(
                f,
                "path {path} is cut with a tap, and the machine has no cycle that taps: as plain moves the spindle would not turn back on the way out"
            ),
            EmitError::NoWear { path } => write!(
                f,
                "path {path} asks for wear compensation, and the machine's file states no `wear_left`, `wear_right` and `wear_off` to write it with"
            ),
            EmitError::WearSteps { path, step } => write!(
                f,
                "path {path}, step {step}: wear compensation is not over a stretch of cuts in the path's order"
            ),
            EmitError::WearPlane { path, step } => write!(
                f,
                "path {path}, step {step}: wear compensation cannot be right here: the tool does not stay in one plane the machine states an `arc_plane` for, square to its own axis"
            ),
            EmitError::WearLead {
                path,
                step,
                long,
                least,
            } => write!(
                f,
                "path {path}, step {step}: wear compensation comes on or goes off during a move {long:.3} mm long, and the machine needs one that goes somewhere and is {least:.3} mm or more",
                long = bedev_math::Said(*long),
                least = bedev_math::Said(*least)
            ),
            EmitError::Unreadable(e) => write!(f, "the program written does not read back: {e}"),
            EmitError::ReadBack { path, differs } => {
                write!(f, "path {path} reads back differently: ")?;
                match differs {
                    Differs::Readied => {
                        write!(f, "the tool, offset, speed or coolant is another")
                    }
                    Differs::Steps { written, read } => {
                        write!(f, "{written} steps were written and {read} moves read")
                    }
                    Differs::Motion { step } => {
                        write!(
                            f,
                            "step {step} cuts where its move does not, or the reverse"
                        )
                    }
                    Differs::Pose { step, by } => {
                        write!(f, "step {step} is {by:.6} mm from its move",
                        by = bedev_math::Said(*by))
                    }
                    Differs::Feed { step } => write!(f, "step {step} has another feed"),
                    Differs::Dwell { step } => write!(f, "step {step} has another wait"),
                    Differs::Wear { step } => write!(
                        f,
                        "step {step} is made with wear compensation not as its path says"
                    ),
                    Differs::Arc { step, by } => {
                        write!(f, "step {step} is {by:.6} mm from its arc",
                        by = bedev_math::Said(*by))
                    }
                    Differs::Order { step } => {
                        write!(f, "step {step} is out of order round its arc")
                    }
                    Differs::Moved => write!(
                        f,
                        "the stop for the part to be moved is not where the setup changes"
                    ),
                    Differs::Brake { step } => write!(
                        f,
                        "step {step} is made with the brake not as its path needs"
                    ),
                    Differs::Stray { step, by } => write!(
                        f,
                        "the tip strays {by:.6} mm from the straight line to step {step}",
                        by = bedev_math::Said(*by)
                    ),
                    Differs::Leaps { step } => write!(
                        f,
                        "the joints that turn leap on the way to step {step}"
                    ),
                }
            }
        }
    }
}

impl std::error::Error for EmitError {}

impl EmitError {
    /// The same fault with the path it names counted `first` further on:
    /// what a fault of a program written for some paths says of them
    /// among a longer list whose `first`th path is their first.
    pub fn counted_from(self, first: usize) -> EmitError {
        let on = |path: usize| path + first;
        match self {
            EmitError::Empty { path } => EmitError::Empty { path: on(path) },
            EmitError::StartsCutting { path } => EmitError::StartsCutting { path: on(path) },
            EmitError::NotFinite { path, step } => EmitError::NotFinite {
                path: on(path),
                step,
            },
            EmitError::Axis { path, step } => EmitError::Axis {
                path: on(path),
                step,
            },
            EmitError::Turns { path, step } => EmitError::Turns {
                path: on(path),
                step,
            },
            EmitError::Leaps { path, step } => EmitError::Leaps {
                path: on(path),
                step,
            },
            EmitError::Untimed { path, step } => EmitError::Untimed {
                path: on(path),
                step,
            },
            EmitError::Cutting { path, step } => EmitError::Cutting {
                path: on(path),
                step,
            },
            EmitError::Feed { path, step } => EmitError::Feed {
                path: on(path),
                step,
            },
            EmitError::Speed { path } => EmitError::Speed { path: on(path) },
            EmitError::Offset { path } => EmitError::Offset { path: on(path) },
            EmitError::NoCoolant { path } => EmitError::NoCoolant { path: on(path) },
            EmitError::SetupChange { path } => EmitError::SetupChange { path: on(path) },
            EmitError::NoDwell { path } => EmitError::NoDwell { path: on(path) },
            EmitError::Dwell { path, step } => EmitError::Dwell {
                path: on(path),
                step,
            },
            EmitError::NoTapping { path } => EmitError::NoTapping { path: on(path) },
            EmitError::NoWear { path } => EmitError::NoWear { path: on(path) },
            EmitError::WearSteps { path, step } => EmitError::WearSteps {
                path: on(path),
                step,
            },
            EmitError::WearPlane { path, step } => EmitError::WearPlane {
                path: on(path),
                step,
            },
            EmitError::WearLead {
                path,
                step,
                long,
                least,
            } => EmitError::WearLead {
                path: on(path),
                step,
                long,
                least,
            },
            EmitError::ReadBack { path, differs } => EmitError::ReadBack {
                path: on(path),
                differs,
            },
            EmitError::Machine(_)
            | EmitError::Nothing
            | EmitError::Travel { .. }
            | EmitError::Unreadable(_) => self,
        }
    }
}

/// A line that readies a tool, with its blanks filled.
fn fill(machine: &Machine, line: &str, run: &Run) -> String {
    let words = &machine.words;
    let mut out = String::new();
    // The table was checked, so every line cuts into pieces.
    for piece in pieces(line).unwrap_or_default() {
        match piece {
            Piece::Text(text) => out.push_str(&text),
            Piece::Blank(Blank::Tool) => out.push_str(&run.path.tool.0.to_string()),
            Piece::Blank(Blank::Speed) => out.push_str(&words.speed_number(run.speed)),
            Piece::Blank(Blank::Offset) => out.push_str(&words.offsets[run.offset]),
            Piece::Blank(Blank::Edge) => out.push_str(&EDGE.to_string()),
        }
    }
    out
}

/// Whether the part is moved before a path: whether the path is in
/// another setup than the path before it.
fn moved(runs: &[Run], path: usize) -> bool {
    path > 0 && runs[path].path.setup != runs[path - 1].path.setup
}

/// The joint values a path is written with.
struct Solved {
    /// Each step's values.
    values: Vec<Vec<f64>>,
    /// For each step, the values of the lines written on the way to it
    /// from the step before, before its own: none but where the joints
    /// that turn move and one line would stray from the move the path
    /// means.
    on_way: Vec<Vec<Vec<f64>>>,
}

fn finite(pose: &Pose) -> bool {
    let (tip, axis) = (pose.tip, pose.axis);
    [tip.x, tip.y, tip.z, axis.x, axis.y, axis.z]
        .iter()
        .all(|v| v.is_finite())
}

/// Whether a line from one set of values to another turns a joint that
/// turns: whether it writes one at another number.
pub(crate) fn turns_between(machine: &Machine, from: &[f64], to: &[f64]) -> bool {
    let words = &machine.words;
    machine
        .joints
        .iter()
        .enumerate()
        .any(|(j, joint)| joint.turns() && words.number(from[j]) != words.number(to[j]))
}

/// The feed of a move that turns, as it is written: the inverse of the
/// minutes it takes. `None` where it takes no time, or so long that its
/// feed is written as nothing.
fn inverse_feed(
    machine: &Machine,
    origin: P3,
    from: &[f64],
    to: &[f64],
    feed: f64,
) -> Option<String> {
    let minutes = minutes(machine, origin, from, to, feed, 0.0, 0.0);
    if !(minutes.is_finite() && minutes > 0.0) {
        return None;
    }
    let text = machine.words.number(1.0 / minutes);
    number(&text).filter(|f| *f > 0.0).map(|_| text)
}

/// The joint values of every step of every path, or why one has none.
///
/// The joints that turn are kept as near as they can be to where the step
/// before left them: to where the path before ended for a path's first
/// step, and to nothing for the first path of each setup. Where they move
/// within a path they follow its axis from step to step, and a path whose
/// axis they could follow only by leaping is taken from the other way of
/// reaching its first axis, if they can follow it from there.
fn solve(machine: &Machine, runs: &[Run]) -> Result<Vec<Solved>, EmitError> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let mut all = Vec::with_capacity(runs.len());
    let mut before: Vec<f64> = Vec::new();
    for (path, run) in runs.iter().enumerate() {
        let steps = &run.path.steps;
        match steps.first().map(|s| s.motion) {
            None => return Err(EmitError::Empty { path }),
            Some(Motion::Cut { .. }) => return Err(EmitError::StartsCutting { path }),
            Some(Motion::Reposition) => {}
        }
        if !positive(run.speed) {
            return Err(EmitError::Speed { path });
        }
        if run.offset >= machine.words.offsets.len() {
            return Err(EmitError::Offset { path });
        }
        if run.coolant && machine.words.coolant.is_empty() {
            return Err(EmitError::NoCoolant { path });
        }
        for dwell in run.dwells {
            if dwell.step >= steps.len() || !positive(dwell.seconds) {
                let step = dwell.step;
                return Err(EmitError::Dwell { path, step });
            }
        }

        if moved(runs, path) && machine.words.setup_change.is_empty() {
            return Err(EmitError::SetupChange { path });
        }
        if moved(runs, path) {
            before.clear();
        }
        if !finite(&steps[0].pose) {
            return Err(EmitError::NotFinite { path, step: 0 });
        }
        let starts = machine.ways(&steps[0].pose, run.origin, &before);
        let mut leap = None;
        let mut solved = None;
        for start in starts {
            match follow_path(machine, run, path, start) {
                Ok(found) => {
                    solved = Some(found);
                    break;
                }
                Err(e @ EmitError::Leaps { .. }) => {
                    leap.get_or_insert(e);
                }
                Err(e) => return Err(e),
            }
        }
        let solved = match (solved, leap) {
            (Some(solved), _) => solved,
            (None, Some(leap)) => return Err(leap),
            (None, None) => return Err(EmitError::Axis { path, step: 0 }),
        };
        before = solved.values.last().cloned().unwrap_or(before);
        all.push(solved);
    }
    Ok(all)
}

/// The feed a step that turns the part is made at, in inverse time: its
/// own where it cuts, and the fastest the path cuts at where it does
/// not, so that the tool goes there as the path means it to and no
/// faster than it cuts. A path that never cuts has no feed, and its
/// moves are timed by the joints' most rates alone.
fn turning_feed(path: &Path, step: usize) -> f64 {
    let feed = |motion: Motion| match motion {
        Motion::Cut { feed, .. } => Some(feed),
        Motion::Reposition => None,
    };
    feed(path.steps[step].motion).unwrap_or_else(|| {
        let fastest = path
            .steps
            .iter()
            .filter_map(|s| feed(s.motion))
            .fold(f64::NEG_INFINITY, f64::max);
        if fastest > 0.0 {
            fastest
        } else {
            f64::INFINITY
        }
    })
}

/// The joint values of a path's steps, its first at `start`, each
/// step's the nearest to the step before's.
fn follow_path(
    machine: &Machine,
    run: &Run,
    path: usize,
    start: Vec<f64>,
) -> Result<Solved, EmitError> {
    let steps = &run.path.steps;
    let mut values: Vec<Vec<f64>> = Vec::with_capacity(steps.len());
    let mut on_way: Vec<Vec<Vec<f64>>> = Vec::with_capacity(steps.len());
    values.push(start);
    on_way.push(Vec::new());
    for (step, s) in steps.iter().enumerate().skip(1) {
        if !finite(&s.pose) {
            return Err(EmitError::NotFinite { path, step });
        }
        if let Motion::Cut { feed, .. } = s.motion {
            if !(feed.is_finite() && feed > 0.0) {
                return Err(EmitError::Feed { path, step });
            }
        }
        let near = &values[step - 1];
        let at = machine
            .values_near(&s.pose, run.origin, near)
            .ok_or(EmitError::Axis { path, step })?;
        if !turns_between(machine, near, &at) {
            values.push(at);
            on_way.push(Vec::new());
            continue;
        }
        // A move that turns the part, cutting or not, is held to the move
        // the path means, every point of the tool that cuts.
        let Some(turning) = &machine.words.turning else {
            return Err(EmitError::Turns { path, step });
        };
        let Some(cutting) = run.cutting else {
            return Err(EmitError::Cutting { path, step });
        };
        let between = (&steps[step - 1].pose, &s.pose);
        let mut lines = follow(machine, run.origin, between, near, turning.within, cutting)
            .ok_or(EmitError::Leaps { path, step })?;
        let feed = turning_feed(run.path, step);
        let mut before = near;
        for to in &lines {
            if inverse_feed(machine, run.origin, before, to, feed).is_none() {
                let minutes = minutes(machine, run.origin, before, to, feed, 0.0, 0.0);
                return Err(if minutes > 0.0 {
                    EmitError::Feed { path, step }
                } else {
                    EmitError::Untimed { path, step }
                });
            }
            before = to;
        }
        let own = lines.pop().unwrap_or(at);
        values.push(own);
        on_way.push(lines);
    }
    Ok(Solved { values, on_way })
}

/// Refuses a program that moves a joint farther within one setup than
/// the joint travels: such a program fits nowhere on the machine,
/// wherever the setup is. The values of two setups are measured from
/// two places. Where each path takes a joint, as the machine counts it,
/// is what [`reached`] says.
///
/// A joint's travel is of the spindle's gauge line, and a path's values
/// are of its tool's tip, so along the spindle the values of two tools
/// are measured from two places as well, as far apart as the tools
/// differ in length. The paths whose tools state their length are held
/// together, each moved by its own. A tool that states none is held
/// alone, with every path of the setup it cuts, since nothing says where
/// its values lie from another tool's. Only a slide that moves the tool
/// along the spindle is judged so: any other joint's values are one
/// measure for the whole setup.
fn check_travel(machine: &Machine, runs: &[Run], values: &[Solved]) -> Result<(), EmitError> {
    let mut setups: Vec<_> = runs.iter().map(|run| run.path.setup).collect();
    setups.dedup();
    // How far each path's tool puts the gauge line from the values the
    // path is written with, for each joint.
    let lengths: Vec<_> = runs
        .iter()
        .map(|run| machine.past_offset(P3::ORIGIN, run.gauge))
        .collect();
    // The joints whose values lie a tool's length from the gauge line.
    let along = machine.past_offset(P3::ORIGIN, None);
    for (at, setup) in setups.iter().enumerate() {
        if setups[..at].contains(setup) {
            continue;
        }
        let held = || (0..runs.len()).filter(|path| runs[*path].path.setup == *setup);
        for (j, joint) in machine.joints.iter().enumerate() {
            // The paths measured from one place, and how far from it
            // each one's values are.
            let mut lots: Vec<Vec<(usize, f64)>> = Vec::new();
            let known = held().filter_map(|path| Some((path, lengths[path][j]?)));
            lots.push(known.collect());
            for path in held().filter(|path| lengths[*path][j].is_none()) {
                let tool = runs[path].path.tool;
                match lots[1..]
                    .iter_mut()
                    .find(|lot| runs[lot[0].0].path.tool == tool)
                {
                    Some(lot) => lot.push((path, 0.0)),
                    None => lots.push(vec![(path, 0.0)]),
                }
            }
            for (stated, lot) in lots.iter().enumerate() {
                let of_joint = || {
                    lot.iter().flat_map(|(path, length)| {
                        let solved = &values[*path];
                        let all = solved.values.iter().chain(solved.on_way.iter().flatten());
                        all.map(move |v| v[j] + length)
                    })
                };
                let needs = of_joint().fold(f64::NEG_INFINITY, f64::max)
                    - of_joint().fold(f64::INFINITY, f64::min);
                if needs > joint.travel() + SLACK {
                    return Err(EmitError::Travel {
                        word: joint.word().to_string(),
                        needs,
                        has: joint.travel(),
                        at_gauge: stated == 0 && along[j].is_none(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Where each path takes each joint, as the machine counts it: every
/// value the path is written with, a slide's moved from the work offset
/// to the machine's own count by where the path's setup is and how long
/// its tool is.
fn reached(machine: &Machine, runs: &[Run], solved: &[Solved]) -> Vec<Vec<Reached>> {
    runs.iter()
        .zip(solved)
        .map(|(run, solved)| {
            let past_offset = machine.past_offset(run.origin, run.gauge);
            past_offset
                .iter()
                .enumerate()
                .map(|(j, shift)| {
                    let Some(shift) = shift else {
                        return Reached::NoGauge;
                    };
                    let of_joint = || {
                        let all = solved.values.iter().chain(solved.on_way.iter().flatten());
                        all.map(|v| v[j] + shift)
                    };
                    Reached::Between {
                        least: of_joint().fold(f64::INFINITY, f64::min),
                        greatest: of_joint().fold(f64::NEG_INFINITY, f64::max),
                    }
                })
                .collect()
        })
        .collect()
}

/// What was written: the program's text, every line ended by a line
/// feed, the lines each path wrote, and for each path how many steps
/// each of its lines that moves the tool to a pose stands for.
struct Written {
    text: String,
    lines: Vec<Lines>,
    stands: Vec<Vec<usize>>,
    left_out: Vec<LeftOut>,
    worn: Vec<Vec<String>>,
    /// The first thing a path needs said that the machine's words cannot
    /// say. The text is then no program of the paths.
    unsaid: Option<EmitError>,
}

/// Writes the program.
fn write(
    machine: &Machine,
    runs: &[Run],
    solved: &[Solved],
    shifts: &[Vec<Stretch>],
    says: &Says,
) -> Written {
    let words = &machine.words;
    let turns: Vec<bool> = machine.joints.iter().map(|j| j.turns()).collect();
    let mut out = String::new();
    let written = Cell::new(0);
    let mut wrote = Vec::with_capacity(runs.len());
    let mut all_stand = Vec::with_capacity(runs.len());
    let mut all_left: Vec<LeftOut> = Vec::with_capacity(runs.len());
    let mut all_worn: Vec<Vec<String>> = Vec::with_capacity(runs.len());
    // Whether any line of the program is fed in inverse time.
    let mut any_inverse = false;
    let mut unsaid: Option<EmitError> = None;
    let cancel = words.cycles.as_ref().and_then(|c| c.cancel.as_deref());
    let mut line = |text: &str| {
        out.push_str(text);
        out.push('\n');
        written.set(written.get() + 1);
        written.get()
    };
    let joints_at = |v: &[f64], which: &dyn Fn(usize) -> bool| -> String {
        machine
            .joints
            .iter()
            .enumerate()
            .filter(|(j, _)| which(*j))
            .map(|(j, joint)| format!(" {}{}", joint.word(), words.number(v[j])))
            .collect()
    };
    let mut last = 0;
    for text in &words.start {
        last = line(text);
    }
    // What a comment says is written as the machine writes one, in as
    // many lines as that takes.
    let commented = |text: &String| match &words.comment {
        Some(comment) => comment.lines(text),
        None => Vec::new(),
    };
    for text in says.first.iter().flat_map(commented) {
        last = line(&text);
    }
    let shared = words.shared();
    // What the program has said of the brake, and the value the joint
    // it holds was last written at.
    let braked = machine.brakes();
    let mut held = vec![Held::Unsaid; machine.joints.len()];
    let mut turned_to: Vec<Option<String>> = vec![None; machine.joints.len()];
    // Whether the lines last written give feeds in inverse time, and the
    // word that gives them as a length a minute again.
    let mut inverse = false;
    let per_minute = words.turning.as_ref().map(|t| t.per_minute.as_str());
    let inverse_time = words.turning.as_ref().map(|t| t.inverse_time.as_str());
    for (path, (run, solved)) in runs.iter().zip(solved).enumerate() {
        let (values, on_way) = (&solved.values, &solved.on_way);
        let moved = moved(runs, path);
        if moved {
            for text in &words.setup_change {
                last = line(text);
            }
        }
        // The lines the stop before ended with that this ready begins
        // with are written once, and are both paths'.
        let skip = if path > 0 && !moved { shared } else { 0 };
        let first = last + 1 - skip;
        let said = says.paths.get(path).filter(|text| !text.is_empty());
        for text in said.into_iter().flat_map(commented) {
            line(&text);
        }
        // A line that would say what the path before said, where the
        // part has not been moved since, is left out where the path does
        // not say it again.
        let before = path.checked_sub(1).filter(|_| !moved).map(|b| &runs[b]);
        let mut left = LeftOut::default();
        for text in &words.ready[skip..] {
            let filled = fill(machine, text, run);
            let said = before.is_some_and(|before| fill(machine, text, before) == filled);
            let same_tool = before.is_some_and(|before| before.path.tool == run.path.tool);
            if said && run.restate.leaves(text, same_tool) {
                left.ready.push(filled);
            } else {
                line(&filled);
            }
        }
        if run.coolant {
            for text in &words.coolant {
                line(text);
            }
        }
        // The tool comes from wherever it was taken clear to. The part
        // is turned first, while the tool is clear of it. The tool then
        // goes across and along the spindle after, so that it comes down
        // onto the first pose and not through what is beside it.
        if turns.iter().any(|t| *t) {
            let turn = joints_at(&values[0], &|j| turns[j]);
            for &(j, brake) in &braked {
                let to = words.number(values[0][j]);
                if let Some(told) = held[j].before(turned_to[j].as_ref() != Some(&to)) {
                    for text in brake.lines(told) {
                        line(text);
                    }
                    held[j] = told;
                } else {
                    left.brakes.push(brake.joint.clone());
                }
            }
            line(&format!("{}{turn}", words.rapid));
            for &(j, brake) in &braked {
                let first = words.number(values[0][j]);
                let still = values
                    .iter()
                    .chain(on_way.iter().flatten())
                    .all(|v| words.number(v[j]) == first);
                if let Some(told) = held[j].for_path(still) {
                    for text in brake.lines(told) {
                        line(text);
                    }
                    held[j] = told;
                }
                turned_to[j] = values.last().map(|v| words.number(v[j]));
            }
        }
        if let Some(across) = machine.goes_across() {
            let across = joints_at(&values[0], &|j| across[j]);
            line(&format!("{}{across}", words.rapid));
        }
        let steps = &run.path.steps;
        // The feed of each step as it is written, and the last of the
        // steps after it that cut at the same feed with nothing between.
        let feeds: Vec<Option<String>> = steps
            .iter()
            .map(|s| match s.motion {
                Motion::Reposition => None,
                Motion::Cut { feed, .. } => Some(words.feed_number(feed)),
            })
            .collect();
        let mut stops: Vec<usize> = (0..steps.len()).collect();
        for step in (0..steps.len().saturating_sub(1)).rev() {
            if feeds[step].is_some() && feeds[step] == feeds[step + 1] {
                stops[step] = stops[step + 1];
            }
        }
        // The values as they read once written, which an arc is fitted
        // through. Only a machine that takes arcs needs them.
        let as_written: Vec<Vec<f64>> = match &words.arcs {
            None => Vec::new(),
            Some(_) => values
                .iter()
                .map(|v| v.iter().map(|x| words.written(*x)).collect())
                .collect(),
        };
        let chain = Chain {
            machine,
            origin: run.origin,
            values,
            written: &as_written,
        };
        let mut fed = String::new();
        // What the last move said: its word, each joint's number, and
        // the line it was, which is the line last written unless one
        // that is no move came after it.
        let mut word_said: Option<&str> = None;
        let mut at_said: Vec<Option<String>> = vec![None; machine.joints.len()];
        let mut move_line = 0;
        let mut stands = Vec::with_capacity(steps.len());
        let mut step_lines = Vec::with_capacity(steps.len());
        // The plane the lines of this path have chosen.
        let mut chosen = None;
        // The words for wear compensation each step's line holds, a
        // space before them, with the plane the shift comes on in. A
        // step whose line holds some is written as a straight move.
        let mut turns_wear: Vec<Option<(String, Option<usize>)>> = vec![None; steps.len()];
        let mut worn: Vec<String> = Vec::new();
        let no_shifts = Vec::new();
        for stretch in shifts.get(path).unwrap_or(&no_shifts) {
            let Some(wearing) = &words.wear else {
                continue;
            };
            let (on, off) = wear::said(wearing, stretch, run.path.tool.0);
            if !worn.contains(&on) {
                worn.push(on.clone());
            }
            turns_wear[stretch.on] = Some((format!(" {on}"), Some(stretch.plane)));
            turns_wear[stretch.off] = Some((format!(" {off}"), None));
        }
        // Whether the line last written is of a cycle that is not ended,
        // the line that has it made after every move where there is one,
        // and whether the steps last written were a hole of a cycle.
        let mut cycling = false;
        let mut calling: Option<String> = None;
        let mut holed = false;
        let alone = words.wear.as_ref().is_some_and(|w| w.alone);
        // The line a step's wait is written with, after the step's own.
        // A wait no line says is kept as what the words cannot say.
        let wait_after = |step: usize, unsaid: &mut Option<EmitError>| {
            let wait = run.dwells.iter().find(|d| d.step == step)?;
            let said = machine.wait_line(wait.seconds);
            if said.is_none() {
                unsaid.get_or_insert(EmitError::NoDwell { path });
            }
            said
        };
        let mut step = 0;
        while step < steps.len() {
            // The steps from this one that are one hole are one line of a
            // cycle the machine states.
            if let Some(hole) = machine.hole_at(run, values, on_way, step) {
                if std::mem::take(&mut inverse) {
                    line(per_minute.unwrap_or_default());
                }
                // A cycle that is made once is written after one that
                // goes on is ended, and a cycle that is made after every
                // move is called once for the holes it is the same for.
                let called = hole.call.is_some() && calling == hole.call;
                if cycling && !called && (hole.call.is_some() || !hole.ends) {
                    line(cancel.unwrap_or_default());
                }
                // The feed, where the cycle's line does not hold it and
                // the line before did not say it.
                let feed_line = hole
                    .feed
                    .as_ref()
                    .filter(|feed| **feed != fed)
                    .and_then(|feed| machine.cycle_feed_line(feed));
                if let Some(feed) = hole.feed.as_ref().filter(|_| feed_line.is_some()) {
                    fed.clone_from(feed);
                }
                // The move to the hole, where the cycle's line does not
                // say where the hole is.
                let to_hole = format!("{}{}", words.rapid, joints_at(&values[step], &|_| true));
                let at = match &hole.call {
                    Some(call) => {
                        if let Some(feed) = &feed_line {
                            line(feed);
                        }
                        if !called {
                            line(call);
                            calling = Some(call.clone());
                        }
                        line(&to_hole)
                    }
                    None => {
                        if hole.lead > 0 {
                            let at = line(&to_hole);
                            stands.push(1);
                            step_lines.push(at);
                        }
                        if let Some(feed) = &feed_line {
                            line(feed);
                        }
                        line(&hole.text)
                    }
                };
                let stood = match &hole.call {
                    Some(_) => hole.steps,
                    None => hole.steps - hole.lead,
                };
                cycling = hole.ends;
                if hole.feed.is_none() {
                    fed.clear();
                }
                holed = true;
                stands.extend(std::iter::repeat_n(1, stood));
                step_lines.extend(std::iter::repeat_n(at, stood));
                step += hole.steps;
                continue;
            }
            if std::mem::take(&mut cycling) {
                line(cancel.unwrap_or_default());
                calling = None;
            }
            // A feed the line before a cycle said is said again by the
            // next cut.
            if std::mem::take(&mut holed) {
                fed.clear();
            }
            // A cut of a tap that is no step of a cycle cannot be said.
            if run.pitch.is_some() && feeds[step].is_some() {
                unsaid.get_or_insert(EmitError::NoTapping { path });
            }
            // The steps after the one before this that cut at this one's
            // feed may be an arc from where that one ended.
            let fit = match (&words.arcs, &feeds[step]) {
                (Some(_), Some(feed)) if step > 0 && turns_wear[step].is_none() => {
                    // An arc ends before a step whose line turns wear
                    // compensation on or off.
                    let stop = (step..=stops[step])
                        .take_while(|s| turns_wear[*s].is_none())
                        .last()
                        .unwrap_or(step);
                    chain.longest(step - 1, stop).map(|fit| (fit, feed))
                }
                _ => None,
            };
            if let (Some((fit, feed)), Some(arcs)) = (fit, &words.arcs) {
                if std::mem::take(&mut inverse) {
                    line(per_minute.unwrap_or_default());
                    fed.clear();
                }
                let plane = &arcs.planes[fit.plane];
                if let Some(select) = plane.select.as_ref().filter(|_| chosen != Some(fit.plane)) {
                    line(select);
                }
                chosen = Some(fit.plane);
                let word = if fit.clockwise {
                    &arcs.clockwise
                } else {
                    &arcs.counter
                };
                let slides = &plane.slides;
                let centre_words = plane.centre_words();
                for piece in &fit.pieces {
                    let (from, to) = (&as_written[step - 1], &as_written[piece.last]);
                    // The plane's slides, and a joint that is not of the
                    // plane only where it moves, which is a helix.
                    let moved = joints_at(&values[piece.last], &|j| {
                        slides.iter().any(|w| w == machine.joints[j].word()) || from[j] != to[j]
                    });
                    let mut text = format!(
                        "{word}{moved} {}{} {}{}",
                        centre_words[0],
                        words.number(piece.offsets[0]),
                        centre_words[1],
                        words.number(piece.offsets[1]),
                    );
                    // After a line that is no move the feed is said
                    // again, and no joint is taken as said.
                    if written.get() != move_line {
                        fed.clear();
                        at_said.fill(None);
                    }
                    if run.restate.whole() || *feed != fed {
                        text.push_str(&format!(" {}{feed}", words.feed_rate));
                        fed.clone_from(feed);
                    }
                    let at = line(&text);
                    word_said = Some(word.as_str());
                    for (j, joint) in machine.joints.iter().enumerate() {
                        if slides.iter().any(|w| w == joint.word()) || from[j] != to[j] {
                            at_said[j] = Some(words.number(values[piece.last][j]));
                        }
                    }
                    move_line = at;
                    let count = piece.last + 1 - step;
                    stands.push(count);
                    step_lines.extend(std::iter::repeat_n(at, count));
                    step = piece.last + 1;
                    if let Some(wait) = wait_after(piece.last, &mut unsaid) {
                        line(&wait);
                    }
                }
                continue;
            }
            // The lines on the way to the step, then its own. Where the
            // step turns the part, each is fed in inverse time, whether or
            // not the step cuts.
            let mut from = step.checked_sub(1).map(|before| &values[before]);
            let turns = from.is_some_and(|from| turns_between(machine, from, &values[step]));
            let mut at = 0;
            // The shift comes on in the plane it is made in.
            let shifted = match &turns_wear[step] {
                None => "",
                Some((said, plane)) => {
                    let select = plane
                        .filter(|plane| chosen != Some(*plane))
                        .and_then(|plane| words.arcs.as_ref()?.planes[plane].select.as_ref());
                    if let Some(select) = select {
                        line(select);
                    }
                    chosen = plane.or(chosen);
                    if alone {
                        // The words are a line of their own before the
                        // move, which is fed a length a minute.
                        if std::mem::take(&mut inverse) {
                            line(per_minute.unwrap_or_default());
                            fed.clear();
                        }
                        line(said.trim_start());
                        ""
                    } else {
                        said.as_str()
                    }
                }
            };
            for (k, to) in on_way[step].iter().chain([&values[step]]).enumerate() {
                let all = joints_at(to, &|_| true);
                let timed = match from {
                    Some(from) if turns => {
                        let feed = turning_feed(run.path, step);
                        inverse_feed(machine, run.origin, from, to, feed)
                    }
                    _ => None,
                };
                at = match (&feeds[step], timed) {
                    (_, Some(timed)) => {
                        if !std::mem::replace(&mut inverse, true) {
                            line(inverse_time.unwrap_or_default());
                            any_inverse = true;
                        }
                        word_said = Some(words.feed.as_str());
                        line(&format!("{}{all} {}{timed}", words.feed, words.feed_rate))
                    }
                    (feed, None) => {
                        if std::mem::take(&mut inverse) {
                            line(per_minute.unwrap_or_default());
                            fed.clear();
                        }
                        // The first move after a line that is no move is
                        // written whole, and so is one whose line turns
                        // wear compensation on or off.
                        let fresh = word_said.is_none() || written.get() != move_line;
                        if fresh {
                            fed.clear();
                        }
                        let whole = run.restate.whole() || fresh || !shifted.is_empty();
                        let kind = match feed {
                            None => words.rapid.as_str(),
                            Some(_) => words.feed.as_str(),
                        };
                        let changed = |j: usize| at_said[j].as_ref() != Some(&words.number(to[j]));
                        // A move that changes no number says every joint.
                        let moving = if whole || !(0..to.len()).any(changed) {
                            all.clone()
                        } else {
                            joints_at(to, &changed)
                        };
                        let word = if whole || word_said != Some(kind) {
                            kind
                        } else {
                            ""
                        };
                        let mut text = format!("{word}{shifted}{moving}");
                        if let Some(feed) = feed {
                            if run.restate.whole() || *feed != fed {
                                text.push_str(&format!(" {}{feed}", words.feed_rate));
                                fed.clone_from(feed);
                            }
                        }
                        word_said = Some(kind);
                        line(text.trim_start())
                    }
                };
                at_said = to.iter().map(|v| Some(words.number(*v))).collect();
                move_line = at;
                stands.push(usize::from(k == on_way[step].len()));
                from = Some(to);
            }
            step_lines.push(at);
            if let Some(wait) = wait_after(step, &mut unsaid) {
                line(&wait);
            }
            step += 1;
        }
        if cycling {
            line(cancel.unwrap_or_default());
        }
        if std::mem::take(&mut inverse) {
            line(per_minute.unwrap_or_default());
        }
        for text in &words.stop {
            last = line(text);
        }
        wrote.push(Lines {
            first,
            last,
            steps: step_lines,
        });
        all_stand.push(stands);
        all_left.push(left);
        all_worn.push(worn);
    }
    // A path's feeds are read a length a minute only if the control was
    // left reading them so, unless a line that readies its tool says it.
    let readied = |word: &str| {
        let says = |line: &String| line.split_whitespace().any(|w| w == word);
        words.ready.iter().any(says)
    };
    if let Some(word) = per_minute.filter(|word| any_inverse && !readied(word)) {
        for left in &mut all_left {
            left.feed_mode = Some(word.to_string());
        }
    }
    // The tool was taken clear by the last stop, so the part may turn.
    if let Some(ending) = machine.ending() {
        for &(j, brake) in &braked {
            let Some((_, value)) = words.end_at.iter().find(|(w, _)| *w == brake.joint) else {
                continue;
            };
            let to = words.number(*value);
            if let Some(told) = held[j].before(turned_to[j].as_ref() != Some(&to)) {
                for text in brake.lines(told) {
                    line(text);
                }
            }
        }
        line(&ending);
    }
    for text in &words.end {
        line(text);
    }
    Written {
        text: out,
        lines: wrote,
        stands: all_stand,
        left_out: all_left,
        worn: all_worn,
        unsaid,
    }
}

/// A number as this crate writes one: digits, a point and digits, with a
/// sign before them or none.
pub(crate) fn number(text: &str) -> Option<f64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let plain = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.ends_with(|c: char| c.is_ascii_digit())
        && digits.matches('.').count() <= 1;
    if plain {
        text.parse().ok()
    } else {
        None
    }
}

/// What the lines that ready a tool have said so far.
#[derive(Default)]
struct Readied {
    tool: Option<u32>,
    speed: Option<f64>,
    offset: Option<usize>,
}

impl Readied {
    /// Takes what a line that was left out would have said: what the
    /// section before said in each of its blanks.
    fn carry(&mut self, due: &str, before: &Section) -> Result<(), Fault> {
        for piece in pieces(due).unwrap_or_default() {
            let Piece::Blank(blank) = piece else {
                continue;
            };
            let differs = match blank {
                Blank::Tool => {
                    let tool = before.tool.0;
                    self.tool.replace(tool).is_some_and(|t| t != tool)
                }
                Blank::Speed => {
                    let speed = before.speed;
                    self.speed.replace(speed).is_some_and(|s| s != speed)
                }
                Blank::Offset => {
                    let offset = before.offset;
                    self.offset.replace(offset).is_some_and(|o| o != offset)
                }
                Blank::Edge => false,
            };
            if differs {
                return Err(Fault::Filled(blank.name()));
            }
        }
        Ok(())
    }
}

/// Reads one line that readies a tool against the line of the table it
/// should be, and takes what its blanks hold.
fn read_ready(machine: &Machine, due: &str, line: &str, said: &mut Readied) -> Result<(), Fault> {
    let expected = || Fault::Expected(due.to_string());
    let pieces = pieces(due).ok_or_else(expected)?;
    let mut rest = line;
    for (i, piece) in pieces.iter().enumerate() {
        let blank = match piece {
            Piece::Text(text) => {
                rest = rest.strip_prefix(text.as_str()).ok_or_else(expected)?;
                continue;
            }
            Piece::Blank(blank) => *blank,
        };
        // A blank runs to the text that follows it, or to the line's end.
        let end = match pieces.get(i + 1) {
            Some(Piece::Text(next)) => rest.find(next.as_str()).ok_or_else(expected)?,
            _ => rest.len(),
        };
        let (held, after) = rest.split_at(end);
        rest = after;
        let wrong = Fault::Filled(blank.name());
        match blank {
            Blank::Tool => {
                let digits = !held.is_empty() && held.chars().all(|c| c.is_ascii_digit());
                let tool: u32 = held.parse().ok().filter(|_| digits).ok_or(wrong.clone())?;
                if said.tool.replace(tool).is_some_and(|t| t != tool) {
                    return Err(wrong);
                }
            }
            Blank::Speed => {
                let speed = number(held).ok_or(wrong.clone())?;
                if said.speed.replace(speed).is_some_and(|s| s != speed) {
                    return Err(wrong);
                }
            }
            Blank::Offset => {
                let offset = machine
                    .words
                    .offsets
                    .iter()
                    .position(|o| o == held)
                    .ok_or(wrong.clone())?;
                if said.offset.replace(offset).is_some_and(|o| o != offset) {
                    return Err(wrong);
                }
            }
            Blank::Edge => {
                if held != EDGE.to_string() {
                    return Err(wrong);
                }
            }
        }
    }
    if rest.is_empty() {
        Ok(())
    } else {
        Err(expected())
    }
}

/// Reads one line that moves. The joints' values and the feed carry over
/// from the lines before it, and `chosen` is the plane the lines before
/// it chose for arcs.
fn read_move(
    machine: &Machine,
    line: &str,
    at: &mut [Option<f64>],
    fed: &mut Option<f64>,
    chosen: Option<usize>,
    inverse: bool,
) -> Result<Option<Move>, Fault> {
    let words = &machine.words;
    let mut tokens = line.split(' ');
    let first = tokens.next().unwrap_or("");
    let clockwise = words.round(first);
    let cuts = first == words.feed || clockwise.is_some();
    let known = |at: &[Option<f64>]| at.iter().all(|v| v.is_some());
    if cuts && !known(at) {
        return Err(Fault::CutFromNowhere);
    }
    // The plane an arc lies in, with its joints and where the arc starts.
    let round = match (clockwise, &words.arcs) {
        (Some(clockwise), Some(arcs)) => {
            let plane = match chosen {
                Some(plane) => plane,
                None if arcs.planes.len() == 1 && arcs.planes[0].select.is_none() => 0,
                None => return Err(Fault::NoPlane),
            };
            let span = machine.span(plane).ok_or(Fault::NoPlane)?;
            let start = [at[span.first], at[span.second]].map(|v| v.unwrap_or(0.0));
            Some((clockwise, plane, span, start, arcs.helix))
        }
        _ => None,
    };
    let feed_slot = at.len();
    let mut given = vec![false; feed_slot + 3];
    let mut offsets = [None, None];
    for token in tokens {
        let bad = || Fault::Word(token.to_string());
        let value = |word: &str| token.strip_prefix(word).and_then(number);
        let centre = || {
            let (_, plane, ..) = round.as_ref()?;
            let named = machine.words.arcs.as_ref()?.planes[*plane].centre_words();
            (0..2).find_map(|i| value(&named[i]).map(|v| (feed_slot + 1 + i, v)))
        };
        let (slot, v) = machine
            .joints
            .iter()
            .enumerate()
            .find_map(|(j, joint)| value(joint.word()).map(|v| (j, v)))
            .or_else(centre)
            .or_else(|| value(&words.feed_rate).map(|v| (feed_slot, v)))
            .ok_or_else(bad)?;
        if std::mem::replace(&mut given[slot], true) {
            return Err(Fault::Twice(token.to_string()));
        }
        if slot < feed_slot {
            if let Some((_, _, span, _, helix)) = &round {
                let of_plane = slot == span.first || slot == span.second;
                if !(of_plane || (slot == span.third && *helix)) {
                    return Err(Fault::ArcMoves(token.to_string()));
                }
            }
            at[slot] = Some(v);
        } else if slot > feed_slot {
            offsets[slot - feed_slot - 1] = Some(v);
        } else if cuts {
            *fed = Some(v);
        } else {
            return Err(Fault::FeedOnRapid);
        }
    }
    let arc = match round {
        None => None,
        Some((clockwise, plane, _, start, _)) => match offsets {
            [Some(i), Some(j)] if i != 0.0 || j != 0.0 => Some(Arc {
                plane,
                centre: [start[0] + i, start[1] + j],
                clockwise,
            }),
            _ => return Err(Fault::Centre),
        },
    };
    // A feed in inverse time is the move's own and is given on its line.
    let feed = if cuts {
        if inverse && !given[feed_slot] {
            return Err(Fault::NoFeed);
        }
        Some(fed.ok_or(Fault::NoFeed)?)
    } else {
        None
    };
    // Until every joint's value has been given the tool is on its way to
    // a pose and not yet at one.
    let values: Option<Vec<f64>> = at.iter().copied().collect();
    Ok(values.map(|values| Move {
        values,
        feed,
        arc,
        held: Vec::new(),
        inverse: cuts && inverse,
        dwell: None,
        shift: None,
    }))
}

/// Reads a program written with a machine's words back into what it
/// says: for each tool readied, the moves made with it, as joint values.
///
/// It reads what [`emit`] writes and nothing more: the table's lines in
/// their order, and between them lines that move. A line that readies a
/// tool may be missing where [`Restate`] lets a path leave it out, and what
/// it would have said is then what the path before said. A straight move
/// may lack its word, which is then the word of the move before it, and
/// a joint, which then stands where it stood. A line written
/// as the machine writes a comment is left out wherever it stands.
///
/// A program of a machine that states the units its programs may be
/// written in is read in the unit whose word its first lines hold, and
/// what is read is given in millimetres.
pub fn read(machine: &Machine, text: &str) -> Result<Vec<Section>, ReadError> {
    read_lines(machine, text).map(|(sections, _)| sections)
}

/// Where a section read from a program stands in it, by its lines,
/// counted from one with the comments among them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionLines {
    /// The first of its lines: the first that readies its tool, or the
    /// first of those that stop the program for the part to be moved.
    pub first: usize,
    /// The last of its lines, which stops its tool.
    pub last: usize,
    /// The line each of its moves was read from, in the moves' order. A
    /// line of a cycle is the line of every move it stands for.
    pub moves: Vec<usize>,
}

/// Reads a program as [`read`] does, and says besides where each section
/// stands in it.
pub fn read_lines(
    machine: &Machine,
    text: &str,
) -> Result<(Vec<Section>, Vec<SectionLines>), ReadError> {
    machine.check().map_err(|e| ReadError {
        line: 1,
        fault: Fault::Machine(e),
    })?;
    let words = &machine.words;
    let begins = |writes: &&Writes| {
        let start = words.start_in(writes);
        let mut lines = text.split('\n');
        start.iter().all(|due| lines.next() == Some(due.as_str()))
    };
    let mut stand = Vec::new();
    let Some(writes) = words.writes.iter().find(begins).or(words.writes.first()) else {
        let sections = read_plain_lines(machine, text, &|_| true, &mut stand)?;
        return Ok((sections, stand));
    };
    let per = writes.unit.mm();
    let measured = machine.in_unit(writes);
    let mut sections = read_plain_lines(&measured, text, &|_| true, &mut stand)?;
    for m in sections.iter_mut().flat_map(|s| &mut s.moves) {
        for (value, joint) in m.values.iter_mut().zip(&machine.joints) {
            if !joint.turns() {
                *value *= per;
            }
        }
        if !m.inverse {
            m.feed = m.feed.map(|feed| feed * per);
        }
        if let Some(arc) = &mut m.arc {
            arc.centre = arc.centre.map(|c| c * per);
        }
    }
    Ok((sections, stand))
}

/// Reads a program of a machine that states no units. `leaves` says, for
/// each section by its place, whether its lines that ready a tool may be
/// left out.
pub(crate) fn read_plain(
    machine: &Machine,
    text: &str,
    leaves: &dyn Fn(usize) -> bool,
) -> Result<Vec<Section>, ReadError> {
    read_plain_lines(machine, text, leaves, &mut Vec::new())
}

/// Reads a program as [`read_plain`] does, and puts where each section
/// stands in it in `stand`.
fn read_plain_lines(
    machine: &Machine,
    text: &str,
    leaves: &dyn Fn(usize) -> bool,
    stand: &mut Vec<SectionLines>,
) -> Result<Vec<Section>, ReadError> {
    machine.check().map_err(|e| ReadError {
        line: 1,
        fault: Fault::Machine(e),
    })?;
    let words = &machine.words;
    // A comment says nothing to the machine and is left out. A line is
    // still named by its place among them all.
    let all = text.strip_suffix('\n').unwrap_or(text).split('\n');
    let comment = |line: &str| words.comment.as_ref().is_some_and(|c| c.is(line));
    let (places, lines): (Vec<usize>, Vec<&str>) =
        all.clone().enumerate().filter(|(_, l)| !comment(l)).unzip();
    let count = all.count();
    let mut n = 0;
    let fail = |n: usize, fault: Fault| ReadError {
        line: places.get(n).map_or(count + n - places.len(), |at| *at) + 1,
        fault,
    };
    // Takes the next line, which must be this line of the table.
    let exact = |n: &mut usize, due: &str| match lines.get(*n) {
        None => Err(fail(*n, Fault::Ends(due.to_string()))),
        Some(line) if *line == due => {
            *n += 1;
            Ok(())
        }
        Some(_) => Err(fail(*n, Fault::Expected(due.to_string()))),
    };
    for due in &words.start {
        exact(&mut n, due)?;
    }
    let mut sections = Vec::new();
    let ending = machine.ending();
    let end: Vec<&str> = ending
        .iter()
        .chain(&words.end)
        .map(String::as_str)
        .collect();
    let brakes = machine.brakes();
    // Whether these lines begin with those.
    let begins = |n: usize, said: &[String]| {
        let rest = &lines[n.min(lines.len())..];
        rest.len() >= said.len() && rest.iter().zip(said).all(|(a, b)| a == b)
    };
    // Where the program ends with a turn, the brakes it moves may be
    // released before it.
    let ends = |n: usize| {
        let mut at = n.min(lines.len());
        while let Some((_, brake)) = brakes
            .iter()
            .find(|(_, b)| ending.is_some() && begins(at, &b.release))
        {
            at += brake.release.len();
        }
        lines[at..] == end[..]
    };
    // What the lines have said of each joint's brake, over the whole
    // program.
    let mut held = vec![Held::Unsaid; machine.joints.len()];
    // Whether the lines have said that feeds are in inverse time.
    let mut inverse = false;
    // The lines that tell a brake to hold or to let go, if these lines
    // begin with them: which joint's, what they tell it, and how many.
    let told = |n: usize| {
        brakes.iter().find_map(|&(j, brake)| {
            [Held::Clamped, Held::Released]
                .into_iter()
                .find(|tell| begins(n, brake.lines(*tell)))
                .map(|tell| (j, tell, brake.lines(tell).len()))
        })
    };
    let change: Vec<&str> = words.setup_change.iter().map(String::as_str).collect();
    let shared = words.shared();
    // The line of the program that the line at this place among those
    // that are no comment is.
    let line_at = |n: usize| places.get(n).map_or(count, |at| at + 1);
    while !ends(n) {
        let first = line_at(n);
        let mut read_from: Vec<usize> = Vec::new();
        let moved = !change.is_empty() && lines[n.min(lines.len())..].starts_with(&change);
        if moved {
            n += change.len();
        }
        // The lines the stop before ended with were the first of these,
        // and hold no blank.
        let skip = if sections.is_empty() || moved {
            0
        } else {
            shared
        };
        let mut said = Readied::default();
        let before = sections.last().filter(|_| !moved);
        let leaves = leaves(sections.len());
        for due in &words.ready[skip..] {
            // A line that may be left out and is not there was left out.
            if let Some(before) = before.filter(|_| leaves && left_alone(due)) {
                let mut alone = Readied::default();
                let reads = |line: &&str| read_ready(machine, due, line, &mut alone).is_ok();
                if !lines.get(n).is_some_and(reads) {
                    said.carry(due, before).map_err(|fault| fail(n, fault))?;
                    continue;
                }
            }
            let line = lines
                .get(n)
                .ok_or_else(|| fail(n, Fault::Ends(due.clone())))?;
            read_ready(machine, due, line, &mut said).map_err(|fault| fail(n, fault))?;
            n += 1;
        }
        let coolant = !words.coolant.is_empty()
            && lines[n.min(lines.len())..]
                .iter()
                .take(words.coolant.len())
                .eq(words
                    .coolant
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .iter());
        if coolant {
            n += words.coolant.len();
        }
        let mut at = vec![None; machine.joints.len()];
        let mut fed = None;
        let mut moves = Vec::new();
        let mut chosen = None;
        // Whether the line last read is of a cycle that is not ended.
        let mut cycling = false;
        // The cycle the lines read have had made after every move, where
        // they have.
        let mut modal: Option<Hole> = None;
        // The shift the lines read have turned on and not yet off, and
        // what a line of its own has said of the shift for the move
        // after it.
        let mut shift: Option<Shift> = None;
        let mut pending: Option<Option<bool>> = None;
        // The word of the straight move read last, where no other line
        // was read since: a move with no word of its own is made with it.
        let mut carried: Option<&str> = None;
        // A line with no word of its own that says where a joint goes,
        // which is not the first line that stops the tool.
        let wordless = |line: &str| {
            let first = line.split(' ').next().unwrap_or("");
            let joint = |j: &Joint| first.strip_prefix(j.word()).and_then(number).is_some();
            machine.joints.iter().any(joint) && words.stop.first().is_none_or(|stop| stop != line)
        };
        // The feed a hole is cut at: its line's own, a tap's pitch for
        // each turn of the spindle, or the feed last said.
        let speed = said.speed;
        let hole_feed = |hole: &Hole, fed: Option<f64>| {
            let turned = match (hole.speed, speed) {
                (Some(said), Some(readied)) if said != readied => {
                    return Err(Fault::Filled("speed"));
                }
                (said, readied) => said.or(readied),
            };
            let pitched = hole.pitch.zip(turned).map(|(pitch, turns)| pitch * turns);
            hole.feed.or(pitched).or(fed).ok_or(Fault::NoFeed)
        };
        loop {
            if let Some((j, tell, count)) = told(n) {
                held[j] = tell;
                n += count;
                carried = None;
                continue;
            }
            // A move with no word of its own is read as if it held the
            // word of the move before it.
            let worded = lines
                .get(n)
                .zip(carried)
                .filter(|(line, _)| wordless(line))
                .map(|(line, word)| format!("{word} {line}"));
            carried = None;
            // A wait, a hole of a cycle or the end of one.
            if let Some(said) = lines.get(n).and_then(|line| machine.said(line)) {
                if shift.is_some() || pending.is_some() {
                    return Err(fail(n, Fault::Wear));
                }
                let out_of_place = || fail(n, Fault::Cycle);
                match said {
                    Said::Wait(seconds) => {
                        let last = moves.last_mut().filter(|m: &&mut Move| m.dwell.is_none());
                        match last.filter(|_| !cycling) {
                            Some(last) => last.dwell = Some(seconds),
                            None => return Err(out_of_place()),
                        }
                    }
                    Said::Cancel => {
                        if !std::mem::take(&mut cycling) {
                            return Err(out_of_place());
                        }
                        modal = None;
                    }
                    Said::Feed(feed) => {
                        if inverse {
                            return Err(out_of_place());
                        }
                        fed = Some(feed);
                    }
                    Said::Modal(hole) => {
                        if inverse || cycling {
                            return Err(out_of_place());
                        }
                        modal = Some(hole);
                        cycling = true;
                    }
                    Said::Hole(hole) => {
                        if modal.is_some() {
                            return Err(out_of_place());
                        }
                        let from: Option<Vec<f64>> = at.iter().copied().collect();
                        let from = from.ok_or_else(|| fail(n, Fault::CutFromNowhere))?;
                        let feed = hole_feed(&hole, fed).map_err(|f| fail(n, f))?;
                        let made = machine.hole_moves(&hole, &from, feed);
                        let made = made.filter(|_| !inverse).ok_or_else(out_of_place)?;
                        if let Some(last) = made.last() {
                            at = last.values.iter().copied().map(Some).collect();
                        }
                        read_from.extend(made.iter().map(|_| line_at(n)));
                        moves.extend(made.into_iter().map(|m| Move {
                            held: held.clone(),
                            ..m
                        }));
                        cycling = hole.across.is_some();
                    }
                }
                n += 1;
                continue;
            }
            if cycling {
                // A cycle made after every move is made where a move
                // that does not cut takes the tool, and after no other
                // line.
                let out_of_place = || fail(n, Fault::Cycle);
                let hole = modal.as_ref().ok_or_else(out_of_place)?;
                let line = lines.get(n).ok_or_else(out_of_place)?;
                if inverse || line.split(' ').next() != Some(words.rapid.as_str()) {
                    return Err(out_of_place());
                }
                let to = read_move(machine, line, &mut at, &mut fed, chosen, inverse)
                    .map_err(|f| fail(n, f))?
                    .ok_or_else(out_of_place)?;
                let feed = hole_feed(hole, fed).map_err(|f| fail(n, f))?;
                let made = machine.hole_moves(hole, &to.values, feed);
                let made = made.ok_or_else(out_of_place)?;
                if let Some(last) = made.last() {
                    at = last.values.iter().copied().map(Some).collect();
                }
                for m in std::iter::once(to).chain(made) {
                    read_from.push(line_at(n));
                    moves.push(Move {
                        held: held.clone(),
                        ..m
                    });
                }
                n += 1;
                continue;
            }
            // Words for wear compensation that are a line of their own
            // say what the move after them is made with.
            let lone = words.wear.as_ref().filter(|wearing| wearing.alone);
            let lone = lone.zip(said.tool).zip(lines.get(n));
            if let Some(turn) = lone.and_then(|((w, tool), line)| wear::alone(w, tool, line)) {
                if pending.replace(turn).is_some() {
                    return Err(fail(n, Fault::Wear));
                }
                n += 1;
                continue;
            }
            let line = match (&worded, lines.get(n)) {
                (Some(worded), _) => worded.as_str(),
                (None, Some(line)) if words.moves(line) => line,
                _ => break,
            };
            match (words.selects(line), words.switches(line)) {
                (Some(_), _) | (None, Some(_)) if shift.is_some() || pending.is_some() => {
                    return Err(fail(n, Fault::Wear));
                }
                (Some(plane), _) => chosen = Some(plane),
                (None, Some(switched)) => {
                    inverse = switched;
                    fed = None;
                }
                (None, None) => {
                    // The words for wear compensation stand on the line
                    // of a straight move that cuts.
                    let turned = match pending.take() {
                        Some(turn) => Some((turn, line.to_string())),
                        None => words
                            .wear
                            .as_ref()
                            .filter(|wearing| !wearing.alone)
                            .zip(said.tool)
                            .and_then(|(wearing, tool)| wear::turned(wearing, tool, line)),
                    };
                    let (turn, line) = match &turned {
                        Some((turn, rest)) => (Some(*turn), rest.as_str()),
                        None => (None, line),
                    };
                    let straight = line.split(' ').next() == Some(words.feed.as_str());
                    if turn.is_some() && !(straight && !inverse) {
                        return Err(fail(n, Fault::Wear));
                    }
                    let read = read_move(machine, line, &mut at, &mut fed, chosen, inverse)
                        .map_err(|f| fail(n, f))?;
                    match turn {
                        None => {}
                        Some(Some(left)) => {
                            let planes = words.arcs.as_ref().map_or(&[][..], |a| &a.planes[..]);
                            let only = planes.len() == 1 && planes[0].select.is_none();
                            let plane = chosen
                                .or(only.then_some(0))
                                .ok_or_else(|| fail(n, Fault::NoPlane))?;
                            if shift.replace(Shift { left, plane }).is_some() {
                                return Err(fail(n, Fault::Wear));
                            }
                        }
                        Some(None) if shift.take().is_none() => {
                            return Err(fail(n, Fault::Wear));
                        }
                        Some(None) => {}
                    }
                    if shift.is_some() && read.as_ref().is_none_or(|m| m.feed.is_none()) {
                        return Err(fail(n, Fault::Wear));
                    }
                    read_from.extend(read.iter().map(|_| line_at(n)));
                    moves.extend(read.map(|m| Move {
                        held: held.clone(),
                        shift,
                        ..m
                    }));
                    let first = line.split(' ').next();
                    carried = [words.rapid.as_str(), words.feed.as_str()]
                        .into_iter()
                        .find(|word| first == Some(word));
                }
            }
            n += 1;
        }
        if shift.is_some() || pending.is_some() {
            return Err(fail(n, Fault::Wear));
        }
        if at.iter().any(|v| v.is_none()) && at.iter().any(|v| v.is_some()) {
            return Err(fail(n, Fault::NeverArrives));
        }
        for due in &words.stop {
            exact(&mut n, due)?;
        }
        // The table was checked, so the lines that ready a tool say all
        // three.
        let (Some(tool), Some(speed), Some(offset)) = (said.tool, said.speed, said.offset) else {
            return Err(fail(n, Fault::Filled("tool")));
        };
        stand.push(SectionLines {
            first,
            last: line_at(n.saturating_sub(1)),
            moves: read_from,
        });
        sections.push(Section {
            tool: ToolId(tool),
            offset,
            speed,
            coolant,
            moved,
            moves,
        });
    }
    Ok(sections)
}

/// How one section read back differs from the run it was written from,
/// if it does. `stands` is how many steps each line that moves the tool
/// to a pose was written for: one, for an arc every step it replaces,
/// and none for a line on the way to a step that the joints that turn
/// move toward.
fn differs(machine: &Machine, run: &Run, section: &Section, stands: &[usize]) -> Option<Differs> {
    let words = &machine.words;
    let near_by = |a: f64, b: f64, half: f64| (a - b).abs() <= half + SLACK;
    if section.tool != run.path.tool
        || section.offset != run.offset
        || section.coolant != run.coolant
        || !near_by(section.speed, run.speed, words.half_speed_step())
    {
        return Some(Differs::Readied);
    }
    let steps = &run.path.steps;
    let stood: usize = stands.iter().sum();
    if stands.len() != section.moves.len() || stood != steps.len() {
        return Some(Differs::Steps {
            written: stands.len(),
            read: section.moves.len(),
        });
    }
    // Every move of a path is made with each brake clamped where the path
    // keeps its joint still, and released where it turns it. A joint with
    // no brake is said nothing of.
    let brakes = machine.brakes();
    for j in 0..machine.joints.len() {
        let needs = if brakes.iter().any(|(b, _)| *b == j) {
            let first = section.moves.first().map(|m| m.values[j]);
            let still = section.moves.iter().all(|m| Some(m.values[j]) == first);
            if still {
                Held::Clamped
            } else {
                Held::Released
            }
        } else {
            Held::Unsaid
        };
        if let Some(at) = section
            .moves
            .iter()
            .position(|m| m.held.get(j) != Some(&needs))
        {
            return Some(Differs::Brake {
                step: stands[..at].iter().sum(),
            });
        }
    }
    let within = machine.words.arcs.as_ref().map_or(0.0, |a| a.within);
    let feed_within = words.half_feed_step() + machine.tapped_feed_within(run);
    let mut step = 0;
    // The first move on the way to the next step, where there are moves
    // before its own.
    let mut way: Option<usize> = None;
    for (i, (m, stand)) in section.moves.iter().zip(stands).enumerate() {
        if *stand == 0 {
            if m.arc.is_some() || step == 0 {
                return Some(Differs::Motion { step });
            }
            if m.shift.is_some() {
                return Some(Differs::Wear { step });
            }
            way.get_or_insert(i);
            continue;
        }
        let first = way.take().unwrap_or(i);
        if *stand > 1 && (m.arc.is_none() || first < i) {
            return Some(Differs::Motion { step });
        }
        let last = step + stand - 1;
        for (step, s) in steps.iter().enumerate().take(last + 1).skip(step) {
            match (s.motion, m.feed) {
                // A move that does not cut and turns the part is fed in
                // inverse time.
                (Motion::Reposition, None) => {}
                (Motion::Reposition, Some(_)) if m.inverse => {}
                (Motion::Cut { feed, .. }, Some(read)) => {
                    if !m.inverse && !near_by(feed, read, feed_within) {
                        return Some(Differs::Feed { step });
                    }
                }
                _ => return Some(Differs::Motion { step }),
            }
        }
        let cuts = m.feed.is_some();
        if section.moves[first..i]
            .iter()
            .any(|w| w.feed.is_some() != cuts)
        {
            return Some(Differs::Motion { step });
        }
        // The tool waits after the move as long as the path does at the
        // step the move ends at, and nowhere the path does not.
        let waits = |at: usize| run.dwells.iter().find(|d| d.step == at).map(|d| d.seconds);
        let waited = match (waits(last), m.dwell) {
            (None, None) => true,
            (Some(wait), Some(read)) => near_by(wait, read, machine.wait_within()),
            _ => false,
        };
        if !waited || (step..last).any(|within| waits(within).is_some()) {
            return Some(Differs::Dwell { step: last });
        }
        // The move is made with the tool shifted to the side the path
        // says for every step it stands for, or with no shift where the
        // path says none.
        let shifted = match m.shift {
            None => Some(None),
            Some(shift) => machine.shifted(shift, &m.values, run.origin).map(Some),
        };
        if let Some(step) = (step..=last).find(|at| Some(worn_at(run, *at)) != shifted) {
            return Some(Differs::Wear { step });
        }
        let s = &steps[last];
        let read = machine.pose(&m.values, run.origin);
        let (reach, lean) = reach(machine, &m.values, run.origin, 0.0);
        let by = (s.pose.tip - read.tip).length();
        if by > reach || (s.pose.axis - read.axis).length() > lean {
            return Some(Differs::Pose { step: last, by });
        }
        if let Some(arc) = &m.arc {
            // The arc goes from where the move before it ended, and every
            // step it stands for lies along it in the steps' order, as
            // does the step it starts from.
            let Some(before) = i.checked_sub(1).map(|i| &section.moves[i]) else {
                return Some(Differs::Motion { step });
            };
            let Some(round) = Round::of(machine, &before.values, &m.values, arc) else {
                return Some(Differs::Order { step });
            };
            let points: Option<Vec<Vec<f64>>> = steps[step - 1..=last]
                .iter()
                .map(|s| machine.values_near(&s.pose, run.origin, &m.values))
                .collect();
            let Some(points) = points else {
                return Some(Differs::Order { step });
            };
            match strays(machine, run.origin, &round, &points) {
                Err(point) => {
                    return Some(Differs::Order {
                        step: step - 1 + point,
                    })
                }
                Ok((by, point)) if by > within + reach => {
                    return Some(Differs::Arc {
                        step: step - 1 + point,
                        by,
                    })
                }
                Ok(_) => {}
            }
        }
        if *stand == 1 && step > 0 {
            if let Some(differs) = along(machine, run, &section.moves, first..=i, step) {
                return Some(differs);
            }
        }
        step = last + 1;
    }
    None
}

/// How far the pose of a move's values may be from the pose they were
/// written for, its tip, or the point `cutting` up its axis where that
/// is farther, and its axis: a written number is within half a step of
/// the one it was written from, and each joint carries its own share to
/// the pose, as far as the pose moves when that joint alone moves half a
/// step.
pub(crate) fn reach(machine: &Machine, values: &[f64], origin: P3, cutting: f64) -> (f64, f64) {
    let half = machine.words.half_step();
    let read = machine.pose(values, origin);
    let (mut reach, mut lean) = (SLACK, DIR_EPS);
    for j in 0..values.len() {
        let mut nudged = values.to_vec();
        nudged[j] += half;
        let nudged = machine.pose(&nudged, origin);
        let up = |pose: &Pose| pose.tip + pose.axis * cutting;
        reach += (nudged.tip - read.tip)
            .length()
            .max((up(&nudged) - up(&read)).length());
        lean += (nudged.axis - read.axis).length();
    }
    (reach, lean)
}

/// How the moves `lines` of a section, which go from the step before
/// `step` to it, differ from the move the path means between the two,
/// if they do. Where they turn the part, each is fed in inverse time at
/// the feed the step turns at, slowed only where a joint would turn
/// faster than its most rate; keeps its axis following the path's; keeps
/// every point of the tool that cuts within the machine's `turn_within`
/// of where the path means it; and goes on along the line between the
/// two steps' tips.
fn along(
    machine: &Machine,
    run: &Run,
    moves: &[Move],
    lines: std::ops::RangeInclusive<usize>,
    step: usize,
) -> Option<Differs> {
    let words = &machine.words;
    let steps = &run.path.steps;
    let meant = (&steps[step - 1].pose, &steps[step].pose);
    let line = (meant.0.tip, meant.1.tip);
    let long = (line.1 - line.0).length();
    let cutting = run.cutting.unwrap_or(0.0);
    let turn = 2.0 * words.half_step();
    let turned = |k: usize| {
        let (p, q) = (&moves[k - 1], &moves[k]);
        machine
            .joints
            .iter()
            .enumerate()
            .any(|(j, joint)| joint.turns() && p.values[j] != q.values[j])
    };
    let turns = lines.clone().any(turned);
    let on_way = lines.start() < lines.end();
    for k in lines {
        let (p, q) = (&moves[k - 1], &moves[k]);
        if q.inverse != turns {
            return Some(Differs::Feed { step });
        }
        if !(turns || on_way) {
            continue;
        }
        let ((reach_p, lean_p), (reach_q, lean_q)) = (
            reach(machine, &p.values, run.origin, cutting),
            reach(machine, &q.values, run.origin, cutting),
        );
        let slack = reach_p + reach_q;
        if let (Some(read), true) = (q.feed, q.inverse) {
            let feed = turning_feed(run.path, step);
            let (p, q) = (&p.values, &q.values);
            let slow = minutes(machine, run.origin, p, q, feed, slack, turn);
            let fast = minutes(machine, run.origin, p, q, feed, -slack, -turn);
            let half = words.half_step() + SLACK;
            let too_fast = fast > 0.0 && read > 1.0 / fast + half;
            if read < 1.0 / slow - half || too_fast {
                return Some(Differs::Feed { step });
            }
        }
        let swept = sweep(machine, run.origin, &p.values, &q.values, meant, cutting);
        let within = words.turning.as_ref().map_or(0.0, |t| t.within);
        if swept.tip > within + slack {
            return Some(Differs::Stray {
                step,
                by: swept.tip,
            });
        }
        if !swept.follows(lean_p + lean_q) {
            return Some(Differs::Leaps { step });
        }
        // Each move ends on along the line from where the one before did.
        if long > 0.0 {
            let share = |m: &Move| {
                let tip = machine.pose(&m.values, run.origin).tip;
                (tip - line.0).dot(line.1 - line.0) / long
            };
            if share(q) < share(p) - slack {
                return Some(Differs::Order { step });
            }
        }
    }
    None
}

/// Writes the program that runs these paths on a machine, one after
/// another, and gives it only if it reads back to the poses it was
/// written from.
///
/// Every path is its own tool readied and stopped: how the tool gets
/// from one path's last pose to the next path's first is not in either
/// path, so the machine's own lines take it clear between them.
pub fn emit(machine: &Machine, runs: &[Run]) -> Result<String, EmitError> {
    emit_lines(machine, runs).map(|(text, _)| text)
}

/// The program [`emit`] gives, with the lines each path wrote, one for
/// each path in their order. The lines before the first path's and after
/// the last's are the machine's own and belong to no path.
///
/// On a machine that states the units its programs may be written in,
/// the program is in millimetres when it states them, and in the first
/// unit it states when not.
pub fn emit_lines(machine: &Machine, runs: &[Run]) -> Result<(String, Vec<Lines>), EmitError> {
    emit_lines_in(machine, runs, Unit::Mm)
}

/// The program [`emit_lines`] gives, written in the unit asked for when
/// the machine states that unit among those its programs may be written
/// in, and in the first unit it states when not. A machine that states
/// none is written for in millimetres whatever is asked.
///
/// The paths are in millimetres whatever the program is written in. Each
/// length and each feed is turned into the program's unit once, as it is
/// written.
pub fn emit_lines_in(
    machine: &Machine,
    runs: &[Run],
    asked: Unit,
) -> Result<(String, Vec<Lines>), EmitError> {
    emit_reached_in(machine, runs, asked).map(|emitted| (emitted.text, emitted.lines))
}

/// The program [`emit_lines_in`] gives, with where each path takes each
/// joint, as the machine counts it.
pub fn emit_reached_in(machine: &Machine, runs: &[Run], asked: Unit) -> Result<Emitted, EmitError> {
    emit_said_in(machine, runs, asked, &Says::default())
}

/// The program [`emit_reached_in`] gives, with what it says of itself in
/// comments where the machine states how one is written. The comments
/// change no other line, and the program reads back to the same poses
/// with them or without.
pub fn emit_said_in(
    machine: &Machine,
    runs: &[Run],
    asked: Unit,
    says: &Says,
) -> Result<Emitted, EmitError> {
    machine.check().map_err(EmitError::Machine)?;
    let Some(writes) = machine.words.writes_in(asked) else {
        return emit_plain(machine, runs, says);
    };
    // The machine and the paths measured in the unit are a machine that
    // states no units and its paths.
    let per = writes.unit.mm();
    let measured = machine.in_unit(writes);
    let paths: Vec<Path> = runs.iter().map(|run| in_unit(run.path, per)).collect();
    let runs: Vec<Run> = runs
        .iter()
        .zip(&paths)
        .map(|(run, path)| Run {
            path,
            origin: scaled(run.origin, per),
            cutting: run.cutting.map(|c| c / per),
            gauge: run.gauge.map(|g| g / per),
            pitch: run.pitch.map(|p| p / per),
            ..*run
        })
        .collect();
    let emitted = emit_plain(&measured, &runs, says).map(|mut emitted| {
        // A slide's values are lengths, and are given in millimetres.
        for joints in &mut emitted.joints {
            joints.per = per;
        }
        for path in &mut emitted.reached {
            for (joint, reached) in machine.joints.iter().zip(path) {
                if let (false, Reached::Between { least, greatest }) = (joint.turns(), reached) {
                    *least *= per;
                    *greatest *= per;
                }
            }
        }
        // A turn's poses are given in millimetres as well.
        let turns = emitted.orbits.iter_mut().chain([&mut emitted.orbit_ends]);
        for orbit in turns {
            if let Orbit::Followed(poses) = orbit {
                for pose in poses {
                    pose.tip = scaled(pose.tip, 1.0 / per);
                }
            }
        }
        // And so are the poses of the moves round it.
        for of in &mut emitted.repositions {
            for made in [&mut of.across, &mut of.to_first, &mut of.clear] {
                if let Reposition::Followed(poses) = made {
                    for pose in poses {
                        pose.tip = scaled(pose.tip, 1.0 / per);
                    }
                }
            }
        }
        emitted
    });
    emitted.map_err(|e| match e {
        EmitError::Travel {
            word,
            needs,
            has,
            at_gauge,
        } => {
            let turns = machine.joints.iter().any(|j| j.turns() && j.word() == word);
            let per = if turns { 1.0 } else { per };
            EmitError::Travel {
                word,
                needs: needs * per,
                has: has * per,
                at_gauge,
            }
        }
        EmitError::WearLead {
            path,
            step,
            long,
            least,
        } => EmitError::WearLead {
            path,
            step,
            long: long * per,
            least: least * per,
        },
        EmitError::ReadBack { path, differs } => EmitError::ReadBack {
            path,
            differs: match differs {
                Differs::Pose { step, by } => Differs::Pose { step, by: by * per },
                Differs::Arc { step, by } => Differs::Arc { step, by: by * per },
                Differs::Stray { step, by } => Differs::Stray { step, by: by * per },
                other => other,
            },
        },
        other => other,
    })
}

/// A path measured in a unit that is `per` millimetres, its feeds in
/// that unit a minute.
fn in_unit(path: &Path, per: f64) -> Path {
    let mut measured = path.clone();
    for step in &mut measured.steps {
        step.pose.tip = scaled(step.pose.tip, per);
        if let Motion::Cut { feed, .. } = &mut step.motion {
            *feed /= per;
        }
    }
    measured
}

/// Writes the program of a machine that states no units, in the unit its
/// lengths and the paths are in.
fn emit_plain(machine: &Machine, runs: &[Run], says: &Says) -> Result<Emitted, EmitError> {
    machine.check().map_err(EmitError::Machine)?;
    if runs.is_empty() {
        return Err(EmitError::Nothing);
    }
    let values = solve(machine, runs)?;
    check_travel(machine, runs, &values)?;
    let reached = reached(machine, runs, &values);
    let step_times = time::step_times(machine, runs, &values);
    let times = time::times(machine, runs, &values, &step_times);
    let joints = values
        .iter()
        .zip(runs)
        .map(|(solved, run)| StepJoints::of(machine, run, &solved.values))
        .collect();
    let path_ends: Vec<(&[f64], &[f64])> = values
        .iter()
        .filter_map(|solved| Some((&**solved.values.first()?, &**solved.values.last()?)))
        .collect();
    let (orbits, orbit_ends) = machine.orbits(runs, &path_ends, &|path| moved(runs, path));
    let repositions = machine.repositions(runs, &path_ends, &|path| moved(runs, path));
    let shifts = runs
        .iter()
        .zip(&values)
        .enumerate()
        .map(|(path, (run, solved))| wear::stretches(machine, run, path, solved))
        .collect::<Result<Vec<_>, _>>()?;
    let Written {
        text,
        lines: wrote,
        stands,
        left_out,
        worn,
        unsaid,
    } = write(machine, runs, &values, &shifts, says);
    if let Some(unsaid) = unsaid {
        return Err(unsaid);
    }
    let allowed = |path: usize| {
        let restate = runs.get(path).map_or(Restate::default(), |run| run.restate);
        matches!(restate, Restate::Tool | Restate::Never)
    };
    let sections = read_plain(machine, &text, &allowed).map_err(EmitError::Unreadable)?;
    if sections.len() != runs.len() {
        return Err(EmitError::ReadBack {
            path: sections.len().min(runs.len()),
            differs: Differs::Readied,
        });
    }
    for (path, ((run, section), stands)) in runs.iter().zip(&sections).zip(&stands).enumerate() {
        if section.moved != moved(runs, path) {
            let differs = Differs::Moved;
            return Err(EmitError::ReadBack { path, differs });
        }
        if let Some(differs) = differs(machine, run, section, stands) {
            return Err(EmitError::ReadBack { path, differs });
        }
    }
    Ok(Emitted {
        text,
        lines: wrote,
        reached,
        times,
        step_times,
        joints,
        orbits,
        orbit_ends,
        repositions,
        left_out,
        worn,
    })
}

/// How many steps each line that moves the tool stands for, for each
/// path, as [`emit`] writes them.
#[cfg(test)]
pub(crate) fn stands(machine: &Machine, runs: &[Run]) -> Vec<Vec<usize>> {
    let solved = solve(machine, runs).expect("solved");
    let shifts: Vec<Vec<Stretch>> = runs
        .iter()
        .zip(&solved)
        .enumerate()
        .map(|(path, (run, solved))| wear::stretches(machine, run, path, solved).expect("worn"))
        .collect();
    write(machine, runs, &solved, &shifts, &Says::default()).stands
}

/// How long each path takes, as [`emit`] times them, whether or not
/// the machine's words can say every path.
#[cfg(test)]
pub(crate) fn times_of(machine: &Machine, runs: &[Run]) -> Vec<PathTime> {
    let solved = solve(machine, runs).expect("solved");
    time::times(
        machine,
        runs,
        &solved,
        &time::step_times(machine, runs, &solved),
    )
}

/// How a program, read, differs from the paths it is held against, its
/// lines standing for the steps `stands` says.
#[cfg(test)]
pub(crate) fn check(
    machine: &Machine,
    runs: &[Run],
    text: &str,
    stands: &[Vec<usize>],
) -> Option<Differs> {
    let sections = read(machine, text).expect("read");
    runs.iter()
        .zip(&sections)
        .zip(stands)
        .find_map(|((run, section), stands)| differs(machine, run, section, stands))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{lying, tilting, upright, SITS};
    use bedev_math::V3;
    use bedev_path::{Contact, SetupId, Step};

    fn step(machine: &Machine, values: [f64; 3], feed: Option<f64>) -> Step {
        Step {
            pose: machine.pose(&values, P3::ORIGIN),
            motion: match feed {
                None => Motion::Reposition,
                Some(feed) => Motion::Cut {
                    contact: Contact::Face,
                    feed,
                },
            },
        }
    }

    /// Down onto a height, two cuts and up, said in joint values.
    fn path(machine: &Machine) -> Path {
        Path {
            setup: SetupId(0),
            tool: ToolId(7),
            steps: vec![
                step(machine, [-5.0, 1.0, 5.0], None),
                step(machine, [-5.0, 1.0, -0.5], Some(300.0)),
                step(machine, [65.0, 1.0, -0.5], Some(800.0)),
                step(machine, [65.0, 7.0, -0.5], Some(800.0)),
                step(machine, [65.0, 7.0, 5.0], None),
            ],
        }
    }

    fn run(path: &Path) -> Run<'_> {
        Run {
            path,
            speed: 3000.0,
            coolant: true,
            offset: 1,
            origin: P3::ORIGIN,
            cutting: Some(0.0),
            gauge: None,
            restate: Restate::Line,
            dwells: &[],
            pitch: None,
            wear: &[],
        }
    }

    #[test]
    fn a_path_is_written_line_for_step_with_the_machines_words() {
        let machine = upright();
        let path = path(&machine);
        let text = emit(&machine, &[run(&path)]).expect("written");
        let expected = "\
%
G21
G90 G17
G53 G00 Z0
M06 T7
G55
M03 S3000.000
G43 H7
M08
G00 X-5.000 Y1.000
G00 X-5.000 Y1.000 Z5.000
G01 X-5.000 Y1.000 Z-0.500 F300.000
G01 X65.000 Y1.000 Z-0.500 F800.000
G01 X65.000 Y7.000 Z-0.500 F800.000
G00 X65.000 Y7.000 Z5.000
M09
M05
G53 G00 Z0
M30
%
";
        assert_eq!(text, expected);
    }

    #[test]
    fn each_paths_lines_are_its_own_section_and_together_they_are_the_program() {
        for machine in [upright(), lying()] {
            let path = path(&machine);
            let (text, wrote) =
                emit_lines(&machine, &[run(&path), run(&path), run(&path)]).expect("written");
            assert_eq!(emit(&machine, &[run(&path); 3]).as_ref(), Ok(&text));
            let lines: Vec<&str> = text.lines().collect();
            let (start, end) = (&machine.words.start, &machine.words.end);

            // The paths' lines follow one another with nothing between,
            // from the machine's first lines to its last, but that the
            // lines that end one's stop and begin the next's ready are
            // written once and are both's.
            assert_eq!(wrote.len(), 3);
            assert_eq!(wrote[0].first, start.len() + 1);
            assert_eq!(wrote[2].last, lines.len() - end.len());
            let shared = machine.words.shared();
            assert_eq!(shared, 1);
            for pair in wrote.windows(2) {
                assert_eq!(pair[1].first, pair[0].last + 1 - shared);
                assert_eq!(lines[pair[0].last - 1], "G53 G00 Z0");
                assert_ne!(lines[pair[0].last], "G53 G00 Z0");
            }

            // A path's lines between the machine's own are a program of
            // that path alone.
            let sections = read(&machine, &text).expect("read");
            for (wrote, section) in wrote.iter().zip(&sections) {
                let own = lines[wrote.first - 1..wrote.last].iter().copied();
                let alone: String = start
                    .iter()
                    .map(String::as_str)
                    .chain(own)
                    .chain(end.iter().map(String::as_str))
                    .flat_map(|line| [line, "\n"])
                    .collect();
                assert_eq!(read(&machine, &alone).as_ref(), Ok(&vec![section.clone()]));
            }
        }
    }

    #[test]
    fn what_ends_one_paths_stop_and_begins_the_next_ready_is_written_once() {
        for shared in [0, 1, 2] {
            let mut machine = upright();
            let words = &mut machine.words;
            // A stop that ends with as many of the ready's first lines.
            words.ready.insert(1, "G53 G00 Y0".to_string());
            words.stop = vec!["M09".to_string(), "M05".to_string()];
            words.stop.extend(words.ready[..shared].iter().cloned());
            assert_eq!(words.shared(), shared);
            let path = path(&machine);
            let runs = [run(&path); 3];
            let (text, wrote) = emit_lines(&machine, &runs).expect("written");
            let lines: Vec<&str> = text.lines().collect();
            // Each path's ready is whole but for what the stop before it
            // ended with.
            let readies = lines.iter().filter(|l| **l == "M06 T7").count();
            assert_eq!(readies, 3);
            // A line both a stop and the next ready hold is written once
            // between them.
            let homes = lines.iter().filter(|l| **l == "G53 G00 Z0").count();
            assert_eq!(homes, if shared == 0 { 3 } else { 4 });
            for pair in wrote.windows(2) {
                assert_eq!(pair[1].first, pair[0].last + 1 - shared);
            }
            // It reads back to three paths.
            let sections = read(&machine, &text).expect("read");
            assert_eq!(sections.len(), 3);
            assert!(sections.iter().all(|s| s.moves.len() == path.steps.len()));
        }
    }

    #[test]
    fn a_program_reads_back_to_the_poses_it_was_written_from() {
        for machine in [upright(), lying()] {
            let path = path(&machine);
            let text = emit(&machine, &[run(&path), run(&path)]).expect("written");
            let sections = read(&machine, &text).expect("read");
            assert_eq!(sections.len(), 2);
            for section in &sections {
                assert_eq!(
                    (section.tool, section.offset, section.speed, section.coolant),
                    (ToolId(7), 1, 3000.0, true)
                );
                assert_eq!(section.moves.len(), path.steps.len());
                for (m, s) in section.moves.iter().zip(&path.steps) {
                    let pose = machine.pose(&m.values, P3::ORIGIN);
                    assert!((pose.tip - s.pose.tip).length() < 1e-9);
                    assert_eq!(pose.axis, machine.spindle);
                    assert_eq!(m.feed.is_some(), s.motion != Motion::Reposition);
                }
            }
            assert_eq!(sections[0].moves[3].feed, Some(800.0));
        }
    }

    #[test]
    fn the_same_poses_are_the_same_words_whichever_way_the_machine_lies() {
        // Both paths are said in joint values, so the two programs differ
        // only in the joints' words.
        let (a, b) = (upright(), lying());
        let text = |m: &Machine| emit(m, &[run(&path(m))]).expect("written");
        let renamed: String = text(&a)
            .split_inclusive('\n')
            .map(|line| {
                if a.words.moves(line.trim_end()) {
                    line.replace(" X", " U")
                        .replace(" Y", " V")
                        .replace(" Z", " W")
                } else {
                    line.to_string()
                }
            })
            .collect();
        assert_eq!(renamed, text(&b));
    }

    /// The same down, two cuts and up, on the part turned to an angle.
    fn tilted(machine: &Machine, degrees: f64) -> Path {
        let step = |x: f64, y: f64, z: f64, feed: Option<f64>| Step {
            pose: machine.pose(&[x, y, z, degrees], SITS),
            motion: match feed {
                None => Motion::Reposition,
                Some(feed) => Motion::Cut {
                    contact: Contact::Face,
                    feed,
                },
            },
        };
        Path {
            setup: SetupId(0),
            tool: ToolId(7),
            steps: vec![
                step(-5.0, 1.0, 5.0, None),
                step(-5.0, 1.0, -0.5, Some(300.0)),
                step(65.0, 1.0, -0.5, Some(800.0)),
                step(65.0, 1.0, 5.0, None),
            ],
        }
    }

    fn sitting(path: &Path) -> Run<'_> {
        Run {
            origin: SITS,
            cutting: Some(0.0),
            gauge: None,
            restate: Restate::Line,
            dwells: &[],
            pitch: None,
            wear: &[],
            ..run(path)
        }
    }

    #[test]
    fn the_part_is_turned_before_the_tool_comes_to_it() {
        let machine = tilting();
        let path = tilted(&machine, -30.0);
        let text = emit(&machine, &[sitting(&path)]).expect("written");
        let expected = "\
%
G21
G90 G17
G53 G00 Z0
M06 T7
G55
M03 S3000.000
G43 H7
M08
G00 A-30.000
G00 X-5.000 Y1.000
G00 X-5.000 Y1.000 Z5.000 A-30.000
G01 X-5.000 Y1.000 Z-0.500 A-30.000 F300.000
G01 X65.000 Y1.000 Z-0.500 A-30.000 F800.000
G00 X65.000 Y1.000 Z5.000 A-30.000
M09
M05
G53 G00 Z0
M30
%
";
        assert_eq!(text, expected);
    }

    #[test]
    fn a_tilted_path_reads_back_to_its_poses_at_an_angle_no_number_shows_whole() {
        let machine = tilting();
        // A third of a degree short of 37 is written as 36.667.
        let path = tilted(&machine, -110.0 / 3.0);
        let text = emit(&machine, &[sitting(&path)]).expect("written");
        assert!(text.contains("G00 A-36.667\n"), "{text}");
        let sections = read(&machine, &text).expect("read");
        for (m, s) in sections[0].moves.iter().zip(&path.steps) {
            let pose = machine.pose(&m.values, SITS);
            // A third of a thousandth of a degree, some 150 mm from the
            // turn's line.
            let by = (pose.tip - s.pose.tip).length();
            assert!(by > 1e-5 && by < 2e-3, "{by}");
            assert!((pose.axis - s.pose.axis).length() < 1e-5);
        }
    }

    #[test]
    fn where_the_setup_sits_changes_the_slides_of_a_turned_part_and_no_others() {
        let machine = tilting();
        let moved = P3::new(100.0, -10.0, -35.0);
        let text = |path: &Path, origin: P3| {
            emit(
                &machine,
                &[Run {
                    origin,
                    ..run(path)
                }],
            )
            .expect("written")
        };
        // The same poses in the setup's frame, with the setup in two
        // places.
        let turned = tilted(&machine, -30.0);
        assert_ne!(text(&turned, SITS), text(&turned, moved));
        let level = tilted(&machine, 0.0);
        assert_eq!(text(&level, SITS), text(&level, moved));
    }

    #[test]
    fn a_cut_that_turns_the_tool_is_refused_where_the_words_have_no_inverse_time() {
        let machine = tilting();
        let mut path = tilted(&machine, -30.0);
        path.steps[2].pose.axis = tilted(&machine, -31.0).steps[2].pose.axis;
        assert_eq!(
            emit(&machine, &[sitting(&path)]).err(),
            Some(EmitError::Turns { path: 0, step: 2 })
        );
        // Past the joint's limits there is no value to write.
        let mut path = tilted(&machine, -30.0);
        for step in &mut path.steps {
            step.pose.axis = V3::new(0.0, 0.0, -1.0);
        }
        assert_eq!(
            emit(&machine, &[sitting(&path)]).err(),
            Some(EmitError::Axis { path: 0, step: 0 })
        );
    }

    #[test]
    fn a_turn_that_reads_back_as_another_is_caught() {
        let machine = tilting();
        let path = tilted(&machine, -30.0);
        let text = emit(&machine, &[sitting(&path)]).expect("written");
        let found = |text: &str| {
            let sections = read(&machine, text).expect("read");
            differs(&machine, &sitting(&path), &sections[0], &[1; 4])
        };
        assert_eq!(found(&text), None);
        assert!(matches!(
            found(&text.replace("Z-0.500 A-30.000 F800.000", "Z-0.500 A-30.002 F800.000")),
            Some(Differs::Pose { step: 2, .. })
        ));
    }

    #[test]
    fn a_path_without_coolant_has_no_coolant_lines_and_reads_back_so() {
        let machine = upright();
        let path = path(&machine);
        let dry = Run {
            coolant: false,
            ..run(&path)
        };
        let text = emit(&machine, &[dry]).expect("written");
        assert!(!text.contains("M08"));
        assert!(!read(&machine, &text).expect("read")[0].coolant);
    }

    #[test]
    fn a_number_that_rounds_to_nothing_is_written_without_a_sign() {
        let machine = upright();
        let mut path = path(&machine);
        path.steps[0].pose.tip = P3::new(-0.0002, 1.0, 5.0);
        let text = emit(&machine, &[run(&path)]).expect("written");
        assert!(text.contains("G00 X0.000 Y1.000 Z5.000\n"), "{text}");
        assert!(!text.contains("-0.000"));
    }

    #[test]
    fn what_cannot_be_run_is_refused_and_nothing_is_written() {
        let machine = upright();
        let good = path(&machine);
        let with = |change: &dyn Fn(&mut Path)| {
            let mut path = good.clone();
            change(&mut path);
            emit(&machine, &[run(&good), run(&path)]).err()
        };
        assert_eq!(with(&|_| {}), None);
        assert_eq!(emit(&machine, &[]).err(), Some(EmitError::Nothing));
        assert_eq!(
            with(&|p| p.steps.clear()),
            Some(EmitError::Empty { path: 1 })
        );
        assert_eq!(
            with(&|p| {
                p.steps.remove(0);
            }),
            Some(EmitError::StartsCutting { path: 1 })
        );
        assert_eq!(
            with(&|p| p.steps[2].pose.axis = V3::new(0.0, 0.6, 0.8)),
            Some(EmitError::Axis { path: 1, step: 2 })
        );
        assert_eq!(
            with(&|p| p.steps[3].pose.tip.y = f64::NAN),
            Some(EmitError::NotFinite { path: 1, step: 3 })
        );
        assert_eq!(
            with(&|p| p.steps[1].motion = Motion::Cut {
                contact: Contact::Face,
                feed: 0.0
            }),
            Some(EmitError::Feed { path: 1, step: 1 })
        );
        match with(&|p| p.steps[2].pose.tip.x = 600.0) {
            Some(EmitError::Travel {
                word,
                needs,
                has,
                at_gauge: false,
            }) => {
                assert_eq!((word.as_str(), needs, has), ("X", 605.0, 500.0))
            }
            other => panic!("{other:?}"),
        }
        let asks = |change: &dyn Fn(&mut Run)| {
            let mut run = run(&good);
            change(&mut run);
            emit(&machine, &[run]).err()
        };
        assert_eq!(
            asks(&|r| r.speed = -1.0),
            Some(EmitError::Speed { path: 0 })
        );
        assert_eq!(asks(&|r| r.offset = 3), Some(EmitError::Offset { path: 0 }));
        let mut dry = upright();
        dry.words.coolant.clear();
        assert_eq!(
            emit(&dry, &[run(&good)]).err(),
            Some(EmitError::NoCoolant { path: 0 })
        );
        let mut broken = upright();
        broken.spindle = V3::new(0.0, 0.0, 3.0);
        assert_eq!(
            emit(&broken, &[run(&good)]).err(),
            Some(EmitError::Machine(MachineError::Spindle))
        );
    }

    #[test]
    fn a_program_that_reads_back_as_something_else_is_caught() {
        let machine = upright();
        let path = path(&machine);
        let text = emit(&machine, &[run(&path)]).expect("written");
        let found = |text: &str| {
            let sections = read(&machine, text).expect("read");
            differs(&machine, &run(&path), &sections[0], &[1; 5])
        };
        assert_eq!(found(&text), None);
        match found(&text.replace("X65.000 Y7.000 Z-0.500", "X65.000 Y7.002 Z-0.500")) {
            Some(Differs::Pose { step: 3, by }) => assert!((by - 0.002).abs() < 1e-9),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            found(&text.replace("F800.000", "F810.000")),
            Some(Differs::Feed { step: 2 })
        );
        assert_eq!(
            found(&text.replace("G00 X65.000 Y7.000 Z5.000", "G01 X65.000 Y7.000 Z5.000")),
            Some(Differs::Motion { step: 4 })
        );
        assert_eq!(
            found(&text.replace("M06 T7", "M06 T8").replace("H7", "H8")),
            Some(Differs::Readied)
        );
        assert_eq!(found(&text.replace("G55", "G54")), Some(Differs::Readied));
        assert_eq!(
            found(&text.replace("G01 X65.000 Y1.000 Z-0.500 F800.000\n", "")),
            Some(Differs::Steps {
                written: 5,
                read: 4
            })
        );
    }

    #[test]
    fn a_program_that_is_not_what_is_written_is_not_read() {
        let machine = upright();
        let path = path(&machine);
        let text = emit(&machine, &[run(&path)]).expect("written");
        let fault = |text: &str| read(&machine, text).err().map(|e| (e.line, e.fault));
        assert_eq!(fault(&text), None);
        assert_eq!(
            fault(&text.replace("G21\n", "G20\n")),
            Some((2, Fault::Expected("G21".to_string())))
        );
        assert_eq!(
            fault(&text.replace("M06 T7", "M06 T7.5")),
            Some((5, Fault::Filled("tool")))
        );
        assert_eq!(
            fault(&text.replace("G43 H7", "G43 H8")),
            Some((8, Fault::Filled("tool")))
        );
        assert_eq!(
            fault(&text.replace("G55", "G59")),
            Some((6, Fault::Filled("offset")))
        );
        assert_eq!(
            fault(&text.replace("Z5.000\nG01", "Z5.000 A90.000\nG01")),
            Some((11, Fault::Word("A90.000".to_string())))
        );
        assert_eq!(
            fault(&text.replace("Y1.000 Z5.000", "Y1.000 Y2.000")),
            Some((11, Fault::Twice("Y2.000".to_string())))
        );
        assert_eq!(
            fault(&text.replace(" F300.000", "")),
            Some((12, Fault::NoFeed))
        );
        assert_eq!(
            fault(&text.replace("G00 X-5.000 Y1.000 Z5.000\n", "")),
            Some((11, Fault::CutFromNowhere))
        );
        assert_eq!(
            fault(&text.replace("Z5.000\nG01", "Z5.000 F9.000\nG01")),
            Some((11, Fault::FeedOnRapid))
        );
        assert_eq!(
            fault(&text.replace("M05\n", "")),
            Some((17, Fault::Expected("M05".to_string())))
        );
        // What does not end is read as another path, whose first lines
        // that may not be left out are missing.
        assert_eq!(
            fault(text.strip_suffix("%\n").expect("ends so")),
            Some((19, Fault::Expected("M03 S{speed}".to_string())))
        );
        let mut broken = upright();
        broken.words.offsets.clear();
        assert_eq!(
            read(&broken, &text).err().map(|e| e.fault),
            Some(Fault::Machine(MachineError::Offsets))
        );
        assert_eq!(
            fault(&text.replace('\n', "\r\n")),
            Some((1, Fault::Expected("%".to_string())))
        );
    }

    #[test]
    fn each_path_step_maps_to_its_emitted_program_line_and_back() {
        let machine = upright();
        let path = path(&machine);
        let (text, lines) = emit_lines(&machine, &[run(&path)]).expect("written");
        assert_eq!(lines.len(), 1);
        let wrote = &lines[0];
        assert_eq!(wrote.steps.len(), path.steps.len());
        let all_lines: Vec<&str> = text.lines().collect();
        for (step, &line_no) in wrote.steps.iter().enumerate() {
            assert!(line_no >= wrote.first && line_no <= wrote.last);
            assert_eq!(wrote.line_of(step), Some(line_no));
            assert_eq!(wrote.step_at(line_no), Some(step));
            let emitted = all_lines[line_no - 1];
            assert!(
                emitted.starts_with("G00 ") || emitted.starts_with("G01 "),
                "step {step} mapped to non-move line {line_no}: {emitted}"
            );
        }
        // Header/footer lines of the run map to no step.
        assert_eq!(wrote.step_at(wrote.first), None);
        assert_eq!(wrote.step_at(wrote.last), None);
    }
}

#[cfg(test)]
#[path = "arc_tests.rs"]
mod arc_tests;

#[cfg(test)]
#[path = "wear_tests.rs"]
mod wear_tests;

#[cfg(test)]
#[path = "brake_tests.rs"]
mod brake_tests;

#[cfg(test)]
#[path = "comment_tests.rs"]
mod comment_tests;
