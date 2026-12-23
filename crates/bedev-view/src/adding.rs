//! A statement being put into the project: which kind it is, and then its
//! fields to fill in, those it needs and those it may have that are
//! brought in. It stands in the properties' pane in the place of what the
//! chosen statement says. What is filled in becomes one statement's text,
//! and the project's reader takes it or refuses it, beside the field the
//! fault names where it names one.
//!
//! A value is offered beside a field and never filled in: the names the
//! project has for a field that names something, and for any other field
//! the values its last statements of that kind have, and for a field that
//! holds one of a list of words, its words, and for a setup's offset the
//! machine's offsets. What each field holds is what the project's reader
//! says of it. Nothing goes into the project that is not in the field that
//! says it. What is offered here is offered too where a value is typed
//! over in the properties (`edit.rs`).

use std::sync::{Arc, Mutex};

use bedev_project::{EditError, Fault, Holds, Library, Line, Names, Project, Takes, Why, TAKES};
use iced::advanced::widget::operation::{focusable::focus, text_input::select_all, Focusable};
use iced::advanced::widget::{Id, Operation};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, responsive, row, scrollable, text, text_input};
use iced::{Center, Element, Fill, Rectangle};

use crate::edit::{Change, Refused};
use crate::file::Want;
use crate::library::{self, Kept};
use crate::outline::{self, Entry};
use crate::palette::Palette;
use crate::panes::Kind;
use crate::properties::{self, BESIDE, INSET, NAMES, PUT, TAKE};
use crate::{lines, scrolled, Message, Window, STATUS};

/// One thing that is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// A statement typed whole.
    Whole,
    /// The statement's name.
    Name,
    /// What a statement with no bracket says.
    Value,
    /// The value of this field.
    Field(&'static str),
    /// The row at this place among the rows.
    Row(usize),
    /// The name of a field to bring in.
    More,
}

impl Part {
    /// The name it goes by among the widgets.
    fn id(self) -> Id {
        Id::from(format!("adding {self:?}"))
    }

    /// The name what stands round it goes by, with what is offered for it.
    fn around(self) -> Id {
        Id::from(format!("round adding {self:?}"))
    }
}

/// A field being filled in.
#[derive(Debug, Clone)]
struct Given {
    name: &'static str,
    typed: String,
    /// What it holds, as the project's reader says.
    holds: Holds,
    /// What stands there until something is typed.
    hint: String,
}

impl Given {
    fn of(takes: &Takes, name: &'static str) -> Self {
        // A field is only ever one of those the kind has.
        let holds = takes.holds(name).unwrap_or(Holds::Number);
        Self {
            name,
            typed: String::new(),
            holds,
            hint: hint(name, holds),
        }
    }

    /// What it names, when it names something the project declares.
    fn names(&self) -> Option<&Names> {
        match &self.holds {
            Holds::Names(names) => Some(names),
            _ => None,
        }
    }

    /// True when it may name several things.
    fn several(&self) -> bool {
        self.names().is_some_and(|names| names.several)
    }
}

/// What stands in a field until something is typed: how a value of what
/// it holds is written, where it is more than a number or a name. Two
/// numbers are a place on a frame's plane, but for a `thread`'s.
fn hint(name: &str, holds: Holds) -> String {
    match holds {
        Holds::Words(words) => words.join(" / "),
        Holds::Pair if name == "thread" => THREAD.to_string(),
        Holds::Pair => properties::ROW.to_string(),
        Holds::Triple => TRIPLE.to_string(),
        Holds::Quoted => QUOTED.to_string(),
        Holds::Number | Holds::Count | Holds::Offset | Holds::Names(_) => String::new(),
    }
}

/// What stands where a circle's `thread` is typed until something is,
/// as the project's reader says it is written.
const THREAD: &str = "dia pitch";

/// What stands where three numbers are typed until something is.
const TRIPLE: &str = "x y z";

/// What stands where text between quotes is typed until something is.
const QUOTED: &str = "\"\u{2026}\"";

/// What is pressed to have the person pick a machine's file, which is
/// copied beside the project.
const CHOOSE: &str = "choose a machine file\u{2026}";

/// The kinds of statement a project that has these may be given: all but
/// what a project has one of and has.
fn addable(has: impl Fn(Line) -> bool) -> Vec<&'static Takes> {
    let taken = |line: Line| line.once() && has(line);
    TAKES.iter().filter(|takes| !taken(takes.line)).collect()
}

/// A statement of one kind being filled in.
#[derive(Debug, Clone)]
struct Form {
    takes: &'static Takes,
    /// Its name, when it has one.
    name: String,
    /// What it says, when it has no bracket.
    value: String,
    fields: Vec<Given>,
    /// Its rows, when it has rows. The last is always empty, to type the
    /// next in.
    rows: Vec<String>,
    /// The name of a field to bring in, as far as it is typed.
    more: String,
    /// The machines' files beside the project, for a machine: nothing
    /// until they are asked for.
    files: Option<Vec<String>>,
    /// The work offsets of the machine the project names, as its file was
    /// read where the project was planned.
    offsets: Vec<String>,
    /// The fields it needs past those its kind always needs, given what is
    /// filled in, as the project's reader last said.
    needs: Vec<&'static str>,
    /// The fields it may have that what is filled in leaves no place for,
    /// as the project's reader last said.
    refuses: Vec<&'static str>,
}

/// How far the statement is said.
#[derive(Debug, Clone)]
enum Stage {
    /// Its kind is being chosen of these, or it is typed whole.
    Choosing {
        kinds: Vec<&'static Takes>,
        /// The kind the arrow keys are on.
        at: Option<usize>,
        typed: String,
    },
    Filling(Box<Form>),
    /// Tools of the library are being chosen to be put in.
    Kept(Taking),
}

/// The library's tools being chosen to be put into the project.
#[derive(Debug, Clone)]
struct Taking {
    /// Those chosen, by their place in the library, in the order they
    /// were chosen.
    chosen: Vec<usize>,
    /// The statement each of the library's tools would be given as, in
    /// its order, or why none can be.
    given: Result<Vec<String>, String>,
    /// The run the tools were asked for, when they were asked for while
    /// one was chosen or being filled in with what it is pointed at said.
    run: Option<Pointed>,
    /// Why that run may not take each of the library's tools, in its
    /// order, in the core's words: nothing for one it may take, and for
    /// every one while no run is asked for.
    unfit: Vec<Option<String>>,
}

/// A run tools are asked for: its kind, and what it is pointed at as its
/// target field names it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pointed {
    kind: &'static str,
    line: Line,
    targets: String,
    /// The run's kind of line's word and what the outline calls it, for
    /// one that is the project's.
    named: Option<String>,
}

/// What stands round the statement being put in: the project's
/// statements and what the reader made of them, the one chosen, and what
/// the library keeps.
#[derive(Debug, Clone, Copy)]
pub struct Around<'a> {
    pub entries: &'a [Entry],
    pub chosen: Option<usize>,
    pub kept: Option<&'a Kept>,
    pub project: Option<&'a Project>,
}

/// A statement being put in.
#[derive(Debug, Clone)]
pub struct Adding {
    stage: Stage,
    /// What a run is begun with from the properties (`+ add run`,
    /// `+ drill these`), filled in once a kind of run is picked.
    seed: Option<Seed>,
    /// What last had the keyboard, for which what there is is offered.
    at: Part,
    /// What must be filled in and is not, once that has been asked.
    lacking: Vec<Part>,
    /// Why it was not put in, and at what, when the fault names it.
    refused: Option<(Option<Part>, String)>,
    /// What is to be given the keyboard at the next frame, and whether all
    /// it holds is to be selected.
    give: Option<(Part, bool)>,
    /// What had the keyboard when the widgets were last asked.
    has: Arc<Mutex<Option<Id>>>,
}

