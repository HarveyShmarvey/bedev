//! A library: the machines, tools and presets a user keeps from one
//! project to the next, in a text file of its own among the user's
//! settings. `docs/LIBRARY.md` says what one holds.
//!
//! A project never names its library, and nothing that reads or plans a
//! project reads one. What a library holds is given to a project as text
//! that says it all: a `tool` statement, a `machine` statement, or the
//! fields of a run, which are written into the project like any other.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use bedev_tool::Tool;

use crate::read::{quoted, Reading};
use crate::takes::Holds;
#[cfg(test)]
use crate::text::Of;
use crate::text::{number, statements_apart, swapped, Old, Statement, Swaps, VERSION_WORD};
use crate::{Fault, Line, NamedTool, Project, ProjectError, Unit, TAKES};

/// The variable of the environment that names the library's file, in
/// the place of the one among the user's settings.
pub const LIBRARY_PLACE: &str = "BEDEV_LIBRARY";

/// The version of a library's text this build writes, and the newest it
/// reads. A text that says none is of the first.
const VERSION: u32 = 1;

/// The old words of a library's text that are its own: none yet. A tool
/// and a preset are read with the old words of a project's `tool` and
/// `run` as well.
#[cfg(not(test))]
const OLD: &[Old] = &[];

/// Old words made up for the tests, which no library was ever written
/// with: a line word and a field.
#[cfg(test)]
const OLD: &[Old] = &[
    Old {
        was: "was_preset",
        now: "preset",
        of: Of::Line,
    },
    Old {
        was: "was_material",
        now: "material",
        of: Of::Field {
            line: "preset",
            kind: None,
        },
    },
];

/// The library's file: the one the environment names, or `library.txt`
/// in the user's settings, beside the window's `window.txt`. Nothing when
/// the environment says neither.
pub fn library_place() -> Option<PathBuf> {
    match std::env::var_os(LIBRARY_PLACE).filter(|value| !value.is_empty()) {
        Some(file) => Some(PathBuf::from(file)),
        None => Some(settings_place()?.join("library.txt")),
    }
}

/// The folder the user's settings are kept in: `bedev` where this system
/// keeps a user's settings. Nothing when the environment does not say
/// where that is.
pub fn settings_place() -> Option<PathBuf> {
    let said = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let settings = if cfg!(windows) {
        PathBuf::from(said("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(said("HOME")?).join("Library/Application Support")
    } else {
        match said("XDG_CONFIG_HOME") {
            Some(settings) => PathBuf::from(settings),
            None => PathBuf::from(said("HOME")?).join(".config"),
        }
    };
    Some(settings.join("bedev"))
}

/// A library, as its text says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    /// The text it was read from, byte for byte.
    text: String,
    /// The unit its tools' lengths and its presets' lengths and feeds are
    /// written in.
    pub units: Unit,
    pub machines: Vec<LibraryMachine>,
    pub tools: Vec<LibraryTool>,
    pub presets: Vec<Preset>,
    /// The statements that were not read, each with its line and why,
    /// from the first. The library holds nothing of them, and its text
    /// keeps them as they are written.
    pub unread: Vec<LibraryError>,
    /// The first word of each statement read and the last line it stands
    /// on, in the order they are written.
    ends: Vec<(String, usize)>,
    /// Where the text holds old words, each with the word that took its
    /// place.
    swaps: Swaps,
}

/// A machine a library keeps: a name for it and its file.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryMachine {
    pub name: String,
    /// The machine's file as the library writes it: a whole path, or one
    /// from the folder the library's file is in.
    pub file: String,
    /// The line it is written on, from one.
    pub line: usize,
}

/// A tool a library keeps, written as a project's `tool` statement is.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryTool {
    /// The tool, read by the reader that reads a project's tools.
    pub tool: NamedTool,
    /// Its kind word, as `Endmill`.
    pub kind: String,
    /// Its fields as they are written, in order, without its note.
    pub fields: Vec<(String, String)>,
    /// What the library says of it beside its numbers.
    pub note: Option<String>,
    /// The line it begins on, from one.
    pub line: usize,
}

