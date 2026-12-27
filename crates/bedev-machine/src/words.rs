//! The table of words a machine's control reads.

use crate::cycles::Cycles;
use crate::MachineError;

/// The most decimal places a number is written with.
const MAX_DECIMALS: usize = 9;

/// A unit of length, which a project's text or a program is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Mm,
    Inch,
}

impl Unit {
    /// Both units.
    pub const ALL: [Unit; 2] = [Unit::Mm, Unit::Inch];

    /// How many millimetres one of the unit is.
    pub fn mm(self) -> f64 {
        match self {
            Unit::Mm => 1.0,
            Unit::Inch => 25.4,
        }
    }

    /// The word the unit is written with.
    pub fn word(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Inch => "inch",
        }
    }

    /// The unit a word says, if it says one.
    pub fn of(word: &str) -> Option<Unit> {
        Unit::ALL.into_iter().find(|unit| unit.word() == word)
    }
}

/// One unit a machine's programs may be written in.
#[derive(Debug, Clone, PartialEq)]
pub struct Writes {
    pub unit: Unit,
    /// The word that tells the control the program is in this unit. It
    /// is written where a line that begins every program holds
    /// `{units}`.
    pub word: String,
    /// Decimal places every number of a program in this unit is written
    /// with, but a feed or a speed whose own places are stated.
    pub decimals: usize,
    /// Decimal places a spindle's speed is written with in this unit.
    /// `None` where it is written with `decimals`.
    pub speed_decimals: Option<usize>,
    /// Decimal places a feed is written with in this unit. `None` where
    /// it is written with `decimals`.
    pub feed_decimals: Option<usize>,
}

/// What stands in a line that begins every program for the word of the
/// unit the program is written in.
pub(crate) const UNITS_BLANK: &str = "{units}";

/// The words of one machine's control, and the lines its programs are
/// framed with.
///
/// The lines that ready a tool may hold four blanks, each filled when a
/// program is written: `{tool}` with the tool's number, `{speed}` with
/// the spindle's speed, `{offset}` with one of the work offset words and
/// `{edge}` with the number of the tool's cutting edge. Between them the
/// lines hold the first three. No other line of the table holds a blank.
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    /// Decimal places every length, angle, feed and speed is written
    /// with, but a feed or a speed whose own places are stated, on a
    /// machine that states no unit its programs are written in.
    pub decimals: usize,
    /// Decimal places a spindle's speed is written with, on a machine
    /// that states no unit its programs are written in. `None` where it
    /// is written with `decimals`.
    pub speed_decimals: Option<usize>,
    /// Decimal places a feed is written with, on a machine that states
    /// no unit its programs are written in. `None` where it is written
    /// with `decimals`.
    pub feed_decimals: Option<usize>,
    /// The units the machine's programs may be written in. A machine
    /// that states none is written for in millimetres, with no word that
    /// says so. One that states some is written for in the unit asked
    /// for when that is among them, and in the first of them when not.
    pub writes: Vec<Writes>,
    /// The word that begins a move that does not cut.
    pub rapid: String,
    /// The word that begins a move that cuts.
    pub feed: String,
    /// The word a feed is given by.
    pub feed_rate: String,
    /// The words that choose a work offset, the first being offset 0.
    pub offsets: Vec<String>,
    /// The lines every program begins with.
    pub start: Vec<String>,
    /// The lines that put a tool in the spindle, turn it and choose the
    /// work offset, before each path.
    pub ready: Vec<String>,
    /// The lines that turn the coolant on, after a tool is readied.
    /// Empty on a machine with none.
    pub coolant: Vec<String>,
    /// The lines that stop a program for the part to be moved, written
    /// between two paths of different setups. Empty on a machine that
    /// states none, whose programs each hold one setup.
    pub setup_change: Vec<String>,
    /// The lines that stop the spindle and the coolant and take the tool
    /// clear, after each path. Where its last lines are the first lines
    /// of `ready`, they are written once between two paths of one setup.
    pub stop: Vec<String>,
    /// The lines every program ends with.
    pub end: Vec<String>,
    /// The joints every program ends with at these values, each a joint
    /// that turns and its value in degrees. They are written as one move
    /// that does not cut, after the last path's stop and before the
    /// lines every program ends with. Empty on a machine whose programs
    /// end wherever the last path left them.
    pub end_at: Vec<(String, f64)>,
    /// Where the slides stand while the part turns between two paths and
    /// to where a program ends: each a slide and its value as the
    /// machine counts it. It says where the machine's own lines leave
    /// the slides and writes no line. A slide that is not named stands
    /// where the path before left it. Empty on a machine that does not
    /// say, whose turns between paths cannot be followed.
    pub orbit_at: Vec<(String, f64)>,
    /// The lines that clamp and release the brakes of joints that turn,
    /// one for each joint that has one. Empty on a machine that states no
    /// brake, whose programs say nothing of one.
    pub brakes: Vec<Brake>,
    /// How the machine takes arcs. `None` on a machine that is given
    /// every move as a straight one.
    pub arcs: Option<Arcs>,
    /// How the machine is given a move along a path that turns a joint
    /// that turns. `None` on a machine that is given none, whose paths
    /// each hold one axis.
    pub turning: Option<Turning>,
    /// How fast each joint moves in a move that does not cut, each with
    /// the joint's word: millimetres a minute for a slide and degrees a
    /// minute for a joint that turns. One for every joint, or none on a
    /// machine whose file does not say, and then how long such a move
    /// takes is not known.
    pub rapid_rates: Vec<(String, f64)>,
    /// How fast each joint gains and loses speed in a move that does not
    /// cut, each with the joint's word: millimetres a second squared for
    /// a slide and degrees a second squared for a joint that turns. One
    /// for any of the joints, on a machine that states its rapid rates:
    /// a joint with none is timed as coming to its rate at once.
    pub rapid_accelerations: Vec<(String, f64)>,
    /// The seconds a tool change takes. `None` on a machine whose file
    /// does not say, and then how long one takes is not known.
    pub tool_change_time: Option<f64>,
    /// How a line the control does not act on is written. `None` on a
    /// machine that states no way, and then no program of it holds one.
    pub comment: Option<Comment>,
    /// The line that has the tool wait where it is, with `{seconds}` or
    /// `{milliseconds}` where how long is written. `None` on a machine
    /// that states none, and then a path that waits is written only
    /// where a cycle says its wait.
    pub dwell: Option<String>,
    /// The machine's own cycles that go down a hole. `None` on a machine
    /// that states none, which is given every hole move by move.
    pub cycles: Option<Cycles>,
    /// How the machine is told to shift the tool to one side of its way
    /// by what its wear register holds. `None` on a machine that states
    /// no way, which is given no path that asks for it.
    pub wear: Option<Wearing>,
}

