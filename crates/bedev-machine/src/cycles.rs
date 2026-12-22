//! A wait, and the machine's own cycles that go down a hole.
//!
//! A cycle is one line that stands for the steps of a path at one hole:
//! across to the hole's axis where the tool is not on it, fed down it to
//! the bottom, and out again to where it came down from. The machine's
//! file states each line it has, with blanks where a hole's numbers go,
//! and the line that ends a cycle. Which steps a kind of cycle stands for
//! is this module's; every word of it is the file's.
//!
//! A cycle is fitted where a program is written, as an arc is, and read
//! back into the moves it stands for, so the poses a program reads back
//! to are the path's whether or not it holds a cycle.

use bedev_path::Motion;

use crate::program::{number, Move, Run};
use crate::words::with_places;
use crate::{Machine, MachineError};

/// The lines of the machine's cycles. Each line a cycle is written with
/// holds `{hole}`, where the slides across the spindle are written as a
/// move writes them, `{bottom}` and `{clear}`, the values of the slide
/// along the spindle at the hole's bottom and where the tool comes down
/// from and goes back to, and `{feed}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Cycles {
    /// Fed to the bottom and out at once, without cutting.
    pub drill: Option<String>,
    /// Fed to the bottom, a wait there, and out without cutting. It
    /// holds `{seconds}` or `{milliseconds}` as well.
    pub dwell: Option<String>,
    /// A tap fed to the bottom and fed out, the spindle turned the other
    /// way by the machine.
    pub tap: Option<String>,
    /// The line that ends a cycle, written before the next line that is
    /// not one.
    pub cancel: String,
}

/// A blank in a line of a cycle or in the line a wait is written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blank {
    Hole,
    Bottom,
    Clear,
    Feed,
    Seconds,
    Milliseconds,
}

impl Blank {
    const ALL: [Blank; 6] = [
        Blank::Hole,
        Blank::Bottom,
        Blank::Clear,
        Blank::Feed,
        Blank::Seconds,
        Blank::Milliseconds,
    ];

    fn name(self) -> &'static str {
        match self {
            Blank::Hole => "hole",
            Blank::Bottom => "bottom",
            Blank::Clear => "clear",
            Blank::Feed => "feed",
            Blank::Seconds => "seconds",
            Blank::Milliseconds => "milliseconds",
        }
    }

    fn waits(self) -> bool {
        matches!(self, Blank::Seconds | Blank::Milliseconds)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Text(String),
    Blank(Blank),
}

/// A line cut into its text and its blanks. `None` when it holds a brace
/// that is not one of the blanks, a blank twice, two blanks with nothing
/// between, or begins with a blank.
fn pieces(line: &str) -> Option<Vec<Piece>> {
    let mut out: Vec<Piece> = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        let open = rest.find('{').unwrap_or(rest.len());
        if rest[..open].contains('}') {
            return None;
        }
        if open > 0 {
            out.push(Piece::Text(rest[..open].to_string()));
            rest = &rest[open..];
            continue;
        }
        let close = rest.find('}')?;
        let blank = Blank::ALL
            .into_iter()
            .find(|b| b.name() == &rest[1..close])?;
        if !matches!(out.last(), Some(Piece::Text(_))) || out.contains(&Piece::Blank(blank)) {
            return None;
        }
        out.push(Piece::Blank(blank));
        rest = &rest[close + 1..];
    }
    Some(out)
}

/// What a line begins with, before its first blank.
fn opening(line: &str) -> &str {
    &line[..line.find('{').unwrap_or(line.len())]
}

/// A line with each blank filled.
fn fill(line: &str, with: &dyn Fn(Blank) -> String) -> String {
    // The table was checked, so the line cuts into pieces.
    let pieces = pieces(line).unwrap_or_default();
    let filled = pieces.into_iter().map(|piece| match piece {
        Piece::Text(text) => text,
        Piece::Blank(blank) => with(blank),
    });
    filled.collect()
}

