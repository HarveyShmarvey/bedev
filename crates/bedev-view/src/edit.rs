//! Changing the project from the window: a value written anew, a field, a
//! row or a statement put in or taken out, a run moved. A change is asked
//! of the project's text off the thread that draws, written to the
//! project's file, and shown when the file is read again. What the window
//! keeps is its own: what is half typed, and the texts it wrote over, to
//! go back to.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use bedev_project::{EditError, Line, Project};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Id, Operation};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::Rectangle;

use crate::adding;
use crate::import;
use crate::outline::{self, Entry};
use crate::panes::Kind;
use crate::watch::Unplanned;
use crate::{play, Message, Window};

/// Where something is typed: over a value of the chosen statement, or
/// where something new is to be put in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    /// The kind word before the bracket.
    Kind,
    /// What a statement with no bracket says after its first word.
    Value,
    /// The value of the field with this name.
    Field(String),
    /// The row at this place among the statement's rows, from nothing.
    Row(usize),
    /// A field to be put into the chosen statement's bracket, typed as its
    /// name, `=` and its value.
    NewField,
    /// A row to be put into the chosen statement's bracket, to be the row
    /// at this place among its rows.
    NewRow(usize),
}

impl Spot {
    /// The spot as the project's text is asked for it, when it is a value
    /// that is there already.
    fn of(&self) -> Option<bedev_project::Spot<'_>> {
        match self {
            Spot::Kind => Some(bedev_project::Spot::Kind),
            Spot::Value => Some(bedev_project::Spot::Value),
            Spot::Field(name) => Some(bedev_project::Spot::Field(name)),
            Spot::Row(at) => Some(bedev_project::Spot::Row(*at)),
            Spot::NewField | Spot::NewRow(_) => None,
        }
    }

    /// True when what is typed at the spot is new, and stands over
    /// nothing.
    pub fn puts_in(&self) -> bool {
        self.of().is_none()
    }

    /// What the statement says at the spot, as it is written.
    fn written<'a>(&self, entry: &'a Entry) -> Option<&'a str> {
        let placed = &entry.placed;
        let value = match self {
            Spot::Kind => placed.kind.as_ref(),
            Spot::Value => placed.value.as_ref(),
            Spot::Field(name) => placed
                .fields
                .iter()
                .find(|f| f.name == *name)
                .map(|f| &f.value),
            Spot::Row(at) => placed.rows.get(*at),
            Spot::NewField | Spot::NewRow(_) => None,
        };
        value.map(|v| v.text.as_str())
    }
}

/// What is chosen once a text the window wrote is read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Follow {
    /// The statement at this place among those of its kind of line.
    Nth(Line, usize),
    /// The statement at this place, or the last when there are fewer.
    Statement(usize),
}

/// A text the window wrote over, and the statement to choose once it is
/// back: its kind of line and its place among those of the kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub text: String,
    pub chosen: Option<(Line, usize)>,
}

/// One change to the project's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// One value of the statement at this place written anew.
    Set {
        statement: usize,
        spot: Spot,
        value: String,
    },
    /// A field put into the bracket of the statement at this place.
    InsertField {
        statement: usize,
        name: String,
        value: String,
    },
    /// A field taken out of it.
    RemoveField { statement: usize, name: String },
    /// A row put into the bracket of the statement at this place, to be
    /// the row at `index` among its rows.
    InsertRow {
        statement: usize,
        index: usize,
        row: String,
    },
    /// The row at `index` taken out of it.
    RemoveRow { statement: usize, index: usize },
    /// A whole statement put in under the one at this place, or at the
    /// text's end.
    Insert { after: Option<usize>, new: String },
    /// The statement at this place taken out.
    Remove { statement: usize },
    /// The statement at this place written again under itself.
    Duplicate { statement: usize },
    /// The statement at one place among those of its kind of line moved
    /// to stand at another.
    Move { line: Line, nth: usize, to: usize },
    /// The text the window last wrote over, put back.
    Undo(Step),
    /// The text an undo wrote over, put back.
    Redo(Step),
}

