//! A tool maker's catalogue, read as it comes: tables of tools, one row a
//! tool, whose columns the maker named. A catalogue's own text says where
//! each table is and which of its columns holds what a tool states, so no
//! maker's layout is known here. Nothing of a catalogue is in a library
//! until a tool found in it is written there as a `tool` statement.

use std::fmt;

use crate::read::quoted;
use crate::text::versioned;
use crate::{Fault, ProjectError, Unit};

/// The version of the format this build writes and the newest it reads.
const VERSION: u32 = 1;

/// The kinds of tool a table may hold: the ones a tool found is written
/// as with nothing made up.
pub const KINDS: [&str; 3] = ["Endmill", "Ballmill", "Drill"];

/// What a table's column may hold of a tool, by the word a catalogue
/// names it with. Each but `part` and `said` is a tool's field of the
/// same name.
const COLUMNS: [&str; 9] = [
    "part",
    "said",
    "dia",
    "corner_radius",
    "flute_len",
    "shank_dia",
    "neck_dia",
    "neck_len",
    "point",
];

/// Why a catalogue or one of its tables does not read.
#[derive(Debug, Clone, PartialEq)]
pub enum CatalogueError {
    /// The catalogue's own text, at a line.
    Read(ProjectError),
    /// A line that states something of a table stands before any table.
    NoTable { line: usize, word: String },
    /// A table's kind is none a tool found can be written as.
    Kind { line: usize, kind: String },
    /// A table states a thing twice.
    Twice { line: usize, word: String },
    /// A table does not state something it must.
    Lacks { line: usize, word: &'static str },
    /// A table's file has no line that names its columns.
    NoHead { file: String },
    /// A table's file names no column a catalogue says it has.
    NoColumn { file: String, column: String },
}

impl fmt::Display for CatalogueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatalogueError::Read(e) => write!(f, "{e}"),
            CatalogueError::NoTable { line, word } => {
                write!(f, "line {line}: `{word}` stands before any `table`")
            }
            CatalogueError::Kind { line, kind } => write!(
                f,
                "line {line}: no table of `{kind}` is read; a table is of {}",
                KINDS.map(|k| format!("`{k}`")).join(", ")
            ),
            CatalogueError::Twice { line, word } => {
                write!(f, "line {line}: `{word}` is stated twice for one table")
            }
            CatalogueError::Lacks { line, word } => {
                write!(f, "line {line}: the table does not state `{word}`")
            }
            CatalogueError::NoHead { file } => {
                write!(f, "{file}: no line names its columns")
            }
            CatalogueError::NoColumn { file, column } => {
                write!(f, "{file}: it has no column `{column}`")
            }
        }
    }
}

impl std::error::Error for CatalogueError {}

fn fail<T>(line: usize, fault: Fault) -> Result<T, CatalogueError> {
    Err(CatalogueError::Read(ProjectError { line, fault }))
}

/// One table of a catalogue: a file of rows, the kind of tool each row
/// is, the unit its lengths are in, and its columns.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// The table's file as the catalogue writes it: a whole path, or one
    /// from the folder the catalogue's file is in.
    pub file: String,
    /// The kind of tool, as `Endmill`.
    pub kind: String,
    /// The unit the lengths in the columns named here are written in.
    pub units: Unit,
    /// What stands between two fields of a row.
    pub between: char,
    /// The word the line that names the columns begins with, where the
    /// table has one. Without it the first line names them.
    pub head: Option<String>,
    /// The word a row begins with, where rows are so marked. Without it
    /// every line after the one that names the columns is a row.
    pub rows: Option<String>,
    /// What the table's columns hold: a word of [`COLUMNS`] and the name
    /// the file gives the column.
    pub columns: Vec<(&'static str, String)>,
    /// The line the table begins on, from one.
    pub line: usize,
}

/// A catalogue, as its text says it: its tables in the order written.
#[derive(Debug, Clone, PartialEq)]
pub struct Catalogue {
    pub tables: Vec<Table>,
}

