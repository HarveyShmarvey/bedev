//! One program of a setup compared with another, run by run.
//!
//! Both are texts this app wrote for one machine: each says in comments
//! what it was written from and what each of its runs is, and is read
//! back with the machine's words. The runs are paired by what they say
//! they are, their kind and what they cut, and a pair is compared by
//! what its lines mean, the joint values of its moves and their feeds,
//! not by its bytes. A program whose runs are numbered anew or whose
//! comments are worded anew is the same program to the machine.

use std::fmt;

use bedev_machine::{
    clock, read_lines, Carried, Joint, Machine, Move, ReadError, Section, SectionLines,
};
use bedev_math::{said, V3};
use bedev_path::ToolId;

use crate::header::digits;

/// How far two numbers read from two programs may be apart and be the
/// same number: slack for the arithmetic that brings a program written
/// in another unit to millimetres.
const SAME: f64 = 1e-9;

/// One of the two programs compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Old,
    New,
}

impl fmt::Display for Which {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Which::Old => "the old program",
            Which::New => "the new program",
        })
    }
}

/// Why two programs are not compared.
#[derive(Debug, Clone, PartialEq)]
pub enum CompareError {
    /// The machine states no way to write a comment, so no program of
    /// it says what it was written from or what its runs are.
    NoComment,
    /// A program is not read with the machine's words: it is a program
    /// of another machine, or was changed by hand.
    Unread { which: Which, error: ReadError },
    /// A program does not say first that this app wrote it.
    NotOurs { which: Which },
    /// A program does not say what each of its runs is: its setup's
    /// header is off.
    Unnamed { which: Which },
    /// The programs are of two setups.
    Setups { old: String, new: String },
}

impl fmt::Display for CompareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompareError::NoComment => write!(
                f,
                "the machine states no way to write a comment, so its programs do not say what their runs are"
            ),
            CompareError::Unread { which, error } => write!(
                f,
                "{which} is not read with this machine's words: {error}"
            ),
            CompareError::NotOurs { which } => write!(
                f,
                "{which} does not say first that bedev wrote it"
            ),
            CompareError::Unnamed { which } => write!(
                f,
                "{which} does not say what each of its runs is: it was written with its setup's header off"
            ),
            CompareError::Setups { old, new } => write!(
                f,
                "the old program is of setup `{old}` and the new one of setup `{new}`"
            ),
        }
    }
}

impl std::error::Error for CompareError {}

/// Where a run stands in one of the programs.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// The number the program says the run has among the project's.
    pub number: usize,
    /// Its place among the program's runs, the first being 1.
    pub place: usize,
    /// The first and the last of its lines, counted from one.
    pub first: usize,
    pub last: usize,
    /// How many of those lines are no comment.
    pub lines: usize,
    /// The minutes of its moves that cut and of its waits, from the
    /// lines as they are written. `None` where it cuts along an arc,
    /// which is not measured here.
    pub cutting: Option<f64>,
}

/// How the moves of a run differ from one program to the other.
#[derive(Debug, Clone, PartialEq)]
pub struct MovesDiffer {
    /// The line of the first move that is not the same in each program.
    /// `None` where the program's moves end before it.
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    /// How many moves the run has in each.
    pub old: usize,
    pub new: usize,
}

/// How the feeds of a run differ where its moves are the same.
#[derive(Debug, Clone, PartialEq)]
pub struct FeedsDiffer {
    /// How many moves have another feed.
    pub moves: usize,
    /// The line of the first of them in each program, and its feed.
    pub old_line: usize,
    pub new_line: usize,
    pub old: f64,
    pub new: f64,
}

/// What of a run is not the same in the two programs. Each is `None`
/// where it is the same, and the old stands before the new.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Changed {
    pub tool: Option<(ToolId, ToolId)>,
    /// The work offset, by its place among the machine's.
    pub offset: Option<(usize, usize)>,
    pub speed: Option<(f64, f64)>,
    pub coolant: Option<(bool, bool)>,
    /// The moves themselves: where they go, how, or how many there are.
    pub moves: Option<MovesDiffer>,
    /// The feeds alone, where the moves are the same.
    pub feeds: Option<FeedsDiffer>,
}