/// How a machine is told of wear compensation: to shift the tool to one
/// side of the way it goes, in the plane arcs lie in, by the length the
/// operator has entered in a register, and to stop.
///
/// Each is words written on the line of a straight move that cuts, after
/// the word that begins it, or as a line of their own before that line.
/// The shift comes on, or goes off, as that move is made. Each may hold
/// `{tool}`, filled with the tool's number, where the register is the
/// tool's own, and `{edge}`, filled with the number of the tool's
/// cutting edge, where the control keeps a register for each edge of
/// the tool in the spindle.
#[derive(Debug, Clone, PartialEq)]
pub struct Wearing {
    /// The words that shift the tool to the left of the way it goes,
    /// seen from the side the rising values of the plane's third slide
    /// take the tool to.
    pub left: String,
    /// The words that shift it to the right.
    pub right: String,
    /// The words that end the shift.
    pub off: String,
    /// The least length of the move the shift comes on during, and of
    /// the one it goes off during, in millimetres. `None` where the
    /// machine's file states none, and then each need only go somewhere.
    pub lead: Option<f64>,
    /// Whether each of the three is written as a line of its own, before
    /// the line of the move the shift comes on or goes off during, and
    /// not on that move's line.
    pub alone: bool,
}

/// The number of the cutting edge a tool's lengths are kept under at a
/// control that keeps them for each edge of a tool: the first, since no
/// tool states another.
pub(crate) const EDGE: u32 = 1;

impl Wearing {
    /// The three, in the order left, right, off.
    fn all(&self) -> [&String; 3] {
        [&self.left, &self.right, &self.off]
    }

    /// One of the three with the tool's number where it holds `{tool}`
    /// and the number of its cutting edge where it holds `{edge}`.
    pub(crate) fn filled(text: &str, tool: u32) -> String {
        // The table was checked, so each cuts into pieces.
        let filled = |piece: Piece| match piece {
            Piece::Text(text) => text,
            Piece::Blank(Blank::Edge) => EDGE.to_string(),
            Piece::Blank(_) => tool.to_string(),
        };
        pieces(text)
            .unwrap_or_default()
            .into_iter()
            .map(filled)
            .collect()
    }

    /// Whether the three can be written on a move's line and told from
    /// its other words and from one another: each is words with a space
    /// at neither end, holds no blank but `{tool}` and `{edge}`, and
    /// begins with a word that is its own, no word of a move and none
    /// that `valued`, the words a number follows on a line that moves,
    /// begins. Where each is a line of its own, none begins as one of
    /// `lines` does, the lines of the table a program is framed with.
    /// The least length, where one is stated, is more than nothing.
    fn check(
        &self,
        whole: &[&String],
        valued: &[&str],
        lines: &[&String],
    ) -> Result<(), MachineError> {
        let first = |text: &String| text.split(' ').next().unwrap_or("").to_string();
        for (i, text) in self.all().into_iter().enumerate() {
            let wrong = || MachineError::Wear(text.clone());
            let only_tool = pieces(text).is_some_and(|pieces| {
                let other = |p: &Piece| {
                    matches!(p, Piece::Blank(b) if !matches!(b, Blank::Tool | Blank::Edge))
                };
                !pieces.iter().any(other)
            });
            let begins = first(text);
            let plain = !text.is_empty()
                && text.trim() == text
                && !text.contains(['\n', '\r'])
                && !begins.contains('{');
            let own = !whole.contains(&&begins)
                && !valued.iter().any(|word| begins.starts_with(word))
                && !self.all()[..i].iter().any(|other| first(other) == begins);
            let framed = self.alone && lines.iter().any(|line| first(line) == begins);
            if !(only_tool && plain && own) || framed {
                return Err(wrong());
            }
        }
        if self
            .lead
            .is_some_and(|lead| !(lead.is_finite() && lead > 0.0))
        {
            return Err(MachineError::WearLead);
        }
        Ok(())
    }
}