/// A change, and the text it is made to: what the file must still hold for
/// the change to be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub base: String,
    pub change: Change,
}

/// Why a change was not written.
#[derive(Debug)]
pub enum Refused {
    /// The project's text refused it.
    Edit(EditError),
    /// The text has no statement at a place the change names.
    NoStatement,
    /// The file no longer holds the text the change was made to.
    Changed,
    /// The file could not be read or written.
    File(std::io::Error),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Edit(e) => write!(f, "{e}"),
            Refused::NoStatement => write!(f, "the project has no such statement"),
            Refused::Changed => write!(f, "the file has changed since it was read"),
            Refused::File(e) => write!(f, "the file was not written: {e}"),
        }
    }
}

impl std::error::Error for Refused {}

/// A job once it has been tried: the text the file now holds, or why it
/// holds what it did.
#[derive(Debug)]
pub struct Done {
    pub job: Job,
    pub wrote: Result<String, Refused>,
}

impl Change {
    /// Where what the change puts in was typed, when it was typed.
    fn typed_at(&self) -> Option<Spot> {
        match self {
            Change::Set { spot, .. } => Some(spot.clone()),
            Change::InsertField { .. } => Some(Spot::NewField),
            Change::InsertRow { index, .. } => Some(Spot::NewRow(*index)),
            _ => None,
        }
    }

    /// The value of the chosen statement the change takes out, when it
    /// takes one out.
    fn taken_at(&self) -> Option<Spot> {
        match self {
            Change::RemoveField { name, .. } => Some(Spot::Field(name.clone())),
            Change::RemoveRow { index, .. } => Some(Spot::Row(*index)),
            _ => None,
        }
    }
}

impl Job {
    /// The text the job's change makes of its base.
    pub fn text(&self) -> Result<String, Refused> {
        let base = self.base.as_str();
        let read = || Project::read(base).map_err(|e| Refused::Edit(EditError::Read(e)));
        let changed = match &self.change {
            Change::Set {
                statement,
                spot,
                value,
            } => match spot.of() {
                Some(spot) => bedev_project::set(base, *statement, spot, value),
                None => Err(EditError::NoSpot),
            },
            Change::InsertField {
                statement,
                name,
                value,
            } => bedev_project::insert_field(base, *statement, name, value),
            Change::RemoveField { statement, name } => {
                bedev_project::remove_field(base, *statement, name)
            }
            Change::InsertRow {
                statement,
                index,
                row,
            } => bedev_project::insert_row(base, *statement, *index, row),
            Change::RemoveRow { statement, index } => {
                bedev_project::remove_row(base, *statement, *index)
            }
            Change::Insert { after, new } => {
                // With none to stand under, it stands under the last.
                let after = match after {
                    Some(after) => *after,
                    None => read()?.statements.len().saturating_sub(1),
                };
                bedev_project::insert_after(base, after, new)
            }
            Change::Remove { statement } => bedev_project::remove_statement(base, *statement),
            Change::Duplicate { statement } => {
                let project = read()?;
                let placed = project
                    .statements
                    .get(*statement)
                    .ok_or(Refused::Edit(EditError::NoStatement(*statement)))?;
                // The statement's own lines, as they are written.
                let lines: Vec<&str> = base
                    .lines()
                    .skip(placed.first - 1)
                    .take(placed.last + 1 - placed.first)
                    .collect();
                bedev_project::insert_after(base, *statement, &lines.join("\n"))
            }
            Change::Move { line, nth, to } => {
                let project = read()?;
                let at = |nth| project.statement(*line, nth).ok_or(Refused::NoStatement);
                let (moved, other) = (at(*nth)?, at(*to)?);
                // A statement moved down stands just under the one of its
                // kind it passes, and one moved up just over it.
                if to > nth {
                    bedev_project::move_after(base, moved, other)
                } else {
                    bedev_project::move_before(base, moved, Some(other))
                }
            }
            Change::Undo(step) | Change::Redo(step) => Ok(step.text.clone()),
        };
        changed.map_err(Refused::Edit)
    }
}