/// What a run is begun with: the surfaces or circles it cuts in, all of
/// a kind of line and a kind, and fields filled in besides.
#[derive(Debug, Clone)]
struct Seed {
    line: Line,
    kind: String,
    target: String,
    given: Vec<(&'static str, String)>,
}

/// What is done to a statement being put in.
#[derive(Debug, Clone)]
pub enum Act {
    /// Begin one.
    Open,
    /// Begin a run that cuts in these surfaces or circles, named one
    /// after another, all of `(line, kind)`, with `given` fields filled
    /// in besides: of the kind `run` when it is given, and otherwise of
    /// one of the kinds that may cut in them.
    RunFor {
        target: String,
        line: Line,
        kind: String,
        given: Vec<(&'static str, String)>,
        run: Option<&'static Takes>,
    },
    /// It is of this kind.
    Kind(&'static Takes),
    /// What is typed here is now this.
    Typed(Part, String),
    /// What is offered here was pressed.
    Take(Part, String),
    /// Enter was pressed here.
    Enter(Part),
    /// Bring this field in.
    Bring(&'static str),
    /// Take this field, which was brought in, away again.
    Drop(&'static str),
    /// Have the person pick a machine's file, to be copied beside the
    /// project.
    Choose,
    /// Give the keyboard back to what last had it.
    Back,
    /// Give the keyboard to what stands next, or before.
    Go { on: bool },
    /// Fill in the next thing that is offered, or the one before.
    Offer { on: bool },
    /// Put the statement in.
    Put,
    /// Put nothing in.
    Abandon,
    /// Begin a setup that holds the surface or the hole at this place
    /// among the statements with its axis along the spindle.
    SetupFacing(usize),
    /// Choose tools of the library to put in.
    Kept,
    /// Choose the library's tool at this place, or choose it no longer.
    Pick(usize),
    /// Fill in the fields the library's preset at this place gives.
    Preset(usize),
    /// Put in the library's machine at this place.
    Machine(usize),
}

/// How what is offered for a run's field was narrowed.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Narrowed {
    /// For setups, narrowed to those that reach what the run is pointed
    /// at: whether there were setups and none reaches. Nothing for
    /// anything else offered.
    pub reach: Option<bool>,
    /// For tools, narrowed to those the run may take: why it may not
    /// take the first, where there were tools and it may take none.
    /// Nothing for anything else offered.
    pub fit: Option<Option<String>>,
}

/// Something offered for a part: what it fills in, and what stands beside
/// it to know it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    pub text: String,
    pub beside: Option<String>,
}

impl Offer {
    /// What is offered with nothing beside it.
    pub fn plain(text: &str) -> Self {
        Self {
            text: text.to_string(),
            beside: None,
        }
    }
}

/// What is offered for the field `name` of a statement of the kind
/// `takes`, which holds `holds`: the names the project has of what it
/// names, the words it holds one of, the machine's work offsets for an
/// offset, and for any other field the values the project's last
/// statements of the kind have there, the last first.
pub(crate) fn offers_for(
    takes: &Takes,
    name: &str,
    holds: Holds,
    entries: &[Entry],
    offsets: &[String],
) -> Vec<Offer> {
    match holds {
        Holds::Names(names) => {
            let named = entries.iter().filter(|e| e.placed.line == names.line);
            let offer = |e: &Entry| {
                let kind = e.placed.kind.as_ref().map(|kind| kind.text.clone());
                let offer = Offer {
                    text: e.placed.name.clone()?,
                    beside: e.tool().or(kind.clone()),
                };
                names.allows(kind.as_deref()).then_some(offer)
            };
            return named.filter_map(offer).collect();
        }
        Holds::Words(words) => return words.iter().map(|word| Offer::plain(word)).collect(),
        Holds::Offset if !offsets.is_empty() => {
            return offsets.iter().map(|offset| Offer::plain(offset)).collect()
        }
        _ => {}
    }
    let mut used: Vec<Offer> = Vec::new();
    for entry in entries.iter().rev() {
        let placed = &entry.placed;
        let kind = placed.kind.as_ref().map(|kind| kind.text.as_str());
        if placed.line != takes.line || kind != takes.kind {
            continue;
        }
        let has = placed.fields.iter().find(|f| f.name == name);
        let has = has.map(|has| Offer::plain(&has.value.text));
        used.extend(has.filter(|has| !used.contains(has)));
        if used.len() == USED {
            break;
        }
    }
    used
}

/// The setups, by their names, that reach every statement of the kind of
/// line `line` named in `targets`, as what is told of each says. Nothing
/// where nothing is named there, something named is not there, or which
/// setups reach it is not known.
pub(crate) fn reaching<'e>(
    entries: &'e [Entry],
    line: Line,
    targets: &str,
) -> Option<Vec<&'e str>> {
    let mut reach: Option<Vec<usize>> = None;
    for name in targets.split_whitespace() {
        let named = |e: &&Entry| e.placed.line == line && e.placed.name.as_deref() == Some(name);
        let setups = entries.iter().find(named)?.told.facts.as_ref()?.setups()?;
        reach = Some(match reach {
            None => setups.to_vec(),
            Some(reach) => reach.into_iter().filter(|s| setups.contains(s)).collect(),
        });
    }
    let reach = reach?;
    let setups = entries.iter().filter(|e| e.placed.line == Line::Setup);
    let reaching = setups.filter(|e| reach.contains(&e.placed.index));
    Some(reaching.filter_map(|e| e.placed.name.as_deref()).collect())
}

/// Of `offers` for a field that holds `holds` of a statement of the kind
/// `takes`, those to offer: for a run's field that names a setup, only the
/// setups that reach what the run is pointed at, where that is known, and
/// for any other field all of them. `says` gives what the statement says
/// in a field. With them, for offers that were so narrowed, whether there
/// were setups to offer and none reaches; nothing for the rest.
pub(crate) fn reached_offers(
    takes: &Takes,
    holds: Holds,
    offers: Vec<Offer>,
    entries: &[Entry],
    says: &dyn Fn(&str) -> Option<String>,
) -> (Vec<Offer>, Option<bool>) {
    let names_setup = matches!(holds, Holds::Names(names) if names.line == Line::Setup);
    let target = takes.target().filter(|_| names_setup);
    let reach = target.and_then(|(field, names)| {
        let targets = says(field)?;
        reaching(entries, names.line, &targets)
    });
    let Some(reach) = reach else {
        return (offers, None);
    };
    let had = !offers.is_empty();
    let offers: Vec<Offer> = offers
        .into_iter()
        .filter(|offer| reach.contains(&offer.text.as_str()))
        .collect();
    let none = had && offers.is_empty();
    (offers, Some(none))
}

/// Where each statement of the kind of line `line` named in `targets`
/// stands among the project's of that kind. Nothing where nothing is
/// named there or something named is not the project's.
fn pointed(project: &Project, line: Line, targets: &str) -> Option<Vec<usize>> {
    let place = |name: &str| match line {
        Line::Surface => project.surfaces.iter().position(|s| s.name == name),
        Line::Curve => project.curves.iter().position(|c| c.name == name),
        _ => None,
    };
    let places: Option<Vec<usize>> = targets.split_whitespace().map(place).collect();
    places.filter(|places| !places.is_empty())
}

/// Of `offers` for a field that holds `holds` of a statement of the kind
/// `takes`, those to offer: for a run's field that names its tool, only
/// the tools the core says a run of its kind may take for what it is
/// pointed at ([`Project::tools_for`]), where the project is read and
/// what `says` the run is pointed at is the project's, and for any other
/// field all of them. With them, for offers that were so narrowed, why
/// the first of the tools may not be taken, in the core's words, where
/// there were tools and the run may take none; nothing for the rest.
pub(crate) fn fitting_offers(
    takes: &Takes,
    holds: Holds,
    offers: Vec<Offer>,
    project: Option<&Project>,
    says: &dyn Fn(&str) -> Option<String>,
) -> (Vec<Offer>, Option<Option<String>>) {
    let names_tool = matches!(holds, Holds::Names(names) if names.line == Line::Tool);
    let asked = || {
        let (field, names) = takes.target().filter(|_| names_tool)?;
        let (kind, project) = (takes.kind?, project?);
        let target = pointed(project, names.line, &says(field)?)?;
        let fit = project.tools_for(kind, &target).ok()?;
        Some((kind, project, target, fit))
    };
    let Some((kind, project, target, fit)) = asked() else {
        return (offers, None);
    };
    let fits = |name: &str| fit.iter().any(|&tool| project.tools[tool].name == name);
    let (kept, unfit): (Vec<Offer>, Vec<Offer>) =
        offers.into_iter().partition(|offer| fits(&offer.text));
    let why = unfit.first().filter(|_| kept.is_empty()).and_then(|first| {
        let tool = project.tools.iter().find(|tool| tool.name == first.text)?;
        let refused = project.tool_fits(kind, &target, tool).err()?;
        Some(refused.to_string())
    });
    (kept, Some(why))
}

/// The field of a run that what it is refused for is about, where that is
/// one field: its setup for one that does not reach what the run is
/// pointed at, and its tool for a drill that is not of its hole's
/// diameter.
pub(crate) fn field_of(why: &Why) -> Option<&'static str> {
    match why {
        Why::NotReached { .. } => Some("setup"),
        Why::Diameter { .. } => Some("tool"),
        _ => None,
    }
}

/// True when what [`offers_for`] offers for a field that holds `holds` are
/// the values other statements have, and are said to be `used`.
pub(crate) fn said_used(holds: Holds, offsets: &[String]) -> bool {
    match holds {
        Holds::Names(_) | Holds::Words(_) => false,
        Holds::Offset => offsets.is_empty(),
        _ => true,
    }
}

/// What is typed once `offer` is taken into a field that holds `typed`:
/// `offer` alone, or where the field may name several, the names typed
/// with `offer` among them, or no longer among them if it was. What is
/// half typed at the end gives way to it, unless it is one of `offers`.
pub(crate) fn taken(typed: &str, offer: &str, offers: &[Offer], several: bool) -> String {
    if !several {
        return offer.to_string();
    }
    let named = |word: &&str| offers.iter().any(|offer| offer.text == *word);
    let (before, word) = last_word(typed);
    let last = Some(word).filter(named);
    let mut words: Vec<&str> = before.split_whitespace().chain(last).collect();
    match words.iter().position(|word| *word == offer) {
        Some(at) => drop(words.remove(at)),
        None => words.push(offer),
    }
    words.join(" ")
}

/// What is typed once the arrows go to the next of `offers` after what is
/// typed, or the one before it when not `on`: of a field that may name
/// several, the last name. Nothing when nothing is offered.
pub(crate) fn stepped(typed: &str, offers: &[Offer], several: bool, on: bool) -> Option<String> {
    let (before, word) = if several {
        last_word(typed)
    } else {
        ("", typed)
    };
    let mut offered = narrowed(offers, word);
    offered.retain(|offer| !before.split_whitespace().any(|named| named == offer.text));
    let count = offered.len();
    let at = offered.iter().position(|offer| offer.text == word.trim());
    let next = match (at, on) {
        _ if count == 0 => return None,
        (Some(at), true) => (at + 1) % count,
        (Some(at), false) => (at + count - 1) % count,
        (None, true) => 0,
        (None, false) => count - 1,
    };
    Some(format!("{before}{}", offered[next].text))
}

/// How many of the values the project's statements have are offered for a
/// field.
const USED: usize = 3;

/// How many names are offered at once.
const MOST: usize = 24;

/// How long a line of a statement is before it is broken between two of
/// its fields.
const WIDE: usize = 80;

/// What stands before the last thing a field names, and what is typed of
/// that.
fn last_word(typed: &str) -> (&str, &str) {
    let after = |(at, space): (usize, char)| at + space.len_utf8();
    let mut spaces = typed.char_indices().filter(|(_, c)| c.is_whitespace());
    typed.split_at(spaces.next_back().map_or(0, after))
}

/// What is offered as it is narrowed by what is typed: all of it until
/// something is, or once that is one of them.
fn narrowed<'a>(offers: &'a [Offer], typed: &str) -> Vec<&'a Offer> {
    let typed = typed.trim().to_lowercase();
    let whole = offers
        .iter()
        .any(|offer| offer.text.to_lowercase() == typed);
    offers
        .iter()
        .filter(|offer| whole || offer.text.to_lowercase().contains(&typed))
        .collect()
}

