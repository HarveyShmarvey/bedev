//! A line that gives way: one line of small text that is cut short, with
//! `…` where it is cut, when there is not the room for all of it, and a
//! row whose first thing is given only the room its others leave, so that
//! what is pressed in the row is always whole.

use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self, Paragraph as _};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{
    alignment, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Size, Vector,
};

use crate::kit::STATUS;

/// What stands where a line is cut short.
pub const CUT: &str = "…";

/// `said`, or as much of its beginning as with [`CUT`] after it is no
/// wider than `room`, where `wide` says how wide a line is. Nothing but
/// the cut where not one letter has the room.
pub fn shortened(said: &str, room: f32, wide: &dyn Fn(&str) -> f32) -> String {
    if wide(said) <= room {
        return said.to_string();
    }
    let ends: Vec<usize> = said.char_indices().map(|(at, _)| at).collect();
    let cut = |letters: usize| format!("{}{CUT}", said[..ends[letters]].trim_end());
    // The most letters that fit: with none it is the cut alone.
    let (mut fits, mut over) = (0, ends.len());
    while over - fits > 1 {
        let middle = fits + (over - fits) / 2;
        if wide(&cut(middle)) <= room {
            fits = middle;
        } else {
            over = middle;
        }
    }
    cut(fits)
}

/// One line of small text, cut short where it has not the room.
pub struct Short {
    said: String,
    color: Option<Color>,
}

/// `said` as one line of small text that is cut short where it has not
/// the room, in `color`, or in the colour of what it stands in.
pub fn short(said: impl Into<String>, color: Option<Color>) -> Short {
    Short {
        said: said.into(),
        color,
    }
}

/// What of a line is shown, kept between frames with what it was
/// measured for.
#[derive(Debug, Default)]
struct Shown {
    of: String,
    room: f32,
    shown: String,
    wide: f32,
}

fn written<C>(content: C, bounds: Size) -> text::Text<C, Font> {
    text::Text {
        content,
        bounds,
        size: Pixels(STATUS),
        line_height: text::LineHeight::default(),
        font: Font::DEFAULT,
        align_x: text::Alignment::Left,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Short
where
    Renderer: text::Renderer<Font = Font>,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shown>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shown::default())
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let shown = tree.state.downcast_mut::<Shown>();
        let room = limits.max().width;
        if shown.of != self.said || shown.room != room || shown.shown.is_empty() {
            let wide = |said: &str| {
                Renderer::Paragraph::with_text(written(said, Size::INFINITE)).min_width()
            };
            shown.shown = shortened(&self.said, room, &wide);
            shown.wide = wide(&shown.shown);
            shown.of.clone_from(&self.said);
            shown.room = room;
        }
        let high = text::LineHeight::default().to_absolute(Pixels(STATUS)).0;
        layout::Node::new(Size::new(shown.wide.min(room), high))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let shown = tree.state.downcast_ref::<Shown>();
        let bounds = layout.bounds();
        renderer.fill_text(
            written(shown.shown.clone(), bounds.size()),
            bounds.position(),
            self.color.unwrap_or(style.text_color),
            *viewport,
        );
    }
}

impl<'a, Message, Theme, Renderer> From<Short> for Element<'a, Message, Theme, Renderer>
where
    Renderer: text::Renderer<Font = Font>,
{
    fn from(short: Short) -> Self {
        Element::new(short)
    }
}

/// Where the two things of a row that gives way stand, and how much room
/// the row takes: `rest` whole at the right of `first`, a `gap` between
/// them, each in the middle of the row's height.
fn placed(first: Size, rest: Size, gap: f32) -> (Point, Point, Size) {
    let high = first.height.max(rest.height);
    let middle = |of: Size| (high - of.height) / 2.0;
    (
        Point::new(0.0, middle(first)),
        Point::new(first.width + gap, middle(rest)),
        Size::new(first.width + gap + rest.width, high),
    )
}

/// The room `first` is given in a row `room` wide whose `rest` is whole.
fn left_for_first(room: f32, rest: Size, gap: f32) -> f32 {
    (room - rest.width - gap).max(0.0)
}