/// What each blank of a line holds, if the line is that line filled.
fn held<'a>(due: &str, line: &'a str) -> Option<Vec<(Blank, &'a str)>> {
    let pieces = pieces(due)?;
    let mut rest = line;
    let mut found = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let blank = match piece {
            Piece::Text(text) => {
                rest = rest.strip_prefix(text.as_str())?;
                continue;
            }
            Piece::Blank(blank) => *blank,
        };
        // A blank runs to the text that follows it, or to the line's end.
        let end = match pieces.get(i + 1) {
            Some(Piece::Text(next)) => rest.find(next.as_str())?,
            _ => rest.len(),
        };
        found.push((blank, &rest[..end]));
        rest = &rest[end..];
    }
    rest.is_empty().then_some(found)
}

/// How long a wait a blank holds is, in seconds.
fn waited(blank: Blank, text: &str) -> Option<f64> {
    let said = number(text)?;
    match blank {
        Blank::Seconds => Some(said),
        Blank::Milliseconds => Some(said / 1000.0),
        _ => None,
    }
}

/// The kinds of cycle, by the steps each stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Drill,
    Dwell,
    Tap,
}

/// What a line says that is a wait or of a cycle.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Said {
    /// The tool waits where it is, so many seconds.
    Wait(f64),
    /// The cycle is ended.
    Cancel,
    /// One hole.
    Hole(Hole),
}

/// One hole as a line of a cycle says it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Hole {
    pub kind: Kind,
    /// The value of each slide across the spindle, with its joint's
    /// place.
    pub across: Vec<(usize, f64)>,
    pub bottom: f64,
    pub clear: f64,
    pub feed: f64,
    /// The seconds the tool waits at the bottom.
    pub wait: Option<f64>,
}

/// One hole's steps fitted to a cycle: the line written for them and how
/// many steps it stands for.
pub(crate) struct Fit {
    pub text: String,
    pub steps: usize,
}

impl Machine {
    /// The one slide that moves the tip along the spindle, where there
    /// is one and no other joint does.
    fn plunges(&self) -> Option<usize> {
        let along = self.along_spindle();
        let mut found = (0..along.len()).filter(|j| along[*j]);
        let first = found.next().filter(|j| !self.joints[*j].turns())?;
        found.next().is_none().then_some(first)
    }

    /// The slides a hole is gone across to with: every slide but the one
    /// along the spindle.
    fn across(&self) -> Vec<usize> {
        let plunges = self.plunges();
        let slides = (0..self.joints.len()).filter(|j| !self.joints[*j].turns());
        slides.filter(|j| Some(*j) != plunges).collect()
    }

    /// Whether the lines a wait and the cycles are written with can be
    /// written and read back.
    pub(crate) fn check_cycles(&self) -> Result<(), MachineError> {
        let words = &self.words;
        let mut openings: Vec<&str> = Vec::new();
        if let Some(line) = &words.dwell {
            let blanks: Vec<Blank> = match pieces(line) {
                Some(pieces) => pieces.iter().filter_map(blank_of).collect(),
                None => return Err(MachineError::Dwell),
            };
            if !matches!(blanks[..], [blank] if blank.waits()) || words.moves(line) {
                return Err(MachineError::Dwell);
            }
            openings.push(opening(line));
        }
        let Some(cycles) = &words.cycles else {
            return Ok(());
        };
        if self.plunges().is_none() || self.across().is_empty() {
            return Err(MachineError::CycleSlide);
        }
        let lines = [
            (&cycles.drill, false),
            (&cycles.dwell, true),
            (&cycles.tap, false),
        ];
        for (line, waits) in lines {
            let Some(line) = line else {
                continue;
            };
            let wrong = || MachineError::Cycle(line.clone());
            let pieces = pieces(line).ok_or_else(wrong)?;
            let blanks: Vec<Blank> = pieces.iter().filter_map(blank_of).collect();
            let needed = [Blank::Hole, Blank::Bottom, Blank::Clear, Blank::Feed];
            let has = needed.iter().all(|blank| blanks.contains(blank));
            let waited = blanks.iter().filter(|blank| blank.waits()).count();
            if !has || waited != usize::from(waits) || words.moves(line) {
                return Err(wrong());
            }
            openings.push(opening(line));
        }
        let cancel = &cycles.cancel;
        let plain = !cancel.is_empty() && !cancel.contains(['{', '}']);
        let comment = words.comment.as_ref().is_some_and(|c| c.is(cancel));
        if !plain || comment || words.moves(cancel) {
            return Err(MachineError::Cycle(cancel.clone()));
        }
        openings.push(cancel);
        // A line is read as the first of these it begins as, so none may
        // begin as another does.
        for (i, a) in openings.iter().enumerate() {
            for (j, b) in openings.iter().enumerate() {
                if i != j && b.starts_with(a) {
                    return Err(MachineError::Cycle(a.to_string()));
                }
            }
        }
        Ok(())
    }