/// A name for a new statement that no other of its kind of line has: a
/// tool's is `T` and the number after the highest there is, and any other
/// the word for what it is, with the first number that is free.
fn free_name(takes: &Takes, entries: &[Entry]) -> String {
    let of_line = entries.iter().filter(|e| e.placed.line == takes.line);
    let names: Vec<&str> = of_line.filter_map(|e| e.placed.name.as_deref()).collect();
    if takes.line == Line::Tool {
        let numbers = names.iter().filter_map(|name| name.strip_prefix('T'));
        let highest = numbers.filter_map(|number| number.parse::<u32>().ok());
        return format!("T{}", highest.max().unwrap_or(0).saturating_add(1));
    }
    let word = takes.kind.unwrap_or(takes.line.word());
    let (first, rest) = word.split_at(1);
    (1..=names.len() + 1)
        .map(|n| format!("{}{rest}{n}", first.to_uppercase()))
        .find(|name| !names.contains(&name.as_str()))
        .unwrap_or_default()
}

/// The statement a new one of this kind is to stand under: the chosen one
/// when it is of the same kind of line, or else the last one of that kind,
/// or else the last of any kind read before it. So a run is cut after every
/// other, unless a run is chosen for it to be cut after.
fn under(takes: &Takes, entries: &[Entry], chosen: Option<usize>) -> Option<usize> {
    let alike = |at: &usize| entries.get(*at).map(|e| e.placed.line) == Some(takes.line);
    let last = |fits: &dyn Fn(Line) -> bool| entries.iter().rposition(|e| fits(e.placed.line));
    chosen
        .filter(alike)
        .or_else(|| last(&|line| line == takes.line))
        .or_else(|| last(&|line| line <= takes.line))
}

impl Form {
    fn of(takes: &'static Takes, entries: &[Entry]) -> Self {
        let name = takes.named.then(|| free_name(takes, entries));
        let rows = takes.rows.then(|| vec![String::new()]);
        Self {
            takes,
            name: name.unwrap_or_default(),
            value: String::new(),
            fields: takes.needs.iter().map(|f| Given::of(takes, f)).collect(),
            rows: rows.unwrap_or_default(),
            more: String::new(),
            files: None,
            offsets: Vec::new(),
            needs: Vec::new(),
            refuses: Vec::new(),
        }
    }

    /// Each field filled in so far, with what is typed in it.
    fn given(&self) -> Vec<(&'static str, &str)> {
        let fields = self.fields.iter();
        fields
            .map(|field| (field.name, field.typed.as_str()))
            .collect()
    }

    /// Asks the project's reader which fields what is filled in now needs
    /// and leaves no place for. A field it needs comes in at once, under
    /// `after` when that is one of the fields, and otherwise at the foot.
    /// A field that is empty goes when it was needed and is not now, or
    /// when there is no place for it.
    fn ask(&mut self, project: &Project, after: Option<&str>) {
        let given = self.given();
        let needs = self.takes.needs_given(project, &given);
        let refuses = self.takes.refuses_given(project, &given);
        let was = std::mem::take(&mut self.needs);
        let may = self.takes.may;
        self.fields.retain(|field| {
            let empty = field.typed.trim().is_empty();
            let unneeded = was.contains(&field.name) && !needs.contains(&field.name);
            let goes = unneeded || refuses.contains(&field.name);
            !(empty && goes && may.contains(&field.name))
        });
        let under = after.and_then(|name| self.fields.iter().position(|f| f.name == name));
        let mut at = under.map_or(self.fields.len(), |at| at + 1);
        for name in may.iter().filter(|name| needs.contains(name)) {
            if self.field(name).is_none() {
                self.fields.insert(at, Given::of(self.takes, name));
                at += 1;
            }
        }
        self.needs = needs;
        self.refuses = refuses;
    }

    /// True for a field it needs because of what another says.
    fn needed(&self, name: &str) -> bool {
        self.needs.contains(&name)
    }

    /// True for a field that is filled in and that what else is filled in
    /// leaves no place for.
    fn unplaced(&self, name: &str) -> bool {
        self.refuses.contains(&name)
    }

    /// True for a field that was brought in and may be taken away again:
    /// one it may have, and does not need because of what another says.
    fn droppable(&self, name: &str) -> bool {
        self.takes.may.contains(&name) && !self.needed(name)
    }

    /// True for a machine, whose value names a file beside the project.
    fn names_file(&self) -> bool {
        self.takes.line == Line::Machine
    }

    fn field(&self, name: &str) -> Option<&Given> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// The fields it may have that are not brought in, and that what is
    /// filled in leaves a place for.
    fn may(&self) -> impl Iterator<Item = &'static str> + '_ {
        let may = self.takes.may.iter().copied();
        may.filter(|name| self.field(name).is_none() && !self.refuses.contains(name))
    }

    /// True for a part that is a field which may name several things.
    fn several(&self, part: Part) -> bool {
        match part {
            Part::Field(name) => self.field(name).is_some_and(Given::several),
            _ => false,
        }
    }

    /// Everything there is to type, in the order it stands.
    fn parts(&self) -> Vec<Part> {
        let mut parts = Vec::new();
        if self.takes.named {
            parts.push(Part::Name);
        }
        if !self.bracketed() {
            parts.push(Part::Value);
        }
        parts.extend(self.fields.iter().map(|field| Part::Field(field.name)));
        if self.may().next().is_some() {
            parts.push(Part::More);
        }
        parts.extend((0..self.rows.len()).map(Part::Row));
        parts
    }

    /// The statement's words with nothing in its bracket, as it is begun.
    fn begun(&self) -> String {
        let bare = Takes {
            needs: &[],
            ..*self.takes
        };
        bare.begun(self.name.trim())
    }

    /// True when the statement has a bracket.
    fn bracketed(&self) -> bool {
        self.begun().ends_with("()")
    }

    fn typed(&self, part: Part) -> Option<&str> {
        Some(match part {
            Part::Whole => return None,
            Part::Name => &self.name,
            Part::Value => &self.value,
            Part::Field(name) => &self.field(name)?.typed,
            Part::Row(at) => self.rows.get(at)?,
            Part::More => &self.more,
        })
    }

    fn typed_mut(&mut self, part: Part) -> Option<&mut String> {
        Some(match part {
            Part::Whole => return None,
            Part::Name => &mut self.name,
            Part::Value => &mut self.value,
            Part::Field(name) => {
                let mut fields = self.fields.iter_mut();
                &mut fields.find(|field| field.name == name)?.typed
            }
            Part::Row(at) => self.rows.get_mut(at)?,
            Part::More => &mut self.more,
        })
    }

    /// What has to be filled in and is not. A field that was brought in
    /// is one of them until it is taken away.
    fn lacking(&self) -> Vec<Part> {
        let empty = |part: &Part| self.typed(*part).is_some_and(|said| said.trim().is_empty());
        let parts = self.parts().into_iter();
        parts
            .filter(|part| !matches!(part, Part::Row(_) | Part::More))
            .filter(empty)
            .collect()
    }

    /// The first thing filled in that would not stand as the one value it
    /// is for.
    fn crooked(&self) -> Option<Part> {
        let mut fields = self.fields.iter();
        let field = fields.find(|field| !bedev_project::is_value(field.typed.trim()));
        let row = || {
            let crooked =
                |row: &String| !row.trim().is_empty() && !bedev_project::is_row(row.trim());
            self.rows.iter().position(crooked).map(Part::Row)
        };
        field.map(|field| Part::Field(field.name)).or_else(row)
    }

    /// The statement's text: what is filled in, as it would be written by
    /// hand. A line is broken before it is too long, and each row stands
    /// on a line of its own.
    fn text(&self) -> String {
        let begun = self.begun();
        let Some(words) = begun.strip_suffix("()") else {
            // What has no bracket is said between quotes.
            return match begun.strip_suffix("\"\"") {
                Some(words) => format!("{words}\"{}\"", self.value.trim()),
                None => begun,
            };
        };
        let mut out = format!("{words}(");
        let indent = out.chars().count();
        let mut wide = indent;
        for (at, field) in self.fields.iter().enumerate() {
            let said = format!("{}={}", field.name, field.typed.trim());
            // What follows it is a comma, or the bracket's end.
            let long = said.chars().count() + 1;
            if at > 0 {
                out.push(',');
                if wide + 1 + long > WIDE {
                    out.push('\n');
                    out.push_str(&" ".repeat(indent));
                    wide = indent;
                } else {
                    out.push(' ');
                    wide += 1;
                }
            }
            out.push_str(&said);
            wide += long;
        }
        let rows = self.rows.iter().map(|row| row.trim());
        let rows: Vec<&str> = rows.filter(|row| !row.is_empty()).collect();
        for row in &rows {
            out.push_str("\n    ");
            out.push_str(row);
        }
        if !rows.is_empty() {
            out.push('\n');
        }
        out.push(')');
        out
    }

    /// Brings in a field it may have, if it is not in already.
    fn bring(&mut self, name: &str) -> Option<Part> {
        if let Some(field) = self.field(name) {
            return Some(Part::Field(field.name));
        }
        let name = self.may().find(|may| *may == name)?;
        self.fields.push(Given::of(self.takes, name));
        Some(Part::Field(name))
    }

    /// The last field that names this, of things of one kind of line when
    /// that is known.
    fn naming(&self, name: &str, what: Option<&str>) -> Option<Part> {
        let fits = |names: &Names| what.is_none_or(|what| names.line.word() == what);
        let named = self.fields.iter().rev().find(|field| {
            field.names().is_some_and(fits)
                && field.typed.split_whitespace().any(|word| word == name)
        });
        named.map(|field| Part::Field(field.name))
    }

    /// Where what a fault is about was filled in, when the fault names it:
    /// the field the reader says it is about, or else the field that holds
    /// the name it is about. A field that is missing and may be given is
    /// brought in, to be.
    fn place(&mut self, fault: &Fault) -> Option<Part> {
        match fault {
            Fault::Missing(name) => return self.bring(name),
            Fault::Row(said) | Fault::ArcFrom(said) => {
                let at = self.rows.iter().position(|row| row.trim() == said);
                return at.map(Part::Row);
            }
            Fault::Named(_) | Fault::ToolName(_) | Fault::Written(_) => {
                return self.takes.named.then_some(Part::Name);
            }
            _ => {}
        }
        let field = |name: &str| self.field(name).map(|field| Part::Field(field.name));
        let what = match fault {
            Fault::NoSuch { what, .. } => Some(*what),
            _ => None,
        };
        let named = || {
            let name = fault.named()?;
            field(name).or_else(|| self.naming(name, what))
        };
        fault.field().and_then(field).or_else(named)
    }

