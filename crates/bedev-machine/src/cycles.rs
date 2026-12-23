//! A wait, and the machine's own cycles that go down a hole.
//!
//! A cycle is one line that stands for the steps of a path at one hole:
//! across to the hole's axis where the tool is not on it, fed down it to
//! the bottom, and out again to where it came down from. The machine's
//! file states each line it has, with blanks where a hole's numbers go,
//! and the line that ends a cycle. Which steps a kind of cycle stands for
//! is this module's; every word of it is the file's.
//!
//! How a control is told where a hole is, is the file's as well. A line
//! that holds `{hole}` says it itself. One that does not is made where
//! the tool stands: it is written after the move that takes the tool
//! there, or, on a machine that states a line that calls a cycle for
//! every move after it, once before the moves to the holes it is made at.
//!
//! A cycle is fitted where a program is written, as an arc is, and read
//! back into the moves it stands for, so the poses a program reads back
//! to are the path's whether or not it holds a cycle.

use bedev_path::Motion;

use crate::program::{number, turns_between, Move, Run};
use crate::words::with_places;
use crate::{Machine, MachineError};

/// The lines of the machine's cycles. Each line a cycle is written with
/// holds `{bottom}` and `{clear}`, the values of the slide along the
/// spindle at the hole's bottom and where the tool comes down from and
/// goes back to. It may hold `{hole}`, where the slides across the
/// spindle are written as a move writes them, and `{feed}`.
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
    /// A drill fed down in bites, out to where it came down from after
    /// each and back down without cutting to a little above where it
    /// left off. It holds `{first}`, `{peck}` and `{back}` as well, and
    /// may hold `{top}` and `{lift}`.
    pub peck: Option<String>,
    /// The line that ends a cycle, written before the next line that is
    /// not one. `None` on a machine none of whose cycles goes on after
    /// its own line: one whose lines hold no `{hole}` and that states no
    /// line that calls a cycle for every move after it.
    pub cancel: Option<String>,
    /// The line that says the feed a cycle is made at, with `{feed}`,
    /// written before the line of a cycle that does not hold its feed
    /// itself. `None` on a machine each of whose cycles holds it.
    pub feed: Option<String>,
    /// The line that has the control make a cycle after every move that
    /// follows, until the line that ends one, with `{cycle}` where the
    /// cycle's own line stands. `None` on a machine whose cycles are
    /// each made once.
    pub modal: Option<String>,
}

impl Cycles {
    /// The line of each kind of cycle, where the machine states it.
    fn lines(&self) -> [(Option<&String>, Kind); 4] {
        [
            (self.drill.as_ref(), Kind::Drill),
            (self.dwell.as_ref(), Kind::Dwell),
            (self.tap.as_ref(), Kind::Tap),
            (self.peck.as_ref(), Kind::Peck),
        ]
    }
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
    First,
    Peck,
    Back,
    Top,
    Lift,
    Pitch,
    Speed,
    Cycle,
}

impl Blank {
    const ALL: [Blank; 14] = [
        Blank::Hole,
        Blank::Bottom,
        Blank::Clear,
        Blank::Feed,
        Blank::Seconds,
        Blank::Milliseconds,
        Blank::First,
        Blank::Peck,
        Blank::Back,
        Blank::Top,
        Blank::Lift,
        Blank::Pitch,
        Blank::Speed,
        Blank::Cycle,
    ];

