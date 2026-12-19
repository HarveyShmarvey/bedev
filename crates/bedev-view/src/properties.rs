//! The properties: what one statement says, one row to a value, each as it
//! is written. A value is pressed to type over it, a field or a row is
//! taken out by the mark that shows beside it under the cursor, and one is
//! put in where a `+` stands. Under them stands what checking says of a
//! run, each thing pressed to be shown where it is.

use bedev_math::P3;
use bedev_project::RunReport;
use bedev_verify::{Finding, Worst};
use iced::advanced::widget::Id;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, hover, row, scrollable, space, text, text_input};
use iced::{Element, Fill};

use crate::edit::{self, Act, Editing, Spot};
use crate::outline::{self, Entry};
use crate::palette::Palette;
use crate::report::{self, Mark};
use crate::Message;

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

/// What puts something in: a `+`.
pub const PUT: &str = "+";

/// What takes something out.
pub const TAKE: &str = "\u{d7}";

/// What stands where a field is typed until something is.
const FIELD: &str = "name=value";

/// What stands where a curve's first row is typed until something is.
pub const ROW: &str = "u v";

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
        return button(text(value).wrapping(Wrapping::Word))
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

/// What is being typed, with why it was refused under it. `hint` stands
/// there until something is typed.
fn typing<'a>(editing: &'a Editing, hint: &'a str, palette: Palette) -> Element<'a, Message> {
    let typed = text_input(hint, &editing.typed)
        .id(edit::input())
        .on_input(|typed| Message::Edit(Act::Typed(typed)))
        .on_submit(Message::Edit(Act::Commit))
        .padding([0.0, INSET])
        .style(move |_, status| palette.input(editing.refused.is_some(), status));
    let mut lines = column![typed].spacing(4);
    if let Some(refused) = &editing.refused {
        lines = lines.push(kept(refused, palette));
    }
    lines.into()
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
        text(name)
            .color(palette.quiet)
            .width(NAMES)
            .wrapping(Wrapping::None),
        written(value, spot, editing, palette),
    ]
    .spacing(BESIDE)
    .into()
}

