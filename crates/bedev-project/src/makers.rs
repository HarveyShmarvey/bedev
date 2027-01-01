//! Tools from makers, in the one form the app accepts: a text of sources
//! and of tools, each tool a row that names where it came from. Whoever
//! turned a maker's table or page into this text is not trusted: every
//! row is checked, and one that is unfit is said with its line and why
//! and is left out.
//!
//! A tool states three things apart: its shape, where it cuts, and its
//! kind, which says what it is used for. No length says two of them.

use std::fmt;

use bedev_math::Portable;

use crate::read::quoted;
use crate::takes::TAKES;
use crate::text::{statements_apart, version, Body, Statement, VERSION_WORD};
use crate::{Fault, Line, ProjectError, Unit};

/// The version of the format this build writes and the newest it reads.
const VERSION: u32 = 1;

/// The kinds of tool a row may be, with the fields each must state
/// beside the ones every tool must, and the ones it may.
const KINDS: [(&str, &[&str], &[&str]); 9] = [
    ("Endmill", &["dia", "flute_len"], &["corner_radius"]),
    ("Ballmill", &["dia", "flute_len"], &[]),
    ("Drill", &["dia", "flute_len", "point"], &[]),
    ("Reamer", &["dia", "flute_len"], &[]),
    ("BoringBar", &["dia", "flute_len"], &[]),
    ("Tap", &["dia", "flute_len", "pitch", "hole_dia"], &[]),
    (
        "TSlotCutter",
        &["dia", "flute_len", "neck_dia", "neck_len"],
        &[],
    ),
    (
        "ChamferMill",
        &["dia", "angle", "tip_dia"],
        &["flute_len", "gauge_dia", "gauge_z"],
    ),
    (
        "CornerRounder",
        &["dia", "radius", "pilot"],
        &["flute_len", "effective_dia", "gauge_z"],
    ),
];

/// What every tool must state, whatever its kind.
const MUST: [&str; 4] = ["part", "source", "overall_len", "shank_dia"];

/// What every tool may state, whatever its kind.
const MAY: [&str; 9] = [
    "called",
    "neck_dia",
    "neck_len",
    "cuts_from",
    "cuts_to",
    "end",
    "flute_count",
    "sold_for",
    "checked",
];

/// The fields that are lengths, written in the text's unit.
const LENGTHS: [&str; 17] = [
    "dia",
    "overall_len",
    "shank_dia",
    "flute_len",
    "neck_dia",
    "neck_len",
    "cuts_from",
    "cuts_to",
    "corner_radius",
    "pitch",
    "hole_dia",
    "tip_dia",
    "gauge_dia",
    "gauge_z",
    "radius",
    "pilot",
    "effective_dia",
];

/// The fields that are numbers and no lengths.
const NUMBERS: [&str; 3] = ["point", "angle", "flute_count"];

/// Taken a source's rows were made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// The maker's own table, its fields copied.
    Export,
    /// A table someone rearranged.
    Reshaped,
    /// Read out of something written for people, such as a page.
    Parsed,
    /// Entered by hand from the tool or its box.
    Typed,
}

impl Taken {
    fn of(word: &str) -> Option<Taken> {
        match word {
            "export" => Some(Taken::Export),
            "reshaped" => Some(Taken::Reshaped),
            "parsed" => Some(Taken::Parsed),
            "typed" => Some(Taken::Typed),
            _ => None,
        }
    }
}

/// Where a group of rows came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub name: String,
    pub maker: String,
    /// The file or the page the rows were taken from.
    pub from: String,
    pub how: Taken,
    /// The day it was taken, as written.
    pub read: String,
    pub line: usize,
}

/// A tool a maker sells, as a row that is fit says it. Lengths are in
/// millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct MakerTool {
    /// The kind of tool, as `Endmill`.
    pub kind: String,
    /// The maker's own number for it.
    pub part: String,
    /// The source it came from: its place in [`MakerTools::sources`].
    pub source: usize,
    /// The maker's own name for it. It decides nothing.
    pub called: Option<String>,
    /// The material the maker sells it for, in the maker's word.
    pub sold_for: Option<String>,
    /// Whether a person has held the row against the maker's page or
    /// the tool.
    pub checked: bool,
    /// Whether the end may go into material along the axis, where the
    /// row says so and does not leave it to the kind.
    pub end: Option<bool>,
    /// Its lengths in millimetres and its other numbers, each by the
    /// name of its field, in the order written.
    pub numbers: Vec<(&'static str, f64)>,
    pub line: usize,
}