/// What is being typed at one spot: over a value of the chosen statement,
/// or something new.
#[derive(Debug, Clone)]
pub struct Editing {
    pub spot: Spot,
    pub typed: String,
    /// Why what was typed was not written, if it was tried and refused.
    pub refused: Option<String>,
    /// True once the keyboard has been given to the value.
    given: bool,
    /// Whether the value had the keyboard when the widgets were last asked.
    focused: Arc<AtomicBool>,
}

/// What the window keeps while the project is changed from it.
#[derive(Debug, Default)]
pub struct Edits {
    pub editing: Option<Editing>,
    /// The texts the window wrote over, the latest last.
    undo: Vec<Step>,
    /// The texts its undos wrote over, the latest last.
    redo: Vec<Step>,
    /// The texts it wrote that have yet to be read back, the latest last.
    written: Vec<String>,
    /// What to choose when the file is next read.
    follow: Option<Follow>,
    /// A job that has yet to be handed over.
    asked: Option<Job>,
    /// True from when a job is asked until it is done.
    busy: bool,
    /// Why the last change that was no value's was not made.
    pub said: Option<String>,
    /// A quiet notice that is not a fault (such as nothing left to undo).
    pub notice: Option<String>,
    /// Why a value of the chosen statement was not taken out, with which.
    pub kept: Option<(Spot, String)>,
    /// True when something was refused and why has yet to be brought into
    /// sight.
    pub refused: bool,
}

impl Edits {
    /// True when at least one change can be undone.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// True when at least one undone change can be redone.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// What choosing a statement does: the value half typed is dropped, no
    /// run is waited for, and what was last said is said no longer.
    pub fn chose(&mut self) {
        self.editing = None;
        self.follow = None;
        self.said = None;
        self.notice = None;
        self.kept = None;
    }

    /// Forgets every text the window wrote: the file is not its own any more.
    fn outside(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.written.clear();
    }
}

/// What the window is asked to do to the project.
#[derive(Debug, Clone)]
pub enum Act {
    /// Begin typing over a value of the chosen statement.
    Open(Spot),
    /// What is typed is now this.
    Typed(String),
    /// Fill `name=` into the new-field input and keep focus on it.
    PickField(&'static str),
    /// Write what is typed.
    Commit,
    /// Drop what is typed.
    Abandon,
    /// Take a field out of the chosen statement.
    RemoveField(String),
    /// Take the row at this place out of the chosen statement.
    RemoveRow(usize),
    /// Take the chosen statement out.
    Remove,
    /// Write the chosen statement again under itself.
    Duplicate,
    /// Move the chosen run, setup or tool one place among those of its
    /// kind.
    Move {
        down: bool,
    },
    Undo,
    Redo,
    /// A job was tried.
    Done(Arc<Done>),
}

/// What is said of a field typed with no `=` in it.
pub const NO_EQUALS: &str = "a field is written as its name, = and its value";

/// The name the value being typed goes by among the widgets.
pub fn input() -> Id {
    Id::new("value")
}

/// Gives the keyboard to the value being typed when `give`, and says in
/// `focused` whether it has it.
fn focus(give: bool, focused: Arc<AtomicBool>) -> impl Operation {
    struct Focus {
        give: bool,
        focused: Arc<AtomicBool>,
    }

    impl Operation for Focus {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn focusable(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
            if id == Some(&input()) {
                if self.give {
                    state.focus();
                }
                self.focused.store(state.is_focused(), Ordering::Relaxed);
            } else if self.give {
                state.unfocus();
            }
        }
    }

    Focus { give, focused }
}

/// Asks the widgets whether one that is typed in has the keyboard.
#[derive(Debug, Default)]
pub struct Typing {
    /// True once a widget that has the keyboard has been met.
    pub any: bool,
}

impl Operation for Typing {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        self.any |= state.is_focused();
    }
}

