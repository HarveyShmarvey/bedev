//! The panes the window is divided into, and how they first stand.

use iced::widget::pane_grid::{Axis, Configuration, State};

/// The kinds of pane. Each kind has its word here and its contents in
/// `Window::pane`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The project's statements, to choose from.
    Outline,
    /// What the chosen statement says.
    Properties,
    /// The 3D view.
    View,
    /// The project's text.
    Text,
    /// The project's program.
    Program,
}

impl Kind {
    /// What the pane is called at its top.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Outline => "outline",
            Kind::Properties => "properties",
            Kind::View => "3D view",
            Kind::Text => "text",
            Kind::Program => "program",
        }
    }
}

/// The share of the window's width the outline first takes.
const OUTLINE: f32 = 0.24;

/// The share of the outline's column the outline itself first takes, the
/// properties having the rest.
const OVER_PROPERTIES: f32 = 0.5;

/// The share of the room beside the outline the 3D view first takes, the
/// texts having the rest.
const VIEW: f32 = 0.58;

fn split(
    axis: Axis,
    ratio: f32,
    a: Configuration<Kind>,
    b: Configuration<Kind>,
) -> Configuration<Kind> {
    Configuration::Split {
        axis,
        ratio,
        a: Box::new(a),
        b: Box::new(b),
    }
}

/// The panes as a window opens with them. On a project: the outline on
/// the left with the properties under it, the 3D view in the middle, and
/// on the right the text over the program. With no project there is
/// nothing for the others to show, and only the outline and the 3D view
/// are opened.
pub fn first(project: bool) -> State<Kind> {
    use Configuration::Pane;
    let (left, right) = if project {
        (
            split(
                Axis::Horizontal,
                OVER_PROPERTIES,
                Pane(Kind::Outline),
                Pane(Kind::Properties),
            ),
            split(
                Axis::Vertical,
                VIEW,
                Pane(Kind::View),
                split(Axis::Horizontal, 0.5, Pane(Kind::Text), Pane(Kind::Program)),
            ),
        )
    } else {
        (Pane(Kind::Outline), Pane(Kind::View))
    };
    State::with_configuration(split(Axis::Vertical, OUTLINE, left, right))
}