/// What a preset is for besides its kind of run: one tool of the
/// library, or any tool of one kind.
#[derive(Debug, Clone, PartialEq)]
pub enum PresetTool {
    /// The library's tool by this name.
    Named(String),
    /// Any tool of this kind, by its kind word.
    Kind(&'static str),
}

/// A preset: values for a run's choices, kept to be written into runs of
/// one kind.
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    /// The kind of run it is for, as `Pocket`.
    pub run: &'static str,
    /// The material it is for, as the library names it.
    pub material: Option<String>,
    /// The tool it is for. Any tool when nothing.
    pub tool: Option<PresetTool>,
    /// The run's fields it gives and their values, as they are written.
    pub fields: Vec<(&'static str, String)>,
    /// The line it begins on, from one.
    pub line: usize,
}

/// Why a library's text could not be read, or a statement could not be
/// put into it.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryError {
    /// The line, from one.
    pub line: usize,
    pub fault: LibraryFault,
}

/// What is wrong on a line of a library.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryFault {
    /// What is wrong on a line of a project is wrong on it: a bracket, a
    /// field or a tool's numbers.
    Read(Fault),
    /// The line begins with a word that begins no line of a library.
    Line(String),
    /// A name is not letters, digits, `_` and `-` alone.
    Name(String),
    /// The library ends without its `units` line.
    Lacks,
    /// A preset is for a tool its kind of run cannot cut with. Holds the
    /// tool, by name or kind, and the kind of run.
    NotFor { tool: String, run: &'static str },
    /// A value given to be written would not stand as that one value.
    NotOneValue(String),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.fault {
            LibraryFault::Read(fault) => {
                let e = ProjectError {
                    line: self.line,
                    fault: fault.clone(),
                };
                write!(f, "{e}")
            }
            fault => {
                write!(f, "line {}: ", self.line)?;
                match fault {
                    LibraryFault::Read(_) => Ok(()),
                    LibraryFault::Line(word) => {
                        write!(f, "no line of a library begins with `{word}`")
                    }
                    LibraryFault::Name(name) => write!(
                        f,
                        "`{name}` is no name: a name is letters, digits, `_` and `-`"
                    ),
                    LibraryFault::Lacks => write!(f, "the library has no `units` line"),
                    LibraryFault::NotFor { tool, run } => {
                        write!(
                            f,
                            "{} `{run}` run does not cut with `{tool}`",
                            crate::article(run)
                        )
                    }
                    LibraryFault::NotOneValue(value) => {
                        write!(f, "`{value}` is not written as one value")
                    }
                }
            }
        }
    }
}

impl std::error::Error for LibraryError {}

/// Why a library's item was not given to a project: the two are written
/// in different units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitsDiffer {
    pub library: Unit,
    pub project: Unit,
}

impl fmt::Display for UnitsDiffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the library is written in {} and the project in {}",
            self.library.word(),
            self.project.word()
        )
    }
}

impl std::error::Error for UnitsDiffer {}

fn fail<T>(line: usize, fault: LibraryFault) -> Result<T, LibraryError> {
    Err(LibraryError { line, fault })
}

fn read_fail(e: ProjectError) -> LibraryError {
    LibraryError {
        line: e.line,
        fault: LibraryFault::Read(e.fault),
    }
}

/// Whether a name is letters, digits, `_` and `-` alone.
fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}

/// What a run of a kind is written with, by its kind word.
fn run_takes(run: &str) -> Option<&'static crate::Takes> {
    TAKES
        .iter()
        .find(|takes| takes.line == Line::Run && takes.kind == Some(run))
}

/// The kind words of the tools there are.
fn tool_kinds() -> impl Iterator<Item = &'static str> {
    TAKES
        .iter()
        .filter(|takes| takes.line == Line::Tool)
        .filter_map(|takes| takes.kind)
}