impl Window {
    /// The project's statements as the outline lists them: those of the
    /// text last read, whether or not it could be planned.
    pub(crate) fn entries(&self) -> &[Entry] {
        match (&self.unplanned, self.part()) {
            (Some(unplanned), _) => &unplanned.outline,
            (None, Some(part)) => &part.outline,
            (None, None) => &[],
        }
    }

    /// The project's text as the file held it when it last read.
    pub(crate) fn held(&self) -> Option<&str> {
        match &self.unplanned {
            Some(unplanned) => Some(unplanned.text.text()),
            None => self.part().map(|part| part.text.text()),
        }
    }

    /// Takes the job that has yet to be handed to whatever writes the file.
    pub(crate) fn take_job(&mut self) -> Option<Job> {
        self.edits.asked.take()
    }

    /// The operation that keeps the keyboard on the value being typed.
    /// Typing is abandoned once the value has lost the keyboard, except for
    /// [`Spot::NewField`] which stays open so optional-field chips stay
    /// clickable.
    pub(crate) fn keep_typing(&mut self) -> Option<Box<dyn Operation>> {
        let editing = self.edits.editing.as_mut()?;
        if editing.spot != Spot::NewField
            && editing.given
            && !editing.focused.load(Ordering::Relaxed)
        {
            self.edits.editing = None;
            return None;
        }
        let give = !std::mem::replace(&mut editing.given, true);
        Some(Box::new(focus(give, editing.focused.clone())))
    }

    /// What a key pressed says to the window. `captured` is true when a
    /// widget took the key for itself, or one that is typed in has the
    /// keyboard: no key is the window's while something is typed.
    pub(crate) fn key(&self, key: &Key, modifiers: Modifiers, captured: bool) -> Option<Message> {
        let act = |act| Some(Message::Edit(act));
        if self.edits.editing.is_some() {
            return match key {
                Key::Named(Named::Escape) => act(Act::Abandon),
                _ => None,
            };
        }
        if let Some(adding) = &self.adding {
            if let Some(act) = adding.key(key, modifiers) {
                return Some(Message::Add(act));
            }
            if adding.typing() {
                return None;
            }
        }
        if matches!(key, Key::Named(Named::Escape)) && self.importing.is_some() {
            return Some(Message::Import(import::Act::Abandon));
        }
        if matches!(key, Key::Named(Named::Escape)) && self.retarget.is_some() {
            return Some(Message::Retarget(None));
        }
        if matches!(key, Key::Named(Named::Escape)) && self.save_guard.is_some() {
            return Some(Message::CancelSaveProgram);
        }
        if matches!(key, Key::Named(Named::Escape)) && self.views_open {
            return Some(Message::View(crate::views::Act::Panel(false)));
        }
        if captured || self.part().is_none() {
            return None;
        }
        // A statement being put in is dropped whether or not it has the
        // keyboard, and is given it back.
        if self.adding.is_some() {
            match key {
                Key::Named(Named::Escape) => return Some(Message::Add(adding::Act::Abandon)),
                Key::Named(Named::Tab) => return Some(Message::Add(adding::Act::Back)),
                _ => {}
            }
        }
        if matches!(key, Key::Named(Named::Escape)) && self.chosen.is_some() {
            return Some(Message::ClearChoice);
        }
        let alone = modifiers.is_empty();
        // The keys that play a run are the 3D view's: they are heard when
        // it is the pane that was last pressed.
        if alone && self.head.is_some() && self.view_pressed() {
            let play = match key.as_ref() {
                Key::Named(Named::Space) => Some(play::Act::Toggle),
                Key::Named(Named::ArrowLeft) => Some(play::Act::Step { on: false }),
                Key::Named(Named::ArrowRight) => Some(play::Act::Step { on: true }),
                Key::Named(Named::Home) => Some(play::Act::Jump { end: false }),
                Key::Named(Named::End) => Some(play::Act::Jump { end: true }),
                _ => None,
            };
            if let Some(act) = play {
                return Some(Message::Play(act));
            }
        }
        match key.as_ref() {
            Key::Named(Named::ArrowUp) if modifiers.alt() => act(Act::Move { down: false }),
            Key::Named(Named::ArrowDown) if modifiers.alt() => act(Act::Move { down: true }),
            Key::Named(Named::ArrowUp) if alone => {
                let order = outline::visible(self.entries(), self.collapsed);
                let pos = order.iter().position(|&at| Some(at) == self.chosen)?;
                order.get(pos.checked_sub(1)?).copied().map(Message::Choose)
            }
            Key::Named(Named::ArrowDown) if alone => {
                let order = outline::visible(self.entries(), self.collapsed);
                match self
                    .chosen
                    .and_then(|c| order.iter().position(|&at| at == c))
                {
                    Some(pos) => order.get(pos + 1).copied().map(Message::Choose),
                    None => order.first().copied().map(Message::Choose),
                }
            }
            Key::Character("+") if !modifiers.command() => Some(Message::Add(adding::Act::Open)),
            Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("z") => {
                act(if modifiers.shift() {
                    Act::Redo
                } else {
                    Act::Undo
                })
            }
            Key::Character(c) if modifiers.command() && c.eq_ignore_ascii_case("y") => {
                act(Act::Redo)
            }
            _ => None,
        }
    }

