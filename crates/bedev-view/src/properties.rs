//! The properties: what one statement says, one row to a value, each as it
//! is written. A value is pressed to type over it, a field or a row is
//! taken out by the mark that shows beside it under the cursor, and one is
//! put in where a `+` stands. Under them stands what checking says of a
//! run, each thing pressed to be shown where it is.

use bedev_machine::{Carried, Joint, Machine};
use bedev_math::P3;
use bedev_project::{Line, Names, Placed, Project, RunReport, Takes, TurnTouch, TAKES};
use bedev_verify::{Air, Finding, Worst};
use iced::advanced::widget::Id;
use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, hover, row, scrollable, space, stack, text, text_input, Column,
};
use iced::{Center, Element, Fill, Font, Length};

use crate::adding;
use crate::beneath::beneath;
use crate::edit::{self, Act, Editing, Spot};
use crate::facts;
use crate::kit::STATUS;
use crate::outline::{self, Entry};
use crate::palette::Palette;
use crate::play;
use crate::program::NoProgram;
use crate::report::{self, Mark};
use crate::words;
use crate::Message;

/// An active run retarget: the next compatible surface picked in the 3D view
/// or outline replaces `field` on `run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retarget {
    pub run: usize,
    pub field: &'static str,
    /// What the field may name.
    pub names: Names,
}

impl Retarget {
    /// True when `entry` is a statement the field may name.
    pub fn accepts(self, entry: &Entry) -> bool {
        may_name(self.names, &entry.placed)
    }
}

/// True when a field that names these may name this statement.
fn may_name(names: Names, placed: &Placed) -> bool {
    let kind = placed.kind.as_ref().map(|k| k.text.as_str());
    placed.line == names.line && names.allows(kind)
}

/// True when a run may name this statement as what it cuts in.
pub fn cut_by_runs(placed: &Placed) -> bool {
    let mut targets = TAKES.iter().filter_map(Takes::target);
    targets.any(|(_, names)| may_name(names, placed))
}

/// Inputs to [`view`].
pub struct Context<'a> {
    pub entries: &'a [Entry],
    /// What the project's reader made of the text the entries are of.
    pub project: Option<&'a Project>,
    pub chosen: Option<(usize, &'a Entry)>,
    pub machine: Option<&'a Machine>,
    pub machine_err: Option<&'a NoProgram>,
    pub retarget: Option<Retarget>,
    pub editing: Option<&'a Editing>,
    pub refused: Option<&'a (Spot, String)>,
    pub checked: Option<&'a RunReport>,
    /// Where the turns of the part that are the chosen run's take a
    /// tool into a fixture.
    pub turns: Vec<TurnTouch>,
    /// How much of the chosen run's cutting meets no material, for a
    /// run that is planned: nothing in it while that is not measured.
    pub air: Option<Option<&'a Air>>,
    pub marked: Option<P3>,
    /// What stands about the library: what saves the statement to it.
    pub shelf: Option<Element<'a, Message>>,
    pub palette: Palette,
}

/// Target surface(s) or hole circle(s) referenced by a run statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunTarget {
    /// The field the run names what it cuts in.
    pub field: &'static str,
    /// What that field may name.
    pub may: Names,
    /// True when it names one thing, which may be named anew by picking.
    pub retargetable: bool,
    /// What it names.
    pub names: Vec<String>,
}

/// Extracts the target field and referenced names of a run statement.
pub fn run_target(entry: &Entry) -> Option<RunTarget> {
    let placed = &entry.placed;
    let kind = placed.kind.as_ref().map(|k| k.text.as_str());
    let mut kinds = TAKES.iter();
    let takes = kinds.find(|t| t.line == placed.line && t.kind == kind)?;
    let (field, may) = takes.target()?;
    let held = placed.fields.iter().find(|f| f.name == field);
    let names = held
        .map_or("", |f| f.value.text.as_str())
        .split_whitespace();
    Some(RunTarget {
        field,
        may,
        retargetable: !may.several,
        names: names.map(str::to_string).collect(),
    })
}

/// Indices of every run statement in `entries` that targets `target` (a
/// surface or a `Circle` curve).
pub fn runs_targeting(entries: &[Entry], target: &Entry) -> Vec<usize> {
    let Some(name) = target.placed.name.as_deref() else {
        return Vec::new();
    };
    entries
        .iter()
        .enumerate()
        .filter_map(|(at, entry)| {
            let rt = run_target(entry)?;
            if may_name(rt.may, &target.placed) && rt.names.iter().any(|n| n == name) {
                Some(at)
            } else {
                None
            }
        })
        .collect()
}

/// Optional fields a statement may take that are not yet written on it,
/// and that what it says leaves a place for, as `project`'s reader says.
pub fn optional_fields(placed: &Placed, project: Option<&Project>) -> Vec<&'static str> {
    let kind = placed.kind.as_ref().map(|k| k.text.as_str());
    let Some(takes) = TAKES
        .iter()
        .find(|t| t.line == placed.line && t.kind == kind)
    else {
        return Vec::new();
    };
    let given: Vec<(&str, &str)> = placed
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.text.as_str()))
        .collect();
    let refused = project.map_or_else(Vec::new, |project| takes.refuses_given(project, &given));
    takes
        .may
        .iter()
        .copied()
        .filter(|name| !placed.fields.iter().any(|f| f.name == *name))
        .filter(|name| !refused.contains(name))
        .collect()
}

/// Fractional position of machine zero (`0`) along `[min, max]`, or `None`
/// when `0` lies outside the joint's travel.
pub fn zero_position(min: f64, max: f64) -> Option<f32> {
    let span = max - min;
    if span <= 0.0 || min > 0.0 || max < 0.0 {
        return None;
    }
    Some((-min / span).clamp(0.0, 1.0) as f32)
}

/// True when `entries` holds at least one compatible surface other than the
/// run's current target.
pub fn has_retarget_alternative(entries: &[Entry], target: &RunTarget) -> bool {
    if !target.retargetable {
        return false;
    }
    let current = target.names.first().map(String::as_str);
    entries
        .iter()
        .any(|e| may_name(target.may, &e.placed) && e.placed.name.as_deref() != current)
}

