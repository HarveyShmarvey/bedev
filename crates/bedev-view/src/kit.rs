//! The small widgets the panes share, and the sizes and spacings they are
//! laid out by.

use iced::widget::text::Wrapping;
use iced::widget::{column, container, space, text};
use iced::{Element, Fill, Font};

use crate::palette::Palette;
use crate::words;
use crate::Message;

/// A small round mark: filled when `on`, and a ring otherwise.
pub(crate) fn dot<'a>(colour: iced::Color, on: bool, palette: Palette) -> Element<'a, Message> {
    container(iced::widget::Space::new().width(7).height(7))
        .style(move |_| container::Style {
            background: on.then_some(colour.into()),
            border: iced::border::rounded(4)
                .color(if on { colour } else { palette.quiet })
                .width(1),
            ..container::Style::default()
        })
        .into()
}

/// What a pane that shows something of a project says when there is none.
pub(crate) fn no_project<'a>(palette: Palette) -> Element<'a, Message> {
    column![
        text(words::kit::NO_PROJECT).color(palette.quiet),
        space::vertical()
    ]
    .into()
}

/// The size of the words the window's own text is written in, when
/// nothing says otherwise.
pub(crate) const WORDS: f32 = 13.5;

/// The size of the lines that say how the window itself is doing, and of
/// what stands at the right of a pane's top.
pub(crate) const STATUS: f32 = 12.0;

/// The size of a tab's word, and the letters it is written in.
pub(crate) const TAB: f32 = 12.0;
pub(crate) const STRONG: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..Font::DEFAULT
};

/// The width of the gap between two panes, and round them all.
pub(crate) const GAP: f32 = 4.0;

/// How far a pane's contents stand inside it.
pub(crate) const INSIDE: f32 = 10.0;

/// The least width and height a pane is resized to.
pub(crate) const SMALLEST: f32 = 120.0;

/// A line of the size the window says how it is doing in, which is not
/// broken.
pub(crate) fn small<'a>(
    said: impl text::IntoFragment<'a>,
) -> text::Text<'a, iced::Theme, iced::Renderer> {
    text(said).size(STATUS).wrapping(Wrapping::None)
}

/// What says a fault, or why a change was refused.
pub(crate) fn said<'a>(what: String, palette: Palette) -> Element<'a, Message> {
    container(text(what).wrapping(Wrapping::WordOrGlyph))
        .padding([6, 10])
        .width(Fill)
        .style(move |_| palette.faulted())
        .into()
}
