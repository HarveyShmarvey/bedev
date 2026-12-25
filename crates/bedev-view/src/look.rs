//! How the window looks, which is the user's to choose: its theme, the
//! clouds behind its panes, and colours of their own in the theme's place.
//! The look pane shows each and changes it.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, scrollable, space, text, text_input, Space};
use iced::{Center, Element, Fill, Font};

use crate::clouds::Clouds;
use crate::kit::STATUS;
use crate::outline;
use crate::palette::{Hex, Own, Palette, Role};
use crate::theme::{Theme, THEMES};
use crate::words;
use crate::Message;

/// How panes and the window backdrop are surfaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Backdrop {
    /// Crisp opaque panes over a solid neutral backdrop.
    #[default]
    Solid,
    /// Translucent panes over blurred desktop glass and optional clouds.
    Glass,
}

impl Backdrop {
    pub const ALL: [Backdrop; 2] = [Backdrop::Solid, Backdrop::Glass];

    pub fn word(self) -> &'static str {
        match self {
            Backdrop::Solid => "solid",
            Backdrop::Glass => "glass",
        }
    }

    pub fn named(word: &str) -> Option<Backdrop> {
        Backdrop::ALL.into_iter().find(|b| b.word() == word)
    }
}

/// Multisample antialiasing for the 3D viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Aa {
    /// Single-sampled 3D rendering: sharpest pixel edges, lowest GPU cost.
    Off,
    /// 4x MSAA on 3D geometry and lines.
    #[default]
    Msaa4,
}

impl Aa {
    pub const ALL: [Aa; 2] = [Aa::Off, Aa::Msaa4];

    pub fn word(self) -> &'static str {
        match self {
            Aa::Off => "off",
            Aa::Msaa4 => "4x",
        }
    }

    pub fn samples(self) -> u32 {
        match self {
            Aa::Off => 1,
            Aa::Msaa4 => 4,
        }
    }

    pub fn named(word: &str) -> Option<Aa> {
        Aa::ALL.into_iter().find(|a| a.word() == word)
    }
}

/// User-selectable UI scale multiplier applied on top of the monitor's DPI scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scale {
    Small,
    #[default]
    Default,
    Large,
    Larger,
}

impl Scale {
    pub const ALL: [Scale; 4] = [Scale::Small, Scale::Default, Scale::Large, Scale::Larger];

    pub fn word(self) -> &'static str {
        match self {
            Scale::Small => "90%",
            Scale::Default => "100%",
            Scale::Large => "110%",
            Scale::Larger => "125%",
        }
    }

    pub fn factor(self) -> f32 {
        match self {
            Scale::Small => 0.9,
            Scale::Default => 1.0,
            Scale::Large => 1.1,
            Scale::Larger => 1.25,
        }
    }

    pub fn named(word: &str) -> Option<Scale> {
        Scale::ALL.into_iter().find(|s| s.word() == word)
    }
}

/// How the window looks.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Which of the themes its colours are made from.
    pub theme: usize,
    /// Whether panes are opaque solid surfaces or translucent over desktop glass.
    pub backdrop: Backdrop,
    pub clouds: Clouds,
    /// True when the clouds drift.
    pub drifting: bool,
    /// 3D viewport antialiasing sample count.
    pub aa: Aa,
    /// UI scale multiplier on top of the display scale.
    pub scale: Scale,
    /// True when the classic File / Edit / View menu bar is shown inline in the
    /// top bar; false keeps menus tucked behind the app logo menu button.
    pub menu_bar: bool,
    /// The colours the user gave of their own.
    pub own: Own,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            theme: 0,
            backdrop: Backdrop::Solid,
            clouds: Clouds::Billows,
            drifting: true,
            aa: Aa::Msaa4,
            scale: Scale::Default,
            menu_bar: false,
            own: Own::default(),
        }
    }
}

impl Look {
    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.theme.min(THEMES.len() - 1)]
    }

    /// Every colour the window draws, as this look has them.
    pub fn palette(&self) -> Palette {
        Palette::of_backdrop(self.theme(), &self.own, self.backdrop)
    }
}

/// A change to how the window looks.
#[derive(Debug, Clone)]
pub enum Act {
    /// Take this one of the themes.
    Theme(usize),
    Backdrop(Backdrop),
    Clouds(Clouds),
    Drift(bool),
    Aa(Aa),
    Scale(Scale),
    MenuBar(bool),
    /// This was typed as a role's colour.
    Typed(Role, String),
    /// Give a role back the theme's colour.
    Back(Role),
}

/// A role's colour while it is typed, as far as it is typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typing {
    pub role: Role,
    pub typed: String,
}