/// Horizontal stroke bar showing `[min, max]` with a crisp tick mark at
/// machine zero (`0`) wherever zero falls along the travel.
fn stroke_bar<'a>(
    min: f64,
    max: f64,
    unit: &'static str,
    palette: Palette,
) -> Element<'a, Message> {
    let min_label = text(format!("{min:.0}{unit}"))
        .size(STATUS)
        .font(Font::MONOSPACE)
        .color(palette.quiet)
        .wrapping(Wrapping::None);
    let max_label = text(format!("{max:.0}{unit}"))
        .size(STATUS)
        .font(Font::MONOSPACE)
        .color(palette.quiet)
        .wrapping(Wrapping::None);
    let rail = container(space::horizontal().height(4))
        .width(Fill)
        .style(move |_| container::Style {
            background: Some(palette.edge.into()),
            border: iced::border::rounded(2),
            ..container::Style::default()
        });
    let track: Element<'a, Message> = match zero_position(min, max) {
        Some(frac) => {
            let left = (frac * 1000.0).round() as u16;
            let right = 1000u16.saturating_sub(left);
            let tick = container(space::horizontal().width(3).height(10)).style(move |_| {
                container::Style {
                    background: Some(palette.accent.into()),
                    border: iced::border::rounded(1),
                    ..container::Style::default()
                }
            });
            let mut marker = row![].width(Fill).align_y(Center);
            if left > 0 {
                marker = marker.push(space::horizontal().width(Length::FillPortion(left)));
            }
            marker = marker.push(tick);
            if right > 0 {
                marker = marker.push(space::horizontal().width(Length::FillPortion(right)));
            }
            stack![container(rail).height(10).align_y(Center), marker].into()
        }
        None => container(rail).height(10).align_y(Center).into(),
    };
    row![min_label, track, max_label]
        .spacing(6)
        .align_y(Center)
        .into()
}

/// What checking found, to press: it is shown where it is in the 3D view,
/// and the run is looked at from the step it happened on.
fn found<'a>(
    said: String,
    mark: Mark,
    marked: Option<P3>,
    palette: Palette,
) -> Element<'a, Message> {
    let is_marked = mark.at.is_some() && mark.at == marked;
    button(text(said).wrapping(Wrapping::WordOrGlyph))
        .on_press(Message::Mark(mark))
        .padding([4, 8])
        .width(Fill)
        .style(move |_, status| palette.found(is_marked, status))
        .into()
}

/// The most of something a run put in the cut, to press: the run is
/// looked at from the step it happened on.
fn worst<'a>(
    name: &'a str,
    worst: Worst,
    statement: usize,
    palette: Palette,
) -> Element<'a, Message> {
    let mark = Mark {
        statement: Some(statement),
        step: Some(worst.step),
        at: None,
    };
    let said = report::worst(&worst);
    row![
        text(name)
            .color(palette.quiet)
            .width(NAMES)
            .wrapping(Wrapping::None),
        button(text(said).wrapping(Wrapping::Word))
            .on_press(Message::Mark(mark))
            .padding([0.0, INSET])
            .width(Fill)
            .clip(true)
            .style(move |_, status| palette.value(status)),
    ]
    .spacing(BESIDE)
    .into()
}

/// How wide the column of the values' names is.
pub const NAMES: f32 = 84.0;

/// How far a value's letters stand inside what is pressed to type over it.
pub const INSET: f32 = 4.0;

/// The gap between a value's name and what is pressed to type over it.
pub const BESIDE: f32 = 8.0 - INSET;

/// True when a written field value looks numeric (number, signed coordinate,
/// or space-separated numbers) so it aligns crisply in monospace.
fn looks_numeric(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    trimmed.split_whitespace().all(|tok| {
        tok.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+' || c == '.')
            && tok.chars().any(|c| c.is_ascii_digit())
    })
}

/// A value at a spot: as it is written, to press; or, when it is the one
/// typed over, what is typed, with why that was refused under it.
fn written<'a>(
    value: &'a str,
    spot: Spot,
    editing: Option<&'a Editing>,
    palette: Palette,
) -> Element<'a, Message> {
    let Some(editing) = editing.filter(|editing| editing.spot == spot) else {
        // A value is broken between its words, and a pane too narrow for a
        // word cuts it off.
        let mut shown = text(value).wrapping(Wrapping::Word);
        if looks_numeric(value) {
            shown = shown.font(Font::MONOSPACE);
        }
        return button(shown)
            .on_press(Message::Edit(Act::Open(spot)))
            .padding([0.0, INSET])
            .width(Fill)
            .clip(true)
            .style(move |_, status| palette.value(status))
            .into();
    };
    typing(editing, "", palette)
}

/// A small mark that is pressed to put something in or take something
/// out.
fn aside<'a>(word: &'a str, act: Act, palette: Palette) -> Element<'a, Message> {
    button(text(word).wrapping(Wrapping::None))
        .on_press(Message::Edit(act))
        .padding([0, 6])
        .style(move |_, status| palette.aside(status))
        .into()
}

/// A row with marks that show at its right while the cursor is on it.
fn with_marks<'a>(
    line: Element<'a, Message>,
    marks: Vec<Element<'a, Message>>,
    palette: Palette,
) -> Element<'a, Message> {
    let marks = container(row(marks).spacing(2)).style(move |_| palette.over());
    hover(line, container(marks).width(Fill).align_x(iced::Right))
}

/// Why what is typed at a value, or the value's going, was refused, under
/// it.
pub fn kept<'a>(why: &'a str, palette: Palette) -> Element<'a, Message> {
    let why = text(why)
        .color(palette.fault)
        .wrapping(Wrapping::WordOrGlyph);
    container(why).id(refusal()).into()
}

/// The name why something was refused goes by among the widgets. No more
/// than one thing is refused at a time.
pub fn refusal() -> Id {
    Id::new("refusal")
}

/// What is offered at the value of `editing` at `at`, to press, while it
/// has the keyboard or last had it.
fn offered<'a>(editing: &'a Editing, at: usize, palette: Palette) -> Option<Element<'a, Message>> {
    if editing.typing_at() != at {
        return None;
    }
    let offered = editing.offered.get(at)?.as_ref()?;
    let typed = match editing.names().is_empty() {
        true => editing.typed.as_str(),
        false => editing.values.get(at)?.as_str(),
    };
    let take = |offer: &adding::Offer| Message::Edit(Act::Take(offer.text.clone()));
    offered.offering(typed).view(take, palette)
}

/// What is being typed, with why it was refused under it and what is
/// offered for it. `hint` stands there until something is typed.
fn typing<'a>(editing: &'a Editing, hint: &'a str, palette: Palette) -> Element<'a, Message> {
    let typed = text_input(hint, &editing.typed)
        .id(edit::input())
        .font(Font::MONOSPACE)
        .on_input(|typed| Message::Edit(Act::Typed(typed)))
        .on_submit(Message::Edit(Act::Commit))
        .padding([0.0, INSET])
        .style(move |_, status| palette.input(editing.refused.is_some(), status));
    let mut lines = column![typed].spacing(4);
    if let Some(refused) = &editing.refused {
        lines = lines.push(kept(refused, palette));
    }
    beneath(lines, offered(editing, 0, palette), palette)
}

