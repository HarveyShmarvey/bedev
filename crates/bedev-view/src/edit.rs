//! Changing the project from the window. A change is asked of the
//! project's text off the thread that draws, written to the project's file,
//! and shown when the file is read again. What the window keeps is its own:
//! the value half typed, and the texts it wrote over, to go back to.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use bedev_project::{EditError, Line, Project};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Id, Operation};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::Rectangle;

use crate::outline::{self, Entry};
use crate::watch::Unplanned;
use crate::{play, Message, Window};

/// Which value of the chosen statement.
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
}

impl Spot {
    /// The spot as the project's text is asked for it.
    fn of(&self) -> bedev_project::Spot<'_> {
        match self {
            Spot::Kind => bedev_project::Spot::Kind,
            Spot::Value => bedev_project::Spot::Value,
            Spot::Field(name) => bedev_project::Spot::Field(name),
            Spot::Row(at) => bedev_project::Spot::Row(*at),
        }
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
        };
        value.map(|v| v.text.as_str())
    }
}

/// A text the window wrote over, and the run to choose once it is back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub text: String,
    pub run: Option<usize>,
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
    /// The run at one place among the runs moved to stand at another.
    Move { run: usize, to: usize },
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
    /// The text has no run at a place the change names.
    NoRun,
    /// The file no longer holds the text the change was made to.
    Changed,
    /// The file could not be read or written.
    File(std::io::Error),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Edit(e) => write!(f, "{e}"),
            Refused::NoRun => write!(f, "the project has no such run"),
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

impl Job {
    /// The text the job's change makes of its base.
    pub fn text(&self) -> Result<String, Refused> {
        let base = self.base.as_str();
        match &self.change {
            Change::Set {
                statement,
                spot,
                value,
            } => bedev_project::set(base, *statement, spot.of(), value).map_err(Refused::Edit),
            Change::Move { run, to } => {
                let project = Project::read(base).map_err(|e| Refused::Edit(EditError::Read(e)))?;
                let at = |run| project.statement(Line::Run, run).ok_or(Refused::NoRun);
                let (moved, other) = (at(*run)?, at(*to)?);
                // A run moved down stands just under the run it passes.
                let before = if to > run {
                    Some(other + 1).filter(|next| *next < project.statements.len())
                } else {
                    Some(other)
                };
                bedev_project::move_before(base, moved, before).map_err(Refused::Edit)
            }
            Change::Undo(step) | Change::Redo(step) => Ok(step.text.clone()),
        }
    }
}

/// A value being typed over one spot of the chosen statement.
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
    /// The run to choose when the file is next read.
    follow: Option<usize>,
    /// A job that has yet to be handed over.
    asked: Option<Job>,
    /// True from when a job is asked until it is done.
    busy: bool,
    /// Why the last change that was no value's was not made.
    pub said: Option<String>,
}