impl Catalogue {
    /// Reads a catalogue's text.
    pub fn read(text: &str) -> Result<Catalogue, CatalogueError> {
        let found = versioned(text, VERSION).map_err(CatalogueError::Read)?;
        let mut tables: Vec<Table> = Vec::new();
        let mut units: Vec<bool> = Vec::new();
        let mut between: Vec<bool> = Vec::new();
        for s in found {
            if s.body.is_some() {
                return fail(s.line, Fault::Line(s.word.clone()));
            }
            if s.word == "table" {
                const WAY: &str = "table \"file\" Kind";
                let Some((file, kind)) = s.rest.rsplit_once(char::is_whitespace) else {
                    return fail(s.line, Fault::Written(WAY));
                };
                let Some(file) = quoted(file.trim()).filter(|f| !f.is_empty()) else {
                    return fail(s.line, Fault::Written(WAY));
                };
                if !KINDS.contains(&kind) {
                    return Err(CatalogueError::Kind {
                        line: s.line,
                        kind: kind.to_string(),
                    });
                }
                tables.push(Table {
                    file: file.to_string(),
                    kind: kind.to_string(),
                    units: Unit::Mm,
                    between: ',',
                    head: None,
                    rows: None,
                    columns: Vec::new(),
                    line: s.line,
                });
                units.push(false);
                between.push(false);
                continue;
            }
            let Some(table) = tables.last_mut() else {
                return Err(CatalogueError::NoTable {
                    line: s.line,
                    word: s.word.clone(),
                });
            };
            let twice = || CatalogueError::Twice {
                line: s.line,
                word: s.word.clone(),
            };
            let at = units.len() - 1;
            match s.word.as_str() {
                "units" => {
                    let Some(unit) = Unit::of(&s.rest) else {
                        return fail(s.line, Fault::Written("units mm or units inch"));
                    };
                    if std::mem::replace(&mut units[at], true) {
                        return Err(twice());
                    }
                    table.units = unit;
                }
                "between" => {
                    let one = quoted(&s.rest).map(|q| q.chars().collect::<Vec<char>>());
                    let Some(&[one]) = one.as_deref() else {
                        return fail(s.line, Fault::Written("between \"|\""));
                    };
                    if std::mem::replace(&mut between[at], true) {
                        return Err(twice());
                    }
                    table.between = one;
                }
                "head" | "rows" => {
                    let Some(word) = quoted(&s.rest).filter(|w| !w.is_empty()) else {
                        return fail(s.line, Fault::Written("head \"WORD\" or rows \"WORD\""));
                    };
                    let slot = if s.word == "head" {
                        &mut table.head
                    } else {
                        &mut table.rows
                    };
                    if slot.replace(word.to_string()).is_some() {
                        return Err(twice());
                    }
                }
                word => {
                    let Some(&known) = COLUMNS.iter().find(|c| **c == word) else {
                        return fail(s.line, Fault::Line(word.to_string()));
                    };
                    let Some(column) = quoted(&s.rest).filter(|c| !c.is_empty()) else {
                        return fail(s.line, Fault::Written("word \"column\""));
                    };
                    if table.columns.iter().any(|(w, _)| *w == known) {
                        return Err(twice());
                    }
                    table.columns.push((known, column.to_string()));
                }
            }
        }
        for (table, units) in tables.iter().zip(&units) {
            let lacks = |word| CatalogueError::Lacks {
                line: table.line,
                word,
            };
            if !units {
                return Err(lacks("units"));
            }
            for must in ["part", "dia"] {
                if !table.columns.iter().any(|(w, _)| *w == must) {
                    return Err(lacks(must));
                }
            }
        }
        Ok(Catalogue { tables })
    }
}

/// A tool as one row of a table gives it. Lengths are in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogueTool {
    /// The kind of tool, as `Endmill`.
    pub kind: String,
    /// The maker's own number for it.
    pub part: String,
    /// What the maker says of it in words, where the table has such a
    /// column.
    pub said: String,
    pub dia: f64,
    pub corner_radius: Option<f64>,
    pub flute_len: Option<f64>,
    pub shank_dia: Option<f64>,
    pub neck_dia: Option<f64>,
    pub neck_len: Option<f64>,
    /// A drill's point, in degrees.
    pub point: Option<f64>,
}

/// What a table's text held: the tools read, and how many rows state no
/// diameter in the column named and so are no tool here.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRead {
    pub entries: Vec<CatalogueTool>,
    pub left_out: usize,
}

/// A text's records: lines cut where `between` stands, a field in quotes
/// holding whatever stands between them, a doubled quote one quote. Each
/// field is given without the blanks round it.
fn records(text: &str, between: char) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .chars()
        .peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted || field.trim().is_empty() => quoted = !quoted,
            '\r' if !quoted => {}
            '\n' if !quoted => {
                record.push(std::mem::take(&mut field).trim().to_string());
                all.push(std::mem::take(&mut record));
            }
            c if c == between && !quoted => {
                record.push(std::mem::take(&mut field).trim().to_string());
            }
            c => field.push(c),
        }
    }
    if !field.trim().is_empty() || !record.is_empty() {
        record.push(field.trim().to_string());
        all.push(record);
    }
    all
}