/// New-field input with a dismiss mark and clickable optional-field chips.
fn new_field<'a>(
    editing: &'a Editing,
    placed: &Placed,
    project: Option<&Project>,
    palette: Palette,
) -> Element<'a, Message> {
    let typed = text_input(words::properties::FIELD, &editing.typed)
        .id(edit::input())
        .font(Font::MONOSPACE)
        .on_input(|typed| Message::Edit(Act::Typed(typed)))
        .on_submit(Message::Edit(Act::Commit))
        .padding([0.0, INSET])
        .width(Fill)
        .style(move |_, status| palette.input(editing.refused.is_some(), status));
    let dismiss = aside(words::properties::TAKE, Act::Abandon, palette);
    let mut lines = column![row![typed, dismiss].spacing(4).align_y(Center)].spacing(4);
    if let Some(refused) = &editing.refused {
        lines = lines.push(kept(refused, palette));
    }
    let may = optional_fields(placed, project);
    let chips = (!may.is_empty()).then(|| {
        let mut chips = row![].spacing(4);
        for name in may {
            chips = chips.push(
                button(
                    text(words::shop::field(name))
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                )
                .on_press(Message::Edit(Act::PickField(name)))
                .padding([1, 6])
                .style(move |_, status| palette.small(true, status)),
            );
        }
        chips.wrap().vertical_spacing(4).into()
    });
    beneath(lines, chips, palette)
}

/// One of fields typed together: its name, and what is typed there, with
/// why the change was refused under the field it names, or under the
/// first when it names none of them.
fn together<'a>(editing: &'a Editing, at: usize, palette: Palette) -> Element<'a, Message> {
    let names = editing.names();
    let name = names[at];
    let typed = text_input("", &editing.values[at])
        .id(edit::field_input(name))
        .font(Font::MONOSPACE)
        .on_input(move |typed| Message::Edit(Act::TypedAt(at, typed)))
        .on_submit(Message::Edit(Act::Commit))
        .padding([0.0, INSET])
        .width(Fill)
        .style(move |_, status| palette.input(editing.refused.is_some(), status));
    let said = editing
        .refused_at
        .map_or(at == 0, |refused| refused == name);
    let why = editing.refused.as_deref().filter(|_| said);
    let typed = column![typed]
        .push(why.map(|why| kept(why, palette)))
        .spacing(4);
    let typed = beneath(typed, offered(editing, at, palette), palette);
    row![
        // A name of several words goes onto as many lines as it needs
        // and never runs under its value.
        text(words::shop::field(name))
            .color(palette.quiet)
            .width(NAMES)
            .wrapping(Wrapping::Word),
        typed,
    ]
    .spacing(BESIDE)
    .into()
}

/// One row: a name, and the value that goes by it.
fn value<'a>(
    name: &'a str,
    value: &'a str,
    spot: Spot,
    editing: Option<&'a Editing>,
    palette: Palette,
) -> Element<'a, Message> {
    row![
        // A name of several words goes onto as many lines as it needs
        // and never runs under its value.
        text(words::shop::field(name))
            .color(palette.quiet)
            .width(NAMES)
            .wrapping(Wrapping::Word),
        written(value, spot, editing, palette),
    ]
    .spacing(BESIDE)
    .into()
}

/// Top target card for a run: shows the target surface(s) or hole(s) with
/// `inspect` jumps and a `retarget` trigger for single-surface runs.
fn run_target_card<'a>(
    statement: usize,
    entry: &'a Entry,
    entries: &'a [Entry],
    retarget: Option<Retarget>,
    palette: Palette,
) -> Option<Element<'a, Message>> {
    let target = run_target(entry)?;
    let heading = if target.retargetable {
        words::properties::TARGET
    } else {
        words::properties::HOLES_2
    };
    let active = retarget.is_some_and(|r| r.run == statement);
    let mut top = row![
        text(heading)
            .size(STATUS)
            .color(palette.quiet)
            .wrapping(Wrapping::None),
        space::horizontal(),
    ]
    .align_y(Center);
    if target.retargetable {
        let can_retarget = active || has_retarget_alternative(entries, &target);
        let (word, msg) = if active {
            (words::properties::CANCEL, Some(Message::Retarget(None)))
        } else {
            (
                words::properties::RETARGET,
                can_retarget.then_some(Message::Retarget(Some(Retarget {
                    run: statement,
                    field: target.field,
                    names: target.may,
                }))),
            )
        };
        let trigger = button(text(word).size(STATUS).wrapping(Wrapping::None))
            .on_press_maybe(msg)
            .padding([1, 7])
            .style(move |_, status| {
                if can_retarget {
                    palette.switch(active, status)
                } else {
                    palette.small(false, status)
                }
            });
        top = top.push(crate::hint::hinted(
            trigger,
            words::hint::RETARGET,
            crate::hint::Side::Over,
            palette,
        ));
    }
    let mut body = column![top].spacing(4);
    for name in target.names {
        let found = entries.iter().enumerate().find(|(_, e)| {
            e.placed.line == target.may.line && e.placed.name.as_deref() == Some(name.as_str())
        });
        let kind_tag = found.and_then(|(_, e)| e.kind_tag());
        let mut line = row![text(name).font(crate::kit::STRONG).wrapping(Wrapping::None)]
            .spacing(6)
            .align_y(Center);
        if let Some(kind) = kind_tag {
            line = line.push(
                text(kind)
                    .size(STATUS)
                    .color(palette.quiet)
                    .wrapping(Wrapping::None),
            );
        }
        line = line.push(space::horizontal());
        if let Some((stmt, _)) = found {
            let inspect = button(
                text(words::properties::INSPECT)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::Choose(stmt))
            .padding([1, 7])
            .style(move |_, status| palette.small(true, status));
            line = line.push(crate::hint::hinted(
                inspect,
                words::hint::INSPECT,
                crate::hint::Side::Over,
                palette,
            ));
        }
        body = body.push(line);
    }
    if active {
        body = body.push(
            text(words::properties::CLICK_A_SURFACE_IN_3D_OR)
                .size(STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::WordOrGlyph),
        );
    }
    Some(
        container(body)
            .padding([6, 8])
            .width(Fill)
            .style(move |_| palette.card())
            .into(),
    )
}

/// The names of the project's setups, in their order.
fn setup_names(entries: &[Entry]) -> Vec<&str> {
    let mut setups: Vec<(usize, &str)> = entries
        .iter()
        .filter(|e| e.placed.line == Line::Setup)
        .map(|e| (e.placed.index, e.placed.name.as_deref().unwrap_or("")))
        .collect();
    setups.sort_by_key(|(at, _)| *at);
    setups.into_iter().map(|(_, name)| name).collect()
}

/// A card of what is told: one quiet name and what goes by it to a row,
/// and under each row named in `under` what is given to stand there.
fn told_card<'a>(
    said: Vec<(&'static str, String)>,
    under: impl IntoIterator<Item = (&'static str, Element<'a, Message>)>,
    palette: Palette,
) -> Element<'a, Message> {
    let mut under: Vec<_> = under.into_iter().map(Some).collect();
    let mut body = column![].spacing(3);
    for (name, said) in said {
        body = body.push(
            row![
                text(name)
                    .size(STATUS)
                    .color(palette.quiet)
                    .width(NAMES)
                    .wrapping(Wrapping::None),
                text(said).size(STATUS).wrapping(Wrapping::Word),
            ]
            .spacing(BESIDE),
        );
        for (_, element) in under
            .iter_mut()
            .filter_map(|under| under.take_if(|(row, _)| *row == name))
        {
            body = body.push(row![space::horizontal().width(NAMES), element].spacing(BESIDE));
        }
    }
    container(body)
        .padding([6, 8])
        .width(Fill)
        .style(move |_| palette.card())
        .into()
}

