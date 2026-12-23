//! A project's or a machine's text cut into statements, before any of it is understood.
//!
//! A statement is a line, or a line with a bracket that runs on until the
//! bracket closes. What is in the bracket is cut at commas and at line
//! ends into fields, `name=value`, and rows, which have no `=`.
//!
//! Two things every text has are read here, alike for each: its
//! `version` line, and its old words, which a statement is given a table
//! of and reads as the words that took their place, keeping the bytes of
//! the text each stands on.

use std::borrow::Cow;
use std::ops::Range;

use crate::{Fault, ProjectError};

/// One statement of a project.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Statement {
    /// The line it begins on, from one.
    pub line: usize,
    /// The line it ends on.
    pub last: usize,
    /// The word it begins with.
    pub word: String,
    /// The bytes of the text that word stands on.
    pub word_at: Range<usize>,
    /// What stands between that word and the bracket, or the line's end.
    pub rest: String,
    /// The bytes of the text `rest` stands on.
    pub rest_at: Range<usize>,
    /// How many bytes of the text the last word of `rest` stands on,
    /// where it is written there as an old word of other length.
    kind_was: Option<usize>,
    /// What the bracket holds. `None` for a statement with no bracket.
    pub body: Option<Body>,
}

/// What a statement's bracket holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Body {
    fields: Vec<Field>,
    /// The rows, in the order they are written.
    pub rows: Vec<Row>,
    /// The byte of the text just after the bracket opens.
    pub open: usize,
    /// The byte of the text the bracket closes on.
    pub close: usize,
}

/// One row of a bracket.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub line: usize,
    pub text: String,
    /// The bytes of the text the row stands on.
    pub at: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
struct Field {
    line: usize,
    name: String,
    value: String,
    /// The bytes of the text the value stands on.
    at: Range<usize>,
    /// The bytes of the text the field stands on, from its name to the
    /// end of its value.
    whole: Range<usize>,
    read: bool,
}

/// The bytes of `text` that `part`, a piece cut from it, stands on.
fn at(text: &str, part: &str) -> Range<usize> {
    let start = part.as_ptr() as usize - text.as_ptr() as usize;
    debug_assert!(start + part.len() <= text.len());
    start..start + part.len()
}

fn fail<T>(line: usize, fault: Fault) -> Result<T, ProjectError> {
    Err(ProjectError { line, fault })
}

/// A word a text was once written with and the word that took its
/// place. A text is read with either, and written with the new one. A
/// field a table holds twice as old, of the same statements, with two
/// words in its place, is read as both: each has its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Old {
    pub was: &'static str,
    pub now: &'static str,
    /// What the word is.
    pub of: Of,
}

/// What an old word is, and so where it is looked for. A build whose
/// tables hold no old word of one of these yet does not make it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum Of {
    /// The word a statement begins with.
    Line,
    /// The kind word, the last before the bracket, of the statements
    /// that begin with `line`.
    Kind { line: &'static str },
    /// A field of the statements that begin with `line`: of those of one
    /// kind where `kind` says it, and of every kind otherwise.
    Field {
        line: &'static str,
        kind: Option<&'static str>,
    },
    /// A field of the statements of one kind that begin with `line`, in
    /// those alone whose field `names` names a statement of the text
    /// that begins with `declared` and is of the kind `is`. In the
    /// others the word is not old.
    FieldWhere {
        line: &'static str,
        kind: &'static str,
        names: &'static str,
        declared: &'static str,
        is: &'static str,
    },
}

/// The bytes of a text that hold old words, each with what is written
/// in their place: the word that took the old one's, or after a field
/// read as two, where no byte is taken out, the second of them.
pub(crate) type Swaps = Vec<(Range<usize>, Cow<'static, str>)>;

/// One statement a text declares: the word its line begins with, its
/// name and its kind word.
pub(crate) type Declared = (String, String, String);

/// A text with its old words written as the words that took their place,
/// and every other byte as it was.
pub(crate) fn swapped(text: &str, mut swaps: Swaps) -> String {
    swaps.sort_by_key(|(at, _)| at.start);
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, now) in swaps {
        out.push_str(&text[from..at.start]);
        out.push_str(&now);
        from = at.end;
    }
    out.push_str(&text[from..]);
    out
}

/// The word a text's version line begins with.
pub(crate) const VERSION_WORD: &str = "version";