impl Preset {
    /// The fields a preset for a kind of run may give, in the order the
    /// run is best written with them: every field the run takes but those
    /// that name what the project declares. Nothing for a word that is no
    /// kind of run.
    pub fn may(run: &str) -> Option<Vec<&'static str>> {
        let takes = run_takes(run)?;
        let fields = takes.needs.iter().chain(takes.may);
        Some(
            fields
                .copied()
                .filter(|field| !matches!(takes.holds(field), Some(Holds::Names(_)) | None))
                .collect(),
        )
    }
}

impl Library {
    /// A library that holds nothing yet, written in a unit: the one a
    /// file is made with where there is none.
    pub fn empty(units: Unit) -> Library {
        Library {
            text: format!("{VERSION_WORD} {VERSION}\nunits {}\n", units.word()),
            units,
            machines: Vec::new(),
            tools: Vec::new(),
            presets: Vec::new(),
            unread: Vec::new(),
            ends: vec![("units".to_string(), 2)],
            swaps: Swaps::new(),
        }
    }

    /// Reads a library's text. A statement that does not read is left
    /// out and said in [`Library::unread`], and the rest is read: so is
    /// a preset for a tool that was left out. What is refused whole is a
    /// text whose version this build does not read, or whose unit is not
    /// said once and plainly, for then no length in it is known.
    pub fn read(text: &str) -> Result<Library, LibraryError> {
        let (mut found, swaps, mut unread) = cut(text)?;
        // What a preset names is read before it, and every length after
        // the unit it is written in.
        let order = |s: &Statement| match s.word.as_str() {
            "units" => 0,
            "machine" => 1,
            "tool" => 2,
            "preset" => 3,
            _ => 4,
        };
        found.sort_by_key(order);
        let mut ends = Vec::new();
        let mut units = None;
        let (mut machines, mut tools, mut presets) = (Vec::new(), Vec::new(), Vec::new());
        for mut s in found {
            let read = match s.word.as_str() {
                "units" => {
                    let Some(unit) = Unit::of(&s.rest).filter(|_| s.body.is_none()) else {
                        return fail(
                            s.line,
                            LibraryFault::Read(Fault::Written("units mm or units inch")),
                        );
                    };
                    if units.replace(unit).is_some() {
                        return fail(
                            s.line,
                            LibraryFault::Read(Fault::Twice("units".to_string())),
                        );
                    }
                    Ok(())
                }
                "machine" => machine(&s, &machines).map(|read| machines.push(read)),
                "tool" => {
                    let per = units.map_or(1.0, Unit::mm);
                    library_tool(&mut s, per, &tools).map(|read| tools.push(read))
                }
                "preset" => preset(text, &s, &tools, &presets).map(|read| presets.push(read)),
                word => fail(s.line, LibraryFault::Line(word.to_string())),
            };
            match read {
                Ok(()) => ends.push((s.last, s.word)),
                Err(e) => unread.push(e),
            }
        }
        let Some(units) = units else {
            return fail(text.lines().count().max(1), LibraryFault::Lacks);
        };
        unread.sort_by_key(|e| e.line);
        ends.sort();
        Ok(Library {
            text: text.to_string(),
            units,
            machines,
            tools,
            presets,
            unread,
            ends: ends.into_iter().map(|(last, word)| (word, last)).collect(),
            swaps,
        })
    }

    /// The library's text, as it was read, byte for byte.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The library's text with a machine put in, as `machine Name
    /// "file"`. Refused when the result does not read.
    pub fn add_machine(&self, name: &str, file: &str) -> Result<String, LibraryError> {
        self.added("machine", format!("machine {name} \"{file}\""))
    }