/// The statements of the holes like a hole, by their places in the
/// outline.
pub fn alike(entry: &Entry, entries: &[Entry]) -> Vec<usize> {
    let Some(facts::Facts::Hole(hole)) = &entry.told.facts else {
        return Vec::new();
    };
    let curve = |index: usize| {
        let at = |e: &Entry| e.placed.line == Line::Curve && e.placed.index == index;
        entries.iter().position(at)
    };
    hole.alike
        .iter()
        .filter_map(|index| curve(*index))
        .collect()
}

/// What is pressed on a hole's card to choose it with the holes like it.
pub fn choose_alike(n: usize) -> String {
    words::properties::select_the_like_it(&n)
}

/// The statement of a hole's walls, by its place in the outline.
pub fn walls(entry: &Entry, entries: &[Entry]) -> Option<usize> {
    let Some(facts::Facts::Hole(hole)) = &entry.told.facts else {
        return None;
    };
    let walls = hole.walls?;
    let at = |e: &Entry| e.placed.line == Line::Surface && e.placed.index == walls;
    entries.iter().position(at)
}

/// What can be told of a surface or a hole, and the comment above any
/// statement, over its fields: one quiet name and what goes by it to a
/// row. A hole with others like it has under its `alike` what chooses
/// them all, and one with walls has them named under its `depth`, to be
/// chosen. Nothing for a statement with nothing told.
fn facts_card<'a>(
    statement: usize,
    entry: &Entry,
    entries: &[Entry],
    palette: Palette,
) -> Option<Element<'a, Message>> {
    let said = facts::said(&entry.told, &setup_names(entries));
    if said.is_empty() {
        return None;
    }
    let walls = walls(entry, entries).and_then(|at| {
        let name = entries[at].label.clone()?;
        let line = row![
            text(name).size(STATUS).wrapping(Wrapping::None),
            text(words::properties::WALLS)
                .size(STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::None),
            crate::hint::hinted(
                button(
                    text(words::properties::INSPECT)
                        .size(STATUS)
                        .wrapping(Wrapping::None)
                )
                .on_press(Message::Choose(at))
                .padding([1, 7])
                .style(move |_, status| palette.small(true, status)),
                words::hint::INSPECT,
                crate::hint::Side::Over,
                palette,
            ),
        ]
        .spacing(6)
        .align_y(Center);
        Some((words::facts::DEPTH, line.into()))
    });
    let alike = alike(entry, entries);
    let choose = (!alike.is_empty()).then(|| {
        let all: Vec<usize> = std::iter::once(statement)
            .chain(alike.iter().copied())
            .collect();
        let press = button(
            text(choose_alike(alike.len()))
                .size(STATUS)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::ChooseAll(all))
        .padding([1, 7])
        .style(move |_, status| palette.small(true, status));
        (words::facts::ALIKE, press.into())
    });
    Some(told_card(said, walls.into_iter().chain(choose), palette))
}

/// The kind of run that drills a `Circle`, of those that may cut in one.
pub(crate) fn drill() -> Option<&'static Takes> {
    adding::runs_for(Line::Curve, "Circle")
        .into_iter()
        .find(|takes| takes.kind == Some("Drill"))
}

/// What begins a run that drills the statements `chosen` of `entries`,
/// when they are all holes: their names in its `holes`, and in its
/// `setup` the one they all stand by in the outline, if they do. The run
/// is a `Drill` whatever other kinds may cut in a hole.
pub fn drill_these(chosen: &[usize], entries: &[Entry]) -> Option<adding::Act> {
    these(chosen, entries, drill()?)
}

/// What begins a run of the kind `run` down the statements `chosen` of
/// `entries`, when they are all holes: their names in what it is
/// pointed at, and in its `setup` the one they all stand by in the
/// outline, if they do.
fn these(chosen: &[usize], entries: &[Entry], run: &'static Takes) -> Option<adding::Act> {
    fn hole(entry: &Entry) -> Option<&str> {
        let kind = entry.placed.kind.as_ref().map(|k| k.text.as_str());
        let circle = entry.placed.line == Line::Curve && kind == Some("Circle");
        entry
            .placed
            .name
            .as_deref()
            .filter(|_| circle && entry.told.is_hole())
    }
    let chosen: Option<Vec<&Entry>> = chosen.iter().map(|at| entries.get(*at)).collect();
    let chosen = chosen?;
    let names: Option<Vec<&str>> = chosen.iter().map(|entry| hole(entry)).collect();
    let names = names.filter(|names| !names.is_empty())?;
    let told: Vec<&facts::Told> = chosen.iter().map(|entry| &entry.told).collect();
    let setup = facts::shared_setup(&told).and_then(|at| setup_names(entries).get(at).copied());
    let given = setup.map(|setup| ("setup", setup.to_string()));
    Some(adding::Act::RunFor {
        target: names.join(" "),
        line: Line::Curve,
        kind: "Circle".to_string(),
        given: given.into_iter().collect(),
        run: Some(run),
    })
}

/// What is pressed with several holes chosen to begin a run of a kind
/// down them all: `+`, the kind's word as a verb, and `these`.
pub fn these_word(kind: &str) -> String {
    words::properties::run_these(&kind.to_lowercase())
}

/// What begins a run down the several holes `chosen` of `entries`, a
/// kind to each with what is pressed for it: a `Drill` first, whatever
/// the project's tools, and then each other kind of run that goes down
/// a hole for which the core says one tool of the project's fits them
/// all ([`Project::tools_for`]). Nothing unless they are all holes.
pub fn runs_these(
    chosen: &[usize],
    entries: &[Entry],
    project: Option<&Project>,
) -> Vec<(String, adding::Act)> {
    let Some(drill) = drill_these(chosen, entries) else {
        return Vec::new();
    };
    let mut runs = vec![(words::properties::DRILL_THESE.to_string(), drill)];
    let places = project.and_then(|project| {
        let place = |at: &usize| {
            let name = entries.get(*at)?.placed.name.as_deref()?;
            project.curves.iter().position(|curve| curve.name == name)
        };
        let places: Option<Vec<usize>> = chosen.iter().map(place).collect();
        Some((project, places?))
    });
    let Some((project, places)) = places else {
        return runs;
    };
    for takes in adding::runs_for(Line::Curve, "Circle") {
        let Some(kind) = takes.kind.filter(|kind| *kind != "Drill") else {
            continue;
        };
        let fits = project.tools_for(kind, &places);
        if !fits.is_ok_and(|tools| !tools.is_empty()) {
            continue;
        }
        if let Some(act) = these(chosen, entries, takes) {
            runs.push((these_word(kind), act));
        }
    }
    runs
}