impl Changed {
    fn nothing(&self) -> bool {
        *self == Changed::default()
    }
}

/// What became of a run from the old program to the new.
#[derive(Debug, Clone, PartialEq)]
pub enum How {
    /// Its lines are the same but for comments.
    Same,
    /// Its lines are written another way and mean the same.
    Written,
    Changed(Changed),
    /// Only the new program has it.
    Added,
    /// Only the old program has it.
    Removed,
}

/// One run of either program.
#[derive(Debug, Clone, PartialEq)]
pub struct RunCompared {
    /// Its kind, what it cuts and its tool, as the new program says
    /// them, or the old where only that has it.
    pub said: String,
    pub old: Option<Place>,
    pub new: Option<Place>,
    pub how: How,
    /// Whether it stands elsewhere among the runs both programs have.
    pub moved: bool,
}

/// Two programs of one setup, compared.
#[derive(Debug, Clone, PartialEq)]
pub struct Compared {
    /// Whether the two are the same bytes.
    pub identical: bool,
    /// What only the old program's header says, and what only the
    /// new one's, a line for each.
    pub header: (Vec<String>, Vec<String>),
    /// The programs whose header names another text of the machine than
    /// the one they are read with here.
    pub other_text: Vec<Which>,
    /// The first of the machine's own lines outside the runs that is
    /// not the same in each program, by its line in each. `None` where
    /// they are the same; a line is `None` where a program has no more.
    pub own: Option<(Option<usize>, Option<usize>)>,
    /// Whether any comment differs, the header's among them.
    pub comments: bool,
    /// The new program's runs in their order, then those only the old
    /// one has.
    pub runs: Vec<RunCompared>,
}

/// A run as a program says it.
struct Named {
    number: usize,
    /// Its kind, what it cuts and its tool.
    said: String,
    /// Its kind and what it cuts, in small letters: what pairs it with
    /// the run of the other program.
    key: String,
}

/// A program read for comparing.
struct Program<'a> {
    lines: Vec<&'a str>,
    sections: Vec<Section>,
    stand: Vec<SectionLines>,
    header: Vec<String>,
    runs: Vec<Named>,
    /// Whether each line is a comment.
    comment: Vec<bool>,
}

impl<'a> Program<'a> {
    fn read(machine: &Machine, text: &'a str, which: Which) -> Result<Self, CompareError> {
        let form = machine
            .words
            .comment
            .as_ref()
            .ok_or(CompareError::NoComment)?;
        let (sections, stand) =
            read_lines(machine, text).map_err(|error| CompareError::Unread { which, error })?;
        let lines: Vec<&str> = text
            .strip_suffix('\n')
            .unwrap_or(text)
            .split('\n')
            .collect();
        let comment: Vec<bool> = lines.iter().map(|line| form.is(line)).collect();
        let begins = |said: &str, word: &str| {
            said.len() > word.len() && said[..word.len()].eq_ignore_ascii_case(word)
        };
        let mut header = Vec::new();
        let mut runs = Vec::new();
        let mut from = 0;
        for (i, section) in stand.iter().enumerate() {
            // What is said from the section before to this one's first move.
            let moves = section.moves.first().map_or(section.last, |line| line - 1);
            let said: Vec<&str> = lines[from..moves.max(from)]
                .iter()
                .filter_map(|line| form.says(line))
                .collect();
            from = section.last;
            let at = said.iter().position(|said| begins(said, "run "));
            if i == 0 {
                header = said[..at.unwrap_or(said.len())]
                    .iter()
                    .map(|line| line.to_string())
                    .collect();
                if !header.first().is_some_and(|line| begins(line, "bedev ")) {
                    return Err(CompareError::NotOurs { which });
                }
            }
            let unnamed = CompareError::Unnamed { which };
            let run = said[at.ok_or(unnamed.clone())?..].join(" ");
            let words: Vec<&str> = run.split_whitespace().collect();
            let number = words.get(1).and_then(|n| n.parse().ok());
            let (Some(number), true) = (number, words.len() >= 4) else {
                return Err(unnamed);
            };
            runs.push(Named {
                number,
                said: words[2..].join(" "),
                key: words[2..words.len() - 1].join(" ").to_ascii_lowercase(),
            });
        }
        if runs.is_empty() {
            return Err(CompareError::NotOurs { which });
        }
        Ok(Program {
            lines,
            sections,
            stand,
            header,
            runs,
            comment,
        })
    }

