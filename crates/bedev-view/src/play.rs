//! A run played through time: where the tool is at each moment of its
//! path, and where along it the window is looking.

use std::sync::Arc;

use bedev_math::P3;
use bedev_path::{Motion, Path, Pose};
use bedev_project::{between, Moved, StepTimes};
use bedev_stock::Stock;
use bedev_tool::Tool;

/// How fast a reposition is played where nothing says how long the run's
/// take, in millimetres a minute: a path does not say, and the core times
/// them only for a machine whose file states its rapid rates.
pub const RAPID: f64 = 5000.0;

/// How many times faster than the feeds a run may be played. The first is
/// as fast as the machine would cut it.
pub const SPEEDS: [f64; 4] = [1.0, 4.0, 16.0, 64.0];

/// Which of [`SPEEDS`] a window first plays at.
pub const FIRST_SPEED: usize = 1;

/// One run as it is played: its path with the time the tool leaves each
/// step, and what the stock it cuts is cut from and with.
#[derive(Debug)]
pub struct Played {
    pub path: Path,
    /// The run's tool.
    pub tool: Tool,
    /// The stock before the run.
    pub before: Stock,
    /// The seconds from the first step to each step, as it is played. The
    /// first step takes none: how the tool came to it is not in the path.
    seconds: Vec<f64>,
    /// Of those seconds, the ones the core's time of the run counts: all
    /// of them where it times the moves that do not cut, and where it
    /// does not, those of the moves that cut and of the waits.
    timed: Vec<f64>,
    /// The seconds the core's time of the run counts before its first
    /// step is left and after its last, which are no step of it.
    lead: f64,
    tail: f64,
    /// Of the moves that arrive at the steps up to each step, how many
    /// cut. The rest reposition.
    cuts: Vec<u32>,
    /// How long the core says each step of the run takes, which it is
    /// played by. Nothing for a run of a project with no program.
    time: Option<StepTimes>,
    /// True where a move that does not cut is played at [`RAPID`].
    assumes: bool,
    /// How many letters the longest thing said of the tool's tip anywhere
    /// along the run has, and of its axis.
    room: [usize; 2],
}

/// The seconds up to a place along a path, of those up to each step.
fn upto(seconds: &[f64], step: usize, share: f64) -> f64 {
    match (seconds.get(step), seconds.get(step + 1)) {
        (Some(from), Some(to)) => from + (to - from) * share,
        (Some(from), None) => *from,
        _ => 0.0,
    }
}

/// The place along a path so many of the seconds up to each step are up
/// to. At a moment several steps share, it is the last of them.
fn place(all: &[f64], seconds: f64) -> f64 {
    let whole = all.last().copied().unwrap_or(0.0);
    if seconds >= whole {
        return all.len().saturating_sub(1) as f64;
    }
    let passed = all.partition_point(|s| *s <= seconds);
    let Some(step) = passed.checked_sub(1) else {
        return 0.0;
    };
    let (from, to) = (all[step], all[step + 1]);
    step as f64 + (seconds.max(from) - from) / (to - from)
}

/// The minutes the core's time of a run counts before the run's first
/// step is left: the turn of the part before it, where the machine's file
/// rates it, those of the moves to the first step that it times, and a
/// wait there.
pub fn lead(time: &StepTimes) -> f64 {
    let turn = time.turn_before.filter(|_| time.rated).unwrap_or(0.0);
    turn + time.to_first.unwrap_or(0.0) + time.steps.first().map_or(0.0, |step| step.waited)
}

/// The minutes the core's time of a run counts after the run's last
/// step: the turn that ends the program, where the machine's file rates
/// it.
pub fn tail(time: &StepTimes) -> f64 {
    time.turn_after.filter(|_| time.rated).unwrap_or(0.0)
}

