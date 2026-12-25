//! Every colour the window draws, in one value handed down from the window.
//! It is made from a theme, and then from the colours the user gave of
//! their own.

use iced::widget::{button, container, pane_grid, scrollable, slider, text_input};
use iced::{Border, Color, Shadow, Vector};

use crate::leftover::{Band, Thick};
use crate::look::Backdrop;
use crate::theme::{contrast, mix, readable, Theme};
use crate::todo::Done;

/// What a colour of the window is for. Each goes by a word, which is how a
/// colour of the user's own names the one it stands in for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Behind,
    Pane,
    Text,
    Quiet,
    Edge,
    Accent,
    Chosen,
    Hovered,
    Row,
    Lit,
    Fault,
    Stock,
    Cuts,
    Repositions,
    ToolFlutes,
    ToolBody,
    ToolHolder,
    Drawn,
    DrawnChosen,
    DrawnHovered,
    Marked,
    SolidLarge,
    SolidSmall,
    CloudFirst,
    CloudSecond,
    CloudThird,
}

impl Role {
    pub const ALL: [Role; 26] = [
        Role::Behind,
        Role::Pane,
        Role::Text,
        Role::Quiet,
        Role::Edge,
        Role::Accent,
        Role::Chosen,
        Role::Hovered,
        Role::Row,
        Role::Lit,
        Role::Fault,
        Role::Stock,
        Role::Cuts,
        Role::Repositions,
        Role::ToolFlutes,
        Role::ToolBody,
        Role::ToolHolder,
        Role::Drawn,
        Role::DrawnChosen,
        Role::DrawnHovered,
        Role::Marked,
        Role::SolidLarge,
        Role::SolidSmall,
        Role::CloudFirst,
        Role::CloudSecond,
        Role::CloudThird,
    ];

    /// The word the role goes by, which has no space in it.
    pub fn word(self) -> &'static str {
        match self {
            Role::Behind => "behind",
            Role::Pane => "pane",
            Role::Text => "text",
            Role::Quiet => "quiet",
            Role::Edge => "edge",
            Role::Accent => "accent",
            Role::Chosen => "chosen",
            Role::Hovered => "hovered",
            Role::Row => "row",
            Role::Lit => "lit",
            Role::Fault => "fault",
            Role::Stock => "stock",
            Role::Cuts => "cuts",
            Role::Repositions => "repositions",
            Role::ToolFlutes => "tool-flutes",
            Role::ToolBody => "tool-body",
            Role::ToolHolder => "tool-holder",
            Role::Drawn => "drawing",
            Role::DrawnChosen => "drawing-chosen",
            Role::DrawnHovered => "drawing-hovered",
            Role::Marked => "marked",
            Role::SolidLarge => "solid-large",
            Role::SolidSmall => "solid-small",
            Role::CloudFirst => "cloud-1",
            Role::CloudSecond => "cloud-2",
            Role::CloudThird => "cloud-3",
        }
    }

    /// The role that goes by this word, if one does.
    pub fn named(word: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|role| role.word() == word)
    }
}

/// A colour as it is typed: `#` and six hex digits, or eight when it says
/// how much it covers of what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hex {
    pub rgb: [u8; 3],
    pub cover: Option<u8>,
}

impl Hex {
    /// The colour a text types, if it types one.
    pub fn read(typed: &str) -> Option<Hex> {
        let digits = typed.strip_prefix('#')?;
        if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
        Some(Hex {
            rgb: [byte(0)?, byte(2)?, byte(4)?],
            cover: if digits.len() == 8 { byte(6) } else { None },
        })
    }

    /// How a colour is typed. One that covers everything behind it is
    /// typed without its cover.
    pub fn of(colour: Color) -> Hex {
        let [r, g, b, a] = colour.into_rgba8();
        Hex {
            rgb: [r, g, b],
            cover: (a < 255).then_some(a),
        }
    }

    /// The colour typed, in the place of `was`. One typed without its
    /// cover covers as much as `was` did.
    pub fn over(self, was: Color) -> Color {
        let [r, g, b] = self.rgb;
        match self.cover {
            Some(cover) => Color::from_rgba8(r, g, b, f32::from(cover) / 255.0),
            None => Color::from_rgba8(r, g, b, was.a),
        }
    }
}

impl std::fmt::Display for Hex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [r, g, b] = self.rgb;
        write!(f, "#{r:02x}{g:02x}{b:02x}")?;
        match self.cover {
            Some(cover) => write!(f, "{cover:02x}"),
            None => Ok(()),
        }
    }
}

/// The colours the user gave of their own, each in the place of a role's.
/// They are kept in the roles' order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Own(Vec<(Role, Hex)>);

impl Own {
    /// Gives a role a colour of the user's own, or with nothing gives it
    /// back to the theme.
    pub fn set(&mut self, role: Role, colour: Option<Hex>) {
        self.0.retain(|(given, _)| *given != role);
        if let Some(colour) = colour {
            self.0.push((role, colour));
            self.0.sort_by_key(|(role, _)| *role);
        }
    }

    pub fn get(&self, role: Role) -> Option<Hex> {
        self.0
            .iter()
            .find(|(given, _)| *given == role)
            .map(|(_, colour)| *colour)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Role, Hex)> + '_ {
        self.0.iter().copied()
    }
}

