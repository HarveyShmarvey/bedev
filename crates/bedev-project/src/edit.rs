//! Changing a project's text: one value written anew, a field, a row or
//! a statement put in or taken out, several fields of one statement
//! written at once, or one statement's lines moved.
//! Everything else stays byte for byte, and a change whose result does
//! not read is refused, by the line of the text before the change: the
//! text that is still in the file.
//!
//! A text that holds old words is first written with the words that took
//! their place, so what a change gives holds none: each change begins by
//! asking [`modern`] for the text it is made to.
//!
//! What is in a bracket is its items: its fields and its rows, in the
//! order they are written. Two items are on one line when no line end
//! stands between them.

use std::fmt;
use std::ops::Range;

use crate::read::{modern, placed};
use crate::text::{statements, Body, Statement};
use crate::{Line, Placed, Project, ProjectError};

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
    /// The statement has no bracket for a field or a row to stand in.
    NoBracket,
    /// The new text would not stand as one statement on lines of its
    /// own.
    NotOneStatement,
    /// The text does not read, before the change or after it. Either
    /// way the line is one of the text before the change: what stood
    /// below lines the change took out or put in is named by where it
    /// stood, and what the change itself wrote by the line it was put
    /// at.
    Read(ProjectError),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::NoStatement(at) => write!(f, "the project has no statement {at}"),
            EditError::NoSpot => write!(f, "the statement has no such value"),
            EditError::NotOneValue => write!(f, "that is not written as one value"),
            EditError::NoBracket => write!(f, "the statement has no bracket"),
            EditError::NotOneStatement => write!(f, "that is not written as one statement"),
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

/// For each line of a text after a change, the line of the text before
/// it that it stands for, both from one.
struct Lines {
    /// The line before, for each line after in order.
    before: Vec<usize>,
    /// How many lines the text before has.
    count: usize,
}

impl Lines {
    /// The lines of `after`, which is `before` with these pieces of it
    /// replaced, as [`changed`] replaces them. A line stands for the
    /// line its first byte stood on, and a line that begins in what a
    /// change put in for the line that change was put at.
    fn of(before: &str, changes: &[(Range<usize>, String)], after: &str) -> Lines {
        let mut changes: Vec<&(Range<usize>, String)> = changes.iter().collect();
        changes.sort_by_key(|(at, _)| at.start);
        let count = before.split_inclusive('\n').count();
        let line_at = |byte: usize| {
            let above = before.as_bytes()[..byte].iter().filter(|&&b| b == b'\n');
            (above.count() + 1).min(count.max(1))
        };
        let mut lines = Vec::new();
        let mut begins = 0;
        for line in after.split_inclusive('\n') {
            // Where this line's first byte stood, the changes above it
            // undone.
            let mut within = None;
            // How much longer the changes above it made the text.
            let mut grown = 0isize;
            for (at, new) in &changes {
                let put = at.start.saturating_add_signed(grown);
                if begins < put {
                    break;
                }
                if begins < put + new.len() {
                    within = Some(at.start);
                    break;
                }
                grown += new.len() as isize - at.len() as isize;
            }
            let stood = within.unwrap_or(begins.saturating_add_signed(-grown));
            lines.push(line_at(stood));
            begins += line.len();
        }
        Lines {
            before: lines,
            count,
        }
    }

    /// The lines of a text after two changes, one made to what the
    /// other gave.
    fn then(&self, next: &Lines) -> Lines {
        Lines {
            before: next.before.iter().map(|&line| self.line(line)).collect(),
            count: self.count,
        }
    }

    /// The line before that a line after stands for. A line past the
    /// text's last is as far past the last line before.
    fn line(&self, after: usize) -> usize {
        match after.checked_sub(1) {
            None => 0,
            Some(at) => match self.before.get(at) {
                Some(&line) => line,
                None => self.count + (after - self.before.len()),
            },
        }
    }

    /// Why the text after a change does not read, by the lines of the
    /// text before it.
    fn named(&self, mut e: ProjectError) -> EditError {
        e.line = self.line(e.line);
        if let crate::Fault::Open { by: Some(by) } = &mut e.fault {
            *by = self.line(*by);
        }
        EditError::Read(e)
    }

    /// The statements of the text after a change as it is cut, whether
    /// or not they read.
    fn cut(&self, after: &str) -> Result<Vec<Placed>, EditError> {
        match placed(after) {
            Ok(found) => Ok(found.into_iter().map(|(_, at)| at).collect()),
            Err(e) => Err(self.named(e)),
        }
    }

