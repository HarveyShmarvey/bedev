//! A project's or a machine's text cut into statements, before any of it is understood.
//!
//! A statement is a line, or a line with a bracket that runs on until the
//! bracket closes. What is in the bracket is cut at commas and at line
//! ends into fields, `name=value`, and rows, which have no `=`.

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
    /// What stands between that word and the bracket, or the line's end.
    pub rest: String,
    /// The bytes of the text `rest` stands on.
    pub rest_at: Range<usize>,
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
    let mut out: Vec<Statement> = Vec::new();
    // The statement whose bracket is still open.
    let mut open: Option<Statement> = None;
    for (n, raw) in text.lines().enumerate() {
        let line = n + 1;
        let raw = match n {
            0 => raw.strip_prefix('\u{feff}').unwrap_or(raw),
            _ => raw,
        };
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
                return fail(line, Fault::Bracket);
            }
            let (word, between) = head
                .split_once(char::is_whitespace)
                .unwrap_or((head, &head[head.len()..]));
            let between = between.trim();
            let statement = Statement {
                line,
                last: line,
                word: word.to_string(),
                rest: between.to_string(),
                rest_at: at(text, between),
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
                    open = Some(statement);
                    rest = after;
                }
            }
        }
        let Some(statement) = open.as_mut() else {
            continue;
        };
        let (inside, closes) = match rest.find(')') {
            Some(at) if !rest[at + 1..].trim().is_empty() => return fail(line, Fault::Bracket),
            Some(at) => (&rest[..at], true),
            None => (rest, false),
        };
        if inside.contains('(') {
            // On a line below, it is the next statement's: the one it
            // was read into was never closed.
            return match statement.line == line {
                true => fail(line, Fault::Bracket),
                false => fail(statement.line, Fault::Open { by: Some(line) }),
            };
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
                        return fail(line, Fault::Twice(name.to_string()));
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
            out.extend(open.take());
        }
    }
    match open {
        Some(statement) => fail(statement.line, Fault::Open { by: None }),
        None => Ok(out),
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
            (word, from + within.start..from + within.end)
        })
    }
}

impl Body {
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