    /// What is offered for a part: as [`offers_for`] says for a field, the
    /// machines' files for a machine, and for a field to bring in, the
    /// fields.
    fn offers(&self, part: Part, entries: &[Entry], project: Option<&Project>) -> Vec<Offer> {
        if part == Part::More {
            return self.may().map(Offer::plain).collect();
        }
        if part == Part::Value && self.names_file() {
            let files = self.files.iter().flatten();
            return files.map(|file| Offer::plain(file)).collect();
        }
        self.narrowed(part, entries, project).0
    }

    /// What is offered for a part that is a field, as [`offers_for`],
    /// [`reached_offers`] and [`fitting_offers`] say, and how it was
    /// narrowed: whether setups were to be offered and none reaches what
    /// the run is pointed at, and for tools why the run may take none.
    fn narrowed(
        &self,
        part: Part,
        entries: &[Entry],
        project: Option<&Project>,
    ) -> (Vec<Offer>, Narrowed) {
        let field = match part {
            Part::Field(name) => self.field(name),
            _ => None,
        };
        let Some(field) = field else {
            return (Vec::new(), Narrowed::default());
        };
        let offers = offers_for(self.takes, field.name, field.holds, entries, &self.offsets);
        let says = |name: &str| self.field(name).map(|field| field.typed.clone());
        let (offers, reach) = reached_offers(self.takes, field.holds, offers, entries, &says);
        let (offers, fit) = fitting_offers(self.takes, field.holds, offers, project, &says);
        (offers, Narrowed { reach, fit })
    }

    /// Keeps one empty row at the end of the rows.
    fn even_rows(&mut self) {
        if self.rows.last().is_none_or(|row| !row.is_empty()) {
            self.rows.push(String::new());
        }
        while matches!(&self.rows[..], [.., a, b] if a.is_empty() && b.is_empty()) {
            self.rows.pop();
        }
    }
}

/// Why something was not put in, without the line it would have stood on:
/// it stands on none.
fn said(refused: &Refused) -> String {
    let said = refused.to_string();
    let line = match refused {
        Refused::Edit(EditError::Read(e)) => format!("line {}: ", e.line),
        _ => String::new(),
    };
    said.strip_prefix(&line).unwrap_or(&said).to_string()
}

/// The field a run of this kind names what it cuts in, when it may name a
/// statement of `(line, kind)` there.
fn cuts_in(takes: &Takes, line: Line, kind: &str) -> Option<&'static str> {
    let (field, names) = takes.target()?;
    (names.line == line && names.allows(Some(kind))).then_some(field)
}

/// The kinds of run that may cut in a statement of `(line, kind)`.
pub(crate) fn runs_for(line: Line, kind: &str) -> Vec<&'static Takes> {
    let fits = |takes: &&Takes| cuts_in(takes, line, kind).is_some();
    TAKES.iter().filter(fits).collect()
}

impl Adding {
    /// A statement nothing is said of yet, for a project with these.
    fn begin(entries: &[Entry]) -> Self {
        let kinds = addable(|line| entries.iter().any(|e| e.placed.line == line));
        Self {
            stage: Stage::Choosing {
                kinds,
                at: None,
                typed: String::new(),
            },
            seed: None,
            at: Part::Whole,
            lacking: Vec::new(),
            refused: None,
            give: Some((Part::Whole, false)),
            has: Arc::new(Mutex::new(None)),
        }
    }