/// How a comment is written: a line of a program that the control does
/// not act on, which says something to whoever reads the program.
#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    /// What the line begins with, before what the comment says.
    pub opens: String,
    /// What the line ends with, after what the comment says. May be
    /// nothing.
    pub closes: String,
    /// The most characters one line holds, what it begins and ends with
    /// counted. `None` where a line may be of any length.
    pub longest: Option<usize>,
    /// Whether every letter is written as a capital.
    pub capitals: bool,
    /// The characters a comment may hold besides letters, digits and the
    /// space. `None` where it may hold every character that is printed
    /// and is of ASCII.
    pub marks: Option<String>,
}

impl Comment {
    /// Whether a mark is one of those the line begins or ends with: a
    /// comment never holds one, since the control would read it as the
    /// comment's own.
    fn own(&self, c: char) -> bool {
        !c.is_ascii_alphanumeric()
            && c != ' '
            && (self.opens.contains(c) || self.closes.contains(c))
    }

    /// One character as a comment holds it: a letter as a capital where
    /// only capitals are written, and a space for a character the
    /// comment may not hold.
    fn held(&self, c: char) -> char {
        let c = if self.capitals {
            c.to_ascii_uppercase()
        } else {
            c
        };
        let marked = match &self.marks {
            Some(marks) => marks.contains(c),
            None => c.is_ascii_graphic(),
        };
        if c == ' ' || c.is_ascii_alphanumeric() || (marked && !self.own(c)) {
            c
        } else {
            ' '
        }
    }

    /// How many characters of what a comment says one line has room
    /// for. `None` where a line may be of any length.
    fn room(&self) -> Option<usize> {
        let framed = self.opens.chars().count() + self.closes.chars().count();
        self.longest.map(|longest| longest.saturating_sub(framed))
    }

    /// The lines that say `text` as a comment. Nothing of the text is
    /// left out but the space a line is broken at and the spaces a line
    /// would end with: a character the comment may not hold is written
    /// as a space, a letter as a capital where only capitals are
    /// written, and a text longer than one line has room for goes on in
    /// the next line, broken at a space where there is one.
    pub fn lines(&self, text: &str) -> Vec<String> {
        let mut rest: Vec<char> = text.chars().map(|c| self.held(c)).collect();
        let framed = |said: &[char]| {
            let said: String = said.iter().collect();
            format!("{}{}{}", self.opens, said.trim_end(), self.closes)
        };
        let mut out = Vec::new();
        // No room at all is refused when the machine is checked.
        let room = self.room().map(|room| room.max(1));
        while let Some(room) = room.filter(|room| rest.len() > *room) {
            // The last space the line has room for, or that stands
            // right after what it has room for.
            let (ends, next) = match rest[..=room].iter().rposition(|c| *c == ' ') {
                Some(space) if space > 0 => (space, space + 1),
                _ => (room, room),
            };
            out.push(framed(&rest[..ends]));
            rest.drain(..next);
        }
        out.push(framed(&rest));
        out
    }

    /// Whether a line of a program is a comment.
    pub fn is(&self, line: &str) -> bool {
        line.len() >= self.opens.len() + self.closes.len()
            && line.starts_with(&self.opens)
            && line.ends_with(&self.closes)
    }

    /// What a line of a program says as a comment, without what the line
    /// begins and ends with. `None` for a line that is no comment.
    pub fn says<'a>(&self, line: &'a str) -> Option<&'a str> {
        self.is(line)
            .then(|| &line[self.opens.len()..line.len() - self.closes.len()])
    }

    /// Whether comments can be written this way and told from every
    /// other line: something that is not a space begins one, neither end
    /// holds a line's end or a brace, and a line has room for what one
    /// says.
    pub(crate) fn sound(&self) -> bool {
        let plain = |text: &str| !text.contains(['\n', '\r', '{', '}']);
        !self.opens.trim().is_empty()
            && plain(&self.opens)
            && plain(&self.closes)
            && self.room().is_none_or(|room| room > 0)
    }
}

/// How a machine is given a move along a path during which a joint that
/// turns moves: with a feed in inverse time, in as many lines as keep the
/// tool near where the path means it between the two poses.
#[derive(Debug, Clone, PartialEq)]
pub struct Turning {
    /// The word, on a line of its own, after which the feed of every
    /// move is the inverse of the minutes the move takes.
    pub inverse_time: String,
    /// The word, on a line of its own, after which a feed is a length a
    /// minute again.
    pub per_minute: String,
    /// How far any point of the tool, from its tip up to where it stops
    /// cutting, may stray from where the path means it between two poses
    /// while the joints move evenly from one to the other, in millimetres.
    pub within: f64,
    /// The most degrees a minute a joint that turns is turned at along a
    /// path, each with the joint's word. A joint not listed is turned
    /// as fast as the feed asks.
    pub rates: Vec<(String, f64)>,
}

impl Turning {
    /// Whether a line switches the feed to inverse time, `Some(true)`,
    /// or back to a length a minute, `Some(false)`.
    pub(crate) fn switches(&self, line: &str) -> Option<bool> {
        if line == self.inverse_time {
            Some(true)
        } else if line == self.per_minute {
            Some(false)
        } else {
            None
        }
    }
}