    /// The library's text with a tool put in, written as a project's
    /// `tool` statement is: its name, its kind word and its fields, in
    /// the library's unit, and its note if it has one. Refused when the
    /// result does not read.
    pub fn add_tool(
        &self,
        name: &str,
        kind: &str,
        fields: &[(&str, &str)],
        note: Option<&str>,
    ) -> Result<String, LibraryError> {
        let note = note.map(|note| format!("\"{note}\""));
        let mut all: Vec<(&str, &str)> = fields.to_vec();
        all.extend(note.as_deref().map(|note| ("note", note)));
        let line = self.next_line("tool");
        let fields = joined(line, &all)?;
        self.added("tool", format!("tool {name} {kind}({fields})"))
    }

    /// The library's text with a preset put in: its name, its kind of
    /// run, what it is for and the run's fields it gives, in the
    /// library's unit. Refused when the result does not read.
    pub fn add_preset(
        &self,
        name: &str,
        run: &str,
        material: Option<&str>,
        tool: Option<&str>,
        fields: &[(&str, &str)],
    ) -> Result<String, LibraryError> {
        let material = material.map(|material| format!("\"{material}\""));
        let mut all: Vec<(&str, &str)> = Vec::new();
        all.extend(material.as_deref().map(|m| ("material", m)));
        all.extend(tool.map(|tool| ("tool", tool)));
        all.extend_from_slice(fields);
        let line = self.next_line("preset");
        let fields = joined(line, &all)?;
        self.added("preset", format!("preset {name} {run}({fields})"))
    }

    /// The line a statement put in among those that begin with `word`
    /// will stand on.
    fn next_line(&self, word: &str) -> usize {
        let after = self
            .ends
            .iter()
            .filter(|(w, _)| w == word)
            .map(|(_, last)| *last)
            .max();
        after.unwrap_or_else(|| self.text.lines().count()) + 1
    }

    /// The library's text with one statement, a line of its own, put in
    /// after the last that begins with the same word, or at the end when
    /// none does. The text's other bytes stay as they were.
    fn added(&self, word: &str, statement: String) -> Result<String, LibraryError> {
        let end = if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let after = self
            .ends
            .iter()
            .filter(|(w, _)| w == word)
            .map(|(_, last)| *last)
            .max();
        // What is written is written with the new words: the old ones
        // the text holds too, which changes no line's place.
        let text = swapped(&self.text, self.swaps.clone());
        let mut out = String::with_capacity(text.len() + statement.len() + 2);
        let at = match after {
            Some(last) => line_start(&text, last),
            None => text.len(),
        };
        out.push_str(&text[..at]);
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(end);
        }
        out.push_str(&statement);
        out.push_str(end);
        out.push_str(&text[at..]);
        // What was put in must read: it is the one more statement left
        // out, if one is.
        let mut read = Library::read(&out)?;
        if read.unread.len() > self.unread.len() {
            let line = self.next_line(word);
            let at = read.unread.iter().position(|e| e.line == line);
            return Err(read.unread.swap_remove(at.unwrap_or(read.unread.len() - 1)));
        }
        Ok(out)
    }

    /// The `tool` statement that gives a project one of the library's
    /// tools: the tool's own number where the project has no tool of
    /// it, and the smallest number the project has no tool of where it
    /// does. Refused when the two are written in different units.
    pub fn tool_text(&self, tool: &LibraryTool, project: &Project) -> Result<String, UnitsDiffer> {
        self.same_units(project)?;
        let taken = |n: u32| project.tools.iter().any(|t| t.id.0 == n);
        let own = tool.tool.id.0;
        let number = match taken(own) {
            false => own,
            true => (1..).find(|n| !taken(*n)).unwrap_or(own),
        };
        let fields: Vec<String> = tool
            .fields
            .iter()
            .map(|(n, v)| format!("{n}={v}"))
            .collect();
        Ok(format!(
            "tool T{number} {}({})",
            tool.kind,
            fields.join(", ")
        ))
    }

    /// The fields a preset gives a run, and their values, to be written
    /// into a run statement. Refused when the library and the project are
    /// written in different units.
    pub fn preset_fields(
        &self,
        preset: &Preset,
        project: &Project,
    ) -> Result<Vec<(&'static str, String)>, UnitsDiffer> {
        self.same_units(project)?;
        Ok(preset.fields.clone())
    }

    fn same_units(&self, project: &Project) -> Result<(), UnitsDiffer> {
        match self.units == project.units {
            true => Ok(()),
            false => Err(UnitsDiffer {
                library: self.units,
                project: project.units,
            }),
        }
    }

    /// The `machine` statement that gives a project one of the library's
    /// machines. `library` is the library's file and `project` the
    /// project's: the machine's file is written from the folder the
    /// project's is in where the two share a root, and whole where they
    /// do not, with `/` between its parts.
    pub fn machine_text(machine: &LibraryMachine, library: &Path, project: &Path) -> String {
        let file = machine.path(library);
        let from = project.parent().unwrap_or(Path::new(""));
        let written = from_folder(from, &file).unwrap_or_else(|| slashed(&file));
        format!("machine \"{written}\"")
    }

    /// The presets for a kind of run with a tool: those for that kind of
    /// run whose tool is that tool, any tool of its kind, or any tool. A
    /// tool is the library's when it is the same tool: the same kind and
    /// the same numbers.
    pub fn presets_for(&self, run: &str, tool: &Tool) -> Vec<&Preset> {
        self.presets
            .iter()
            .filter(|preset| preset.run == run)
            .filter(|preset| match &preset.tool {
                None => true,
                Some(PresetTool::Kind(kind)) => tool.kind.name() == *kind,
                Some(PresetTool::Named(name)) => self
                    .tools
                    .iter()
                    .any(|kept| kept.tool.name == *name && kept.tool.tool == *tool),
            })
            .collect()
    }
}