    fn name(self) -> &'static str {
        match self {
            Blank::Hole => "hole",
            Blank::Bottom => "bottom",
            Blank::Clear => "clear",
            Blank::Feed => "feed",
            Blank::Seconds => "seconds",
            Blank::Milliseconds => "milliseconds",
            Blank::First => "first",
            Blank::Peck => "peck",
            Blank::Back => "back",
            Blank::Top => "top",
            Blank::Lift => "lift",
            Blank::Pitch => "pitch",
            Blank::Speed => "speed",
            Blank::Cycle => "cycle",
        }
    }

    fn waits(self) -> bool {
        matches!(self, Blank::Seconds | Blank::Milliseconds)
    }

    /// Whether the line of a kind of cycle may hold the blank.
    fn of(self, kind: Kind) -> bool {
        match self {
            Blank::Hole | Blank::Bottom | Blank::Clear | Blank::Feed => true,
            Blank::Seconds | Blank::Milliseconds => kind == Kind::Dwell,
            Blank::First | Blank::Peck | Blank::Back | Blank::Top | Blank::Lift => {
                kind == Kind::Peck
            }
            Blank::Pitch | Blank::Speed => kind == Kind::Tap,
            Blank::Cycle => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Text(String),
    Blank(Blank),
}

/// A line cut into its text and its blanks. `None` when it holds a brace
/// that is not one of the blanks, two blanks with nothing between, or
/// begins with a blank.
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
        if !matches!(out.last(), Some(Piece::Text(_))) {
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

/// What each blank of a line holds, if the line is that line filled. A
/// blank the line holds more than once is filled the same each time.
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
        let text = &rest[..end];
        if found.iter().any(|(b, t)| *b == blank && *t != text) {
            return None;
        }
        found.push((blank, text));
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
    Peck,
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
    /// The feed the cycles after it are made at.
    Feed(f64),
    /// A cycle is made after every move that follows, until the line
    /// that ends one: a hole wherever such a move takes the tool.
    Modal(Hole),
}

/// One hole as a line of a cycle says it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Hole {
    pub kind: Kind,
    /// The value of each slide across the spindle, with its joint's
    /// place. `None` where the line says none: the hole is where the
    /// tool stands.
    pub across: Option<Vec<(usize, f64)>>,
    pub bottom: f64,
    pub clear: f64,
    /// The feed, where the line holds it.
    pub feed: Option<f64>,
    /// How far a tap goes for each turn of the spindle, where the line
    /// holds that and not a feed.
    pub pitch: Option<f64>,
    /// The spindle's speed, where the line holds it.
    pub speed: Option<f64>,
    /// The seconds the tool waits at the bottom.
    pub wait: Option<f64>,
    /// The bites of a hole drilled in pecks.
    pub pecks: Option<Pecks>,
}

/// How a hole drilled in pecks is taken, as its line says it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pecks {
    /// The value of the slide along the spindle where the first bite
    /// ends.
    pub first: f64,
    /// The most a bite after the first takes.
    pub peck: f64,
    /// How far above where it left off the drill comes back down to
    /// without cutting.
    pub back: f64,
    /// The value of that slide at the plane a control that counts a
    /// hole's bites from a plane is told: where the stock's top is, and
    /// no more than a peck above where the first bite ends, so that the
    /// first bite is no deeper than the rest may be.
    pub top: f64,
}

/// One hole's steps fitted to a cycle: the line written for them and how
/// many steps it stands for.
pub(crate) struct Fit {
    pub text: String,
    pub steps: usize,
    /// How many of the steps, the first of them, are written as a move
    /// of their own before the cycle's line or to have it made: the
    /// move that takes the tool to the hole, where the cycle's line does
    /// not say where the hole is.
    pub lead: usize,
    /// The feed as it is written, where the cycle's line does not hold
    /// it and the line that says a cycle's feed must.
    pub feed: Option<String>,
    /// Whether the cycle goes on after its line, until it is ended.
    pub ends: bool,
    /// The line that has the cycle made after every move that follows,
    /// on a machine that calls its cycles so.
    pub call: Option<String>,
}