/// The lines that clamp and release the brake of a joint that turns.
///
/// A program releases the brake before any line that turns the joint,
/// and clamps it once the joint stands where a path that holds it still
/// is cut. A path that turns the joint is cut with it released.
#[derive(Debug, Clone, PartialEq)]
pub struct Brake {
    /// The word of the joint the brake holds.
    pub joint: String,
    /// The lines that clamp it, so that the joint holds where it stands.
    pub clamp: Vec<String>,
    /// The lines that release it, so that the joint may turn.
    pub release: Vec<String>,
}

impl Brake {
    /// The lines that tell the brake to hold or let go.
    pub(crate) fn lines(&self, held: Held) -> &[String] {
        match held {
            Held::Clamped => &self.clamp,
            Held::Released => &self.release,
            Held::Unsaid => &[],
        }
    }
}

/// What the lines of a program have said of a brake so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// Nothing: the machine states no brake, or no line has said yet.
    Unsaid,
    /// It holds the joint where it stands.
    Clamped,
    /// The joint is free to turn.
    Released,
}

impl Held {
    /// What a brake is told before a line that gives its joint a value:
    /// to let go, where the line turns the joint and the brake may hold.
    pub(crate) fn before(self, turns: bool) -> Option<Held> {
        (turns && self != Held::Released).then_some(Held::Released)
    }

    /// What a brake is told once its joint stands where a path begins:
    /// to hold, for a path that keeps the joint still, and to let go for
    /// one that turns it, so that every cut of it is made released.
    pub(crate) fn for_path(self, still: bool) -> Option<Held> {
        let wanted = if still { Held::Clamped } else { Held::Released };
        (self != wanted).then_some(wanted)
    }
}

/// How a machine takes arcs: the words for one, the planes it goes round
/// in, and how near the poses an arc must lie to be written for them.
#[derive(Debug, Clone, PartialEq)]
pub struct Arcs {
    /// The word that begins an arc the tool goes round clockwise, seen
    /// from the side the rising values of the plane's third slide take
    /// the tool to.
    pub clockwise: String,
    /// The word that begins an arc the other way round.
    pub counter: String,
    /// How far an arc may lie from the poses it is written for and from
    /// the straight moves between them, in millimetres.
    pub within: f64,
    /// How far apart an arc's two ends may be in their distance from its
    /// centre, as the program's numbers give them, in millimetres. With
    /// none, as far as writing each end and the centre to the nearest
    /// step can put them.
    pub ends: Option<f64>,
    /// The most one line goes round, in degrees: a full circle or less.
    pub largest: f64,
    /// Whether the plane's third slide may move, evenly, as the tool
    /// goes round.
    pub helix: bool,
    /// The planes an arc may lie in.
    pub planes: Vec<ArcPlane>,
}

/// One plane a machine goes round in: the plane two of its slides span.
#[derive(Debug, Clone, PartialEq)]
pub struct ArcPlane {
    /// The words of the two slides.
    pub slides: [String; 2],
    /// The line that makes this the plane arcs lie in. `None` on a
    /// machine that needs none, which then has one plane.
    pub select: Option<String>,
    /// How a line says where the arc's centre is.
    pub centre: Centre,
}

/// How a line that goes round says where its centre is.
#[derive(Debug, Clone, PartialEq)]
pub enum Centre {
    /// By how far the centre is from the arc's start along each of the
    /// plane's two slides, in their order, each with its own word.
    FromStart([String; 2]),
}

impl ArcPlane {
    /// The words that say where the centre is, in the slides' order.
    pub(crate) fn centre_words(&self) -> &[String; 2] {
        match &self.centre {
            Centre::FromStart(words) => words,
        }
    }
}

/// A blank in a line that readies a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blank {
    Tool,
    Speed,
    Offset,
    Edge,
}

impl Blank {
    const ALL: [Blank; 4] = [Blank::Tool, Blank::Speed, Blank::Offset, Blank::Edge];

    /// The blanks the lines that ready a tool hold between them.
    const NEEDED: [Blank; 3] = [Blank::Tool, Blank::Speed, Blank::Offset];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Blank::Tool => "tool",
            Blank::Speed => "speed",
            Blank::Offset => "offset",
            Blank::Edge => "edge",
        }
    }
}

/// A piece of a line: text as it stands, or a blank.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece {
    Text(String),
    Blank(Blank),
}

/// A line cut into its text and its blanks. `None` when it holds a brace
/// that is not one of the blanks, or two blanks with nothing between.
pub(crate) fn pieces(line: &str) -> Option<Vec<Piece>> {
    let mut out = Vec::new();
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
        if matches!(out.last(), Some(Piece::Blank(_))) {
            return None;
        }
        out.push(Piece::Blank(blank));
        rest = &rest[close + 1..];
    }
    Some(out)
}

/// Whether a word can be told from the number that follows it.
fn is_word(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphabetic())
        && !word
            .chars()
            .any(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.') || c.is_whitespace())
}