impl LibraryMachine {
    /// The machine's file, found from the library's own.
    pub fn path(&self, library: &Path) -> PathBuf {
        let file = Path::new(&self.file);
        match file.is_absolute() {
            true => file.to_path_buf(),
            false => library.parent().unwrap_or(Path::new("")).join(file),
        }
    }
}

/// Fields as a bracket holds them, each refused that would not stand as
/// one value. `line` is the line they are to be written on.
fn joined(line: usize, fields: &[(&str, &str)]) -> Result<String, LibraryError> {
    let mut out = Vec::new();
    for (name, value) in fields {
        if !crate::is_value(value) || !is_name(name) {
            return fail(line, LibraryFault::NotOneValue(format!("{name}={value}")));
        }
        out.push(format!("{name}={value}"));
    }
    Ok(out.join(", "))
}

/// The byte a text's line after `line`, from one, begins on: the end of
/// the text when it has no such line.
fn line_start(text: &str, line: usize) -> usize {
    let mut at = 0;
    for _ in 0..line {
        match text[at..].find('\n') {
            Some(end) => at += end + 1,
            None => return text.len(),
        }
    }
    at
}

/// A path with `/` between its parts.
fn slashed(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|c| match c {
            Component::RootDir => String::new(),
            c => c.as_os_str().to_string_lossy().into_owned(),
        })
        .collect();
    match path.has_root() && parts.len() == 1 {
        true => "/".to_string(),
        false => parts.join("/"),
    }
}

/// A file's path from a folder, with `/` between its parts, where the two
/// share a root.
fn from_folder(folder: &Path, file: &Path) -> Option<String> {
    let folder = std::path::absolute(folder).ok()?;
    let file = std::path::absolute(file).ok()?;
    let a: Vec<Component> = folder.components().collect();
    let b: Vec<Component> = file.components().collect();
    let shared = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let rooted = |c: &Component| matches!(c, Component::Prefix(_) | Component::RootDir);
    if shared == 0 || !b[..shared].iter().any(rooted) {
        return None;
    }
    let up = std::iter::repeat_n("..".to_string(), a.len() - shared);
    let down = b[shared..]
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    Some(up.chain(down).collect::<Vec<_>>().join("/"))
}