/// Why a tool that is fit is not written as a library's tool.
#[derive(Debug, Clone, PartialEq)]
pub enum NotTaken {
    /// Its row says where it cuts, which a library's tool cannot say.
    SaysWhereItCuts,
    /// A library's tool of its kind must state a field its row does not.
    Lacks(&'static str),
}

impl fmt::Display for NotTaken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotTaken::SaysWhereItCuts => write!(
                f,
                "its row says where it cuts, which a library's tool cannot say"
            ),
            NotTaken::Lacks(field) => write!(
                f,
                "a library's tool of its kind states `{field}`, and its row does not"
            ),
        }
    }
}

/// A maker's tool as a library's tool states it.
#[derive(Debug, Clone, PartialEq)]
pub struct ForLibrary {
    /// The fields and their values, lengths in the library's unit.
    pub fields: Vec<(&'static str, String)>,
    /// What the library notes of it: its maker, the maker's number, what
    /// it is sold for, and that no person has checked it where that is
    /// so.
    pub note: String,
    /// The fields of its row a library's tool of its kind does not have.
    pub left_out: Vec<&'static str>,
}

/// A length in millimetres as a text in `units` writes it: to a
/// thousandth of a millimetre or a ten-thousandth of an inch, with no
/// noughts after the last digit that says something.
fn written(mm: f64, units: Unit) -> String {
    let places = match units {
        Unit::Mm => 3,
        Unit::Inch => 4,
    };
    let said = bedev_math::said(mm / units.mm(), places);
    match said.contains('.') {
        true => said.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => said,
    }
}

impl MakerTool {
    /// The tool as a library whose lengths are in `units` states it.
    /// `sources` are those of the text it was read from.
    ///
    /// A chamfer mill whose row gauges no place on its cone is gauged
    /// half way up it, which is the same cone. How far a tool stands out
    /// of a holder no maker knows, and is not stated.
    pub fn for_library(&self, sources: &[Source], units: Unit) -> Result<ForLibrary, NotTaken> {
        let says = ["cuts_from", "cuts_to"];
        if self.end.is_some() || says.iter().any(|name| self.number(name).is_some()) {
            return Err(NotTaken::SaysWhereItCuts);
        }
        let takes = TAKES
            .iter()
            .find(|takes| takes.line == Line::Tool && takes.kind == Some(self.kind.as_str()));
        let mut numbers = self.numbers.clone();
        if self.kind == "ChamferMill" && self.number("gauge_dia").is_none() {
            let (dia, tip) = (self.number("dia"), self.number("tip_dia"));
            if let (Some(dia), Some(tip), Some(angle)) = (dia, tip, self.number("angle")) {
                // As written to the places a library keeps, the cone may
                // not come out wider at the tip than the tip is: the
                // height is rounded up and the diameter there down.
                let step = match units {
                    Unit::Mm => 0.001,
                    Unit::Inch => 0.0001 * units.mm(),
                };
                let slope = 2.0 * (angle / 2.0).to_radians().ptan();
                let up = ((dia - tip) / 2.0 / slope / step - 1e-9).ceil() * step;
                let across = ((tip + up * slope) / step + 1e-9).floor() * step;
                numbers.retain(|(name, _)| *name != "gauge_z");
                numbers.extend([("gauge_dia", across), ("gauge_z", up)]);
            }
        }
        let mut fields = Vec::new();
        let mut left_out = Vec::new();
        for (name, value) in &numbers {
            let has = takes.is_some_and(|t| t.needs.contains(name) || t.may.contains(name));
            match (has, LENGTHS.contains(name)) {
                (false, _) => left_out.push(*name),
                (true, true) => fields.push((*name, written(*value, units))),
                (true, false) => fields.push((*name, written(*value, Unit::Mm))),
            }
        }
        for need in takes.map_or(&[][..], |takes| takes.needs) {
            if !fields.iter().any(|(name, _)| name == need) {
                return Err(NotTaken::Lacks(need));
            }
        }
        let source = &sources[self.source];
        let mut note = format!("{} {}", source.maker, self.part);
        if let Some(sold_for) = &self.sold_for {
            note.push_str(&format!("; {sold_for}"));
        }
        if matches!(source.how, Taken::Parsed | Taken::Reshaped) && !self.checked {
            note.push_str("; not checked");
        }
        Ok(ForLibrary {
            fields,
            note,
            left_out,
        })
    }

