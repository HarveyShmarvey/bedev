//! The turns of the part that are no step of a path: the one written
//! before each path, and the one that ends a program.
//!
//! The machine's own lines take the tool clear before each, and where
//! they leave the slides is what the machine states as `orbit_at`. With
//! that, a turn is the tool standing there while the joints that turn go
//! from where the path before left them to where the next begins.
//!
//! The moves of the tool to there and from there are given as well: the
//! one that takes it clear of a path, and those the program writes to
//! bring it to a path's first pose. Each is taken as one straight move
//! of the slides, all of them going their whole way at one share of it.

use bedev_path::Pose;

use crate::program::{turns_between, Run};
use crate::{Joint, Machine};

/// The most degrees a joint turns between two poses a turn is given at.
const PIECE: f64 = 0.5;

/// How much of a piece a turn may be longer than a whole number of them
/// and still be given in that many.
const PIECE_SLACK: f64 = 1e-9;

/// A turn of the part between paths, as the tool is seen from the part
/// while it is made.
#[derive(Debug, Clone, PartialEq)]
pub enum Orbit {
    /// No joint that turns is written at another number than it stands
    /// at, so nothing turns.
    Still,
    /// Where the joints turn from is not known: the turn before the
    /// first path of a program, and before the first path after the
    /// part is moved.
    FromUnknown,
    /// The machine does not state where its slides stand while the part
    /// turns.
    Unstated,
    /// Where the tool's tip is rests on how long a tool is, and the tool
    /// does not state it: the turn's own tool, or the tool of the path
    /// before, where a slide that is not named was left by it.
    NoGauge,
    /// The poses the tool has, in the frame of the path's setup and in
    /// millimetres, from where the turn begins to where it ends. No
    /// joint turns more than half a degree from one to the next, and
    /// every joint that turns goes its whole way at one share of it.
    Followed(Vec<Pose>),
}

/// A move of the tool between a path and where the slides stand while
/// the part turns, as it is seen from the part, which stays where it is.
#[derive(Debug, Clone, PartialEq)]
pub enum Reposition {
    /// No slide is written at another number than it stands at, or the
    /// program writes no such move.
    Still,
    /// Where a slide goes from is not known: the machine does not name
    /// it, and no path before left it anywhere, as before the first path
    /// of a program and before the first after the part is moved.
    FromUnknown,
    /// The machine does not state where its slides stand while the part
    /// turns.
    Unstated,
    /// Where the tool's tip is rests on how long a tool is, and the tool
    /// does not state it.
    NoGauge,
    /// More than one slide goes to where the machine says it stands, and
    /// which of them goes first is not known.
    NoOrder,
    /// The poses the tool has where the move begins and where it ends,
    /// in the frame of the path's setup and in millimetres. The tool's
    /// axis is the same at both.
    Followed([Pose; 2]),
}

/// The moves of the tool to a path's first pose and from its last, with
/// the path's tool in the spindle.
#[derive(Debug, Clone, PartialEq)]
pub struct Repositions {
    /// The line that takes the tool across to the path's first pose,
    /// after the part has turned.
    pub across: Reposition,
    /// The line that arrives at the path's first pose.
    pub to_first: Reposition,
    /// The machine's own lines that take the tool clear of the path's
    /// last pose, to where the slides stand while the part turns.
    pub clear: Reposition,
}

/// Why where a slide stands is not known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Unknown {
    /// Nothing says where it was left.
    Start,
    /// It rests on the length of a tool that does not state it.
    Gauge,
}

/// Where each joint is, as a program for a run's setup and tool writes
/// it, in the joints' order.
type Stands = Vec<Result<f64, Unknown>>;

/// One of the lines that bring the tool to a path's first pose.
pub(crate) struct Comes {
    pub from: Stands,
    pub to: Stands,
    /// Whether the line names each joint.
    pub names: Vec<bool>,
}

impl Machine {
    /// Which joints the line that takes the tool across to a path's
    /// first pose names, before the line that arrives there: the slides
    /// that do not move the tool along the spindle. `None` on a machine
    /// for which no such line is written.
    pub(crate) fn goes_across(&self) -> Option<Vec<bool>> {
        let along = self.along_spindle();
        let across: Vec<bool> = self
            .joints
            .iter()
            .zip(&along)
            .map(|(joint, along)| !along && !joint.turns())
            .collect();
        (along.contains(&true) && across.contains(&true)).then_some(across)
    }