/// `first` and then `rest`, a `gap` between them, as one row: `rest` is
/// given the room it asks, and `first` what that leaves.
pub fn gives_way<'a, Message: 'a>(
    first: impl Into<Element<'a, Message>>,
    rest: impl Into<Element<'a, Message>>,
    gap: f32,
) -> Element<'a, Message> {
    Element::new(GivesWay {
        both: [first.into(), rest.into()],
        gap,
    })
}

struct GivesWay<'a, Message> {
    both: [Element<'a, Message>; 2],
    gap: f32,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for GivesWay<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.both.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.both);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let most = limits.max();
        let [first, rest] = &mut self.both;
        let (first_tree, rest_tree) = tree.children.split_at_mut(1);
        let loose = layout::Limits::new(Size::ZERO, most);
        let rest = rest
            .as_widget_mut()
            .layout(&mut rest_tree[0], renderer, &loose);
        let left = left_for_first(most.width, rest.size(), self.gap);
        let narrow = layout::Limits::new(Size::ZERO, Size::new(left, most.height));
        let first = first
            .as_widget_mut()
            .layout(&mut first_tree[0], renderer, &narrow);
        let (first_at, rest_at, size) = placed(first.size(), rest.size(), self.gap);
        layout::Node::with_children(size, vec![first.move_to(first_at), rest.move_to(rest_at)])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.both
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
                .for_each(|((child, state), layout)| {
                    child
                        .as_widget_mut()
                        .operate(state, layout, renderer, operation);
                });
        });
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
        for ((child, tree), layout) in self
            .both
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            child.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.both
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((child, tree), layout)| {
                child
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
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
        for ((child, tree), layout) in self.both.iter().zip(&tree.children).zip(layout.children()) {
            child
                .as_widget()
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        overlay::from_children(
            &mut self.both,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each letter seven wide, as the small letters nearly are.
    fn wide(said: &str) -> f32 {
        said.chars().count() as f32 * 7.0
    }

    #[test]
    fn a_line_with_the_room_is_whole_and_one_without_is_cut_to_what_fits() {
        const SAID: &str = "2.000 mm stands on `Window` at (37.695, 37.695, -2.000)";
        assert_eq!(shortened(SAID, wide(SAID), &wide), SAID);
        for room in [0.0, 7.0, 20.0, 70.0, 150.0, 300.0, wide(SAID) - 1.0] {
            let cut = shortened(SAID, room, &wide);
            assert!(cut.ends_with(CUT), "{cut}");
            let begins = cut.trim_end_matches(CUT);
            assert!(SAID.starts_with(begins), "{cut}");
            // It fits wherever the cut alone does.
            assert!(wide(&cut) <= room.max(wide(CUT)), "{cut} in {room}");
        }
        // As much is kept as fits: one letter more would not.
        assert_eq!(shortened(SAID, 70.0, &wide), "2.000 mm…");
        assert_eq!(shortened(SAID, 77.0, &wide), "2.000 mm s…");
        // No space is left standing before the cut, and letters of more
        // than one byte are cut between, not through.
        assert_eq!(shortened("ab cd", 28.0, &wide), "ab…");
        assert_eq!(shortened("⌀⌀⌀⌀", 21.0, &wide), "⌀⌀…");
        assert_eq!(shortened("abc", 0.0, &wide), CUT);
    }

    #[test]
    fn what_is_pressed_in_a_row_that_gives_way_is_whole_however_narrow_the_row() {
        let rest = Size::new(260.0, 18.0);
        for room in [1600.0, 700.0, 300.0, 200.0] {
            let left = left_for_first(room, rest, 6.0);
            let first = Size::new(left.min(480.0), 14.0);
            let (first_at, rest_at, size) = placed(first, rest, 6.0);
            // The rest is whole, at the right of the first, and where
            // there is the room for it at all it ends inside the row.
            assert_eq!(rest_at.x, first.width + 6.0);
            assert!(rest_at.x + rest.width <= room.max(rest.width + 6.0));
            assert_eq!(size.width, rest_at.x + rest.width);
            assert_eq!((first_at.y, rest_at.y), (2.0, 0.0));
        }
        assert_eq!(left_for_first(200.0, rest, 6.0), 0.0);
    }
}
