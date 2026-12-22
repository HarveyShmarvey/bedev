//! What is offered for a value being typed floats beneath it, over what
//! stands under it, and takes no room of its own: nothing in the pane
//! moves when it comes or goes, so a press aimed at a row lands on that
//! row whichever value was being typed when it was aimed.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Renderer as _, Shell};
use iced::widget::container;
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

use crate::palette::Palette;

/// The gap between what is typed and what floats beneath it.
const GAP: f32 = 3.0;

/// `over` with `floating` beneath it, as wide as it at most, taking the
/// room of `over` alone. What `over` keeps from one frame to the next, the
/// keyboard among it, it keeps whether or not anything floats.
pub fn beneath<'a, Message: 'a>(
    over: impl Into<Element<'a, Message>>,
    floating: Option<Element<'a, Message>>,
    palette: Palette,
) -> Element<'a, Message> {
    let over = over.into();
    let floating = floating.map(|floating| {
        container(floating)
            .padding([4, 6])
            .style(move |_| palette.tooltip())
            .into()
    });
    Element::new(Beneath { over, floating })
}

struct Beneath<'a, Message> {
    over: Element<'a, Message>,
    floating: Option<Element<'a, Message>>,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Beneath<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        std::iter::once(&self.over)
            .chain(&self.floating)
            .map(Tree::new)
            .collect()
    }

    fn diff(&self, tree: &mut Tree) {
        match &self.floating {
            Some(floating) => tree.diff_children(&[&self.over, floating]),
            None => tree.diff_children(&[&self.over]),
        }
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn size(&self) -> Size<Length> {
        self.over.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.over.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.over
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.over.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.over.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.over.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.over
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let (over, floating) = tree.children.split_at_mut(1);
        let own = self.over.as_widget_mut().overlay(
            &mut over[0],
            layout,
            renderer,
            viewport,
            translation,
        );
        let (Some(content), Some(tree)) = (&mut self.floating, floating.first_mut()) else {
            return own;
        };
        // What is scrolled out of sight has nothing floating beneath it.
        let under = layout.bounds() + translation;
        if !viewport.intersects(&under) {
            return own;
        }
        let floating = overlay::Element::new(Box::new(Floating {
            content,
            tree,
            place: place(under, *viewport),
        }));
        let both = own.into_iter().chain([floating]).collect();
        Some(overlay::Group::with_children(both).overlay())
    }
}

/// Where what floats beneath something standing in `under` is put, and
/// how wide it may be, in what is in sight of the pane, `sight`: under it
/// when it has a height's room there, and over it when it has not.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    under: Rectangle,
    sight: Rectangle,
}

fn place(under: Rectangle, sight: Rectangle) -> Place {
    Place { under, sight }
}

impl Place {
    /// The top left of something `high` that floats there.
    fn of(&self, high: f32) -> Point {
        let below = self.under.y + self.under.height + GAP;
        let above = self.under.y - GAP - high;
        let fits = below + high <= self.sight.y + self.sight.height;
        let y = if fits || above < self.sight.y {
            below
        } else {
            above
        };
        Point::new(self.under.x, y)
    }
}

struct Floating<'a, 'b, Message> {
    content: &'a mut Element<'b, Message>,
    tree: &'a mut Tree,
    place: Place,
}

impl<Message> overlay::Overlay<Message, iced::Theme, iced::Renderer> for Floating<'_, '_, Message> {
    fn layout(&mut self, renderer: &iced::Renderer, _bounds: Size) -> layout::Node {
        let most = Size::new(self.place.under.width, f32::INFINITY);
        let limits = layout::Limits::new(Size::ZERO, most);
        let node = self
            .content
            .as_widget_mut()
            .layout(self.tree, renderer, &limits);
        let at = self.place.of(node.size().height);
        node.move_to(at)
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();
        renderer.with_layer(bounds, |renderer| {
            self.content
                .as_widget()
                .draw(self.tree, renderer, theme, style, layout, cursor, &bounds);
        });
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        self.content.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            &layout.bounds(),
        );
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &layout.bounds(),
            renderer,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_floats_stands_under_what_is_typed_and_over_it_when_there_is_no_room_under() {
        let sight = Rectangle::new(Point::new(10.0, 100.0), Size::new(300.0, 400.0));
        let under = |y: f32| Rectangle::new(Point::new(90.0, y), Size::new(200.0, 20.0));
        // Under it, at its left, a gap below.
        let middle = place(under(200.0), sight);
        assert_eq!(middle.of(40.0), Point::new(90.0, 220.0 + GAP));
        // At the foot of what is in sight there is no room under it, and
        // it stands over it.
        let foot = place(under(470.0), sight);
        assert_eq!(foot.of(40.0), Point::new(90.0, 470.0 - GAP - 40.0));
        // Too high for either, it stands under it.
        assert_eq!(foot.of(900.0), Point::new(90.0, 490.0 + GAP));
    }

    /// The tree's state of what is typed, wherever in it that stands.
    fn typed(tree: &mut Tree) -> Option<&mut Typed> {
        if tree.tag == tree::Tag::of::<Typed>() {
            return Some(tree.state.downcast_mut::<Typed>());
        }
        tree.children.iter_mut().find_map(typed)
    }

    type Typed = iced::widget::text_input::State<
        <iced::Renderer as iced::advanced::text::Renderer>::Paragraph,
    >;

    #[test]
    fn what_is_typed_keeps_the_keyboard_when_what_floats_comes_and_goes() {
        use iced::widget::{text, text_input};
        let palette = Palette::of(&crate::theme::THEMES[0], &crate::palette::Own::default());
        let row = |floats: bool| -> Element<'static, ()> {
            let floating = floats.then(|| text("used").into());
            beneath(text_input("", ""), floating, palette)
        };
        let mut tree = Tree::new(row(false));
        typed(&mut tree).expect("something is typed").focus();
        // What is offered comes once it has the keyboard, and goes when
        // what is typed is none of it.
        for floats in [true, false, true] {
            tree.diff(row(floats));
            let typed = typed(&mut tree).expect("something is typed");
            assert!(typed.is_focused(), "floating: {floats}");
        }
    }
}
