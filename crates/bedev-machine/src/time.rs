//! How long a program takes, from the moves it is written with.
//!
//! A move that cuts takes its tip's distance at its feed, and one fed in
//! inverse time the minutes its line says. A move that does not cut
//! takes as long as its slowest joint, each at the rate the machine's
//! file states for it, and a tool change the time the file states. A
//! file that states neither leaves both not known: no rate is assumed.
//! A joint the file states an acceleration for starts such a move at
//! rest, gains speed to its rate, and loses it to end at rest; one it
//! states none for is at its rate from end to end. A wait takes the time
//! the path says, and is counted with the moves that cut, as the tool is
//! in the cut while it waits.
//!
//! Not counted: how long a joint takes to come to its feed and to rest
//! in a move that cuts or is fed, and to its rate where the file states
//! no acceleration for it, and the machine's own lines, which start the
//! spindle and take the tool clear. Where those lines leave a slide is
//! known where the machine states it as `orbit_at`, and of a slide it
//! does not name where a path before left it. A move that brings the tool
//! from there to a path's first pose is timed at the joints' rates where
//! that is known of every slide it moves, and is else counted and not
//! timed. An arc is timed as the chords
//! it is written for, and every move by its values before they are
//! rounded to the program's decimal places.

use std::fmt;

use bedev_math::rest_to_rest;
use bedev_path::Motion;

use super::{moved, turning_feed, turns_between, Run, Solved};
use crate::turning::minutes;
use crate::Machine;

/// Whether a tool is changed before a path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToolChange {
    /// The path's tool is the one the path before it was cut with.
    Kept,
    /// The path's tool is another than the path before it was cut with,
    /// or the path is the program's first, and what is in the spindle
    /// when a program begins is not known. With the minutes the change
    /// takes, or `None` where the machine's file does not state them.
    Changed(Option<f64>),
}

/// How long one path of a program takes, in minutes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PathTime {
    /// The tool change before the path.
    pub tool_change: ToolChange,
    /// The minutes of its moves that cut, and of its waits.
    pub cutting: f64,
    /// The minutes of its moves that do not cut, from the turn of the
    /// part before it, through those of the moves to its first pose that
    /// are timed, to its last, and for a program's last path the
    /// turn that ends the program. `None` where the machine's file
    /// states no rate for them.
    pub repositioning: Option<f64>,
    /// How many of its moves that do not cut are not in `repositioning`
    /// because where they start is not known: those that bring the tool
    /// to its first pose from where the machine's own lines left it.
    pub untimed: usize,
}

impl PathTime {
    /// The minutes of the path that are known, the tool change before it
    /// among them.
    pub fn known(&self) -> f64 {
        let change = match self.tool_change {
            ToolChange::Changed(Some(minutes)) => minutes,
            ToolChange::Changed(None) | ToolChange::Kept => 0.0,
        };
        change + self.cutting + self.repositioning.unwrap_or(0.0)
    }
}

/// How long a whole program takes, in minutes: the sum of its paths'.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Time {
    /// The minutes of the moves that cut.
    pub cutting: f64,
    /// The minutes of the moves that do not cut. `None` where the
    /// machine's file states no rate for them.
    pub repositioning: Option<f64>,
    /// How many times a tool is changed.
    pub tool_changes: usize,
    /// The minutes the tool changes take. `None` where the machine's
    /// file does not state how long one takes.
    pub tool_changing: Option<f64>,
    /// How many moves that do not cut are not timed because where they
    /// start is not known.
    pub untimed: usize,
}

impl Time {
    /// The time of a program whose paths take these.
    pub fn of(paths: &[PathTime]) -> Time {
        let mut time = Time {
            cutting: 0.0,
            repositioning: Some(0.0),
            tool_changes: 0,
            tool_changing: Some(0.0),
            untimed: 0,
        };
        for path in paths {
            time.cutting += path.cutting;
            time.repositioning = time.repositioning.zip(path.repositioning).map(sum);
            if let ToolChange::Changed(minutes) = path.tool_change {
                time.tool_changes += 1;
                time.tool_changing = time.tool_changing.zip(minutes).map(sum);
            }
            time.untimed += path.untimed;
        }
        time
    }

    /// The minutes that are known: the cutting, and the moves that do
    /// not cut and the tool changes where the machine's file times them.
    /// With neither it is the cutting alone.
    pub fn known(&self) -> f64 {
        self.cutting + self.repositioning.unwrap_or(0.0) + self.tool_changing.unwrap_or(0.0)
    }
}

fn sum((a, b): (f64, f64)) -> f64 {
    a + b
}