/// Reads a `version` line: `version` and one whole number, from one, no
/// later than `newest`, the last this build reads. `said` is the version
/// a line above it gave, which this one may not give again.
pub(crate) fn version(
    s: &Statement,
    said: &mut Option<u32>,
    newest: u32,
) -> Result<(), ProjectError> {
    const WAY: &str = "version 1";
    let digits = !s.rest.is_empty() && s.rest.chars().all(|c| c.is_ascii_digit());
    if s.body.is_some() || !digits {
        return fail(s.line, Fault::Written(WAY));
    }
    // A number too long to hold is later than any this build reads.
    let version = s.rest.parse::<u32>().unwrap_or(u32::MAX);
    if version == 0 {
        return fail(s.line, Fault::Written(WAY));
    }
    if version > newest {
        return fail(
            s.line,
            Fault::Newer {
                version: s.rest.clone(),
                newest,
            },
        );
    }
    if said.replace(version).is_some() {
        return fail(s.line, Fault::Twice("version".to_string()));
    }
    Ok(())
}

/// A line without its comment: everything from a `#` that is not inside
/// quotes.
fn uncommented(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// Whether a word was most likely meant to be another: they differ by a
/// letter added, left out or changed, or by two where the other has more
/// than four. Words of one or two letters are too short to tell.
fn near(word: &str, meant: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (word.chars().collect(), meant.chars().collect());
    if a.len() < 3 || b.len() < 3 {
        return false;
    }
    // How many letters apart the start of `a` so far is from each start
    // of `b`.
    let mut apart: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut before = apart[0];
        apart[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = before + usize::from(x != y);
            before = apart[j + 1];
            apart[j + 1] = changed.min(before + 1).min(apart[j] + 1);
        }
    }
    apart[b.len()] <= if b.len() > 4 { 2 } else { 1 }
}

/// Cuts a project's text into its statements. A byte order mark before
/// the first of them is passed over.
pub(crate) fn statements(text: &str) -> Result<Vec<Statement>, ProjectError> {
    let (found, faults) = statements_apart(text);
    match faults.into_iter().next() {
        Some(fault) => Err(fault),
        None => Ok(found),
    }
}

/// Cuts a text into the statements that can be cut from it, and says
/// each that cannot, in the order they stand. A statement with a fault
/// is left out whole, and cutting goes on at the line after the fault,
/// or at the line that opens another bracket inside one left open.
pub(crate) fn statements_apart(text: &str) -> (Vec<Statement>, Vec<ProjectError>) {
    let mut out: Vec<Statement> = Vec::new();
    let mut faults: Vec<ProjectError> = Vec::new();
    let mut fault = |line: usize, fault: Fault| faults.push(ProjectError { line, fault });
    // The statement whose bracket is still open, and whether a fault was
    // found in it.
    let mut open: Option<(Statement, bool)> = None;
    let lines: Vec<&str> = text.lines().collect();
    let mut n = 0;
    while n < lines.len() {
        let line = n + 1;
        let raw = match n {
            0 => lines[n].strip_prefix('\u{feff}').unwrap_or(lines[n]),
            _ => lines[n],
        };
        n += 1;
        let mut rest = uncommented(raw).trim();
        if open.is_none() {
            if rest.is_empty() {
                continue;
            }
            // What is in quotes after the first word, where they open
            // before any bracket, is text as it stands, brackets and all.
            let quoted = rest
                .split_once(char::is_whitespace)
                .and_then(|(_, tail)| tail.find('"').map(|q| (tail, q)))
                .is_some_and(|(tail, q)| !tail[..q].contains('('));
            let (head, after) = match rest.find('(').filter(|_| !quoted) {
                Some(at) => (rest[..at].trim(), Some(&rest[at + 1..])),
                None => (rest, None),
            };
            if head.contains(')') && !quoted {
                fault(line, Fault::Bracket);
                continue;
            }
            let (word, between) = head
                .split_once(char::is_whitespace)
                .unwrap_or((head, &head[head.len()..]));
            let between = between.trim();
            let statement = Statement {
                line,
                last: line,
                word: word.to_string(),
                word_at: at(text, word),
                rest: between.to_string(),
                rest_at: at(text, between),
                kind_was: None,
                body: after.map(|after| Body {
                    open: at(text, after).start,
                    ..Body::default()
                }),
            };
            match after {
                None => {
                    out.push(statement);
                    continue;
                }
                Some(after) => {
                    open = Some((statement, false));
                    rest = after;
                }
            }
        }
        let Some((statement, faulty)) = open.as_mut() else {
            continue;
        };
        let (inside, closes) = match rest.find(')') {
            Some(at) if !rest[at + 1..].trim().is_empty() => {
                fault(line, Fault::Bracket);
                open = None;
                continue;
            }
            Some(at) => (&rest[..at], true),
            None => (rest, false),
        };
        if inside.contains('(') {
            // On a line below, it is the next statement's: the one it
            // was read into was never closed, and the line is cut again
            // as the statement it begins.
            match statement.line == line {
                true => fault(line, Fault::Bracket),
                false => {
                    fault(statement.line, Fault::Open { by: Some(line) });
                    n -= 1;
                }
            }
            open = None;
            continue;
        }
        let body = statement.body.get_or_insert_with(Body::default);
        for item in inside.split(',').map(str::trim).filter(|i| !i.is_empty()) {
            match item.split_once('=') {
                None => body.rows.push(Row {
                    line,
                    text: item.to_string(),
                    at: at(text, item),
                }),
                Some((name, value)) => {
                    let name = name.trim();
                    let value = value.trim();
                    if body.fields.iter().any(|f| f.name == name) {
                        if !*faulty {
                            fault(line, Fault::Twice(name.to_string()));
                        }
                        *faulty = true;
                        continue;
                    }
                    body.fields.push(Field {
                        line,
                        name: name.to_string(),
                        value: value.to_string(),
                        at: at(text, value),
                        whole: at(text, item),
                        read: false,
                    });
                }
            }
        }
        if closes {
            body.close = at(text, inside).end;
        }
        statement.last = line;
        if closes {
            out.extend(open.take().filter(|(_, faulty)| !faulty).map(|(s, _)| s));
        }
    }
    if let Some((statement, false)) = open {
        fault(statement.line, Fault::Open { by: None });
    }
    (out, faults)
}