    /// Asks for a change to `base`, unless one is still being made.
    pub(crate) fn ask(&mut self, base: Option<String>, change: Change) {
        if self.edits.busy {
            return;
        }
        if let Some(base) = base {
            self.edits.asked = Some(Job { base, change });
            self.edits.busy = true;
            self.edits.kept = None;
        }
    }

    /// The text the file holds if nothing but the window has written it
    /// since it was read.
    fn ahead(&self) -> Option<String> {
        match self.edits.written.last() {
            Some(text) => Some(text.clone()),
            None => self.held().map(str::to_string),
        }
    }

    /// The chosen statement's kind of line and its place among those of
    /// the kind, as the file has it.
    fn chosen_nth(&self) -> Option<(Line, usize)> {
        let placed = &self.entry()?.placed;
        let nth = match self.edits.follow {
            Some(Follow::Nth(line, nth)) if line == placed.line => nth,
            _ => placed.index,
        };
        Some((placed.line, nth))
    }

    /// Asks for what is typed to be written, as the spot it is typed at
    /// says: over a value, or as something new.
    fn commit(&mut self) {
        let Some(editing) = &mut self.edits.editing else {
            return;
        };
        let (spot, typed) = (editing.spot.clone(), editing.typed.clone());
        // Something new with nothing typed is nothing new.
        if spot.puts_in() && typed.trim().is_empty() {
            self.edits.editing = None;
            return;
        }
        let change = match (&spot, self.chosen) {
            (_, None) => return,
            (Spot::NewField, Some(statement)) => match typed.split_once('=') {
                Some((name, value)) => Change::InsertField {
                    statement,
                    name: name.trim().to_string(),
                    value: value.trim().to_string(),
                },
                None => {
                    editing.refused = Some(NO_EQUALS.to_string());
                    self.edits.refused = true;
                    return;
                }
            },
            (Spot::NewRow(index), Some(statement)) => Change::InsertRow {
                statement,
                index: *index,
                row: typed,
            },
            (_, Some(statement)) => {
                let written = self.entry().and_then(|entry| spot.written(entry));
                if written == Some(typed.as_str()) {
                    self.edits.editing = None;
                    return;
                }
                Change::Set {
                    statement,
                    spot,
                    value: typed,
                }
            }
        };
        self.ask(self.held().map(str::to_string), change);
    }

