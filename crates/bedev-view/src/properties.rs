//! The properties: what one statement says, one row to a value, each as it
//! is written. A value is pressed to type over it. Under them stands what
//! checking says of a run, each thing pressed to be shown where it is.

use bedev_math::P3;
use bedev_project::RunReport;
use bedev_verify::{Finding, Worst};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, row, scrollable, space, text, text_input};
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
    let said = format!("{:.3} mm at step {}", worst.amount, worst.step);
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
const NAMES: f32 = 84.0;

/// How far a value's letters stand inside what is pressed to type over it.
const INSET: f32 = 4.0;

/// The gap between a value's name and what is pressed to type over it.
const BESIDE: f32 = 8.0 - INSET;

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
    let typed = text_input("", &editing.typed)
        .id(edit::input())
        .on_input(|typed| Message::Edit(Act::Typed(typed)))
        .on_submit(Message::Edit(Act::Commit))
        .padding([0.0, INSET])
        .style(move |_, status| palette.input(editing.refused.is_some(), status));
    let mut lines = column![typed].spacing(4);
    if let Some(refused) = &editing.refused {
        lines = lines.push(
            text(refused.as_str())
                .color(palette.fault)
                .wrapping(Wrapping::WordOrGlyph),
        );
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
/// being typed over. `chosen` is the statement's place in the outline,
/// with the statement, `checked` what checking says of its run as far as
/// it is known, when it is a run that is planned, and `marked` the place
/// marked in the 3D view.
pub fn view<'a>(
    chosen: Option<(usize, &'a Entry)>,
    editing: Option<&'a Editing>,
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
    for field in &placed.fields {
        let spot = Spot::Field(field.name.clone());
        rows = rows.push(value(
            &field.name,
            &field.value.text,
            spot,
            editing,
            palette,
        ));
    }
    for (at, written) in placed.rows.iter().enumerate() {
        rows = rows.push(value("", &written.text, Spot::Row(at), editing, palette));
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
        rows = rows.push(found(finding.to_string(), mark, marked, palette));
    }
    let body = checked.and_then(|checked| checked.body.as_ref());
    if let Some(body) = body {
        for touch in &body.touches {
            let mark = Mark {
                statement: Some(statement),
                step: Some(touch.step),
                at: Some(touch.at),
            };
            rows = rows.push(found(touch.to_string(), mark, marked, palette));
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
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill)
        .into()
}
