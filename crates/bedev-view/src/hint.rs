//! What a control says under the pointer, where its word alone does not
//! say what it does: a small floating line, as the verdict's is.

use std::time::Duration;

use iced::widget::{container, text, tooltip};
use iced::Element;

use crate::kit::STATUS;
use crate::palette::Palette;
use crate::Message;

/// How long the pointer rests on a control before it says what it does.
const RESTS: Duration = Duration::from_millis(450);

/// Which side of a control what it says floats on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Over,
    Under,
}

/// `over`, saying `said` on a `side` of it once the pointer rests there.
pub fn hinted<'a>(
    over: impl Into<Element<'a, Message>>,
    said: &'a str,
    side: Side,
    palette: Palette,
) -> Element<'a, Message> {
    saying(over, said, side, palette)
}

/// `over`, saying `said` on a `side` of it once the pointer rests there,
/// where what it says is made for it and not a word of its own.
pub fn saying<'a>(
    over: impl Into<Element<'a, Message>>,
    said: impl text::IntoFragment<'a>,
    side: Side,
    palette: Palette,
) -> Element<'a, Message> {
    let said = container(text(said).size(STATUS).wrapping(text::Wrapping::None))
        .padding([3, 8])
        .style(move |_| palette.tooltip());
    let side = match side {
        Side::Over => tooltip::Position::Top,
        Side::Under => tooltip::Position::Bottom,
    };
    tooltip(over, said, side).gap(4).delay(RESTS).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{opened, playable};
    use crate::words;
    use crate::{edit, play, Show};
    use iced::keyboard::{key::Named, Key, Modifiers};

    #[test]
    fn a_key_a_control_says_does_what_the_control_does() {
        let window = opened(Show::Part(playable("a.part", 2)));
        let alone = Modifiers::empty();
        let named = [
            (
                words::hint::FIRST,
                "(Home)",
                Named::Home,
                play::Act::Jump { end: false },
            ),
            (
                words::hint::BACK,
                "(Left)",
                Named::ArrowLeft,
                play::Act::Step { on: false },
            ),
            (
                words::hint::PLAY,
                "(Space)",
                Named::Space,
                play::Act::Toggle,
            ),
            (
                words::hint::ON,
                "(Right)",
                Named::ArrowRight,
                play::Act::Step { on: true },
            ),
            (
                words::hint::LAST,
                "(End)",
                Named::End,
                play::Act::Jump { end: true },
            ),
        ];
        for (said, key, press, does) in named {
            assert!(said.ends_with(key), "{said}");
            let heard = window.key(&Key::Named(press), alone, false);
            assert!(
                matches!(heard, Some(Message::Play(act)) if act == does),
                "{said}"
            );
        }
        let letter = |letter: &str, held| window.key(&Key::Character(letter.into()), held, false);
        assert!(words::hint::FIT.ends_with("(F)"));
        let fits = letter("f", alone);
        assert!(matches!(fits, Some(Message::View(crate::views::Act::Fit))));
        assert!(words::hint::UNDO.ends_with("(Ctrl+Z)") && words::hint::REDO.ends_with("(Ctrl+Y)"));
        let undo = letter("z", Modifiers::COMMAND);
        assert!(matches!(undo, Some(Message::Edit(edit::Act::Undo))));
        let redo = letter("y", Modifiers::COMMAND);
        assert!(matches!(redo, Some(Message::Edit(edit::Act::Redo))));
        assert!(words::hint::ADD.ends_with("(+)"));
        let adds = letter("+", alone);
        assert!(matches!(adds, Some(Message::Add(crate::adding::Act::Open))));
        let moves = |press, down: bool| {
            let heard = window.key(&Key::Named(press), Modifiers::ALT, false);
            matches!(heard, Some(Message::Edit(edit::Act::Move { down: d })) if d == down)
        };
        assert!(words::hint::UP.ends_with("(Alt+Up)") && moves(Named::ArrowUp, false));
        assert!(words::hint::DOWN.ends_with("(Alt+Down)") && moves(Named::ArrowDown, true));
    }
}