impl Played {
    /// A run as it is played. `time` is how long the core says each of
    /// its steps takes in its setup's program, and it is played by that,
    /// a wait at the step it is made at. A move the core does not time is
    /// played at [`RAPID`], and so is every move that does not cut of a
    /// project with no program, whose moves that cut are played at their
    /// feeds.
    pub fn of(path: &Path, tool: &Tool, before: &Stock, time: Option<&StepTimes>) -> Played {
        let rated = time.is_some_and(|time| time.rated);
        let mut seconds = Vec::with_capacity(path.steps.len());
        let mut timed = Vec::with_capacity(path.steps.len());
        let mut cuts = Vec::with_capacity(path.steps.len());
        let (mut clock, mut counted, mut cut) = (0.0, 0.0, 0);
        let mut assumes = false;
        if !path.steps.is_empty() {
            seconds.push(clock);
            timed.push(counted);
            cuts.push(cut);
        }
        for (before, pair) in path.steps.windows(2).enumerate() {
            let far = (pair[1].pose.tip - pair[0].pose.tip).length();
            let cutting = matches!(pair[1].motion, Motion::Cut { .. });
            // What the step takes to play, and how much of that the
            // core's time of the run counts.
            let (took, counts) = match time.and_then(|time| time.steps.get(before + 1)) {
                Some(step) => {
                    let waited = step.waited * 60.0;
                    match step.moved {
                        Moved::Reposition(None) => {
                            assumes = true;
                            (far / RAPID * 60.0 + waited, waited)
                        }
                        Moved::RepositionFed(minutes) if !rated => {
                            (minutes * 60.0 + waited, waited)
                        }
                        moved => {
                            let all = moved.minutes().unwrap_or(0.0) * 60.0 + waited;
                            (all, all)
                        }
                    }
                }
                None => match pair[1].motion {
                    // A feed that is not a rate takes no time, and is no
                    // path's that was written as a program.
                    Motion::Cut { feed, .. } if feed.is_finite() && feed > 0.0 => {
                        let took = far / feed * 60.0;
                        (took, took)
                    }
                    Motion::Cut { .. } => (0.0, 0.0),
                    Motion::Reposition => {
                        assumes = true;
                        (far / RAPID * 60.0, 0.0)
                    }
                },
            };
            cut += u32::from(cutting);
            clock += took;
            counted += counts;
            seconds.push(clock);
            timed.push(counted);
            cuts.push(cut);
        }
        Played {
            room: room(path),
            path: path.clone(),
            tool: tool.clone(),
            before: before.clone(),
            seconds,
            timed,
            lead: time.map_or(0.0, lead) * 60.0,
            tail: time.map_or(0.0, tail) * 60.0,
            cuts,
            time: time.cloned(),
            assumes,
        }
    }

    /// How many letters the longest thing [`pose_readout`] says of the
    /// tool's tip anywhere along the run has, and of its axis.
    pub fn room(&self) -> [usize; 2] {
        self.room
    }

    /// The same run, played by another time.
    pub fn retimed(&self, time: Option<&StepTimes>) -> Played {
        Played::of(&self.path, &self.tool, &self.before, time)
    }

    /// How long the core says each step of the run takes, which it is
    /// played by.
    pub fn time(&self) -> Option<&StepTimes> {
        self.time.as_ref()
    }

    /// True when a move of the run that does not cut is played at
    /// [`RAPID`], since nothing says how long it takes.
    pub fn assumes(&self) -> bool {
        self.assumes
    }

    /// Where along the path its end is: the playhead is counted in steps
    /// from the first, and stands between two while the tool moves from
    /// one to the next.
    pub fn end(&self) -> f64 {
        self.path.steps.len().saturating_sub(1) as f64
    }

    /// The seconds the whole run takes to play.
    pub fn whole(&self) -> f64 {
        self.seconds.last().copied().unwrap_or(0.0)
    }

    /// The step the playhead is at or has last passed, and how much of the
    /// move to the next is done.
    fn split(&self, at: f64) -> (usize, f64) {
        let at = at.clamp(0.0, self.end());
        let step = at.floor();
        (step as usize, at - step)
    }

    /// The seconds from the first step to the playhead.
    pub fn seconds(&self, at: f64) -> f64 {
        let (step, share) = self.split(at);
        upto(&self.seconds, step, share)
    }

    /// Where the playhead is so many seconds from the first step. At a
    /// moment several steps share, it is at the last of them.
    pub fn at(&self, seconds: f64) -> f64 {
        place(&self.seconds, seconds)
    }

    /// The seconds the core's time of the run counts: its steps', and
    /// what it counts before the first and after the last.
    fn counted(&self) -> f64 {
        self.lead + self.timed.last().copied().unwrap_or(0.0) + self.tail
    }

    /// The share of the time the core counts of the run that is gone at
    /// the playhead, from nothing to one: at the first step what the
    /// core counts before it is gone, and at the last what it counts
    /// after is to come. Nothing of a run none of whose time it counts.
    pub fn share(&self, at: f64) -> f64 {
        let whole = self.counted();
        if whole <= 0.0 {
            return 0.0;
        }
        let (step, share) = self.split(at);
        ((self.lead + upto(&self.timed, step, share)) / whole).clamp(0.0, 1.0)
    }