    /// The line a wait of so many seconds is written with, on a machine
    /// that states one.
    pub(crate) fn wait_line(&self, seconds: f64) -> Option<String> {
        let line = self.words.dwell.as_ref()?;
        Some(fill(line, &|blank| self.wait_number(blank, seconds)))
    }

    /// A wait as a blank holds it.
    fn wait_number(&self, blank: Blank, seconds: f64) -> String {
        match blank {
            Blank::Milliseconds => with_places(0, seconds * 1000.0),
            _ => self.words.number(seconds),
        }
    }

    /// Half of the least step a written wait can show, in seconds, in
    /// the line `line`.
    fn half_wait_step(&self, line: &str) -> f64 {
        if line.contains("{milliseconds}") {
            0.0005
        } else {
            self.words.half_step()
        }
    }

    /// How far a wait read back may be from the one it was written for,
    /// in seconds: half the least step of the coarsest line that writes
    /// one.
    pub(crate) fn wait_within(&self) -> f64 {
        let cycle = self.words.cycles.as_ref().and_then(|c| c.dwell.as_ref());
        let lines = self.words.dwell.iter().chain(cycle);
        lines.fold(0.0, |most: f64, line| most.max(self.half_wait_step(line)))
    }

    /// What a line says, if it is a wait, a line of a cycle or the line
    /// that ends one.
    pub(crate) fn said(&self, line: &str) -> Option<Said> {
        let words = &self.words;
        if let Some(due) = &words.dwell {
            if let Some(found) = held(due, line) {
                let (blank, text) = *found.first()?;
                return waited(blank, text).map(Said::Wait);
            }
        }
        let cycles = words.cycles.as_ref()?;
        if *line == cycles.cancel {
            return Some(Said::Cancel);
        }
        let kinds = [
            (&cycles.drill, Kind::Drill),
            (&cycles.dwell, Kind::Dwell),
            (&cycles.tap, Kind::Tap),
        ];
        kinds.into_iter().find_map(|(due, kind)| {
            let found = held(due.as_ref()?, line)?;
            let of = |blank: Blank| found.iter().find(|(b, _)| *b == blank).map(|(_, t)| *t);
            // The slides across, each once, in the joints' order.
            let slides = self.across();
            let tokens: Vec<&str> = of(Blank::Hole)?.split(' ').collect();
            if tokens.len() != slides.len() {
                return None;
            }
            let across: Option<Vec<(usize, f64)>> = slides
                .iter()
                .zip(tokens)
                .map(|(&j, token)| {
                    let value = token.strip_prefix(self.joints[j].word())?;
                    number(value).map(|v| (j, v))
                })
                .collect();
            let wait = found
                .iter()
                .find(|(blank, _)| blank.waits())
                .map(|(blank, text)| waited(*blank, text));
            Some(Said::Hole(Hole {
                kind,
                across: across?,
                bottom: number(of(Blank::Bottom)?)?,
                clear: number(of(Blank::Clear)?)?,
                feed: number(of(Blank::Feed)?)?,
                wait: match wait {
                    Some(wait) => Some(wait?),
                    None => None,
                },
            }))
        })
    }

    /// The moves one line of a cycle stands for, from where the tool is.
    /// `None` where the tool is not where the hole's cycle comes down
    /// from: a cycle begins and ends there.
    pub(crate) fn hole_moves(&self, hole: &Hole, at: &[f64]) -> Option<Vec<Move>> {
        let plunges = self.plunges()?;
        if at[plunges] != hole.clear {
            return None;
        }
        let to = |values: Vec<f64>, feed: Option<f64>, dwell: Option<f64>| Move {
            values,
            feed,
            arc: None,
            held: Vec::new(),
            inverse: false,
            dwell,
            shift: None,
        };
        let mut top = at.to_vec();
        for &(j, value) in &hole.across {
            top[j] = value;
        }
        let mut moves = Vec::new();
        if top != at {
            moves.push(to(top.clone(), None, None));
        }
        let mut bottom = top.clone();
        bottom[plunges] = hole.bottom;
        moves.push(to(bottom, Some(hole.feed), hole.wait));
        let out = match hole.kind {
            Kind::Drill | Kind::Dwell => None,
            Kind::Tap => Some(hole.feed),
        };
        moves.push(to(top, out, None));
        Some(moves)
    }