/// Minutes as they are said: minutes, seconds and tenths of a second.
pub fn clock(minutes: f64) -> String {
    let tenths = (minutes.max(0.0) * 600.0).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// Minutes that may not be known, as they are said.
fn part(minutes: Option<f64>) -> String {
    minutes.map_or("not known".to_string(), clock)
}

impl Time {
    /// What is known of the time, and what that leaves out: the first
    /// piece of the sentence a time says itself in.
    pub fn whole_said(&self) -> String {
        let known = clock(self.known());
        match (self.repositioning, self.tool_changing) {
            (Some(_), Some(_)) => known,
            (None, None) => format!("{known}, cutting only"),
            (None, Some(_)) => format!("{known}, less rapid"),
            (Some(_), None) => format!("{known}, less tool changes"),
        }
    }

    /// Each part of the time: the second piece of the sentence.
    pub fn parts_said(&self) -> String {
        let changes = match self.tool_changes {
            1 => "1 tool change".to_string(),
            n => format!("{n} tool changes"),
        };
        format!(
            "cutting {}, rapid {}, {changes} {}",
            clock(self.cutting),
            part(self.repositioning),
            part(self.tool_changing),
        )
    }

    /// The moves that are counted and not timed: the last piece of the
    /// sentence.
    pub fn untimed_said(&self) -> String {
        let moves = match self.untimed {
            1 => "1 move".to_string(),
            n => format!("{n} moves"),
        };
        format!("{moves} from where the machine's own lines leave the tool not timed")
    }
}

/// How long a program takes, as it is said: what is known of it and
/// what that leaves out, then each part of it, then what is not timed.
/// The three pieces are [`Time::whole_said`], [`Time::parts_said`] and
/// [`Time::untimed_said`], joined with `: ` and `; `.
impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {}; {}",
            self.whole_said(),
            self.parts_said(),
            self.untimed_said()
        )
    }
}

/// How long one path takes, as it is said: its moves, what is known of
/// them and each part, and then the tool change before it, where its
/// tool is changed.
impl fmt::Display for PathTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.repositioning {
            Some(rapid) => write!(
                f,
                "{}: cutting {}, rapid {}",
                clock(self.cutting + rapid),
                clock(self.cutting),
                clock(rapid)
            )?,
            None => write!(f, "{}, cutting only", clock(self.cutting))?,
        }
        match self.tool_change {
            ToolChange::Kept => Ok(()),
            ToolChange::Changed(Some(minutes)) => write!(f, ", tool change {}", clock(minutes)),
            ToolChange::Changed(None) => write!(f, ", tool change not timed"),
        }
    }
}

/// How long the move that arrives at one step of a path takes, in
/// minutes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Moved {
    /// The step is the path's first, and no move of the path arrives at
    /// it: the moves that bring the tool to it are timed in
    /// [`StepTimes::to_first`] or counted in [`PathTime::untimed`].
    First,
    /// The move cuts, and takes this long.
    Cut(f64),
    /// The move does not cut and is made at the joints' rates. `None`
    /// where the machine's file states no rate for them.
    Reposition(Option<f64>),
    /// The move does not cut and turns the part, so it is fed in inverse
    /// time and its lines say how long it takes, whatever rates the
    /// machine's file states.
    RepositionFed(f64),
}

impl Moved {
    /// The minutes the move takes: nothing for a path's first step, and
    /// `None` where they are not known.
    pub fn minutes(&self) -> Option<f64> {
        match *self {
            Moved::First => Some(0.0),
            Moved::Cut(minutes) | Moved::RepositionFed(minutes) => Some(minutes),
            Moved::Reposition(minutes) => minutes,
        }
    }

    /// Whether the move cuts.
    pub fn cuts(&self) -> bool {
        matches!(self, Moved::Cut(_))
    }
}

/// How long one step of a path takes, in minutes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepTime {
    /// The move that arrives at the step.
    pub moved: Moved,
    /// How long the tool waits at the step once it is there: nothing
    /// where it does not wait. It is counted with the cutting.
    pub waited: f64,
}

impl StepTime {
    /// The minutes from when the tool leaves the step before to when it
    /// leaves this one: the move and the wait. `None` where the move's
    /// are not known.
    pub fn minutes(&self) -> Option<f64> {
        self.moved.minutes().map(|moved| moved + self.waited)
    }
}

/// How long each step of one path of a program takes, in minutes, with
/// what the path's [`PathTime`] counts that is no step of it.
#[derive(Debug, Clone, PartialEq)]
pub struct StepTimes {
    /// Whether the machine's file states the rates its joints move at
    /// where they do not cut. Where it does not, [`PathTime`] says
    /// nothing of the moves that do not cut, though those fed in inverse
    /// time are known here.
    pub rated: bool,
    /// The turn of the part before the path, made before the tool comes
    /// to the path's first pose. Nothing on a machine with no joint that
    /// turns. `None` where it is not known: for a program's first path,
    /// where it is counted in [`PathTime::untimed`], and where the
    /// machine's file states no rates.
    pub turn_before: Option<f64>,
    /// The moves that bring the tool to the path's first pose, after
    /// that turn: those of them that are timed. `None` where none is,
    /// and those that are not are counted in [`PathTime::untimed`].
    pub to_first: Option<f64>,
    /// Each step, in the path's order.
    pub steps: Vec<StepTime>,
    /// The turn that ends the program, after its last path. Nothing for
    /// every other path and on a machine with no joint that turns.
    /// `None` where the machine's file states no rates.
    pub turn_after: Option<f64>,
}

