//! Every colour the window draws, in one value handed down from the window.

use iced::widget::{button, container, pane_grid, scrollable, text_input};
use iced::{Border, Color, Shadow};

/// The colours of the window. Nothing that draws holds a colour of its own:
/// each is handed this and reads what it needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// What is behind everything, over the glass.
    pub behind: Color,
    pub text: Color,
    /// Text that stands beside what is read: the numbers of lines, and the
    /// names of a statement's values.
    pub quiet: Color,
    /// What a pane stands on.
    pub pane: Color,
    /// The line round a pane, and a divider the cursor is over.
    pub edge: Color,
    /// What a row of a list stands on: when it is the one chosen, when the
    /// cursor is over it, and otherwise.
    pub chosen: Color,
    pub hovered: Color,
    pub row: Color,
    /// What the lines of a text stand on when they are the chosen
    /// statement's.
    pub lit: Color,
    /// A fault in the project's file, and what a check found on a run.
    pub fault: Color,
    /// The stock in the 3D view.
    pub stock: Color,
    /// The moves of a path that cut.
    pub cuts: Color,
    /// The moves of a path that reposition.
    pub repositions: Color,
    /// The lines of a frame, a curve or a surface in the 3D view: when it
    /// is the chosen statement's, when the cursor is on it, and otherwise.
    pub drawn_chosen: Color,
    pub drawn_hovered: Color,
    pub drawn: Color,
    /// How much of what is behind them a surface's faces cover, in the
    /// same three cases. The faces have their lines' colour.
    pub face_chosen: f32,
    pub face_hovered: f32,
    pub face: f32,
    /// How much of its cover a frame, a curve or a surface keeps where the
    /// stock hides it.
    pub hidden: f32,
    /// The two solids that turn when there is no project.
    pub solids: [Color; 2],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            behind: Color::from_rgba(0.04, 0.05, 0.07, 0.35),
            text: Color::WHITE,
            quiet: Color::from_rgba(1.0, 1.0, 1.0, 0.50),
            pane: Color::from_rgba(0.10, 0.11, 0.14, 0.55),
            edge: Color::from_rgba(1.0, 1.0, 1.0, 0.18),
            chosen: Color::from_rgba(1.0, 1.0, 1.0, 0.30),
            hovered: Color::from_rgba(1.0, 1.0, 1.0, 0.16),
            row: Color::from_rgba(1.0, 1.0, 1.0, 0.06),
            lit: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
            fault: Color::from_rgb(1.0, 0.55, 0.50),
            stock: Color::from_rgb(0.66, 0.69, 0.74),
            cuts: Color::from_rgb(1.0, 0.72, 0.2),
            repositions: Color::from_rgb(0.35, 0.75, 1.0),
            drawn_chosen: Color::from_rgb(1.0, 0.30, 0.80),
            drawn_hovered: Color::from_rgb(0.65, 1.0, 0.85),
            drawn: Color::from_rgb(0.20, 0.80, 0.60),
            face_chosen: 0.35,
            face_hovered: 0.22,
            face: 0.10,
            hidden: 0.30,
            solids: [
                Color::from_rgb(0.90, 0.55, 0.20),
                Color::from_rgb(0.25, 0.60, 0.90),
            ],
        }
    }
}

/// A colour as the 3D view's shader reads it: its numbers as they stand.
pub fn floats(colour: Color) -> [f32; 4] {
    [colour.r, colour.g, colour.b, colour.a]
}

impl Palette {
    /// A pane, or a strip of one, that stands on the glass.
    pub fn glass(&self) -> container::Style {
        container::Style {
            background: Some(self.pane.into()),
            border: iced::border::rounded(10).color(self.edge).width(1),
            ..container::Style::default()
        }
    }

    /// A row of a list that can be chosen.
    pub fn row(&self, chosen: bool, status: button::Status) -> button::Style {
        let lit = match (chosen, status) {
            (true, _) => self.chosen,
            (false, button::Status::Hovered) => self.hovered,
            (false, _) => self.row,
        };
        button::Style {
            background: Some(lit.into()),
            text_color: self.text,
            border: iced::border::rounded(6),
            ..button::Style::default()
        }
    }

    /// A button beside a row of a list, which moves the row. One that
    /// cannot move it is quiet.
    pub fn mover(&self, can: bool, status: button::Status) -> button::Style {
        button::Style {
            text_color: if can { self.text } else { self.quiet },
            ..self.row(false, status)
        }
    }

    /// A value of a statement, which is pressed to type over it.
    pub fn value(&self, status: button::Status) -> button::Style {
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: lit.then_some(self.hovered.into()),
            text_color: self.text,
            border: iced::border::rounded(4),
            ..button::Style::default()
        }
    }

    /// A value while it is typed over.
    pub fn input(&self, _status: text_input::Status) -> text_input::Style {
        text_input::Style {
            background: self.row.into(),
            border: iced::border::rounded(4).color(self.edge).width(1),
            icon: self.quiet,
            placeholder: self.quiet,
            value: self.text,
            selection: self.chosen,
        }
    }

    /// The dividers between panes, and where a dragged pane would land.
    pub fn grid(&self) -> pane_grid::Style {
        pane_grid::Style {
            hovered_region: pane_grid::Highlight {
                background: self.hovered.into(),
                border: iced::border::rounded(10).color(self.edge).width(1),
            },
            picked_split: pane_grid::Line {
                color: self.chosen,
                width: 2.0,
            },
            hovered_split: pane_grid::Line {
                color: self.edge,
                width: 2.0,
            },
        }
    }

    /// A list that scrolls when it is longer than its pane.
    pub fn scroll(&self, status: scrollable::Status) -> scrollable::Style {
        let held = match status {
            scrollable::Status::Active { .. } => false,
            scrollable::Status::Hovered {
                is_vertical_scrollbar_hovered,
                ..
            } => is_vertical_scrollbar_hovered,
            scrollable::Status::Dragged { .. } => true,
        };
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: if held { self.chosen } else { self.edge }.into(),
                border: iced::border::rounded(2),
            },
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
            auto_scroll: scrollable::AutoScroll {
                background: self.pane.into(),
                border: iced::border::rounded(u32::MAX).color(self.edge).width(1),
                shadow: Shadow::default(),
                icon: self.text,
            },
        }
    }
}
