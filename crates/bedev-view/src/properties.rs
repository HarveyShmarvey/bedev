//! The properties: what one statement says, one row to a value, each as it
//! is written. A value is pressed to type over it.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};

use crate::edit::{self, Act, Editing, Spot};
use crate::outline::{self, Entry};
use crate::palette::Palette;
use crate::Message;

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
/// its kind, each field, each row, and what checking found on it. The
/// value `editing` names is the one being typed over.
pub fn view<'a>(
    entry: Option<&'a Entry>,
    editing: Option<&'a Editing>,
    palette: Palette,
) -> Element<'a, Message> {
    let Some(entry) = entry else {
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
    for finding in &entry.found {
        rows = rows.push(
            container(text(finding.to_string()).wrapping(Wrapping::WordOrGlyph))
                .padding([4, 8])
                .width(Fill)
                .style(move |_| palette.faulted()),
        );
    }
    scrollable(rows)
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill)
        .into()
}