impl Edits {
    /// What choosing a statement does: the value half typed is dropped, no
    /// run is waited for, and what was last said is said no longer.
    pub fn chose(&mut self) {
        self.editing = None;
        self.follow = None;
        self.said = None;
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
    /// Write what is typed.
    Commit,
    /// Drop what is typed.
    Abandon,
    /// Move the chosen run one place among the runs.
    Move {
        down: bool,
    },
    Undo,
    Redo,
    /// A job was tried.
    Done(Arc<Done>),
}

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
    fn held(&self) -> Option<&str> {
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
    /// Typing is abandoned once the value has lost the keyboard.
    pub(crate) fn keep_typing(&mut self) -> Option<Box<dyn Operation>> {
        let editing = self.edits.editing.as_mut()?;
        if editing.given && !editing.focused.load(Ordering::Relaxed) {
            self.edits.editing = None;
            return None;
        }
        let give = !std::mem::replace(&mut editing.given, true);
        Some(Box::new(focus(give, editing.focused.clone())))
    }

    /// What a key pressed says to the window. `captured` is true when a
    /// widget took the key for itself.
    pub(crate) fn key(&self, key: &Key, modifiers: Modifiers, captured: bool) -> Option<Message> {
        let act = |act| Some(Message::Edit(act));
        if self.edits.editing.is_some() {
            return match key {
                Key::Named(Named::Escape) => act(Act::Abandon),
                _ => None,
            };
        }
        if captured || self.part().is_none() {
            return None;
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
                Some(Message::Choose(self.chosen?.checked_sub(1)?))
            }
            Key::Named(Named::ArrowDown) if alone => {
                Some(Message::Choose(self.chosen.map_or(0, |chosen| chosen + 1)))
            }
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
    fn ask(&mut self, base: Option<String>, change: Change) {
        if self.edits.busy {
            return;
        }
        if let Some(base) = base {
            self.edits.asked = Some(Job { base, change });
            self.edits.busy = true;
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

    /// The place among the runs of the chosen run, as the file has it.
    fn chosen_run(&self) -> Option<usize> {
        let placed = &self.entry()?.placed;
        (placed.line == Line::Run).then_some(self.edits.follow.unwrap_or(placed.index))
    }

    pub(crate) fn edit(&mut self, act: Act) {
        match act {
            Act::Open(spot) => {
                let Some(typed) = self.entry().and_then(|entry| spot.written(entry)) else {
                    return;
                };
                self.edits.editing = Some(Editing {
                    typed: typed.to_string(),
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
            Act::Commit => {
                let (Some(editing), Some(statement)) = (&self.edits.editing, self.chosen) else {
                    return;
                };
                let same = self.entry().and_then(|entry| editing.spot.written(entry))
                    == Some(editing.typed.as_str());
                if same {
                    self.edits.editing = None;
                    return;
                }
                let change = Change::Set {
                    statement,
                    spot: editing.spot.clone(),
                    value: editing.typed.clone(),
                };
                self.ask(self.held().map(str::to_string), change);
            }
            Act::Abandon => self.edits.editing = None,
            Act::Move { down } => {
                let Some(run) = self.chosen_run() else {
                    return;
                };
                let runs = self.entries().iter().filter(|e| e.placed.line == Line::Run);
                let to = if down {
                    Some(run + 1).filter(|to| *to < runs.count())
                } else {
                    run.checked_sub(1)
                };
                if let Some(to) = to {
                    self.ask(self.ahead(), Change::Move { run, to });
                }
            }
            Act::Undo => match self.edits.undo.last().cloned() {
                Some(step) => self.ask(self.ahead(), Change::Undo(step)),
                None => self.edits.said = Some("nothing to undo".to_string()),
            },
            Act::Redo => match self.edits.redo.last().cloned() {
                Some(step) => self.ask(self.ahead(), Change::Redo(step)),
                None => self.edits.said = Some("nothing to redo".to_string()),
            },
            Act::Done(done) => self.done(&done),
        }
    }

    /// Takes in a job that was tried.
    fn done(&mut self, done: &Done) {
        self.edits.busy = false;
        let Job { base, change } = &done.job;
        let text = match &done.wrote {
            Ok(text) => text,
            Err(refused) => {
                let why = Some(refused.to_string());
                match (change, &mut self.edits.editing) {
                    (Change::Set { spot, .. }, Some(editing)) if editing.spot == *spot => {
                        editing.refused = why;
                    }
                    _ => self.edits.said = why,
                }
                return;
            }
        };
        self.edits.said = None;
        if matches!(change, Change::Set { .. }) {
            self.edits.editing = None;
        }
        if text == base {
            return;
        }
        let chosen = self.chosen_run();
        let back = |run: Option<usize>| Step {
            text: base.clone(),
            run,
        };
        let edits = &mut self.edits;
        match change {
            Change::Set { .. } => {
                edits.undo.push(back(None));
                edits.redo.clear();
            }
            Change::Move { run, to } => {
                edits.undo.push(back(Some(*run)));
                edits.redo.clear();
                edits.follow = Some(*to);
            }
            Change::Undo(step) => {
                edits.undo.pop();
                edits.redo.push(back(step.run.and(chosen)));
                edits.follow = step.run;
            }
            Change::Redo(step) => {
                edits.redo.pop();
                edits.undo.push(back(step.run.and(chosen)));
                edits.follow = step.run;
            }
        }
        edits.written.push(text.clone());
    }

    /// Takes in a text the file was found to hold, with its statements: a
    /// text the window wrote is one it may go back from, and any other
    /// makes the file no longer the window's own. The chosen statement is
    /// found again, or the run that was waited for is chosen.
    pub(crate) fn read_again(&mut self, text: &str, outline: &[Entry]) {
        match self.edits.written.iter().position(|wrote| wrote == text) {
            Some(at) => drop(self.edits.written.drain(..=at)),
            None => self.edits.outside(),
        }
        let followed = self
            .edits
            .follow
            .take()
            .and_then(|run| outline::run(outline, run));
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
        self.unrevealed = true;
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
            self.unrevealed = true;
        }
    }
}

#[cfg(test)]
mod tests;
