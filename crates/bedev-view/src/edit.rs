//! Changing the project from the window: a value written anew, a field, a
//! row or a statement put in or taken out, a run moved. A change is asked
//! of the project's text off the thread that draws, asked whether planning
//! would refuse what it makes, written to the project's file if not, and
//! shown when the file is read again. What the window
//! keeps is its own: what is half typed, and the texts it wrote over, to
//! go back to.
//!
//! A value typed over is offered what the add form offers for it
//! (`adding.rs`) where that is the project's names, a field's words or the
//! machine's offsets, and a machine's file the library's machines and
//! those beside the project. One pressed is written at once, but in a
//! field that names several or is typed with others, where it is taken
//! into what is typed.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use bedev_project::{
    EditError, Holds, Library, Line, Names, Placed, PlanError, Project, Takes, TAKES,
};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Id, Operation};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::Rectangle;

use crate::adding::{self, Offer};
use crate::file::Want;
use crate::import;
use crate::outline::{self, Entry};
use crate::panes::Kind;
use crate::watch::Unplanned;
use crate::words;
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
    /// Fields of the chosen statement written together in one change, each
    /// put in, written anew or, left empty, taken out: those that go
    /// together, or one and those what it now says needs or has no place
    /// for.
    Fields(Vec<&'static str>),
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
            Spot::NewField | Spot::NewRow(_) | Spot::Fields(_) => None,
        }
    }

    /// True when what is typed at the spot is new, and stands over
    /// nothing.
    pub fn puts_in(&self) -> bool {
        matches!(self, Spot::NewField | Spot::NewRow(_))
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
            Spot::NewField | Spot::NewRow(_) | Spot::Fields(_) => None,
        };
        value.map(|v| v.text.as_str())
    }
}

/// What a statement is written with, by its kind of line and its kind word.
pub fn takes(placed: &Placed) -> Option<&'static Takes> {
    let kind = placed.kind.as_ref().map(|kind| kind.text.as_str());
    TAKES
        .iter()
        .find(|takes| takes.line == placed.line && takes.kind == kind)
}

/// What a statement says in a field, as it is written, if it has it.
fn has<'a>(placed: &'a Placed, name: &str) -> Option<&'a str> {
    let field = placed.fields.iter().find(|field| field.name == name);
    field.map(|field| field.value.text.as_str())
}

/// The fields of a statement that go together with this one, this one
/// among them, as the project's reader says. Empty for one that goes alone.
fn together(placed: &Placed, name: &str) -> &'static [&'static str] {
    takes(placed).map_or(&[], |takes| takes.together(name))
}

/// The fields to write together when a statement's field is to say
/// `value`: that one, then those it would need and does not have, then
/// those it has and would have no place for, as the project's reader says.
/// Just that one when it needs nothing more and leaves no place for
/// nothing it has.
fn turned(
    project: &Project,
    placed: &Placed,
    name: &'static str,
    value: &str,
) -> Vec<&'static str> {
    let Some(takes) = takes(placed) else {
        return vec![name];
    };
    let mut given: Vec<(&str, &str)> = placed
        .fields
        .iter()
        .map(|field| (field.name.as_str(), field.value.text.as_str()))
        .filter(|(field, _)| *field != name)
        .collect();
    given.push((name, value));
    let needs = takes.needs_given(project, &given);
    let refuses = takes.refuses_given(project, &given);
    let mut fields = vec![name];
    let may = takes.may.iter().copied().filter(|field| *field != name);
    let lacks = |field: &&'static str| has(placed, field).is_none() && needs.contains(field);
    fields.extend(may.clone().filter(lacks));
    let goes = |field: &&'static str| has(placed, field).is_some() && refuses.contains(field);
    fields.extend(may.filter(goes));
    fields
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
    /// Several fields of the statement at this place written in one
    /// change: each put in or written anew with its value, or taken out
    /// where it has none.
    SetFields {
        statement: usize,
        fields: Vec<(&'static str, Option<String>)>,
    },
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
    /// Whole statements put in one under another, the first under the
    /// one at this place, or at the text's end, in one change.
    InsertAll {
        after: Option<usize>,
        new: Vec<String>,
    },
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
    /// Runs proposed, and the tools they use, put in as one change.
    Propose(crate::proposing::Applied),
    /// The text the window wrote over with a change whose run planning
    /// alone found it could not plan, put back: the change is refused,
    /// and neither undone nor to be redone.
    PutBack(Step),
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
    /// The text the change makes reads, and a run of it would not be
    /// planned, or is in a setup that does not reach what it is pointed
    /// at, as the text before was not. Holds the core's refusal, and the
    /// same said of the run by what the outline calls it.
    Unsound { fault: PlanError, said: String },
    /// The file no longer holds the text the change was made to.
    Changed,
    /// The file could not be read or written.
    File(std::io::Error),
    /// What was making the change panicked, and nothing is known to be
    /// written.
    Panicked(crate::caught::Panicked),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Edit(e) => write!(f, "{e}"),
            Refused::NoStatement => write!(f, "the project has no such statement"),
            Refused::Unsound { said, .. } => write!(f, "{said}"),
            Refused::Changed => write!(f, "the file has changed since it was read"),
            Refused::File(e) => write!(f, "the file was not written: {e}"),
            Refused::Panicked(e) => write!(f, "{e}"),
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
    /// True for a change whose text is asked, before it is written,
    /// whether planning would refuse it: every one but those that put
    /// back a text the file has held.
    pub fn asked(&self) -> bool {
        !matches!(self, Change::Undo(_) | Change::Redo(_) | Change::PutBack(_))
    }

    /// Where what the change puts in was typed, when it was typed.
    fn typed_at(&self) -> Option<Spot> {
        match self {
            Change::Set { spot, .. } => Some(spot.clone()),
            Change::InsertField { .. } => Some(Spot::NewField),
            Change::InsertRow { index, .. } => Some(Spot::NewRow(*index)),
            Change::SetFields { fields, .. } => {
                Some(Spot::Fields(fields.iter().map(|(name, _)| *name).collect()))
            }
            _ => None,
        }
    }

    /// The value of the chosen statement the change takes out, when it
    /// takes one out.
    fn taken_at(&self) -> Option<Spot> {
        match self {
            Change::RemoveField { name, .. } => Some(Spot::Field(name.clone())),
            Change::RemoveRow { index, .. } => Some(Spot::Row(*index)),
            Change::SetFields { fields, .. } => {
                let first = fields.first().filter(|(_, value)| value.is_none());
                first.map(|(name, _)| Spot::Field(name.to_string()))
            }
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
            Change::SetFields { statement, fields } => {
                let fields: Vec<(&str, Option<&str>)> = fields
                    .iter()
                    .map(|(name, value)| (*name, value.as_deref()))
                    .collect();
                bedev_project::set_fields(base, *statement, &fields)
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
            Change::InsertAll { after, new } => {
                let first = match after {
                    Some(after) => *after,
                    None => read()?.statements.len().saturating_sub(1),
                };
                // Each stands under the one put in before it.
                let mut text = base.to_string();
                for (at, new) in (first..).zip(new) {
                    text = bedev_project::insert_after(&text, at, new).map_err(Refused::Edit)?;
                }
                Ok(text)
            }
            // A setup goes with the fixtures that name it, and any other
            // statement alone.
            Change::Remove { statement } => bedev_project::remove_setup(base, *statement),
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
            Change::Undo(step) | Change::Redo(step) | Change::PutBack(step) => {
                Ok(step.text.clone())
            }
            Change::Propose(applied) => applied.text(base),
        };
        changed.map_err(Refused::Edit)
    }
}

/// What is offered at one value typed over.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    pub offers: Vec<Offer>,
    /// True when the value may name several things.
    pub several: bool,
    /// True when what is offered is what other statements have there.
    pub used: bool,
    /// What the value names, when it names something.
    pub names: Option<Names>,
    /// True for a machine's file, which may be picked from elsewhere.
    pub chooses: bool,
    /// For setups offered to a run, whether there were setups and none
    /// reaches what it is pointed at, as [`adding::reached_offers`] says.
    pub reach: Option<bool>,
    /// For tools offered to a run, why it may take none of them, as
    /// [`adding::fitting_offers`] says.
    pub fit: Option<Option<String>>,
}