    pub(crate) fn edit(&mut self, act: Act) {
        if !matches!(act, Act::Done(_)) {
            self.edits.notice = None;
        }
        match act {
            Act::Open(spot) => {
                let entry = self.entry();
                // A field or a row that is put into the chosen statement
                // is typed from nothing.
                let typed = match &spot {
                    Spot::NewField | Spot::NewRow(_) => entry.map(|_| ""),
                    spot => entry.and_then(|entry| spot.written(entry)),
                };
                let Some(typed) = typed.map(str::to_string) else {
                    return;
                };
                self.edits.kept = None;
                self.edits.editing = Some(Editing {
                    typed,
                    spot,
                    refused: None,
                    given: false,
                    focused: Arc::new(AtomicBool::new(true)),
                });
            }
            Act::Typed(typed) => {
                if let Some(editing) = &mut self.edits.editing {
                    editing.typed = typed;
                    editing.refused = None;
                }
            }
            Act::PickField(name) => {
                if let Some(editing) = &mut self.edits.editing {
                    editing.typed = format!("{name}=");
                    editing.refused = None;
                    editing.given = false;
                    editing.focused.store(true, Ordering::Relaxed);
                }
            }
            Act::Commit => self.commit(),
            Act::Abandon => self.edits.editing = None,
            Act::RemoveField(name) => {
                if let Some(statement) = self.chosen {
                    let change = Change::RemoveField { statement, name };
                    self.ask(self.held().map(str::to_string), change);
                }
            }
            Act::RemoveRow(index) => {
                if let Some(statement) = self.chosen {
                    let change = Change::RemoveRow { statement, index };
                    self.ask(self.held().map(str::to_string), change);
                }
            }
            Act::Remove => {
                if let Some(statement) = self.chosen {
                    let change = Change::Remove { statement };
                    self.ask(self.held().map(str::to_string), change);
                }
            }
            Act::Duplicate => {
                if let Some(statement) = self.chosen {
                    let change = Change::Duplicate { statement };
                    self.ask(self.held().map(str::to_string), change);
                }
            }
            Act::Move { down } => {
                let chosen = self.chosen_nth().filter(|(line, _)| outline::moves(*line));
                let Some((line, nth)) = chosen else {
                    return;
                };
                let alike = self.entries().iter().filter(|e| e.placed.line == line);
                let to = if down {
                    Some(nth + 1).filter(|to| *to < alike.count())
                } else {
                    nth.checked_sub(1)
                };
                if let Some(to) = to {
                    self.ask(self.ahead(), Change::Move { line, nth, to });
                }
            }
            Act::Undo => match self.edits.undo.last().cloned() {
                Some(step) => self.ask(self.ahead(), Change::Undo(step)),
                None => {
                    self.edits.notice = Some("nothing to undo".to_string());
                    self.show_toast("nothing to undo");
                }
            },
            Act::Redo => match self.edits.redo.last().cloned() {
                Some(step) => self.ask(self.ahead(), Change::Redo(step)),
                None => {
                    self.edits.notice = Some("nothing to redo".to_string());
                    self.show_toast("nothing to redo");
                }
            },
            Act::Done(done) => self.done(&done),
        }
    }