    /// Begins a setup with these fields filled in, in the form that fills
    /// one in. Nothing where no kind of statement is a setup.
    fn begin_setup(given: Vec<(&'static str, String)>, entries: &[Entry]) -> Option<Self> {
        let takes = TAKES.iter().find(|takes| takes.line == Line::Setup)?;
        let seed = Seed {
            line: Line::Setup,
            kind: String::new(),
            target: String::new(),
            given,
        };
        let mut adding = Self {
            stage: Stage::Choosing {
                kinds: vec![takes],
                at: None,
                typed: String::new(),
            },
            seed: Some(seed),
            at: Part::Whole,
            lacking: Vec::new(),
            refused: None,
            give: None,
            has: Arc::new(Mutex::new(None)),
        };
        adding.fill(takes, entries);
        Some(adding)
    }

    /// Begins adding a run that cuts `seed`'s target. Jumps straight to
    /// the form when only one run kind fits, or `run` is given and fits,
    /// or narrows the kind picker to the compatible run kinds.
    fn begin_run_for(seed: Seed, run: Option<&'static Takes>, entries: &[Entry]) -> Option<Self> {
        let mut matching = runs_for(seed.line, &seed.kind);
        if let Some(run) = run {
            matching.retain(|takes| *takes == run);
        }
        match matching.as_slice() {
            [] => None,
            [takes] => {
                let mut adding = Self {
                    stage: Stage::Choosing {
                        kinds: vec![*takes],
                        at: None,
                        typed: String::new(),
                    },
                    seed: Some(seed),
                    at: Part::Whole,
                    lacking: Vec::new(),
                    refused: None,
                    give: None,
                    has: Arc::new(Mutex::new(None)),
                };
                adding.fill(takes, entries);
                if let Stage::Filling(form) = &mut adding.stage {
                    let first_empty = form
                        .parts()
                        .into_iter()
                        .find(|p| form.typed(*p).is_some_and(|s| s.trim().is_empty()))
                        .unwrap_or(Part::More);
                    adding.give(first_empty, true);
                }
                Some(adding)
            }
            several => Some(Self {
                stage: Stage::Choosing {
                    kinds: several.to_vec(),
                    at: Some(0),
                    typed: String::new(),
                },
                seed: Some(seed),
                at: Part::Whole,
                lacking: Vec::new(),
                refused: None,
                give: Some((Part::Whole, false)),
                has: Arc::new(Mutex::new(None)),
            }),
        }
    }

    /// True once, when a machine is being filled in and the machines'
    /// files beside the project are to be asked for.
    fn wants_files(&mut self) -> bool {
        match &mut self.stage {
            Stage::Filling(form) if form.names_file() && form.files.is_none() => {
                form.files = Some(Vec::new());
                true
            }
            _ => false,
        }
    }

    /// Takes in the machines' files beside the project, by their names.
    pub fn files(&mut self, files: Vec<String>) {
        if let Stage::Filling(form) = &mut self.stage {
            if form.names_file() {
                form.files = Some(files);
            }
        }
    }

    /// Takes in the work offsets of the machine the project names, to be
    /// offered for a setup's offset.
    fn know(&mut self, offsets: &[String]) {
        if let Stage::Filling(form) = &mut self.stage {
            if form.offsets != offsets {
                form.offsets = offsets.to_vec();
            }
        }
    }

    /// Takes in the name of a machine's file that now stands beside the
    /// project, as the machine's value.
    pub fn copied(&mut self, name: String) {
        let Stage::Filling(form) = &mut self.stage else {
            return;
        };
        if !form.names_file() {
            return;
        }
        let files = form.files.get_or_insert_with(Vec::new);
        if !files.contains(&name) {
            files.push(name.clone());
            files.sort();
        }
        self.typed(Part::Value, name);
        self.give(Part::Value, false);
    }

    /// Asks the project's reader which fields what is filled in needs and
    /// leaves no place for, once something filled in has changed. A field
    /// needed now comes in under `after`, the field that changed.
    fn ask(&mut self, project: Option<&Project>, after: Option<&'static str>) {
        if let (Stage::Filling(form), Some(project)) = (&mut self.stage, project) {
            form.ask(project, after);
            // What went is not lacking.
            let parts = form.parts();
            self.lacking.retain(|part| parts.contains(part));
        }
    }

    /// Gives a part the keyboard, with all it holds selected if `all`.
    fn give(&mut self, part: Part, all: bool) {
        self.at = part;
        self.give = Some((part, all));
    }

    fn parts(&self) -> Vec<Part> {
        match &self.stage {
            Stage::Choosing { .. } => vec![Part::Whole],
            Stage::Filling(form) => form.parts(),
            Stage::Kept(_) => Vec::new(),
        }
    }

    /// What has the keyboard, if anything here has.
    fn with_keyboard(&self) -> Option<Part> {
        let has = self.has.lock().ok()?.clone()?;
        self.parts().into_iter().find(|part| part.id() == has)
    }

    /// True while something here has the keyboard.
    pub fn typing(&self) -> bool {
        self.with_keyboard().is_some()
    }

    /// Takes in why it was not put in.
    pub fn refuse(&mut self, refused: &Refused) {
        let part = match (&mut self.stage, refused) {
            (Stage::Choosing { .. }, _) => Some(Part::Whole),
            (Stage::Filling(form), Refused::Edit(EditError::Read(e))) => form.place(&e.fault),
            (Stage::Filling(form), Refused::Unsound { fault, .. }) => {
                let field = field_of(&fault.why).and_then(|name| form.field(name));
                field.map(|field| Part::Field(field.name))
            }
            (Stage::Filling(_) | Stage::Kept(_), _) => None,
        };
        self.refuse_at(part, said(refused));
    }

    /// Says why what was filled in was not put in, where the fault names
    /// nothing of it.
    pub fn refuse_saying(&mut self, why: String) {
        self.refuse_at(None, why);
        self.give(self.at, false);
    }

    fn refuse_at(&mut self, part: Option<Part>, why: String) {
        self.refused = Some((part, why));
        if let Some(part) = part {
            self.give(part, false);
        }
    }

    /// What is to be done to the widgets before the next frame: the
    /// keyboard given to what is to have it, which is brought into sight,
    /// and what has it found out.
    pub fn operations(&mut self) -> Vec<Box<dyn Operation>> {
        if let Some(part) = self.with_keyboard().filter(|_| self.give.is_none()) {
            self.at = part;
        }
        let mut operations: Vec<Box<dyn Operation>> = Vec::new();
        if let Some((part, all)) = self.give.take() {
            operations.push(Box::new(focus(part.id())));
            if all {
                operations.push(Box::new(select_all(part.id())));
            }
            let within = || scrolled(Kind::Properties);
            let strip = Arc::new(Mutex::new(None));
            let find = lines::find(within(), part.around(), strip.clone());
            operations.push(Box::new(find));
            operations.push(Box::new(lines::reveal(within(), move |_| {
                strip.lock().ok().and_then(|strip| *strip)
            })));
        }
        if let Ok(mut has) = self.has.lock() {
            *has = None;
        }
        operations.push(Box::new(Has(self.has.clone())));
        operations
    }

    /// What a key pressed says, when it is said to something here.
    pub fn key(&self, key: &Key, modifiers: Modifiers) -> Option<Act> {
        let at = self.with_keyboard()?;
        match key.as_ref() {
            Key::Named(Named::Escape) => Some(Act::Abandon),
            Key::Named(Named::Tab) => Some(Act::Go {
                on: !modifiers.shift(),
            }),
            Key::Named(Named::ArrowDown) => Some(Act::Offer { on: true }),
            Key::Named(Named::ArrowUp) => Some(Act::Offer { on: false }),
            // A field that was brought in goes when there is nothing left
            // in it to take out.
            Key::Named(Named::Backspace) => match (&self.stage, at) {
                (Stage::Filling(form), Part::Field(name)) => {
                    let empty = form.typed(at).is_some_and(str::is_empty);
                    (empty && form.droppable(name)).then_some(Act::Drop(name))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Begins to fill in a statement of this kind.
    fn fill(&mut self, takes: &'static Takes, entries: &[Entry]) {
        let mut form = Form::of(takes, entries);
        self.refused = None;
        // A kind that is written neither with a bracket nor in quotes is
        // typed whole, from how it is begun.
        if !form.bracketed() && !form.begun().ends_with("\"\"") {
            self.typed(Part::Whole, form.begun());
            self.give(Part::Whole, false);
            return;
        }
        if let Some(seed) = &self.seed {
            let cut_in = cuts_in(takes, seed.line, &seed.kind);
            let given = cut_in.map(|field| (field, &seed.target));
            let besides = seed.given.iter().map(|(field, value)| (*field, value));
            for (name, value) in given.into_iter().chain(besides) {
                let field = form.bring(name).and_then(|part| form.typed_mut(part));
                if let Some(field) = field {
                    *field = value.clone();
                }
            }
        }
        let first = if self.seed.is_some() {
            form.parts()
                .into_iter()
                .find(|p| form.typed(*p).is_some_and(|s| s.trim().is_empty()))
                .or_else(|| form.parts().first().copied())
        } else {
            form.parts().first().copied()
        };
        self.stage = Stage::Filling(Box::new(form));
        self.give(first.unwrap_or(Part::More), true);
    }

    /// Goes to the next of the kinds, or fills in what is offered next
    /// after what is typed; or the one before it.
    fn offer(&mut self, on: bool, entries: &[Entry], project: Option<&Project>) {
        let part = self.at;
        let form = match &mut self.stage {
            Stage::Choosing { kinds, at, .. } => {
                let count = kinds.len();
                *at = match (*at, on) {
                    _ if count == 0 => None,
                    (Some(at), true) => Some((at + 1) % count),
                    (Some(at), false) => Some((at + count - 1) % count),
                    (None, true) => Some(0),
                    (None, false) => Some(count - 1),
                };
                return;
            }
            Stage::Filling(form) => form,
            Stage::Kept(_) => return,
        };
        let typed = form.typed(part).unwrap_or_default();
        let offers = form.offers(part, entries, project);
        if let Some(now) = stepped(typed, &offers, form.several(part), on) {
            self.typed(part, now);
            self.give(part, false);
        }
    }

    /// Takes in what is typed at a part now.
    fn typed(&mut self, part: Part, now: String) {
        match &mut self.stage {
            Stage::Choosing { typed, at, .. } => {
                *typed = now;
                *at = None;
            }
            Stage::Filling(form) => {
                if let Some(typed) = form.typed_mut(part) {
                    *typed = now;
                }
                if matches!(part, Part::Row(_)) {
                    form.even_rows();
                }
            }
            Stage::Kept(_) => {}
        }
        self.lacking.retain(|lacks| *lacks != part);
        // What is refused of one part is so until that part is changed,
        // and what is refused of none until anything is.
        self.refused
            .take_if(|(at, _)| at.is_none_or(|at| at == part));
    }

    /// Takes what is offered at a part into it, or out of it again when it
    /// may hold several and this is one of them.
    fn take(&mut self, part: Part, offer: String, entries: &[Entry], project: Option<&Project>) {
        let Stage::Filling(form) = &self.stage else {
            return;
        };
        let several = form.several(part);
        let offers = form.offers(part, entries, project);
        let now = taken(
            form.typed(part).unwrap_or_default(),
            &offer,
            &offers,
            several,
        );
        self.typed(part, now);
        self.give(part, false);
    }

    /// Brings in the field with this name, or the only one with this in
    /// its name.
    fn bring(&mut self, name: &str, entries: &[Entry]) {
        let Stage::Filling(form) = &mut self.stage else {
            return;
        };
        let offers = form.offers(Part::More, entries, None);
        let found = match &narrowed(&offers, name)[..] {
            [only] => Some(only.text.clone()),
            several => several
                .iter()
                .find(|offer| offer.text == name)
                .map(|offer| offer.text.clone()),
        };
        match found.and_then(|name| form.bring(&name)) {
            Some(part) => {
                form.more.clear();
                self.refused = None;
                self.give(part, true);
            }
            None => self.refuse_at(Some(Part::More), format!("there is no `{name}` here")),
        }
    }

    /// Fills in the fields a preset gives, each brought in where it is
    /// not yet, over what was typed there. The keyboard goes to the first
    /// thing left empty.
    fn preset(&mut self, fields: &[(&'static str, String)]) {
        let Stage::Filling(form) = &mut self.stage else {
            return;
        };
        let takes = form.takes;
        for (name, value) in fields {
            if !takes.needs.contains(name) && !takes.may.contains(name) {
                continue;
            }
            if form.field(name).is_none() {
                form.fields.push(Given::of(takes, name));
            }
            if let Some(typed) = form.typed_mut(Part::Field(name)) {
                value.clone_into(typed);
            }
        }
        let empty = |part: &Part| form.typed(*part).is_some_and(|said| said.trim().is_empty());
        let first = form.parts().into_iter().find(empty).unwrap_or(Part::More);
        self.lacking.clear();
        self.refused = None;
        self.give(first, true);
    }

    /// Chooses tools of the library to put in, in the place of whatever
    /// was being said, for `run` when they are asked for one.
    fn keep(&mut self, run: Option<Pointed>) {
        self.stage = Stage::Kept(Taking {
            chosen: Vec::new(),
            given: Ok(Vec::new()),
            run,
            unfit: Vec::new(),
        });
        self.seed = None;
        self.lacking.clear();
        self.refused = None;
        self.give = None;
    }

    /// Takes away a field that was brought in. The keyboard goes to the
    /// field over it.
    fn take_away(&mut self, name: &'static str) {
        let Stage::Filling(form) = &mut self.stage else {
            return;
        };
        let parts = form.parts();
        let at = parts.iter().position(|part| *part == Part::Field(name));
        form.fields.retain(|field| field.name != name);
        self.lacking.retain(|part| *part != Part::Field(name));
        self.refused = None;
        if let Some(over) = at.and_then(|at| parts.get(at.checked_sub(1)?)) {
            self.give(*over, false);
        }
    }

    /// The statement's text, when all it needs is filled in. Otherwise
    /// what is not is marked, and the keyboard given to the first.
    fn made(&mut self) -> Option<String> {
        let form = match &self.stage {
            Stage::Choosing { typed, .. } => {
                let typed = typed.trim();
                return (!typed.is_empty()).then(|| typed.to_string());
            }
            Stage::Filling(form) => form,
            Stage::Kept(_) => return None,
        };
        let lacking = form.lacking();
        if let Some(first) = lacking.first().copied() {
            let name = match first {
                Part::Field(name) => name,
                Part::Value => form.takes.line.word(),
                _ => NAME,
            };
            self.lacking = lacking;
            self.refuse_at(Some(first), format!("`{name}` is not given"));
            return None;
        }
        if let Some(crooked) = form.crooked() {
            self.refuse_at(Some(crooked), EditError::NotOneValue.to_string());
            return None;
        }
        Some(form.text())
    }
}

/// Asks the widgets which of them that is typed in has the keyboard.
struct Has(Arc<Mutex<Option<Id>>>);

impl Operation for Has {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            if let Ok(mut has) = self.0.lock() {
                *has = id.cloned();
            }
        }
    }
}

impl Window {
    /// Does something to the statement being put in.
    pub(crate) fn add(&mut self, act: Act) {
        if matches!(act, Act::Open) {
            if self.part().is_some() && self.adding.is_none() {
                self.edits.editing = None;
                self.retarget = None;
                self.adding = Some(Adding::begin(self.entries()));
                self.update(Message::Front(Kind::Properties));
            }
            return;
        }
        if let Act::RunFor {
            target,
            line,
            kind,
            given,
            run,
        } = act
        {
            let seed = Seed {
                line,
                kind,
                target,
                given,
            };
            if self.part().is_some() && self.adding.is_none() {
                if let Some(mut adding) = Adding::begin_run_for(seed, run, self.entries()) {
                    adding.ask(self.project(), None);
                    adding.know(self.offsets());
                    self.edits.editing = None;
                    self.retarget = None;
                    self.adding = Some(adding);
                    self.update(Message::Front(Kind::Properties));
                }
            }
            return;
        }
        if let Act::SetupFacing(statement) = act {
            let given = self.facing_fields(statement);
            if let (Some(given), None) = (given, &self.adding) {
                if let Some(mut adding) = Adding::begin_setup(given, self.entries()) {
                    adding.ask(self.project(), None);
                    adding.know(self.offsets());
                    self.edits.editing = None;
                    self.retarget = None;
                    self.facing = false;
                    self.adding = Some(adding);
                    self.update(Message::Front(Kind::Properties));
                }
            }
            return;
        }
        if matches!(act, Act::Kept) {
            if self.part().is_some() {
                let mut adding = self.adding.take();
                let run = self.tools_for(adding.as_ref());
                let adding = adding.get_or_insert_with(|| Adding::begin(self.entries()));
                adding.keep(run);
                self.edits.editing = None;
                self.retarget = None;
                self.adding = Some(adding.clone());
                self.retake();
                self.update(Message::Front(Kind::Properties));
            }
            return;
        }
        let Some(mut adding) = self.adding.take() else {
            return;
        };
        // What is filled in changes by these, and the project's reader is
        // asked again what it needs: once for each change, never for each
        // frame.
        let changes = match &act {
            Act::Typed(Part::Field(name), _) | Act::Take(Part::Field(name), _) => Some(Some(*name)),
            Act::Offer { .. } => match adding.at {
                Part::Field(name) => Some(Some(name)),
                _ => None,
            },
            Act::Kind(_) | Act::Enter(_) | Act::Drop(_) | Act::Preset(_) => Some(None),
            _ => None,
        };
        match act {
            Act::Open | Act::RunFor { .. } | Act::SetupFacing(_) | Act::Kept => {}
            Act::Pick(at) => {
                if let Stage::Kept(taking) = &mut adding.stage {
                    match taking.chosen.iter().position(|chosen| *chosen == at) {
                        Some(was) => drop(taking.chosen.remove(was)),
                        None => taking.chosen.push(at),
                    }
                    taking.given = self.given_tools(&taking.chosen);
                    taking.unfit = self.unfit_tools(taking);
                    adding.refused = None;
                }
            }
            Act::Preset(at) => match self.preset_fields(at) {
                Some(Ok(fields)) => adding.preset(&fields),
                Some(Err(why)) => adding.refuse_at(None, why),
                None => {}
            },
            Act::Machine(at) => self.put_machine(at, &adding),
            Act::Abandon => return,
            Act::Kind(takes) => adding.fill(takes, self.entries()),
            Act::Typed(part, typed) => adding.typed(part, typed),
            Act::Take(part, offer) => adding.take(part, offer, self.entries(), self.project()),
            Act::Bring(name) => adding.bring(name, self.entries()),
            Act::Drop(name) => adding.take_away(name),
            Act::Choose => {
                if let Some(folder) = self.folder() {
                    self.update(Message::File(Want::Machine(folder)));
                }
            }
            Act::Back => adding.give(adding.at, true),
            Act::Go { on } => {
                let parts = adding.parts();
                let count = parts.len();
                let next = match parts.iter().position(|part| *part == adding.at) {
                    Some(at) if on => (at + 1) % count,
                    Some(at) => (at + count - 1) % count,
                    None => 0,
                };
                adding.give(parts[next], true);
            }
            Act::Offer { on } => adding.offer(on, self.entries(), self.project()),
            Act::Enter(part) => self.enter(part, &mut adding),
            Act::Put => self.put(&mut adding),
        }
        if let Some(after) = changes {
            adding.ask(self.project(), after);
        }
        // The files a machine may name are listed off the thread that
        // draws.
        if adding.wants_files() {
            if let Some(folder) = self.folder() {
                self.update(Message::File(Want::Machines(folder)));
            }
        }
        adding.know(self.offsets());
        self.adding = Some(adding);
    }

    /// What Enter does at a part: where a kind is being chosen it chooses
    /// the one the arrows are on, where a field is named it brings it in,
    /// from a row it goes to the next, and anywhere else it puts the
    /// statement in.
    fn enter(&mut self, part: Part, adding: &mut Adding) {
        match (&adding.stage, part) {
            (Stage::Choosing { kinds, at, typed }, _) if typed.trim().is_empty() => {
                if let Some(takes) = at.and_then(|at| kinds.get(at).copied()) {
                    adding.fill(takes, self.entries());
                }
            }
            (Stage::Filling(form), Part::More) if !form.more.trim().is_empty() => {
                let name = form.more.trim().to_string();
                adding.bring(&name, self.entries());
            }
            (Stage::Filling(form), Part::Row(at)) if at + 1 < form.rows.len() => {
                adding.give(Part::Row(at + 1), true);
            }
            _ => self.put(adding),
        }
    }

    /// The statement each of the library's tools would be given to the
    /// project as, beside those `chosen`; or why none can be.
    fn given_tools(&self, chosen: &[usize]) -> Result<Vec<String>, String> {
        let Some(kept) = &self.kept else {
            return Ok(Vec::new());
        };
        if let Some(fault) = kept.fault() {
            return Err(fault);
        }
        match (kept.library(), self.project()) {
            (Some(library), Some(project)) => {
                library::tools_given(library, project, chosen).map_err(|e| e.to_string())
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Says again what each of the library's tools would be given as,
    /// while they are being chosen: the library or the project changed.
    pub(crate) fn retake(&mut self) {
        let Some(Stage::Kept(taking)) = self.adding.as_ref().map(|adding| &adding.stage) else {
            return;
        };
        let given = self.given_tools(&taking.chosen);
        let unfit = self.unfit_tools(&Taking {
            given: given.clone(),
            ..taking.clone()
        });
        if let Some(Stage::Kept(taking)) = self.adding.as_mut().map(|adding| &mut adding.stage) {
            taking.given = given;
            taking.unfit = unfit;
        }
    }

    /// The run the library's tools are asked for when they are opened:
    /// the one being filled in, or else the one chosen, where what it is
    /// pointed at is said.
    fn tools_for(&self, adding: Option<&Adding>) -> Option<Pointed> {
        type Says<'s> = &'s dyn Fn(&str) -> Option<String>;
        let of = |takes: &Takes, says: Says, named: Option<String>| {
            let (field, names) = takes.target()?;
            let targets = says(field).filter(|said| !said.trim().is_empty())?;
            Some(Pointed {
                kind: takes.kind?,
                line: names.line,
                targets,
                named,
            })
        };
        if let Some(Stage::Filling(form)) = adding.map(|adding| &adding.stage) {
            let says = |name: &str| Some(form.field(name)?.typed.clone());
            return of(form.takes, &says, None);
        }
        let entry = self.entry()?;
        let placed = &entry.placed;
        let says = |name: &str| {
            let field = placed.fields.iter().find(|field| field.name == name)?;
            Some(field.value.text.clone())
        };
        let named = entry.label.as_ref();
        let named = named.map(|label| format!("{} {label}", placed.line.word()));
        of(crate::edit::takes(placed)?, &says, named)
    }

    /// Why the run the library's tools are asked for may not take each,
    /// as [`Project::tool_fits`] says of it under the name the project
    /// would give it, said of the run by what the outline calls it where
    /// it is the project's: nothing for one it may take, and for every one
    /// where no run is asked for or what it is pointed at is not the
    /// project's.
    fn unfit_tools(&self, taking: &Taking) -> Vec<Option<String>> {
        let asked = || {
            let (run, given) = (taking.run.as_ref()?, taking.given.as_ref().ok()?);
            let (library, project) = (self.kept.as_ref()?.library()?, self.project()?);
            let target = pointed(project, run.line, &run.targets)?;
            let unfit = library.tools.iter().zip(given).map(|(tool, given)| {
                let mut named = tool.tool.clone();
                named.name = library::given_name(given).to_string();
                let why = project.tool_fits(run.kind, &target, &named).err()?;
                // Said of the run, as what is refused under a value is.
                Some(match &run.named {
                    Some(run) => format!("{run}: {why}"),
                    None => why.to_string(),
                })
            });
            Some(unfit.collect())
        };
        asked().unwrap_or_default()
    }

    /// The fields the library's preset at `at` gives, or why it gives
    /// none to this project.
    fn preset_fields(&self, at: usize) -> Option<Result<Vec<(&'static str, String)>, String>> {
        let library = self.library()?;
        let preset = library.presets.get(at)?;
        let fields = library.preset_fields(preset, self.project()?);
        Some(fields.map_err(|e| e.to_string()))
    }

    /// Puts in the library's machine at `at`, written as its file is from
    /// the project's folder.
    fn put_machine(&mut self, at: usize, adding: &Adding) {
        let Stage::Filling(form) = &adding.stage else {
            return;
        };
        let (Some(kept), Some(part)) = (&self.kept, self.part()) else {
            return;
        };
        let Some(machine) = kept.library().and_then(|l| l.machines.get(at)) else {
            return;
        };
        let new = Library::machine_text(machine, &kept.place, std::path::Path::new(&part.name));
        let after = under(form.takes, self.entries(), self.chosen);
        self.ask(
            self.held().map(str::to_string),
            Change::Insert { after, new },
        );
    }

    /// Asks for the library's tools chosen to be put in, as one change,
    /// under the project's last tool.
    fn put_kept(&mut self, adding: &mut Adding) {
        let Stage::Kept(taking) = &adding.stage else {
            return;
        };
        let given = match self.given_tools(&taking.chosen) {
            Ok(given) => given,
            Err(why) => return adding.refuse_at(None, why),
        };
        let new: Vec<String> = taking
            .chosen
            .iter()
            .filter_map(|at| given.get(*at).cloned())
            .collect();
        if new.is_empty() {
            return adding.refuse_at(None, NONE_CHOSEN.to_string());
        }
        let Some(tool) = TAKES.iter().find(|takes| takes.line == Line::Tool) else {
            return;
        };
        let after = under(tool, self.entries(), self.chosen);
        self.ask(
            self.held().map(str::to_string),
            Change::InsertAll { after, new },
        );
    }

    /// Asks for what is said to be put into the project.
    fn put(&mut self, adding: &mut Adding) {
        if matches!(adding.stage, Stage::Kept(_)) {
            return self.put_kept(adding);
        }
        let Some(new) = adding.made() else {
            return;
        };
        let after = match &adding.stage {
            Stage::Choosing { .. } | Stage::Kept(_) => self.chosen,
            Stage::Filling(form) => under(form.takes, self.entries(), self.chosen),
        };
        self.ask(
            self.held().map(str::to_string),
            Change::Insert { after, new },
        );
    }
}

/// What a statement's name goes by.
const NAME: &str = "name";

/// What is said when the library's tools are to be put in and none is
/// chosen.
const NONE_CHOSEN: &str = "no tool of the library is chosen";

/// What opens the library's tools to choose from.
/// The room the name the project would give a library's tool stands in.
const GIVEN: f32 = 30.0;

pub const FROM_LIBRARY: &str = "from library\u{2026}";

/// What the library's machines and tools stand beside.
const LIBRARY: &str = "library";

/// What the presets for a run stand beside.
const PRESETS: &str = "presets";

/// What is said where the library keeps no tools.
const NO_TOOLS: &str = "the library keeps no tools";

/// What stands where a field is named until something is typed.
const MAY: &str = "a field it may have";

/// What stands beside a field that is needed because of what another
/// field says.
const NEEDED: &str = "needed";

/// What is said of where a statement is put in: what it is to stand under.
fn place(entry: &Entry) -> String {
    let placed = &entry.placed;
    let said = placed.value.as_ref().or(placed.kind.as_ref());
    let said = said.map(|said| said.text.as_str());
    let label = entry.label.as_deref().or(said).unwrap_or_default();
    format!("under {} {label}", placed.line.word())
}

/// The width of a pane under which what is typed stands below its name and
/// not beside it.
const NARROW: f32 = 190.0;

/// A name, and beside it what goes by it, or in a narrow pane below it.
/// What goes by it has the same place in either.
fn named<'a>(
    name: &'a str,
    what: Element<'a, Message>,
    narrow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let name = text(name).color(palette.quiet).wrapping(Wrapping::None);
    if narrow {
        column![name, what].spacing(2).into()
    } else {
        row![name.width(NAMES), what].spacing(BESIDE).into()
    }
}

/// Words as small as what stands at the window's foot.
fn small<'a>(word: String) -> text::Text<'a, iced::Theme, iced::Renderer> {
    text(word).size(STATUS).wrapping(Wrapping::None)
}

/// The statement being put in, in the place of the properties: the kinds
/// there are to choose from, or the fields of the one chosen, and under
/// them what puts it in. `chosen` is the statement chosen in the outline.
pub fn view<'a>(adding: &'a Adding, around: Around<'a>, palette: Palette) -> Element<'a, Message> {
    responsive(move |size| within(adding, around, size.width < NARROW, palette)).into()
}

/// The statement being put in, in a pane that is narrow or not.
fn within<'a>(
    adding: &'a Adding,
    around: Around<'a>,
    narrow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let Around {
        entries, chosen, ..
    } = around;
    let (rows, stands) = match &adding.stage {
        Stage::Choosing { kinds, at, typed } => {
            (choosing(adding, kinds, *at, typed, narrow, palette), chosen)
        }
        Stage::Filling(form) => (
            filling(adding, form, around, narrow, palette),
            under(form.takes, entries, chosen),
        ),
        Stage::Kept(taking) => {
            let tool = TAKES.iter().find(|takes| takes.line == Line::Tool);
            let stands = tool.and_then(|tool| under(tool, entries, chosen));
            (keeping(taking, around.kept, narrow, palette), stands)
        }
    };
    let contents = scrollable(rows)
        .id(scrolled(Kind::Properties))
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill);
    let does = |word: &str, act: Act| {
        button(small(word.to_string()))
            .on_press(Message::Add(act))
            .padding([2, 8])
            .style(move |_, status| palette.small(true, status))
    };
    let stands = stands.and_then(|at| entries.get(at)).map(place);
    let stands = small(stands.unwrap_or_default()).color(palette.quiet);
    let foot = row![
        does("add", Act::Put),
        does("cancel", Act::Abandon),
        container(stands).width(Fill).clip(true),
    ]
    .spacing(4)
    .align_y(Center);
    // Why it was refused, when the fault names nothing that is typed.
    let refused = adding.refused.as_ref().filter(|(at, _)| at.is_none());
    let refused = refused.map(|(_, why)| properties::kept(why, palette));
    column![contents].push(refused).push(foot).spacing(8).into()
}

/// What is typed at a part, and why that was refused, if it was. What
/// is typed is quiet when `quiet`.
fn typed<'a>(
    adding: &'a Adding,
    part: Part,
    held: &'a str,
    hint: &'a str,
    quiet: bool,
    palette: Palette,
) -> (Element<'a, Message>, Option<Element<'a, Message>>) {
    let refused = adding.refused.as_ref();
    let refused = refused.filter(|(at, _)| *at == Some(part));
    let wrong = refused.is_some() || adding.lacking.contains(&part);
    let input = text_input(hint, held)
        .id(part.id())
        .on_input(move |typed| Message::Add(Act::Typed(part, typed)))
        .on_submit(Message::Add(Act::Enter(part)))
        .padding([1.0, INSET])
        .width(Fill)
        .style(move |_, status| {
            let style = palette.input(wrong, status);
            match quiet {
                true => text_input::Style {
                    value: palette.quiet,
                    ..style
                },
                false => style,
            }
        });
    let why = refused.map(|(_, why)| properties::kept(why, palette));
    (input.into(), why)
}

/// The kinds of statement there are, to press, and under them where one is
/// typed whole. `at` is the one the arrow keys are on.
fn choosing<'a>(
    adding: &'a Adding,
    kinds: &[&'static Takes],
    at: Option<usize>,
    held: &'a str,
    narrow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let mut rows = column![].spacing(6);
    let all: Vec<(usize, &'static Takes)> = kinds.iter().copied().enumerate().collect();
    for kinds in all.chunk_by(|(_, a), (_, b)| a.line == b.line) {
        let mut offered = row![].spacing(4);
        for (nth, takes) in kinds.iter().copied() {
            let on = at == Some(nth);
            offered = offered.push(
                button(text(takes.kind.unwrap_or(PUT)).wrapping(Wrapping::None))
                    .on_press(Message::Add(Act::Kind(takes)))
                    .padding([1, 8])
                    .style(move |_, status| palette.switch(on, status)),
            );
        }
        let word = kinds.first().map_or("", |(_, takes)| takes.line.word());
        let offered = offered.wrap().vertical_spacing(4);
        rows = rows.push(named(word, offered.into(), narrow, palette));
    }
    let (input, why) = typed(adding, Part::Whole, held, "a statement", false, palette);
    let whole = column![input].push(why).spacing(4);
    rows.push(container(whole).id(Part::Whole.around())).into()
}

/// The fields of a statement, each to be filled in. Each stands in a place
/// of its own with what is said and offered under it, so that what has the
/// keyboard keeps it when they come and go.
fn filling<'a>(
    adding: &'a Adding,
    form: &'a Form,
    around: Around<'a>,
    narrow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let entries = around.entries;
    let takes = form.takes;
    let kind = text(takes.kind.unwrap_or_default()).font(crate::STRONG);
    let kind = container(kind).padding([0.0, if narrow { 0.0 } else { INSET }]);
    let mut rows = column![named(takes.line.word(), kind.into(), narrow, palette)].spacing(6);
    rows = rows.push(shelved(form, around, narrow, palette));
    for part in form.parts() {
        let field = match part {
            Part::Field(name) => form.field(name),
            _ => None,
        };
        let name = match part {
            Part::Name => NAME,
            Part::Value => takes.line.word(),
            Part::Field(name) => name,
            Part::More => PUT,
            Part::Row(_) | Part::Whole => "",
        };
        let hint = match (part, field) {
            (_, Some(field)) => &field.hint,
            (Part::Row(0), _) => properties::ROW,
            (Part::More, _) => MAY,
            _ => "",
        };
        let held = form.typed(part).unwrap_or_default();
        // What is filled in where nothing else leaves it a place is quiet,
        // and is refused if it is put in.
        let quiet = field.is_some_and(|field| form.unplaced(field.name));
        let (input, why) = typed(adding, part, held, hint, quiet, palette);
        let mut line = row![input].spacing(BESIDE).align_y(Center);
        match field {
            // A field needed because of what another says stays while it
            // is, and says so where what takes it away would stand.
            Some(field) if form.needed(field.name) => {
                let needed = text(NEEDED).color(palette.quiet).wrapping(Wrapping::None);
                line = line.push(container(needed).padding([0, 6]));
            }
            Some(field) if form.droppable(field.name) => {
                line = line.push(
                    button(text(TAKE).wrapping(Wrapping::None))
                        .on_press(Message::Add(Act::Drop(field.name)))
                        .padding([0, 6])
                        .style(move |_, status| palette.aside(status)),
                );
            }
            _ => {}
        }
        let offered = (adding.at == part)
            .then(|| offered(form, part, entries, around.project, palette))
            .flatten();
        let what = column![line].push(why).spacing(3);
        let what = crate::beneath::beneath(what, offered, palette);
        let line = named(name, what, narrow, palette);
        rows = rows.push(container(line).id(part.around()));
    }
    rows.into()
}

/// What the library keeps for the statement being filled in, to press:
/// for a machine the library's machines, for a tool what opens its tools,
/// and for a run the presets that fit it, with the tool named once the
/// project declares it. A library that does not read says why, quietly.
fn shelved<'a>(
    form: &Form,
    around: Around<'a>,
    narrow: bool,
    palette: Palette,
) -> Option<Element<'a, Message>> {
    let kept = around.kept?;
    let quiet = |said: String| {
        small(said)
            .color(palette.quiet)
            .wrapping(Wrapping::WordOrGlyph)
    };
    let chip = |said: Element<'a, Message>, act: Act| {
        button(said)
            .on_press(Message::Add(act))
            .padding([1, 6])
            .style(move |_, status| palette.switch(false, status))
    };
    let fault = kept.fault();
    let (word, what): (&str, Element<'a, Message>) = match form.takes.line {
        Line::Machine => {
            let what = match fault {
                Some(fault) => quiet(fault).into(),
                None => {
                    let machines = &kept.library()?.machines;
                    if machines.is_empty() {
                        return None;
                    }
                    let mut line = row![].spacing(4).align_y(Center);
                    for (at, machine) in machines.iter().enumerate() {
                        let said = row![
                            small(machine.name.clone()),
                            small(machine.file.clone()).color(palette.quiet)
                        ]
                        .spacing(5);
                        line = line.push(chip(said.into(), Act::Machine(at)));
                    }
                    line.wrap().vertical_spacing(4).into()
                }
            };
            (LIBRARY, what)
        }
        Line::Tool => (
            LIBRARY,
            chip(small(FROM_LIBRARY.to_string()).into(), Act::Kept).into(),
        ),
        Line::Run => {
            let run = form.takes.kind?;
            let what = match (fault, kept.library()) {
                (Some(fault), _) => quiet(fault).into(),
                (None, library) => presets(form, run, library, around.project, palette),
            };
            (PRESETS, what)
        }
        _ => return None,
    };
    // What the library holds that was not read is said under what it
    // offers.
    let what = match kept.unread_said(palette) {
        Some(unread) => column![what, unread].spacing(4).into(),
        None => what,
    };
    Some(named(word, what, narrow, palette))
}

/// The presets of the library that fit a run of the kind `run` being
/// filled in, by their places in it: those for its tool once the project
/// declares the tool it names, and every one for the kind until then;
/// and the tool, when it is declared.
fn fits<'a>(
    form: &'a Form,
    run: &str,
    library: Option<&Library>,
    project: Option<&Project>,
) -> (Option<&'a str>, Vec<usize>) {
    let named = form.field("tool").map(|tool| tool.typed.trim());
    let tool = named.and_then(|named| {
        let tool = project?.tools.iter().find(|tool| tool.name == named)?;
        Some((named, tool.tool.clone()))
    });
    let Some(library) = library else {
        return (tool.map(|(named, _)| named), Vec::new());
    };
    let fit = match &tool {
        Some((_, tool)) => library.presets_for(run, tool),
        None => library.presets.iter().filter(|p| p.run == run).collect(),
    };
    let places = library.presets.iter().enumerate();
    let places = places.filter(|(_, preset)| fit.iter().any(|fits| std::ptr::eq(*fits, *preset)));
    (
        tool.map(|(named, _)| named),
        places.map(|(at, _)| at).collect(),
    )
}

