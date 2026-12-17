//! Changing a project's text: one value written anew, or one statement's
//! lines moved. Everything else stays byte for byte, and a change whose
//! result does not read is refused.

use std::fmt;
use std::ops::Range;

use crate::read::placed;
use crate::{Placed, Project, ProjectError};

/// Which value of a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot<'a> {
    /// The kind word before the bracket.
    Kind,
    /// What a statement with no bracket says after its first word.
    Value,
    /// The value of the field with this name.
    Field(&'a str),
    /// The row at this place among the statement's rows, from nothing.
    Row(usize),
}

/// Why a project's text was not changed.
#[derive(Debug, Clone, PartialEq)]
pub enum EditError {
    /// The text has no statement at this place.
    NoStatement(usize),
    /// The statement has no such value.
    NoSpot,
    /// The new text would not stand as that one value: it is empty where
    /// a row is, begins or ends with a space, or holds a comma, a
    /// bracket, a comment or a line end.
    NotOneValue,
    /// The text does not read, before the change or after it.
    Read(ProjectError),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::NoStatement(at) => write!(f, "the project has no statement {at}"),
            EditError::NoSpot => write!(f, "the statement has no such value"),
            EditError::NotOneValue => write!(f, "that is not written as one value"),
            EditError::Read(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for EditError {}

/// The bytes a statement's value stands on.
fn spot_at(placed: &Placed, spot: Spot<'_>) -> Option<Range<usize>> {
    let value = match spot {
        Spot::Kind => placed.kind.as_ref(),
        Spot::Value => placed.value.as_ref(),
        Spot::Field(name) => placed
            .fields
            .iter()
            .find(|f| f.name == name)
            .map(|f| &f.value),
        Spot::Row(at) => placed.rows.get(at),
    };
    value.map(|v| v.at.clone())
}

/// A project's statements as its text is cut, whether or not they read.
fn cut(text: &str) -> Result<Vec<Placed>, EditError> {
    match placed(text) {
        Ok(found) => Ok(found.into_iter().map(|(_, at)| at).collect()),
        Err(e) => Err(EditError::Read(e)),
    }
}

/// A project's text with one value of one statement written anew.
/// `statement` is its place in [`Project::statements`]. The text that
/// comes back differs from the text given only on the bytes the value
/// stood on, and it reads.
pub fn set(text: &str, statement: usize, spot: Spot<'_>, value: &str) -> Result<String, EditError> {
    let before = cut(text)?;
    let placed = before
        .get(statement)
        .ok_or(EditError::NoStatement(statement))?;
    let at = spot_at(placed, spot).ok_or(EditError::NoSpot)?;
    let mut out = String::with_capacity(text.len() - at.len() + value.len());
    out.push_str(&text[..at.start]);
    out.push_str(value);
    out.push_str(&text[at.end..]);
    // The new text is one value only if cutting the result finds it
    // whole in the same place, among as many statements.
    let after = cut(&out)?;
    let stands = after.len() == before.len()
        && spot_at(&after[statement], spot) == Some(at.start..at.start + value.len());
    if !stands {
        return Err(EditError::NotOneValue);
    }
    Project::read(&out).map_err(EditError::Read)?;
    Ok(out)
}

/// A line's text and the line end after it.
fn ended(line: &str) -> (&str, &str) {
    let end = if line.ends_with("\r\n") {
        2
    } else if line.ends_with('\n') {
        1
    } else {
        0
    };
    line.split_at(line.len() - end)
}

/// A project's text with one statement's lines moved to stand just above
/// another statement's first line, or after the text's last line when
/// `before` is nothing. Both are places in [`Project::statements`]. Only
/// the statement's own lines move, each with its line end: a comment
/// above it stays where it is. A statement moved before itself gives the
/// text back. The text ends with a line end only if it did.
pub fn move_before(
    text: &str,
    statement: usize,
    before: Option<usize>,
) -> Result<String, EditError> {
    let placed = cut(text)?;
    let moved = placed
        .get(statement)
        .ok_or(EditError::NoStatement(statement))?;
    let mut lines: Vec<(&str, &str)> = text.split_inclusive('\n').map(ended).collect();
    let (from, to) = (moved.first - 1, moved.last);
    let target = match before {
        None => lines.len(),
        Some(at) => placed.get(at).ok_or(EditError::NoStatement(at))?.first - 1,
    };
    if target < from {
        lines[target..to].rotate_right(to - from);
    } else if target > to {
        lines[from..target].rotate_left(to - from);
    }
    // A last line with no line end that is no longer last takes the line
    // end of the line that now is.
    let last = lines.len() - 1;
    if let Some(open) = lines[..last].iter().position(|(_, end)| end.is_empty()) {
        lines[open].1 = std::mem::take(&mut lines[last].1);
    }
    let out: String = lines.iter().flat_map(|(line, end)| [*line, *end]).collect();
    Project::read(&out).map_err(EditError::Read)?;
    Ok(out)
}