/// Cuts a text into its statements, without its `version` line, which
/// is read and may name no version later than `newest`. A version this
/// build does not read is refused before anything else of the text is:
/// what follows it may be written in ways this build does not know.
pub(crate) fn versioned(text: &str, newest: u32) -> Result<Vec<Statement>, ProjectError> {
    let (found, faults) = statements_apart(text);
    let mut said = None;
    let mut unread = None;
    for s in found.iter().filter(|s| s.word == VERSION_WORD) {
        match version(s, &mut said, newest) {
            Err(e) if matches!(e.fault, Fault::Newer { .. }) => return Err(e),
            Err(e) => unread = unread.or(Some(e)),
            Ok(()) => {}
        }
    }
    match faults.into_iter().next().or(unread) {
        Some(fault) => Err(fault),
        None => Ok(found
            .into_iter()
            .filter(|s| s.word != VERSION_WORD)
            .collect()),
    }
}

/// A number written in a project: finite, and nothing else.
pub(crate) fn number(text: &str) -> Option<f64> {
    let plain = text
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'));
    text.parse::<f64>().ok().filter(|v| plain && v.is_finite())
}

/// Numbers written side by side with spaces between them.
pub(crate) fn numbers<const N: usize>(text: &str) -> Option<[f64; N]> {
    let mut parts = text.split_whitespace();
    let mut out = [0.0; N];
    for slot in &mut out {
        *slot = number(parts.next()?)?;
    }
    parts.next().is_none().then_some(out)
}

impl Statement {
    /// The words between the first word and the bracket, each with the
    /// bytes of the text it stands on.
    pub fn words(&self) -> impl Iterator<Item = (&str, Range<usize>)> {
        self.rest.split_whitespace().map(|word| {
            let within = at(&self.rest, word);
            let from = self.rest_at.start;
            // The last word, written as an old one, stands on the old
            // word's bytes.
            let end = match self.kind_was {
                Some(long) if within.end == self.rest.len() => within.start + long,
                _ => within.end,
            };
            (word, from + within.start..from + end)
        })
    }

    /// Reads the word the statement begins with as the word that took
    /// its place, where a table holds it as an old one: any such word,
    /// or with `only`, an old word for that one alone. `swaps` is given
    /// where the old word stands.
    pub fn new_line(&mut self, table: &[Old], only: Option<&str>, swaps: &mut Swaps) {
        let old = table
            .iter()
            .filter(|old| only.is_none_or(|only| old.now == only))
            .find(|old| old.of == Of::Line && old.was == self.word);
        if let Some(old) = old {
            self.word = old.now.to_string();
            swaps.push((self.word_at.clone(), old.now.into()));
        }
    }