    /// The text after a change, if it reads.
    fn reads(&self, after: String) -> Result<String, EditError> {
        Project::read(&after).map_err(|e| self.named(e))?;
        Ok(after)
    }
}

/// A project's text with one value of one statement written anew.
/// `statement` is its place in [`Project::statements`]. The text that
/// comes back differs from the text given only on the bytes the value
/// stood on, and it reads.
pub fn set(text: &str, statement: usize, spot: Spot<'_>, value: &str) -> Result<String, EditError> {
    let text = &modern(text);
    let (out, lines) = written(text, statement, spot, value)?;
    lines.reads(out)
}

/// A project's text with one value of one statement written anew, as
/// [`set`] writes it, whether or not the result reads.
fn written(
    text: &str,
    statement: usize,
    spot: Spot<'_>,
    value: &str,
) -> Result<(String, Lines), EditError> {
    let before = cut(text)?;
    let placed = before
        .get(statement)
        .ok_or(EditError::NoStatement(statement))?;
    let at = spot_at(placed, spot).ok_or(EditError::NoSpot)?;
    let changes = [(at.clone(), value.to_string())];
    let out = changed(text, changes.to_vec());
    let lines = Lines::of(text, &changes, &out);
    // The new text is one value only if cutting the result finds it
    // whole in the same place, among as many statements.
    let after = lines.cut(&out)?;
    let stands = after.len() == before.len()
        && spot_at(&after[statement], spot) == Some(at.start..at.start + value.len());
    if !stands {
        return Err(EditError::NotOneValue);
    }
    Ok((out, lines))
}

/// Whether this, written as the value of a field, stands as that one
/// value: the text is cut with it whole where it was put. What a field
/// holds is not asked, and every field's value stands alike.
pub fn is_value(typed: &str) -> bool {
    const BEFORE: &str = "stock Box(w=";
    let text = format!("{BEFORE}{typed})\n");
    let Ok([statement]) = <[Statement; 1]>::try_from(statements(&text).unwrap_or_default()) else {
        return false;
    };
    let Some(body) = &statement.body else {
        return false;
    };
    let at = BEFORE.len()..BEFORE.len() + typed.len();
    body.rows.is_empty() && body.fields().map(|(_, _, at)| at).eq([at])
}

/// Whether this, written as a row of a bracket, stands as that one row:
/// the text is cut with it whole where it was put. What a row holds is
/// not asked.
pub fn is_row(typed: &str) -> bool {
    const BEFORE: &str = "curve C Loop(";
    let text = format!("{BEFORE}{typed})\n");
    let Ok([statement]) = <[Statement; 1]>::try_from(statements(&text).unwrap_or_default()) else {
        return false;
    };
    let Some(body) = &statement.body else {
        return false;
    };
    let at = BEFORE.len()..BEFORE.len() + typed.len();
    body.fields().next().is_none() && body.rows.iter().map(|row| row.at.clone()).eq([at])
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
    let text = &modern(text);
    let placed = cut(text)?;
    let target = match before {
        None => text.split_inclusive('\n').count(),
        Some(at) => placed.get(at).ok_or(EditError::NoStatement(at))?.first - 1,
    };
    moved(text, &placed, statement, target)
}

/// A project's text with one statement's lines moved to stand just below
/// another statement's last line. Both are places in
/// [`Project::statements`]. Only the statement's own lines move, each
/// with its line end, so a comment that stands over the statement below
/// stays over it. A statement moved after itself gives the text back. The
/// text ends with a line end only if it did.
pub fn move_after(text: &str, statement: usize, after: usize) -> Result<String, EditError> {
    let text = &modern(text);
    let placed = cut(text)?;
    let target = placed.get(after).ok_or(EditError::NoStatement(after))?.last;
    moved(text, &placed, statement, target)
}