/// What begins a run that cuts in the statement at `statement` of
/// `entries`, a surface or a `Circle`: its name in the run's target, and
/// in its `setup` the one setup that reaches it, when only one does. The
/// run is of the kind `run` when that is given, and otherwise of one of
/// those that may cut in it, chosen in the form.
pub fn run_for(
    statement: usize,
    entries: &[Entry],
    run: Option<&'static Takes>,
) -> Option<adding::Act> {
    let entry = entries.get(statement)?;
    if !cut_by_runs(&entry.placed) {
        return None;
    }
    let name = entry.placed.name.as_deref()?;
    let kind = entry.placed.kind.as_ref()?.text.as_str();
    let setup = match entry.told.facts.as_ref().and_then(facts::Facts::setups) {
        Some([only]) => setup_names(entries).get(*only).copied(),
        _ => None,
    };
    Some(adding::Act::RunFor {
        target: name.to_string(),
        line: entry.placed.line,
        kind: kind.to_string(),
        given: setup
            .map(|setup| ("setup", setup.to_string()))
            .into_iter()
            .collect(),
        run,
    })
}

/// What the properties say of several statements chosen at once, `chosen`
/// of `entries`, the chosen one first: how many, what can be told of them
/// all, and each by its name, to be chosen alone. Several holes have what
/// begins a run that drills them, in the setup they stand by when they
/// stand by one.
pub fn several<'a>(
    chosen: &[usize],
    entries: &'a [Entry],
    project: Option<&Project>,
    palette: Palette,
) -> Element<'a, Message> {
    let runs = runs_these(chosen, entries, project);
    let propose = crate::proposing::named_scope(chosen, entries)
        .map(|scope| Message::Propose(crate::proposing::Act::Ask(scope)));
    let chosen: Vec<(usize, &Entry)> = chosen
        .iter()
        .filter_map(|at| Some((*at, entries.get(*at)?)))
        .collect();
    let told: Vec<&facts::Told> = chosen.iter().map(|(_, entry)| &entry.told).collect();
    let holes = chosen.iter().all(|(_, entry)| entry.told.is_hole());
    let surfaces = chosen
        .iter()
        .all(|(_, entry)| entry.placed.line == Line::Surface);
    let counted = match (holes, surfaces) {
        (true, _) => facts::counted(
            chosen.len(),
            words::properties::HOLE,
            words::properties::HOLES,
        ),
        (_, true) => facts::counted(
            chosen.len(),
            words::properties::SURFACE,
            words::properties::SURFACES,
        ),
        _ => facts::counted(
            chosen.len(),
            words::properties::STATEMENT,
            words::properties::STATEMENTS,
        ),
    };
    let setups = setup_names(entries);
    let mut rows = column![row![
        text(words::properties::SELECTED)
            .color(palette.quiet)
            .width(NAMES),
        text(counted)
            .font(crate::kit::STRONG)
            .wrapping(Wrapping::WordOrGlyph),
    ]
    .spacing(8)]
    .spacing(6);
    let said = facts::said_of_all(&told, &setups);
    if !said.is_empty() {
        rows = rows.push(told_card(said, None, palette));
    }
    for (at, entry) in &chosen {
        let mut line = row![text(entry.label.as_deref().unwrap_or(""))
            .font(crate::kit::STRONG)
            .wrapping(Wrapping::None)]
        .spacing(6)
        .align_y(Center);
        let kind = entry.kind_tag().map_or_else(
            || outline::word(entry.placed.line).to_string(),
            str::to_string,
        );
        line = line
            .push(
                text(kind)
                    .size(STATUS)
                    .color(palette.quiet)
                    .wrapping(Wrapping::None),
            )
            .push(space::horizontal())
            .push(crate::hint::hinted(
                button(
                    text(words::properties::INSPECT)
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                )
                .on_press(Message::Choose(*at))
                .padding([1, 7])
                .style(move |_, status| palette.small(true, status)),
                words::hint::INSPECT,
                crate::hint::Side::Over,
                palette,
            ));
        rows = rows.push(line);
    }
    let does = |word: String, act: Message| {
        button(text(word).size(STATUS).wrapping(Wrapping::None))
            .on_press(act)
            .padding([2, 8])
            .style(move |_, status| palette.small(true, status))
    };
    let mut press = row![].spacing(4);
    for (word, run) in runs {
        press = press.push(does(word, Message::Add(run)));
    }
    if let Some(propose) = propose {
        press = press.push(does(words::proposing::PROPOSE.to_string(), propose));
    }
    rows = rows.push(press.wrap().vertical_spacing(4));
    scrollable(rows)
        .id(crate::scrolled(crate::Kind::Properties))
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill)
        .into()
}

/// Targeted-by runs section for a surface or `Circle` curve, with `edit ->`
/// jumps and a `+ add run` action that seeds the target field, and the
/// setup when only one reaches it.
fn surface_runs_section<'a>(
    statement: usize,
    entry: &'a Entry,
    entries: &'a [Entry],
    palette: Palette,
) -> Option<Element<'a, Message>> {
    let add = run_for(statement, entries, None)?;
    let is_circle = entry.placed.line == Line::Curve;
    let targeting = runs_targeting(entries, entry);
    let mut section = column![report::heading(words::properties::RUNS, palette)].spacing(5);
    if targeting.is_empty() {
        let empty = if is_circle {
            words::properties::NO_RUN_DRILLS_THIS_HOLE_YET
        } else {
            words::properties::NO_RUN_CUTS_THIS_SURFACE_YET
        };
        section = section.push(
            text(empty)
                .color(palette.quiet)
                .wrapping(Wrapping::WordOrGlyph),
        );
    } else {
        for run_stmt in targeting {
            let run = &entries[run_stmt];
            let label = run
                .label
                .as_deref()
                .or_else(|| run.placed.kind.as_ref().map(|k| k.text.as_str()))
                .unwrap_or("run");
            let tool = run
                .placed
                .fields
                .iter()
                .find(|f| f.name == "tool")
                .map(|f| f.value.text.as_str());
            let mut line = row![text(label).wrapping(Wrapping::None)]
                .spacing(6)
                .align_y(Center);
            if let Some(tool) = tool {
                line = line.push(
                    text(tool)
                        .size(STATUS)
                        .color(palette.quiet)
                        .wrapping(Wrapping::None),
                );
            }
            line = line.push(space::horizontal()).push(
                button(
                    text(words::properties::EDIT)
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                )
                .on_press(Message::Choose(run_stmt))
                .padding([1, 7])
                .style(move |_, status| palette.small(true, status)),
            );
            section = section.push(line);
        }
    }
    let propose = crate::proposing::named_scope(&[statement], entries)
        .map(|scope| Message::Propose(crate::proposing::Act::Ask(scope)));
    // A run in what no setup reaches could not be written.
    let reached = !entry.told.unreached();
    if !reached {
        // What no setup reaches is offered one that holds it up.
        let facing = Message::Add(crate::adding::Act::SetupFacing(statement));
        section = section
            .push(
                text(words::facts::NO_SETUP)
                    .color(palette.quiet)
                    .wrapping(Wrapping::WordOrGlyph),
            )
            .push(
                button(
                    text(words::facing::FACING_THIS)
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                )
                .on_press(facing)
                .padding([2, 8])
                .style(move |_, status| palette.small(true, status)),
            );
    }
    section = section.push(
        row![button(
            text(words::properties::ADD_RUN)
                .size(STATUS)
                .wrapping(Wrapping::None)
        )
        .on_press_maybe(reached.then_some(Message::Add(add)))
        .padding([2, 8])
        .style(move |_, status| palette.small(reached, status)),]
        .push(propose.map(|propose| {
            button(
                text(words::proposing::PROPOSE)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(propose)
            .padding([2, 8])
            .style(move |_, status| palette.small(true, status))
        }))
        .spacing(4),
    );
    Some(section.into())
}