impl Offered {
    /// What is offered, as the add form shows it, with `typed` typed.
    pub fn offering<'o>(&'o self, typed: &'o str) -> adding::Offering<'o, 'o> {
        adding::Offering {
            offers: &self.offers,
            typed,
            several: self.several,
            used: self.used,
            names: self.names,
            chooses: self.chooses.then_some(Message::Edit(Act::Choose)),
            reach: self.reach,
            fit: self.fit.clone(),
        }
    }
}

/// What is being typed at one spot: over a value of the chosen statement,
/// or something new.
#[derive(Debug, Clone)]
pub struct Editing {
    pub spot: Spot,
    pub typed: String,
    /// What is typed at each of [`Spot::Fields`], in their order. Empty at
    /// any other spot.
    pub values: Vec<String>,
    /// Why what was typed was not written, if it was tried and refused.
    pub refused: Option<String>,
    /// Which of [`Spot::Fields`] the refusal is about, when it names one.
    pub refused_at: Option<&'static str>,
    /// What is offered at each value typed: at the one spot, or at each of
    /// [`Spot::Fields`] in their order. Nothing where nothing is offered.
    pub offered: Vec<Option<Offered>>,
    /// True once the keyboard has been given to the value.
    given: bool,
    /// Which of [`Spot::Fields`] is to have the keyboard, or has it.
    at: Arc<AtomicUsize>,
    /// Whether the value had the keyboard when the widgets were last asked.
    focused: Arc<AtomicBool>,
}