    /// Where the playhead is when this share of the time the core counts
    /// of the run is gone: at the first step through what the core counts
    /// before it, and at the last through what it counts after.
    pub fn at_share(&self, share: f64) -> f64 {
        let gone = self.counted() * share.clamp(0.0, 1.0) - self.lead;
        place(&self.timed, gone.max(0.0))
    }

    /// Where the tool is at the playhead: between two steps its tip is on
    /// the straight line between theirs and its axis on the shortest arc
    /// between theirs. Nothing for a path with no steps.
    pub fn pose(&self, at: f64) -> Option<Pose> {
        let (step, share) = self.split(at);
        let from = self.path.steps.get(step)?.pose;
        match self.path.steps.get(step + 1) {
            Some(to) if share > 0.0 => Some(between(&from, &to.pose, share)),
            _ => Some(from),
        }
    }

    /// What of a path's moves is done at the playhead, as the 3D view
    /// draws them.
    pub fn done(&self, at: f64) -> Done {
        let (step, share) = self.split(at);
        let cuts = |step: usize| self.cuts.get(step).copied().unwrap_or(0);
        let moving = (share > 0.0).then_some(step + 1);
        let arrived = moving.unwrap_or(step);
        Done {
            cuts: [cuts(step), cuts(arrived)],
            repositions: [step as u32 - cuts(step), arrived as u32 - cuts(arrived)],
            moving: moving.map(|to| {
                let ends = [self.path.steps[step].pose.tip, self.path.steps[to].pose.tip];
                let cutting = matches!(self.path.steps[to].motion, Motion::Cut { .. });
                (ends, cutting)
            }),
        }
    }

    /// Where along the path a ladder of at most `most` rungs stands its
    /// rungs: spread evenly through the run's time, none at the first
    /// step, where nothing is cut yet, and none at the last, where the
    /// stock is the one the run left. They rise.
    pub fn rungs(&self, most: usize) -> Vec<f64> {
        let spread = (1..=most).map(|rung| self.at(self.whole() * rung as f64 / (most + 1) as f64));
        let mut rungs: Vec<f64> = spread.filter(|at| *at > 0.0 && *at < self.end()).collect();
        rungs.dedup();
        rungs
    }
}

/// What of a path's moves is done at a playhead. The moves that cut are
/// drawn as one shape and the ones that reposition as another, each in the
/// path's order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Done {
    /// How many of the moves that cut are done, and after how many of
    /// them the ones to come begin. The two differ by the one the tool is
    /// in the middle of.
    pub cuts: [u32; 2],
    /// The same of the moves that reposition.
    pub repositions: [u32; 2],
    /// The move the tool is in the middle of: where it begins and ends,
    /// and whether it cuts.
    pub moving: Option<([P3; 2], bool)>,
}

/// Where along a run the window is looking, and whether it is moving.
#[derive(Debug, Clone)]
pub struct Playhead {
    /// The run it is on.
    pub of: Arc<Played>,
    /// Where along the run's path, in steps from its first.
    pub at: f64,
    pub playing: bool,
}

/// What is done to a playhead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    /// Play, or stop playing.
    Toggle,
    /// To this many seconds from the first step.
    Seek(f64),
    /// One step on, or one back.
    Step { on: bool },
    /// To the first step, or the last.
    Jump { end: bool },
    /// To this step, from nothing.
    To(usize),
}

impl Playhead {
    /// A playhead at the end of a run, where the stock is as the run left
    /// it.
    pub fn at_end(of: Arc<Played>) -> Playhead {
        Playhead {
            at: of.end(),
            playing: false,
            of,
        }
    }

    /// True when the playhead is at the end of its run.
    pub fn ended(&self) -> bool {
        self.at >= self.of.end()
    }

    /// The playhead on the run a project read again has in the place of
    /// this one's. It stays where it is if the path is what it was, and is
    /// at the end of the new one if not.
    pub fn again(&self, of: &Arc<Played>) -> Playhead {
        if Arc::ptr_eq(&self.of, of) || self.of.path == of.path {
            Playhead {
                of: of.clone(),
                ..self.clone()
            }
        } else {
            Playhead::at_end(of.clone())
        }
    }

