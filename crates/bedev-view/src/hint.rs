//! What a control says under the pointer, where its word alone does not
//! say what it does: a small floating line, as the verdict's is.

use std::time::Duration;

use iced::widget::{container, text, tooltip};
use iced::Element;

use crate::palette::Palette;
use crate::{Message, STATUS};

/// How long the pointer rests on a control before it says what it does.
const RESTS: Duration = Duration::from_millis(450);

pub const MENU: &str = "menu (File, Edit, View)";
pub const UNDO: &str = "take back the last change (Ctrl+Z)";
pub const REDO: &str = "put back the change taken back (Ctrl+Y)";
pub const PANE: &str = "show or hide this pane";
pub const TIMELINE: &str = "show or hide the timeline";
pub const FIRST: &str = "to the run's first step (Home)";
pub const BACK: &str = "back one step (Left)";
pub const PLAY: &str = "play or pause the run (Space)";
pub const ON: &str = "on one step (Right)";
pub const LAST: &str = "to the run's last step (End)";
pub const SPEED: &str = "how fast the run plays; press for the next speed";
pub const DRAWING: &str = "show or hide the drawing";
pub const PLAIN: &str = "the stock and the drawing in their own colours";
pub const TODO: &str = "colour each surface and hole by whether it is cut";
pub const LEFTOVER: &str = "colour the stock by how far it stands off the finished part";
pub const TODO_COUNT: &str = "open the report, a surface at a time";
pub const FIT: &str = "see the whole project (F)";
pub const VIEWS: &str = "the views to look from";
pub const AUTO: &str = "open properties when a statement is chosen, close it when none is";
pub const SAVE: &str = "write each setup's program to a file (Ctrl+S)";
pub const SAVE_SHEET: &str = "write each setup's sheet to a file";
pub const COPY: &str = "copy text to the clipboard";
pub const SPLIT: &str = "give this tab a pane of its own";
pub const ADD: &str = "put a new statement in (+)";
pub const DUPLICATE: &str = "write the chosen run again (Ctrl+D)";
pub const PROPOSE: &str = "propose runs for what is not yet cut";
pub const UP: &str = "move it earlier (Alt+Up)";
pub const DOWN: &str = "move it later (Alt+Down)";
pub const TAKE: &str = "take it out of the project (Del)";
pub const EXPAND_ALL: &str = "expand every section in the outline";
pub const COLLAPSE_ALL: &str = "collapse every section in the outline";
pub const CLEAR_FILTER: &str = "clear the outline filter (Esc)";
pub const RETARGET: &str = "pick a different surface in 3D or the outline";
pub const INSPECT: &str = "select and inspect this statement";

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
    use crate::{edit, play, Show};
    use iced::keyboard::{key::Named, Key, Modifiers};

    #[test]
    fn a_key_a_control_says_does_what_the_control_does() {
        let window = opened(Show::Part(playable("a.part", 2)));
        let alone = Modifiers::empty();
        let named = [
            (FIRST, "(Home)", Named::Home, play::Act::Jump { end: false }),
            (
                BACK,
                "(Left)",
                Named::ArrowLeft,
                play::Act::Step { on: false },
            ),
            (PLAY, "(Space)", Named::Space, play::Act::Toggle),
            (
                ON,
                "(Right)",
                Named::ArrowRight,
                play::Act::Step { on: true },
            ),
            (LAST, "(End)", Named::End, play::Act::Jump { end: true }),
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
        assert!(FIT.ends_with("(F)"));
        let fits = letter("f", alone);
        assert!(matches!(fits, Some(Message::View(crate::views::Act::Fit))));
        assert!(UNDO.ends_with("(Ctrl+Z)") && REDO.ends_with("(Ctrl+Y)"));
        let undo = letter("z", Modifiers::COMMAND);
        assert!(matches!(undo, Some(Message::Edit(edit::Act::Undo))));
        let redo = letter("y", Modifiers::COMMAND);
        assert!(matches!(redo, Some(Message::Edit(edit::Act::Redo))));
        assert!(ADD.ends_with("(+)"));
        let adds = letter("+", alone);
        assert!(matches!(adds, Some(Message::Add(crate::adding::Act::Open))));
        let moves = |press, down: bool| {
            let heard = window.key(&Key::Named(press), Modifiers::ALT, false);
            matches!(heard, Some(Message::Edit(edit::Act::Move { down: d })) if d == down)
        };
        assert!(UP.ends_with("(Alt+Up)") && moves(Named::ArrowUp, false));
        assert!(DOWN.ends_with("(Alt+Down)") && moves(Named::ArrowDown, true));
    }
}