    /// A length or a number of the tool, if its row states it.
    pub fn number(&self, name: &str) -> Option<f64> {
        let found = self.numbers.iter().find(|(n, _)| *n == name);
        found.map(|(_, v)| *v)
    }
}

/// Why a row is no tool here.
#[derive(Debug, Clone, PartialEq)]
pub enum WhyUnfit {
    /// The row is not written as a row is, or a value does not read.
    Read(Fault),
    /// No kind of tool has this name.
    Kind(String),
    /// A field its kind must state is not there.
    Lacks(&'static str),
    /// A field is one its kind does not have.
    NotOf { field: String, kind: String },
    /// A length or a number is not more than nothing.
    NotPositive(&'static str),
    /// The row names a source the text does not have.
    Source(String),
    /// One of two fields that go together is there alone.
    Alone(&'static str, &'static str),
    /// A length is not less than another it must be less than.
    NotLess(&'static str, &'static str),
    /// A corner's radius is more than half the diameter.
    Corner,
    /// A point's angle is not between 60 and 180 degrees.
    Point,
    /// The shank is not between a quarter of the diameter and eight
    /// times it.
    Shank,
    /// The tool is not between 3 and 60 times its shank long.
    Long,
    /// Another row of the same maker has the same number.
    Again { line: usize },
}

impl fmt::Display for WhyUnfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WhyUnfit::Read(fault) => write!(f, "{fault}"),
            WhyUnfit::Kind(kind) => write!(f, "no kind of tool is `{kind}`"),
            WhyUnfit::Lacks(field) => write!(f, "it does not state `{field}`"),
            WhyUnfit::NotOf { field, kind } => write!(f, "`{field}` is not of a `{kind}`"),
            WhyUnfit::NotPositive(field) => write!(f, "`{field}` is not more than nothing"),
            WhyUnfit::Source(name) => write!(f, "no `source` is named `{name}`"),
            WhyUnfit::Alone(has, lacks) => write!(f, "`{has}` is stated and `{lacks}` is not"),
            WhyUnfit::NotLess(less, more) => write!(f, "`{less}` is not less than `{more}`"),
            WhyUnfit::Corner => write!(f, "`corner_radius` is more than half of `dia`"),
            WhyUnfit::Point => write!(f, "`point` is not between 60 and 180 degrees"),
            WhyUnfit::Shank => write!(
                f,
                "`shank_dia` is not between a quarter of `dia` and eight times it"
            ),
            WhyUnfit::Long => write!(f, "`overall_len` is not between 3 and 60 times `shank_dia`"),
            WhyUnfit::Again { line } => write!(
                f,
                "the row at line {line} is of the same maker and has the same `part`"
            ),
        }
    }
}

/// A row that is no tool here: its line, the maker's number where it
/// states one, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct UnfitRow {
    pub line: usize,
    pub part: Option<String>,
    pub why: WhyUnfit,
}

/// What is said of a row that is fit, and offered all the same.
#[derive(Debug, Clone, PartialEq)]
pub enum Caution {
    /// Its source was rearranged or read from a page, and no person has
    /// checked the row.
    NotChecked(Taken),
    /// The row says where the tool cuts and does not leave it to its
    /// kind.
    SaysWhereItCuts,
    /// A length is written to more places than a tool is ground to.
    Places(&'static str),
}

impl fmt::Display for Caution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Caution::NotChecked(how) => {
                let how = match how {
                    Taken::Parsed => "was read from a page",
                    _ => "was rearranged",
                };
                write!(f, "its source {how} and the row is not `checked`")
            }
            Caution::SaysWhereItCuts => {
                write!(
                    f,
                    "it says where it cuts and does not leave that to its kind"
                )
            }
            Caution::Places(field) => write!(
                f,
                "`{field}` is written to more places than a tool is ground to"
            ),
        }
    }
}

/// Tools from makers, as a text says them: its sources, the tools whose
/// rows are fit, the rows that are not with why, and what is said of
/// rows that are fit, each with its line.
#[derive(Debug, Clone, PartialEq)]
pub struct MakerTools {
    pub units: Unit,
    pub sources: Vec<Source>,
    pub tools: Vec<MakerTool>,
    pub unfit: Vec<UnfitRow>,
    pub cautions: Vec<(usize, Caution)>,
}

fn fail<T>(line: usize, fault: Fault) -> Result<T, ProjectError> {
    Err(ProjectError { line, fault })
}

/// A field that is text between quotes, if the bracket holds it.
fn text(body: &mut Body, name: &'static str) -> Result<Option<String>, Fault> {
    match body.take(name) {
        None => Ok(None),
        Some((_, value)) => match quoted(value) {
            Some(inner) if !inner.is_empty() => Ok(Some(inner.to_string())),
            _ => Err(Fault::Value(name)),
        },
    }
}

/// A field that is `yes` or `no`, or the two words given.
fn either(body: &mut Body, name: &'static str, yes: &str, no: &str) -> Result<Option<bool>, Fault> {
    match body.take(name) {
        None => Ok(None),
        Some((_, value)) if value == yes => Ok(Some(true)),
        Some((_, value)) if value == no => Ok(Some(false)),
        Some(_) => Err(Fault::Value(name)),
    }
}