/// The colours of the window. Nothing that draws holds a colour of its own:
/// each is handed this and reads what it needs.
/// Syntax-highlighting colours derived from the active theme with guaranteed
/// contrast against the pane ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntaxColors {
    pub keyword: Color,
    pub kind: Color,
    pub field: Color,
    pub string: Color,
    pub number: Color,
    pub cut: Color,
    pub rapid: Color,
    pub comment: Color,
}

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
    /// A slightly raised neutral surface inside a pane: section headers, cards.
    pub surface: Color,
    /// The line round a pane, and a divider the cursor is over.
    pub edge: Color,
    /// What marks the one thing attended to: the tab in front, what is
    /// switched on, where the keyboard is.
    pub accent: Color,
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
    /// What is on its way to a fault and is none yet.
    pub warns: Color,
    /// What checked cleanly.
    pub ok: Color,
    /// The stock in the 3D view, and the finished part.
    pub stock: Color,
    /// How much of its cover the stock keeps while the finished part is
    /// shown inside it.
    pub glass: f32,
    /// The moves of a path that cut.
    pub cuts: Color,
    /// The moves of a path that reposition.
    pub repositions: Color,
    /// How much of its cover a move keeps that the tool has yet to make,
    /// while a run is played. It shows through the stock.
    pub to_come: f32,
    /// The tool that stands on a run's path: what of it cuts, its neck
    /// and shank, and what holds it. Each covers less than all of what is
    /// behind it, so the path under the tool shows.
    pub tool_flutes: Color,
    pub tool_body: Color,
    pub tool_holder: Color,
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
    /// How much of its cover a surface or a hole that no run is pointed
    /// at keeps, lines and faces alike, while it is not attended to.
    pub idle: f32,
    /// What marks a place in the 3D view: where a check found something,
    /// or where material is left standing.
    pub marked: Color,
    /// The two solids that turn when there is no project.
    pub solids: [Color; 2],
    /// What the clouds behind the panes are tinted with.
    pub clouds: [Color; 3],
    /// Syntax-highlighting colours for `.part` and G-code panes.
    pub syntax: SyntaxColors,
}

impl Default for Palette {
    fn default() -> Self {
        Self::of(&crate::theme::THEMES[0], &Own::default())
    }
}

/// The least a pane's quiet text stands apart from the pane.
pub const QUIET_APART: f32 = 4.0;

/// The least what says a fault stands apart from the ground it is on.
pub const FAULT_APART: f32 = 3.0;

/// The least a part of the tool stands apart from the stock.
pub const TOOL_APART: f32 = 1.4;

/// The least what marks a place stands apart from the stock.
pub const MARK_APART: f32 = 1.4;

/// How much of what is behind it the tool covers.
const TOOL: f32 = 0.62;

/// A colour as the 3D view's shaders read it: as light adds up, which is
/// how the graphics card keeps the window's picture.
pub fn floats(colour: Color) -> [f32; 4] {
    colour.into_linear()
}

impl Palette {
    /// The colours a theme gives for the default solid backdrop, with the
    /// user's own in their places.
    pub fn of(theme: &Theme, own: &Own) -> Self {
        Self::of_backdrop(theme, own, Backdrop::Solid)
    }

    /// The colours a theme gives for `backdrop`, with the user's own in
    /// their places.
    pub fn of_backdrop(theme: &Theme, own: &Own, backdrop: Backdrop) -> Self {
        let (behind_cover, pane_cover, edge_cover) = match backdrop {
            Backdrop::Solid => (1.0, 1.0, if theme.dark { 0.18 } else { 0.24 }),
            Backdrop::Glass => (
                if theme.dark { 0.55 } else { 0.60 },
                if theme.dark { 0.88 } else { 0.92 },
                if theme.dark { 0.13 } else { 0.20 },
            ),
        };
        let soft = |colour: Color, cover: f32| Color { a: cover, ..colour };
        // Keep pane wells visually distinct in solid mode even on themes
        // whose base behind and pane share one hex value (e.g. Nord, Solarized Dark).
        let behind_base = if backdrop == Backdrop::Solid && theme.behind == theme.pane {
            mix(
                theme.behind,
                Color::BLACK,
                if theme.dark { 0.24 } else { 0.06 },
            )
        } else {
            theme.behind
        };
        let surface_base = mix(
            theme.pane,
            theme.text,
            if theme.dark { 0.055 } else { 0.045 },
        );
        let stock = mix(theme.pane, theme.text, if theme.dark { 0.42 } else { 0.25 });
        // On light themes, keep lines over stock clearly legible.
        let over_stock = |colour: Color| {
            if theme.dark {
                colour
            } else {
                readable(colour, theme.text, stock, 2.2)
            }
        };
        // A part of the tool is its own colour, or the nearest to it on
        // the way to the text's that stands apart from the stock.
        let tool = |colour: Color| soft(readable(colour, theme.text, stock, TOOL_APART), TOOL);
        let code = |colour: Color| readable(colour, theme.text, theme.pane, QUIET_APART);
        let quiet = readable(theme.quiet, theme.text, theme.pane, QUIET_APART);
        let warns = readable(theme.orange, theme.text, theme.pane, FAULT_APART);
        let ok = readable(theme.green, theme.text, theme.pane, FAULT_APART);
        let mut palette = Self {
            behind: soft(behind_base, behind_cover),
            text: theme.text,
            quiet,
            pane: soft(theme.pane, pane_cover),
            surface: soft(surface_base, pane_cover),
            edge: soft(theme.text, edge_cover),
            accent: theme.accent,
            chosen: soft(theme.accent, 0.18),
            hovered: soft(theme.text, 0.08),
            row: soft(theme.text, 0.04),
            lit: soft(theme.accent, 0.12),
            fault: theme.red,
            warns,
            ok,
            stock,
            glass: 0.22,
            cuts: over_stock(theme.yellow),
            repositions: over_stock(theme.blue),
            to_come: 0.35,
            tool_flutes: tool(theme.orange),
            tool_body: tool(mix(theme.pane, theme.text, 0.9)),
            tool_holder: tool(mix(theme.pane, theme.text, 0.68)),
            drawn_chosen: over_stock(theme.purple),
            drawn_hovered: over_stock(theme.cyan),
            drawn: over_stock(theme.green),
            face_chosen: 0.35,
            face_hovered: 0.22,
            face: 0.10,
            hidden: 0.30,
            idle: 0.45,
            marked: readable(theme.red, theme.text, stock, MARK_APART),
            solids: [theme.orange, theme.blue],
            clouds: [theme.accent, theme.purple, theme.green],
            syntax: SyntaxColors {
                keyword: code(theme.purple),
                kind: code(theme.cyan),
                field: code(theme.blue),
                string: code(theme.green),
                number: code(theme.orange),
                cut: code(theme.yellow),
                rapid: code(theme.blue),
                comment: quiet,
            },
        };
        for (role, colour) in own.iter() {
            let slot = palette.slot(role);
            *slot = colour.over(*slot);
        }
        palette
    }

