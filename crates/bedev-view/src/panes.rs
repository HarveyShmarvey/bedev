//! The panes the window is divided into, and how they first stand.

use iced::widget::pane_grid::{Axis, Configuration, State};

/// The kinds of pane. Each kind has its word here and its contents in
/// `Window::pane`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The project's statements, to choose from.
    Outline,
    /// The 3D view.
    View,
}

impl Kind {
    /// What the pane is called at its top.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Outline => "outline",
            Kind::View => "3D view",
        }
    }
}

/// The share of the window's width the outline first takes.
const OUTLINE: f32 = 0.28;

/// The panes as a window opens with them: the outline on the left and the
/// 3D view taking the rest.
pub fn first() -> State<Kind> {
    State::with_configuration(Configuration::Split {
        axis: Axis::Vertical,
        ratio: OUTLINE,
        a: Box::new(Configuration::Pane(Kind::Outline)),
        b: Box::new(Configuration::Pane(Kind::View)),
    })
}