fn source(s: &mut Statement, sources: &[Source]) -> Result<Source, ProjectError> {
    const WAY: &str = "source Name(maker=\"...\", from=\"...\", how=export, read=\"...\")";
    let line = s.line;
    let name = s.rest.trim().to_string();
    let named = !name.is_empty() && !name.contains(char::is_whitespace);
    let Some(body) = s.body.as_mut().filter(|_| named) else {
        return fail(line, Fault::Written(WAY));
    };
    if sources.iter().any(|known| known.name == name) {
        return fail(line, Fault::Named(name));
    }
    let needed = |found: Result<Option<String>, Fault>, field: &'static str| match found {
        Ok(Some(text)) => Ok(text),
        Ok(None) => fail(line, Fault::Missing(field)),
        Err(fault) => fail(line, fault),
    };
    let maker = needed(text(body, "maker"), "maker")?;
    let from = needed(text(body, "from"), "from")?;
    let read = needed(text(body, "read"), "read")?;
    let how = match body.take("how") {
        None => return fail(line, Fault::Missing("how")),
        Some((at, word)) => match Taken::of(word) {
            Some(how) => how,
            None => return fail(at, Fault::Value("how")),
        },
    };
    body.done(false)?;
    Ok(Source {
        name,
        maker,
        from,
        how,
        read,
        line,
    })
}

/// Taken many digits a number's text has after its point.
fn places(text: &str) -> usize {
    text.split_once('.').map_or(0, |(_, after)| after.len())
}

/// Reads one row as a tool, or says why it is none.
fn tool(
    s: &mut Statement,
    units: Unit,
    sources: &[Source],
) -> Result<(MakerTool, Vec<Caution>), WhyUnfit> {
    let kind = s.rest.trim().to_string();
    let Some(&(_, must, may)) = KINDS.iter().find(|(name, _, _)| *name == kind) else {
        return Err(WhyUnfit::Kind(kind));
    };
    let line = s.line;
    let Some(body) = s.body.as_mut() else {
        return Err(WhyUnfit::Read(Fault::Written(
            "tool Kind(part=\"...\", ...)",
        )));
    };
    let names: Vec<String> = body.fields().map(|(name, _, _)| name.to_string()).collect();
    for name in &names {
        let known = |list: &[&str]| list.contains(&name.as_str());
        if !(known(&MUST) || known(&MAY) || known(must) || known(may)) {
            return Err(WhyUnfit::NotOf {
                field: name.clone(),
                kind,
            });
        }
    }
    for field in MUST.iter().chain(must) {
        if !names.iter().any(|name| name == field) {
            return Err(WhyUnfit::Lacks(field));
        }
    }
    let part = text(body, "part")
        .map_err(WhyUnfit::Read)?
        .unwrap_or_default();
    let called = text(body, "called").map_err(WhyUnfit::Read)?;
    let sold_for = text(body, "sold_for").map_err(WhyUnfit::Read)?;
    let checked = either(body, "checked", "yes", "no").map_err(WhyUnfit::Read)?;
    let end = either(body, "end", "cuts", "no").map_err(WhyUnfit::Read)?;
    let named = body.take("source").map(|(_, name)| name.to_string());
    let named = named.unwrap_or_default();
    let Some(source) = sources.iter().position(|known| known.name == named) else {
        return Err(WhyUnfit::Source(named));
    };
    let per = units.mm();
    let most = match units {
        Unit::Mm => 5,
        Unit::Inch => 6,
    };
    let mut numbers = Vec::new();
    let mut cautions = Vec::new();
    for name in LENGTHS.iter().chain(&NUMBERS) {
        let written = body.take(name).map(|(_, value)| value.to_string());
        let Some(written) = written else {
            continue;
        };
        let Some(value) = crate::text::number(&written).filter(|v| v.is_finite()) else {
            return Err(WhyUnfit::Read(Fault::Value(name)));
        };
        // Only where the cutting begins may be at the tip itself.
        if value < 0.0 || (value == 0.0 && *name != "cuts_from") {
            return Err(WhyUnfit::NotPositive(name));
        }
        let length = LENGTHS.contains(name);
        if length && places(&written) > most {
            cautions.push(Caution::Places(name));
        }
        numbers.push((*name, if length { value * per } else { value }));
    }
    body.done(false).map_err(|e| WhyUnfit::Read(e.fault))?;
    let tool = MakerTool {
        kind,
        part,
        source,
        called,
        sold_for,
        checked: checked.unwrap_or(false),
        end,
        numbers,
        line,
    };
    let has = |name: &str| tool.number(name);
    for (one, other) in [("neck_dia", "neck_len"), ("neck_len", "neck_dia")] {
        if has(one).is_some() && has(other).is_none() {
            return Err(WhyUnfit::Alone(one, other));
        }
    }
    let less = [
        ("flute_len", "overall_len"),
        ("cuts_from", "cuts_to"),
        ("flute_len", "neck_len"),
        ("neck_len", "overall_len"),
        ("neck_dia", "dia"),
        ("hole_dia", "dia"),
    ];
    for (small, large) in less {
        if let (Some(a), Some(b)) = (has(small), has(large)) {
            if a >= b {
                return Err(WhyUnfit::NotLess(small, large));
            }
        }
    }
    let (dia, shank, overall) = (has("dia"), has("shank_dia"), has("overall_len"));
    let (Some(dia), Some(shank), Some(overall)) = (dia, shank, overall) else {
        return Err(WhyUnfit::Lacks("dia"));
    };
    if has("cuts_to").is_some_and(|to| to > overall) {
        return Err(WhyUnfit::NotLess("cuts_to", "overall_len"));
    }
    if has("corner_radius").is_some_and(|r| r > dia / 2.0) {
        return Err(WhyUnfit::Corner);
    }
    if has("point").is_some_and(|p| !(60.0..=180.0).contains(&p)) {
        return Err(WhyUnfit::Point);
    }
    if !(dia / 4.0..=dia * 8.0).contains(&shank) {
        return Err(WhyUnfit::Shank);
    }
    if !(shank * 3.0..=shank * 60.0).contains(&overall) {
        return Err(WhyUnfit::Long);
    }
    let how = sources[source].how;
    if matches!(how, Taken::Parsed | Taken::Reshaped) && !tool.checked {
        cautions.push(Caution::NotChecked(how));
    }
    if tool.end.is_some() || has("cuts_from").is_some() || has("cuts_to").is_some() {
        cautions.push(Caution::SaysWhereItCuts);
    }
    Ok((tool, cautions))
}