/// Cuts a library's text into the statements that can be cut from it,
/// without its `version` line, each old word read as the word that took
/// its place. With them, where the old words stand and the statements
/// left out. A version this build does not read refuses the text.
fn cut(text: &str) -> Result<(Vec<Statement>, Swaps, Vec<LibraryError>), LibraryError> {
    let (found, faults) = statements_apart(text);
    let mut unread: Vec<LibraryError> = faults.into_iter().map(read_fail).collect();
    let mut said = None;
    let mut swaps = Swaps::new();
    let mut cut = Vec::new();
    for mut s in found {
        if s.word == VERSION_WORD {
            crate::text::version(&s, &mut said, VERSION).map_err(read_fail)?;
            continue;
        }
        s.new_line(OLD, None, &mut swaps);
        // A tool is a project's, down to the word its line begins with,
        // and a preset holds a run's fields.
        s.new_line(crate::read::OLD, Some("tool"), &mut swaps);
        let line = s.word.clone();
        let of_project = match line.as_str() {
            "tool" => Some("tool"),
            "preset" => Some("run"),
            _ => None,
        };
        let mut own = Swaps::new();
        let read = s.new_words(OLD, &line, &mut own).and_then(|()| {
            of_project.map_or(Ok(()), |line| s.new_words(crate::read::OLD, line, &mut own))
        });
        match read {
            Ok(()) => {
                swaps.extend(own);
                cut.push(s);
            }
            Err(e) => unread.push(read_fail(e)),
        }
    }
    Ok((cut, swaps, unread))
}

/// Reads `machine Name "file"`.
fn machine(s: &Statement, machines: &[LibraryMachine]) -> Result<LibraryMachine, LibraryError> {
    const WAY: &str = "machine Name \"file\"";
    let written = || LibraryError {
        line: s.line,
        fault: LibraryFault::Read(Fault::Written(WAY)),
    };
    let (name, file) = s.rest.split_once(char::is_whitespace).ok_or_else(written)?;
    let file = quoted(file.trim()).filter(|f| !f.is_empty() && s.body.is_none());
    let file = file.ok_or_else(written)?;
    fresh(s.line, name, machines.iter().map(|m| m.name.as_str()))?;
    Ok(LibraryMachine {
        name: name.to_string(),
        file: file.to_string(),
        line: s.line,
    })
}

/// Refuses a name that is no name, or is already given to something of
/// the same kind.
fn fresh<'a>(
    line: usize,
    name: &str,
    mut taken: impl Iterator<Item = &'a str>,
) -> Result<(), LibraryError> {
    if !is_name(name) {
        return fail(line, LibraryFault::Name(name.to_string()));
    }
    if taken.any(|other| other == name) {
        return fail(line, LibraryFault::Read(Fault::Named(name.to_string())));
    }
    Ok(())
}

/// Reads a tool as a project's `tool` statement is read, with a `note`
/// as well.
fn library_tool(
    s: &mut Statement,
    per: f64,
    tools: &[LibraryTool],
) -> Result<LibraryTool, LibraryError> {
    let mut words = s.rest.split_whitespace();
    let name = words.next().unwrap_or("");
    let kind = words.next().unwrap_or("").to_string();
    if tools.iter().any(|t| t.tool.name == name) {
        return fail(s.line, LibraryFault::Read(Fault::Named(name.to_string())));
    }
    let mut note = None;
    let mut fields = Vec::new();
    if let Some(body) = s.body.as_mut() {
        fields = body
            .fields()
            .filter(|(field, _, _)| *field != "note")
            .map(|(field, value, _)| (field.to_string(), value.to_string()))
            .collect();
        if let Some((line, text)) = body.take("note") {
            match quoted(text) {
                Some(text) => note = Some(text.to_string()),
                None => return fail(line, LibraryFault::Read(Fault::Value("note"))),
            }
        }
    }
    let tool = Reading::named_tool(s, per).map_err(read_fail)?;
    // A library declares no holders, so a tool of it is seated in none.
    if let Some(held) = &tool.held {
        return fail(
            held.line,
            LibraryFault::Read(Fault::NoSuch {
                what: "holder",
                name: held.holder.clone(),
            }),
        );
    }
    Ok(LibraryTool {
        tool,
        kind,
        fields,
        note,
        line: s.line,
    })
}