impl StepTimes {
    /// The minutes of the path's moves that cut, and of its waits:
    /// [`PathTime::cutting`], to the last bit.
    pub fn cutting(&self) -> f64 {
        let cut = |step: &StepTime| match step.moved {
            Moved::Cut(minutes) => Some(minutes),
            _ => None,
        };
        let moves = self
            .steps
            .iter()
            .filter_map(cut)
            .fold(0.0, |all, m| all + m);
        let waits = self.steps.iter().fold(0.0, |all, step| all + step.waited);
        moves + waits
    }

    /// The minutes of the path's moves that do not cut, the turns
    /// before and after it and the moves to its first pose among them: [`PathTime::repositioning`], to
    /// the last bit. `None` where the machine's file states no rates.
    pub fn repositioning(&self) -> Option<f64> {
        if !self.rated {
            return None;
        }
        let mut at_rates = self.turn_before.unwrap_or(0.0) + self.to_first.unwrap_or(0.0);
        let mut fed = 0.0;
        for step in &self.steps {
            match step.moved {
                Moved::Reposition(minutes) => at_rates += minutes.unwrap_or(0.0),
                Moved::RepositionFed(minutes) => fed += minutes,
                Moved::First | Moved::Cut(_) => {}
            }
        }
        Some(at_rates + fed + self.turn_after.unwrap_or(0.0))
    }

    /// The minutes of the steps alone that do not cut, without the
    /// turns before and after the path. `None` where one of them is not
    /// known.
    pub fn repositioning_steps(&self) -> Option<f64> {
        let mut minutes = 0.0;
        for step in &self.steps {
            match step.moved {
                Moved::Reposition(took) => minutes += took?,
                Moved::RepositionFed(took) => minutes += took,
                Moved::First | Moved::Cut(_) => {}
            }
        }
        Some(minutes)
    }
}

/// How one joint moves in a move that does not cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rapid {
    /// How fast it goes: for a slide the unit of the machine's lengths a
    /// minute, and for a joint that turns degrees a minute.
    pub rate: f64,
    /// How fast it gains and loses speed, in the same lengths or degrees
    /// a second squared. `None` where the machine's file does not say,
    /// and the joint is then counted at its rate from end to end.
    pub acceleration: Option<f64>,
}

impl Rapid {
    /// The minutes the joint takes to go `far`, from rest to rest where
    /// its acceleration is known.
    pub fn minutes(&self, far: f64) -> f64 {
        match self.acceleration {
            // A second squared is a 3600th of a minute squared.
            Some(gain) => rest_to_rest(far, self.rate, gain * 3600.0),
            None => far / self.rate,
        }
    }
}

/// The minutes a move that does not cut takes from one set of joint
/// values to another: as long as the joint that takes longest. Only the
/// joints `which` picks are counted.
fn rapid(rapids: &[Rapid], from: &[f64], to: &[f64], which: &dyn Fn(usize) -> bool) -> f64 {
    let joints = (0..rapids.len()).filter(|j| which(*j));
    joints.fold(0.0, |most: f64, j| {
        most.max(rapids[j].minutes((to[j] - from[j]).abs()))
    })
}

/// How long the lines that bring the tool to a path's first pose take,
/// those of them that are timed, and how many are not: each is timed
/// where the machine states its rates and where its slides stand while
/// the part turns, and where every slide the line names goes from is
/// known.
fn to_first(
    machine: &Machine,
    runs: &[Run],
    solved: &[Solved],
    rates: Option<&[Rapid]>,
    path: usize,
) -> (Option<f64>, usize) {
    let left = path.checked_sub(1).filter(|_| !moved(runs, path));
    let left = left.and_then(|left| Some((&runs[left], &**solved[left].values.last()?)));
    let lines = machine.comes(&runs[path], left, &solved[path].values[0]);
    let count = lines.len();
    let Some(rates) = rates.filter(|_| !machine.words.orbit_at.is_empty()) else {
        return (None, count);
    };
    let timed: Vec<f64> = lines
        .iter()
        .filter_map(|line| {
            let named = |j: &usize| line.names[*j];
            let joints = (0..rates.len()).filter(named);
            joints.into_iter().try_fold(0.0, |most: f64, j| {
                let far = (line.to[j].ok()? - line.from[j].ok()?).abs();
                Some(most.max(rates[j].minutes(far)))
            })
        })
        .collect();
    let minutes = timed.iter().copied().reduce(|all, took| all + took);
    (minutes, count - timed.len())
}