    /// Reads the statement's kind word and its fields' names as the
    /// words that took their place, where a table holds them as old
    /// words of the statements that begin with `line`. `swaps` is given
    /// where each old word stands. A field the table holds twice is read
    /// as both words, the second a field put in after the first with the
    /// same value, standing on the same bytes. Refused where a field
    /// stands under its old name and a new one both.
    pub fn new_words(
        &mut self,
        table: &[Old],
        line: &str,
        swaps: &mut Swaps,
    ) -> Result<(), ProjectError> {
        let Some(body) = self.body.as_mut() else {
            return Ok(());
        };
        let kind = self.rest.split_whitespace().next_back().unwrap_or("");
        let old = table
            .iter()
            .find(|old| matches!(old.of, Of::Kind { line: l } if l == line) && old.was == kind);
        if let Some(old) = old {
            let start = self.rest.len() - kind.len();
            let from = self.rest_at.start + start;
            swaps.push((from..from + kind.len(), old.now.into()));
            self.kind_was = Some(kind.len());
            self.rest.truncate(start);
            self.rest.push_str(old.now);
        }
        let kind = self.rest.split_whitespace().next_back().unwrap_or("");
        let mut at = 0;
        while at < body.fields.len() {
            let was = body.fields[at].name.clone();
            let now: Vec<&'static str> = table
                .iter()
                .filter(|old| {
                    old.was == was
                        && matches!(old.of, Of::Field { line: l, kind: k }
                        if l == line && k.is_none_or(|k| k == kind))
                })
                .map(|old| old.now)
                .collect();
            at += body.renamed(at, &now, swaps)?;
        }
        Ok(())
    }

    /// Reads the statement's fields' names as the words that took their
    /// place where a table holds them as old only in the statements
    /// that name something of one kind ([`Of::FieldWhere`]), and this
    /// statement names such a thing. `declared` is every statement the
    /// text declares, with the old words of their lines and kinds
    /// already read as the new.
    pub fn new_words_where(
        &mut self,
        table: &[Old],
        declared: &[Declared],
        swaps: &mut Swaps,
    ) -> Result<(), ProjectError> {
        let Some(body) = self.body.as_mut() else {
            return Ok(());
        };
        let own = self.rest.split_whitespace().next_back().unwrap_or("");
        for old in table {
            let Of::FieldWhere {
                line,
                kind,
                names,
                declared: by,
                is,
            } = old.of
            else {
                continue;
            };
            if line != self.word || kind != own {
                continue;
            }
            let named = body.fields.iter().find(|f| f.name == names);
            let such = named.is_some_and(|named| {
                declared
                    .iter()
                    .any(|(word, name, kind)| word == by && *name == named.value && kind == is)
            });
            let at = body.fields.iter().position(|f| f.name == old.was);
            if let (true, Some(at)) = (such, at) {
                body.renamed(at, &[old.now], swaps)?;
            }
        }
        Ok(())
    }

    /// What the statement declares, if it has a name and a kind word.
    pub fn declares(&self) -> Option<Declared> {
        let mut words = self.rest.split_whitespace();
        let (name, kind) = (words.next()?, words.next_back()?);
        Some((self.word.clone(), name.to_string(), kind.to_string()))
    }
}

