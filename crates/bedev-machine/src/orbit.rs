//! The turns of the part that are no step of a path: the one written
//! before each path, and the one that ends a program.
//!
//! The machine's own lines take the tool clear before each, and where
//! they leave the slides is what the machine states as `orbit_at`. With
//! that, a turn is the tool standing there while the joints that turn go
//! from where the path before left them to where the next begins.

use bedev_path::Pose;

use crate::program::{turns_between, Run};
use crate::Machine;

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

impl Machine {
    /// The values the slides are written with to stand where the machine
    /// says they do while the part turns, for `run`'s setup and tool,
    /// each joint in its place and a joint that turns at nothing. A
    /// slide the machine does not name is where `left` has it: the run
    /// whose path was cut before the turn, and its last values.
    fn orbit_slides(&self, run: &Run, left: (&Run, &[f64])) -> Option<Vec<f64>> {
        let past = self.past_offset(run.origin, run.gauge);
        let left_past = self.past_offset(left.0.origin, left.0.gauge);
        let mut slides = Vec::with_capacity(self.joints.len());
        for (j, joint) in self.joints.iter().enumerate() {
            if joint.turns() {
                slides.push(0.0);
                continue;
            }
            let named = self.words.orbit_at.iter().find(|(w, _)| w == joint.word());
            let stands = match named {
                Some((_, value)) => *value,
                None => left.1[j] + left_past[j]?,
            };
            slides.push(stands - past[j]?);
        }
        Some(slides)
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
        let Some(slides) = self.orbit_slides(run, left) else {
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