/// The text with one statement's lines moved to stand just above the
/// line at `target`, counted from nothing, or after the last line when
/// `target` is how many lines there are.
fn moved(
    text: &str,
    placed: &[Placed],
    statement: usize,
    target: usize,
) -> Result<String, EditError> {
    let moved = placed
        .get(statement)
        .ok_or(EditError::NoStatement(statement))?;
    let mut lines: Vec<(&str, &str)> = text.split_inclusive('\n').map(ended).collect();
    // The line each stood on, moved with it.
    let mut stood: Vec<usize> = (1..=lines.len()).collect();
    let (from, to) = (moved.first - 1, moved.last);
    if target < from {
        lines[target..to].rotate_right(to - from);
        stood[target..to].rotate_right(to - from);
    } else if target > to {
        lines[from..target].rotate_left(to - from);
        stood[from..target].rotate_left(to - from);
    }
    // A last line with no line end that is no longer last takes the line
    // end of the line that now is.
    let last = lines.len() - 1;
    if let Some(open) = lines[..last].iter().position(|(_, end)| end.is_empty()) {
        lines[open].1 = std::mem::take(&mut lines[last].1);
    }
    let out: String = lines.iter().flat_map(|(line, end)| [*line, *end]).collect();
    let count = stood.len();
    Lines {
        before: stood,
        count,
    }
    .reads(out)
}

/// A project's statements as its text is cut, each with what its bracket
/// holds, whether or not they read.
fn cut_whole(text: &str) -> Result<Vec<(Statement, Placed)>, EditError> {
    placed(text).map_err(EditError::Read)
}

/// The statement at a place among a text's statements, and its bracket.
fn bracket(found: &[(Statement, Placed)], statement: usize) -> Result<&Body, EditError> {
    let (cut, _) = found
        .get(statement)
        .ok_or(EditError::NoStatement(statement))?;
    cut.body.as_ref().ok_or(EditError::NoBracket)
}

/// The line a byte of a text stands on: where it begins, where what is
/// written on it ends, and where its line end ends.
fn line_of(text: &str, at: usize) -> (usize, usize, usize) {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i + 1);
    let (written, _) = ended(&text[start..end]);
    (start, start + written.len(), end)
}

/// Whether no line end stands between two bytes of a text.
fn one_line(text: &str, from: usize, to: usize) -> bool {
    !text[from..to].contains('\n')
}

/// A text with pieces of it put in and taken out. Each change is the
/// bytes it replaces and what it puts there, and no two overlap.
fn changed(text: &str, mut changes: Vec<(Range<usize>, String)>) -> String {
    changes.sort_by_key(|(at, _)| at.start);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, new) in &changes {
        out.push_str(&text[from..at.start]);
        out.push_str(new);
        from = at.end;
    }
    out.push_str(&text[from..]);
    out
}

/// What a statement's fields and rows are, without where they stand.
fn said(placed: &Placed) -> (Vec<(&str, &str)>, Vec<&str>) {
    let fields = placed
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.text.as_str()))
        .collect();
    let rows = placed.rows.iter().map(|r| r.text.as_str()).collect();
    (fields, rows)
}

/// A text with these changes made to it, and its lines, if its
/// statement now says what it was meant to. `wanted` is given what the
/// statement said before the change and makes of it what it should say
/// after.
fn stands<'a>(
    text: &str,
    changes: Vec<(Range<usize>, String)>,
    before: &'a [(Statement, Placed)],
    statement: usize,
    wanted: impl FnOnce(&mut Vec<(&'a str, &'a str)>, &mut Vec<&'a str>),
) -> Result<(String, Lines), EditError> {
    let out = changed(text, changes.clone());
    let lines = Lines::of(text, &changes, &out);
    let after = lines.cut(&out)?;
    let (mut fields, mut rows) = said(&before[statement].1);
    wanted(&mut fields, &mut rows);
    if after.len() != before.len() || said(&after[statement]) != (fields, rows) {
        return Err(EditError::NotOneValue);
    }
    Ok((out, lines))
}

/// What separates two items that stand on one line, as the bracket
/// already writes it between the item at `upto` and the nearest pair
/// before it that stand on one line with only a comma between them.
/// A comma and a space where it has no such pair.
fn separator<'a>(text: &'a str, items: &[(Range<usize>, bool)], upto: usize) -> &'a str {
    (1..=upto.min(items.len().saturating_sub(1)))
        .rev()
        .map(|i| &text[items[i - 1].0.end..items[i].0.start])
        .find(|between| !between.contains('\n') && between.trim() == ",")
        .unwrap_or(", ")
}