/// The most bites one line of a cycle is read as.
const MOST_BITES: f64 = 10_000.0;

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
        let comment = |line: &str| words.comment.as_ref().is_some_and(|c| c.is(line));
        // A line of its own that holds one blank and is no move.
        let alone = |line: &String, blank: Blank| {
            let blanks: Option<Vec<Blank>> =
                pieces(line).map(|pieces| pieces.iter().filter_map(blank_of).collect());
            let sound = blanks.is_some_and(|blanks| blanks == [blank]);
            if sound && !words.moves(line) && !comment(line) {
                Ok(())
            } else {
                Err(MachineError::Cycle(line.clone()))
            }
        };
        if let Some(line) = &cycles.feed {
            alone(line, Blank::Feed)?;
            openings.push(opening(line));
        }
        if let Some(line) = &cycles.modal {
            alone(line, Blank::Cycle)?;
        }
        // Whether some cycle goes on after its line and must be ended.
        let mut ended = cycles.modal.is_some();
        let mut first = None;
        for (line, kind) in cycles.lines() {
            let Some(line) = line else {
                continue;
            };
            first.get_or_insert(line);
            let wrong = || MachineError::Cycle(line.clone());
            let pieces = pieces(line).ok_or_else(wrong)?;
            let blanks: Vec<Blank> = pieces.iter().filter_map(blank_of).collect();
            let has = |blank: Blank| blanks.contains(&blank);
            let pecked = [Blank::First, Blank::Peck, Blank::Back];
            let needed = [Blank::Bottom, Blank::Clear].into_iter().all(has)
                && (kind != Kind::Peck || pecked.into_iter().all(has));
            let fed = has(Blank::Feed) || has(Blank::Pitch) || cycles.feed.is_some();
            let waited = [Blank::Seconds, Blank::Milliseconds]
                .into_iter()
                .filter(|blank| has(*blank))
                .count();
            let placed = !(has(Blank::Hole) && cycles.modal.is_some());
            let sound = blanks.iter().all(|blank| blank.of(kind))
                && needed
                && fed
                && placed
                && waited == usize::from(kind == Kind::Dwell);
            if !sound || words.moves(line) {
                return Err(wrong());
            }
            ended |= has(Blank::Hole);
            openings.push(opening(line));
        }
        match &cycles.cancel {
            Some(cancel) => {
                let plain = !cancel.is_empty() && !cancel.contains(['{', '}']);
                if !plain || comment(cancel) || words.moves(cancel) {
                    return Err(MachineError::Cycle(cancel.clone()));
                }
                openings.push(cancel);
            }
            None if ended => {
                let lacks = cycles.modal.as_ref().or(first);
                return Err(MachineError::Cycle(lacks.cloned().unwrap_or_default()));
            }
            None => {}
        }
        // A line is read as the first of these it begins as, so none may
        // begin as another does.
        for (i, a) in openings.iter().enumerate() {
            for (j, b) in openings.iter().enumerate() {
                if i != j && b.starts_with(a) {
                    return Err(MachineError::Cycle(a.to_string()));
                }
            }
        }
        // The line that calls a cycle for every move after it holds a
        // cycle's own line, so it is told from that line by what it
        // begins with, and from the line that ends a cycle by being
        // more than it.
        if let Some(modal) = &cycles.modal {
            let begins = opening(modal);
            let cancel = cycles.cancel.as_deref();
            let others = openings.iter().filter(|other| Some(**other) != cancel);
            let alike = |other: &&&str| other.starts_with(begins) || begins.starts_with(**other);
            if begins.is_empty() || others.clone().any(|other| alike(&other)) {
                return Err(MachineError::Cycle(modal.clone()));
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

    /// The line that says the feed the cycles after it are made at, the
    /// feed as it is written, on a machine that states one.
    pub(crate) fn cycle_feed_line(&self, feed: &str) -> Option<String> {
        let line = self.words.cycles.as_ref()?.feed.as_ref()?;
        Some(fill(line, &|_| feed.to_string()))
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

    /// How far the feed of a path's cuts read back may be from the
    /// path's besides what a written feed shows: nothing, but for a tap
    /// on a machine whose cycle that taps holds the tap's pitch and not
    /// a feed. Its feed is read as the pitch for each turn of the
    /// spindle, and each of the two is as near as its own number shows.
    pub(crate) fn tapped_feed_within(&self, run: &Run) -> f64 {
        let words = &self.words;
        let tap = words.cycles.as_ref().and_then(|c| c.tap.as_ref());
        let pitched = tap.is_some_and(|line| !line.contains("{feed}"));
        match run.pitch.filter(|_| pitched) {
            Some(pitch) => {
                let (length, turns) = (words.half_step(), words.half_speed_step());
                length * (run.speed + turns) + turns * pitch
            }
            None => 0.0,
        }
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
        if cycles.cancel.as_deref() == Some(line) {
            return Some(Said::Cancel);
        }
        if let Some(found) = cycles.feed.as_ref().and_then(|due| held(due, line)) {
            return number(found.first()?.1).map(Said::Feed);
        }
        if let Some(found) = cycles.modal.as_ref().and_then(|due| held(due, line)) {
            let hole = self.hole_said(cycles, found.first()?.1)?;
            return hole.across.is_none().then_some(Said::Modal(hole));
        }
        self.hole_said(cycles, line).map(Said::Hole)
    }

    /// The hole a line of a cycle says, if it is one.
    fn hole_said(&self, cycles: &Cycles, line: &str) -> Option<Hole> {
        cycles.lines().into_iter().find_map(|(due, kind)| {
            let found = held(due?, line)?;
            let of = |blank: Blank| found.iter().find(|(b, _)| *b == blank).map(|(_, t)| *t);
            // A number a blank holds, where the line has the blank.
            let value = |blank: Blank| match of(blank) {
                Some(text) => number(text).map(Some),
                None => Some(None),
            };
            // The slides across, each once, in the joints' order.
            let across = match of(Blank::Hole) {
                None => None,
                Some(text) => {
                    let slides = self.across();
                    let tokens: Vec<&str> = text.split(' ').collect();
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
                    Some(across?)
                }
            };
            let wait = found
                .iter()
                .find(|(blank, _)| blank.waits())
                .map(|(blank, text)| waited(*blank, text));
            let (bottom, clear) = (value(Blank::Bottom)??, value(Blank::Clear)??);
            let pecks = match kind {
                Kind::Peck => {
                    let (first, peck) = (value(Blank::First)??, value(Blank::Peck)??);
                    let out = (clear - bottom).signum();
                    let pecks = Pecks {
                        first,
                        peck,
                        back: value(Blank::Back)??,
                        top: value(Blank::Top)?.unwrap_or(first + out * peck),
                    };
                    // The plane is over the first bite's end by no more
                    // than a peck, and the tool comes down from as far
                    // above it as the line says.
                    let over = (pecks.top - first) * out;
                    let lift = pecks.lift(clear, bottom);
                    let said = value(Blank::Lift)?.unwrap_or(lift);
                    let agrees = over > 0.0
                        && over <= peck + 1e-9
                        && lift >= 0.0
                        && (said - lift).abs() <= 1e-9;
                    agrees.then_some(pecks)
                }
                _ => None,
            };
            if kind == Kind::Peck && pecks.is_none() {
                return None;
            }
            Some(Hole {
                kind,
                across,
                bottom,
                clear,
                feed: value(Blank::Feed)?,
                pitch: value(Blank::Pitch)?,
                speed: value(Blank::Speed)?,
                wait: match wait {
                    Some(wait) => Some(wait?),
                    None => None,
                },
                pecks,
            })
        })
    }

    /// Where each bite of a hole drilled in pecks ends, the first to
    /// the last, as values of the slide along the spindle. What is left
    /// under the first bite is taken in bites evenly deep, as few as
    /// leaves none deeper than the peck, to within what its number
    /// shows. `None` where the first bite ends no deeper than the tool
    /// comes down from or no higher than the bottom, or the peck or the
    /// way back is not more than nothing.
    fn bites(&self, clear: f64, bottom: f64, pecks: &Pecks) -> Option<Vec<f64>> {
        let out = (clear - bottom).signum();
        let rest = (pecks.first - bottom) * out;
        let begun = (clear - pecks.first) * out;
        if !(rest > 0.0 && begun > 0.0 && pecks.peck > 0.0 && pecks.back > 0.0) {
            return None;
        }
        let most = pecks.peck + self.words.half_step();
        let count = (rest / most - 1e-9).ceil().max(1.0);
        if count.is_nan() || count > MOST_BITES {
            return None;
        }
        let count = count as usize;
        let after = (1..=count).map(|k| {
            if k == count {
                bottom
            } else {
                pecks.first - out * rest * k as f64 / count as f64
            }
        });
        Some(std::iter::once(pecks.first).chain(after).collect())
    }

    /// The moves one line of a cycle stands for, from where the tool is,
    /// each cut at `feed`. `None` where the tool is not where the hole's
    /// cycle comes down from: a cycle begins and ends there.
    pub(crate) fn hole_moves(&self, hole: &Hole, at: &[f64], feed: f64) -> Option<Vec<Move>> {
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
        for &(j, value) in hole.across.iter().flatten() {
            top[j] = value;
        }
        let mut moves = Vec::new();
        if top != at {
            moves.push(to(top.clone(), None, None));
        }
        let down = |value: f64| {
            let mut at = top.clone();
            at[plunges] = value;
            at
        };
        let Some(pecks) = &hole.pecks else {
            moves.push(to(down(hole.bottom), Some(feed), hole.wait));
            let out = match hole.kind {
                Kind::Drill | Kind::Dwell | Kind::Peck => None,
                Kind::Tap => Some(feed),
            };
            moves.push(to(top, out, None));
            return Some(moves);
        };
        let ends = self.bites(hole.clear, hole.bottom, pecks)?;
        let out = (hole.clear - hole.bottom).signum();
        for (bite, end) in ends.iter().enumerate() {
            if let Some(before) = bite.checked_sub(1) {
                let from = ends[before] + out * pecks.back;
                if (hole.clear - from) * out <= 0.0 {
                    return None;
                }
                moves.push(to(down(from), None, None));
            }
            moves.push(to(down(*end), Some(feed), None));
            moves.push(to(top.clone(), None, None));
        }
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
    /// cut for the others. A drill that comes out and goes in again is a
    /// hole of the cycle that pecks where its bites are that cycle's,
    /// and what is no cycle's steps is no hole: it is written move by
    /// move.
    ///
    /// On a machine that calls a cycle for every move after it, a hole
    /// begins with the move that does not cut and brings the tool to
    /// where it comes down from, whatever that move is.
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
        let same = |a: &[f64], b: &[f64], which: &dyn Fn(usize) -> bool| {
            let mut joints = (0..a.len()).filter(|j| which(*j));
            joints.all(|j| words.number(a[j]) == words.number(b[j]))
        };
        let across = |j: usize| slides.contains(&j);
        let straight = |s: usize| on_way.get(s).is_some_and(|way| way.is_empty());
        let waits = |s: usize| run.dwells.iter().find(|d| d.step == s).map(|d| d.seconds);
        let moved = matches!(steps.get(step)?.motion, Motion::Reposition);
        let before = step.checked_sub(1).and_then(|before| values.get(before));
        let (top, down) = if cycles.modal.is_some() {
            let turns = before.is_some_and(|before| turns_between(self, before, &values[step]));
            if !moved || turns || !straight(step) || waits(step).is_some() {
                return None;
            }
            (&values[step], step + 1)
        } else if moved {
            let (before, to) = (before?, &values[step]);
            let only_across = same(before, to, &|j| !across(j)) && !same(before, to, &across);
            if !(only_across && straight(step) && waits(step).is_none()) {
                return None;
            }
            (to, step + 1)
        } else {
            (before?, step)
        };
        let Motion::Cut { feed, .. } = steps.get(down)?.motion else {
            return None;
        };
        let bottom = &values[down];
        // Into the material is against the tool's axis.
        let plunge = |from: &[f64], s: usize| {
            let to = &values[s];
            let went = steps[s].pose.tip - steps[s - 1].pose.tip;
            same(from, to, &|j| j != plunges)
                && !same(from, to, &|j| j == plunges)
                && straight(s)
                && went.dot(steps[s].pose.axis) < 0.0
        };
        if down == 0 || !plunge(top, down) {
            return None;
        }
        let out = down + 1;
        let back = steps.get(out)?;
        if !(same(top, &values[out], &|_| true) && straight(out) && waits(out).is_none()) {
            return None;
        }
        let fed = words.feed_number(feed);
        let wait = waits(down);
        // A drill that goes back into the hole it came out of is
        // pecking: each bite a move back down that does not cut, a cut
        // on down at the same feed, and a move out that does not cut.
        let mut ends = vec![down];
        let mut last = out;
        loop {
            let (again, cut, up) = (last + 1, last + 2, last + 3);
            let Some(next) = values.get(again) else {
                break;
            };
            let returns = matches!(steps[again].motion, Motion::Reposition);
            if !(returns && same(top, next, &across)) {
                break;
            }
            let bites = match (steps.get(cut).map(|s| s.motion), steps.get(up)) {
                (Some(Motion::Cut { feed: on, .. }), Some(lifted)) => {
                    lifted.motion == Motion::Reposition
                        && back.motion == Motion::Reposition
                        && words.feed_number(on) == fed
                        && plunge(top, again)
                        && plunge(next, cut)
                        && same(top, &values[up], &|_| true)
                        && straight(up)
                        && [again, cut, up].into_iter().all(|s| waits(s).is_none())
                }
                _ => false,
            };
            if !bites || wait.is_some() || run.pitch.is_some() {
                return None;
            }
            ends.push(cut);
            last = up;
        }
        let pecked = match ends.len() {
            1 => None,
            _ => Some(self.pecked(top, values, &ends)?),
        };
        let line = match (back.motion, run.pitch, wait, &pecked) {
            (Motion::Reposition, None, None, Some(_)) => cycles.peck.as_ref()?,
            (Motion::Cut { feed: out, .. }, Some(_), None, None)
                if words.feed_number(out) == fed =>
            {
                cycles.tap.as_ref()?
            }
            (Motion::Reposition, None, None, None) => cycles.drill.as_ref()?,
            (Motion::Reposition, None, Some(_), None) => cycles.dwell.as_ref()?,
            _ => return None,
        };
        let hole: Vec<String> = slides
            .iter()
            .map(|&j| format!("{}{}", self.joints[j].word(), words.number(bottom[j])))
            .collect();
        let (clear, deepest) = (top[plunges], values[*ends.last()?][plunges]);
        let pecks = pecked.unwrap_or(Pecks {
            first: deepest,
            peck: 0.0,
            back: 0.0,
            top: clear,
        });
        let lift = pecks.lift(words.written(clear), words.written(deepest));
        let text = fill(line, &|blank| match blank {
            Blank::Hole => hole.join(" "),
            Blank::Bottom => words.number(deepest),
            Blank::Clear => words.number(clear),
            Blank::Feed => fed.clone(),
            Blank::Seconds | Blank::Milliseconds => self.wait_number(blank, wait.unwrap_or(0.0)),
            Blank::First => words.number(pecks.first),
            Blank::Peck => words.number(pecks.peck),
            Blank::Back => words.number(pecks.back),
            Blank::Top => words.number(pecks.top),
            Blank::Lift => words.number(lift),
            Blank::Pitch => words.number(run.pitch.unwrap_or(0.0)),
            Blank::Speed => words.speed_number(run.speed),
            Blank::Cycle => String::new(),
        });
        let placed = line.contains("{hole}");
        let own_feed = line.contains("{feed}") || line.contains("{pitch}");
        let call = cycles
            .modal
            .as_ref()
            .map(|modal| fill(modal, &|_| text.clone()));
        Some(Fit {
            steps: last + 1 - step,
            lead: usize::from(down > step && !placed),
            feed: (!own_feed).then_some(fed),
            ends: placed || call.is_some(),
            call,
            text,
        })
    }

    /// The bites of a hole drilled in pecks as a line of the cycle that
    /// pecks says them, if what the line would be read as is the path's
    /// steps: `ends` are the steps the bites end at, the tool coming
    /// down from `top`. The peck written is the bites' depth, never less
    /// than they are, so that a control told it takes no bite more.
    fn pecked(&self, top: &[f64], values: &[Vec<f64>], ends: &[usize]) -> Option<Pecks> {
        let words = &self.words;
        let plunges = self.plunges()?;
        let at = |step: usize| values[step][plunges];
        let written = |step: usize| words.written(at(step));
        let (first, last) = (*ends.first()?, *ends.last()?);
        let (clear, bottom) = (words.written(top[plunges]), written(last));
        let out = (clear - bottom).signum();
        let rest = (written(first) - bottom) * out;
        let step = 2.0 * words.half_step();
        let after = (ends.len() - 1) as f64;
        let peck = words.written((rest / after / step - 1e-6).ceil() * step);
        // The plane the bites are counted from is a bite above the
        // first's end as the path has them, or a peck above it as it is
        // written where that is nearer.
        let bite = (at(first) - at(last)) * out / after;
        let plane = words.written(at(first) + out * bite);
        let most = words.written(written(first) + out * peck);
        let over = if (plane - most) * out > 0.0 {
            most
        } else {
            plane
        };
        let pecks = Pecks {
            first: written(first),
            peck,
            back: words.written((at(first + 2) - at(first)) * out),
            top: over,
        };
        if (over - pecks.first) * out <= 0.0 || pecks.lift(clear, bottom) < 0.0 {
            return None;
        }
        // Read back, the line is these steps, each as near as a written
        // number is to the one it is written for.
        let hole = Hole {
            kind: Kind::Peck,
            across: None,
            bottom,
            clear,
            feed: None,
            pitch: None,
            speed: None,
            wait: None,
            pecks: Some(pecks),
        };
        let mut from: Vec<f64> = top.iter().map(|v| words.written(*v)).collect();
        from[plunges] = clear;
        let read = self.hole_moves(&hole, &from, 0.0)?;
        let near = words.half_step() + 1e-9;
        let steps = first..=last + 1;
        let alike = read.len() == steps.clone().count()
            && read
                .iter()
                .zip(steps)
                .all(|(m, step)| (m.values[plunges] - at(step)).abs() <= near);
        alike.then_some(pecks)
    }
}

impl Pecks {
    /// How far above the plane its bites are counted from the tool comes
    /// down from, `clear`: nothing or more where the line can be
    /// written.
    fn lift(&self, clear: f64, bottom: f64) -> f64 {
        (clear - self.top) * (clear - bottom).signum()
    }
}

fn blank_of(piece: &Piece) -> Option<Blank> {
    match piece {
        Piece::Blank(blank) => Some(*blank),
        Piece::Text(_) => None,
    }
}