    /// The words of the slides that a line of the machine's own gives a
    /// number and `orbit_at` does not name, in the joints' order: where
    /// such a line leaves the slide is said nowhere, so it is held to
    /// no limit of the joint.
    ///
    /// The lines are those written as they stand: the ones a program
    /// begins and ends with, those that ready and stop a tool, turn the
    /// coolant on, stop for the part to be moved and tell a brake. A
    /// line names a slide where one of its words is the slide's word
    /// with a number after it. What the number means there is the
    /// control's to say and is not read.
    pub fn slides_unplaced(&self) -> Vec<String> {
        let words = &self.words;
        let brakes = words.brakes.iter();
        let told = brakes.flat_map(|brake| brake.clamp.iter().chain(&brake.release));
        let framed = [
            &words.start,
            &words.ready,
            &words.coolant,
            &words.setup_change,
            &words.stop,
            &words.end,
        ];
        let lines: Vec<&String> = framed.into_iter().flatten().chain(told).collect();
        let slides = self.joints.iter().filter(|joint| !joint.turns());
        slides
            .map(Joint::word)
            .filter(|word| !words.orbit_at.iter().any(|(named, _)| named == word))
            .filter(|word| {
                // A number as a control may be given one: a sign or
                // none, digits, and a point anywhere among them or after.
                let number = |text: &str| {
                    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
                    digits.contains(|c: char| c.is_ascii_digit())
                        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
                        && digits.matches('.').count() <= 1
                };
                let names = |text: &str| text.strip_prefix(word).is_some_and(number);
                lines.iter().any(|line| line.split(' ').any(names))
            })
            .map(str::to_string)
            .collect()
    }

    /// The value the machine says a joint stands at while the part
    /// turns, as the machine counts it.
    fn orbit_value(&self, j: usize) -> Option<f64> {
        let word = self.joints[j].word();
        let named = self.words.orbit_at.iter().find(|(w, _)| w == word);
        named.map(|(_, value)| *value)
    }

    /// The values the slides are written with to stand where the machine
    /// says they do while the part turns, for `run`'s setup and tool,
    /// each joint in its place and a joint that turns at nothing. A
    /// slide the machine does not name is where `left` has it: the run
    /// whose path was cut before, and its last values.
    fn orbit_slides(&self, run: &Run, left: Option<(&Run, &[f64])>) -> Stands {
        let past = self.past_offset(run.origin, run.gauge);
        let left = left.map(|(run, last)| (self.past_offset(run.origin, run.gauge), last));
        let slide = |j: usize| {
            let past = past[j].ok_or(Unknown::Gauge);
            match (self.orbit_value(j), &left) {
                (Some(value), _) => Ok(value - past?),
                (None, None) => Err(Unknown::Start),
                (None, Some((left_past, last))) => {
                    let (was, is) = (left_past[j].ok_or(Unknown::Gauge)?, past?);
                    Ok(if was == is {
                        last[j]
                    } else {
                        last[j] + was - is
                    })
                }
            }
        };
        let joints = self.joints.iter().enumerate();
        joints
            .map(|(j, joint)| if joint.turns() { Ok(0.0) } else { slide(j) })
            .collect()
    }

    /// The lines that bring the tool to `first`, the first values of
    /// `run`'s path, from where the machine says its slides stand, with
    /// the part turned already. `left` is the run whose path was cut
    /// before, and its last values.
    pub(crate) fn comes(
        &self,
        run: &Run,
        left: Option<(&Run, &[f64])>,
        first: &[f64],
    ) -> Vec<Comes> {
        let mut from = self.orbit_slides(run, left);
        for (j, joint) in self.joints.iter().enumerate() {
            if joint.turns() {
                from[j] = Ok(first[j]);
            }
        }
        let every = vec![true; self.joints.len()];
        let mut lines = Vec::new();
        for names in self.goes_across().into_iter().chain([every]) {
            let mut to = from.clone();
            for j in 0..to.len() {
                if names[j] {
                    to[j] = Ok(first[j]);
                }
            }
            lines.push(Comes {
                from: std::mem::replace(&mut from, to.clone()),
                to,
                names,
            });
        }
        lines
    }

    /// Whether a joint is written at two numbers, or is not known to be
    /// written at one.
    fn moves(&self, from: Result<f64, Unknown>, to: Result<f64, Unknown>) -> bool {
        match (from, to) {
            (Ok(from), Ok(to)) => self.words.number(from) != self.words.number(to),
            (from, to) => from != to,
        }
    }

    /// The move of `run`'s tool from one set of values to another.
    fn reposition(&self, run: &Run, from: &Stands, to: &Stands) -> Reposition {
        if !from.iter().zip(to).any(|(from, to)| self.moves(*from, *to)) {
            return Reposition::Still;
        }
        let known = |stands: &Stands| stands.iter().copied().collect::<Result<Vec<f64>, _>>();
        match (known(from), known(to)) {
            (Ok(from), Ok(to)) => {
                Reposition::Followed([self.pose(&from, run.origin), self.pose(&to, run.origin)])
            }
            _ if from.iter().chain(to).any(|at| *at == Err(Unknown::Start)) => {
                Reposition::FromUnknown
            }
            _ => Reposition::NoGauge,
        }
    }