    /// What follows a word that begins a line of the header.
    fn headed(&self, word: &str) -> Option<&str> {
        self.header.iter().find_map(|line| {
            let (first, rest) = line.split_once(' ')?;
            first.eq_ignore_ascii_case(word).then_some(rest)
        })
    }

    /// The setup the header names.
    fn setup(&self) -> String {
        let named = self.headed("setup").unwrap_or("");
        named.split(',').next().unwrap_or("").trim().to_string()
    }

    /// Whether the header names a text of the machine that is not this
    /// one.
    fn of_other_text(&self, machine: &Machine) -> bool {
        let print = self
            .headed("machine")
            .and_then(|m| m.split(' ').next_back());
        match (print, machine.fingerprint) {
            (Some(print), Some(given)) => !print.eq_ignore_ascii_case(&digits(given)),
            _ => false,
        }
    }

    /// The lines of a run that are no comment.
    fn bare(&self, run: usize) -> impl Iterator<Item = &'a str> + '_ {
        let stand = &self.stand[run];
        (stand.first - 1..stand.last)
            .filter(|at| !self.comment[*at])
            .map(|at| self.lines[at])
    }

    /// The machine's own lines outside the runs, each with its line.
    fn own(&self) -> Vec<(usize, &'a str)> {
        let inside = |line: usize| self.stand.iter().any(|s| s.first <= line && line <= s.last);
        (1..=self.lines.len())
            .filter(|line| !self.comment[line - 1] && !inside(*line))
            .map(|line| (line, self.lines[line - 1]))
            .collect()
    }

    fn place(&self, machine: &Machine, run: usize) -> Place {
        Place {
            number: self.runs[run].number,
            place: run + 1,
            first: self.stand[run].first,
            last: self.stand[run].last,
            lines: self.bare(run).count(),
            cutting: cutting(machine, &self.sections[run]),
        }
    }
}

/// The minutes of a section's moves that cut and of its waits. `None`
/// where one of them goes along an arc, or turns the part and is not
/// fed in inverse time.
fn cutting(machine: &Machine, section: &Section) -> Option<f64> {
    let mut minutes = 0.0;
    for (i, m) in section.moves.iter().enumerate() {
        minutes += m.dwell.unwrap_or(0.0) / 60.0;
        let Some(feed) = m.feed else { continue };
        if m.inverse {
            minutes += 1.0 / feed;
            continue;
        }
        let before = &section.moves[i.checked_sub(1)?];
        if m.arc.is_some() {
            return None;
        }
        // How far the tool goes past the part: each slide takes what it
        // carries along its direction.
        let mut far = V3::new(0.0, 0.0, 0.0);
        for (j, joint) in machine.joints.iter().enumerate() {
            let by = m.values[j] - before.values[j];
            match joint {
                Joint::Linear {
                    direction, carries, ..
                } => {
                    let toward = match carries {
                        Carried::Tool => 1.0,
                        Carried::Part => -1.0,
                    };
                    far = far + *direction * (by * toward);
                }
                Joint::Rotary { .. } if by.abs() > SAME => return None,
                Joint::Rotary { .. } => {}
            }
        }
        minutes += far.length() / feed;
    }
    Some(minutes)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME
}

/// Whether two moves are the same but for the feed of one that cuts.
fn same_move(a: &Move, b: &Move) -> bool {
    let arcs = match (&a.arc, &b.arc) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.plane == b.plane
                && a.clockwise == b.clockwise
                && near(a.centre[0], b.centre[0])
                && near(a.centre[1], b.centre[1])
        }
        _ => false,
    };
    let waits = match (a.dwell, b.dwell) {
        (None, None) => true,
        (Some(a), Some(b)) => near(a, b),
        _ => false,
    };
    a.values.len() == b.values.len()
        && a.values.iter().zip(&b.values).all(|(a, b)| near(*a, *b))
        && a.feed.is_some() == b.feed.is_some()
        && a.inverse == b.inverse
        && a.held == b.held
        && a.shift == b.shift
        && arcs
        && waits
}