impl Editing {
    /// Typing over a value, or something new, from what is written there.
    fn at(spot: Spot, typed: String) -> Self {
        Self {
            spot,
            typed,
            values: Vec::new(),
            refused: None,
            refused_at: None,
            offered: Vec::new(),
            given: false,
            at: Arc::new(AtomicUsize::new(0)),
            focused: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Typing fields together, each from what is written there now, with
    /// the keyboard given to the one at `at`.
    fn fields(names: Vec<&'static str>, values: Vec<String>, at: usize) -> Self {
        let editing = Self::at(Spot::Fields(names), String::new());
        editing.at.store(at, Ordering::Relaxed);
        Self { values, ..editing }
    }

    /// The fields typed together, when they are.
    pub fn names(&self) -> &[&'static str] {
        match &self.spot {
            Spot::Fields(names) => names,
            _ => &[],
        }
    }

    /// Which value typed has the keyboard, or last had it: the place of
    /// one of [`Spot::Fields`], and 0 at any other spot.
    pub fn typing_at(&self) -> usize {
        match &self.spot {
            Spot::Fields(_) => self.at.load(Ordering::Relaxed),
            _ => 0,
        }
    }

    /// What is offered at the value that has the keyboard, or last had it.
    fn offered_here(&self) -> Option<&Offered> {
        self.offered.get(self.typing_at())?.as_ref()
    }

    /// What is typed at the value that has the keyboard, or last had it.
    fn typed_here(&self) -> Option<&str> {
        match &self.spot {
            Spot::Fields(_) => self.values.get(self.typing_at()).map(String::as_str),
            _ => Some(&self.typed),
        }
    }

    /// Puts `now` where the value that has the keyboard is typed.
    fn type_here(&mut self, now: String) {
        let at = self.typing_at();
        let typed = match &self.spot {
            Spot::Fields(_) => self.values.get_mut(at),
            _ => Some(&mut self.typed),
        };
        if let Some(typed) = typed {
            *typed = now;
        }
        self.refused = None;
        self.refused_at = None;
    }

    /// The names each thing typed at the spot goes by among the widgets.
    fn ids(&self) -> Vec<Id> {
        match &self.spot {
            Spot::Fields(names) => names.iter().map(|name| field_input(name)).collect(),
            _ => vec![input()],
        }
    }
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
    /// The change to a run the window last wrote, until the text it made
    /// is planned or is found not to be.
    tried: Option<Tried>,
    /// True from when a change whose run could not be planned is refused
    /// until the text it was made to is back, or could not be put back:
    /// meanwhile the fault is said where the change was typed, and not as
    /// the file's.
    pub putting_back: bool,
}

/// A change the window wrote whose run has yet to be planned. What is
/// refused before the stock is looked at was refused before it was
/// written, so what is found here is what only planning finds.
#[derive(Debug)]
struct Tried {
    /// The text the change made, which the file was written with.
    text: String,
    /// The text it was made to.
    base: String,
    /// What was typed over a value, to be typed over again if the run
    /// cannot be planned.
    editing: Option<Editing>,
    /// The statement that was filled in, likewise.
    adding: Option<adding::Adding>,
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
        self.tried = None;
    }

    /// The file's text was planned, or is being: no change waits to be,
    /// and a fault from now on is the file's.
    pub fn planned(&mut self) {
        self.tried = None;
        self.putting_back = false;
    }
}

/// What the window is asked to do to the project.
#[derive(Debug, Clone)]
pub enum Act {
    /// Begin typing over a value of the chosen statement.
    Open(Spot),
    /// What is typed is now this.
    Typed(String),
    /// Fill `name=` into the new-field input and keep focus on it, or
    /// for a field that goes together with others, type them together.
    PickField(&'static str),
    /// What is typed at the one of [`Spot::Fields`] at this place is now
    /// this.
    TypedAt(usize, String),
    /// Give the keyboard to the next of [`Spot::Fields`], or the one
    /// before.
    Go {
        on: bool,
    },
    /// What is offered here was pressed.
    Take(String),
    /// Fill in the next thing that is offered, or the one before.
    Offer {
        on: bool,
    },
    /// Have the person pick a machine's file, to be copied beside the
    /// project.
    Choose,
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
}

/// The name the value being typed goes by among the widgets.
pub fn input() -> Id {
    Id::new("value")
}

/// The name what is typed at one of [`Spot::Fields`] goes by among the
/// widgets.
pub fn field_input(name: &str) -> Id {
    Id::from(format!("value {name}"))
}

/// Gives the keyboard, when `give`, to the one of `ids` at `at`, and says
/// in `focused` whether any of them has it and in `at` which.
fn focus(
    ids: Vec<Id>,
    give: bool,
    at: Arc<AtomicUsize>,
    focused: Arc<AtomicBool>,
) -> impl Operation {
    struct Focus {
        ids: Vec<Id>,
        give: Option<usize>,
        at: Arc<AtomicUsize>,
        focused: Arc<AtomicBool>,
        /// True once one of `ids` that has the keyboard has been met.
        met: bool,
    }

    impl Operation for Focus {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn focusable(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
            let nth = id.and_then(|id| self.ids.iter().position(|ours| ours == id));
            match (nth, self.give) {
                (Some(nth), Some(give)) if nth == give => state.focus(),
                (_, Some(_)) => state.unfocus(),
                _ => {}
            }
            // What is not among the widgets says nothing.
            let Some(nth) = nth else {
                return;
            };
            if state.is_focused() {
                self.met = true;
                self.at.store(nth, Ordering::Relaxed);
            }
            if state.is_focused() || !self.met {
                self.focused.store(state.is_focused(), Ordering::Relaxed);
            }
        }
    }

    let give = give.then(|| at.load(Ordering::Relaxed));
    Focus {
        ids,
        give,
        at,
        focused,
        met: false,
    }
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
        match (&self.project.unplanned, self.part()) {
            (Some(unplanned), _) => &unplanned.outline,
            (None, Some(part)) => &part.outline,
            (None, None) => &[],
        }
    }

    /// What the project's reader made of the text the file held when it
    /// last read.
    pub(crate) fn project(&self) -> Option<&Project> {
        match &self.project.unplanned {
            Some(unplanned) => Some(&*unplanned.project),
            None => self.part().map(|part| &*part.project),
        }
    }

    /// The project's text as the file held it when it last read.
    pub(crate) fn held(&self) -> Option<&str> {
        match &self.project.unplanned {
            Some(unplanned) => Some(unplanned.text.text()),
            None => self.part().map(|part| part.text.text()),
        }
    }

    /// Takes the job that has yet to be handed to whatever writes the file.
    pub(crate) fn take_job(&mut self) -> Option<Job> {
        self.project.edits.asked.take()
    }

    /// The operation that keeps the keyboard on the value being typed.
    /// Typing is abandoned once the value has lost the keyboard, except for
    /// [`Spot::NewField`] and a value that is offered something, which
    /// stay open so what is offered stays to be pressed.
    pub(crate) fn keep_typing(&mut self) -> Option<Box<dyn Operation>> {
        let editing = self.project.edits.editing.as_mut()?;
        let offered = editing.offered.iter().any(Option::is_some);
        if editing.spot != Spot::NewField
            && !offered
            && editing.given
            && !editing.focused.load(Ordering::Relaxed)
        {
            self.project.edits.editing = None;
            return None;
        }
        let give = !std::mem::replace(&mut editing.given, true);
        let (at, focused) = (editing.at.clone(), editing.focused.clone());
        Some(Box::new(focus(editing.ids(), give, at, focused)))
    }