/// What the chosen statement says: its word and what the outline calls it,
/// its kind, each field, each row, and what checking says of it: what was
/// found, where the tool above its flutes went into material, and how
/// much of the tool was in the cut. The value `editing` names is the one
/// being typed over, and `refused` the one that was not taken out, with
/// why. `chosen` is the statement's place in the outline, with the
/// statement, `checked` what checking says of its run as far as it is
/// known, when it is a run that is planned, and `marked` the place marked
/// in the 3D view.
pub fn view<'a>(
    chosen: Option<(usize, &'a Entry)>,
    editing: Option<&'a Editing>,
    refused: Option<&'a (Spot, String)>,
    checked: Option<&'a RunReport>,
    marked: Option<P3>,
    palette: Palette,
) -> Element<'a, Message> {
    let Some((statement, entry)) = chosen else {
        return column![
            text("nothing chosen").color(palette.quiet),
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
            row![word, written(&said.text, Spot::Value, editing, palette)].spacing(BESIDE),
        (label, _) => row![
            word,
            text(label.as_deref().unwrap_or(""))
                .font(crate::STRONG)
                .wrapping(Wrapping::WordOrGlyph)
        ]
        .spacing(8),
    }]
    .spacing(6);
    if let (Some(_), Some(said)) = (&entry.label, &placed.value) {
        rows = rows.push(value("", &said.text, Spot::Value, editing, palette));
    }
    if let Some(kind) = &placed.kind {
        rows = rows.push(value("kind", &kind.text, Spot::Kind, editing, palette));
    }
    let typed_at = |spot: &Spot| editing.filter(|editing| editing.spot == *spot);
    let why_kept = |spot: &Spot| {
        let (_, why) = refused.filter(|(kept, _)| kept == spot)?;
        Some(kept(why, palette))
    };
    for field in &placed.fields {
        let spot = Spot::Field(field.name.clone());
        let line = value(
            &field.name,
            &field.value.text,
            spot.clone(),
            editing,
            palette,
        );
        // A value being typed over has no mark over it.
        rows = rows.push(if typed_at(&spot).is_some() {
            line
        } else {
            let take = aside(TAKE, Act::RemoveField(field.name.clone()), palette);
            with_marks(line, vec![take], palette)
        });
        rows = rows.push(why_kept(&spot));
    }
    // A statement with a bracket has a field put into it at the foot of
    // its fields.
    if placed.value.is_none() {
        rows = rows.push(match typed_at(&Spot::NewField) {
            Some(editing) => typing(editing, FIELD, palette),
            None => row![aside(PUT, Act::Open(Spot::NewField), palette)].into(),
        });
    }
    // A row is typed in the column the rows stand in.
    let put_in = |editing: &'a Editing, hint: &'a str| {
        let name = space::horizontal().width(NAMES);
        row![name, typing(editing, hint, palette)].spacing(BESIDE)
    };
    // Every other row is put in under one that is there.
    if entry.lacks_rows() {
        rows = rows.push(match typed_at(&Spot::NewRow(0)) {
            Some(editing) => put_in(editing, ROW),
            None => row![
                space::horizontal().width(NAMES),
                aside(PUT, Act::Open(Spot::NewRow(0)), palette)
            ]
            .spacing(BESIDE),
        });
    }
    for (at, written) in placed.rows.iter().enumerate() {
        let spot = Spot::Row(at);
        let line = value("", &written.text, spot.clone(), editing, palette);
        rows = rows.push(if typed_at(&spot).is_some() {
            line
        } else {
            let put = aside(PUT, Act::Open(Spot::NewRow(at + 1)), palette);
            let take = aside(TAKE, Act::RemoveRow(at), palette);
            with_marks(line, vec![put, take], palette)
        });
        rows = rows.push(why_kept(&spot));
        // A row is put in under the row whose mark was pressed.
        if let Some(editing) = typed_at(&Spot::NewRow(at + 1)) {
            rows = rows.push(put_in(editing, ""));
        }
    }
    let quiet = |said: &'static str| {
        text(said)
            .color(palette.quiet)
            .wrapping(Wrapping::WordOrGlyph)
    };
    let findings = checked.and_then(|checked| checked.findings.as_ref());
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
        rows = rows.push(found(report::finding(finding), mark, marked, palette));
    }
    let body = checked.and_then(|checked| checked.body.as_ref());
    if let Some(body) = body {
        for touch in &body.touches {
            let mark = Mark {
                statement: Some(statement),
                step: Some(touch.step),
                at: Some(touch.at),
            };
            rows = rows.push(found(report::touch(touch), mark, marked, palette));
        }
        if !body.unjudged.is_empty() {
            rows = rows.push(
                text(report::unjudged(&body.unjudged))
                    .color(palette.quiet)
                    .wrapping(Wrapping::WordOrGlyph),
            );
        }
    }
    if checked.is_some() && (findings.is_none() || body.is_none()) {
        rows = rows.push(quiet(report::CHECKING));
    }
    match checked.map(|checked| checked.engagement.as_ref()) {
        None => {}
        Some(None) => {
            rows = rows
                .push(report::heading("in the cut", palette))
                .push(quiet(report::MEASURING));
        }
        Some(Some(met)) => {
            rows = rows.push(report::heading("in the cut", palette));
            match (met.axial, met.radial) {
                (Some(axial), Some(radial)) => {
                    rows = rows
                        .push(worst("deepest", axial, statement, palette))
                        .push(worst("widest", radial, statement, palette));
                }
                _ => rows = rows.push(quiet("no cut meets material")),
            }
            if let Some(length) = met.flute_length {
                rows = rows.push(
                    row![
                        text("flutes")
                            .color(palette.quiet)
                            .width(NAMES)
                            .wrapping(Wrapping::None),
                        text(format!("{length:.3} mm long")).wrapping(Wrapping::Word),
                    ]
                    .spacing(8),
                );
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
