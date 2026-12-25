//! Keyboard shortcuts reference overlay (`?` / `F1` or `View → Keyboard Shortcuts`).

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, mouse_area, opaque, row, space, text};
use iced::{Center, Color, Element, Fill, Font, Padding};

use crate::palette::{Palette, SMALL};
use crate::{Message, STATUS, STRONG};

/// One row of the shortcuts reference table.
pub struct Binding {
    pub keys: &'static str,
    pub does: &'static str,
}

/// A titled group of shortcuts.
pub struct Group {
    pub title: &'static str,
    pub items: &'static [Binding],
}

pub const LEFT_GROUPS: &[Group] = &[
    Group {
        title: "File",
        items: &[
            Binding {
                keys: "Ctrl+O",
                does: "Open project",
            },
            Binding {
                keys: "Ctrl+N",
                does: "New project",
            },
            Binding {
                keys: "Ctrl+S",
                does: "Save program",
            },
        ],
    },
    Group {
        title: "Edit",
        items: &[
            Binding {
                keys: "Ctrl+Z",
                does: "Undo",
            },
            Binding {
                keys: "Ctrl+Y",
                does: "Redo",
            },
            Binding {
                keys: "+",
                does: "Add statement",
            },
            Binding {
                keys: "Ctrl+D",
                does: "Duplicate selected run",
            },
            Binding {
                keys: "Del",
                does: "Remove selected statement",
            },
            Binding {
                keys: "Alt+Up / Down",
                does: "Move statement earlier / later",
            },
        ],
    },
];

pub const RIGHT_GROUPS: &[Group] = &[
    Group {
        title: "Navigation",
        items: &[
            Binding {
                keys: "Ctrl+F",
                does: "Filter outline",
            },
            Binding {
                keys: "Up / Down",
                does: "Select previous / next statement",
            },
            Binding {
                keys: "Shift+Click",
                does: "Multi-select in outline or 3D view",
            },
            Binding {
                keys: "Esc",
                does: "Close menu, clear filter, or clear selection",
            },
            Binding {
                keys: "? / F1",
                does: "Show or hide keyboard shortcuts",
            },
        ],
    },
    Group {
        title: "3D View & Playback",
        items: &[
            Binding {
                keys: "Drag",
                does: "Orbit camera",
            },
            Binding {
                keys: "Right / Mid Drag",
                does: "Pan camera",
            },
            Binding {
                keys: "Scroll",
                does: "Zoom camera",
            },
            Binding {
                keys: "F",
                does: "Fit whole project in 3D view",
            },
            Binding {
                keys: "Space",
                does: "Play or pause run",
            },
            Binding {
                keys: "Left / Right",
                does: "Step backward / forward",
            },
            Binding {
                keys: "Home / End",
                does: "Jump to first / last step",
            },
        ],
    },
];

fn keycap<'a>(keys: &'a str, palette: Palette) -> Element<'a, Message> {
    container(
        text(keys)
            .size(STATUS)
            .font(Font::MONOSPACE)
            .color(palette.text)
            .wrapping(Wrapping::None),
    )
    .padding([2, 6])
    .style(move |_| container::Style {
        background: Some(palette.surface.into()),
        border: iced::border::rounded(SMALL).color(palette.edge).width(1),
        ..container::Style::default()
    })
    .into()
}

fn group_view<'a>(group: &Group, palette: Palette) -> Element<'a, Message> {
    let mut col = column![text(group.title.to_uppercase())
        .size(STATUS)
        .font(STRONG)
        .color(palette.quiet)
        .wrapping(Wrapping::None)]
    .spacing(5);
    for item in group.items {
        col = col.push(
            row![
                text(item.does)
                    .size(STATUS)
                    .color(palette.text)
                    .wrapping(Wrapping::None),
                space::horizontal(),
                keycap(item.keys, palette),
            ]
            .spacing(12)
            .align_y(Center),
        );
    }
    col.into()
}

/// Centered modal overlay listing keyboard shortcuts, with click-outside dismissal.
pub fn overlay<'a>(palette: Palette) -> Element<'a, Message> {
    let header = row![
        text("Keyboard Shortcuts")
            .size(14)
            .font(STRONG)
            .color(palette.text)
            .wrapping(Wrapping::None),
        space::horizontal(),
        text("Esc to close")
            .size(STATUS)
            .color(palette.quiet)
            .wrapping(Wrapping::None),
        button(text("\u{d7}").size(STATUS).wrapping(Wrapping::None))
            .on_press(Message::Shortcuts(false))
            .padding([1, 6])
            .style(move |_, status| palette.small(true, status)),
    ]
    .spacing(8)
    .align_y(Center);

    let rule = container(space::horizontal().height(1))
        .width(Fill)
        .style(move |_| palette.rule());

    let left = column(
        LEFT_GROUPS
            .iter()
            .map(|g| group_view(g, palette))
            .collect::<Vec<_>>(),
    )
    .spacing(14)
    .width(Fill);

    let right = column(
        RIGHT_GROUPS
            .iter()
            .map(|g| group_view(g, palette))
            .collect::<Vec<_>>(),
    )
    .spacing(14)
    .width(Fill);

    let body = row![left, right].spacing(24);
    let card = container(column![header, rule, body].spacing(10))
        .padding(Padding::from([14, 16]))
        .max_width(680)
        .style(move |_| palette.menu());

    let centered = container(opaque(card))
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .center_y(Fill)
        .padding(24)
        .style(move |_| container::Style {
            background: Some(
                Color {
                    a: 0.38,
                    ..Color::BLACK
                }
                .into(),
            ),
            ..container::Style::default()
        });

    mouse_area(centered)
        .on_press(Message::Shortcuts(false))
        .into()
}
