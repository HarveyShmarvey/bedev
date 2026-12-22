//! How the window looks, which is the user's to choose: its theme, the
//! clouds behind its panes, and colours of their own in the theme's place.
//! The look pane shows each and changes it.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, scrollable, space, text, text_input, Space};
use iced::{Center, Element, Fill, Font};

use crate::clouds::Clouds;
use crate::outline;
use crate::palette::{Hex, Own, Palette, Role};
use crate::theme::{Theme, THEMES};
use crate::Message;

/// How the window looks.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Which of the themes its colours are made from.
    pub theme: usize,
    pub clouds: Clouds,
    /// True when the clouds drift.
    pub drifting: bool,
    /// The colours the user gave of their own.
    pub own: Own,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            theme: 0,
            clouds: Clouds::Billows,
            drifting: true,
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
        Palette::of(self.theme(), &self.own)
    }
}

/// A change to how the window looks.
#[derive(Debug, Clone)]
pub enum Act {
    /// Take this one of the themes.
    Theme(usize),
    Clouds(Clouds),
    Drift(bool),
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
            Act::Clouds(clouds) => self.clouds = clouds,
            Act::Drift(drifting) => self.drifting = drifting,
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

/// The size of the words over each part of the look.
const HEADING: f32 = 11.0;

/// How wide the column of the roles' words is.
const ROLES: f32 = 112.0;

/// How wide and high the patch that shows a colour is.
const PATCH: f32 = 16.0;

fn heading<'a>(word: &'a str, palette: Palette) -> Element<'a, Message> {
    text(word.to_uppercase())
        .size(HEADING)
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
    button(text(word).wrapping(Wrapping::None))
        .on_press(Message::Look(act))
        .padding([3, 10])
        .style(move |_, status| palette.switch(on, status))
        .into()
}

/// The look pane: the themes to pick from, the clouds, whether the strip
/// along the window's bottom says how the frames come, `frames`, and
/// every role with its colour, which is typed over to give it one of the
/// user's own.
pub fn view<'a>(
    look: &'a Look,
    typing: Option<&'a Typing>,
    frames: bool,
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
        "drifting",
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
        let typed = text_input("the theme's", &written)
            .on_input(move |typed| Message::Look(Act::Typed(role, typed)))
            .font(Font::MONOSPACE)
            .size(12)
            .padding([2, 5])
            .width(82)
            .style(move |_, status| palette.input(wrong, status));
        let mut line = row![
            text(role.word().replace('-', " "))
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
                button(text("theme's").size(HEADING).wrapping(Wrapping::None))
                    .on_press(Message::Look(Act::Back(role)))
                    .padding([2, 5])
                    .style(move |_, status| palette.small(true, status)),
            );
        }
        colours = colours.push(line);
    }

    let all = column![
        heading("theme", palette),
        themes,
        space::vertical().height(6),
        heading("clouds", palette),
        clouds.wrap().vertical_spacing(4),
        space::vertical().height(6),
        heading("window", palette),
        // How the frames come is said in the strip along the window's
        // bottom, or is not.
        button(text(crate::remembered::FRAMES).wrapping(Wrapping::None))
            .on_press(Message::ToggleFrames)
            .padding([3, 10])
            .style(move |_, status| palette.switch(frames, status)),
        space::vertical().height(6),
        heading("colours", palette),
        colours,
    ]
    .spacing(6);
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
    }
}
