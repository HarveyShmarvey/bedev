//! How long a program takes, from the moves it is written with.
//!
//! A move that cuts takes its tip's distance at its feed, and one fed in
//! inverse time the minutes its line says. A move that does not cut
//! takes as long as its slowest joint, each at the rate the machine's
//! file states for it, and a tool change the time the file states. A
//! file that states neither leaves both not known: no rate is assumed.
//! A wait takes the time the path says, and is counted with the moves
//! that cut, as the tool is in the cut while it waits.
//!
//! Not counted, since no file says them: how long a joint takes to come
//! to its rate and to rest, and the machine's own lines, which start the
//! spindle and take the tool clear. Where those lines leave the tool is
//! not known either, so the moves that bring it from there to a path's
//! first pose are counted and not timed. An arc is timed as the chords
//! it is written for, and every move by its values before they are
//! rounded to the program's decimal places.

use bedev_path::Motion;

use super::{turning_feed, turns_between, Run, Solved};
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
    /// part before it to its last, and for a program's last path the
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

/// The minutes a move that does not cut takes from one set of joint
/// values to another: as long as the joint that takes longest at its
/// rate. Only the joints `which` picks are counted.
fn rapid(rates: &[f64], from: &[f64], to: &[f64], which: &dyn Fn(usize) -> bool) -> f64 {
    let joints = (0..rates.len()).filter(|j| which(*j));
    joints.fold(0.0, |most: f64, j| {
        most.max((to[j] - from[j]).abs() / rates[j])
    })
}

/// How long each path takes, as [`super::write`] writes them.
pub(super) fn times(machine: &Machine, runs: &[Run], solved: &[Solved]) -> Vec<PathTime> {
    let words = &machine.words;
    let rates = machine.rapid_rates();
    let change = words.tool_change_time.map(|seconds| seconds / 60.0);
    let along = machine.along_spindle();
    let turns: Vec<bool> = machine.joints.iter().map(|j| j.turns()).collect();
    let turning = |j: usize| turns[j];
    // Where the joints that turn were last taken: the machine's own
    // lines do not turn them, so the turn before a path starts there.
    let mut stood: Option<&Vec<f64>> = None;
    let mut all: Vec<PathTime> = Vec::with_capacity(runs.len());
    for (path, (run, solved)) in runs.iter().zip(solved).enumerate() {
        let (values, on_way) = (&solved.values, &solved.on_way);
        let kept = path > 0 && runs[path - 1].path.tool == run.path.tool;
        let tool_change = if kept {
            ToolChange::Kept
        } else {
            ToolChange::Changed(change)
        };
        // What the moves that do not cut take at the joints' rates, and
        // what those take that are fed, whose lines say their time.
        let (mut cutting, mut at_rates, mut fed) = (0.0, 0.0, 0.0);
        let mut untimed = 0;
        if turns.iter().any(|t| *t) {
            match (stood, &rates) {
                (None, _) => untimed += 1,
                (Some(from), Some(rates)) => at_rates += rapid(rates, from, &values[0], &turning),
                (Some(_), None) => {}
            }
        }
        // The tool comes across, then to the first pose, from where the
        // lines that took it clear left it.
        let across = |j: usize| !along[j] && !turns[j];
        if along.iter().any(|a| *a) && (0..along.len()).any(across) {
            untimed += 1;
        }
        untimed += 1;
        let steps = &run.path.steps;
        for step in 1..steps.len() {
            let from = &values[step - 1];
            let cuts = match steps[step].motion {
                Motion::Cut { feed, .. } => Some(feed),
                Motion::Reposition => None,
            };
            if turns_between(machine, from, &values[step]) {
                // Fed in inverse time, line by line, cutting or not.
                let feed = turning_feed(run.path, step);
                let mut from = from;
                let mut took = 0.0;
                for to in on_way[step].iter().chain([&values[step]]) {
                    took += minutes(machine, run.origin, from, to, feed, 0.0, 0.0);
                    from = to;
                }
                match cuts {
                    Some(_) => cutting += took,
                    None => fed += took,
                }
            } else if let Some(feed) = cuts {
                let far = (steps[step].pose.tip - steps[step - 1].pose.tip).length();
                cutting += far / feed;
            } else if let Some(rates) = &rates {
                at_rates += rapid(rates, from, &values[step], &|_| true);
            }
        }
        cutting += run.dwells.iter().map(|d| d.seconds / 60.0).sum::<f64>();
        stood = values.last().or(stood);
        all.push(PathTime {
            tool_change,
            cutting,
            repositioning: rates.as_ref().map(|_| at_rates + fed),
            untimed,
        });
    }
    // The turn that ends the program is its last path's.
    if let (Some(rates), Some(from), Some(last)) = (&rates, stood, all.last_mut()) {
        let mut to = from.clone();
        for (j, joint) in machine.joints.iter().enumerate() {
            if let Some((_, value)) = words.end_at.iter().find(|(w, _)| w == joint.word()) {
                to[j] = *value;
            }
        }
        let took = rapid(rates, from, &to, &turning);
        last.repositioning = last.repositioning.map(|r| r + took);
    }
    all
}
