//! The table of words a machine's control reads.

use bedev_math::snap;

use crate::MachineError;

/// The most decimal places a number is written with.
const MAX_DECIMALS: usize = 9;

/// The words of one machine's control, and the lines its programs are
/// framed with.
///
/// The lines that ready a tool may hold three blanks, each filled when a
/// program is written: `{tool}` with the tool's number, `{speed}` with
/// the spindle's speed and `{offset}` with one of the work offset words.
/// No other line holds a blank.
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    /// Decimal places every length, feed and speed is written with.
    pub decimals: usize,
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
    /// The lines that stop the spindle and the coolant and take the tool
    /// clear, after each path.
    pub stop: Vec<String>,
    /// The lines every program ends with.
    pub end: Vec<String>,
}

/// A blank in a line that readies a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blank {
    Tool,
    Speed,
    Offset,
}

impl Blank {
    const ALL: [Blank; 3] = [Blank::Tool, Blank::Speed, Blank::Offset];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Blank::Tool => "tool",
            Blank::Speed => "speed",
            Blank::Offset => "offset",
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
    pub(crate) fn check(&self, joints: &[&str]) -> Result<(), MachineError> {
        if self.decimals > MAX_DECIMALS {
            return Err(MachineError::Decimals);
        }
        // The words that are followed by a number on a line that moves.
        let mut valued: Vec<&str> = joints.to_vec();
        valued.push(&self.feed_rate);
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
        // The words that begin a line that moves are told apart whole.
        for word in [&self.rapid, &self.feed] {
            if word.is_empty() || word.contains(char::is_whitespace) {
                return Err(MachineError::Word(word.clone()));
            }
        }
        if self.rapid == self.feed {
            return Err(MachineError::Words(self.rapid.clone(), self.feed.clone()));
        }
        let distinct = |i: usize| !self.offsets[..i].contains(&self.offsets[i]);
        if self.offsets.is_empty()
            || !(0..self.offsets.len()).all(|i| !self.offsets[i].is_empty() && distinct(i))
        {
            return Err(MachineError::Offsets);
        }
        let mut said = Vec::new();
        for (lines, blanks) in [
            (&self.start, false),
            (&self.ready, true),
            (&self.coolant, false),
            (&self.stop, false),
            (&self.end, false),
        ] {
            for line in lines {
                if self.moves(line) {
                    return Err(MachineError::LineMoves(line.clone()));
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
        match Blank::ALL.into_iter().find(|b| !said.contains(b)) {
            Some(blank) => Err(MachineError::Missing(blank.name())),
            None => Ok(()),
        }
    }

    /// Whether a line begins with a word that moves the tool.
    pub(crate) fn moves(&self, line: &str) -> bool {
        let first = line.split(' ').next().unwrap_or("");
        first == self.rapid || first == self.feed
    }

    /// A number as it is written: snapped, then cut to the table's
    /// decimal places. Nothing is never written with a sign.
    pub(crate) fn number(&self, v: f64) -> String {
        let text = format!("{:.*}", self.decimals, snap(v));
        match text.strip_prefix('-') {
            Some(digits) if digits.chars().all(|c| c == '0' || c == '.') => digits.to_string(),
            _ => text,
        }
    }

    /// Half of the least step a written number can show.
    pub(crate) fn half_step(&self) -> f64 {
        (0..self.decimals).fold(0.5, |half, _| half / 10.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::words;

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
    fn a_table_that_could_not_be_read_back_is_refused() {
        let with = |change: fn(&mut Words)| {
            let mut w = words();
            change(&mut w);
            w.check(&["X", "Y", "Z"])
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
    }
}
