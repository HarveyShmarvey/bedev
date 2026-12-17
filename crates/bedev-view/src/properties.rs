//! The properties: what one statement says, one row to a value, each as it
//! is written.

use iced::widget::text::Wrapping;
use iced::widget::{column, row, scrollable, space, text};
use iced::{Element, Fill};

use crate::outline::{self, Entry};
use crate::palette::Palette;
use crate::Message;

/// How wide the column of the values' names is.
const NAMES: f32 = 84.0;

/// One row: a name, and the value that goes by it.
fn value<'a>(name: &'a str, value: &'a str, palette: Palette) -> Element<'a, Message> {
    row![
        text(name)
            .color(palette.quiet)
            .width(NAMES)
            .wrapping(Wrapping::None),
        text(value).wrapping(Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .into()
}

/// What the chosen statement says: its word and what the outline calls it,
/// its kind, each field, each row, and what checking found on it.
pub fn view<'a>(entry: Option<&'a Entry>, palette: Palette) -> Element<'a, Message> {
    let Some(entry) = entry else {
        return column![
            text("nothing chosen").color(palette.quiet),
            space::vertical()
        ]
        .into();
    };
    let placed = &entry.placed;
    let called = match (&entry.label, &placed.value) {
        (Some(label), _) => label.as_str(),
        (None, Some(value)) => value.text.as_str(),
        (None, None) => "",
    };
    let mut rows = column![row![
        text(outline::word(placed.line)).width(NAMES),
        text(called).wrapping(Wrapping::WordOrGlyph)
    ]
    .spacing(8)]
    .spacing(6);
    if let Some(kind) = &placed.kind {
        rows = rows.push(value("kind", &kind.text, palette));
    }
    for field in &placed.fields {
        rows = rows.push(value(&field.name, &field.value.text, palette));
    }
    for written in &placed.rows {
        rows = rows.push(value("", &written.text, palette));
    }
    for finding in &entry.found {
        rows = rows.push(
            text(finding.to_string())
                .color(palette.fault)
                .wrapping(Wrapping::WordOrGlyph),
        );
    }
    scrollable(rows)
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill)
        .into()
}