impl Look {
    /// Makes a change, and says what is now half typed. A colour typed
    /// stands as soon as it reads as one, and typed away to nothing gives
    /// the role back to the theme.
    pub fn act(&mut self, act: Act) -> Option<Typing> {
        match act {
            Act::Theme(theme) if theme < THEMES.len() => self.theme = theme,
            Act::Theme(_) => {}
            Act::Backdrop(backdrop) => self.backdrop = backdrop,
            Act::Clouds(clouds) => self.clouds = clouds,
            Act::Drift(drifting) => self.drifting = drifting,
            Act::Aa(aa) => self.aa = aa,
            Act::Scale(scale) => self.scale = scale,
            Act::MenuBar(menu_bar) => self.menu_bar = menu_bar,
            Act::Typed(role, typed) => {
                let typed = typed.trim().to_string();
                match Hex::read(&typed) {
                    Some(colour) => self.own.set(role, Some(colour)),
                    None if typed.is_empty() => self.own.set(role, None),
                    None => {}
                }
                return Some(Typing { role, typed });
            }
            Act::Back(role) => self.own.set(role, None),
        }
        None
    }
}

/// How wide the column of the roles' words is.
const ROLES: f32 = 112.0;

/// How wide and high the patch that shows a colour is.
const PATCH: f32 = 16.0;

fn heading<'a>(word: &'a str, palette: Palette) -> Element<'a, Message> {
    text(word.to_uppercase())
        .size(STATUS)
        .color(palette.quiet)
        .wrapping(Wrapping::None)
        .into()
}

fn patch<'a>(colour: iced::Color, size: f32, palette: Palette) -> Element<'a, Message> {
    container(Space::new().width(size).height(size))
        .style(move |_| palette.swatch(colour))
        .into()
}

fn switch<'a>(word: &'a str, on: bool, act: Act, palette: Palette) -> Element<'a, Message> {
    button(text(word).size(STATUS).wrapping(Wrapping::None))
        .on_press(Message::Look(act))
        .padding([3, 10])
        .style(move |_, status| palette.switch(on, status))
        .into()
}