/// What of one run is not the same in the two programs.
fn changed(old: (&Section, &SectionLines), new: (&Section, &SectionLines)) -> Changed {
    let ((a, a_lines), (b, b_lines)) = (old, new);
    let differs = |same: bool| !same;
    let mut changed = Changed {
        tool: differs(a.tool == b.tool).then_some((a.tool, b.tool)),
        offset: differs(a.offset == b.offset).then_some((a.offset, b.offset)),
        speed: differs(near(a.speed, b.speed)).then_some((a.speed, b.speed)),
        coolant: differs(a.coolant == b.coolant).then_some((a.coolant, b.coolant)),
        moves: None,
        feeds: None,
    };
    let unlike = a
        .moves
        .iter()
        .zip(&b.moves)
        .position(|(a, b)| !same_move(a, b));
    let shorter = a.moves.len().min(b.moves.len());
    match unlike.or((a.moves.len() != b.moves.len()).then_some(shorter)) {
        Some(at) => {
            changed.moves = Some(MovesDiffer {
                old_line: a_lines.moves.get(at).copied(),
                new_line: b_lines.moves.get(at).copied(),
                old: a.moves.len(),
                new: b.moves.len(),
            });
        }
        None => {
            let fed = |m: &Move| m.feed.unwrap_or(0.0);
            let other: Vec<usize> = (0..a.moves.len())
                .filter(|i| !near(fed(&a.moves[*i]), fed(&b.moves[*i])))
                .collect();
            changed.feeds = other.first().map(|&first| FeedsDiffer {
                moves: other.len(),
                old_line: a_lines.moves[first],
                new_line: b_lines.moves[first],
                old: fed(&a.moves[first]),
                new: fed(&b.moves[first]),
            });
        }
    }
    changed
}

/// Which of these numbers, each found once, are not among the most of
/// them that rise in the order they stand in.
fn out_of_order(places: &[usize]) -> Vec<bool> {
    // The longest rising run of them that ends at each, and the one
    // before it in that run.
    let mut longest = vec![1_usize; places.len()];
    let mut before: Vec<Option<usize>> = vec![None; places.len()];
    for i in 0..places.len() {
        for j in 0..i {
            if places[j] < places[i] && longest[j] + 1 > longest[i] {
                longest[i] = longest[j] + 1;
                before[i] = Some(j);
            }
        }
    }
    let mut moved = vec![true; places.len()];
    // Of several as long, the one that ends first: of two that changed
    // places, the one that stood later is the one that moved.
    let mut at = (0..places.len()).rev().max_by_key(|i| longest[*i]);
    while let Some(i) = at {
        moved[i] = false;
        at = before[i];
    }
    moved
}

