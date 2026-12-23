//! The user's library in the window. Its file is read off the thread that
//! draws when the window opens and again whenever it changes, and what it
//! keeps is offered where a machine, a tool or a run's values are put in.
//! A tool or a run's values saved to it from the properties are written
//! off the thread that draws, and only while the file holds what the window
//! read. A library that does not read says why where it is used, quietly,
//! and holds nothing else up; so does each statement of one that the
//! core read past, in the core's words. A project never names its library: what is
//! taken from one is copied into the project as text, to be seen there.

use std::fmt;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use bedev_project::{
    Library, LibraryError, LibraryTool, Line, Placed, Preset, Project, Unit, UnitsDiffer,
};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, row, text, text_input};
use iced::{Center, Element, Fill};

use crate::caught::{caught, Panicked};
use crate::edit::Refused;
use crate::file::FileError;
use crate::jobs::{Job, Order, To};
use crate::properties::{BESIDE, INSET};
use crate::{report, Message, Window, STATUS};

/// How often the library's file is looked at.
const POLL: Duration = Duration::from_millis(250);

/// What the window knows of the library's file.
#[derive(Debug)]
pub(crate) struct Kept {
    /// The file, where `bedev_project::library_place` says it is.
    pub place: PathBuf,
    /// What it keeps, or nothing while there is no file there yet.
    pub read: Result<Option<Library>, Unread>,
}

/// Why the library's file was not read.
#[derive(Debug)]
pub(crate) enum Unread {
    /// The file is there and could not be read.
    File(std::io::Error),
    /// Its text does not read.
    Text(LibraryError),
    /// What was reading it panicked.
    Panicked(crate::caught::Panicked),
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unread::File(e) => write!(f, "{e}"),
            Unread::Text(e) => write!(f, "{e}"),
            Unread::Panicked(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Unread {}

impl Kept {
    /// Reads the library's file.
    pub fn read(place: &Path) -> Kept {
        let read = match std::fs::read_to_string(place) {
            Ok(text) => Library::read(&text).map(Some).map_err(Unread::Text),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Unread::File(e)),
        };
        Kept {
            place: place.to_path_buf(),
            read,
        }
    }

    /// What it keeps, when it reads and is there.
    pub fn library(&self) -> Option<&Library> {
        self.read.as_ref().ok()?.as_ref()
    }

    /// What the core says of each statement of it that was not read, in
    /// their order: the library keeps nothing of them.
    pub fn unread(&self) -> impl Iterator<Item = String> + '_ {
        let unread = self.library().map_or(&[][..], |library| &library.unread);
        unread.iter().map(LibraryError::to_string)
    }

    /// What says each statement of it that was not read, quietly, a line
    /// for each. Nothing where every statement was read.
    pub fn unread_said<'a>(
        &self,
        palette: crate::palette::Palette,
    ) -> Option<Element<'a, Message>> {
        let mut said = column![].spacing(2);
        let mut any = false;
        for unread in self.unread() {
            any = true;
            let unread = text(unread).size(STATUS).color(palette.quiet);
            said = said.push(unread.wrapping(Wrapping::WordOrGlyph));
        }
        any.then(|| said.into())
    }

    /// Why it does not read, with its file.
    pub fn fault(&self) -> Option<String> {
        let why = self.read.as_ref().err()?;
        Some(format!("the library {}: {why}", self.place.display()))
    }

    /// The library something is put into, and the text its file must hold
    /// for that: the one kept, or where there is no file yet, an empty one
    /// written in `units`, the project's, and no text. Refused with why
    /// when it does not read.
    fn base(&self, units: Unit) -> Result<(Option<String>, Library), String> {
        match &self.read {
            Ok(Some(library)) => Ok((Some(library.text().to_string()), library.clone())),
            Ok(None) => Ok((None, Library::empty(units))),
            Err(_) => Err(self.fault().unwrap_or_default()),
        }
    }
}

/// A file's modification time and length, to tell when it changes, or
/// nothing while it is not there.
type Stamp = Option<(Option<SystemTime>, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.len()))
}

/// The thread that reads the library's file when the window opens and
/// whenever the file changes, is made or goes. It stops when this is let
/// go.
pub(crate) struct Watch {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// Hands `send` what the file keeps now and after each change, until
    /// `send` says it is no longer wanted.
    pub fn spawn(place: PathBuf, send: impl FnMut(Arc<Kept>) -> bool + Send + 'static) -> Self {
        Self::spawn_reading(place, Kept::read, send)
    }

