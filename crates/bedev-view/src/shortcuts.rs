//! Keyboard shortcuts reference overlay (`?` / `F1` or `View → Keyboard Shortcuts`).

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, mouse_area, opaque, row, space, text};
use iced::{Center, Color, Element, Fill, Font, Padding};

use crate::kit::{STATUS, STRONG};
use crate::palette::{Palette, SMALL};
use crate::words;
use crate::Message;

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
        title: words::shortcuts::FILE,
        items: &[
            Binding {
                keys: words::shortcuts::CTRL_O,
                does: words::shortcuts::OPEN_PROJECT,
            },
            Binding {
                keys: words::shortcuts::CTRL_N,
                does: words::shortcuts::NEW_PROJECT,
            },
            Binding {
                keys: words::shortcuts::CTRL_S,
                does: words::shortcuts::SAVE_PROGRAM,
            },
        ],
    },
    Group {
        title: words::shortcuts::EDIT,
        items: &[
            Binding {
                keys: words::shortcuts::CTRL_Z,
                does: words::shortcuts::UNDO,
            },
            Binding {
                keys: words::shortcuts::CTRL_Y,
                does: words::shortcuts::REDO,
            },
            Binding {
                keys: "+",
                does: words::shortcuts::ADD_STATEMENT,
            },
            Binding {
                keys: words::shortcuts::CTRL_D,
                does: words::shortcuts::DUPLICATE_SELECTED_RUN,
            },
            Binding {
                keys: words::shortcuts::DEL,
                does: words::shortcuts::REMOVE_SELECTED_STATEMENT,
            },
            Binding {
                keys: words::shortcuts::ALT_UP_DOWN,
                does: words::shortcuts::MOVE_STATEMENT_EARLIER_LATER,
            },
        ],
    },
];

pub const RIGHT_GROUPS: &[Group] = &[
    Group {
        title: words::shortcuts::NAVIGATION,
        items: &[
            Binding {
                keys: words::shortcuts::CTRL_F,
                does: words::shortcuts::FILTER_OUTLINE,
            },
            Binding {
                keys: words::shortcuts::UP_DOWN,
                does: words::shortcuts::SELECT_PREVIOUS_NEXT_STATEMENT,
            },
            Binding {
                keys: words::shortcuts::SHIFT_CLICK,
                does: words::shortcuts::MULTI_SELECT_IN_OUTLINE_OR_3D,
            },
            Binding {
                keys: words::shortcuts::ESC,
                does: words::shortcuts::CLOSE_MENU_CLEAR_FILTER_OR_CLEAR,
            },
            Binding {
                keys: words::shortcuts::F1,
                does: words::shortcuts::SHOW_OR_HIDE_KEYBOARD_SHORTCUTS,
            },
        ],
    },
    Group {
        title: words::shortcuts::VIEW_AND_PLAYBACK,
        items: &[
            Binding {
                keys: words::shortcuts::DRAG,
                does: words::shortcuts::ORBIT_CAMERA,
            },
            Binding {
                keys: words::shortcuts::RIGHT_MID_DRAG,
                does: words::shortcuts::PAN_CAMERA,
            },
            Binding {
                keys: words::shortcuts::SCROLL,
                does: words::shortcuts::ZOOM_CAMERA,
            },
            Binding {
                keys: words::shortcuts::F,
                does: words::shortcuts::FIT_WHOLE_PROJECT_IN_3D_VIEW,
            },
            Binding {
                keys: words::shortcuts::SPACE,
                does: words::shortcuts::PLAY_OR_PAUSE_RUN,
            },
            Binding {
                keys: words::shortcuts::LEFT_RIGHT,
                does: words::shortcuts::STEP_BACKWARD_FORWARD,
            },
            Binding {
                keys: words::shortcuts::HOME_END,
                does: words::shortcuts::JUMP_TO_FIRST_LAST_STEP,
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
        text(words::shortcuts::KEYBOARD_SHORTCUTS)
            .size(14)
            .font(STRONG)
            .color(palette.text)
            .wrapping(Wrapping::None),
        space::horizontal(),
        text(words::shortcuts::ESC_TO_CLOSE)
            .size(STATUS)
            .color(palette.quiet)
            .wrapping(Wrapping::None),
        button(
            text(words::shortcuts::CLOSE)
                .size(STATUS)
                .wrapping(Wrapping::None)
        )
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