    /// Takes in a job that was tried. One that was not asked for by this
    /// window as it is now, such as one tried on a project it no longer
    /// shows, is nothing to it.
    fn done(&mut self, done: &Done) {
        if !std::mem::take(&mut self.edits.busy) {
            return;
        }
        let Job { base, change } = &done.job;
        let text = match &done.wrote {
            Ok(text) => text,
            Err(refused) => {
                // Why is said where the change was asked for: where it
                // was typed, on the value it would take out, or else at
                // the outline's foot.
                self.edits.refused = true;
                let saying = matches!(change, Change::Insert { .. });
                if let Some(adding) = self.adding.as_mut().filter(|_| saying) {
                    adding.refuse(refused);
                    return;
                }
                let why = refused.to_string();
                let typed_at = change.typed_at();
                let typing = self.edits.editing.as_mut();
                match typing.filter(|editing| Some(&editing.spot) == typed_at.as_ref()) {
                    Some(editing) => editing.refused = Some(why),
                    None => match change.taken_at() {
                        Some(spot) => self.edits.kept = Some((spot, why)),
                        None => self.edits.said = Some(why),
                    },
                }
                return;
            }
        };
        self.edits.said = None;
        self.edits.notice = None;
        if change.typed_at().is_some() {
            self.edits.editing = None;
        }
        if matches!(change, Change::Insert { .. }) {
            self.adding = None;
        }
        if text == base {
            return;
        }
        let chosen = self.chosen_nth();
        let back = |chosen: Option<(Line, usize)>| Step {
            text: base.clone(),
            chosen,
        };
        let follow =
            |chosen: Option<(Line, usize)>| chosen.map(|(line, nth)| Follow::Nth(line, nth));
        let edits = &mut self.edits;
        match change {
            Change::Move { line, nth, to } => {
                edits.undo.push(back(Some((*line, *nth))));
                edits.redo.clear();
                edits.follow = Some(Follow::Nth(*line, *to));
            }
            Change::Undo(step) => {
                edits.undo.pop();
                edits.redo.push(back(step.chosen.and(chosen)));
                edits.follow = follow(step.chosen);
            }
            Change::Redo(step) => {
                edits.redo.pop();
                edits.undo.push(back(step.chosen.and(chosen)));
                edits.follow = follow(step.chosen);
            }
            other => {
                edits.undo.push(back(None));
                edits.redo.clear();
                // A statement put in is chosen, and where one is taken
                // out the one that stands in its place.
                edits.follow = match other {
                    Change::Insert { after, .. } => Some(Follow::Statement(
                        after.map_or(usize::MAX, |after| after + 1),
                    )),
                    Change::Duplicate { statement } => Some(Follow::Statement(statement + 1)),
                    Change::Remove { statement } => Some(Follow::Statement(*statement)),
                    _ => None,
                };
            }
        }
        edits.written.push(text.clone());
    }

    /// Takes in a text the file was found to hold, with its statements: a
    /// text the window wrote is one it may go back from, and any other
    /// makes the file no longer the window's own. The chosen statement is
    /// found again, or the run that was waited for is chosen.
    pub(crate) fn read_again(&mut self, text: &str, outline: &[Entry]) {
        // The text already shown, read again, is no change from outside:
        // the machine's file changed, or the file was away and is back.
        if self.held() != Some(text) {
            match self.edits.written.iter().position(|wrote| wrote == text) {
                Some(at) => drop(self.edits.written.drain(..=at)),
                None => self.edits.outside(),
            }
        }
        let followed = self.edits.follow.take().and_then(|follow| match follow {
            Follow::Nth(line, nth) => outline::nth(outline, line, nth),
            Follow::Statement(at) => outline.len().checked_sub(1).map(|last| at.min(last)),
        });
        self.chosen = followed.or_else(|| {
            self.chosen
                .and_then(|chosen| outline::again(self.entries(), chosen, outline))
        });
        if self.chosen.is_none() {
            self.edits.editing = None;
        }
        if let Some(stage) = followed.and_then(|at| outline[at].stage) {
            self.stage = stage;
        }
    }

    /// Takes in a text that reads and could not be planned: its statements
    /// are the ones shown, so that what stops it being planned can be
    /// changed.
    pub(crate) fn unplanned(&mut self, unplanned: Arc<Unplanned>) {
        self.read_again(unplanned.text.text(), &unplanned.outline);
        self.unplanned = Some(unplanned);
        self.unrevealed = Kind::LIT.to_vec();
    }

    /// Takes in that the file holds a text that does not read: the
    /// statements shown are the last planned project's again.
    pub(crate) fn unread(&mut self) {
        self.edits.outside();
        self.edits.follow = None;
        if let Some(unplanned) = self.unplanned.take() {
            let planned = self.part().map_or(&[][..], |part| &part.outline);
            self.chosen = self
                .chosen
                .and_then(|chosen| outline::again(&unplanned.outline, chosen, planned));
            self.edits.editing = None;
            self.unrevealed = Kind::LIT.to_vec();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