    /// The move that takes `run`'s tool clear of its path, whose last
    /// values are `last`. It is one straight move where one slide goes.
    fn clear_of(&self, run: &Run, last: &[f64]) -> Reposition {
        let from: Stands = last.iter().map(|value| Ok(*value)).collect();
        let to: Stands = self
            .orbit_slides(run, Some((run, last)))
            .into_iter()
            .enumerate()
            .map(|(j, stands)| match self.orbit_value(j) {
                Some(_) => stands,
                None => Ok(last[j]),
            })
            .collect();
        let going = from
            .iter()
            .zip(&to)
            .filter(|(from, to)| self.moves(**from, **to));
        if going.count() > 1 && to.iter().all(Result::is_ok) {
            return Reposition::NoOrder;
        }
        self.reposition(run, &from, &to)
    }

    /// The moves of the tool to the first pose of each path and from its
    /// last, one for each path in their order. `ends` and `moved` are as
    /// [`Machine::orbits`] takes them.
    pub(crate) fn repositions(
        &self,
        runs: &[Run],
        ends: &[(&[f64], &[f64])],
        moved: &dyn Fn(usize) -> bool,
    ) -> Vec<Repositions> {
        let of = |path: usize| {
            let (run, (first, last)) = (&runs[path], ends[path]);
            if self.words.orbit_at.is_empty() {
                return Repositions {
                    across: Reposition::Unstated,
                    to_first: Reposition::Unstated,
                    clear: Reposition::Unstated,
                };
            }
            let left = path.checked_sub(1).filter(|_| !moved(path));
            let left = left.map(|left| (&runs[left], ends[left].1));
            let mut lines = self
                .comes(run, left, first)
                .into_iter()
                .map(|line| self.reposition(run, &line.from, &line.to))
                .rev();
            Repositions {
                to_first: lines.next().unwrap_or(Reposition::Still),
                across: lines.next().unwrap_or(Reposition::Still),
                clear: self.clear_of(run, last),
            }
        };
        (0..runs.len().min(ends.len())).map(of).collect()
    }

    /// The turn from the joints at `from` to them at `to`, made with
    /// `run`'s tool in the spindle after the path of `left` was cut.
    fn orbit(&self, run: &Run, left: (&Run, &[f64]), from: &[f64], to: &[f64]) -> Orbit {
        if !turns_between(self, from, to) {
            return Orbit::Still;
        }
        if self.words.orbit_at.is_empty() {
            return Orbit::Unstated;
        }
        let slides = self.orbit_slides(run, Some(left));
        let Ok(slides) = slides.into_iter().collect::<Result<Vec<f64>, _>>() else {
            return Orbit::NoGauge;
        };
        let turning = self.joints.iter().enumerate().filter(|(_, j)| j.turns());
        let most = turning
            .map(|(j, _)| (to[j] - from[j]).abs())
            .fold(0.0, f64::max);
        let pieces = (most / PIECE - PIECE_SLACK).ceil().max(1.0) as usize;
        let poses = (0..=pieces).map(|k| {
            let share = k as f64 / pieces as f64;
            let values: Vec<f64> = self
                .joints
                .iter()
                .enumerate()
                .map(|(j, joint)| match (joint.turns(), k == pieces) {
                    (false, _) => slides[j],
                    (true, true) => to[j],
                    (true, false) => from[j] + (to[j] - from[j]) * share,
                })
                .collect();
            self.pose(&values, run.origin)
        });
        Orbit::Followed(poses.collect())
    }

    /// The turn written before each path, one for each in their order,
    /// and the turn that ends the program. `ends` holds each path's
    /// first and last values, and `moved` whether the part is moved
    /// before it.
    pub(crate) fn orbits(
        &self,
        runs: &[Run],
        ends: &[(&[f64], &[f64])],
        moved: &dyn Fn(usize) -> bool,
    ) -> (Vec<Orbit>, Orbit) {
        let before = |path: usize| {
            let Some(left) = path.checked_sub(1).filter(|_| !moved(path)) else {
                return Orbit::FromUnknown;
            };
            let from = ends[left].1;
            self.orbit(&runs[path], (&runs[left], from), from, ends[path].0)
        };
        let all = (0..runs.len().min(ends.len())).map(before).collect();
        let last = runs.last().zip(ends.last());
        let ending = match last {
            Some((run, (_, from))) if !self.words.end_at.is_empty() => {
                let mut to = from.to_vec();
                for (j, joint) in self.joints.iter().enumerate() {
                    let named = self.words.end_at.iter().find(|(w, _)| w == joint.word());
                    if let Some((_, value)) = named {
                        to[j] = *value;
                    }
                }
                self.orbit(run, (run, from), from, &to)
            }
            _ => Orbit::Still,
        };
        (all, ending)
    }
}