impl Table {
    /// Reads the tools of a table from its file's text.
    pub fn entries(&self, text: &str) -> Result<TableRead, CatalogueError> {
        let no_head = || CatalogueError::NoHead {
            file: self.file.clone(),
        };
        let records = records(text, self.between);
        // The line that names the columns, and the record it is. One
        // that begins with a word of its own may be written with blanks
        // between its names where its rows have something else.
        let (at, names): (usize, Vec<String>) = match &self.head {
            None => {
                let first = records.iter().position(|r| r.iter().any(|f| !f.is_empty()));
                let at = first.ok_or_else(no_head)?;
                (at, records[at].clone())
            }
            Some(head) => {
                let begins = |r: &&Vec<String>| {
                    r.first().and_then(|f| f.split_whitespace().next()) == Some(head.as_str())
                };
                let at = records
                    .iter()
                    .position(|r| begins(&r))
                    .ok_or_else(no_head)?;
                let names = match records[at].as_slice() {
                    [one] => one.split_whitespace().map(str::to_string).collect(),
                    many => many.to_vec(),
                };
                (at, names)
            }
        };
        let mut places = Vec::new();
        for (word, column) in &self.columns {
            let place = names.iter().position(|n| n == column);
            let place = place.ok_or_else(|| CatalogueError::NoColumn {
                file: self.file.clone(),
                column: column.clone(),
            })?;
            places.push((*word, place));
        }
        let per = self.units.mm();
        let mut entries = Vec::new();
        let mut left_out = 0;
        for record in &records[at + 1..] {
            match &self.rows {
                Some(word) if record.first() != Some(word) => continue,
                None if record.iter().all(String::is_empty) => continue,
                _ => {}
            }
            let field = |word: &str| -> &str {
                let place = places.iter().find(|(w, _)| *w == word).map(|(_, p)| *p);
                place.and_then(|p| record.get(p)).map_or("", String::as_str)
            };
            let number = |word: &str| -> Option<f64> {
                field(word).parse::<f64>().ok().filter(|v| v.is_finite())
            };
            let length = |word: &str| number(word).filter(|v| *v > 0.0).map(|v| v * per);
            let (Some(dia), false) = (length("dia"), field("part").is_empty()) else {
                left_out += 1;
                continue;
            };
            entries.push(CatalogueTool {
                kind: self.kind.clone(),
                part: field("part").to_string(),
                said: field("said").to_string(),
                dia,
                corner_radius: length("corner_radius"),
                flute_len: length("flute_len"),
                shank_dia: length("shank_dia"),
                neck_dia: length("neck_dia"),
                neck_len: length("neck_len"),
                point: number("point").filter(|v| *v > 0.0),
            });
        }
        Ok(TableRead { entries, left_out })
    }
}

/// What is asked of a catalogue's tools. Lengths are in millimetres.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sought {
    /// The kind of tool, as `Endmill`.
    pub kind: Option<String>,
    pub dia: Option<f64>,
    /// The corner's radius: nothing for a square end.
    pub corner_radius: Option<f64>,
    /// The least its flutes may be long.
    pub flute_len: Option<f64>,
    /// Words that all stand in what the maker says of it, in capitals or
    /// not.
    pub said: Vec<String>,
}

/// How near a length of a tool must be to the one asked to be it, in
/// millimetres: a maker rounds an inch size to four places.
const SAME: f64 = 0.002;

impl Sought {
    /// Whether a tool is what is asked.
    pub fn fits(&self, entry: &CatalogueTool) -> bool {
        let same = |asked: Option<f64>, has: f64| asked.is_none_or(|a| (a - has).abs() <= SAME);
        let said = entry.said.to_lowercase();
        self.kind.as_ref().is_none_or(|k| *k == entry.kind)
            && same(self.dia, entry.dia)
            && same(self.corner_radius, entry.corner_radius.unwrap_or(0.0))
            && self
                .flute_len
                .is_none_or(|least| entry.flute_len.is_some_and(|has| has >= least - SAME))
            && self.said.iter().all(|w| said.contains(&w.to_lowercase()))
    }

    /// The tools asked for, the one with the shortest flutes first and
    /// then by the maker's number: the shortest that reaches is the
    /// stiffest.
    pub fn found<'a>(&self, entries: &'a [CatalogueTool]) -> Vec<&'a CatalogueTool> {
        let mut found: Vec<&CatalogueTool> = entries.iter().filter(|e| self.fits(e)).collect();
        found.sort_by(|a, b| {
            let flutes = |e: &CatalogueTool| e.flute_len.unwrap_or(f64::INFINITY);
            flutes(a)
                .total_cmp(&flutes(b))
                .then_with(|| a.dia.total_cmp(&b.dia))
                .then_with(|| a.part.cmp(&b.part))
        });
        found
    }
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