/// How long each path takes, as [`super::write`] writes them: the sums
/// of what [`step_times`] gives.
pub(super) fn times(
    machine: &Machine,
    runs: &[Run],
    solved: &[Solved],
    steps: &[StepTimes],
) -> Vec<PathTime> {
    let change = machine.words.tool_change_time.map(|seconds| seconds / 60.0);
    let turns = machine.joints.iter().any(|j| j.turns());
    let rates = machine.rapids();
    let mut all: Vec<PathTime> = Vec::with_capacity(runs.len());
    for (path, (run, steps)) in runs.iter().zip(steps).enumerate() {
        let kept = path > 0 && runs[path - 1].path.tool == run.path.tool;
        let tool_change = if kept {
            ToolChange::Kept
        } else {
            ToolChange::Changed(change)
        };
        // The turn before a program's first path starts where the joints
        // that turn stood when the program began. The tool then comes
        // across, and to the first pose, from where the lines that took
        // it clear left it.
        let (_, mut untimed) = to_first(machine, runs, solved, rates.as_deref(), path);
        if turns && path == 0 {
            untimed += 1;
        }
        all.push(PathTime {
            tool_change,
            cutting: steps.cutting(),
            repositioning: steps.repositioning(),
            untimed,
        });
    }
    all
}

/// How long each step of each path takes, as [`super::write`] writes
/// them.
pub(super) fn step_times(machine: &Machine, runs: &[Run], all_solved: &[Solved]) -> Vec<StepTimes> {
    let words = &machine.words;
    let rates = machine.rapids();
    let turns: Vec<bool> = machine.joints.iter().map(|j| j.turns()).collect();
    let turning = |j: usize| turns[j];
    let any_turns = turns.iter().any(|t| *t);
    // Where the joints that turn were last taken: the machine's own
    // lines do not turn them, so the turn before a path starts there.
    let mut stood: Option<&Vec<f64>> = None;
    let mut all: Vec<StepTimes> = Vec::with_capacity(runs.len());
    for (path, (run, solved)) in runs.iter().zip(all_solved).enumerate() {
        let (values, on_way) = (&solved.values, &solved.on_way);
        let turn_before = match (any_turns, stood, &rates) {
            (false, _, _) => Some(0.0),
            (true, Some(from), Some(rates)) => Some(rapid(rates, from, &values[0], &turning)),
            (true, _, _) => None,
        };
        let steps = &run.path.steps;
        let mut timed = Vec::with_capacity(steps.len());
        timed.push(Moved::First);
        for step in 1..steps.len() {
            let from = &values[step - 1];
            let cuts = match steps[step].motion {
                Motion::Cut { feed, .. } => Some(feed),
                Motion::Reposition => None,
            };
            timed.push(if turns_between(machine, from, &values[step]) {
                // Fed in inverse time, line by line, cutting or not.
                let feed = turning_feed(run.path, step);
                let mut from = from;
                let mut took = 0.0;
                for to in on_way[step].iter().chain([&values[step]]) {
                    took += minutes(machine, run.origin, from, to, feed, 0.0, 0.0);
                    from = to;
                }
                match cuts {
                    Some(_) => Moved::Cut(took),
                    None => Moved::RepositionFed(took),
                }
            } else if let Some(feed) = cuts {
                let far = (steps[step].pose.tip - steps[step - 1].pose.tip).length();
                Moved::Cut(far / feed)
            } else {
                let rapid = |rates: &Vec<Rapid>| rapid(rates, from, &values[step], &|_| true);
                Moved::Reposition(rates.as_ref().map(rapid))
            });
        }
        let mut timed: Vec<StepTime> = timed
            .into_iter()
            .map(|moved| StepTime { moved, waited: 0.0 })
            .collect();
        for dwell in run.dwells {
            if let Some(step) = timed.get_mut(dwell.step) {
                step.waited += dwell.seconds / 60.0;
            }
        }
        stood = values.last().or(stood);
        all.push(StepTimes {
            rated: rates.is_some(),
            turn_before,
            to_first: to_first(machine, runs, all_solved, rates.as_deref(), path).0,
            steps: timed,
            turn_after: Some(0.0),
        });
    }
    // The turn that ends the program is its last path's.
    if let (true, Some(from), Some(last)) = (any_turns, stood, all.last_mut()) {
        let mut to = from.clone();
        for (j, joint) in machine.joints.iter().enumerate() {
            if let Some((_, value)) = words.end_at.iter().find(|(w, _)| w == joint.word()) {
                to[j] = *value;
            }
        }
        last.turn_after = rates
            .as_ref()
            .map(|rates| rapid(rates, from, &to, &turning));
    }
    all
}