    /// As [`Watch::spawn`], with the file read by `read`. A read that
    /// panics is handed over as a file that was not read, and the file is
    /// read again when it next changes.
    fn spawn_reading(
        place: PathBuf,
        read: fn(&Path) -> Kept,
        mut send: impl FnMut(Arc<Kept>) -> bool + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let told = stop.clone();
        let thread = thread::spawn(move || {
            let mut seen: Option<Stamp> = None;
            while !told.load(Ordering::Relaxed) {
                let before = stamp(&place);
                if seen != Some(before) {
                    let kept = caught(|| read(&place)).unwrap_or_else(|panicked| Kept {
                        place: place.clone(),
                        read: Err(Unread::Panicked(panicked)),
                    });
                    // A file read while it was being written is read again.
                    if stamp(&place) == before {
                        seen = Some(before);
                        if !send(Arc::new(kept)) {
                            return;
                        }
                    }
                }
                thread::park_timeout(POLL);
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// A text to be written to the library's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shelving {
    pub place: PathBuf,
    /// What the file must hold for it to be written: nothing when there
    /// is to be no file there yet.
    pub base: Option<String>,
    pub text: String,
    /// What is said once it is written.
    pub done: String,
}

impl Job for Shelving {
    const NAME: &'static str = "shelved";
    const ORDER: Order = Order::AtOnce;
    /// What is said once it is written, or why it was not.
    type Made = Result<String, Unshelved>;

    fn work(self, to: &mut To<'_, Self>) {
        to.give(shelve(&self).map(|()| self.done));
    }

    fn take(window: &mut Window, made: Result<Self::Made, Panicked>) {
        window.shelved(made.unwrap_or_else(|panicked| Err(Unshelved::Panicked(panicked))));
    }
}

/// Why the library's file was not written.
#[derive(Debug)]
pub(crate) enum Unshelved {
    /// The file no longer holds what the window read.
    Changed,
    /// The file or its folder could not be written.
    File(PathBuf, std::io::Error),
    /// What was writing it panicked.
    Panicked(crate::caught::Panicked),
}

impl fmt::Display for Unshelved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unshelved::Changed => write!(f, "the library has changed since it was read"),
            Unshelved::File(path, e) => write!(f, "{}: {e}", path.display()),
            Unshelved::Panicked(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Unshelved {}

/// Writes the library's file, if it holds what it must: a file that is
/// not to be there yet is made, with the folder it is in.
pub(crate) fn shelve(job: &Shelving) -> Result<(), Unshelved> {
    let place = &job.place;
    let failed = |e| Unshelved::File(place.clone(), e);
    let Some(held) = &job.base else {
        if let Some(folder) = place.parent().filter(|f| !f.as_os_str().is_empty()) {
            std::fs::create_dir_all(folder).map_err(|e| Unshelved::File(folder.into(), e))?;
        }
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(place);
        let mut file = match made {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => return Err(Unshelved::Changed),
            Err(e) => return Err(failed(e)),
        };
        return file.write_all(job.text.as_bytes()).map_err(failed);
    };
    crate::write::replace(place, held, &job.text).map_err(|refused| match refused {
        Refused::File(e) if e.kind() == ErrorKind::NotFound => Unshelved::Changed,
        Refused::File(e) => failed(e),
        _ => Unshelved::Changed,
    })
}

/// The statement each of the library's tools would be given to the
/// project as, in the library's order: those `chosen` one after another,
/// in the order they were chosen, each given the number the core gives it
/// beside those before it, and every other as it would be after them.
pub(crate) fn tools_given(
    library: &Library,
    project: &Project,
    chosen: &[usize],
) -> Result<Vec<String>, UnitsDiffer> {
    let mut taken = project.clone();
    let mut given = vec![String::new(); library.tools.len()];
    for &at in chosen {
        let Some(tool) = library.tools.get(at) else {
            continue;
        };
        let text = library.tool_text(tool, &taken)?;
        take(&mut taken, tool, &text);
        given[at] = text;
    }
    for (at, tool) in library.tools.iter().enumerate() {
        if !chosen.contains(&at) {
            given[at] = library.tool_text(tool, &taken)?;
        }
    }
    Ok(given)
}

/// The name a tool's statement gives it: the word after `tool`.
pub(crate) fn given_name(statement: &str) -> &str {
    statement.split_whitespace().nth(1).unwrap_or_default()
}

/// Counts a library's tool as the project's, under the name its statement
/// gives it, so that the next is given another.
fn take(project: &mut Project, tool: &LibraryTool, statement: &str) {
    let name = given_name(statement);
    let number = name.strip_prefix('T').and_then(|n| n.parse().ok());
    let Some(number) = number else {
        return;
    };
    let mut named = tool.tool.clone();
    named.name = name.to_string();
    named.id.0 = number;
    project.tools.push(named);
}

/// What a library's tool is: its kind and its diameter, as they are
/// written, as the outline says a project's.
pub(crate) fn tool_said(tool: &LibraryTool) -> String {
    let dia = tool.fields.iter().find(|(name, _)| name == "dia");
    match dia {
        Some((_, dia)) => format!("{} {dia}", tool.kind),
        None => tool.kind.clone(),
    }
}

/// What one of a library's tools is, said so that it is told from the
/// others: its kind and diameter, then its corner radius where it states
/// one, then every other field it does not share with each of the
/// library's tools of its kind and diameter, as they are written.
pub(crate) fn tool_told(library: &Library, at: usize) -> String {
    let Some(tool) = library.tools.get(at) else {
        return String::new();
    };
    let field = |tool: &'_ LibraryTool, name: &str| {
        let found = tool.fields.iter().find(|(field, _)| field == name);
        found.map(|(_, value)| value.clone())
    };
    let alike: Vec<&LibraryTool> = library
        .tools
        .iter()
        .filter(|other| other.kind == tool.kind && field(other, "dia") == field(tool, "dia"))
        .collect();
    let mut said = tool_said(tool);
    for (name, value) in &tool.fields {
        let apart = alike
            .iter()
            .any(|other| field(other, name).as_ref() != Some(value));
        if name != "dia" && (name == "corner_radius" || apart) {
            said += &format!(" {name}={value}");
        }
    }
    // What another states and this one does not tells them apart too,
    // and is said by the others.
    said
}

/// The library's tool that is the same tool, of the same kind with the
/// same numbers, if it keeps one.
pub(crate) fn keeps<'a>(library: &'a Library, tool: &bedev_tool::Tool) -> Option<&'a LibraryTool> {
    library.tools.iter().find(|kept| kept.tool.tool == *tool)
}

/// The name a project's tool is saved to the library under: its own,
/// where the library has no tool of it, and otherwise `T` and the
/// smallest number none of the library's tools goes by.
pub(crate) fn tool_name(library: &Library, name: &str) -> String {
    let taken = |name: &str| library.tools.iter().any(|kept| kept.tool.name == name);
    if !taken(name) {
        return name.to_string();
    }
    (1..)
        .map(|n| format!("T{n}"))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

/// The first name of a preset for a kind of run that the library has none
/// of: the kind and the first number that is free.
pub(crate) fn preset_name(library: &Library, run: &str) -> String {
    let taken = |name: &str| library.presets.iter().any(|preset| preset.name == name);
    (1..)
        .map(|n| format!("{run}{n}"))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

/// What a run's values are saved as a preset with: its kind, the tool it
/// is for, and its fields a preset may give, as they are written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Values {
    pub run: String,
    /// The library's tool by its name when it keeps the run's tool, and
    /// otherwise the run's tool's kind. Nothing for a run whose tool the
    /// project does not declare.
    pub tool: Option<String>,
    pub fields: Vec<(String, String)>,
}

impl Values {
    /// What a run statement's values would be saved as. Nothing for a
    /// statement that is no run.
    /// With no library, there is none yet, and it keeps no tool.
    pub fn of(placed: &Placed, project: &Project, library: Option<&Library>) -> Option<Values> {
        if placed.line != Line::Run {
            return None;
        }
        let run = placed.kind.as_ref()?.text.clone();
        let may = Preset::may(&run)?;
        let field = |name: &str| placed.fields.iter().find(|field| field.name == name);
        let tool = field("tool").and_then(|named| {
            let tool = project.tools.iter().find(|t| t.name == named.value.text)?;
            Some(
                match library.and_then(|library| keeps(library, &tool.tool)) {
                    Some(kept) => kept.tool.name.clone(),
                    None => tool.tool.kind.name().to_string(),
                },
            )
        });
        // In the order the run is best written with them.
        let fields = may
            .iter()
            .filter_map(|name| Some((name.to_string(), field(name)?.value.text.clone())))
            .collect();
        Some(Values { run, tool, fields })
    }

    /// What is said of them before they are saved.
    pub fn said(&self) -> String {
        let fields: Vec<String> = self
            .fields
            .iter()
            .map(|(n, v)| format!("{n}={v}"))
            .collect();
        let tool = self.tool.as_deref().map(|tool| format!(" with {tool}"));
        format!(
            "{}{}: {}",
            self.run,
            tool.unwrap_or_default(),
            fields.join(", ")
        )
    }
}

/// What is done with the library from a statement's properties.
#[derive(Debug, Clone)]
pub(crate) enum Act {
    /// Save the chosen tool to the library.
    SaveTool,
    /// Begin naming a preset made of the chosen run's values, or stop.
    Naming(bool),
    /// The preset's name, as far as it is typed.
    Name(String),
    /// Save the chosen run's values as a preset of the name typed.
    SavePreset,
}

/// What the window keeps while something is saved to the library: of
/// which statement, by its place in the outline.
#[derive(Debug, Default)]
pub(crate) struct Shelf {
    /// The name of a preset half typed.
    pub naming: Option<(usize, String)>,
    /// Why what was last asked of the library was not done.
    pub said: Option<(usize, String)>,
    /// True from when something is asked to be written until it is.
    pub busy: bool,
    /// True when the preset's name is to be given the keyboard.
    pub give: bool,
}

/// What is said of a tool kept in the library already.
const KEPT_AS: &str = "kept in the library as";

/// What saves a tool to the library.
const SAVE_TOOL: &str = "save to library";

/// What begins saving a run's values as a preset.
const SAVE_PRESET: &str = "save as preset";

impl Window {
    /// What the library keeps, when it reads and is there.
    pub(crate) fn library(&self) -> Option<&Library> {
        self.kept.as_deref()?.library()
    }

    /// What gives the preset's name the keyboard, with all it holds
    /// chosen, once it is begun.
    pub(crate) fn give_naming(&mut self) -> Vec<Box<dyn iced::advanced::widget::Operation>> {
        use iced::advanced::widget::operation::{focusable::focus, text_input::select_all};
        if !std::mem::take(&mut self.shelf.give) {
            return Vec::new();
        }
        vec![Box::new(focus(naming())), Box::new(select_all(naming()))]
    }

    /// Takes in what the library's file keeps now.
    pub(crate) fn kept(&mut self, kept: Arc<Kept>) {
        self.kept = Some(kept);
        self.retake();
    }

    /// Asks for `text` to be written to the library, unless something is
    /// being written already.
    fn shelve(&mut self, base: Option<String>, text: String, done: String) {
        let Some(kept) = &self.kept else {
            return;
        };
        if self.shelf.busy {
            return;
        }
        self.shelf.busy = true;
        self.shelf.said = None;
        self.jobs.ask(Shelving {
            place: kept.place.clone(),
            base,
            text,
            done,
        });
    }

    /// The library to put something into for the project, and what its
    /// file must hold for that; or why nothing can be put into it.
    fn shelf_base(&self) -> Result<(Option<String>, Library), String> {
        let Some(kept) = &self.kept else {
            return Err(NO_PLACE.to_string());
        };
        let project = self.project().ok_or_else(String::new)?;
        let (base, library) = kept.base(project.units)?;
        if library.units != project.units {
            let differ = UnitsDiffer {
                library: library.units,
                project: project.units,
            };
            return Err(differ.to_string());
        }
        Ok((base, library))
    }

    /// What the library keeps, for the properties to say: nothing where
    /// there is no file yet, or why nothing can be put into it.
    fn shelf_view(&self) -> Result<Option<&Library>, String> {
        let Some(kept) = &self.kept else {
            return Err(NO_PLACE.to_string());
        };
        if let Some(fault) = kept.fault() {
            return Err(fault);
        }
        let project = self.project().ok_or_else(String::new)?;
        let library = kept.library();
        if let Some(library) = library.filter(|library| library.units != project.units) {
            let differ = UnitsDiffer {
                library: library.units,
                project: project.units,
            };
            return Err(differ.to_string());
        }
        Ok(kept.library())
    }

    pub(crate) fn shelf_act(&mut self, act: Act) {
        let Some(at) = self.chosen else {
            return;
        };
        match act {
            Act::SaveTool => {
                if let Err(why) = self.save_tool(at) {
                    self.shelf.said = Some((at, why));
                }
            }
            Act::Naming(true) => {
                let made = self.project().map(|project| Library::empty(project.units));
                let library = self.library().or(made.as_ref());
                let run = self.entry().and_then(|e| e.placed.kind.as_ref());
                let run = run.map_or("", |kind| kind.text.as_str());
                let name = library.map(|l| preset_name(l, run)).unwrap_or_default();
                self.shelf.naming = Some((at, name));
                self.shelf.said = None;
                self.shelf.give = true;
            }
            Act::Naming(false) => {
                self.shelf.naming = None;
                self.shelf.said = None;
            }
            Act::Name(name) => {
                self.shelf.naming = Some((at, name));
                self.shelf.said = None;
            }
            Act::SavePreset => {
                if let Err(why) = self.save_preset(at) {
                    self.shelf.said = Some((at, why));
                }
            }
        }
    }

    /// Takes in what came of writing the library's file.
    fn shelved(&mut self, shelved: Result<String, Unshelved>) {
        self.shelf.busy = false;
        match shelved {
            Ok(done) => {
                self.shelf.naming = None;
                self.show_toast(done);
            }
            // Said on the card of what is chosen, or at the window's foot
            // where that says nothing of the library.
            Err(why) => {
                let card = self.entry().map(|entry| entry.placed.line);
                match self.chosen {
                    Some(at) if matches!(card, Some(Line::Tool | Line::Run)) => {
                        self.shelf.said = Some((at, why.to_string()));
                    }
                    _ => self.unopened = Some(Arc::new(FileError::Library(why))),
                }
            }
        }
    }

    /// Asks for the tool at `at` to be put into the library.
    fn save_tool(&mut self, at: usize) -> Result<(), String> {
        let (base, library) = self.shelf_base()?;
        let placed = &self.entries().get(at).ok_or_else(String::new)?.placed;
        let (Some(name), Some(kind)) = (&placed.name, &placed.kind) else {
            return Err(String::new());
        };
        let fields: Vec<(&str, &str)> = placed
            .fields
            .iter()
            .map(|field| (field.name.as_str(), field.value.text.as_str()))
            .collect();
        let named = tool_name(&library, name);
        let text = library
            .add_tool(&named, &kind.text, &fields, None)
            .map_err(|e| unlined(&e))?;
        let done = format!("{} {named} saved to the library", kind.text);
        self.shelve(base, text, done);
        Ok(())
    }

    /// Asks for the run at `at`'s values to be put into the library as a
    /// preset of the name typed.
    fn save_preset(&mut self, at: usize) -> Result<(), String> {
        let (base, library) = self.shelf_base()?;
        let name = match &self.shelf.naming {
            Some((naming, name)) if *naming == at => name.trim().to_string(),
            _ => return Ok(()),
        };
        let project = self.project().ok_or_else(String::new)?;
        let placed = &self.entries().get(at).ok_or_else(String::new)?.placed;
        let values = Values::of(placed, project, Some(&library)).ok_or_else(String::new)?;
        let fields: Vec<(&str, &str)> = values
            .fields
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let text = library
            .add_preset(&name, &values.run, None, values.tool.as_deref(), &fields)
            .map_err(|e| unlined(&e))?;
        let done = format!("preset {name} saved to the library");
        self.shelve(base, text, done);
        Ok(())
    }

    /// What the properties of the chosen statement say of the library: for
    /// a tool whether the library keeps it, or what saves it there, and
    /// for a run what saves its values as a preset. Nothing for any other
    /// statement.
    pub(crate) fn shelf_section(&self) -> Option<Element<'_, Message>> {
        let palette = self.palette;
        let at = self.chosen?;
        let entry = self.entries().get(at)?;
        let placed = &entry.placed;
        if !matches!(placed.line, Line::Tool | Line::Run) {
            return None;
        }
        let project = self.project()?;
        let quiet = |said: String| {
            text(said)
                .size(STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::WordOrGlyph)
        };
        let small = |word: &'static str, act: Option<Act>| {
            let can = act.is_some();
            button(text(word).size(STATUS).wrapping(Wrapping::None))
                .on_press_maybe(act.map(Message::Shelf))
                .padding([2, 8])
                .style(move |_, status| palette.small(can, status))
        };
        let mut section = column![report::heading(HEADING, palette)].spacing(5);
        let free = !self.shelf.busy;
        // Nothing is cloned or read for a frame: a library that is not
        // there yet keeps nothing.
        let library = match self.shelf_view() {
            Ok(library) => library,
            Err(why) => return Some(section.push(quiet(why)).into()),
        };
        match placed.line {
            Line::Tool => {
                let tool = placed.name.as_ref().and_then(|name| {
                    let tool = project.tools.iter().find(|t| t.name == *name)?;
                    keeps(library?, &tool.tool)
                });
                section = match tool {
                    Some(kept) => section.push(quiet(format!("{KEPT_AS} {}", kept.tool.name))),
                    None => section.push(small(SAVE_TOOL, free.then_some(Act::SaveTool))),
                };
            }
            _ => {
                let values = Values::of(placed, project, library)?;
                match self
                    .shelf
                    .naming
                    .as_ref()
                    .filter(|(naming, _)| *naming == at)
                {
                    None => section = section.push(small(SAVE_PRESET, Some(Act::Naming(true)))),
                    Some((_, name)) => {
                        let input = text_input(NAME, name)
                            .id(naming())
                            .on_input(|typed| Message::Shelf(Act::Name(typed)))
                            .on_submit(Message::Shelf(Act::SavePreset))
                            .padding([1.0, INSET])
                            .width(Fill)
                            .style(move |_, status| palette.input(false, status));
                        let line = row![
                            input,
                            small(SAVE, free.then_some(Act::SavePreset)),
                            small(CANCEL, Some(Act::Naming(false))),
                        ]
                        .spacing(BESIDE)
                        .align_y(Center);
                        section = section.push(line).push(quiet(values.said()));
                    }
                }
            }
        }
        let said = self.shelf.said.as_ref().filter(|(of, _)| *of == at);
        if let Some((_, why)) = said {
            section = section.push(crate::properties::kept(why, palette));
        }
        let unread = self
            .kept
            .as_ref()
            .and_then(|kept| kept.unread_said(palette));
        Some(section.push(unread).into())
    }
}

/// Why something was not put into the library, without the line of it
/// that it would have stood on: it stands on none.
fn unlined(e: &LibraryError) -> String {
    let said = e.to_string();
    let line = format!("line {}: ", e.line);
    said.strip_prefix(&line).unwrap_or(&said).to_string()
}

/// The name the preset's name is typed in goes by among the widgets.
pub(crate) fn naming() -> iced::advanced::widget::Id {
    iced::advanced::widget::Id::new("preset name")
}

/// What the properties' part about the library is headed.
const HEADING: &str = "library";

/// What stands where a preset's name is typed until it is.
const NAME: &str = "name";

/// What saves a preset of the name typed.
const SAVE: &str = "save";

/// What stops naming a preset.
const CANCEL: &str = "cancel";

/// What is said where the system names no place for the user's settings.
const NO_PLACE: &str = "the system names no place for the library: give one with BEDEV_LIBRARY";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::Answer;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bedev-library-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const LIBRARY: &str = "\
units mm

machine Mill \"mill.machine\"

tool T5 Endmill(dia=10, flute_len=22, note=\"3 flute carbide\")
tool T7 Drill(dia=5, point=118, flute_len=30)

preset Rough Pocket(tool=T5, stepover=4, stepdown=2.5, direction=climb, entry=plunge,
                    feed=800, plunge=300, lift=5, spindle=8000, coolant=on)
preset Holes Drill(tool=Drill, feed=200, lift=5, spindle=1500, coolant=on)
";

    const PROJECT: &str = "\
units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=6)
setup Top(offset=G54, sits=0 0 0)
";

    #[test]
    fn a_library_is_read_as_it_is_there_not_there_or_does_not_read() {
        let dir = scratch("read");
        let place = dir.join("library.txt");
        let kept = Kept::read(&place);
        assert!(matches!(kept.read, Ok(None)));
        assert!(kept.fault().is_none());

        std::fs::write(&place, LIBRARY).unwrap();
        let kept = Kept::read(&place);
        assert_eq!(kept.library().unwrap().tools.len(), 2);
        assert!(kept
            .unread_said(crate::palette::Palette::default())
            .is_none());

        // A statement that does not read is said in the core's words,
        // and the rest is kept.
        let bad = LIBRARY.replace("dia=5", "dai=5") + "shelf Top\n";
        std::fs::write(&place, &bad).unwrap();
        let kept = Kept::read(&place);
        let library = kept.library().unwrap();
        assert!(kept.fault().is_none());
        assert_eq!((library.tools.len(), library.unread.len()), (1, 2));
        let unread: Vec<String> = kept.unread().collect();
        let core: Vec<String> = library.unread.iter().map(|e| e.to_string()).collect();
        assert_eq!(unread, core);
        assert_eq!(
            unread,
            [
                "line 6: `dia` is not given",
                "line 11: no line of a library begins with `shelf`"
            ]
        );
        assert!(kept
            .unread_said(crate::palette::Palette::default())
            .is_some());

        std::fs::write(&place, "units mm\nunits inch\n").unwrap();
        let kept = Kept::read(&place);
        assert!(kept.library().is_none());
        assert_eq!(kept.unread().count(), 0);
        let fault = kept.fault().unwrap();
        assert!(fault.starts_with("the library "), "{fault}");
        assert!(fault.contains("line 2"), "{fault}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_library_with_no_file_is_made_and_one_changed_since_it_was_read_is_not_written_over() {
        let dir = scratch("shelve");
        let place = dir.join("deeper").join("library.txt");
        let made = Shelving {
            place: place.clone(),
            base: None,
            text: "units mm\ntool T1 Endmill(dia=6)\n".to_string(),
            done: String::new(),
        };
        shelve(&made).unwrap();
        assert_eq!(std::fs::read_to_string(&place).unwrap(), made.text);
        // Made again, it is there now.
        assert!(matches!(shelve(&made), Err(Unshelved::Changed)));

        let next = Shelving {
            base: Some(made.text.clone()),
            text: format!("{}tool T2 Endmill(dia=8)\n", made.text),
            ..made.clone()
        };
        shelve(&next).unwrap();
        assert_eq!(std::fs::read_to_string(&place).unwrap(), next.text);
        // Its base is no longer what the file holds.
        assert!(matches!(shelve(&next), Err(Unshelved::Changed)));
        assert_eq!(std::fs::read_to_string(&place).unwrap(), next.text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_watch_reads_the_library_when_it_opens_and_when_its_file_changes() {
        let dir = scratch("watch");
        let place = dir.join("library.txt");
        let (send, got) = std::sync::mpsc::channel();
        let watch = Watch::spawn(place.clone(), move |kept| send.send(kept).is_ok());
        let wait = Duration::from_secs(5);
        let first = got.recv_timeout(wait).unwrap();
        assert!(matches!(first.read, Ok(None)));
        std::fs::write(&place, LIBRARY).unwrap();
        let second = got.recv_timeout(wait).unwrap();
        assert_eq!(second.library().unwrap().presets.len(), 2);
        drop(watch);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_read_that_panics_is_a_library_not_read_and_the_file_is_read_again() {
        use std::sync::atomic::AtomicUsize;

        static READS: AtomicUsize = AtomicUsize::new(0);
        fn read(place: &Path) -> Kept {
            if READS.fetch_add(1, Ordering::Relaxed) == 0 {
                panic!("the library went wrong");
            }
            Kept::read(place)
        }
        let dir = scratch("panics");
        let place = dir.join("library.txt");
        let (send, got) = std::sync::mpsc::channel();
        let watch = Watch::spawn_reading(place.clone(), read, move |kept| send.send(kept).is_ok());
        let wait = Duration::from_secs(5);
        let first = got.recv_timeout(wait).unwrap();
        let Err(Unread::Panicked(why)) = &first.read else {
            panic!("{:?}", first.read);
        };
        assert!(why.to_string().contains("the library went wrong"), "{why}");
        std::fs::write(&place, LIBRARY).unwrap();
        let second = got.recv_timeout(wait).unwrap();
        assert_eq!(second.library().unwrap().presets.len(), 2);
        drop(watch);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tools_are_given_the_numbers_the_core_gives_one_after_another() {
        let library = Library::read(LIBRARY).unwrap();
        let project = Project::read(PROJECT).unwrap();
        // The project has a T5, so the library's T5 is given the smallest
        // number free, and T7 its own.
        let given = tools_given(&library, &project, &[]).unwrap();
        assert_eq!(given_name(&given[0]), "T1");
        assert_eq!(given_name(&given[1]), "T7");
        assert!(!given[0].contains("note"));
        // With both chosen, T7 first, each is given a number of its own.
        let given = tools_given(&library, &project, &[1, 0]).unwrap();
        assert_eq!(given[1], "tool T7 Drill(dia=5, point=118, flute_len=30)");
        assert_eq!(given[0], "tool T1 Endmill(dia=10, flute_len=22)");
        let taking_t1 = Project::read(&format!(
            "{PROJECT}tool T1 Drill(dia=3, point=118, flute_len=20)\n"
        ))
        .unwrap();
        let given = tools_given(&library, &taking_t1, &[0]).unwrap();
        assert_eq!(given_name(&given[0]), "T2");
        let inch = Project::read(&PROJECT.replace("units mm", "units inch")).unwrap();
        assert!(tools_given(&library, &inch, &[]).is_err());
    }

    #[test]
    fn a_tool_is_saved_under_its_own_name_or_a_free_one_and_a_kept_tool_is_found() {
        let library = Library::read(LIBRARY).unwrap();
        assert_eq!(tool_name(&library, "T3"), "T3");
        assert_eq!(tool_name(&library, "T5"), "T1");
        let project = Project::read(PROJECT).unwrap();
        assert!(keeps(&library, &project.tools[0].tool).is_none());
        let same = Project::read(&PROJECT.replace("dia=6", "dia=10, flute_len=22")).unwrap();
        assert_eq!(
            keeps(&library, &same.tools[0].tool).unwrap().tool.name,
            "T5"
        );
        assert_eq!(tool_said(&library.tools[0]), "Endmill 10");

        // Tools of one kind and diameter are told apart by what they do
        // not share, and a corner radius is said wherever one is stated.
        let alike = Library::read(
            "units mm
tool T1 Endmill(dia=6, flute_len=20)
tool T2 Endmill(dia=6, flute_len=20, corner_radius=0.5)
tool T3 Endmill(dia=6, flute_len=30, corner_radius=0.5)
tool T4 Endmill(dia=6, flute_len=30, corner_radius=1)
tool T5 Endmill(dia=8, flute_len=30, corner_radius=1)
tool T6 Drill(dia=6, point=118, flute_len=40)
",
        )
        .unwrap();
        let told: Vec<String> = (0..6).map(|at| tool_told(&alike, at)).collect();
        assert_eq!(
            told,
            [
                "Endmill 6 flute_len=20",
                "Endmill 6 flute_len=20 corner_radius=0.5",
                "Endmill 6 flute_len=30 corner_radius=0.5",
                "Endmill 6 flute_len=30 corner_radius=1",
                "Endmill 8 corner_radius=1",
                "Drill 6",
            ]
        );
        assert_eq!(tool_told(&alike, 9), "");
        assert_eq!(preset_name(&library, "Pocket"), "Pocket1");
    }

    #[test]
    fn a_runs_values_are_saved_as_a_preset_for_its_tool_without_what_the_project_says() {
        let library = Library::read(LIBRARY).unwrap();
        let text = format!(
            "{PROJECT}frame F(origin=0 0 0, normal=0 0 1, u=1 0 0)\n\
             curve Rim Loop(frame=F, 5 5, 55 5, 55 55, 5 55)\n\
             surface Deck Region(loop=Rim)\n\
             run Pocket(setup=Top, tool=T5, floor=Deck, stepover=2, stepdown=1, direction=climb, \
             entry=plunge, feed=500, plunge=200, lift=5, spindle=9000, coolant=on)\n"
        );
        let project = Project::read(&text).unwrap();
        let run = project
            .statements
            .iter()
            .find(|s| s.line == Line::Run)
            .unwrap();
        let values = Values::of(run, &project, Some(&library)).unwrap();
        assert_eq!(values.run, "Pocket");
        // The library keeps no tool like T5, so it is for any end mill.
        assert_eq!(values.tool.as_deref(), Some("Endmill"));
        let names: Vec<&str> = values.fields.iter().map(|(n, _)| n.as_str()).collect();
        assert!(
            !names.contains(&"setup") && !names.contains(&"tool"),
            "{names:?}"
        );
        assert!(!names.contains(&"floor"), "{names:?}");
        assert!(
            names.contains(&"stepover") && names.contains(&"spindle"),
            "{names:?}"
        );
        let fields: Vec<(&str, &str)> = values
            .fields
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        let saved = library
            .add_preset("Fine", &values.run, None, values.tool.as_deref(), &fields)
            .unwrap();
        let again = Library::read(&saved).unwrap();
        let fine = again.presets.iter().find(|p| p.name == "Fine").unwrap();
        assert!(again
            .presets_for("Pocket", &project.tools[0].tool)
            .contains(&fine));
        assert!(values.said().starts_with("Pocket with Endmill: stepover=2"));
    }

    #[test]
    fn a_library_made_for_a_project_in_inches_is_written_in_inches() {
        let text = "units inch
stock Box(w=4, l=4, h=1, x=0, y=0, z=0)
tool T5 Endmill(dia=0.375)
";
        let mut bench = crate::edit::tests::Bench::open("shelf-inch", text);
        let dir = scratch("inch");
        let place = dir.join("bedev").join("library.txt");
        let kept = Arc::new(Kept::read(&place));
        bench.window.update(Message::Kept(kept));
        let entries = bench.window.entries();
        let tool = entries
            .iter()
            .position(|e| e.placed.line == Line::Tool)
            .unwrap();
        bench.window.update(Message::Choose(tool));
        bench.window.update(Message::Shelf(Act::SaveTool));
        let said = bench.window.shelf.said.clone().map(|(_, said)| said);
        let (_, job) = bench
            .window
            .jobs
            .taken::<Shelving>()
            .unwrap_or_else(|| panic!("it is asked to be written: {said:?}"));
        assert_eq!(job.base, None);
        assert_eq!(
            job.text,
            "version 1\nunits inch\ntool T5 Endmill(dia=0.375)\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_library_not_written_is_said_whatever_is_chosen_or_asked_for_since() {
        let text = "units mm
stock Box(w=4, l=4, h=1, x=0, y=0, z=0)
tool T5 Endmill(dia=3)
";
        let mut bench = crate::edit::tests::Bench::open("shelf-fails", text);
        let window = &mut bench.window;
        let ask = |window: &mut Window| {
            window.jobs.ask(Shelving {
                place: PathBuf::from("library.txt"),
                base: None,
                text: String::new(),
                done: String::new(),
            });
            let (serial, _) = window.jobs.taken::<Shelving>().unwrap();
            Answer::of::<Shelving>(serial, Ok(Err(Unshelved::Changed)))
        };
        let tool = window
            .entries()
            .iter()
            .position(|e| e.placed.line == Line::Tool);
        window.chosen = tool;
        let (older, newer) = (ask(window), ask(window));
        window.answer(older);
        let said = window.shelf.said.take();
        assert_eq!(said.map(|(at, _)| Some(at)), Some(tool));
        // Where no card says anything of the library, the window's foot
        // says it.
        window.chosen = None;
        window.answer(newer);
        assert!(matches!(
            window.unopened.as_deref(),
            Some(FileError::Library(Unshelved::Changed))
        ));
    }

    #[test]
    fn a_tool_and_a_runs_values_are_saved_from_the_properties_to_a_library_made_for_them() {
        let text = "units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame F(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=F, 5 5, 55 5, 55 55, 5 55)
surface Deck Region(loop=Rim)
run Pocket(setup=Top, tool=T5, floor=Deck, stepover=4.0, stepdown=5, direction=climb,
           entry=plunge, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";
        let mut bench = crate::edit::tests::Bench::open("shelf-save", text);
        let dir = scratch("save");
        let place = dir.join("bedev").join("library.txt");
        let read = |bench: &mut crate::edit::tests::Bench| {
            let kept = Arc::new(Kept::read(&place));
            bench.window.update(Message::Kept(kept));
        };
        read(&mut bench);
        let at = |bench: &crate::edit::tests::Bench, line: Line| {
            let entries = bench.window.entries();
            entries.iter().position(|e| e.placed.line == line).unwrap()
        };
        let tool = at(&bench, Line::Tool);
        bench.window.update(Message::Choose(tool));
        bench.window.update(Message::Shelf(Act::SaveTool));
        let (serial, job) = bench
            .window
            .jobs
            .taken::<Shelving>()
            .expect("it is asked to be written");
        assert_eq!(job.base, None);
        assert_eq!(job.text, "version 1\nunits mm\ntool T5 Endmill(dia=10.0)\n");
        // One thing is written at a time.
        bench.window.update(Message::Shelf(Act::SaveTool));
        assert!(bench.window.jobs.taken::<Shelving>().is_none());
        shelve(&job).unwrap();
        let written = Answer::of::<Shelving>(serial, Ok(Ok(job.done.clone())));
        bench.window.answer(written);
        read(&mut bench);
        let library = bench.window.library().unwrap();
        assert_eq!(library.tools[0].tool.name, "T5");

        let run = at(&bench, Line::Run);
        bench.window.update(Message::Choose(run));
        bench.window.update(Message::Shelf(Act::Naming(true)));
        let naming = bench.window.shelf.naming.clone().map(|(_, name)| name);
        assert_eq!(naming.as_deref(), Some("Pocket1"));
        // A name that is no name is refused where it was typed.
        bench
            .window
            .update(Message::Shelf(Act::Name("two words".to_string())));
        bench.window.update(Message::Shelf(Act::SavePreset));
        assert!(bench.window.jobs.taken::<Shelving>().is_none());
        let said = bench.window.shelf.said.clone().map(|(_, said)| said);
        assert!(
            said.as_ref()
                .is_some_and(|said| said.starts_with("this is written `preset Name")),
            "{said:?}"
        );
        bench
            .window
            .update(Message::Shelf(Act::Name("Rough".to_string())));
        bench.window.update(Message::Shelf(Act::SavePreset));
        let (_, job) = bench
            .window
            .jobs
            .taken::<Shelving>()
            .expect("it is asked to be written");
        assert_eq!(
            job.base.as_deref(),
            Some("version 1\nunits mm\ntool T5 Endmill(dia=10.0)\n")
        );
        let preset = job.text.lines().find(|l| l.starts_with("preset")).unwrap();
        assert!(
            preset.starts_with("preset Rough Pocket(tool=T5, stepover=4.0, stepdown=5"),
            "{preset}"
        );
        assert!(
            !preset.contains("floor") && !preset.contains("setup"),
            "{preset}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