/// The changes that take one item out of a bracket, with what separated
/// it from its neighbours.
///
/// An item with another before it on its line goes with what stands
/// between the two. Otherwise one with another after it on its line goes
/// with what stands between those. An item alone on its line goes with
/// the comma after it, and if nothing else is written on the line, not a
/// bracket and not a comment, the line goes too, with its line end. When
/// an item alone on its line was the bracket's last and had no comma
/// after it, the comma after the item before it goes as well.
fn without(text: &str, body: &Body, at: usize) -> Vec<(Range<usize>, String)> {
    let items = body.items();
    let item = items[at].0.clone();
    let before = at.checked_sub(1).map(|i| items[i].0.clone());
    let after = items.get(at + 1).map(|(next, _)| next.clone());
    let take = |range: Range<usize>| (range, String::new());
    if let Some(before) = before.clone().filter(|b| one_line(text, b.end, item.start)) {
        return vec![take(before.end..item.end)];
    }
    if let Some(after) = after.clone().filter(|a| one_line(text, item.end, a.start)) {
        return vec![take(item.start..after.start)];
    }
    let (start, written, end) = line_of(text, item.start);
    let gone = comma_after(text, item.end).unwrap_or(item.end);
    let whole = text[start..item.start].trim().is_empty() && text[gone..written].trim().is_empty();
    let mut changes = if whole {
        vec![take(start..end)]
    } else {
        vec![take(item.start..gone)]
    };
    if let (Some(before), None, true) = (before, after, gone == item.end) {
        if let Some(comma) = comma_after(text, before.end) {
            changes.push(take(before.end..comma));
        }
    }
    changes
}

/// Where the comma that follows an item ends, if one follows it on its
/// line with nothing but spaces between. `from` is where the item ends.
fn comma_after(text: &str, from: usize) -> Option<usize> {
    let tail = &text[from..];
    let spaces = tail.len() - tail.trim_start_matches([' ', '\t']).len();
    tail[spaces..].starts_with(',').then_some(from + spaces + 1)
}

/// A project's text with a field, `name=value`, put into a statement's
/// bracket. `statement` is its place in [`Project::statements`].
///
/// The field is written straight after the statement's last field, on
/// that field's line, whichever line of the statement that is, so it
/// stands before a comment on that line and before any rows that follow
/// the fields. Before it comes what the statement already writes between
/// two fields on one line: the nearest such pair above is copied, spaces
/// and all, and a comma and a space are written where there is none. A
/// bracket with no field has the new one straight after it opens.
///
/// Refused when the statement has no bracket, when it has the field
/// already, when the name and value would not stand as one field, and
/// when the result does not read.
pub fn insert_field(
    text: &str,
    statement: usize,
    name: &str,
    value: &str,
) -> Result<String, EditError> {
    let text = &modern(text);
    let (out, lines) = put(text, statement, name, value)?;
    lines.reads(out)
}

/// A project's text with a field put into a statement's bracket, as
/// [`insert_field`] puts it, whether or not the result reads.
fn put(
    text: &str,
    statement: usize,
    name: &str,
    value: &str,
) -> Result<(String, Lines), EditError> {
    let before = cut_whole(text)?;
    let body = bracket(&before, statement)?;
    let items = body.items();
    let field = format!("{name}={value}");
    let last = items.iter().rposition(|(_, row)| !row);
    let change = match last {
        Some(last) => {
            let at = items[last].0.end;
            (at..at, format!("{}{field}", separator(text, &items, last)))
        }
        None => {
            // Rows on the line the bracket opens on come after it.
            let follows = items
                .first()
                .is_some_and(|(next, _)| one_line(text, body.open, next.start));
            let after = if follows { ", " } else { "" };
            (body.open..body.open, format!("{field}{after}"))
        }
    };
    stands(text, vec![change], &before, statement, |fields, _| {
        fields.push((name, value))
    })
}

/// A project's text with one field taken out of a statement's bracket,
/// with what separated it from its neighbours, as [`remove_row`] takes a
/// row out. `statement` is its place in [`Project::statements`].
///
/// A field put in by [`insert_field`] and taken out again gives the text
/// back. Refused when the statement has no such field, and when the
/// result does not read: a field the statement must have stays.
pub fn remove_field(text: &str, statement: usize, name: &str) -> Result<String, EditError> {
    let text = &modern(text);
    let (out, lines) = taken(text, statement, name)?;
    lines.reads(out)
}