    pub fn act(&mut self, act: Act) {
        let end = self.of.end();
        match act {
            // Played from its end, a run begins again.
            Act::Toggle => {
                self.playing = !self.playing;
                if self.playing && self.ended() {
                    self.at = 0.0;
                }
            }
            Act::Seek(seconds) => self.at = self.of.at(seconds.max(0.0)),
            Act::Step { on } => {
                self.playing = false;
                self.at = if on {
                    (self.at.floor() + 1.0).min(end)
                } else {
                    (self.at.ceil() - 1.0).max(0.0)
                };
            }
            Act::Jump { end: to_end } => {
                self.playing = false;
                self.at = if to_end { end } else { 0.0 };
            }
            Act::To(step) => {
                self.playing = false;
                self.at = (step as f64).min(end);
            }
        }
    }

    /// Moves a playing playhead on by `seconds` of the run's own time. At
    /// the end of the run it stops.
    pub fn pass(&mut self, seconds: f64) {
        if !self.playing {
            return;
        }
        self.at = self.of.at(self.of.seconds(self.at) + seconds);
        if self.ended() {
            self.playing = false;
        }
    }
}

/// Which of the rungs standing at these places along a path, which rise,
/// shows the stock at a playhead: the last at or before it. Nothing
/// before the first.
pub fn rung(rungs: impl IntoIterator<Item = f64>, at: f64) -> Option<usize> {
    let passed = rungs.into_iter().take_while(|rung| *rung <= at).count();
    passed.checked_sub(1)
}

/// Snaps near-zero values so `-0.00` is never shown.
fn clean(v: f64) -> f64 {
    if v.abs() < 5e-4 {
        0.0
    } else {
        v
    }
}

/// Formats a tool axis cleanly: a cardinal label (`+Z`, `-X`, ...) when
/// aligned within `1e-4`, otherwise its unit vector.
pub fn axis_label(axis: bedev_math::V3) -> String {
    let cardinals = [
        (bedev_math::V3::Z, "+Z"),
        (-bedev_math::V3::Z, "-Z"),
        (bedev_math::V3::X, "+X"),
        (-bedev_math::V3::X, "-X"),
        (bedev_math::V3::Y, "+Y"),
        (-bedev_math::V3::Y, "-Y"),
    ];
    for (dir, label) in cardinals {
        if (axis - dir).length() < 1e-4 {
            return label.to_string();
        }
    }
    format!(
        "({:.2}, {:.2}, {:.2})",
        clean(axis.x),
        clean(axis.y),
        clean(axis.z)
    )
}

/// How many letters the longest thing [`pose_readout`] says of the tool's
/// tip anywhere along a path has, and of its axis. Between two steps the
/// tip is between theirs, so no number said of it is longer than the
/// longer of the least and the most a step has; and an axis that turns is
/// said as a vector wherever it is not along one of the frame's.
fn room(path: &Path) -> [usize; 2] {
    let Some(first) = path.steps.first() else {
        return [0, 0];
    };
    let tip = |pose: &Pose| [pose.tip.x, pose.tip.y, pose.tip.z];
    let (mut least, mut most) = (tip(&first.pose), tip(&first.pose));
    let mut turns = false;
    for step in &path.steps {
        let at = tip(&step.pose);
        for k in 0..3 {
            least[k] = least[k].min(at[k]);
            most[k] = most[k].max(at[k]);
        }
        turns |= (step.pose.axis - first.pose.axis).length() > 1e-9;
    }
    let long = |v: f64| format!("{:.2}", clean(v)).len();
    let numbers: usize = (0..3).map(|k| long(least[k]).max(long(most[k]))).sum();
    let axis = if turns {
        "axis (-0.00, -0.00, -0.00)".len()
    } else {
        pose_readout(first.pose).1.len()
    };
    ["tip (, , )".len() + numbers, axis]
}