impl Words {
    /// Whether the table can be written with and read back, on a machine
    /// whose joints have these words.
    ///
    /// `joints` are the words of every joint and `slides` those of the
    /// joints that slide.
    pub(crate) fn check(&self, joints: &[&str], slides: &[&str]) -> Result<(), MachineError> {
        let places = [Some(self.decimals), self.speed_decimals, self.feed_decimals];
        if places.into_iter().flatten().any(|p| p > MAX_DECIMALS) {
            return Err(MachineError::Decimals);
        }
        // The words that are followed by a number on a line that moves.
        let mut valued: Vec<&str> = joints.to_vec();
        valued.push(&self.feed_rate);
        for plane in self.arcs.iter().flat_map(|a| &a.planes) {
            let [first, second] = plane.centre_words();
            if first == second {
                return Err(MachineError::Words(first.clone(), second.clone()));
            }
            // Two planes may say their centres with the same word.
            for word in [first, second] {
                if !valued[joints.len() + 1..].contains(&word.as_str()) {
                    valued.push(word);
                }
            }
        }
        for word in &valued {
            if !is_word(word) {
                return Err(MachineError::Word(word.to_string()));
            }
        }
        for (i, a) in valued.iter().enumerate() {
            for (j, b) in valued.iter().enumerate() {
                if i != j && b.starts_with(a) {
                    return Err(MachineError::Words(a.to_string(), b.to_string()));
                }
            }
        }
        // The words that begin a line that moves, and the lines that
        // choose a plane, are told apart whole.
        let mut whole = vec![&self.rapid, &self.feed];
        if let Some(arcs) = &self.arcs {
            whole.extend([&arcs.clockwise, &arcs.counter]);
            whole.extend(arcs.planes.iter().filter_map(|p| p.select.as_ref()));
        }
        if let Some(turning) = &self.turning {
            whole.extend([&turning.inverse_time, &turning.per_minute]);
            if !(turning.within.is_finite() && turning.within > 0.0) {
                return Err(MachineError::TurnWithin);
            }
        }
        for (i, word) in whole.iter().enumerate() {
            if word.is_empty() || word.contains(char::is_whitespace) {
                return Err(MachineError::Word(word.to_string()));
            }
            if let Some(same) = whole[..i].iter().find(|w| w == &word) {
                return Err(MachineError::Words(same.to_string(), word.to_string()));
            }
        }
        if let Some(arcs) = &self.arcs {
            arcs.check(slides)?;
        }
        if let Some(wear) = &self.wear {
            let brakes = self
                .brakes
                .iter()
                .flat_map(|b| b.clamp.iter().chain(&b.release));
            let framing = [&self.ready, &self.coolant, &self.setup_change, &self.stop];
            let lines: Vec<&String> = framing.into_iter().flatten().chain(brakes).collect();
            wear.check(&whole, &valued, &lines)?;
            // The shift is made in the plane arcs lie in, which only
            // the lines that say the planes tell.
            if self.arcs.is_none() {
                return Err(MachineError::WearPlane);
            }
        }
        let distinct = |i: usize| !self.offsets[..i].contains(&self.offsets[i]);
        if self.offsets.is_empty()
            || !(0..self.offsets.len()).all(|i| !self.offsets[i].is_empty() && distinct(i))
        {
            return Err(MachineError::Offsets);
        }
        // A stop for the part to be moved is told from what may follow a
        // path by its first line: the lines that ready a tool, less those
        // the stop before them ended with, or the end.
        if let Some(first) = self.setup_change.first() {
            let follows = [self.ready.first(), self.ready.get(self.shared())];
            if follows.contains(&Some(first)) || self.end.first() == Some(first) {
                return Err(MachineError::SetupChange(first.clone()));
            }
        }
        // A brake's lines are told from what may stand where they do, and
        // from every other brake's, by their first line.
        let others: Vec<&String> = [
            &self.ready,
            &self.coolant,
            &self.setup_change,
            &self.stop,
            &self.end,
        ]
        .into_iter()
        .filter_map(|lines| lines.first())
        .chain(self.ready.get(self.shared()))
        .collect();
        let firsts: Vec<&String> = self
            .brakes
            .iter()
            .flat_map(|b| [b.clamp.first(), b.release.first()])
            .flatten()
            .collect();
        for (i, first) in firsts.iter().enumerate() {
            if others.contains(first) || firsts[..i].contains(first) {
                return Err(MachineError::BrakeLine(first.to_string()));
            }
        }
        self.check_units()?;
        if self.comment.as_ref().is_some_and(|c| !c.sound()) {
            return Err(MachineError::Comment);
        }
        // Where the unit's word goes holds a word when a program is
        // written, so the line is judged with one there.
        let filled: Vec<String> = match self.writes.first() {
            Some(first) => self.start_in(first),
            None => self.start.clone(),
        };
        let braking: Vec<String> = self
            .brakes
            .iter()
            .flat_map(|b| b.clamp.iter().chain(&b.release))
            .cloned()
            .collect();
        let mut said = Vec::new();
        for (lines, blanks) in [
            (&filled, false),
            (&self.ready, true),
            (&self.coolant, false),
            (&self.setup_change, false),
            (&self.stop, false),
            (&self.end, false),
            (&braking, false),
        ] {
            for line in lines {
                if self.moves(line) {
                    return Err(MachineError::LineMoves(line.clone()));
                }
                // A comment is left out when a program is read, so no
                // line the program must hold may be one.
                if self.comment.as_ref().is_some_and(|c| c.is(line)) {
                    return Err(MachineError::CommentLine(line.clone()));
                }
                let pieces = pieces(line).ok_or_else(|| MachineError::Blank(line.clone()))?;
                for piece in pieces {
                    match piece {
                        Piece::Blank(_) if !blanks => {
                            return Err(MachineError::Blank(line.clone()))
                        }
                        Piece::Blank(blank) => said.push(blank),
                        Piece::Text(_) => {}
                    }
                }
            }
        }
        match Blank::NEEDED.into_iter().find(|b| !said.contains(b)) {
            Some(blank) => Err(MachineError::Missing(blank.name())),
            None => Ok(()),
        }
    }