/// The presets of the library for a run of the kind `run` being filled in,
/// to press, as [`fits`] says. Where none fits, says so.
fn presets<'a>(
    form: &Form,
    run: &'static str,
    library: Option<&'a Library>,
    project: Option<&Project>,
    palette: Palette,
) -> Element<'a, Message> {
    let (tool, fits) = fits(form, run, library, project);
    let fits: Vec<(usize, &bedev_project::Preset)> = fits
        .into_iter()
        .filter_map(|at| Some((at, library?.presets.get(at)?)))
        .collect();
    if fits.is_empty() {
        let with = tool.map(|named| format!(" with {named}"));
        let said = format!(
            "the library keeps none for a {run} run{}",
            with.unwrap_or_default()
        );
        return small(said)
            .color(palette.quiet)
            .wrapping(Wrapping::WordOrGlyph)
            .into();
    }
    let mut line = row![].spacing(4).align_y(Center);
    for (at, preset) in fits {
        let mut said = row![small(preset.name.clone())].spacing(5);
        if let Some(material) = &preset.material {
            said = said.push(small(material.clone()).color(palette.quiet));
        }
        line = line.push(
            button(said)
                .on_press(Message::Add(Act::Preset(at)))
                .padding([1, 6])
                .style(move |_, status| palette.switch(false, status)),
        );
    }
    line.wrap().vertical_spacing(4).into()
}