/// The look pane: the themes to pick from, graphics and display settings,
/// backdrop clouds, and every role with its colour, which is typed over to
/// give it one of the user's own.
pub fn view<'a>(
    look: &'a Look,
    typing: Option<&'a Typing>,
    palette: Palette,
) -> Element<'a, Message> {
    let mut themes = column![].spacing(outline::GAP);
    for (at, theme) in THEMES.iter().enumerate() {
        let shows = [theme.pane, theme.text, theme.accent, theme.green, theme.red];
        let mut line = row![].spacing(3).align_y(Center);
        for colour in shows {
            line = line.push(patch(colour, 10.0, palette));
        }
        line = line
            .push(Space::new().width(5))
            .push(text(theme.name).wrapping(Wrapping::None));
        themes = themes.push(
            button(line)
                .on_press(Message::Look(Act::Theme(at)))
                .padding([4, 10])
                .width(Fill)
                .clip(true)
                .style(move |_, status| palette.row(at == look.theme, status)),
        );
    }

    let mut backdrop = row![].spacing(4);
    for kind in Backdrop::ALL {
        backdrop = backdrop.push(switch(
            kind.word(),
            look.backdrop == kind,
            Act::Backdrop(kind),
            palette,
        ));
    }

    let mut aa = row![].spacing(4);
    for mode in Aa::ALL {
        aa = aa.push(switch(mode.word(), look.aa == mode, Act::Aa(mode), palette));
    }

    let mut scale = row![].spacing(4);
    for preset in Scale::ALL {
        scale = scale.push(switch(
            preset.word(),
            look.scale == preset,
            Act::Scale(preset),
            palette,
        ));
    }

    let menu_bar = row![
        switch(
            words::look::MENU_BUTTON,
            !look.menu_bar,
            Act::MenuBar(false),
            palette
        ),
        switch(
            words::look::MENU_BAR,
            look.menu_bar,
            Act::MenuBar(true),
            palette
        ),
    ]
    .spacing(4);

    let mut clouds = row![].spacing(4);
    for kind in Clouds::ALL {
        clouds = clouds.push(switch(
            kind.word(),
            look.clouds == kind,
            Act::Clouds(kind),
            palette,
        ));
    }
    clouds = clouds.push(switch(
        words::look::DRIFTING,
        look.drifting,
        Act::Drift(!look.drifting),
        palette,
    ));

    let mut colours = column![].spacing(4);
    for role in Role::ALL {
        let colour = palette.get(role);
        let typing = typing.filter(|typing| typing.role == role);
        let written = match typing {
            Some(typing) => typing.typed.clone(),
            None => Hex::of(colour).to_string(),
        };
        let wrong = typing.is_some_and(|t| !t.typed.is_empty() && Hex::read(&t.typed).is_none());
        let theirs = look.own.get(role).is_some();
        let typed = text_input(words::look::THE_THEMES, &written)
            .on_input(move |typed| Message::Look(Act::Typed(role, typed)))
            .font(Font::MONOSPACE)
            .size(STATUS)
            .padding([2, 5])
            .width(86)
            .style(move |_, status| palette.input(wrong, status));
        let mut line = row![
            text(words::look::role(role.word()))
                .color(if theirs { palette.text } else { palette.quiet })
                .width(ROLES)
                .wrapping(Wrapping::None),
            patch(colour, PATCH, palette),
            typed,
        ]
        .spacing(5)
        .align_y(Center);
        if theirs {
            line = line.push(
                button(
                    text(words::look::THEMES)
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                )
                .on_press(Message::Look(Act::Back(role)))
                .padding([2, 5])
                .style(move |_, status| palette.small(true, status)),
            );
        }
        colours = colours.push(line);
    }

    let mut all = column![
        heading(words::look::THEME, palette),
        themes,
        space::vertical().height(6),
        heading(words::look::SURFACE, palette),
        backdrop.wrap().vertical_spacing(4),
        space::vertical().height(6),
        heading(words::look::ANTIALIASING_3D, palette),
        aa.wrap().vertical_spacing(4),
        space::vertical().height(6),
        heading(words::look::UI_SCALE, palette),
        scale.wrap().vertical_spacing(4),
        space::vertical().height(6),
        heading(words::look::MENU, palette),
        menu_bar.wrap().vertical_spacing(4),
    ]
    .spacing(6);
    if look.backdrop == Backdrop::Glass {
        all = all
            .push(space::vertical().height(6))
            .push(heading(words::look::CLOUDS, palette))
            .push(clouds.wrap().vertical_spacing(4));
    }
    all = all
        .push(space::vertical().height(6))
        .push(heading(words::look::COLOURS, palette))
        .push(colours);
    scrollable(all)
        .id(crate::scrolled(crate::Kind::Look))
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_typed_stands_as_soon_as_it_reads_as_one() {
        let mut look = Look::default();
        let theme = look.palette().fault;

        // Half typed, the theme's colour still stands.
        let typing = look.act(Act::Typed(Role::Fault, "#00ff".to_string()));
        assert_eq!(typing.map(|t| t.typed), Some("#00ff".to_string()));
        assert_eq!(look.palette().fault, theme);

        look.act(Act::Typed(Role::Fault, " #00ff00 ".to_string()));
        assert_eq!(look.palette().fault, iced::Color::from_rgb8(0, 255, 0));

        // Typed on to something that is no colour, the last one stands.
        look.act(Act::Typed(Role::Fault, "#00ff00f".to_string()));
        assert_eq!(look.palette().fault, iced::Color::from_rgb8(0, 255, 0));

        // Typed away, or given back, the theme's stands again.
        look.act(Act::Typed(Role::Fault, String::new()));
        assert_eq!(look.palette().fault, theme);
        look.act(Act::Typed(Role::Fault, "#00ff00".to_string()));
        assert_eq!(look.act(Act::Back(Role::Fault)), None);
        assert_eq!(look.palette().fault, theme);
    }

    #[test]
    fn a_theme_is_taken_and_the_users_own_colours_stay() {
        let mut look = Look::default();
        look.act(Act::Typed(Role::Stock, "#123456".to_string()));
        let before = look.palette();
        look.act(Act::Theme(4));
        assert_eq!(look.theme().name, "Gruvbox Dark");
        assert_eq!(look.palette().stock, before.stock);
        assert_ne!(look.palette().pane, before.pane);
        // A theme there is not changes nothing.
        look.act(Act::Theme(THEMES.len()));
        assert_eq!(look.theme, 4);

        look.act(Act::Clouds(Clouds::Glows));
        look.act(Act::Drift(false));
        assert_eq!((look.clouds, look.drifting), (Clouds::Glows, false));

        look.act(Act::Backdrop(Backdrop::Glass));
        look.act(Act::Aa(Aa::Off));
        look.act(Act::Scale(Scale::Large));
        look.act(Act::MenuBar(true));
        assert_eq!(look.backdrop, Backdrop::Glass);
        assert_eq!(look.aa, Aa::Off);
        assert_eq!(look.aa.samples(), 1);
        assert_eq!(look.scale, Scale::Large);
        assert!((look.scale.factor() - 1.1).abs() < 1e-6);
        assert!(look.menu_bar);
        assert!(look.palette().pane.a < 1.0);
    }
}