    /// Whether the units the machine's programs may be written in are
    /// each stated once, with a word that tells them apart and a line
    /// that begins every program to hold it.
    fn check_units(&self) -> Result<(), MachineError> {
        for (i, writes) in self.writes.iter().enumerate() {
            let plain = !writes.word.is_empty()
                && !writes
                    .word
                    .contains(|c: char| c.is_whitespace() || c == '{' || c == '}');
            let fresh = self.writes[..i]
                .iter()
                .all(|w| w.unit != writes.unit && w.word != writes.word);
            if !plain || !fresh {
                return Err(MachineError::Units);
            }
            let places = [
                Some(writes.decimals),
                writes.speed_decimals,
                writes.feed_decimals,
            ];
            if places.into_iter().flatten().any(|p| p > MAX_DECIMALS) {
                return Err(MachineError::Decimals);
            }
        }
        let held = self.start.iter().any(|line| line.contains(UNITS_BLANK));
        if !self.writes.is_empty() && !held {
            return Err(MachineError::Units);
        }
        Ok(())
    }

    /// The lines every program begins with, in one of the machine's
    /// units: its word where a line holds `{units}`.
    pub(crate) fn start_in(&self, writes: &Writes) -> Vec<String> {
        self.start
            .iter()
            .map(|line| line.replace(UNITS_BLANK, &writes.word))
            .collect()
    }

    /// The unit a program is written in when this one is asked for: this
    /// one when the machine states it, and the first it states when not.
    /// `None` on a machine that states no units.
    pub fn writes_in(&self, asked: Unit) -> Option<&Writes> {
        let stated = self.writes.iter().find(|w| w.unit == asked);
        stated.or(self.writes.first())
    }

    /// How many lines the lines that stop a tool end with that the lines
    /// that ready one begin with, the most there are: those written once
    /// between two paths of one setup.
    pub(crate) fn shared(&self) -> usize {
        let most = self.stop.len().min(self.ready.len());
        (0..=most)
            .rev()
            .find(|n| self.stop[self.stop.len() - n..] == self.ready[..*n])
            .unwrap_or(0)
    }

    /// Whether a line begins with a word that moves the tool, chooses
    /// the plane arcs lie in, or switches how a feed is given.
    pub(crate) fn moves(&self, line: &str) -> bool {
        let first = line.split(' ').next().unwrap_or("");
        first == self.rapid
            || first == self.feed
            || self.round(first).is_some()
            || self.selects(line).is_some()
            || self.switches(line).is_some()
    }

    /// Whether a line switches the feed to inverse time, `Some(true)`,
    /// or back to a length a minute, `Some(false)`.
    pub(crate) fn switches(&self, line: &str) -> Option<bool> {
        self.turning.as_ref()?.switches(line)
    }

    /// Whether a word begins an arc, and if so whether a clockwise one.
    pub(crate) fn round(&self, word: &str) -> Option<bool> {
        let arcs = self.arcs.as_ref()?;
        if word == arcs.clockwise {
            Some(true)
        } else if word == arcs.counter {
            Some(false)
        } else {
            None
        }
    }

    /// Which plane a line makes the one arcs lie in, if it is such a
    /// line.
    pub(crate) fn selects(&self, line: &str) -> Option<usize> {
        let planes = &self.arcs.as_ref()?.planes;
        planes
            .iter()
            .position(|p| p.select.as_deref() == Some(line))
    }

    /// A length or an angle as it reads once written: the nearest the
    /// table's decimal places show.
    pub(crate) fn written(&self, v: f64) -> f64 {
        self.number(v).parse().unwrap_or(v)
    }

    /// A length or an angle as it is written: snapped, then cut to the
    /// table's decimal places. Nothing is never written with a sign.
    pub(crate) fn number(&self, v: f64) -> String {
        with_places(self.decimals, v)
    }

    /// A spindle's speed as it is written.
    pub(crate) fn speed_number(&self, v: f64) -> String {
        with_places(self.speed_places(), v)
    }

    /// A feed as it is written.
    pub(crate) fn feed_number(&self, v: f64) -> String {
        with_places(self.feed_places(), v)
    }

    /// Decimal places a spindle's speed is written with.
    fn speed_places(&self) -> usize {
        self.speed_decimals.unwrap_or(self.decimals)
    }

    /// Decimal places a feed is written with.
    fn feed_places(&self) -> usize {
        self.feed_decimals.unwrap_or(self.decimals)
    }

    /// Half of the least step a written length or angle can show.
    pub(crate) fn half_step(&self) -> f64 {
        half_step(self.decimals)
    }