/// The library's tools, each to press to choose it to be put in or no
/// longer: once it is chosen the name the project would give it, what
/// it is, said so that it is told from the library's others, and what
/// the library notes of it. A library that does not read, or keeps
/// no tools, says so.
fn keeping<'a>(
    taking: &'a Taking,
    kept: Option<&'a Kept>,
    narrow: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let quiet = |said: String| {
        text(said)
            .color(palette.quiet)
            .wrapping(Wrapping::WordOrGlyph)
    };
    let kind = text(LIBRARY).font(crate::STRONG);
    let kind = container(kind).padding([0.0, if narrow { 0.0 } else { INSET }]);
    let mut rows = column![named(Line::Tool.word(), kind.into(), narrow, palette)].spacing(6);
    // What the library holds that was not read is said over its tools,
    // where it is seen however many there are.
    rows = rows.push(kept.and_then(|kept| kept.unread_said(palette)));
    let library = kept.and_then(Kept::library).filter(|l| !l.tools.is_empty());
    match (kept.and_then(Kept::fault), &taking.given, library) {
        (Some(fault), ..) => rows = rows.push(quiet(fault)),
        (None, Err(why), _) => rows = rows.push(quiet(why.clone())),
        (None, Ok(given), Some(library)) => {
            for (at, tool) in library.tools.iter().enumerate() {
                let on = taking.chosen.contains(&at);
                // The name the project would give a tool is said of those
                // chosen: one not chosen has none of its own yet, for
                // each would be given the same.
                let name = given.get(at).filter(|_| on);
                let name = name.map_or("", |given| library::given_name(given));
                let mut line = row![
                    text(name.to_string())
                        .font(crate::STRONG)
                        .width(GIVEN)
                        .wrapping(Wrapping::None),
                    text(library::tool_told(library, at)).wrapping(Wrapping::None),
                ]
                .spacing(8)
                .align_y(Center);
                if let Some(note) = &tool.note {
                    line = line.push(
                        container(quiet(note.clone()).wrapping(Wrapping::None))
                            .width(Fill)
                            .clip(true),
                    );
                }
                // A tool the run asked for may not take says why under
                // what it is, and may be put in all the same.
                let unfit = taking.unfit.get(at).and_then(Option::as_ref);
                let line: Element<'a, Message> = match unfit {
                    Some(why) => column![line, quiet(why.clone()).size(STATUS)]
                        .spacing(2)
                        .into(),
                    None => line.into(),
                };
                rows = rows.push(
                    button(line)
                        .on_press(Message::Add(Act::Pick(at)))
                        .padding([3, 8])
                        .width(Fill)
                        .clip(true)
                        .style(move |_, status| palette.switch(on, status)),
                );
            }
        }
        (None, Ok(_), None) => rows = rows.push(quiet(NO_TOOLS.to_string())),
    }
    rows.into()
}