/// A project's text with one field taken out of a statement's bracket,
/// as [`remove_field`] takes it out, whether or not the result reads.
fn taken(text: &str, statement: usize, name: &str) -> Result<(String, Lines), EditError> {
    let before = cut_whole(text)?;
    let body = bracket(&before, statement)?;
    let field = body.field_at(name).ok_or(EditError::NoSpot)?;
    let items = body.items();
    let at = items
        .iter()
        .position(|(item, _)| *item == field)
        .ok_or(EditError::NoSpot)?;
    stands(
        text,
        without(text, body, at),
        &before,
        statement,
        |fields, _| fields.retain(|(has, _)| *has != name),
    )
}

/// A project's text with a row put into a statement's bracket, to be the
/// row at `index` among its rows, from nothing. `statement` is its place
/// in [`Project::statements`].
///
/// A row put before one that stands alone on its line, with no other
/// item and no bracket, gets a line of its own above it, with that
/// line's indent and line end, and a comma after it if that row has one.
/// So does a row put after the last row when that one stands alone on
/// its line, below it. Otherwise the row is written on
/// the line of the row it goes before, or after the last row on its
/// line, with between them what that line already writes between two
/// items, or a comma and a space. In a bracket with no row it goes after
/// the last field, on its line.
///
/// Refused when the statement has no bracket, when `index` is more than
/// the rows it has, when the text would not stand as one row, and when
/// the result does not read.
pub fn insert_row(
    text: &str,
    statement: usize,
    index: usize,
    row: &str,
) -> Result<String, EditError> {
    let text = &modern(text);
    let before = cut_whole(text)?;
    let body = bracket(&before, statement)?;
    let items = body.items();
    let rows: Vec<usize> = (0..items.len()).filter(|&i| items[i].1).collect();
    if index > rows.len() {
        return Err(EditError::NoSpot);
    }
    // Whether an item has a line to itself: no other item on it and no
    // bracket.
    let alone = |at: usize| {
        let item = &items[at].0;
        let (start, _, end) = line_of(text, item.start);
        let apart = |other: Option<&(Range<usize>, bool)>| {
            other.is_none_or(|(o, _)| o.end <= start || o.start >= end)
        };
        apart(at.checked_sub(1).and_then(|i| items.get(i)))
            && apart(items.get(at + 1))
            && !(start..end).contains(&(body.open - 1))
            && !(start..end).contains(&body.close)
    };
    // A line of the row's own, like the line of the row that stands on
    // these bytes: its indent, its comma if it has one, its line end.
    let line_like = |like: &Range<usize>| {
        let (start, written, end) = line_of(text, like.start);
        let indent = &text[start..like.start];
        let comma = match comma_after(text, like.end) {
            Some(_) => ",",
            None => "",
        };
        let line = format!("{indent}{row}{comma}{}", &text[written..end]);
        (start, end, line)
    };
    let change = if let Some(&next) = rows.get(index) {
        let target = items[next].0.clone();
        let shares = next
            .checked_sub(1)
            .map(|i| items[i].0.clone())
            .filter(|b| one_line(text, b.end, target.start));
        if alone(next) {
            let (start, _, line) = line_like(&target);
            (start..start, line)
        } else if let Some(before) = shares {
            let between = &text[before.end..target.start];
            (before.end..before.end, format!("{between}{row}"))
        } else {
            let between = match items.get(next + 1) {
                Some((after, _)) if one_line(text, target.end, after.start) => {
                    &text[target.end..after.start]
                }
                _ => ", ",
            };
            (target.start..target.start, format!("{row}{between}"))
        }
    } else if let Some(&last) = rows.last() {
        let target = items[last].0.clone();
        if alone(last) {
            let (_, end, line) = line_like(&target);
            (end..end, line)
        } else {
            let between = match last.checked_sub(1).map(|i| items[i].0.clone()) {
                Some(before) if one_line(text, before.end, target.start) => {
                    &text[before.end..target.start]
                }
                _ => ", ",
            };
            (target.end..target.end, format!("{between}{row}"))
        }
    } else if let Some((field, _)) = items.last() {
        (field.end..field.end, format!(", {row}"))
    } else {
        (body.open..body.open, row.to_string())
    };
    let (out, lines) = stands(text, vec![change], &before, statement, |_, rows| {
        rows.insert(index, row)
    })?;
    lines.reads(out)
}