/// Compares two programs of one setup that this app wrote for a
/// machine, the old with the new.
pub fn compare(machine: &Machine, old: &str, new: &str) -> Result<Compared, CompareError> {
    let a = Program::read(machine, old, Which::Old)?;
    let b = Program::read(machine, new, Which::New)?;
    let (was, is) = (a.setup(), b.setup());
    if !was.eq_ignore_ascii_case(&is) {
        return Err(CompareError::Setups { old: was, new: is });
    }
    // Each run of the new program with the run of the old one that
    // says the same of itself, the first with the first.
    let mut taken = vec![false; a.runs.len()];
    let pairs: Vec<Option<usize>> = b
        .runs
        .iter()
        .map(|run| {
            let found = (0..a.runs.len()).find(|i| !taken[*i] && a.runs[*i].key == run.key)?;
            taken[found] = true;
            Some(found)
        })
        .collect();
    // The runs both have, in the old program's order, by their places
    // in the new.
    let mut both: Vec<(usize, usize)> = pairs
        .iter()
        .enumerate()
        .filter_map(|(new, old)| old.map(|old| (old, new)))
        .collect();
    both.sort();
    let in_new: Vec<usize> = both.iter().map(|(_, new)| *new).collect();
    let moved = out_of_order(&in_new);
    let has_moved = |new: usize| {
        let at = in_new.iter().position(|n| *n == new);
        at.is_some_and(|at| moved[at])
    };
    let mut runs: Vec<RunCompared> = Vec::new();
    for (new, old) in pairs.iter().enumerate() {
        let how = match old {
            None => How::Added,
            Some(old) => {
                let changed = changed(
                    (&a.sections[*old], &a.stand[*old]),
                    (&b.sections[new], &b.stand[new]),
                );
                if !changed.nothing() {
                    How::Changed(changed)
                } else if a.bare(*old).eq(b.bare(new)) {
                    How::Same
                } else {
                    How::Written
                }
            }
        };
        runs.push(RunCompared {
            said: b.runs[new].said.clone(),
            old: old.map(|old| a.place(machine, old)),
            new: Some(b.place(machine, new)),
            how,
            moved: has_moved(new),
        });
    }
    for old in (0..a.runs.len()).filter(|old| !taken[*old]) {
        runs.push(RunCompared {
            said: a.runs[old].said.clone(),
            old: Some(a.place(machine, old)),
            new: None,
            how: How::Removed,
            moved: false,
        });
    }
    let only = |these: &[String], those: &[String]| -> Vec<String> {
        let held = |line: &&String| !those.contains(line);
        these.iter().filter(held).cloned().collect()
    };
    let (own_a, own_b) = (a.own(), b.own());
    let unlike = (0..own_a.len().max(own_b.len()))
        .find(|i| own_a.get(*i).map(|l| l.1) != own_b.get(*i).map(|l| l.1));
    let said = |p: &Program<'_>| -> Vec<String> {
        let lines = p.lines.iter().zip(&p.comment);
        let said = lines.filter(|(_, comment)| **comment);
        said.map(|(line, _)| line.to_string()).collect()
    };
    let other_text = [(Which::Old, &a), (Which::New, &b)]
        .into_iter()
        .filter(|(_, p)| p.of_other_text(machine))
        .map(|(which, _)| which)
        .collect();
    Ok(Compared {
        identical: old == new,
        header: (only(&a.header, &b.header), only(&b.header, &a.header)),
        other_text,
        own: unlike.map(|i| (own_a.get(i).map(|l| l.0), own_b.get(i).map(|l| l.0))),
        comments: said(&a) != said(&b),
        runs,
    })
}

/// So many of something, with its word for one or for many.
fn counted(count: usize, one: &str, many: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    }
}

/// A line of one of the programs, or that it has none there.
fn line_of(line: Option<usize>, which: Which) -> String {
    match line {
        Some(line) => format!("line {line} of {which}"),
        None => format!("the end of {which}"),
    }
}

impl fmt::Display for Changed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (old, new) = (Which::Old, Which::New);
        let on = |on: bool| if on { "on" } else { "off" };
        let mut parts: Vec<String> = Vec::new();
        if let Some((was, is)) = self.tool {
            parts.push(format!("tool {} then {}", was.0, is.0));
        }
        if let Some((was, is)) = self.offset {
            parts.push(format!("work offset {} then {}", was + 1, is + 1));
        }
        if let Some((was, is)) = self.speed {
            parts.push(format!("speed {} then {}", said(was, 3), said(is, 3)));
        }
        if let Some((was, is)) = self.coolant {
            parts.push(format!("coolant {} then {}", on(was), on(is)));
        }
        if let Some(moves) = &self.moves {
            parts.push(format!(
                "moves differ from {} and {}, {} then {}",
                line_of(moves.old_line, old),
                line_of(moves.new_line, new),
                counted(moves.old, "move", "moves"),
                moves.new
            ));
        }
        if let Some(feeds) = &self.feeds {
            parts.push(format!(
                "{} with another feed, the first at {} and {}, {} then {}",
                counted(feeds.moves, "move", "moves"),
                line_of(Some(feeds.old_line), old),
                line_of(Some(feeds.new_line), new),
                said(feeds.old, 3),
                said(feeds.new, 3)
            ));
        }
        let alone = Changed {
            feeds: self.feeds.clone(),
            speed: self.speed,
            ..Changed::default()
        };
        let only = match (self == &alone, &self.feeds, &self.speed) {
            (true, Some(_), None) => "feeds only: ",
            (true, None, Some(_)) => "speed only: ",
            _ => "",
        };
        write!(f, "{only}{}", parts.join("; "))
    }
}