    /// Half of the least step a written speed can show.
    pub(crate) fn half_speed_step(&self) -> f64 {
        half_step(self.speed_places())
    }

    /// Half of the least step a written feed can show.
    pub(crate) fn half_feed_step(&self) -> f64 {
        half_step(self.feed_places())
    }
}

/// A number as it is written with so many decimal places: snapped, then
/// cut to them. Nothing is never written with a sign.
pub(crate) fn with_places(places: usize, v: f64) -> String {
    bedev_math::said(v, places)
}

/// Half of the least step a number written with so many decimal places
/// can show.
fn half_step(places: usize) -> f64 {
    (0..places).fold(0.5, |half, _| half / 10.0)
}

impl Arcs {
    /// Whether arcs can be written this way and read back, on a machine
    /// whose slides have these words.
    fn check(&self, slides: &[&str]) -> Result<(), MachineError> {
        if !(self.within.is_finite() && self.within > 0.0) {
            return Err(MachineError::ArcWithin);
        }
        if self
            .ends
            .is_some_and(|ends| !(ends.is_finite() && ends >= 0.0))
        {
            return Err(MachineError::ArcEnds);
        }
        if !(self.largest > 0.0 && self.largest <= 360.0) {
            return Err(MachineError::ArcLargest);
        }
        for (i, plane) in self.planes.iter().enumerate() {
            let [a, b] = &plane.slides;
            let is_slide = |word: &String| slides.contains(&word.as_str());
            let same = |other: &ArcPlane| {
                let [c, d] = &other.slides;
                (a == c && b == d) || (a == d && b == c)
            };
            if a == b || !is_slide(a) || !is_slide(b) || self.planes[..i].iter().any(same) {
                return Err(MachineError::ArcPlane(a.clone(), b.clone()));
            }
        }
        // With no line to choose it, a plane is the only one.
        let unchosen = self.planes.iter().any(|p| p.select.is_none());
        if self.planes.is_empty() || (unchosen && self.planes.len() > 1) {
            return Err(MachineError::ArcPlanes);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{arc_words, words};

    #[test]
    fn a_number_is_cut_to_the_tables_places_and_nothing_has_no_sign() {
        let w = words();
        assert_eq!(w.number(12.5), "12.500");
        assert_eq!(w.number(-0.5626), "-0.563");
        assert_eq!(w.number(-0.0004), "0.000");
        assert_eq!(w.number(-0.0), "0.000");
        assert_eq!(w.number(0.1 + 0.2), "0.300");
        // Noise in the last bit does not choose the last place.
        assert_eq!(w.number(-0.5625 + 1e-15), w.number(-0.5625 - 1e-15));
        let mut whole = words();
        whole.decimals = 0;
        assert_eq!(whole.number(-0.2), "0");
        assert_eq!(whole.number(3000.0), "3000");
    }

    #[test]
    fn a_line_is_cut_into_its_text_and_its_blanks() {
        assert_eq!(
            pieces("M06 T{tool}"),
            Some(vec![
                Piece::Text("M06 T".to_string()),
                Piece::Blank(Blank::Tool)
            ])
        );
        assert_eq!(pieces("{offset}"), Some(vec![Piece::Blank(Blank::Offset)]));
        assert_eq!(pieces("M30"), Some(vec![Piece::Text("M30".to_string())]));
        assert_eq!(pieces("T{tool}{speed}"), None);
        assert_eq!(pieces("T{depth}"), None);
        assert_eq!(pieces("T{tool"), None);
        assert_eq!(pieces("T}tool{"), None);
    }

    #[test]
    fn the_lines_shared_are_the_most_that_end_the_stop_and_begin_the_ready() {
        let shared = |stop: &[&str], ready: &[&str]| {
            let mut w = words();
            w.stop = stop.iter().map(|l| l.to_string()).collect();
            w.ready = ready.iter().map(|l| l.to_string()).collect();
            w.shared()
        };
        assert_eq!(words().shared(), 1);
        assert_eq!(shared(&["M05", "A", "B"], &["A", "B", "T{tool}"]), 2);
        assert_eq!(shared(&["M05", "B", "A"], &["A", "B", "T{tool}"]), 1);
        assert_eq!(shared(&["A", "M05"], &["A", "T{tool}"]), 0);
        assert_eq!(shared(&["M05"], &["T{tool}"]), 0);
        assert_eq!(shared(&[], &["T{tool}"]), 0);
    }

    #[test]
    fn a_table_that_could_not_be_read_back_is_refused() {
        let with = |change: fn(&mut Words)| {
            let mut w = words();
            change(&mut w);
            w.check(&["X", "Y", "Z"], &["X", "Y", "Z"])
        };
        assert_eq!(with(|_| {}), Ok(()));
        assert_eq!(with(|w| w.decimals = 10), Err(MachineError::Decimals));
        assert_eq!(
            with(|w| w.feed_rate = "F1".to_string()),
            Err(MachineError::Word("F1".to_string()))
        );
        assert_eq!(
            with(|w| w.feed_rate = "XF".to_string()),
            Err(MachineError::Words("X".to_string(), "XF".to_string()))
        );
        assert_eq!(
            with(|w| w.feed = "G00".to_string()),
            Err(MachineError::Words("G00".to_string(), "G00".to_string()))
        );
        assert_eq!(with(|w| w.offsets.clear()), Err(MachineError::Offsets));
        assert_eq!(
            with(|w| w.offsets[2] = "G54".to_string()),
            Err(MachineError::Offsets)
        );
        assert_eq!(
            with(|w| w.stop[2] = "G00 Z100".to_string()),
            Err(MachineError::LineMoves("G00 Z100".to_string()))
        );
        assert_eq!(
            with(|w| w.end[0] = "M30 {tool}".to_string()),
            Err(MachineError::Blank("M30 {tool}".to_string()))
        );
        assert_eq!(
            with(|w| w.ready[3] = "M03".to_string()),
            Err(MachineError::Missing("speed"))
        );
        assert_eq!(with(|w| w.setup_change = vec!["M00".to_string()]), Ok(()));
        assert_eq!(
            with(|w| w.setup_change = vec!["M30".to_string()]),
            Err(MachineError::SetupChange("M30".to_string()))
        );
        assert_eq!(
            with(|w| w.setup_change = vec!["G53 G00 Z0".to_string()]),
            Err(MachineError::SetupChange("G53 G00 Z0".to_string()))
        );
        // What follows a stop that ends as the next ready begins is the
        // rest of the ready.
        assert_eq!(
            with(|w| w.setup_change = vec!["M06 T{tool}".to_string()]),
            Err(MachineError::SetupChange("M06 T{tool}".to_string()))
        );
        assert_eq!(
            with(|w| w.setup_change = vec!["G00 X0".to_string()]),
            Err(MachineError::LineMoves("G00 X0".to_string()))
        );
        assert_eq!(
            with(|w| w.setup_change = vec!["M00 T{tool}".to_string()]),
            Err(MachineError::Blank("M00 T{tool}".to_string()))
        );
    }

    #[test]
    fn words_for_arcs_that_could_not_be_read_back_are_refused() {
        let with = |change: fn(&mut Arcs)| {
            let mut w = arc_words();
            if let Some(arcs) = &mut w.arcs {
                change(arcs);
            }
            w.check(&["X", "Y", "Z", "A"], &["X", "Y", "Z"])
        };
        let words = |a: &str, b: &str| Err(MachineError::Words(a.to_string(), b.to_string()));
        assert_eq!(with(|_| {}), Ok(()));
        assert_eq!(with(|a| a.within = 0.0), Err(MachineError::ArcWithin));
        assert_eq!(with(|a| a.within = f64::NAN), Err(MachineError::ArcWithin));
        assert_eq!(with(|a| a.ends = Some(0.0)), Ok(()));
        assert_eq!(with(|a| a.ends = Some(-0.001)), Err(MachineError::ArcEnds));
        assert_eq!(
            with(|a| a.ends = Some(f64::NAN)),
            Err(MachineError::ArcEnds)
        );
        assert_eq!(with(|a| a.largest = 0.0), Err(MachineError::ArcLargest));
        assert_eq!(with(|a| a.largest = 360.5), Err(MachineError::ArcLargest));
        assert_eq!(with(|a| a.counter = "G02".to_string()), words("G02", "G02"));
        assert_eq!(
            with(|a| a.clockwise = "G01".to_string()),
            words("G01", "G01")
        );
        assert_eq!(
            with(|a| a.clockwise = String::new()),
            Err(MachineError::Word(String::new()))
        );
        assert_eq!(
            with(|a| a.planes[1].select = Some("G17".to_string())),
            words("G17", "G17")
        );
        assert_eq!(
            with(|a| a.planes[1].select = Some("G03".to_string())),
            words("G03", "G03")
        );
        assert_eq!(
            with(|a| a.planes[2].select = None),
            Err(MachineError::ArcPlanes)
        );
        assert_eq!(with(|a| a.planes.clear()), Err(MachineError::ArcPlanes));
        let plane = |a: &str, b: &str| Err(MachineError::ArcPlane(a.to_string(), b.to_string()));
        assert_eq!(
            with(|a| a.planes[0].slides[1] = "A".to_string()),
            plane("X", "A")
        );
        assert_eq!(
            with(|a| a.planes[0].slides[1] = "X".to_string()),
            plane("X", "X")
        );
        assert_eq!(
            with(|a| a.planes[1].slides = ["Y".to_string(), "X".to_string()]),
            plane("Y", "X")
        );
        fn centre(a: &mut Arcs, words: [&str; 2]) {
            a.planes[0].centre = Centre::FromStart(words.map(str::to_string));
        }
        assert_eq!(with(|a| centre(a, ["I", "I"])), words("I", "I"));
        assert_eq!(with(|a| centre(a, ["I", "X"])), words("X", "X"));
        assert_eq!(with(|a| centre(a, ["I", "FJ"])), words("F", "FJ"));
        assert_eq!(
            with(|a| centre(a, ["I", "J2"])),
            Err(MachineError::Word("J2".to_string()))
        );
        // A line of the table may not be one that chooses a plane.
        let mut w = arc_words();
        w.start[2] = "G17".to_string();
        assert_eq!(
            w.check(&["X", "Y", "Z"], &["X", "Y", "Z"]),
            Err(MachineError::LineMoves("G17".to_string()))
        );
    }
}