/// A project's text with the row at `index` among a statement's rows,
/// from nothing, taken out with what separated it from its neighbours.
/// `statement` is its place in [`Project::statements`].
///
/// A row with another item before it on its line goes with what stands
/// between the two. Otherwise one with another item after it on its line
/// goes with what stands between those. A row alone on its line goes
/// with the comma after it, and the line goes too, with its line end,
/// unless a bracket or a comment is written on it. When a row alone on
/// its line was the bracket's last item and had no comma after it, the
/// comma after the item before it goes as well. So no line is left
/// blank, and no comma is left with nothing after it that was not
/// written so.
///
/// A row put in by [`insert_row`] and taken out again gives the text
/// back. Refused when the statement has no such row, and when the result
/// does not read.
pub fn remove_row(text: &str, statement: usize, index: usize) -> Result<String, EditError> {
    let text = &modern(text);
    let before = cut_whole(text)?;
    let body = bracket(&before, statement)?;
    let items = body.items();
    let at = (0..items.len())
        .filter(|&i| items[i].1)
        .nth(index)
        .ok_or(EditError::NoSpot)?;
    let (out, lines) = stands(
        text,
        without(text, body, at),
        &before,
        statement,
        |_, rows| {
            rows.remove(index);
        },
    )?;
    lines.reads(out)
}

/// A project's text with several fields of one statement written in one
/// change. Each field named holds the value given with it afterwards:
/// written anew as [`set`] writes it where the statement has the field,
/// put in as [`insert_field`] puts it where it does not, and taken out as
/// [`remove_field`] takes it out where the value is nothing. They are
/// written in the order given. `statement` is its place in
/// [`Project::statements`].
///
/// Only the text they make together has to read, so fields that go
/// together, as [`Takes::together`](crate::Takes::together) says, are
/// put in, changed and taken out as one. Refused when the statement has
/// no bracket, when a field to take out is not there, when a value would
/// not stand as one value, and when the result does not read.
pub fn set_fields(
    text: &str,
    statement: usize,
    fields: &[(&str, Option<&str>)],
) -> Result<String, EditError> {
    let text = &modern(text);
    bracket(&cut_whole(text)?, statement)?;
    let mut out = text.to_string();
    let mut lines = Lines::of(text, &[], text);
    for (name, value) in fields {
        // What one of them is refused for is said by the lines of the
        // text the fields before it left, and so by the first text's.
        let so_far = |e: EditError| match e {
            EditError::Read(e) => lines.named(e),
            other => other,
        };
        let found = cut_whole(&out).map_err(so_far)?;
        let has = bracket(&found, statement)?.field_at(name).is_some();
        let (next, step) = match (has, value) {
            (true, Some(value)) => written(&out, statement, Spot::Field(name), value),
            (false, Some(value)) => put(&out, statement, name, value),
            (_, None) => taken(&out, statement, name),
        }
        .map_err(so_far)?;
        lines = lines.then(&step);
        out = next;
    }
    lines.reads(out)
}