/// What is offered for a part, to press: nothing when there is nothing to
/// offer. A field that names something of which the project has none says
/// so. A machine is offered the files beside the project, and what picks
/// another.
fn offered<'a>(
    form: &'a Form,
    part: Part,
    entries: &'a [Entry],
    project: Option<&Project>,
    palette: Palette,
) -> Option<Element<'a, Message>> {
    let (narrowed, how) = form.narrowed(part, entries, project);
    let offers = match part {
        Part::Field(_) => narrowed,
        _ => form.offers(part, entries, project),
    };
    let field = match part {
        Part::Field(name) => form.field(name),
        _ => None,
    };
    let chooses = (part == Part::Value && form.names_file()).then_some(Message::Add(Act::Choose));
    let offering = Offering {
        reach: how.reach,
        fit: how.fit,
        offers: &offers,
        typed: form.typed(part).unwrap_or_default(),
        several: form.several(part),
        used: field.is_some_and(|field| said_used(field.holds, &form.offsets)),
        names: field.and_then(Given::names).copied(),
        chooses,
    };
    let act = |offer: &Offer| {
        let brings = form
            .may()
            .find(|may| part == Part::More && *may == offer.text);
        Message::Add(match brings {
            Some(name) => Act::Bring(name),
            None => Act::Take(part, offer.text.clone()),
        })
    };
    offering.view(act, palette)
}

/// What is offered for a value being typed, to be shown under it.
pub(crate) struct Offering<'o, 't> {
    pub offers: &'o [Offer],
    /// What is typed there now, which narrows what is shown.
    pub typed: &'t str,
    /// True when the value may name several things.
    pub several: bool,
    /// True when what is offered is what other statements have there.
    pub used: bool,
    /// What the value names, when it names something.
    pub names: Option<Names>,
    /// What picks a machine's file from elsewhere, when one may be.
    pub chooses: Option<Message>,
    /// For setups offered to a run, narrowed to those that reach what it
    /// is pointed at: whether there were setups and none reaches, which
    /// is said. Nothing for anything else offered.
    pub reach: Option<bool>,
    /// For tools offered to a run, narrowed to those it may take: why it
    /// may not take the first, where there were tools and it may take
    /// none, which is said. Nothing for anything else offered.
    pub fit: Option<Option<String>>,
}

impl Offering<'_, '_> {
    /// What is offered, to press, each pressed saying what `act` gives
    /// for it; the one typed, or with several each named, is lit. Nothing
    /// when there is nothing to offer, but for a value that names
    /// something of which the project has none, which says so.
    pub fn view<'a>(
        &self,
        act: impl Fn(&Offer) -> Message,
        palette: Palette,
    ) -> Option<Element<'a, Message>> {
        let quiet = |word: String| small(word).color(palette.quiet);
        let (typed, several) = (self.typed, self.several);
        if self.reach == Some(true) {
            return Some(quiet(crate::facts::NO_SETUP_FOR_RUN.to_string()).into());
        }
        if let Some(Some(why)) = &self.fit {
            let why = quiet(why.clone()).wrapping(Wrapping::WordOrGlyph);
            return Some(why.into());
        }
        if self.offers.is_empty() && self.chooses.is_none() {
            let names = self.names?;
            // One kind is worth naming, and all there are is not.
            let kind = match names.kinds()[..] {
                [kind] => format!(" {kind}"),
                _ => String::new(),
            };
            let said = format!("no {}{kind} is declared", names.line.word());
            return Some(quiet(said).into());
        }
        let word = if several { last_word(typed).1 } else { typed };
        let on = |offer: &Offer| {
            let mut named = typed.split_whitespace();
            (several && named.any(|named| named == offer.text)) || typed.trim() == offer.text
        };
        let mut shown = narrowed(self.offers, word);
        // A setup typed that does not reach, or a tool the run may not
        // take, is none of those offered, and all that are, are.
        if shown.is_empty() && (self.reach.is_some() || self.fit.is_some()) {
            shown = self.offers.iter().collect();
        }
        if shown.is_empty() && self.chooses.is_none() {
            return None;
        }
        let mut line = row![].spacing(4).align_y(Center);
        // The values other statements have are said to be theirs.
        if self.used {
            line = line.push(quiet("used".to_string()));
        }
        let choice = |said: Element<'a, Message>, message: Message, on: bool| {
            button(said)
                .on_press(message)
                .padding([1, 6])
                .style(move |_, status| palette.switch(on, status))
        };
        for offer in shown.iter().take(MOST) {
            let mut said = row![small(offer.text.clone())].spacing(5);
            if let Some(beside) = &offer.beside {
                said = said.push(quiet(beside.clone()));
            }
            line = line.push(choice(said.into(), act(offer), on(offer)));
        }
        if shown.len() > MOST {
            line = line.push(quiet(format!("{} more", shown.len() - MOST)));
        }
        if let Some(chooses) = &self.chooses {
            let said = small(CHOOSE.to_string()).into();
            line = line.push(choice(said, chooses.clone(), false));
        }
        Some(line.wrap().vertical_spacing(4).into())
    }
}

#[cfg(test)]
pub(crate) mod tests;