    fn slot(&mut self, role: Role) -> &mut Color {
        match role {
            Role::Behind => &mut self.behind,
            Role::Pane => &mut self.pane,
            Role::Text => &mut self.text,
            Role::Quiet => &mut self.quiet,
            Role::Edge => &mut self.edge,
            Role::Accent => &mut self.accent,
            Role::Chosen => &mut self.chosen,
            Role::Hovered => &mut self.hovered,
            Role::Row => &mut self.row,
            Role::Lit => &mut self.lit,
            Role::Fault => &mut self.fault,
            Role::Stock => &mut self.stock,
            Role::Cuts => &mut self.cuts,
            Role::Repositions => &mut self.repositions,
            Role::ToolFlutes => &mut self.tool_flutes,
            Role::ToolBody => &mut self.tool_body,
            Role::ToolHolder => &mut self.tool_holder,
            Role::Drawn => &mut self.drawn,
            Role::DrawnChosen => &mut self.drawn_chosen,
            Role::DrawnHovered => &mut self.drawn_hovered,
            Role::Marked => &mut self.marked,
            Role::SolidLarge => &mut self.solids[0],
            Role::SolidSmall => &mut self.solids[1],
            Role::CloudFirst => &mut self.clouds[0],
            Role::CloudSecond => &mut self.clouds[1],
            Role::CloudThird => &mut self.clouds[2],
        }
    }

    /// The colour a role has.
    pub fn get(&self, role: Role) -> Color {
        let mut palette = *self;
        *palette.slot(role)
    }

    /// A pane in the grid, with a subtle accent border when it holds keyboard
    /// focus.
    pub fn pane(&self, active: bool) -> container::Style {
        let edge = if active {
            Color {
                a: 0.45,
                ..self.accent
            }
        } else {
            self.edge
        };
        container::Style {
            background: Some(self.pane.into()),
            border: iced::border::rounded(ROUND).color(edge).width(1),
            ..container::Style::default()
        }
    }

    /// The strip along the window's bottom, which says how it is doing.
    pub fn status(&self) -> container::Style {
        container::Style {
            background: Some(self.pane.into()),
            text_color: Some(self.quiet),
            border: iced::border::rounded(SMALL).color(self.edge).width(1),
            ..container::Style::default()
        }
    }