/// Reads `preset Name Run(...)`.
fn preset(
    text: &str,
    s: &Statement,
    tools: &[LibraryTool],
    presets: &[Preset],
) -> Result<Preset, LibraryError> {
    const WAY: &str = "preset Name Run(material=\"\", tool=, ...)";
    let line = s.line;
    let written = || LibraryError {
        line,
        fault: LibraryFault::Read(Fault::Written(WAY)),
    };
    let words: Vec<&str> = s.rest.split_whitespace().collect();
    let [name, run] = <[&str; 2]>::try_from(words).map_err(|_| written())?;
    fresh(line, name, presets.iter().map(|p| p.name.as_str()))?;
    let Some(takes) = run_takes(run) else {
        return fail(
            line,
            LibraryFault::Read(Fault::Kind {
                what: "run",
                name: run.to_string(),
                kinds: crate::read::RUN_KINDS,
            }),
        );
    };
    let run = takes.kind.unwrap_or_default();
    let name = name.to_string();
    let body = s.body.as_ref().ok_or_else(written)?;
    let may = Preset::may(run).unwrap_or_default();
    let (mut material, mut tool, mut fields) = (None, None, Vec::new());
    for (field, value, at) in body.fields() {
        let at = line_at(text, at.start);
        match field {
            "material" => match quoted(value) {
                Some(text) if !text.is_empty() => material = Some(text.to_string()),
                _ => return fail(at, LibraryFault::Read(Fault::Value("material"))),
            },
            "tool" => tool = Some(preset_tool(at, run, takes, value, tools)?),
            _ => {
                let Some(field) = may.iter().copied().find(|may| *may == field) else {
                    return fail(at, LibraryFault::Read(Fault::Field(field.to_string())));
                };
                let fits = match takes.holds(field) {
                    Some(Holds::Number) => number(value).is_some(),
                    Some(Holds::Count) => value.parse::<usize>().is_ok(),
                    Some(Holds::Words(words)) => words.contains(&value),
                    _ => false,
                };
                if !fits {
                    return fail(at, LibraryFault::Read(Fault::Value(field)));
                }
                fields.push((field, value.to_string()));
            }
        }
    }
    if let Some(row) = body.rows.first() {
        return fail(row.line, LibraryFault::Read(Fault::Row(row.text.clone())));
    }
    Ok(Preset {
        name,
        run,
        material,
        tool,
        fields,
        line,
    })
}

/// The line, from one, a byte of a text is on.
fn line_at(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// Reads what tool a preset is for: a tool of the library by its name,
/// or a kind of tool by its kind word, which its kind of run cuts with.
fn preset_tool(
    line: usize,
    run: &'static str,
    takes: &crate::Takes,
    value: &str,
    tools: &[LibraryTool],
) -> Result<PresetTool, LibraryError> {
    let (said, kind) = match tools.iter().find(|t| t.tool.name == value) {
        Some(kept) => (
            PresetTool::Named(value.to_string()),
            kept.tool.tool.kind.name(),
        ),
        None => match tool_kinds().find(|kind| *kind == value) {
            Some(kind) => (PresetTool::Kind(kind), kind),
            None => {
                return fail(
                    line,
                    LibraryFault::Read(Fault::NoSuch {
                        what: "tool or kind of tool",
                        name: value.to_string(),
                    }),
                )
            }
        },
    };
    let allowed = match takes.holds("tool") {
        Some(Holds::Names(names)) => names.allows(Some(kind)),
        _ => true,
    };
    if !allowed {
        return fail(
            line,
            LibraryFault::NotFor {
                tool: value.to_string(),
                run,
            },
        );
    }
    Ok(said)
}

#[cfg(test)]
mod tests;