impl fmt::Display for RunCompared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let number = |place: &Option<Place>| place.as_ref().map(|p| p.number);
        match (number(&self.new), number(&self.old)) {
            (Some(new), Some(old)) if new != old => write!(f, "run {new}, was run {old}, ")?,
            (Some(n), _) | (None, Some(n)) => write!(f, "run {n} ")?,
            (None, None) => write!(f, "run ")?,
        }
        write!(f, "{}: ", self.said)?;
        let size = |place: &Place| {
            let lines = counted(place.lines, "line", "lines");
            match place.cutting {
                Some(minutes) => format!("{lines}, cutting {}", clock(minutes)),
                None => lines,
            }
        };
        match (&self.how, &self.old, &self.new) {
            (How::Same, ..) => write!(f, "the same")?,
            (How::Written, ..) => write!(f, "written another way, means the same")?,
            (How::Added, _, Some(new)) => write!(f, "added, {}", size(new))?,
            (How::Removed, Some(old), _) => write!(f, "removed, {}", size(old))?,
            (How::Changed(changed), Some(old), Some(new)) => {
                write!(f, "changed: {changed}; {} then {}", old.lines, new.lines)?;
                write!(f, " {}", if new.lines == 1 { "line" } else { "lines" })?;
                if let (Some(was), Some(is)) = (old.cutting, new.cutting) {
                    write!(f, "; cutting {} then {}", clock(was), clock(is))?;
                }
            }
            _ => {}
        }
        if let (true, Some(old), Some(new)) = (self.moved, &self.old, &self.new) {
            write!(f, "; moved from place {} to place {}", old.place, new.place)?;
        }
        Ok(())
    }
}

impl Compared {
    /// Whether the two programs are the same to the machine: every run
    /// of each is in the other, in the same order, with lines that mean
    /// the same, and the machine's own lines outside the runs are the
    /// same.
    pub fn same(&self) -> bool {
        let same = |run: &RunCompared| matches!(run.how, How::Same | How::Written) && !run.moved;
        self.own.is_none() && self.runs.iter().all(same)
    }

    /// The comparison as it is said: first whether the programs differ,
    /// then what differs outside the runs, then a line for each run.
    pub fn lines(&self) -> Vec<String> {
        let count =
            |which: &dyn Fn(&RunCompared) -> bool| self.runs.iter().filter(|r| which(r)).count();
        let written = count(&|r| r.how == How::Written);
        let first = if self.identical {
            "the programs are the same, byte for byte".to_string()
        } else if self.same() && written == 0 && self.comments {
            "the programs are the same to the machine: only comments differ".to_string()
        } else if self.same() {
            "the programs are the same to the machine: lines are written another way and mean the same".to_string()
        } else {
            let mut parts: Vec<String> = Vec::new();
            for (count, word) in [
                (count(&|r| matches!(r.how, How::Changed(_))), "changed"),
                (count(&|r| r.how == How::Added), "added"),
                (count(&|r| r.how == How::Removed), "removed"),
                (count(&|r| r.moved), "moved"),
            ] {
                if count > 0 {
                    parts.push(format!("{} {word}", counted(count, "run", "runs")));
                }
            }
            if self.own.is_some() {
                parts.push("the machine's own lines differ".to_string());
            }
            format!("the programs differ: {}", parts.join(", "))
        };
        let mut lines = vec![first];
        for (which, said) in [(Which::Old, &self.header.0), (Which::New, &self.header.1)] {
            lines.extend(
                said.iter()
                    .map(|line| format!("header: only {which} says `{line}`")),
            );
        }
        for which in &self.other_text {
            lines.push(format!(
                "header: {which} was written from another text of the machine than the one it is read with here"
            ));
        }
        if let Some((old, new)) = self.own {
            lines.push(format!(
                "outside the runs: the machine's own lines differ from {} and {}",
                line_of(old, Which::Old),
                line_of(new, Which::New)
            ));
        }
        lines.extend(self.runs.iter().map(|run| run.to_string()));
        lines
    }
}