/// Formats a tool pose for the transport bar as `(tip, axis)` in the part's
/// frame, so narrow views can wrap them cleanly without clipping.
pub fn pose_readout(pose: Pose) -> (String, String) {
    (
        format!(
            "tip ({:.2}, {:.2}, {:.2})",
            clean(pose.tip.x),
            clean(pose.tip.y),
            clean(pose.tip.z),
        ),
        format!("axis {}", axis_label(pose.axis)),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bedev_math::{Portable, V3};
    use bedev_path::{Contact, SetupId, Step, ToolId};
    use bedev_project::StepTime;
    use bedev_stock::Blank;
    use bedev_tool::Kind;

    fn step(tip: [f64; 3], axis: V3, feed: Option<f64>) -> Step {
        Step {
            pose: Pose {
                tip: P3::new(tip[0], tip[1], tip[2]),
                axis,
            },
            motion: match feed {
                Some(feed) => Motion::Cut {
                    contact: Contact::Face,
                    feed,
                },
                None => Motion::Reposition,
            },
        }
    }

    /// A run of `steps` on a small block, with a rod.
    pub(crate) fn played(steps: Vec<Step>) -> Arc<Played> {
        timed(steps, None)
    }

    /// The same, played by the time the core says it takes.
    pub(crate) fn timed(steps: Vec<Step>, time: Option<&StepTimes>) -> Arc<Played> {
        let path = Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps,
        };
        let blank = Blank::Box {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(8.0, 8.0, 8.0),
        };
        let stock = Stock::new(blank, Some(1.0)).expect("a blank");
        Arc::new(Played::of(
            &path,
            &Tool::new(Kind::Endmill, 2.0),
            &stock,
            time,
        ))
    }

    /// Down at 300, along at 600 and at 1200, a step that goes nowhere,
    /// and up without cutting: 2, 6, 3, 0 and 0.6 seconds.
    pub(crate) fn run() -> Arc<Played> {
        played(vec![
            step([0.0, 0.0, 10.0], V3::Z, None),
            step([0.0, 0.0, 0.0], V3::Z, Some(300.0)),
            step([60.0, 0.0, 0.0], V3::Z, Some(600.0)),
            step([60.0, 60.0, 0.0], V3::Z, Some(1200.0)),
            step([60.0, 60.0, 0.0], V3::Z, Some(1200.0)),
            step([60.0, 60.0, 50.0], V3::Z, None),
        ])
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_time_of_a_run_is_its_lengths_at_its_feeds() {
        let run = run();
        assert_eq!(run.end(), 5.0);
        let whole = 2.0 + 6.0 + 3.0 + 50.0 / RAPID * 60.0;
        assert!(near(run.whole(), whole));
        for (at, seconds) in [(0.0, 0.0), (1.0, 2.0), (1.5, 5.0), (2.0, 8.0), (3.0, 11.0)] {
            assert!(near(run.seconds(at), seconds), "{at}");
            assert!(near(run.at(seconds), at) || at == 3.0, "{seconds}");
        }
        // A moment two steps share is the later one's, so time that
        // passes is never held at a step that goes nowhere.
        assert!(near(run.at(11.0), 4.0));
        assert!(near(run.seconds(3.5), 11.0) && near(run.seconds(4.0), 11.0));
        // Before the first step and past the last are the ends.
        assert_eq!((run.at(-1.0), run.at(whole + 5.0)), (0.0, 5.0));
        assert!(near(run.seconds(99.0), whole) && near(run.seconds(-3.0), 0.0));
        // Every moment and the place it is at agree.
        for tenth in 0..=(whole * 10.0) as usize {
            let seconds = tenth as f64 / 10.0;
            assert!(near(run.seconds(run.at(seconds)), seconds), "{seconds}");
        }

        let none = played(Vec::new());
        assert_eq!((none.end(), none.whole(), none.at(1.0)), (0.0, 0.0, 0.0));
        assert!(none.pose(0.0).is_none());
    }

    /// What the core says the steps of [`run`] take on a machine whose
    /// file states its rates or does not: twice as long cutting as the
    /// feeds say, as where the part turns, a wait of a second at the
    /// third step, and six seconds for the one move that does not cut,
    /// with three to turn the part before the run and four after it.
    pub(crate) fn times(rated: bool) -> StepTimes {
        let step = |moved: Moved, waited: f64| StepTime {
            moved,
            waited: waited / 60.0,
        };
        StepTimes {
            rated,
            turn_before: rated.then_some(3.0 / 60.0),
            to_first: None,
            steps: vec![
                step(Moved::First, 0.0),
                step(Moved::Cut(4.0 / 60.0), 0.0),
                step(Moved::Cut(12.0 / 60.0), 1.0),
                step(Moved::Cut(6.0 / 60.0), 0.0),
                step(Moved::Cut(0.0), 0.0),
                step(Moved::Reposition(rated.then_some(0.1)), 0.0),
            ],
            turn_after: rated.then_some(4.0 / 60.0),
        }
    }

    #[test]
    fn a_run_is_played_in_the_time_the_core_says_each_step_takes() {
        let steps = || run().path.steps.clone();
        let stated = timed(steps(), Some(&times(true)));
        assert!(!stated.assumes());
        // Each step is left when the core says, a wait at its own step.
        assert!(near(stated.whole(), 29.0));
        for (at, seconds) in [(1.0, 4.0), (2.0, 17.0), (4.0, 23.0), (4.5, 26.0)] {
            assert!(near(stated.seconds(at), seconds), "{at}");
        }
        // The time the core counts of the run is its steps' and the
        // turns before and after it, which are no step: the first step
        // is where the turn before is gone, and the last where the turn
        // after is to come.
        let counted = lead(&times(true)) + stated.time().unwrap().cutting();
        let counted = counted + times(true).repositioning_steps().unwrap() + tail(&times(true));
        assert!(near(counted * 60.0, 36.0));
        for (at, seconds) in [
            (0.0, 3.0),
            (1.0, 7.0),
            (2.0, 20.0),
            (4.5, 29.0),
            (5.0, 32.0),
        ] {
            assert!(near(stated.share(at), seconds / 36.0), "{at}");
        }
        assert!(near(stated.at_share(0.5), 1.0 + 11.0 / 13.0));
        assert_eq!((stated.at_share(0.0), stated.at_share(1.0)), (0.0, 5.0));
        assert_eq!(
            (stated.at_share(3.0 / 36.0), stated.at_share(0.9)),
            (0.0, 5.0)
        );

        // Where the core does not time a move that does not cut, it is
        // played at a rate of the window's own, which is said, and is
        // none of the time the core counts; nor is a turn.
        let cutting = timed(steps(), Some(&times(false)));
        assert!(cutting.assumes());
        assert!(near(cutting.whole(), 23.0 + 50.0 / RAPID * 60.0));
        assert!(near(cutting.share(1.0), 4.0 / 23.0));
        assert_eq!(
            (cutting.share(0.0), cutting.share(4.0), cutting.share(5.0)),
            (0.0, 1.0, 1.0)
        );
        assert!(near(cutting.at_share(0.5), 1.0 + 7.5 / 13.0));
        assert_eq!(cutting.at_share(1.0), 5.0);
        // A move that does not cut and is fed is played as long as its
        // lines say, and counted only where the others are.
        for rated in [true, false] {
            let mut fed = times(rated);
            fed.steps[5].moved = Moved::RepositionFed(0.05);
            let fed = timed(steps(), Some(&fed));
            assert!(!fed.assumes());
            assert!(near(fed.whole(), 26.0));
            let gone = if rated { 26.0 / 33.0 } else { 1.0 };
            assert!(near(fed.share(4.0), gone), "{rated}");
        }
        // Every share past the turn before and the place it is at agree.
        for tenth in 1..9 {
            let share = f64::from(tenth) / 10.0;
            assert!(near(cutting.share(cutting.at_share(share)), share));
            assert!(near(stated.share(stated.at_share(share)), share));
        }

        // A run of a project with no program is played at its feeds.
        let bare = run();
        assert!(bare.assumes() && bare.time().is_none());
        assert_eq!(bare.share(5.0), 1.0);
        // A run with no move that does not cut assumes nothing.
        assert!(!played(steps()[1..4].to_vec()).assumes());
        // A run none of whose time is counted has no share gone.
        let mut none = times(false);
        none.steps.truncate(1);
        none.steps.push(times(false).steps[5]);
        let still = timed(vec![steps()[0], steps()[5]], Some(&none));
        assert_eq!((still.share(1.0), still.at_share(0.5)), (0.0, 1.0));
    }

    #[test]
    fn between_two_steps_the_tool_is_part_of_the_way_from_one_to_the_next() {
        let lean = V3::new(0.0, -0.6, 0.8);
        let run = played(vec![
            step([0.0, 0.0, 10.0], V3::Z, None),
            step([10.0, 4.0, 0.0], lean, Some(300.0)),
            step([10.0, 4.0, 0.0], V3::new(0.0, 1.0, 0.0), Some(300.0)),
        ]);
        assert_eq!(run.pose(0.0), Some(run.path.steps[0].pose));
        assert_eq!(run.pose(1.0), Some(run.path.steps[1].pose));
        assert_eq!(run.pose(7.0), Some(run.path.steps[2].pose));

        // The tip is on the line between the two tips, and the axis has
        // turned its share of the way from one axis to the other.
        let quarter = run.pose(0.25).expect("a pose");
        assert!((quarter.tip - P3::new(2.5, 1.0, 7.5)).length() < 1e-12);
        let whole = V3::Z.dot(lean).pacos();
        assert!((V3::Z.dot(quarter.axis).pacos() - whole * 0.25).abs() < 1e-9);
        assert!(near(quarter.axis.length(), 1.0));
        // An axis that turns while the tip stands turns the same way.
        let turning = run.pose(1.5).expect("a pose");
        assert_eq!(turning.tip, P3::new(10.0, 4.0, 0.0));
        assert!(turning.axis.dot(lean) > 0.0 && turning.axis.y > lean.y);
    }

    #[test]
    fn the_moves_done_at_a_playhead_are_the_ones_the_tool_has_finished() {
        let run = run();
        // At a step, every move up to it is done and the rest are to come.
        let at_two = run.done(2.0);
        assert_eq!((at_two.cuts, at_two.repositions), ([2, 2], [0, 0]));
        assert_eq!(at_two.moving, None);
        // In the middle of a move, that move is neither.
        let cutting = run.done(2.5);
        assert_eq!((cutting.cuts, cutting.repositions), ([2, 3], [0, 0]));
        let ends = [P3::new(60.0, 0.0, 0.0), P3::new(60.0, 60.0, 0.0)];
        assert_eq!(cutting.moving, Some((ends, true)));
        let lifting = run.done(4.5);
        assert_eq!((lifting.cuts, lifting.repositions), ([4, 4], [0, 1]));
        assert!(matches!(lifting.moving, Some((_, false))));
        let ended = run.done(5.0);
        assert_eq!((ended.cuts, ended.repositions), ([4, 4], [1, 1]));
        assert_eq!(run.done(0.0).cuts, [0, 0]);
    }

    #[test]
    fn a_playhead_plays_to_the_end_and_stops_and_steps_a_step_at_a_time() {
        let run = run();
        let mut head = Playhead::at_end(run.clone());
        assert!(head.ended() && !head.playing);

        // Played from the end, the run begins again.
        head.act(Act::Toggle);
        assert_eq!((head.at, head.playing), (0.0, true));
        head.pass(1.0);
        assert!(near(head.at, 0.5));
        head.pass(4.0);
        assert!(near(head.at, 1.5) && head.playing);
        // Stopped, time does not move it, and played again it goes on
        // from where it is.
        head.act(Act::Toggle);
        head.pass(100.0);
        assert!(near(head.at, 1.5) && !head.playing);
        head.act(Act::Toggle);
        assert!(near(head.at, 1.5) && head.playing);
        // Past the end it is at the end, stopped.
        head.pass(1000.0);
        assert_eq!((head.at, head.playing), (5.0, false));
        head.pass(1.0);
        assert_eq!(head.at, 5.0);

        // A step back from between two steps is the one behind, a step on
        // the one ahead, and neither goes past an end.
        head.act(Act::Seek(5.0));
        assert!(near(head.at, 1.5));
        head.act(Act::Step { on: false });
        assert_eq!(head.at, 1.0);
        head.act(Act::Step { on: false });
        head.act(Act::Step { on: false });
        assert_eq!(head.at, 0.0);
        head.act(Act::Seek(5.0));
        head.act(Act::Step { on: true });
        assert_eq!(head.at, 2.0);
        // A step that goes nowhere is still a step.
        for want in [3.0, 4.0, 5.0, 5.0] {
            head.act(Act::Step { on: true });
            assert_eq!(head.at, want);
        }
        head.act(Act::Jump { end: false });
        assert_eq!(head.at, 0.0);
        head.act(Act::Jump { end: true });
        assert!(head.ended());
        // A step stops what is playing.
        head.act(Act::Toggle);
        head.act(Act::Step { on: true });
        assert_eq!((head.at, head.playing), (1.0, false));
    }

    #[test]
    fn a_playhead_stays_on_a_path_that_is_what_it_was_and_no_other() {
        let run = run();
        let mut head = Playhead::at_end(run.clone());
        head.act(Act::Seek(5.0));
        head.act(Act::Toggle);

        // The same run, and another made of the same path.
        let same = head.again(&run);
        assert!((same.at, same.playing) == (1.5, true) && Arc::ptr_eq(&same.of, &run));
        let equal = played(run.path.steps.clone());
        let kept = head.again(&equal);
        assert!((kept.at, kept.playing) == (1.5, true) && Arc::ptr_eq(&kept.of, &equal));

        // A path that changed is looked at from its end, as when a run is
        // first chosen.
        let mut steps = run.path.steps.clone();
        steps.pop();
        let other = played(steps);
        let reset = head.again(&other);
        assert_eq!((reset.at, reset.playing), (4.0, false));
        assert!(Arc::ptr_eq(&reset.of, &other));
    }

    #[test]
    fn the_stock_shown_is_the_last_rung_at_or_before_the_playhead() {
        let rungs = [4.0, 9.5, 20.0];
        for (at, want) in [
            (0.0, None),
            (3.99, None),
            (4.0, Some(0)),
            (9.4, Some(0)),
            (9.5, Some(1)),
            (19.9, Some(1)),
            (20.0, Some(2)),
            (500.0, Some(2)),
        ] {
            assert_eq!(rung(rungs, at), want, "{at}");
        }
        assert_eq!(rung([], 3.0), None);
    }

    #[test]
    fn rungs_are_spread_through_a_runs_time_between_its_ends() {
        // A hundred steps, the second half ten times as slow as the first.
        let steps = (0..=100).map(|n| {
            let feed = if n <= 50 { 6000.0 } else { 600.0 };
            step([n as f64, 0.0, 0.0], V3::Z, (n > 0).then_some(feed))
        });
        let run = played(steps.collect());
        let rungs = run.rungs(10);
        assert_eq!(rungs.len(), 10);
        assert!(rungs.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(rungs.iter().all(|at| *at > 0.0 && *at < 100.0));
        // The slow half holds most of the time, and so most of the rungs.
        assert_eq!(rungs.iter().filter(|at| **at > 50.0).count(), 9);
        // They are as far apart in time as each other.
        let times: Vec<f64> = rungs.iter().map(|at| run.seconds(*at)).collect();
        for pair in times.windows(2) {
            assert!(near(pair[1] - pair[0], run.whole() / 11.0));
        }

        // A long move has rungs part of the way through it, and a run
        // that takes no time has none.
        let one = played(vec![
            step([0.0; 3], V3::Z, None),
            step([10.0, 0.0, 0.0], V3::Z, Some(100.0)),
        ]);
        assert_eq!(one.rungs(3), [0.25, 0.5, 0.75]);
        let still = played(vec![step([0.0; 3], V3::Z, None); 3]);
        assert_eq!(still.rungs(3), [] as [f64; 0]);
    }

    #[test]
    fn nothing_said_of_the_tool_along_a_run_is_longer_than_the_room_it_is_given() {
        let lean = V3::new(0.0, -0.6, 0.8);
        let turning = played(vec![
            step([0.0, 0.0, 10.0], V3::Z, None),
            step([-120.5, 4.0, -0.004], lean, Some(300.0)),
            step([9.999, -4.0, 0.0], V3::X, Some(300.0)),
        ]);
        for run in [run(), turning] {
            let [tip, axis] = run.room();
            let mut longest = [0, 0];
            for hundredth in 0..=(run.end() * 100.0) as usize {
                let pose = run.pose(hundredth as f64 / 100.0).expect("a pose");
                let (said_tip, said_axis) = pose_readout(pose);
                assert!(said_tip.len() <= tip, "{said_tip}");
                assert!(said_axis.len() <= axis, "{said_axis}");
                longest = [
                    longest[0].max(said_tip.len()),
                    longest[1].max(said_axis.len()),
                ];
            }
            // An axis that turns is given a vector's room whatever it
            // passes, and one that does not, its own.
            assert!(longest[1] == axis || axis == 26);
        }
        // No more room than the longest takes, where one place has the
        // longest of each number.
        assert_eq!(run().room()[0], "tip (60.00, 60.00, 50.00)".len());
        // A run whose tool stands one way all along says its axis in as
        // many letters everywhere.
        assert_eq!(run().room()[1], "axis +Z".len());
        assert_eq!(played(Vec::new()).room(), [0, 0]);
    }

    #[test]
    fn pose_readout_shows_tip_and_cardinal_or_tilted_axis() {
        let upright = Pose {
            tip: P3::new(12.5, -0.0001, -5.0),
            axis: V3::Z,
        };
        assert_eq!(
            pose_readout(upright),
            (
                "tip (12.50, 0.00, -5.00)".to_string(),
                "axis +Z".to_string()
            )
        );
        let tilted = Pose {
            tip: P3::new(0.0, 3.0, -1.732),
            axis: V3::new(0.0, -0.5, 0.8660254),
        };
        assert_eq!(
            pose_readout(tilted),
            (
                "tip (0.00, 3.00, -1.73)".to_string(),
                "axis (0.00, -0.50, 0.87)".to_string()
            )
        );
    }
}