    /// What a key pressed says to the window. `captured` is true when a
    /// widget took the key for itself, or one that is typed in has the
    /// keyboard: no key is the window's while something is typed.
    pub(crate) fn key(&self, key: &Key, modifiers: Modifiers, captured: bool) -> Option<Message> {
        let act = |act| Some(Message::Edit(act));
        if let Some(editing) = &self.project.edits.editing {
            let offered = editing.offered_here().is_some();
            return match key {
                Key::Named(Named::Escape) => act(Act::Abandon),
                // Up and Down go through what is offered.
                Key::Named(Named::ArrowDown) if offered => act(Act::Offer { on: true }),
                Key::Named(Named::ArrowUp) if offered => act(Act::Offer { on: false }),
                // Tab goes through fields typed together.
                Key::Named(Named::Tab) if !editing.names().is_empty() => act(Act::Go {
                    on: !modifiers.shift(),
                }),
                _ => None,
            };
        }
        if let Some(adding) = self.mode.adding() {
            if let Some(act) = adding.key(key, modifiers) {
                return Some(Message::Add(act));
            }
            if adding.typing() {
                return None;
            }
        }
        if matches!(key, Key::Named(Named::Escape)) && self.looking.shortcuts_open {
            return Some(Message::Shortcuts(false));
        }
        if matches!(key, Key::Named(Named::Escape)) && self.looking.menu.is_some() {
            return Some(Message::Menu(crate::menu::Act::Close));
        }
        if matches!(key, Key::Named(Named::Escape)) && self.mode.importing().is_some() {
            return Some(Message::Import(import::Act::Abandon));
        }
        if matches!(key, Key::Named(Named::Escape)) && self.mode.retarget().is_some() {
            return Some(Message::Retarget(None));
        }
        if matches!(key, Key::Named(Named::Escape)) && self.mode.facing() {
            return Some(Message::Facing(false));
        }
        if matches!(key, Key::Named(Named::Escape)) && self.project.save_guard.is_some() {
            return Some(Message::CancelSaveProgram);
        }
        if matches!(key, Key::Named(Named::Escape)) && self.looking.views_open {
            return Some(Message::View(crate::views::Act::Panel(false)));
        }
        if matches!(key, Key::Named(Named::Escape)) && !self.looking.outline_filter.is_empty() {
            return Some(Message::OutlineFilter(String::new()));
        }
        if matches!(key, Key::Named(Named::F1)) && modifiers.is_empty() {
            return Some(Message::Shortcuts(!self.looking.shortcuts_open));
        }
        if captured {
            return None;
        }
        if matches!(key.as_ref(), Key::Character("?")) && !modifiers.command() && !modifiers.alt() {
            return Some(Message::Shortcuts(!self.looking.shortcuts_open));
        }
        if modifiers.command() && !modifiers.shift() && !modifiers.alt() {
            if let Key::Character(c) = key.as_ref() {
                if c.eq_ignore_ascii_case("o") && self.project.filing.is_none() {
                    return Some(Message::File(Want::Open));
                }
                if c.eq_ignore_ascii_case("n") && self.project.filing.is_none() {
                    return Some(Message::File(Want::New));
                }
                if c.eq_ignore_ascii_case("f") && self.part().is_some() {
                    return Some(Message::FocusOutlineFilter);
                }
            }
        }
        self.part()?;
        // A statement being put in is dropped whether or not it has the
        // keyboard, and is given it back.
        if self.mode.adding().is_some() {
            match key {
                Key::Named(Named::Escape) => return Some(Message::Add(adding::Act::Abandon)),
                Key::Named(Named::Tab) => return Some(Message::Add(adding::Act::Back)),
                _ => {}
            }
        }
        if matches!(key, Key::Named(Named::Escape)) && self.mode.proposing().is_some() {
            return Some(Message::Propose(crate::proposing::Act::Cancel));
        }
        let held = self.looking.chosen.is_some() || self.looking.marked.is_some();
        if matches!(key, Key::Named(Named::Escape)) && held {
            return Some(Message::ClearChoice);
        }
        let alone = modifiers.is_empty();
        // The keys that play a run are the 3D view's: they are heard when
        // it is the pane that was last pressed.
        if alone && self.looking.head.is_some() && self.view_pressed() {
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
            Key::Named(Named::Delete) if alone && self.looking.chosen.is_some() => act(Act::Remove),
            Key::Named(Named::ArrowUp) if alone => {
                let order = outline::visible_filtered(
                    self.entries(),
                    self.looking.collapsed,
                    &self.looking.outline_filter,
                );
                let pos = order
                    .iter()
                    .position(|&at| Some(at) == self.looking.chosen)?;
                order.get(pos.checked_sub(1)?).copied().map(Message::Choose)
            }
            Key::Named(Named::ArrowDown) if alone => {
                let order = outline::visible_filtered(
                    self.entries(),
                    self.looking.collapsed,
                    &self.looking.outline_filter,
                );
                match self
                    .looking
                    .chosen
                    .and_then(|c| order.iter().position(|&at| at == c))
                {
                    Some(pos) => order.get(pos + 1).copied().map(Message::Choose),
                    None => order.first().copied().map(Message::Choose),
                }
            }
            Key::Character("+") if !modifiers.command() => Some(Message::Add(adding::Act::Open)),
            // The key that fits the view is the 3D view's, as the keys
            // that play a run are.
            Key::Character(c) if alone && c.eq_ignore_ascii_case("f") && self.view_pressed() => {
                self.part().map(|_| Message::View(crate::views::Act::Fit))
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
            Key::Character(c)
                if modifiers.command()
                    && !modifiers.shift()
                    && c.eq_ignore_ascii_case("d")
                    && self.entry().is_some_and(|e| e.placed.line == Line::Run) =>
            {
                act(Act::Duplicate)
            }
            Key::Character(c)
                if modifiers.command()
                    && !modifiers.shift()
                    && c.eq_ignore_ascii_case("s")
                    && self.part().is_some_and(|p| {
                        p.program.is_ok() && self.stale(Kind::Program).is_none()
                    })
                    && self.project.filing.is_none() =>
            {
                Some(Message::SaveProgram)
            }
            _ => None,
        }
    }

    /// The work offsets of the machine the project names, as its file was
    /// read where the project was planned: none where it was not read.
    pub(crate) fn offsets(&self) -> &[String] {
        let machine = self.part().and_then(|part| part.machine.as_deref());
        machine.map_or(&[], |machine| &machine.words.offsets[..])
    }

    /// True when `spot` of the chosen statement is a machine's file.
    fn names_machine(&self, spot: &Spot) -> bool {
        *spot == Spot::Value && self.entry().is_some_and(|e| e.placed.line == Line::Machine)
    }

    /// What is offered at each value typed at `spot` of the chosen
    /// statement, as [`Editing::offered`] says, with the machines' files
    /// `files` beside the project once they are listed.
    fn offered_at(&self, spot: &Spot, files: Option<&[String]>) -> Vec<Option<Offered>> {
        match spot {
            Spot::Field(name) => vec![self.field_offered(name)],
            Spot::Fields(names) => names.iter().map(|name| self.field_offered(name)).collect(),
            spot if self.names_machine(spot) => vec![Some(self.machines_offered(files))],
            _ => Vec::new(),
        }
    }

    /// What is offered at the field `name` of the chosen statement: what
    /// the add form offers there, where that is the names the project has,
    /// the field's words or the machine's offsets, and nothing where it is
    /// the values other statements have.
    fn field_offered(&self, name: &str) -> Option<Offered> {
        let takes = takes(&self.entry()?.placed)?;
        let holds = takes.holds(name)?;
        let names = match holds {
            Holds::Names(names) => Some(names),
            Holds::Words(_) | Holds::Offset => None,
            _ => return None,
        };
        let offsets = self.offsets();
        let offers = adding::offers_for(takes, name, holds, self.entries(), offsets);
        // A run is offered the setups that reach what it is pointed at.
        let placed = &self.entry()?.placed;
        let says = |field: &str| has(placed, field).map(str::to_string);
        let (offers, reach) = adding::reached_offers(takes, holds, offers, self.entries(), &says);
        // And the tools it may take for what it is pointed at.
        let (offers, fit) = adding::fitting_offers(takes, holds, offers, self.project(), &says);
        Some(Offered {
            offers,
            several: names.is_some_and(|names| names.several),
            used: adding::said_used(holds, offsets),
            names,
            chooses: false,
            reach,
            fit,
        })
    }

    /// What is offered for a machine's file: the library's machines, each
    /// written as the add form puts it in, and the machines' files beside
    /// the project, between quotes as a machine's file is written.
    fn machines_offered(&self, files: Option<&[String]>) -> Offered {
        let mut offers: Vec<Offer> = Vec::new();
        if let (Some(kept), Some(part)) = (self.project.kept.as_deref(), self.part()) {
            let project = std::path::Path::new(&part.name);
            let machines = kept.library().map_or(&[][..], |library| &library.machines);
            let word = format!("{} ", Line::Machine.word());
            for machine in machines {
                let text = Library::machine_text(machine, &kept.place, project);
                offers.push(Offer {
                    text: text.strip_prefix(&word).unwrap_or(&text).to_string(),
                    beside: Some(machine.name.clone()),
                });
            }
        }
        for file in files.into_iter().flatten() {
            let quoted = format!("\"{file}\"");
            if !offers.iter().any(|offer| offer.text == quoted) {
                offers.push(Offer::plain(&quoted));
            }
        }
        Offered {
            offers,
            several: false,
            used: false,
            names: None,
            chooses: true,
            reach: None,
            fit: None,
        }
    }

    /// Takes in the machines' files beside the project, while a machine's
    /// file is typed over.
    pub(crate) fn machines_listed(&mut self, files: Vec<String>) {
        let Some(spot) = self.project.edits.editing.as_ref().map(|e| e.spot.clone()) else {
            return;
        };
        if self.names_machine(&spot) {
            let offered = self.offered_at(&spot, Some(&files));
            if let Some(editing) = &mut self.project.edits.editing {
                editing.offered = offered;
            }
        }
    }

    /// Writes the name of a machine's file that now stands beside the
    /// project as the machine's, while a machine's file is typed over.
    pub(crate) fn machine_copied(&mut self, name: &str) {
        let Some(editing) = &mut self.project.edits.editing else {
            return;
        };
        let spot = editing.spot.clone();
        if self.names_machine(&spot) {
            self.take(format!("\"{name}\""));
        }
    }

    /// Takes what is offered into the value that has the keyboard, or last
    /// had it, as [`adding::taken`] says. It is written at once, but where
    /// the value may name several or is typed with others: there the
    /// keyboard is given back to it.
    fn take(&mut self, offer: String) {
        let Some(editing) = &mut self.project.edits.editing else {
            return;
        };
        let Some(offered) = editing.offered_here() else {
            return;
        };
        let several = offered.several;
        let typed = editing.typed_here().unwrap_or_default();
        let now = adding::taken(typed, &offer, &offered.offers, several);
        editing.type_here(now);
        if several || !editing.names().is_empty() {
            editing.given = false;
        } else {
            self.commit();
        }
    }

    /// Asks for a change to `base`, unless one is still being made.
    pub(crate) fn ask(&mut self, base: Option<String>, change: Change) {
        if self.project.edits.busy {
            return;
        }
        if let Some(base) = base {
            self.project.edits.asked = Some(Job { base, change });
            self.project.edits.busy = true;
            self.project.edits.kept = None;
        }
    }

    /// The text the file holds if nothing but the window has written it
    /// since it was read.
    fn ahead(&self) -> Option<String> {
        match self.project.edits.written.last() {
            Some(text) => Some(text.clone()),
            None => self.held().map(str::to_string),
        }
    }

    /// The chosen statement's kind of line and its place among those of
    /// the kind, as the file has it.
    fn chosen_nth(&self) -> Option<(Line, usize)> {
        let placed = &self.entry()?.placed;
        let nth = match self.project.edits.follow {
            Some(Follow::Nth(line, nth)) if line == placed.line => nth,
            _ => placed.index,
        };
        Some((placed.line, nth))
    }

    /// Fields typed together, each beginning as the chosen statement has
    /// it, with the keyboard at the one at `at`.
    fn together(&mut self, names: Vec<&'static str>, at: usize) {
        let Some(placed) = self.entry().map(|entry| &entry.placed) else {
            return;
        };
        let values = names
            .iter()
            .map(|name| has(placed, name).unwrap_or_default().to_string())
            .collect();
        self.project.edits.kept = None;
        let mut editing = Editing::fields(names, values, at);
        editing.offered = self.offered_at(&editing.spot, None);
        self.project.edits.editing = Some(editing);
    }

    /// Where the field `name` is to say `value` and that alone is not
    /// enough, has it typed together with the fields it goes with, needs,
    /// or leaves no place for, and says so. Those it needs are empty to be
    /// filled in, and those it leaves no place for empty to be taken out.
    fn widened(&mut self, name: &str, value: &str) -> bool {
        let Some(placed) = self.entry().map(|entry| &entry.placed) else {
            return false;
        };
        let Some(takes) = takes(placed) else {
            return false;
        };
        let mut fields = takes.needs.iter().chain(takes.may);
        let Some(name) = fields.find(|field| **field == name).copied() else {
            return false;
        };
        let group = takes.together(name);
        let names = match (group.len() > 1, self.project()) {
            (true, _) => group.to_vec(),
            (false, Some(project)) => turned(project, placed, name, value),
            (false, None) => return false,
        };
        if names.len() < 2 {
            return false;
        }
        let at = names.iter().position(|field| *field == name).unwrap_or(0);
        // What is empty and needed is where the keyboard goes.
        let lacks = |field: &&str| *field != name && has(placed, field).is_none();
        let next = names.iter().position(lacks).unwrap_or(at);
        // What has no place is taken out unless it is typed again: those
        // of the others the statement has, where they do not go together.
        let cleared: Vec<bool> = names
            .iter()
            .map(|field| *field != name && group.len() < 2 && has(placed, field).is_some())
            .collect();
        self.together(names, next);
        if let Some(editing) = &mut self.project.edits.editing {
            editing.values[at] = value.to_string();
            for (typed, cleared) in editing.values.iter_mut().zip(cleared) {
                if cleared {
                    typed.clear();
                }
            }
        }
        true
    }

    /// Asks for the fields typed together to be written in one change:
    /// each that is typed and differs from what the statement says, and
    /// each that the statement has and is left empty, taken out.
    fn commit_fields(&mut self, statement: usize, names: &[&'static str], values: &[String]) {
        let Some(placed) = self.entry().map(|entry| &entry.placed) else {
            return;
        };
        let fields: Vec<(&'static str, Option<String>)> = names
            .iter()
            .zip(values)
            .filter_map(|(name, typed)| {
                let typed = typed.trim();
                match (typed.is_empty(), has(placed, name)) {
                    (true, None) => None,
                    (true, Some(_)) => Some((*name, None)),
                    (false, Some(written)) if written == typed => None,
                    (false, _) => Some((*name, Some(typed.to_string()))),
                }
            })
            .collect();
        if fields.is_empty() {
            self.project.edits.editing = None;
            return;
        }
        let change = Change::SetFields { statement, fields };
        self.ask(self.held().map(str::to_string), change);
    }

    /// Asks for what is typed to be written, as the spot it is typed at
    /// says: over a value, or as something new.
    fn commit(&mut self) {
        let Some(editing) = self.project.edits.editing.clone() else {
            return;
        };
        if let (Spot::Fields(names), Some(statement)) = (&editing.spot, self.looking.chosen) {
            self.commit_fields(statement, names, &editing.values);
            return;
        }
        // A field whose value needs others, or leaves no place for others,
        // is typed together with them before anything is written.
        let changed = match &editing.spot {
            Spot::NewField => editing.typed.split_once('='),
            Spot::Field(name) => Some((name.as_str(), editing.typed.as_str())),
            _ => None,
        };
        let widened = changed.is_some_and(|(name, value)| {
            let unchanged = self
                .entry()
                .and_then(|entry| has(&entry.placed, name.trim()));
            unchanged != Some(value.trim()) && self.widened(name.trim(), value.trim())
        });
        if widened {
            return;
        }
        let Some(editing) = &mut self.project.edits.editing else {
            return;
        };
        let (spot, typed) = (editing.spot.clone(), editing.typed.clone());
        // Something new with nothing typed is nothing new.
        if spot.puts_in() && typed.trim().is_empty() {
            self.project.edits.editing = None;
            return;
        }
        let change = match (&spot, self.looking.chosen) {
            (_, None) => return,
            (Spot::NewField, Some(statement)) => match typed.split_once('=') {
                Some((name, value)) => Change::InsertField {
                    statement,
                    name: name.trim().to_string(),
                    value: value.trim().to_string(),
                },
                None => {
                    editing.refused = Some(words::edit::NO_EQUALS.to_string());
                    self.project.edits.refused = true;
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
                    self.project.edits.editing = None;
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
        self.project.edits.notice = None;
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
                // A field that goes together with others is typed with
                // them.
                if let (Spot::Field(name), Some(entry)) = (&spot, self.entry()) {
                    let group = together(&entry.placed, name);
                    if group.len() > 1 {
                        let at = group.iter().position(|field| field == name);
                        self.together(group.to_vec(), at.unwrap_or(0));
                        return;
                    }
                }
                self.project.edits.kept = None;
                let mut editing = Editing::at(spot, typed);
                editing.offered = self.offered_at(&editing.spot, None);
                // The files a machine may name are listed off the thread
                // that draws.
                let machine = self.names_machine(&editing.spot);
                self.project.edits.editing = Some(editing);
                if let Some(folder) = self.folder().filter(|_| machine) {
                    self.update(Message::File(Want::Machines(folder)));
                }
            }
            Act::Typed(typed) => {
                if let Some(editing) = &mut self.project.edits.editing {
                    editing.typed = typed;
                    editing.refused = None;
                }
            }
            Act::PickField(name) => {
                let group = self.entry().map_or(&[][..], |e| together(&e.placed, name));
                if group.len() > 1 {
                    let at = group.iter().position(|field| *field == name);
                    self.together(group.to_vec(), at.unwrap_or(0));
                    return;
                }
                if let Some(editing) = &mut self.project.edits.editing {
                    editing.typed = format!("{name}=");
                    editing.refused = None;
                    editing.given = false;
                    editing.focused.store(true, Ordering::Relaxed);
                }
            }
            Act::TypedAt(at, typed) => {
                if let Some(editing) = &mut self.project.edits.editing {
                    if let Some(value) = editing.values.get_mut(at) {
                        *value = typed;
                    }
                    editing.refused = None;
                    editing.refused_at = None;
                }
            }
            Act::Go { on } => {
                if let Some(editing) = &mut self.project.edits.editing {
                    let count = editing.values.len().max(1);
                    let at = editing.at.load(Ordering::Relaxed);
                    let next = if on { at + 1 } else { at + count - 1 } % count;
                    editing.at.store(next, Ordering::Relaxed);
                    editing.given = false;
                }
            }
            Act::Take(offer) => self.take(offer),
            Act::Offer { on } => {
                if let Some(editing) = &mut self.project.edits.editing {
                    let offered = editing.offered_here();
                    let typed = editing.typed_here().unwrap_or_default();
                    let now =
                        offered.and_then(|o| adding::stepped(typed, &o.offers, o.several, on));
                    if let Some(now) = now {
                        editing.type_here(now);
                    }
                }
            }
            Act::Choose => {
                if let Some(folder) = self.folder() {
                    self.update(Message::File(Want::Machine(folder)));
                }
            }
            Act::Commit => self.commit(),
            Act::Abandon => self.project.edits.editing = None,
            Act::RemoveField(name) => {
                let Some(statement) = self.looking.chosen else {
                    return;
                };
                // Fields that go together are taken out together.
                let placed = self.entry().map(|entry| &entry.placed);
                let group = placed.map_or(&[][..], |placed| together(placed, &name));
                let change = match group.len() > 1 {
                    true => Change::SetFields {
                        statement,
                        fields: group.iter().map(|field| (*field, None)).collect(),
                    },
                    false => Change::RemoveField { statement, name },
                };
                self.ask(self.held().map(str::to_string), change);
            }
            Act::RemoveRow(index) => {
                if let Some(statement) = self.looking.chosen {
                    let change = Change::RemoveRow { statement, index };
                    self.ask(self.held().map(str::to_string), change);
                }
            }
            Act::Remove => {
                if let Some(statement) = self.looking.chosen {
                    let change = Change::Remove { statement };
                    self.ask(self.held().map(str::to_string), change);
                }
            }
            Act::Duplicate => {
                if let Some(statement) = self.looking.chosen {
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
            Act::Undo => match self.project.edits.undo.last().cloned() {
                Some(step) => self.ask(self.ahead(), Change::Undo(step)),
                None => {
                    self.project.edits.notice = Some(words::edit::NOTHING_TO_UNDO.to_string());
                    self.show_toast(words::edit::NOTHING_TO_UNDO);
                }
            },
            Act::Redo => match self.project.edits.redo.last().cloned() {
                Some(step) => self.ask(self.ahead(), Change::Redo(step)),
                None => {
                    self.project.edits.notice = Some(words::edit::NOTHING_TO_REDO.to_string());
                    self.show_toast(words::edit::NOTHING_TO_REDO);
                }
            },
        }
    }

    /// Takes in a job that was tried. One that was not asked for by this
    /// window as it is now, such as one tried on a project it no longer
    /// shows, is nothing to it.
    pub(crate) fn done(&mut self, done: &Done) {
        if !std::mem::take(&mut self.project.edits.busy) {
            return;
        }
        let Job { base, change } = &done.job;
        let text = match &done.wrote {
            Ok(text) => text,
            // The text was not put back, so the fault is the file's.
            Err(_) if matches!(change, Change::PutBack(_)) => {
                self.project.edits.putting_back = false;
                return;
            }
            Err(refused) => {
                // Why is said where the change was asked for: where it
                // was typed, on the value it would take out, or else at
                // the outline's foot.
                self.project.edits.refused = true;
                if matches!(change, Change::Propose(_)) && self.mode.proposing().is_some() {
                    self.applied(Some(refused.to_string()));
                    return;
                }
                let saying = matches!(change, Change::Insert { .. } | Change::InsertAll { .. });
                if let Some(adding) = self.mode.adding_mut().filter(|_| saying) {
                    adding.refuse(refused);
                    return;
                }
                // Under a value, why is said of the statement and not
                // of the line it stands on.
                let typed_at = change.typed_at();
                let why = match (refused, self.entry()) {
                    (Refused::Edit(EditError::Read(fault)), Some(entry)) if typed_at.is_some() => {
                        let said = fault.to_string();
                        let line = format!("line {}: ", fault.line);
                        let why = said.strip_prefix(&line).unwrap_or(&said);
                        stated(entry, why)
                    }
                    _ => refused.to_string(),
                };
                let typing = self.project.edits.editing.as_mut();
                let same = |editing: &&mut Editing| match (&editing.spot, &typed_at) {
                    (Spot::Fields(_), Some(Spot::Fields(_))) => true,
                    (spot, at) => Some(spot) == at.as_ref(),
                };
                match typing.filter(same) {
                    Some(editing) => {
                        let fault = match refused {
                            Refused::Edit(EditError::Read(e)) => e.fault.field(),
                            Refused::Unsound { fault, .. } => adding::field_of(&fault.why),
                            _ => None,
                        };
                        let names = editing.names().iter();
                        editing.refused_at = names.copied().find(|name| Some(*name) == fault);
                        editing.refused = Some(why);
                        // The keyboard stays with what is to be typed over.
                        editing.given = false;
                        editing.focused.store(true, Ordering::Relaxed);
                    }
                    None => match change.taken_at() {
                        Some(spot) => self.project.edits.kept = Some((spot, why)),
                        None => self.project.edits.said = Some(why),
                    },
                }
                return;
            }
        };
        if let Change::PutBack(_) = change {
            // The change that was refused is no change to go back from.
            self.project.edits.undo.pop();
            self.project.edits.written.push(text.clone());
            return;
        }
        self.project.edits.said = None;
        self.project.edits.notice = None;
        // What was typed is kept until the text it made is planned: a run
        // that cannot be is typed over again.
        let mut tried = Tried {
            text: text.clone(),
            base: base.clone(),
            editing: None,
            adding: None,
        };
        if change.typed_at().is_some() {
            tried.editing = self.project.edits.editing.take();
        }
        if matches!(change, Change::Insert { .. } | Change::InsertAll { .. }) {
            tried.adding = self.take_adding();
        }
        if let Change::Propose(applied) = change {
            self.project.landing = Some(self.landing_of(applied, text));
            self.applied(None);
        }
        if text == base {
            return;
        }
        // A text that had a fault already may keep it whatever is typed,
        // so only a change to one that had none is tried.
        let typed = tried.editing.is_some() || tried.adding.is_some();
        self.project.edits.tried = (typed && self.project.fault.is_none()).then_some(tried);
        let chosen = self.chosen_nth();
        let back = |chosen: Option<(Line, usize)>| Step {
            text: base.clone(),
            chosen,
        };
        let follow =
            |chosen: Option<(Line, usize)>| chosen.map(|(line, nth)| Follow::Nth(line, nth));
        let edits = &mut self.project.edits;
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
                    Change::Insert { after, .. } | Change::InsertAll { after, .. } => Some(
                        Follow::Statement(after.map_or(usize::MAX, |after| after + 1)),
                    ),
                    Change::Duplicate { statement } => Some(Follow::Statement(statement + 1)),
                    Change::Remove { statement } => Some(Follow::Statement(*statement)),
                    _ => None,
                };
            }
        }
        edits.written.push(text.clone());
    }

    /// Takes in that a run of the text the file holds could not be
    /// planned. Where that text is the one a change typed in the window
    /// made, and the run is the one the change was typed in or put in,
    /// the change is refused: the text it was made to is put back, and
    /// what was typed stands to be typed over, saying why by the run's
    /// name. True when it was.
    pub(crate) fn refuse_tried(&mut self, fault: &bedev_project::PlanError) -> bool {
        let Some(tried) = self.project.edits.tried.take() else {
            return false;
        };
        let run = self.entry().filter(|entry| {
            let placed = &entry.placed;
            placed.line == Line::Run && (placed.first..=placed.last).contains(&fault.line)
        });
        let (Some(run), true) = (run, self.held() == Some(tried.text.as_str())) else {
            return false;
        };
        let why = named(fault, run);
        let chosen = self.chosen_nth();
        if let Some(mut editing) = tried.editing {
            editing.refused = Some(why);
            editing.refused_at = None;
            editing.given = false;
            editing.focused.store(true, Ordering::Relaxed);
            self.project.edits.editing = Some(editing);
        } else if let Some(mut adding) = tried.adding {
            adding.refuse_saying(why);
            self.begin_adding(adding);
        }
        self.project.edits.refused = true;
        self.project.edits.putting_back = true;
        let back = Step {
            text: tried.base,
            chosen,
        };
        self.ask(Some(tried.text), Change::PutBack(back));
        true
    }

    /// Takes in a text the file was found to hold, with its statements: a
    /// text the window wrote is one it may go back from, and any other
    /// makes the file no longer the window's own. The chosen statement is
    /// found again, or the run that was waited for is chosen.
    pub(crate) fn read_again(&mut self, text: &str, outline: &[Entry]) {
        // The text already shown, read again, is no change from outside:
        // the machine's file changed, or the file was away and is back.
        if self.held() != Some(text) {
            match self
                .project
                .edits
                .written
                .iter()
                .position(|wrote| wrote == text)
            {
                Some(at) => drop(self.project.edits.written.drain(..=at)),
                None => self.project.edits.outside(),
            }
        }
        let followed = self
            .project
            .edits
            .follow
            .take()
            .and_then(|follow| match follow {
                Follow::Nth(line, nth) => outline::nth(outline, line, nth),
                Follow::Statement(at) => outline.len().checked_sub(1).map(|last| at.min(last)),
            });
        // A statement followed is chosen alone. Otherwise what is chosen
        // alongside is found again too, and what is no longer there goes.
        self.looking.also = match followed {
            Some(_) => Vec::new(),
            None => again_all(self.entries(), &self.looking.also, outline),
        };
        self.looking.chosen = followed.or_else(|| {
            self.looking
                .chosen
                .and_then(|chosen| outline::again(self.entries(), chosen, outline))
        });
        if self.looking.chosen.is_none() {
            self.project.edits.editing = None;
            self.looking.also.clear();
        }
        if let Some(stage) = followed.and_then(|at| outline[at].stage) {
            self.looking.stage = stage;
        }
    }

    /// Takes in a text that reads and could not be planned: its statements
    /// are the ones shown, so that what stops it being planned can be
    /// changed.
    pub(crate) fn unplanned(&mut self, unplanned: Arc<Unplanned>) {
        self.read_again(unplanned.text.text(), &unplanned.outline);
        self.project.unplanned = Some(unplanned);
        self.looking.unrevealed = Kind::LIT.to_vec();
    }

    /// Takes in that the file holds a text that does not read: the
    /// statements shown are the last planned project's again.
    pub(crate) fn unread(&mut self) {
        self.project.edits.outside();
        self.project.edits.follow = None;
        if let Some(unplanned) = self.project.unplanned.take() {
            let planned = self.part().map_or(&[][..], |part| &part.outline);
            let chosen = self
                .looking
                .chosen
                .and_then(|chosen| outline::again(&unplanned.outline, chosen, planned));
            let also = match chosen {
                Some(_) => again_all(&unplanned.outline, &self.looking.also, planned),
                None => Vec::new(),
            };
            (self.looking.chosen, self.looking.also) = (chosen, also);
            self.project.edits.editing = None;
            self.looking.unrevealed = Kind::LIT.to_vec();
        }
    }
}

/// Why a run could not be planned, said of the run by what the outline
/// calls it and not by the line it stands on.
pub(crate) fn named(fault: &PlanError, run: &Entry) -> String {
    let said = fault.to_string();
    let line = format!("line {}: ", fault.line);
    stated(run, said.strip_prefix(&line).unwrap_or(&said))
}

/// `why` said of a statement, by its kind of line's word and what the
/// outline calls it.
fn stated(entry: &Entry, why: &str) -> String {
    match &entry.label {
        Some(label) => format!("{} {label}: {why}", entry.placed.line.word()),
        None => why.to_string(),
    }
}

/// Where each of the statements `chosen` in `old` stands in `new`, of
/// those that stand there still.
fn again_all(old: &[Entry], chosen: &[usize], new: &[Entry]) -> Vec<usize> {
    let found = chosen.iter().filter_map(|at| outline::again(old, *at, new));
    found.collect()
}

#[cfg(test)]
pub(crate) mod tests;