impl MakerTools {
    /// Reads a text of tools from makers. What is refused whole is a
    /// text whose version this build does not read, whose unit is not
    /// said once, or one of whose sources does not read, for then no row
    /// of it is known. A row that is unfit is left out and said.
    pub fn read(text: &str) -> Result<MakerTools, ProjectError> {
        let (cut, faults) = statements_apart(text);
        let mut said = None;
        let mut found = Vec::new();
        for s in cut {
            match s.word == VERSION_WORD {
                true => version(&s, &mut said, VERSION)?,
                false => found.push(s),
            }
        }
        let mut units = None;
        for s in &found {
            if s.word == "units" {
                let unit = Unit::of(&s.rest).filter(|_| s.body.is_none());
                let Some(unit) = unit else {
                    return fail(s.line, Fault::Written("units mm or units inch"));
                };
                if units.replace(unit).is_some() {
                    return fail(s.line, Fault::Twice("units".to_string()));
                }
            }
        }
        let Some(units) = units else {
            return fail(text.lines().count().max(1), Fault::Missing("units"));
        };
        let mut sources = Vec::new();
        for s in found.iter_mut().filter(|s| s.word == "source") {
            let read = source(s, &sources)?;
            sources.push(read);
        }
        // A statement that cannot be cut into its fields is a row that
        // is left out, whatever it was to be.
        let unfit = faults.into_iter().map(|e| UnfitRow {
            line: e.line,
            part: None,
            why: WhyUnfit::Read(e.fault),
        });
        let mut read = MakerTools {
            units,
            sources,
            tools: Vec::new(),
            unfit: unfit.collect(),
            cautions: Vec::new(),
        };
        for s in &mut found {
            match s.word.as_str() {
                "units" | "source" => {}
                "tool" => {
                    // The number is said of a row that is unfit, where it
                    // reads.
                    let part = s.body.as_ref().and_then(|body| {
                        let mut fields = body.fields();
                        let part = fields.find(|(name, _, _)| *name == "part");
                        part.and_then(|(_, value, _)| quoted(value).map(str::to_string))
                    });
                    match tool(s, units, &read.sources) {
                        Ok((tool, cautions)) => {
                            let line = tool.line;
                            read.cautions
                                .extend(cautions.into_iter().map(|c| (line, c)));
                            read.tools.push(tool);
                        }
                        Err(why) => read.unfit.push(UnfitRow {
                            line: s.line,
                            part,
                            why,
                        }),
                    }
                }
                word => return fail(s.line, Fault::Line(word.to_string())),
            }
        }
        // Two rows of one maker with one number: neither is known to be
        // the tool, so both are left out.
        let maker = |tool: &MakerTool| read.sources[tool.source].maker.clone();
        let mut again = Vec::new();
        for (at, tool) in read.tools.iter().enumerate() {
            let same = |other: &&MakerTool| {
                other.line != tool.line && other.part == tool.part && maker(other) == maker(tool)
            };
            if let Some(other) = read.tools.iter().find(same) {
                again.push((at, other.line));
            }
        }
        for (at, line) in again.into_iter().rev() {
            let tool = read.tools.remove(at);
            read.cautions.retain(|(of, _)| *of != tool.line);
            read.unfit.push(UnfitRow {
                line: tool.line,
                part: Some(tool.part),
                why: WhyUnfit::Again { line },
            });
        }
        read.unfit.sort_by_key(|unfit| unfit.line);
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "version 1\nunits mm\n\
        source H1(maker=\"Helical\", from=\"mills.dat\", how=export, read=\"2026-12-31\")\n\
        source O1(maker=\"OSG\", from=\"page 36\", how=parsed, read=\"2026-12-31\")\n";

    const MILL: &str = "part=\"M1\", source=H1, dia=6, overall_len=63, shank_dia=6, flute_len=12";

    fn read(rows: &str) -> MakerTools {
        MakerTools::read(&format!("{HEAD}{rows}")).expect("the text reads")
    }

    /// The one reason a text of one row gives for leaving it out.
    fn why(row: &str) -> WhyUnfit {
        let read = read(row);
        assert!(read.tools.is_empty(), "{:?}", read.tools);
        let [unfit] = read.unfit.as_slice() else {
            panic!("{:?}", read.unfit);
        };
        assert_eq!(unfit.line, 5);
        unfit.why.clone()
    }

    #[test]
    fn a_row_that_is_fit_is_a_tool_in_millimetres_with_where_it_came_from() {
        let read = read(&format!(
            "tool Endmill({MILL}, corner_radius=0.5, called=\"bull nose\", sold_for=\"steel\")\n\
             tool Drill(part=\"D1\", source=O1, dia=3.4, point=140, overall_len=86,\n\
             shank_dia=4, flute_len=31, checked=yes)\n"
        ));
        assert!(read.unfit.is_empty(), "{:?}", read.unfit);
        assert!(read.cautions.is_empty(), "{:?}", read.cautions);
        let [mill, drill] = read.tools.as_slice() else {
            panic!("{:?}", read.tools);
        };
        assert_eq!((mill.kind.as_str(), mill.part.as_str()), ("Endmill", "M1"));
        assert_eq!(read.sources[mill.source].maker, "Helical");
        assert_eq!(mill.called.as_deref(), Some("bull nose"));
        assert_eq!(mill.number("corner_radius"), Some(0.5));
        assert_eq!(mill.number("cuts_to"), None);
        assert!(drill.checked && drill.number("point") == Some(140.0));

        // In inches a length is the same tool, and an angle is itself.
        let inch = MakerTools::read(
            "version 1\nunits inch\n\
             source H1(maker=\"Helical\", from=\"a\", how=typed, read=\"today\")\n\
             tool Drill(part=\"D\", source=H1, dia=0.25, point=118, overall_len=4,\n\
             shank_dia=0.25, flute_len=2.5)\n",
        )
        .expect("read");
        let drill = &inch.tools[0];
        assert!((drill.number("dia").unwrap() - 6.35).abs() < 1e-12);
        assert_eq!(drill.number("point"), Some(118.0));
    }

    #[test]
    fn every_length_of_a_tool_is_in_the_unit_of_its_text() {
        // Each field a kind has, but the angles and the count of flutes,
        // is a length: written in inches it is 25.4 times as much.
        let counted = ["point", "angle", "flute_count"];
        let text = "version 1\nunits inch\n\
             source A(maker=\"M\", from=\"f\", how=typed, read=\"d\")\n\
             tool CornerRounder(part=\"R\", source=A, dia=0.5, radius=0.125, pilot=0.2,\n\
             overall_len=2.5, shank_dia=0.5, flute_len=0.2, effective_dia=0.25, gauge_z=0.125)\n";
        let read = MakerTools::read(text).expect("read");
        assert!(read.unfit.is_empty(), "{:?}", read.unfit);
        let rounder = &read.tools[0];
        assert!((rounder.number("effective_dia").unwrap() - 6.35).abs() < 1e-12);
        for (_, must, may) in KINDS {
            for field in must.iter().chain(may.iter()).chain(&MUST).chain(&MAY) {
                let text = ["part", "source", "called", "end", "sold_for", "checked"];
                let known = LENGTHS.contains(field) || counted.contains(field);
                assert!(known || text.contains(field), "{field}");
            }
        }
    }

    #[test]
    fn a_row_that_is_unfit_is_left_out_with_its_line_and_why_and_the_rest_is_read() {
        let row = |kind: &str, fields: &str| format!("tool {kind}({fields})\n");
        let mill = |more: &str| row("Endmill", &format!("{MILL}{more}"));
        assert_eq!(
            why(&row("TaperMill", MILL)),
            WhyUnfit::Kind("TaperMill".into())
        );
        assert_eq!(
            why(&row(
                "Endmill",
                "part=\"M1\", source=H1, dia=6, shank_dia=6, flute_len=12"
            )),
            WhyUnfit::Lacks("overall_len")
        );
        assert_eq!(
            why(&mill(", point=140")),
            WhyUnfit::NotOf {
                field: "point".into(),
                kind: "Endmill".into()
            }
        );
        assert_eq!(
            why(&mill(", dia=6")),
            WhyUnfit::Read(Fault::Twice("dia".into()))
        );
        assert_eq!(
            why(&row(
                "Endmill",
                &MILL.replace("flute_len=12", "flute_len=0")
            )),
            WhyUnfit::NotPositive("flute_len")
        );
        assert_eq!(
            why(&row("Endmill", &MILL.replace("source=H1", "source=H9"))),
            WhyUnfit::Source("H9".into())
        );
        assert_eq!(
            why(&mill(", neck_dia=5")),
            WhyUnfit::Alone("neck_dia", "neck_len")
        );
        assert_eq!(
            why(&row(
                "Endmill",
                &MILL.replace("flute_len=12", "flute_len=63")
            )),
            WhyUnfit::NotLess("flute_len", "overall_len")
        );
        assert_eq!(
            why(&mill(", neck_dia=6, neck_len=20")),
            WhyUnfit::NotLess("neck_dia", "dia")
        );
        assert_eq!(
            why(&mill(", cuts_to=64")),
            WhyUnfit::NotLess("cuts_to", "overall_len")
        );
        assert_eq!(why(&mill(", corner_radius=3.5")), WhyUnfit::Corner);
        assert_eq!(
            why(&row(
                "Drill",
                "part=\"D\", source=H1, dia=3.4, point=40, overall_len=86, shank_dia=4, flute_len=31"
            )),
            WhyUnfit::Point
        );
        // A column read as another: the overall length as the shank.
        assert_eq!(
            why(&row(
                "Endmill",
                &MILL.replace("shank_dia=6", "shank_dia=63")
            )),
            WhyUnfit::Shank
        );
        assert_eq!(
            why(&row(
                "Endmill",
                &MILL.replace("overall_len=63", "overall_len=13")
            )),
            WhyUnfit::Long
        );
        assert!(matches!(why(&mill(", checked=maybe")), WhyUnfit::Read(_)));

        // A row that is unfit takes nothing else with it.
        let read = read(&format!("{}{}", mill(", point=1"), mill("")));
        assert_eq!((read.tools.len(), read.unfit.len()), (1, 1));
        assert_eq!(read.unfit[0].part.as_deref(), Some("M1"));
    }

    #[test]
    fn a_fit_tool_is_stated_as_a_librarys_tool_reads_it_with_what_it_came_from() {
        let read = read(&format!(
            "tool Endmill({MILL}, flute_count=3, sold_for=\"aluminum\")\n\
             tool Drill(part=\"D1\", source=O1, dia=3.4, point=140, overall_len=86,\n\
             shank_dia=4, flute_len=31)\n\
             tool ChamferMill(part=\"C1\", source=H1, dia=12, angle=90, tip_dia=0.5,\n\
             overall_len=75, shank_dia=12, flute_len=5.75)\n\
             tool Drill(part=\"DM\", source=H1, dia=6, point=90, overall_len=63, shank_dia=6,\n\
             flute_len=12, cuts_to=10)\n\
             tool CornerRounder(part=\"R1\", source=H1, dia=6, radius=1, pilot=3.9,\n\
             overall_len=63, shank_dia=6)\n"
        ));
        assert!(read.unfit.is_empty(), "{:?}", read.unfit);
        let stated = |at: usize, units| read.tools[at].for_library(&read.sources, units);
        let text = |tool: &ForLibrary| {
            let fields: Vec<String> = tool
                .fields
                .iter()
                .map(|(n, v)| format!("{n}={v}"))
                .collect();
            fields.join(", ")
        };
        let mill = stated(0, Unit::Mm).expect("a mill");
        assert_eq!(
            text(&mill),
            "dia=6, overall_len=63, shank_dia=6, flute_len=12, flute_count=3"
        );
        assert_eq!(mill.note, "Helical M1; aluminum");
        assert!(mill.left_out.is_empty());
        // In a library of inches the lengths are inches and the count is
        // itself.
        let inch = stated(0, Unit::Inch).expect("a mill");
        assert!(text(&inch).starts_with("dia=0.2362, overall_len=2.4803, "));
        assert!(text(&inch).ends_with("flute_count=3"));
        // A row read from a page that no person has checked says so.
        assert_eq!(
            stated(1, Unit::Mm).expect("a drill").note,
            "OSG D1; not checked"
        );
        // A cone gauged nowhere is gauged half way up: the same cone.
        let chamfer = stated(2, Unit::Mm).expect("a chamfer mill");
        let gauged = text(&chamfer);
        assert!(gauged.ends_with(", gauge_z=2.875"), "{gauged}");
        assert!(gauged.contains("gauge_dia=6.25,") || gauged.contains("gauge_dia=6.249,"));
        // A cone that does not come out even is never wider at its tip
        // than its row says, as it is written.
        let odd = MakerTools::read(&format!(
            "{HEAD}tool ChamferMill(part=\"C\", source=H1, dia=12.7, angle=82, tip_dia=0.254,\n\
             overall_len=76.2, shank_dia=12.7)\n"
        ))
        .expect("read");
        for units in [Unit::Mm, Unit::Inch] {
            let taken = odd.tools[0]
                .for_library(&odd.sources, units)
                .expect("taken");
            let of = |name: &str| {
                let found = taken.fields.iter().find(|(n, _)| *n == name);
                found.expect("stated").1.parse::<f64>().expect("a number")
            };
            let slope = 2.0 * 41.0_f64.to_radians().ptan();
            assert!(of("gauge_dia") - of("gauge_z") * slope <= of("tip_dia"));
        }
        assert_eq!(chamfer.left_out, ["flute_len"]);
        assert_eq!(stated(3, Unit::Mm), Err(NotTaken::SaysWhereItCuts));
        assert_eq!(stated(4, Unit::Mm), Err(NotTaken::Lacks("effective_dia")));

        // What is stated is a tool a library reads, whatever the kind.
        for (at, tool) in read.tools.iter().enumerate().take(3) {
            let taken = stated(at, Unit::Mm).expect("taken");
            let fields: Vec<(&str, &str)> =
                taken.fields.iter().map(|(n, v)| (*n, v.as_str())).collect();
            let library = crate::Library::read("units mm\n").expect("a library");
            let written = library
                .add_tool("T1", &tool.kind, &fields, Some(&taken.note))
                .expect("it reads");
            let held = crate::Library::read(&written).expect("it reads again");
            assert_eq!(
                held.tools[0].tool.tool.overall_len,
                tool.number("overall_len")
            );
        }
    }

    #[test]
    fn two_rows_of_one_maker_with_one_number_are_both_left_out() {
        let mill = format!("tool Endmill({MILL})\n");
        let other = mill
            .replace("source=H1", "source=O1")
            .replace('\n', ", checked=yes)\n");
        let other = other.replace("), checked=yes)", ", checked=yes)");
        let read = read(&format!("{mill}{mill}{other}"));
        // The third is another maker's, and its number is its own.
        assert_eq!(read.tools.len(), 1);
        assert_eq!(read.sources[read.tools[0].source].maker, "OSG");
        let lines: Vec<(usize, &WhyUnfit)> = read.unfit.iter().map(|u| (u.line, &u.why)).collect();
        assert_eq!(
            lines,
            [
                (5, &WhyUnfit::Again { line: 6 }),
                (6, &WhyUnfit::Again { line: 5 })
            ]
        );
    }

    #[test]
    fn what_is_fit_and_still_to_be_looked_at_is_said_and_the_tool_is_offered() {
        let read = read(&format!(
            "tool Endmill({})\n\
             tool Drill(part=\"DM\", source=H1, dia=6, point=90, overall_len=63, shank_dia=6,\n\
             flute_len=12, cuts_to=10, end=cuts)\n\
             tool Endmill({})\n",
            MILL.replace("source=H1", "source=O1"),
            MILL.replace("part=\"M1\"", "part=\"M2\"")
                .replace("source=H1, dia=6,", "source=H1, dia=6.3500001,"),
        ));
        assert!(read.unfit.is_empty(), "{:?}", read.unfit);
        assert_eq!(read.tools.len(), 3);
        assert_eq!(
            read.cautions,
            [
                (5, Caution::NotChecked(Taken::Parsed)),
                (6, Caution::SaysWhereItCuts),
                (8, Caution::Places("dia")),
            ]
        );
        // A drill that cuts with its side says so, and is a drill still.
        let mill = &read.tools[1];
        assert_eq!((mill.kind.as_str(), mill.end), ("Drill", Some(true)));
        assert_eq!(mill.number("cuts_to"), Some(10.0));
    }

    #[test]
    fn a_text_whose_rows_cannot_be_known_is_refused_whole() {
        let refused = |text: &str| MakerTools::read(text).expect_err("refused");
        assert_eq!(refused("version 1\n").fault, Fault::Missing("units"));
        assert!(matches!(
            refused("version 1\nunits mm\nunits mm\n").fault,
            Fault::Twice(_)
        ));
        let no_how = "version 1\nunits mm\nsource A(maker=\"M\", from=\"f\", read=\"d\")\n";
        assert_eq!(refused(no_how).fault, Fault::Missing("how"));
        let twice = format!("{HEAD}{}", HEAD.lines().nth(2).unwrap());
        assert!(matches!(refused(&twice).fault, Fault::Named(_)));
        assert!(matches!(
            refused(&format!("{HEAD}preset X\n")).fault,
            Fault::Line(_)
        ));
    }
}