/// Machine inspector shown when the `machine` statement is chosen: spindle,
/// work offsets, and full kinematic chain with limits and rotary pivot.
fn machine_section<'a>(
    machine: Option<&'a Machine>,
    err: Option<&'a NoProgram>,
    palette: Palette,
) -> Element<'a, Message> {
    let Some(machine) = machine else {
        let msg = err
            .map(ToString::to_string)
            .unwrap_or_else(|| words::properties::MACHINE_FILE_NOT_LOADED.to_string());
        return text(msg)
            .color(palette.fault)
            .wrapping(Wrapping::WordOrGlyph)
            .into();
    };
    let mut section = column![
        report::heading(words::properties::MACHINE, palette),
        row![
            text(words::properties::SPINDLE)
                .color(palette.quiet)
                .width(NAMES)
                .wrapping(Wrapping::None),
            text(play::axis_label(machine.spindle))
                .font(Font::MONOSPACE)
                .wrapping(Wrapping::None),
        ]
        .spacing(8),
        row![
            text(words::properties::OFFSETS)
                .color(palette.quiet)
                .width(NAMES)
                .wrapping(Wrapping::None),
            text(machine.words.offsets.join("  "))
                .font(Font::MONOSPACE)
                .wrapping(Wrapping::Word),
        ]
        .spacing(8),
        report::heading(words::properties::KINEMATIC_CHAIN, palette),
    ]
    .spacing(5);
    for joint in &machine.joints {
        let carries = match joint.carries() {
            Carried::Tool => words::properties::TOOL,
            Carried::Part => words::properties::PART,
        };
        match joint {
            Joint::Linear {
                word,
                direction,
                min,
                max,
                ..
            } => {
                let stroke = max - min;
                let desc = words::properties::slide_stroke_mm(
                    &carries,
                    &(play::axis_label(*direction)),
                    &stroke,
                );
                section = section.push(
                    column![
                        row![
                            text(word.clone())
                                .font(Font::MONOSPACE)
                                .width(24)
                                .wrapping(Wrapping::None),
                            text(desc)
                                .size(STATUS)
                                .color(palette.quiet)
                                .wrapping(Wrapping::Word),
                        ]
                        .spacing(6)
                        .align_y(Center),
                        row![
                            space::horizontal().width(30),
                            stroke_bar(*min, *max, "", palette),
                        ],
                    ]
                    .spacing(2),
                );
            }
            Joint::Rotary {
                word,
                axis,
                through,
                min,
                max,
                ..
            } => {
                let stroke = max - min;
                let desc =
                    words::properties::turn_stroke(&carries, &(play::axis_label(*axis)), &stroke);
                let pivot = words::properties::through_mm(&through.x, &through.y, &through.z);
                section = section.push(
                    column![
                        row![
                            text(word.clone())
                                .font(Font::MONOSPACE)
                                .width(24)
                                .wrapping(Wrapping::None),
                            text(desc)
                                .size(STATUS)
                                .color(palette.text)
                                .wrapping(Wrapping::Word),
                        ]
                        .spacing(6)
                        .align_y(Center),
                        row![
                            space::horizontal().width(30),
                            stroke_bar(*min, *max, "\u{b0}", palette),
                        ],
                        row![
                            space::horizontal().width(30),
                            text(pivot)
                                .size(STATUS)
                                .font(Font::MONOSPACE)
                                .color(palette.quiet)
                                .wrapping(Wrapping::Word),
                        ],
                    ]
                    .spacing(2),
                );
            }
        }
    }
    section.into()
}