/// The line end a text's lines are written with: that of the line a
/// byte stands on, or of the first line that has one, or a line feed.
fn line_end(text: &str, at: usize) -> &str {
    let (_, written, end) = line_of(text, at);
    if written < end {
        return &text[written..end];
    }
    match text.find('\n') {
        Some(i) if text[..i].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// A project's text with a new statement's lines put in, above another
/// statement's first line or below its last. `beside` is that
/// statement's place in [`Project::statements`].
fn inserted(text: &str, beside: usize, below: bool, new: &str) -> Result<String, EditError> {
    let before = cut(text)?;
    let placed = before.get(beside).ok_or(EditError::NoStatement(beside))?;
    // The byte the statement beside begins on, or the last it stands on.
    let line = if below { placed.last } else { placed.first };
    let at: usize = text
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let end = line_end(text, at);
    let lines: Vec<&str> = new.lines().collect();
    let (start, _, after) = line_of(text, at);
    let change = if !below {
        (start..start, lines.join(end) + end)
    } else if text[..after].ends_with('\n') {
        (after..after, lines.join(end) + end)
    } else {
        // The text's last line has no line end, and still has none.
        (after..after, end.to_string() + &lines.join(end))
    };
    let changes = vec![change];
    let out = changed(text, changes.clone());
    let named = Lines::of(text, &changes, &out);
    // The new text is one statement only if cutting the result finds one
    // more, standing on the new lines and nowhere else.
    let after = named.cut(&out)?;
    let made = if below { beside + 1 } else { beside };
    let (first, last) = if below {
        (line + 1, line + lines.len())
    } else {
        (line, line + lines.len() - 1)
    };
    let stands = after.len() == before.len() + 1
        && after
            .get(made)
            .is_some_and(|new| first <= new.first && new.last <= last);
    if !stands {
        return Err(EditError::NotOneStatement);
    }
    named.reads(out)
}

/// A project's text with a new statement written on lines of its own
/// just above another statement's first line, below any comment that
/// stands over that one. `statement` is the other's place in
/// [`Project::statements`], and becomes the new statement's. The new
/// lines end as the text's lines do, whatever line ends `new` has.
/// Refused when `new` is not one statement and when the result does not
/// read.
pub fn insert_before(text: &str, statement: usize, new: &str) -> Result<String, EditError> {
    let text = &modern(text);
    inserted(text, statement, false, new)
}

/// A project's text with a new statement written on lines of its own
/// just below another statement's last line. `statement` is the other's
/// place in [`Project::statements`], and the new statement's is the next.
/// The new lines end as the text's lines do, whatever line ends `new`
/// has, and the text ends with a line end only if it did. Refused when
/// `new` is not one statement and when the result does not read.
pub fn insert_after(text: &str, statement: usize, new: &str) -> Result<String, EditError> {
    let text = &modern(text);
    inserted(text, statement, true, new)
}

/// A project's text with one statement's lines taken out, each with its
/// line end. `statement` is its place in [`Project::statements`]. A
/// comment above it stays, and the text ends with a line end only if it
/// did. A statement put in by [`insert_before`] or [`insert_after`] and
/// taken out again gives the text back. Refused when the result does not
/// read: a statement that another still names stays, and the fault says
/// which name is no longer declared, by the line of the statement that
/// names it.
pub fn remove_statement(text: &str, statement: usize) -> Result<String, EditError> {
    let text = &modern(text);
    let before = cut(text)?;
    if statement >= before.len() {
        return Err(EditError::NoStatement(statement));
    }
    removed(text, &before, &[statement])
}

/// A project's text with a setup's lines taken out and with them the
/// lines of every fixture that names it, as one change, each as
/// [`remove_statement`] takes a statement out. `statement` is the
/// setup's place in [`Project::statements`].
///
/// A setup a run is cut in stays, and its fixtures with it: the result
/// does not read, and the fault says the setup is no longer declared, by
/// the run's line. A statement that is no setup is taken out as
/// [`remove_statement`] takes it out.
pub fn remove_setup(text: &str, statement: usize) -> Result<String, EditError> {
    let text = &modern(text);
    let before = cut(text)?;
    let setup = before
        .get(statement)
        .ok_or(EditError::NoStatement(statement))?;
    let mut gone = vec![statement];
    if let (Line::Setup, Some(name)) = (setup.line, &setup.name) {
        let names = |placed: &Placed| {
            let field = placed.fields.iter().find(|field| field.name == "setup");
            placed.line == Line::Fixture && field.is_some_and(|field| field.value.text == *name)
        };
        gone.extend((0..before.len()).filter(|&at| names(&before[at])));
    }
    removed(text, &before, &gone)
}

/// A text with the lines of these of its statements taken out, each
/// with its line end, if what is left reads.
fn removed(text: &str, before: &[Placed], gone: &[usize]) -> Result<String, EditError> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let bytes = |count: usize| lines[..count].iter().map(|l| l.len()).sum::<usize>();
    let mut changes = Vec::with_capacity(gone.len());
    for placed in gone.iter().map(|&at| &before[at]) {
        changes.push((bytes(placed.first - 1)..bytes(placed.last), String::new()));
    }
    changes.sort_by_key(|(at, _)| at.start);
    // Where the text's last line goes and it had no line end, the line
    // that becomes the last has none either.
    let mut tail = text.len();
    for (at, _) in changes.iter().rev() {
        if at.end != tail {
            break;
        }
        tail = at.start;
    }
    let mut open = None;
    if tail < text.len() && !text.ends_with('\n') && tail > 0 {
        let written = line_of(text, tail - 1).1;
        open = Some(written..tail);
    }
    changes.extend(open.map(|at| (at, String::new())));
    let out = changed(text, changes.clone());
    let named = Lines::of(text, &changes, &out);
    if named.cut(&out)?.len() + gone.len() != before.len() {
        return Err(EditError::NotOneStatement);
    }
    named.reads(out)
}