    /// A tab at a pane's top: the one in front, or one behind it.
    pub fn tab(&self, front: bool, status: button::Status) -> button::Style {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: (over && !front).then_some(self.hovered.into()),
            text_color: if front || over { self.text } else { self.quiet },
            border: iced::border::rounded(SMALL),
            ..button::Style::default()
        }
    }

    /// The line under the tab in front.
    pub fn under_tab(&self, front: bool) -> container::Style {
        container::Style {
            background: front.then_some(self.accent.into()),
            border: iced::border::rounded(1),
            ..container::Style::default()
        }
    }

    /// A row of a list that can be chosen.
    pub fn row(&self, chosen: bool, status: button::Status) -> button::Style {
        let lit = match (chosen, status) {
            (true, _) => self.chosen,
            (false, button::Status::Hovered | button::Status::Pressed) => self.hovered,
            (false, _) => self.row,
        };
        // The chosen row has a line round it besides, which shows where a
        // theme's own mark of it is faint.
        let line = if chosen {
            Color {
                a: 0.55,
                ..self.accent
            }
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(lit.into()),
            text_color: self.text,
            border: iced::border::rounded(SMALL).color(line).width(1),
            ..button::Style::default()
        }
    }

    /// A small button that does one thing: beside a row of a list, or at a
    /// pane's top. One that can do nothing is quiet.
    pub fn small(&self, can: bool, status: button::Status) -> button::Style {
        let over = can && matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(if over { self.hovered } else { self.row }.into()),
            text_color: if can { self.text } else { self.quiet },
            border: iced::border::rounded(SMALL)
                .color(if can { self.edge } else { Color::TRANSPARENT })
                .width(1),
            ..button::Style::default()
        }
    }

    /// A primary action button filled with the theme's accent and automatic
    /// high-contrast ink.
    pub fn primary(&self, can: bool, status: button::Status) -> button::Style {
        if !can {
            return self.small(false, status);
        }
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let fill = if over {
            mix(self.accent, self.text, 0.14)
        } else {
            self.accent
        };
        let ink = if contrast(Color::BLACK, fill) >= contrast(Color::WHITE, fill) {
            Color::BLACK
        } else {
            Color::WHITE
        };
        button::Style {
            background: Some(fill.into()),
            text_color: ink,
            border: iced::border::rounded(SMALL).color(self.accent).width(1),
            ..button::Style::default()
        }
    }

    /// A destructive small button (such as remove): quiet until hovered, then
    /// tinted with the fault colour.
    pub fn danger(&self, can: bool, status: button::Status) -> button::Style {
        let over = can && matches!(status, button::Status::Hovered | button::Status::Pressed);
        if !over {
            return self.small(can, status);
        }
        button::Style {
            background: Some(
                Color {
                    a: 0.18,
                    ..self.fault
                }
                .into(),
            ),
            text_color: self.fault_said(0.18),
            border: iced::border::rounded(SMALL)
                .color(Color {
                    a: 0.65,
                    ..self.fault
                })
                .width(1),
            ..button::Style::default()
        }
    }

    /// Clean verification badge tinted with the theme's green status colour.
    pub fn status_ok(&self, status: button::Status) -> button::Style {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(
                Color {
                    a: if over { 0.22 } else { 0.13 },
                    ..self.ok
                }
                .into(),
            ),
            text_color: self.ok,
            border: iced::border::rounded(SMALL)
                .color(Color {
                    a: if over { 0.70 } else { 0.45 },
                    ..self.ok
                })
                .width(1),
            ..button::Style::default()
        }
    }

    /// Something that is switched on or off, or one of a few of which one
    /// is on.
    pub fn switch(&self, on: bool, status: button::Status) -> button::Style {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let ground = match (on, over) {
            (true, _) => self.chosen,
            (false, true) => self.hovered,
            (false, false) => self.row,
        };
        button::Style {
            background: Some(ground.into()),
            text_color: if on || over { self.text } else { self.quiet },
            border: iced::border::rounded(SMALL)
                .color(if on { self.accent } else { self.edge })
                .width(1),
            ..button::Style::default()
        }
    }

    /// A top-bar menu trigger (app logo menu button or inline File/Edit/View
    /// menu item): clean and borderless at rest, highlighted when hovered or
    /// open.
    pub fn menu_trigger(&self, open: bool, status: button::Status) -> button::Style {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = match (open, over) {
            (true, _) => Some(self.chosen.into()),
            (false, true) => Some(self.hovered.into()),
            (false, false) => None,
        };
        let border_color = if open {
            Color {
                a: 0.45,
                ..self.accent
            }
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background,
            text_color: if open || over { self.text } else { self.quiet },
            border: iced::border::rounded(SMALL).color(border_color).width(1),
            ..button::Style::default()
        }
    }

    /// The dropdown surface of an open menu.
    pub fn menu(&self) -> container::Style {
        container::Style {
            background: Some(
                Color {
                    a: 0.98,
                    ..self.pane
                }
                .into(),
            ),
            text_color: Some(self.text),
            border: iced::border::rounded(ROUND).color(self.edge).width(1),
            shadow: Shadow {
                color: Color::from_rgba8(0, 0, 0, 0.36),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 12.0,
            },
            ..container::Style::default()
        }
    }

    /// One actionable row inside a dropdown menu.
    pub fn menu_item(&self, enabled: bool, status: button::Status) -> button::Style {
        let over = enabled && matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: over.then_some(self.chosen.into()),
            text_color: if enabled { self.text } else { self.quiet },
            border: iced::border::rounded(SMALL),
            ..button::Style::default()
        }
    }

    /// A thin horizontal separator inside a dropdown menu.
    pub fn rule(&self) -> container::Style {
        container::Style {
            background: Some(self.edge.into()),
            ..container::Style::default()
        }
    }

    /// The bar a run is scrubbed along: what of it is done up to the
    /// playhead, and the rest.
    pub fn bar(&self, status: slider::Status) -> slider::Style {
        let held = matches!(status, slider::Status::Hovered | slider::Status::Dragged);
        slider::Style {
            rail: slider::Rail {
                backgrounds: (self.accent.into(), self.edge.into()),
                width: 4.0,
                border: iced::border::rounded(2),
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: 6.0 },
                background: if held { self.text } else { self.accent }.into(),
                border_width: 1.0,
                border_color: self.edge,
            },
        }
    }

    /// A value of a statement, which is pressed to type over it.
    pub fn value(&self, status: button::Status) -> button::Style {
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: lit.then_some(self.hovered.into()),
            text_color: self.text,
            border: iced::border::rounded(SMALL),
            ..button::Style::default()
        }
    }

    /// A small mark beside a value that is pressed to put something in or
    /// take the value out: quiet until the cursor is on it.
    pub fn aside(&self, status: button::Status) -> button::Style {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: over.then_some(self.hovered.into()),
            text_color: if over { self.text } else { self.quiet },
            border: iced::border::rounded(SMALL),
            ..button::Style::default()
        }
    }

    /// What such marks stand on where they lie over a value: the pane,
    /// covering what is under it.
    pub fn over(&self) -> container::Style {
        container::Style {
            background: Some(
                Color {
                    a: 1.0,
                    ..self.pane
                }
                .into(),
            ),
            border: iced::border::rounded(SMALL),
            ..container::Style::default()
        }
    }

    /// A floating tooltip or popover.
    pub fn tooltip(&self) -> container::Style {
        container::Style {
            background: Some(
                Color {
                    a: 0.96,
                    ..self.pane
                }
                .into(),
            ),
            text_color: Some(self.text),
            border: iced::border::rounded(SMALL).color(self.edge).width(1),
            shadow: Shadow {
                color: Color::from_rgba8(0, 0, 0, 0.28),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 8.0,
            },
            ..container::Style::default()
        }
    }

    /// A floating card or banner overlaid on the 3D viewport: nearly opaque
    /// so text stays crisp over stock, paths, and tools.
    pub fn overlay(&self) -> container::Style {
        container::Style {
            background: Some(
                Color {
                    a: 0.96,
                    ..self.pane
                }
                .into(),
            ),
            text_color: Some(self.text),
            border: iced::border::rounded(ROUND).color(self.edge).width(1),
            shadow: Shadow {
                color: Color::from_rgba8(0, 0, 0, 0.30),
                offset: Vector::new(0.0, 2.0),
                blur_radius: 10.0,
            },
            ..container::Style::default()
        }
    }

    /// What a window on no project says in the middle of its 3D view: a
    /// pane's ground, edged as what is chosen is while a file is held
    /// over the window.
    pub fn invite(&self, lit: bool) -> container::Style {
        container::Style {
            background: Some(
                Color {
                    a: 0.96,
                    ..self.pane
                }
                .into(),
            ),
            text_color: Some(self.text),
            border: iced::border::rounded(ROUND)
                .color(if lit { self.accent } else { self.edge })
                .width(if lit { 2 } else { 1 }),
            shadow: Shadow {
                color: Color::from_rgba8(0, 0, 0, 0.32),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 14.0,
            },
            ..container::Style::default()
        }
    }

    /// A contextual card inside properties (target link, machine summary):
    /// raised neutral surface so selected items keep the accent highlight.
    pub fn card(&self) -> container::Style {
        container::Style {
            background: Some(self.surface.into()),
            text_color: Some(self.text),
            border: iced::border::rounded(SMALL).color(self.edge).width(1),
            ..container::Style::default()
        }
    }

    /// A collapsible section header in the outline: neutral raised surface so
    /// sections group cleanly without competing with the chosen row's accent.
    pub fn section_header(&self, status: button::Status) -> button::Style {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(if over { self.hovered } else { self.surface }.into()),
            text_color: self.text,
            border: iced::border::rounded(SMALL).color(self.edge).width(1),
            ..button::Style::default()
        }
    }

    /// An item row in the outline: uncolored at rest so section headers and
    /// the chosen row carry the visual highlight.
    pub fn outline_row(&self, chosen: bool, status: button::Status) -> button::Style {
        let background = match (chosen, status) {
            (true, _) => Some(self.chosen.into()),
            (false, button::Status::Hovered | button::Status::Pressed) => Some(self.hovered.into()),
            (false, _) => None,
        };
        let line = if chosen {
            Color {
                a: 0.55,
                ..self.accent
            }
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background,
            text_color: self.text,
            border: iced::border::rounded(SMALL).color(line).width(1),
            ..button::Style::default()
        }
    }

    /// A fading informational pill overlaid on the 3D viewport.
    pub fn toast(&self, alpha: f32) -> container::Style {
        let alpha = alpha.clamp(0.0, 1.0);
        container::Style {
            background: Some(
                Color {
                    a: 0.94 * alpha,
                    ..self.pane
                }
                .into(),
            ),
            text_color: Some(Color {
                a: alpha,
                ..self.text
            }),
            border: iced::border::rounded(SMALL)
                .color(Color {
                    a: 0.50 * alpha,
                    ..self.edge
                })
                .width(1),
            ..container::Style::default()
        }
    }

    /// A window caption button (minimize, maximize/restore, close) in the
    /// custom top bar on Windows: crisp full-height flush rectangle.
    pub fn caption(
        &self,
        close: bool,
        forced_hover: bool,
        status: button::Status,
    ) -> button::Style {
        let over =
            forced_hover || matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (background, text_color) = match (close, over) {
            (true, true) => (Some(self.fault.into()), Color::WHITE),
            (false, true) => (Some(self.hovered.into()), self.text),
            (_, false) => (
                None,
                Color {
                    a: 0.85,
                    ..self.text
                },
            ),
        };
        button::Style {
            background,
            text_color,
            border: iced::border::rounded(0),
            ..button::Style::default()
        }
    }

    /// The top bar when custom borderless chrome is active: flush edge-to-edge
    /// under the native DWM rounded corners. Drawn fully opaque so DWM's own
    /// non-client caption glyphs underneath DirectComposition cannot bleed
    /// through while the rest of the window keeps its glass backdrop.
    pub fn chrome_bar(&self) -> container::Style {
        let ground = Color {
            a: 1.0,
            ..self.pane
        };
        let edge = mix(ground, self.edge, self.edge.a);
        container::Style {
            background: Some(ground.into()),
            text_color: Some(self.quiet),
            border: iced::border::rounded(0).color(edge).width(1),
            ..container::Style::default()
        }
    }

    /// A value while it is typed over. `wrong` is true when what is typed
    /// cannot stand.
    pub fn input(&self, wrong: bool, status: text_input::Status) -> text_input::Style {
        let focused = matches!(status, text_input::Status::Focused { .. });
        let line = match (wrong, focused) {
            (true, _) => self.fault,
            (false, true) => self.accent,
            (false, false) => self.edge,
        };
        text_input::Style {
            background: self.hovered.into(),
            border: iced::border::rounded(4).color(line).width(1),
            icon: self.quiet,
            placeholder: self.quiet,
            value: self.text,
            selection: self.chosen,
        }
    }

    /// The colour a fault is said in on a ground that has `cover` of the
    /// fault's colour over the pane: the fault's colour, or the nearest to
    /// it on the way to the text's that is read there.
    fn fault_said(&self, cover: f32) -> Color {
        let pane = Color {
            a: 1.0,
            ..self.pane
        };
        let ground = mix(
            pane,
            Color {
                a: 1.0,
                ..self.fault
            },
            cover,
        );
        readable(self.fault, self.text, ground, FAULT_APART)
    }

    /// What says a fault stands on: the fault's colour, faintly.
    pub fn faulted(&self) -> container::Style {
        container::Style {
            background: Some(
                Color {
                    a: 0.12,
                    ..self.fault
                }
                .into(),
            ),
            text_color: Some(self.fault_said(0.12)),
            border: iced::border::rounded(SMALL)
                .color(Color {
                    a: 0.45,
                    ..self.fault
                })
                .width(1),
            ..container::Style::default()
        }
    }

    /// What says a fault and is pressed to be shown where it is: as
    /// [`Palette::faulted`], and more of the fault's colour under the
    /// cursor and when it is the one marked.
    pub fn found(&self, marked: bool, status: button::Status) -> button::Style {
        let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let cover = match (marked, over) {
            (true, _) => 0.26,
            (false, true) => 0.18,
            (false, false) => 0.12,
        };
        let line = if marked { 0.9 } else { 0.45 };
        button::Style {
            background: Some(
                Color {
                    a: cover,
                    ..self.fault
                }
                .into(),
            ),
            text_color: self.fault_said(cover),
            border: iced::border::rounded(SMALL)
                .color(Color {
                    a: line,
                    ..self.fault
                })
                .width(1),
            ..button::Style::default()
        }
    }

    /// A row that is pressed to be shown where it is, and is no fault:
    /// as [`Palette::value`], with a line round it when it is the one
    /// marked.
    pub fn place(&self, marked: bool, status: button::Status) -> button::Style {
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let line = if marked {
            self.marked
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: lit.then_some(self.hovered.into()),
            text_color: self.text,
            border: iced::border::rounded(SMALL).color(line).width(1),
            ..button::Style::default()
        }
    }

    /// The colour of the stock where it stands off the finished part:
    /// what is at size the stock's own, what is left standing warmer the
    /// more of it there is, from the colour of a cut to that of a place
    /// marked, and what is gouged the colour of a move that does not cut,
    /// which is none of those.
    pub fn off(&self, band: Band) -> Color {
        match band {
            Band::AtSize => self.stock,
            Band::Left(Thick::Thin) => mix(self.stock, self.cuts, 0.65),
            Band::Left(Thick::Thicker) => mix(self.cuts, self.marked, 0.45),
            Band::Left(Thick::Thickest) => self.marked,
            Band::Gouged => self.repositions,
        }
    }

    /// The colour of a surface or a hole by how far it is done: warm
    /// where no run is pointed at it, the colour of a cut, cool where it
    /// is cut, the colour of the drawing, and between the two where a run
    /// is pointed at it and material still stands on it.
    pub fn done(&self, done: Done) -> Color {
        match done {
            Done::NotCut => self.cuts,
            Done::Standing => mix(self.cuts, self.drawn_hovered, 0.5),
            Done::Cut => self.drawn_hovered,
        }
    }

    /// A patch of one colour, to show the colour.
    pub fn swatch(&self, colour: Color) -> container::Style {
        container::Style {
            background: Some(colour.into()),
            border: iced::border::rounded(SMALL).color(self.edge).width(1),
            ..container::Style::default()
        }
    }

    /// The dividers between panes, and where a dragged pane would land.
    pub fn grid(&self) -> pane_grid::Style {
        pane_grid::Style {
            hovered_region: pane_grid::Highlight {
                background: self.chosen.into(),
                border: iced::border::rounded(ROUND).color(self.accent).width(1),
            },
            picked_split: pane_grid::Line {
                color: self.accent,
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
                is_horizontal_scrollbar_hovered,
                ..
            } => is_vertical_scrollbar_hovered || is_horizontal_scrollbar_hovered,
            scrollable::Status::Dragged { .. } => true,
        };
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: if held { self.quiet } else { self.edge }.into(),
                border: iced::border::rounded(SMALL),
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

/// How round the corners of a pane are, and of what is as large.
pub const ROUND: u32 = 4;

/// How round the corners of a row are, and of what is as small.
pub const SMALL: u32 = 3;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{contrast, THEMES};

    /// A colour as it shows over another that covers everything.
    fn over(colour: Color, ground: Color) -> Color {
        mix(Color { a: 1.0, ..ground }, colour, colour.a)
    }

    #[test]
    fn every_role_goes_by_a_word_of_its_own_with_no_space() {
        for (at, role) in Role::ALL.into_iter().enumerate() {
            assert!(!role.word().contains(char::is_whitespace));
            assert_eq!(Role::named(role.word()), Some(role));
            assert!(Role::ALL[..at]
                .iter()
                .all(|other| other.word() != role.word()));
        }
        assert_eq!(Role::named("glow"), None);
    }

    #[test]
    fn every_theme_gives_every_role_a_colour_that_shows() {
        for theme in &THEMES {
            let palette = Palette::of(theme, &Own::default());
            for role in Role::ALL {
                let colour = palette.get(role);
                for part in [colour.r, colour.g, colour.b, colour.a] {
                    assert!((0.0..=1.0).contains(&part), "{} {role:?}", theme.name);
                }
                assert!(colour.a > 0.0, "{} {role:?}", theme.name);
            }
        }
    }

    #[test]
    fn text_stands_apart_from_the_pane_in_every_theme() {
        // What the guidelines for the web ask of text of this size is 4.5,
        // and 3 of what is large or beside the point.
        let mut short = Vec::new();
        for theme in &THEMES {
            let palette = Palette::of(theme, &Own::default());
            let pane = Color {
                a: 1.0,
                ..palette.pane
            };
            let mut least = |what: &str, colour: Color, ground: Color, least: f32| {
                let apart = contrast(colour, over(ground, pane));
                if apart < least {
                    short.push(format!("{} {what}: {apart:.2} < {least}", theme.name));
                }
            };
            least("text", palette.text, pane, 4.5);
            least("quiet", palette.quiet, pane, QUIET_APART);
            least("fault", palette.fault, pane, 3.0);
            // A fault is read on its own ground too.
            let faulted = palette.faulted();
            if let (Some(iced::Background::Color(ground)), Some(said)) =
                (faulted.background, faulted.text_color)
            {
                least("fault on its ground", said, ground, FAULT_APART);
            }
            for status in [button::Status::Active, button::Status::Hovered] {
                for marked in [false, true] {
                    let found = palette.found(marked, status);
                    if let Some(iced::Background::Color(ground)) = found.background {
                        least("what was found", found.text_color, ground, FAULT_APART);
                    }
                }
            }
            // Text is read on a row that is chosen or under the cursor,
            // and on the lit lines of a text, nearly as well as on the
            // pane.
            // A chosen row has no quiet text on it.
            least("text on chosen", palette.text, palette.chosen, 4.0);
            for (what, ground) in [("hovered", palette.hovered), ("lit", palette.lit)] {
                least(&format!("text on {what}"), palette.text, ground, 4.0);
                least(&format!("quiet on {what}"), palette.quiet, ground, 3.0);
            }
            // A light theme's text is dark, and a dark one's light.
            assert_eq!(theme.dark, contrast(palette.text, Color::WHITE) < 4.5);
        }
        assert!(short.is_empty(), "{short:#?}");
    }

    #[test]
    fn the_stock_and_what_is_drawn_on_it_stand_apart() {
        let mut short = Vec::new();
        for theme in &THEMES {
            let palette = Palette::of(theme, &Own::default());
            for (what, colour) in [
                ("cuts", palette.cuts),
                ("repositions", palette.repositions),
                ("drawing", palette.drawn),
                ("drawing chosen", palette.drawn_chosen),
                ("tool flutes", palette.tool_flutes),
                ("tool body", palette.tool_body),
                ("tool holder", palette.tool_holder),
                ("marked", palette.marked),
            ] {
                let apart = contrast(colour, palette.stock);
                if apart < 1.4 {
                    short.push(format!("{} {what}: {apart:.2}", theme.name));
                }
            }
        }
        assert!(short.is_empty(), "{short:#?}");
    }

    #[test]
    fn what_no_run_is_pointed_at_is_quieter_on_the_stock_and_still_shows() {
        let mut short = Vec::new();
        for theme in &THEMES {
            let palette = Palette::of(theme, &Own::default());
            let full = contrast(palette.drawn, palette.stock);
            let idle = contrast(
                over(palette.drawn.scale_alpha(palette.idle), palette.stock),
                palette.stock,
            );
            if !(idle < full && idle >= 1.15) {
                short.push(format!("{}: {idle:.2} of {full:.2}", theme.name));
            }
        }
        assert!(short.is_empty(), "{short:#?}");
    }

    #[test]
    fn a_colour_is_typed_as_six_or_eight_hex_digits() {
        let plain = Hex::read("#ff8000").unwrap();
        assert_eq!((plain.rgb, plain.cover), ([255, 128, 0], None));
        assert_eq!(plain.to_string(), "#ff8000");
        let covering = Hex::read("#FF800040").unwrap();
        assert_eq!((covering.rgb, covering.cover), ([255, 128, 0], Some(64)));
        assert_eq!(covering.to_string(), "#ff800040");
        for wrong in [
            "", "#", "ff8000", "#ff80", "#ff80000", "#gg8000", "#ff8000 ",
        ] {
            assert_eq!(Hex::read(wrong), None, "{wrong:?}");
        }
        assert_eq!(Hex::of(plain.over(Color::WHITE)), plain);
    }

    #[test]
    fn a_colour_of_the_users_own_stands_in_the_place_of_the_themes() {
        let theme = &THEMES[0];
        let plain = Palette::of(theme, &Own::default());
        let mut own = Own::default();
        own.set(Role::Fault, Hex::read("#00ff00"));
        own.set(Role::Pane, Hex::read("#102030"));
        own.set(Role::Behind, Hex::read("#10203040"));
        own.set(Role::CloudSecond, Hex::read("#ffffff"));
        let palette = Palette::of(theme, &own);

        assert_eq!(palette.fault, Color::from_rgb8(0, 255, 0));
        // One typed without its cover covers what the theme's did.
        assert_eq!(palette.pane, Color::from_rgba8(16, 32, 48, plain.pane.a));
        assert_eq!(palette.behind, Color::from_rgba8(16, 32, 48, 64.0 / 255.0));
        assert_eq!(palette.clouds[1], Color::WHITE);
        // Every other role keeps the theme's colour.
        let given = [Role::Fault, Role::Pane, Role::Behind, Role::CloudSecond];
        for role in Role::ALL.into_iter().filter(|role| !given.contains(role)) {
            assert_eq!(palette.get(role), plain.get(role), "{role:?}");
        }
        // And the same colours stand over any other theme.
        let other = Palette::of(&THEMES[6], &own);
        assert_eq!(other.fault, palette.fault);
        assert_ne!(other.text, palette.text);

        // A role given back has the theme's colour again.
        own.set(Role::Fault, None);
        assert_eq!(Palette::of(theme, &own).fault, plain.fault);
        assert_eq!(own.iter().count(), 3);
    }

    #[test]
    fn custom_chrome_bar_is_always_opaque_to_occlude_dwm_caption_glyphs() {
        let mut own = Own::default();
        own.set(Role::Pane, Hex::read("#10203080"));
        own.set(Role::Edge, Hex::read("#ffffff20"));
        for theme in &THEMES {
            for palette in [
                Palette::of(theme, &Own::default()),
                Palette::of(theme, &own),
            ] {
                let style = palette.chrome_bar();
                let Some(iced::Background::Color(bg)) = style.background else {
                    panic!("chrome_bar must have a solid colour background");
                };
                assert_eq!(
                    bg.a, 1.0,
                    "{} chrome_bar background must be opaque",
                    theme.name
                );
                assert_eq!(
                    style.border.color.a, 1.0,
                    "{} chrome_bar border must be opaque",
                    theme.name
                );
            }
        }
    }

    #[test]
    fn solid_backdrop_keeps_panes_opaque_and_distinct_from_behind_and_overlays_readable() {
        for theme in &THEMES {
            let solid = Palette::of_backdrop(theme, &Own::default(), Backdrop::Solid);
            let glass = Palette::of_backdrop(theme, &Own::default(), Backdrop::Glass);
            assert_eq!(solid.pane.a, 1.0, "{} solid pane", theme.name);
            assert_eq!(solid.behind.a, 1.0, "{} solid behind", theme.name);
            assert_ne!(
                solid.behind, solid.pane,
                "{} solid behind must differ from pane",
                theme.name
            );
            assert!(glass.pane.a < 1.0, "{} glass pane", theme.name);
            assert!(glass.behind.a < 1.0, "{} glass behind", theme.name);

            let pane = Color {
                a: 1.0,
                ..solid.pane
            };
            assert!(
                contrast(solid.ok, pane) >= FAULT_APART,
                "{} ok contrast",
                theme.name
            );
            assert!(
                contrast(solid.warns, pane) >= FAULT_APART,
                "{} warns contrast",
                theme.name
            );

            let overlay = solid.overlay();
            let Some(iced::Background::Color(bg)) = overlay.background else {
                panic!("overlay must have a solid colour background");
            };
            assert!(bg.a >= 0.94, "{} overlay opacity {}", theme.name, bg.a);

            let primary = solid.primary(true, button::Status::Active);
            let Some(iced::Background::Color(fill)) = primary.background else {
                panic!("primary must have a fill");
            };
            assert!(
                contrast(primary.text_color, fill) >= 4.5,
                "{} primary ink contrast",
                theme.name
            );
        }
    }
}