impl Body {
    /// Reads the field at this place under the words that took its
    /// name's place: under one, or under each of several, the others
    /// fields put in after it with its value, standing on its bytes.
    /// With no word it is left as it is. Gives how many fields stand
    /// there now, and `swaps` what is written for them. Refused where
    /// the bracket holds one of the words already.
    fn renamed(
        &mut self,
        at: usize,
        now: &[&'static str],
        swaps: &mut Swaps,
    ) -> Result<usize, ProjectError> {
        let Some((first, more)) = now.split_first() else {
            return Ok(1);
        };
        if let Some(twice) = now
            .iter()
            .find(|now| self.fields.iter().any(|f| f.name == **now))
        {
            return fail(self.fields[at].line, Fault::Twice(twice.to_string()));
        }
        let field = &mut self.fields[at];
        let from = field.whole.start;
        swaps.push((from..from + field.name.len(), (*first).into()));
        field.name = first.to_string();
        let field = field.clone();
        let end = field.whole.end;
        // Written after the first, each in the order the table holds it.
        let mut written = String::new();
        for (k, word) in more.iter().enumerate() {
            written.push_str(&format!(", {word}={}", field.value));
            let name = word.to_string();
            self.fields.insert(
                at + 1 + k,
                Field {
                    name,
                    ..field.clone()
                },
            );
        }
        if !more.is_empty() {
            swaps.push((end..end, written.into()));
        }
        Ok(now.len())
    }

    /// Every field in the order it is written: its name, its value and
    /// the bytes of the text the value stands on.
    pub fn fields(&self) -> impl Iterator<Item = (&str, &str, Range<usize>)> {
        self.fields
            .iter()
            .map(|f| (f.name.as_str(), f.value.as_str(), f.at.clone()))
    }

    /// The bytes of the text each field and each row stands on, in the
    /// order they are written, and whether it is a row.
    pub fn items(&self) -> Vec<(Range<usize>, bool)> {
        let fields = self.fields.iter().map(|f| (f.whole.clone(), false));
        let rows = self.rows.iter().map(|r| (r.at.clone(), true));
        let mut items: Vec<(Range<usize>, bool)> = fields.chain(rows).collect();
        items.sort_by_key(|(at, _)| at.start);
        items
    }

    /// The bytes of the text the field with this name stands on, from
    /// its name to the end of its value.
    pub fn field_at(&self, name: &str) -> Option<Range<usize>> {
        let field = self.fields.iter().find(|f| f.name == name)?;
        Some(field.whole.clone())
    }

    /// The line the field with this name is on, if the bracket holds it.
    pub fn line_of(&self, name: &str) -> Option<usize> {
        let field = self.fields.iter().find(|f| f.name == name)?;
        Some(field.line)
    }

    /// The value of a field and the line it is on, if the bracket holds
    /// it. The field counts as read from then on.
    pub fn take(&mut self, name: &'static str) -> Option<(usize, &str)> {
        let field = self.fields.iter_mut().find(|f| f.name == name)?;
        field.read = true;
        Some((field.line, &field.value))
    }

    /// The value of a field the statement must have. `line` is the
    /// statement's, to blame when the field is absent.
    pub fn need(&mut self, line: usize, name: &'static str) -> Result<(usize, &str), ProjectError> {
        match self.fields.iter().position(|f| f.name == name) {
            Some(at) => {
                let field = &mut self.fields[at];
                field.read = true;
                Ok((field.line, &field.value))
            }
            None => self.missing(line, name),
        }
    }

    /// The fault of a field that is not there: a field nothing has read
    /// whose name is nearly its own is most likely it, misspelt.
    pub fn missing<T>(&self, line: usize, name: &'static str) -> Result<T, ProjectError> {
        let meant = self.fields.iter().find(|f| !f.read && near(&f.name, name));
        match meant {
            Some(field) => fail(
                field.line,
                Fault::Misspelt {
                    name: field.name.clone(),
                    meant: name,
                },
            ),
            None => fail(line, Fault::Missing(name)),
        }
    }

    /// Whether the bracket holds these fields, which a statement has all
    /// of or none of. Refused as missing, the first of them that is not
    /// there where another is: those that are there count as read, so
    /// none of them is taken for it misspelt. `line` is the statement's.
    pub fn all_or_none(
        &mut self,
        line: usize,
        names: &[&'static str],
    ) -> Result<bool, ProjectError> {
        let mut there = 0;
        for field in self
            .fields
            .iter_mut()
            .filter(|f| names.contains(&f.name.as_str()))
        {
            field.read = true;
            there += 1;
        }
        if there == 0 {
            return Ok(false);
        }
        let absent = names
            .iter()
            .copied()
            .find(|name| self.fields.iter().all(|f| f.name != *name));
        match absent {
            Some(name) => self.missing(line, name),
            None => Ok(true),
        }
    }

    /// A field that is one number, if the bracket holds it.
    pub fn number(&mut self, name: &'static str) -> Result<Option<f64>, ProjectError> {
        match self.take(name) {
            None => Ok(None),
            Some((line, text)) => match number(text) {
                Some(v) => Ok(Some(v)),
                None => fail(line, Fault::Value(name)),
            },
        }
    }

    /// A field that is one number and must be there.
    pub fn need_number(&mut self, line: usize, name: &'static str) -> Result<f64, ProjectError> {
        match self.number(name)? {
            Some(v) => Ok(v),
            None => self.missing(line, name),
        }
    }

    /// A field that is three numbers and must be there.
    pub fn need_triple(
        &mut self,
        line: usize,
        name: &'static str,
    ) -> Result<[f64; 3], ProjectError> {
        let (at, text) = self.need(line, name)?;
        match numbers(text) {
            Some(v) => Ok(v),
            None => fail(at, Fault::Value(name)),
        }
    }

    /// Refuses a field nothing read, and rows where none belong.
    pub fn done(&self, rows: bool) -> Result<(), ProjectError> {
        if let Some(field) = self.fields.iter().find(|f| !f.read) {
            return fail(field.line, Fault::Field(field.name.clone()));
        }
        match self.rows.first() {
            Some(row) if !rows => fail(row.line, Fault::Row(row.text.clone())),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_into_statements_fields_and_rows() {
        let text = "\
# A comment.
units mm

curve Rim Loop(frame=Deep   # and one here
    20 20
    80 20,  80 80
)
run Face(tool=T1, lift=5,
         feed=800)
";
        let found = statements(text).expect("cut");
        assert_eq!(found.len(), 3);
        assert_eq!((found[0].line, found[0].word.as_str()), (2, "units"));
        assert_eq!(found[0].rest, "mm");
        assert!(found[0].body.is_none());
        assert_eq!((found[1].line, found[1].rest.as_str()), (4, "Rim Loop"));
        assert_eq!((found[0].last, found[1].last, found[2].last), (2, 7, 9));
        let mut body = found[1].body.clone().expect("a bracket");
        assert_eq!(body.take("frame"), Some((4, "Deep")));
        let rows: Vec<(usize, &str)> = body
            .rows
            .iter()
            .map(|r| (r.line, r.text.as_str()))
            .collect();
        assert_eq!(rows, vec![(5, "20 20"), (6, "80 20"), (6, "80 80")]);
        let mut body = found[2].body.clone().expect("a bracket");
        assert_eq!(body.need_number(8, "feed"), Ok(800.0));
        assert_eq!(body.take("lift"), Some((8, "5")));
        // `tool` was not read.
        assert_eq!(
            body.done(false),
            Err(ProjectError {
                line: 8,
                fault: Fault::Field("tool".to_string())
            })
        );
    }

    #[test]
    fn what_is_in_quotes_before_any_bracket_is_text_as_it_stands() {
        let text = "\
ready \"M06 T{tool} (change)\"
release A \"M11 (free A)\"
tool T1 Endmill(dia=10, holder=\"CAT40 ER16\")
";
        let found = statements(text).expect("cut");
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].rest, "\"M06 T{tool} (change)\"");
        assert_eq!(found[1].rest, "A \"M11 (free A)\"");
        assert!(found[0].body.is_none() && found[1].body.is_none());
        assert_eq!(found[2].rest, "T1 Endmill");
        assert!(found[2].body.is_some());
    }

    #[test]
    fn every_piece_cut_stands_on_the_bytes_it_was_cut_from() {
        for text in [
            "units   mm  # millimetres\r\nmachine \"a (b).machine\"\r\ncurve  Rim   Loop( frame = Deep ,\r\n\t20  20 ,80 20  # two\r\n  )\r\nrun Face(lift=,tool=T1)",
            "é units mm\ncurve Ré Loop(frame=Dé # é\n 1 2\n)\n",
        ] {
            let found = statements(text).expect("cut");
            for s in &found {
                assert_eq!(&text[s.rest_at.clone()], s.rest);
                let rest: Vec<&str> = s.rest.split_whitespace().collect();
                let words: Vec<&str> = s.words().map(|(_, at)| &text[at]).collect();
                assert_eq!(words, rest);
                let Some(body) = &s.body else { continue };
                for (_, value, at) in body.fields() {
                    assert_eq!(&text[at], value);
                }
                for row in &body.rows {
                    assert_eq!(&text[row.at.clone()], row.text);
                }
                // The bracket opens just before and closes just after
                // everything it holds.
                assert_eq!(&text[body.open - 1..body.open], "(");
                assert_eq!(&text[body.close..body.close + 1], ")");
                for (item, row) in body.items() {
                    assert!(body.open <= item.start && item.end <= body.close);
                    assert_eq!(text[item].contains('='), !row);
                }
            }
        }
        // A value that is not written stands just after its `=`.
        let found = statements("run Face(lift=,tool=T1)").expect("cut");
        let body = found[0].body.as_ref().expect("a bracket");
        assert_eq!(
            body.fields().collect::<Vec<_>>(),
            vec![("lift", "", 14..14), ("tool", "T1", 20..22)]
        );
    }

    #[test]
    fn a_bracket_that_does_not_close_cleanly_is_refused() {
        let fault = |text: &str| statements(text).err().map(|e| (e.line, e.fault));
        assert_eq!(
            fault("units mm\nrun Face(tool=T1\n"),
            Some((2, Fault::Open { by: None }))
        );
        // The bracket left open is the fault, not the next that opens.
        assert_eq!(
            fault("units mm\nrun Face(tool=T1\n\nrun Face(tool=T2)"),
            Some((2, Fault::Open { by: Some(4) }))
        );
        assert_eq!(fault("run Face(tool=T1) more"), Some((1, Fault::Bracket)));
        assert_eq!(fault("run Face(tool=(T1))"), Some((1, Fault::Bracket)));
        assert_eq!(fault("units mm)"), Some((1, Fault::Bracket)));
        // Quoted text is not looked into.
        let found = statements("stop \"M05 (spindle off)\"  # done").expect("cut");
        assert_eq!(found[0].rest, "\"M05 (spindle off)\"");
        assert!(found[0].body.is_none());
        assert_eq!(
            fault("run Face(tool=T1,\n tool=T2)"),
            Some((2, Fault::Twice("tool".to_string())))
        );
    }

    #[test]
    fn what_cannot_be_cut_is_left_out_and_cutting_goes_on() {
        let text = "\
units mm
tool T1 Endmill(dia=1) more
tool T2 Endmill(dia=2,
    dia=3, flute_len=4,
    stickout=5)
tool T3 Endmill(dia=3
tool T4 Endmill(dia=4)
tool T5 Endmill(dia=5)
stray)
tool T6 Endmill(dia=6,
";
        let (found, faults) = statements_apart(text);
        let cut: Vec<(usize, &str)> = found.iter().map(|s| (s.line, s.rest.as_str())).collect();
        assert_eq!(cut, [(1, "mm"), (7, "T4 Endmill"), (8, "T5 Endmill")]);
        let said: Vec<(usize, Fault)> = faults.into_iter().map(|e| (e.line, e.fault)).collect();
        assert_eq!(
            said,
            [
                (2, Fault::Bracket),
                // Said once, and its statement left out to its end.
                (4, Fault::Twice("dia".to_string())),
                // The line that opens another bracket is cut again.
                (6, Fault::Open { by: Some(7) }),
                (9, Fault::Bracket),
                (10, Fault::Open { by: None }),
            ]
        );
        // Cut whole, a text is refused for the first of them.
        assert_eq!(
            statements(text).err().map(|e| (e.line, e.fault)),
            Some((2, Fault::Bracket))
        );
        // A text with no fault is cut alike either way.
        let sound = "units mm\ncurve Rim Loop(frame=Deep\n 1 2\n)\n";
        assert_eq!(
            statements_apart(sound),
            (statements(sound).expect("cut"), Vec::new())
        );
    }

    #[test]
    fn an_old_word_read_as_new_stands_on_the_bytes_the_text_holds() {
        const TABLE: &[Old] = &[
            Old {
                was: "cutter",
                now: "tool",
                of: Of::Line,
            },
            Old {
                was: "Mill",
                now: "Endmill",
                of: Of::Kind { line: "tool" },
            },
            Old {
                was: "diameter",
                now: "dia",
                of: Of::Field {
                    line: "tool",
                    kind: Some("Endmill"),
                },
            },
        ];
        let text = "units mm\ncutter  Mill   Mill( diameter = 10 ,flute_len=22 )  # kept\n";
        let mut found = statements(text).expect("cut");
        let mut swaps = Swaps::new();
        for s in &mut found {
            s.new_line(TABLE, None, &mut swaps);
            let line = s.word.clone();
            s.new_words(TABLE, &line, &mut swaps).expect("renamed");
        }
        let tool = &found[1];
        // Only the last word before the bracket is the kind: the name
        // stays, though it is spelt as the old kind is.
        assert_eq!(
            (tool.word.as_str(), tool.rest.as_str()),
            ("tool", "Mill   Endmill")
        );
        let words: Vec<(&str, &str)> = tool.words().map(|(w, at)| (w, &text[at])).collect();
        assert_eq!(words, [("Mill", "Mill"), ("Endmill", "Mill")]);
        let body = tool.body.as_ref().expect("a bracket");
        let fields: Vec<(&str, &str)> = body.fields().map(|(n, _, at)| (n, &text[at])).collect();
        assert_eq!(fields, [("dia", "10"), ("flute_len", "22")]);
        assert_eq!(&text[body.field_at("dia").expect("there")], "diameter = 10");
        // Written anew, each old word gives way and every other byte
        // stays.
        assert_eq!(
            swapped(text, swaps),
            "units mm\ntool  Mill   Endmill( dia = 10 ,flute_len=22 )  # kept\n"
        );
        // An old word of another line, or of another kind, is not old.
        let other = "stock Mill(diameter=1)\ntool T1 Ballmill(diameter=1)\n";
        let mut found = statements(other).expect("cut");
        let mut swaps = Swaps::new();
        for s in &mut found {
            let line = s.word.clone();
            s.new_words(TABLE, &line, &mut swaps)
                .expect("nothing to rename");
        }
        assert!(swaps.is_empty());
        assert_eq!(found, statements(other).expect("cut"));
        // With `only`, an old line word is read only for the one word.
        let mut cutter = statements("cutter T1 Mill(dia=1)").expect("cut");
        cutter[0].new_line(TABLE, Some("run"), &mut swaps);
        assert_eq!(cutter[0].word, "cutter");
        cutter[0].new_line(TABLE, Some("tool"), &mut swaps);
        assert_eq!(cutter[0].word, "tool");
    }

    #[test]
    fn a_field_old_for_two_words_is_read_as_both_and_one_old_beside_what_it_names_only_there() {
        const TABLE: &[Old] = &[
            Old {
                was: "leave",
                now: "leave_floor",
                of: Of::Field {
                    line: "run",
                    kind: Some("Pocket"),
                },
            },
            Old {
                was: "leave",
                now: "leave_wall",
                of: Of::Field {
                    line: "run",
                    kind: Some("Pocket"),
                },
            },
            Old {
                was: "leave",
                now: "leave_wall",
                of: Of::FieldWhere {
                    line: "run",
                    kind: "Side",
                    names: "walls",
                    declared: "surface",
                    is: "Extrude",
                },
            },
        ];
        let text = "\
surface Square Extrude(loop=Rim)
surface Lean Ruled(low=Rim, high=Top)
run Pocket(floor=Floor, leave = 0.3 ,feed=800)  # kept
run Side(walls=Square,
    leave=0.2)
run Side(walls=Lean, leave=0.2)
run Side(walls=Gone, leave=0.2)
run Face(on=Floor, leave=0.1)
";
        let renamed = |text: &str| {
            let mut found = statements(text).expect("cut");
            let mut swaps = Swaps::new();
            for s in &mut found {
                let line = s.word.clone();
                s.new_words(TABLE, &line, &mut swaps)?;
            }
            let declared: Vec<Declared> = found.iter().filter_map(Statement::declares).collect();
            for s in &mut found {
                s.new_words_where(TABLE, &declared, &mut swaps)?;
            }
            Ok::<_, ProjectError>((found, swaps))
        };
        let (found, swaps) = renamed(text).expect("renamed");
        let fields = |at: usize| -> Vec<(&str, &str)> {
            let body = found[at].body.as_ref().expect("a bracket");
            body.fields().map(|(n, _, at)| (n, &text[at])).collect()
        };
        // Both words, each with the value, standing on the one's bytes,
        // in the place the one stood.
        assert_eq!(
            fields(2),
            [
                ("floor", "Floor"),
                ("leave_floor", "0.3"),
                ("leave_wall", "0.3"),
                ("feed", "800")
            ]
        );
        let body = found[2].body.as_ref().expect("a bracket");
        assert_eq!(body.field_at("leave_floor"), body.field_at("leave_wall"));
        // Old beside walls that are an `Extrude`, and nowhere else: not
        // beside ruled walls, walls the text does not declare, or in a
        // statement of a kind the table does not say.
        assert_eq!(fields(3), [("walls", "Square"), ("leave_wall", "0.2")]);
        assert_eq!(fields(4), [("walls", "Lean"), ("leave", "0.2")]);
        assert_eq!(fields(5), [("walls", "Gone"), ("leave", "0.2")]);
        assert_eq!(fields(6), [("on", "Floor"), ("leave", "0.1")]);
        // Written anew, the second word is a field after the first, and
        // every other byte stays.
        let written = swapped(text, swaps);
        assert_eq!(
            written,
            text.replacen("leave = 0.3 ,", "leave_floor = 0.3, leave_wall=0.3 ,", 1)
                .replacen("    leave=0.2)", "    leave_wall=0.2)", 1)
        );
        // Which reads as the same, with nothing old in it.
        let (again, none) = renamed(&written).expect("renamed");
        assert!(none.is_empty());
        let said = |found: &[Statement]| -> Vec<Vec<(String, String)>> {
            found
                .iter()
                .map(|s| {
                    let body = s.body.as_ref().expect("a bracket");
                    let fields = body.fields();
                    fields
                        .map(|(n, v, _)| (n.to_string(), v.to_string()))
                        .collect()
                })
                .collect()
        };
        assert_eq!(said(&again), said(&found));
        // Under the old word and either new one, it is said twice.
        for (new, twice) in [("leave_wall", "leave_wall"), ("leave_floor", "leave_floor")] {
            let both = format!("run Pocket(leave=1, {new}=2)");
            assert_eq!(
                renamed(&both).err().map(|e| e.fault),
                Some(Fault::Twice(twice.to_string()))
            );
        }
        let both = "surface W Extrude(loop=R)\nrun Side(walls=W, leave_wall=1, leave=2)";
        assert_eq!(
            renamed(both).err().map(|e| (e.line, e.fault)),
            Some((2, Fault::Twice("leave_wall".to_string())))
        );
    }

    #[test]
    fn only_plain_finite_numbers_are_numbers() {
        assert_eq!(number("-3.5"), Some(-3.5));
        assert_eq!(number("1e-3"), Some(0.001));
        assert_eq!(number("inf"), None);
        assert_eq!(number("NaN"), None);
        assert_eq!(number("1e999"), None);
        assert_eq!(number(""), None);
        assert_eq!(numbers::<3>("0 0 -5"), Some([0.0, 0.0, -5.0]));
        assert_eq!(numbers::<3>("0 0"), None);
        assert_eq!(numbers::<2>("0 0 1"), None);
    }
}