    /// The steps of a path from `step` on that are one hole of a cycle
    /// the machine states, with the line that says them. `values` and
    /// `on_way` are the joints' values at each step and on the way to
    /// it.
    ///
    /// A hole is a move across to its axis, where the tool is not on it
    /// already, a cut down the spindle and a move back to where the cut
    /// began. The move back is a cut at the same feed for a tap and no
    /// cut for the others, and what is not such steps is no hole: a
    /// drill that comes part of the way out and goes in again is written
    /// move by move.
    pub(crate) fn hole_at(
        &self,
        run: &Run,
        values: &[Vec<f64>],
        on_way: &[Vec<Vec<f64>>],
        step: usize,
    ) -> Option<Fit> {
        let words = &self.words;
        let cycles = words.cycles.as_ref()?;
        let plunges = self.plunges()?;
        let slides = self.across();
        let steps = &run.path.steps;
        let before = values.get(step.checked_sub(1)?)?;
        let same = |a: &[f64], b: &[f64], which: &dyn Fn(usize) -> bool| {
            let mut joints = (0..a.len()).filter(|j| which(*j));
            joints.all(|j| words.number(a[j]) == words.number(b[j]))
        };
        let across = |j: usize| slides.contains(&j);
        let straight = |s: usize| on_way.get(s).is_some_and(|way| way.is_empty());
        let waits = |s: usize| run.dwells.iter().find(|d| d.step == s).map(|d| d.seconds);
        let mut down = step;
        let mut top = before;
        if matches!(steps.get(down)?.motion, Motion::Reposition) {
            let to = &values[down];
            let only_across = same(before, to, &|j| !across(j)) && !same(before, to, &across);
            if !(only_across && straight(down) && waits(down).is_none()) {
                return None;
            }
            top = to;
            down += 1;
        }
        let Motion::Cut { feed, .. } = steps.get(down)?.motion else {
            return None;
        };
        let bottom = &values[down];
        let plunge = same(top, bottom, &|j| j != plunges) && !same(top, bottom, &|j| j == plunges);
        // Into the material is against the tool's axis.
        let went = steps[down].pose.tip - steps[down - 1].pose.tip;
        if !(plunge && straight(down)) || went.dot(steps[down].pose.axis) >= 0.0 {
            return None;
        }
        let out = down + 1;
        let back = steps.get(out)?;
        if !(same(top, &values[out], &|_| true) && straight(out) && waits(out).is_none()) {
            return None;
        }
        // A drill that goes back into the hole it came out of is pecking.
        if let Some(next) = values.get(out + 1) {
            let again = matches!(steps[out + 1].motion, Motion::Reposition);
            if again && same(top, next, &across) {
                return None;
            }
        }
        let fed = words.feed_number(feed);
        let wait = waits(down);
        let line = match (back.motion, run.pitch, wait) {
            (Motion::Cut { feed: out, .. }, Some(_), None) if words.feed_number(out) == fed => {
                cycles.tap.as_ref()?
            }
            (Motion::Reposition, None, None) => cycles.drill.as_ref()?,
            (Motion::Reposition, None, Some(_)) => cycles.dwell.as_ref()?,
            _ => return None,
        };
        let hole: Vec<String> = slides
            .iter()
            .map(|&j| format!("{}{}", self.joints[j].word(), words.number(bottom[j])))
            .collect();
        let text = fill(line, &|blank| match blank {
            Blank::Hole => hole.join(" "),
            Blank::Bottom => words.number(bottom[plunges]),
            Blank::Clear => words.number(top[plunges]),
            Blank::Feed => fed.clone(),
            Blank::Seconds | Blank::Milliseconds => self.wait_number(blank, wait.unwrap_or(0.0)),
        });
        Some(Fit {
            text,
            steps: out + 1 - step,
        })
    }
}

fn blank_of(piece: &Piece) -> Option<Blank> {
    match piece {
        Piece::Blank(blank) => Some(*blank),
        Piece::Text(_) => None,
    }
}
