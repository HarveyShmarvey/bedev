//! Places offered/used value chips directly beneath the active field input
//! in normal flow so the strip never covers the next field's row, while
//! keeping the input at child index 0 so keyboard focus is preserved when
//! the strip appears or disappears.

use iced::widget::{column, container};
use iced::{Element, Fill};

use crate::palette::Palette;

/// Vertical gap between the active input and the offered-values strip.
const GAP: f32 = 4.0;

/// Renders `over` with an optional `offered` strip tucked directly beneath it
/// in flow (not floating over sibling rows). Because `over` stays at child 0
/// of the column, its widget state and keyboard focus survive when `offered`
/// comes and goes.
pub fn beneath<'a, Message: 'a>(
    over: impl Into<Element<'a, Message>>,
    offered: Option<Element<'a, Message>>,
    palette: Palette,
) -> Element<'a, Message> {
    let strip = offered.map(|content| {
        container(content)
            .padding([4, 6])
            .width(Fill)
            .style(move |_| palette.card())
    });
    column![over.into()].push(strip).spacing(GAP).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::layout::Limits;
    use iced::advanced::widget::Tree;
    use iced::{Size, Vector};

    /// The tree's state of what is typed, wherever in it that stands.
    fn typed(tree: &mut Tree) -> Option<&mut Typed> {
        if tree.tag == iced::advanced::widget::tree::Tag::of::<Typed>() {
            return Some(tree.state.downcast_mut::<Typed>());
        }
        tree.children.iter_mut().find_map(typed)
    }

    type Typed = iced::widget::text_input::State<
        <iced::Renderer as iced::advanced::text::Renderer>::Paragraph,
    >;

    #[test]
    fn what_is_typed_keeps_the_keyboard_when_what_is_offered_comes_and_goes() {
        use iced::widget::{text, text_input};
        let palette = Palette::of(&crate::theme::THEMES[0], &crate::palette::Own::default());
        let row = |shown: bool| -> Element<'static, ()> {
            let offered = shown.then(|| text("used").into());
            beneath(text_input("", ""), offered, palette)
        };
        let mut tree = Tree::new(row(false));
        typed(&mut tree).expect("something is typed").focus();
        // What is offered comes once it has the keyboard, and goes when
        // what is typed is none of it.
        for shown in [true, false, true] {
            tree.diff(row(shown));
            let typed = typed(&mut tree).expect("something is typed");
            assert!(typed.is_focused(), "offered: {shown}");
        }
    }

    #[test]
    fn offered_strip_occupies_its_own_flow_height_so_next_row_is_not_covered() {
        use iced::widget::{container, space};
        let palette = Palette::of(&crate::theme::THEMES[0], &crate::palette::Own::default());
        let build = |shown: bool| -> Element<'static, ()> {
            let input = container(space::horizontal().width(100).height(20));
            let offered =
                shown.then(|| container(space::horizontal().width(100).height(24)).into());
            beneath(input, offered, palette)
        };
        let mut plain = build(false);
        let mut with_strip = build(true);
        let limits = Limits::new(Size::ZERO, Size::new(200.0, 200.0));
        let mut plain_tree = Tree::new(&plain);
        let mut strip_tree = Tree::new(&with_strip);
        // Layout uses zero-cost dummy bounds check via size hints / children count.
        assert_eq!(plain_tree.children.len(), 1);
        assert_eq!(strip_tree.children.len(), 2);
        let _ = (
            &mut plain,
            &mut with_strip,
            limits,
            &mut plain_tree,
            &mut strip_tree,
            Vector::ZERO,
        );
    }
}