impl CatalogueTool {
    /// The fields of the `tool` statement that says this tool, in the
    /// unit of the text it goes into: what the catalogue states of it and
    /// nothing else.
    pub fn fields(&self, units: Unit) -> Vec<(&'static str, String)> {
        let mut fields = vec![("dia", written(self.dia, units))];
        let lengths = [
            ("corner_radius", self.corner_radius),
            ("flute_len", self.flute_len),
            ("shank_dia", self.shank_dia),
            ("neck_dia", self.neck_dia),
            ("neck_len", self.neck_len),
        ];
        // A drill's point is said before its lengths, as a project's is.
        if let Some(point) = self.point {
            fields.push(("point", written(point, Unit::Mm)));
        }
        for (name, length) in lengths {
            if let Some(length) = length {
                fields.push((name, written(length, units)));
            }
        }
        fields
    }

    /// What a library notes of this tool: the maker's number, and what
    /// the maker says of it, without the quotes, brackets and commas a
    /// note cannot hold.
    pub fn note(&self) -> String {
        let said = self.said.replace(['"', '(', ')'], "").replace(',', " ");
        let said = said.split_whitespace().collect::<Vec<&str>>().join(" ");
        match said.is_empty() {
            true => self.part.clone(),
            false => format!("{}: {said}", self.part),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A catalogue of two tables in two makers' manners: one whose rows
    /// begin with a word and are cut by bars, in inches, and one cut by
    /// commas whose columns say their unit, in millimetres.
    const CATALOGUE: &str = r#"version 1
table "mills.dat" Endmill
units inch
between "|"
head "FORMAT"
rows "DATA"
part "LIBRF"
said "DESCR"
dia "DIA"
corner_radius "COR1"
flute_len "FLEN"
shank_dia "TSDIA"
neck_dia "RD"
neck_len "RL"

table "drills.csv" Drill
units mm
part "Part No."
said "Product"
dia "Diameter D (mm)"
flute_len "Flute Length FL (mm)"
shank_dia "Shank Diameter d (mm)"
point "Point Angle"
"#;

    const MILLS: &str = "#CLASS END_MILL\r\nFORMAT LIBRF DESCR DIA FLEN COR1 TSDIA RD RL\r\n\r\n\
        DATA | M_1 | SQUARE END MILL FOR ALUMINUM - 0.2500\" (1/4) DIA, 3 FLUTES | 0.25000 | 0.75000 | 0.00000 | 0.25000 | 0.00000 | 0.00000 | \r\n\
        DATA | M_2 | SQUARE END MILL FOR ALUMINUM, REACH | 0.25000 | 0.37500 | 0.00000 | 0.25000 | 0.23700 | 1.12500 | \r\n\
        DATA | M_3 | CORNER RADIUS END MILL FOR STEEL | 0.25000 | 0.50000 | 0.03000 | 0.25000 | 0.00000 | 0.00000 | \r\n\
        DATA | M_4 | SQUARE END MILL FOR STEEL | 0.50000 | 1.00000 | 0.00000 | 0.50000 | 0.00000 | 0.00000 | \r\n\
        #END_DATA\r\n";

    const DRILLS: &str = "\u{feff}Part No.,Product,Diameter D (mm),Diameter D (in),Flute Length FL (mm),Shank Diameter d (mm),Point Angle\n\
        D1,\"STUB, 3D\",3.400,0.13386,21.00,4.00,\n\
        D2,\"LONG, 5D\",3.400,0.13386,31.00,4.00,140\n\
        D3,NO SIZE,,,,,\n\
        D4,\"SAID \"\"SO\"\"\",11.000,0.43307,55.00,12.00,140\n";

    fn tables() -> (TableRead, TableRead) {
        let catalogue = Catalogue::read(CATALOGUE).expect("read");
        let mills = catalogue.tables[0].entries(MILLS).expect("mills");
        let drills = catalogue.tables[1].entries(DRILLS).expect("drills");
        (mills, drills)
    }

    #[test]
    fn every_row_that_states_a_diameter_is_a_tool_in_millimetres_and_the_rest_are_counted() {
        let (mills, drills) = tables();
        assert_eq!((mills.entries.len(), mills.left_out), (4, 0));
        assert_eq!((drills.entries.len(), drills.left_out), (3, 1));
        let quarter = &mills.entries[0];
        assert!((quarter.dia - 6.35).abs() < 1e-9 && quarter.kind == "Endmill");
        assert!((quarter.flute_len.unwrap() - 19.05).abs() < 1e-9);
        // What a row states as nothing is not stated.
        assert_eq!((quarter.corner_radius, quarter.neck_len), (None, None));
        assert_eq!(drills.entries[0].point, None);
        assert_eq!(drills.entries[1].point, Some(140.0));
        assert_eq!(drills.entries[2].said, "SAID \"SO\"");
    }

    #[test]
    fn what_is_found_is_all_that_fits_and_only_that_with_the_shortest_flutes_first() {
        let (mills, drills) = tables();
        let asked = Sought {
            dia: Some(6.35),
            corner_radius: Some(0.0),
            ..Sought::default()
        };
        let found = asked.found(&mills.entries);
        let parts: Vec<&str> = found.iter().map(|e| e.part.as_str()).collect();
        assert_eq!(parts, ["M_2", "M_1"]);
        for entry in &mills.entries {
            assert_eq!(asked.fits(entry), parts.contains(&entry.part.as_str()));
        }
        let reaching = Sought {
            flute_len: Some(15.0),
            said: vec!["aluminum".to_string()],
            ..asked.clone()
        };
        let parts: Vec<&str> = reaching
            .found(&mills.entries)
            .iter()
            .map(|e| e.part.as_str())
            .collect();
        assert_eq!(parts, ["M_1"]);
        let drill = Sought {
            kind: Some("Drill".to_string()),
            dia: Some(3.4),
            ..Sought::default()
        };
        assert_eq!(drill.found(&drills.entries).len(), 2);
        assert!(drill.found(&mills.entries).is_empty());
    }

    #[test]
    fn a_tool_found_is_written_as_a_tool_a_library_reads_back_the_same() {
        let (mills, drills) = tables();
        for units in [Unit::Mm, Unit::Inch] {
            let word = match units {
                Unit::Mm => "mm",
                Unit::Inch => "inch",
            };
            let mut library = crate::Library::empty(units);
            assert!(library.text().contains(word));
            let all = mills.entries.iter().chain(&drills.entries);
            for (k, entry) in all.enumerate() {
                let fields = entry.fields(units);
                let fields: Vec<(&str, &str)> =
                    fields.iter().map(|(n, v)| (*n, v.as_str())).collect();
                let name = format!("T{}", k + 1);
                let text = library
                    .add_tool(&name, &entry.kind, &fields, Some(&entry.note()))
                    .unwrap_or_else(|e| panic!("{}: {e}", entry.part));
                library = crate::Library::read(&text).expect("the library reads");
                assert!(library.unread.is_empty(), "{:?}", library.unread);
                let kept = library.tools.last().expect("kept");
                assert_eq!(kept.kind, entry.kind);
                assert!(kept.note.as_deref().unwrap().starts_with(&entry.part));
                let dia: f64 = kept.fields[0].1.parse().expect("a number");
                assert_eq!(kept.fields[0].0, "dia");
                assert!((dia * units.mm() - entry.dia).abs() < 2e-3);
            }
        }
    }

    #[test]
    fn a_catalogue_that_cannot_be_followed_is_refused_with_what_is_wrong() {
        let read = |text: &str| Catalogue::read(text).expect_err("refused");
        assert!(matches!(
            read("version 1\nunits mm\n"),
            CatalogueError::NoTable { line: 2, .. }
        ));
        assert!(matches!(
            read("version 1\ntable \"a.csv\" Tap\n"),
            CatalogueError::Kind { line: 2, .. }
        ));
        assert!(matches!(
            read("version 1\ntable \"a.csv\" Drill\nunits mm\npart \"P\"\n"),
            CatalogueError::Lacks { word: "dia", .. }
        ));
        assert!(matches!(
            read("version 1\ntable \"a.csv\" Drill\npart \"P\"\ndia \"D\"\n"),
            CatalogueError::Lacks { word: "units", .. }
        ));
        assert!(matches!(
            read("version 1\ntable \"a.csv\" Drill\nunits mm\nunits mm\n"),
            CatalogueError::Twice { line: 4, .. }
        ));
        let catalogue = Catalogue::read(CATALOGUE).expect("read");
        assert!(matches!(
            catalogue.tables[1].entries("Part No.,Product\nD1,X\n"),
            Err(CatalogueError::NoColumn { .. })
        ));
        assert!(matches!(
            catalogue.tables[0].entries("DATA | M_1 | X\n"),
            Err(CatalogueError::NoHead { .. })
        ));
    }
}