/// What the chosen statement says: its word and what the outline calls it,
/// its target card (for runs), its kind, each field, each row, its targeted-by
/// runs (for surfaces/circles), machine kinematics (for `machine`), and what
/// checking says of a run.
pub fn view<'a>(ctx: Context<'a>) -> Element<'a, Message> {
    let palette = ctx.palette;
    let Some((statement, entry)) = ctx.chosen else {
        return column![
            text(words::properties::NOTHING_SELECTED).color(palette.quiet),
            space::vertical()
        ]
        .into();
    };
    let placed = &entry.placed;
    let word = text(outline::word(placed.line))
        .color(palette.quiet)
        .width(NAMES);
    // A statement with no bracket is called what it says, which is its one
    // value.
    let mut rows = column![match (&entry.label, &placed.value) {
        (None, Some(said)) =>
            row![word, written(&said.text, Spot::Value, ctx.editing, palette)].spacing(BESIDE),
        (label, _) => row![
            word,
            text(label.as_deref().unwrap_or(""))
                .font(crate::kit::STRONG)
                .wrapping(Wrapping::WordOrGlyph)
        ]
        .spacing(8),
    }]
    .spacing(6);
    if let Some(card) = facts_card(statement, entry, ctx.entries, palette) {
        rows = rows.push(card);
    }
    if let Some(card) = run_target_card(statement, entry, ctx.entries, ctx.retarget, palette) {
        rows = rows.push(card);
    }
    if let (Some(_), Some(said)) = (&entry.label, &placed.value) {
        rows = rows.push(value("", &said.text, Spot::Value, ctx.editing, palette));
    }
    if let Some(kind) = &placed.kind {
        rows = rows.push(value(
            words::properties::KIND,
            words::shop::kind(&kind.text),
            Spot::Kind,
            ctx.editing,
            palette,
        ));
    }
    let typed_at = |spot: &Spot| ctx.editing.filter(|editing| editing.spot == *spot);
    let why_kept = |spot: &Spot| {
        let (_, why) = ctx.refused.filter(|(kept, _)| kept == spot)?;
        Some(kept(why, palette))
    };
    // Fields typed together stand where the statement has them, and those
    // it has not yet under the first of them, or at the foot of its fields
    // when it has not that one either.
    let group = ctx.editing.filter(|editing| !editing.names().is_empty());
    let names = group.map_or(&[][..], Editing::names);
    let has = |name: &str| placed.fields.iter().any(|field| field.name == name);
    let new_ones = |rows: Column<'a, Message>, editing: &'a Editing| {
        let new = (0..names.len()).filter(|at| !has(names[*at]));
        new.fold(rows, |rows, at| rows.push(together(editing, at, palette)))
    };
    for field in &placed.fields {
        if let (Some(editing), Some(at)) = (group, names.iter().position(|n| *n == field.name)) {
            rows = rows.push(together(editing, at, palette));
            if at == 0 {
                rows = new_ones(rows, editing);
            }
            continue;
        }
        let spot = Spot::Field(field.name.clone());
        let line = value(
            &field.name,
            &field.value.text,
            spot.clone(),
            ctx.editing,
            palette,
        );
        // A value being typed over has no mark over it.
        rows = rows.push(if typed_at(&spot).is_some() {
            line
        } else {
            let take = aside(
                words::properties::TAKE,
                Act::RemoveField(field.name.clone()),
                palette,
            );
            with_marks(line, vec![take], palette)
        });
        rows = rows.push(why_kept(&spot));
    }
    // A statement with a bracket has a field put into it at the foot of
    // its fields.
    let first_new = names.first().is_some_and(|first| !has(first));
    match group {
        Some(editing) if first_new => {
            rows = new_ones(rows, editing);
            rows = rows.push(row![aside(words::properties::TAKE, Act::Abandon, palette)]);
        }
        _ if placed.value.is_none() => {
            rows = rows.push(match typed_at(&Spot::NewField) {
                Some(editing) => new_field(editing, placed, ctx.project, palette),
                None => row![aside(
                    words::properties::PUT,
                    Act::Open(Spot::NewField),
                    palette
                )]
                .into(),
            });
        }
        _ => {}
    }
    // A row is typed in the column the rows stand in.
    let put_in = |editing: &'a Editing, hint: &'a str| {
        let name = space::horizontal().width(NAMES);
        row![name, typing(editing, hint, palette)].spacing(BESIDE)
    };
    // Every other row is put in under one that is there.
    if entry.lacks_rows() {
        rows = rows.push(match typed_at(&Spot::NewRow(0)) {
            Some(editing) => put_in(editing, words::properties::ROW),
            None => row![
                space::horizontal().width(NAMES),
                aside(words::properties::PUT, Act::Open(Spot::NewRow(0)), palette)
            ]
            .spacing(BESIDE),
        });
    }
    for (at, written) in placed.rows.iter().enumerate() {
        let spot = Spot::Row(at);
        let line = value("", &written.text, spot.clone(), ctx.editing, palette);
        rows = rows.push(if typed_at(&spot).is_some() {
            line
        } else {
            let put = aside(
                words::properties::PUT,
                Act::Open(Spot::NewRow(at + 1)),
                palette,
            );
            let take = aside(words::properties::TAKE, Act::RemoveRow(at), palette);
            with_marks(line, vec![put, take], palette)
        });
        rows = rows.push(why_kept(&spot));
        // A row is put in under the row whose mark was pressed.
        if let Some(editing) = typed_at(&Spot::NewRow(at + 1)) {
            rows = rows.push(put_in(editing, ""));
        }
    }
    rows = rows.push(ctx.shelf);
    if let Some(runs) = surface_runs_section(statement, entry, ctx.entries, palette) {
        rows = rows.push(runs);
    }
    if placed.line == Line::Machine {
        rows = rows.push(machine_section(ctx.machine, ctx.machine_err, palette));
    }
    let quiet = |said: &'static str| {
        text(said)
            .color(palette.quiet)
            .wrapping(Wrapping::WordOrGlyph)
    };
    // What a turn of the part touches is said where the turn is: the one
    // written before the run over what the run did, and the one that
    // ends the program under it.
    let turned = |ends: bool| {
        let turns = ctx.turns.iter().filter(move |touch| touch.ends == ends);
        turns.filter_map(|touch| Some(report::turn_touch(touch, ctx.project?, statement)))
    };
    for (said, mark) in turned(false) {
        rows = rows.push(found(said, mark, ctx.marked, palette));
    }
    let findings = ctx.checked.and_then(|checked| checked.findings.as_ref());
    for finding in findings.into_iter().flatten() {
        let (step, at) = match *finding {
            Finding::Gouge { step, at, .. } | Finding::RepositionInMaterial { step, at, .. } => {
                (Some(step), at)
            }
            Finding::Grew { at } => (None, at),
        };
        let mark = Mark {
            statement: Some(statement),
            step,
            at: Some(at),
        };
        rows = rows.push(found(report::finding(finding), mark, ctx.marked, palette));
    }
    let body = ctx.checked.and_then(|checked| checked.body.as_ref());
    if let Some(body) = body {
        for touch in &body.touches {
            let mark = Mark {
                statement: Some(statement),
                step: Some(touch.step),
                at: Some(touch.at),
            };
            let of = ctx.project.zip(entry.run());
            let said = report::touch(touch, of);
            rows = rows.push(found(said, mark, ctx.marked, palette));
        }
        if !body.unjudged.is_empty() {
            rows = rows.push(
                text(report::unjudged(&body.unjudged))
                    .color(palette.quiet)
                    .wrapping(Wrapping::WordOrGlyph),
            );
        }
    }
    for (said, mark) in turned(true) {
        rows = rows.push(found(said, mark, ctx.marked, palette));
    }
    if ctx.checked.is_some() && (findings.is_none() || body.is_none()) {
        rows = rows.push(quiet(words::report::CHECKING));
    }
    match ctx.checked.map(|checked| checked.engagement.as_ref()) {
        None => {}
        Some(None) => {
            rows = rows
                .push(report::heading(words::properties::IN_THE_CUT, palette))
                .push(quiet(words::report::MEASURING));
        }
        Some(Some(met)) => {
            rows = rows.push(report::heading(words::properties::IN_THE_CUT, palette));
            match (met.axial, met.radial) {
                (Some(axial), Some(radial)) => {
                    rows = rows
                        .push(worst(words::properties::DEEPEST, axial, statement, palette))
                        .push(worst(words::properties::WIDEST, radial, statement, palette));
                }
                _ => rows = rows.push(quiet(words::properties::NO_CUT_MEETS_MATERIAL)),
            }
            if let Some(length) = met.flute_length {
                rows = rows.push(
                    row![
                        text(words::properties::FLUTES)
                            .color(palette.quiet)
                            .width(NAMES)
                            .wrapping(Wrapping::None),
                        text(words::properties::long_mm(&length)).wrapping(Wrapping::Word),
                    ]
                    .spacing(8),
                );
            }
        }
    }
    // How much of the run's cutting meets no material, and the longest
    // stretch of it, pressed to look at the run from where it begins.
    match ctx.air.filter(|_| ctx.checked.is_some()) {
        None => {}
        Some(None) => {
            rows = rows
                .push(report::heading(words::report::IN_AIR, palette))
                .push(quiet(words::report::MEASURING));
        }
        Some(Some(air)) => {
            rows = rows.push(report::heading(words::report::IN_AIR, palette));
            match air.longest {
                None => rows = rows.push(quiet(words::report::NO_AIR)),
                Some(longest) => {
                    let mark = Mark {
                        statement: Some(statement),
                        step: Some(longest.first),
                        at: None,
                    };
                    let named = |name: &'static str| {
                        text(name)
                            .color(palette.quiet)
                            .width(NAMES)
                            .wrapping(Wrapping::None)
                    };
                    rows = rows
                        .push(
                            row![
                                named(words::properties::OF_CUTS),
                                text(report::air_share(air)).wrapping(Wrapping::Word),
                            ]
                            .spacing(8),
                        )
                        .push(
                            row![
                                named(words::properties::LONGEST),
                                button(
                                    text(report::air_stretch(&longest)).wrapping(Wrapping::Word)
                                )
                                .on_press(Message::Mark(mark))
                                .padding([0.0, INSET])
                                .width(Fill)
                                .clip(true)
                                .style(move |_, status| palette.value(status)),
                            ]
                            .spacing(BESIDE),
                        );
                }
            }
        }
    }
    scrollable(rows)
        .id(crate::scrolled(crate::Kind::Properties))
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_project::Project;

    const SAMPLE: &str = "\
units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10)
tool T2 Drill(dia=5, point=118, flute_len=30)
setup Top(offset=G54, sits=0 0 0)
frame F(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=F, 5 5, 55 5, 55 55, 5 55)
curve H1 Circle(frame=F, centre=20 20, dia=5)
curve H2 Circle(frame=F, centre=40 40, dia=5)
surface Deck Region(loop=Rim)
surface Walls Extrude(loop=Rim, low=-5, high=0, side=inside)
run Face(setup=Top, tool=T1, on=Deck, stepover=6, stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Side(setup=Top, tool=T1, walls=Walls, stepdown=5, direction=climb, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Drill(setup=Top, tool=T2, holes=H1 H2, depth=8, feed=100, lift=5, spindle=2000, coolant=on)
";

    #[test]
    fn run_target_and_surface_runs_bridge_both_ways() {
        let project = Project::read(SAMPLE).unwrap();
        let entries = outline::unplanned(&project);

        // Run -> target
        let face_stmt = entries
            .iter()
            .position(|e| e.placed.kind.as_ref().is_some_and(|k| k.text == "Face"))
            .unwrap();
        let rt = run_target(&entries[face_stmt]).unwrap();
        assert_eq!(rt.field, "on");
        assert_eq!(rt.names, ["Deck"]);
        assert!(rt.retargetable);

        let drill_stmt = entries
            .iter()
            .position(|e| {
                e.placed.line == Line::Run
                    && e.placed.kind.as_ref().is_some_and(|k| k.text == "Drill")
            })
            .unwrap();
        let dt = run_target(&entries[drill_stmt]).unwrap();
        assert_eq!(dt.field, "holes");
        assert_eq!(dt.names, ["H1", "H2"]);
        assert!(!dt.retargetable);

        // Surface / Circle -> runs
        let deck_stmt = entries
            .iter()
            .position(|e| e.placed.name.as_deref() == Some("Deck"))
            .unwrap();
        assert_eq!(runs_targeting(&entries, &entries[deck_stmt]), [face_stmt]);

        let h2_stmt = entries
            .iter()
            .position(|e| e.placed.name.as_deref() == Some("H2"))
            .unwrap();
        assert_eq!(runs_targeting(&entries, &entries[h2_stmt]), [drill_stmt]);

        // Retarget accepts only compatible surface kinds.
        let walls_stmt = entries
            .iter()
            .position(|e| e.placed.name.as_deref() == Some("Walls"))
            .unwrap();
        let retarget = Retarget {
            run: face_stmt,
            field: "on",
            names: rt.may,
        };
        assert!(retarget.accepts(&entries[deck_stmt]));
        assert!(!retarget.accepts(&entries[walls_stmt]));
        assert!(!retarget.accepts(&entries[h2_stmt]));
    }

    #[test]
    fn optional_fields_excludes_fields_already_written() {
        let project = Project::read(SAMPLE).unwrap();
        let entries = outline::unplanned(&project);
        let tool = entries
            .iter()
            .find(|e| e.placed.name.as_deref() == Some("T1"))
            .unwrap();
        let may = optional_fields(&tool.placed, Some(&project));
        assert!(may.contains(&"flute_len"));
        assert!(may.contains(&"holder"));
        assert!(!may.contains(&"dia"));

        let drill = entries
            .iter()
            .find(|e| e.placed.name.as_deref() == Some("T2"))
            .unwrap();
        let drill_may = optional_fields(&drill.placed, Some(&project));
        assert!(!drill_may.contains(&"flute_len"));
        assert!(drill_may.contains(&"holder"));
    }

    #[test]
    fn optional_fields_leave_out_what_the_statement_has_no_place_for() {
        let text = format!(
            "{SAMPLE}surface Blind Extrude(loop=H1, low=-8, high=0, side=inside, point=118)\n"
        );
        let project = Project::read(&text).unwrap();
        let entries = outline::unplanned(&project);
        let blind = entries
            .iter()
            .find(|e| e.placed.name.as_deref() == Some("Blind"))
            .unwrap();
        // Walls that end in a drill's point have no break at their mouth,
        // no round at their foot and nothing standing in them.
        let may = optional_fields(&blind.placed, Some(&project));
        for refused in ["chamfer", "round", "foot_round", "less"] {
            assert!(!may.contains(&refused), "{refused} in {may:?}");
        }
        let walls = entries
            .iter()
            .find(|e| e.placed.name.as_deref() == Some("Walls"))
            .unwrap();
        let may = optional_fields(&walls.placed, Some(&project));
        assert!(
            may.contains(&"chamfer") && may.contains(&"round"),
            "{may:?}"
        );
        // Without what the reader made of the text every field is offered.
        assert!(optional_fields(&blind.placed, None).contains(&"chamfer"));
    }

    #[test]
    fn zero_position_tracks_zero_at_ends_middle_asymmetric_and_outside() {
        assert_eq!(zero_position(0.0, 500.0), Some(0.0));
        assert_eq!(zero_position(-400.0, 0.0), Some(1.0));
        assert_eq!(zero_position(-120.0, 120.0), Some(0.5));
        assert!((zero_position(-100.0, 400.0).unwrap() - 0.2).abs() < 1e-6);
        assert_eq!(zero_position(10.0, 100.0), None);
        assert_eq!(zero_position(-100.0, -10.0), None);
    }

    #[test]
    fn retarget_alternative_is_false_when_only_one_compatible_surface_exists() {
        let project = Project::read(SAMPLE).unwrap();
        let entries = outline::unplanned(&project);
        let face_stmt = entries
            .iter()
            .position(|e| {
                e.placed.line == Line::Run
                    && e.placed.kind.as_ref().is_some_and(|k| k.text == "Face")
            })
            .unwrap();
        let rt = run_target(&entries[face_stmt]).unwrap();
        // SAMPLE has only one Region (`Deck`), so there is no alternative to retarget to.
        assert!(!has_retarget_alternative(&entries, &rt));

        let with_second = format!("{SAMPLE}\nsurface Deck2 Region(loop=Rim)\n");
        let project2 = Project::read(&with_second).unwrap();
        let entries2 = outline::unplanned(&project2);
        assert!(has_retarget_alternative(&entries2, &rt));
    }
}
