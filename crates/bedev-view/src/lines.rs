//! A text shown line by line, each line with its number. Only the lines in
//! sight are drawn, so a long text costs a frame no more than a short one.

use std::sync::{Arc, Mutex};

use bedev_project::{Line, TAKES};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self, Paragraph as _};
use iced::advanced::widget::operation::scrollable::{AbsoluteOffset, Scrollable};
use iced::advanced::widget::{tree, Id, Operation, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::widget::scrollable;
use iced::{
    alignment, Color, Element, Event, Fill, Font, Length, Pixels, Point, Rectangle, Size, Vector,
};

use crate::outline;
use crate::palette::Palette;

/// Which syntax highlighting rules apply to a numbered text pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Part,
    Gcode,
    /// A setup's sheet: plain words under headings in capitals.
    Sheet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Text,
    Keyword,
    Kind,
    Field,
    String,
    Number,
    Cut,
    Rapid,
    Comment,
}

impl Token {
    fn color(self, palette: &Palette) -> Color {
        match self {
            Token::Text => palette.text,
            Token::Keyword => palette.syntax.keyword,
            Token::Kind => palette.syntax.kind,
            Token::Field => palette.syntax.field,
            Token::String => palette.syntax.string,
            Token::Number => palette.syntax.number,
            Token::Cut => palette.syntax.cut,
            Token::Rapid => palette.syntax.rapid,
            Token::Comment => palette.syntax.comment,
        }
    }
}

/// One colored span on a line: `(char_col, slice, token)`.
type Span<'a> = (usize, &'a str, Token);

fn is_number(word: &str) -> bool {
    let digits = word.strip_prefix('-').unwrap_or(word);
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.matches('.').count() <= 1
}

fn is_part_keyword(word: &str) -> bool {
    Line::of(word).is_some() || matches!(word, "arc" | "cw" | "ccw" | "on" | "off" | "mm" | "inch")
}

fn is_part_kind(word: &str) -> bool {
    TAKES.iter().any(|takes| takes.kind == Some(word))
}

/// Tokenizes one `.part` line into colored spans without regexes.
fn tokenize_part(line: &str) -> Vec<Span<'_>> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut col = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            let ch = line[i..].chars().next().unwrap();
            i += ch.len_utf8();
            col += 1;
            continue;
        }
        if b == b'#' {
            out.push((col, &line[i..], Token::Comment));
            break;
        }
        if b == b'"' {
            let start = i;
            let start_col = col;
            i += 1;
            col += 1;
            while i < bytes.len() {
                let ch = line[i..].chars().next().unwrap();
                i += ch.len_utf8();
                col += 1;
                if ch == '"' {
                    break;
                }
            }
            out.push((start_col, &line[start..i], Token::String));
            continue;
        }
        if matches!(b, b'(' | b')' | b',' | b'=') {
            out.push((col, &line[i..i + 1], Token::Comment));
            i += 1;
            col += 1;
            continue;
        }
        let start = i;
        let start_col = col;
        while i < bytes.len() {
            let c = bytes[i];
            if c.is_ascii_whitespace() || matches!(c, b'#' | b'"' | b'(' | b')' | b',' | b'=') {
                break;
            }
            let ch = line[i..].chars().next().unwrap();
            i += ch.len_utf8();
            col += 1;
        }
        let word = &line[start..i];
        // Check if this identifier is a field name immediately before `=`.
        let next_non_ws = bytes[i..].iter().find(|c| !c.is_ascii_whitespace());
        let token = if next_non_ws == Some(&b'=') {
            Token::Field
        } else if is_number(word) {
            Token::Number
        } else if is_part_keyword(word) {
            Token::Keyword
        } else if is_part_kind(word) {
            Token::Kind
        } else {
            Token::Text
        };
        out.push((start_col, word, token));
    }
    out
}

/// Tokenizes one line of a setup's sheet: a heading, which begins with
/// capitals, is coloured as far as its capitals go, and every other line
/// is plain.
fn tokenize_sheet(line: &str) -> Vec<Span<'_>> {
    let capital = |c: char| c.is_ascii_uppercase() || c == ' ';
    let head = line.find(|c: char| !capital(c)).unwrap_or(line.len());
    let heading = line[..head].trim_end();
    if heading.len() < 2 {
        return vec![(0, line, Token::Text)];
    }
    let mut out = vec![(0, heading, Token::Keyword)];
    let rest = &line[heading.len()..];
    if !rest.is_empty() {
        out.push((heading.chars().count(), rest, Token::Comment));
    }
    out
}

/// Tokenizes one G-code line into colored spans.
fn tokenize_gcode(line: &str) -> Vec<Span<'_>> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut col = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            let ch = line[i..].chars().next().unwrap();
            i += ch.len_utf8();
            col += 1;
            continue;
        }
        if b == b';' || b == b'%' {
            out.push((col, &line[i..], Token::Comment));
            break;
        }
        if b == b'(' {
            let start = i;
            let start_col = col;
            while i < bytes.len() {
                let ch = line[i..].chars().next().unwrap();
                i += ch.len_utf8();
                col += 1;
                if ch == ')' {
                    break;
                }
            }
            out.push((start_col, &line[start..i], Token::Comment));
            continue;
        }
        let start = i;
        let start_col = col;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && !matches!(bytes[i], b';' | b'(')
        {
            let ch = line[i..].chars().next().unwrap();
            i += ch.len_utf8();
            col += 1;
        }
        let word = &line[start..i];
        // A word that begins with a character of more than one byte has
        // no letter of a program's to be split after.
        let (upper, rest) = match word.as_bytes()[0] {
            first if first.is_ascii() => (first.to_ascii_uppercase(), &word[1..]),
            _ => (0, word),
        };
        match upper {
            b'G' => {
                let token = match rest {
                    "0" | "00" => Token::Rapid,
                    "1" | "01" | "2" | "02" | "3" | "03" => Token::Cut,
                    _ => Token::Keyword,
                };
                out.push((start_col, word, token));
            }
            b'M' | b'T' | b'H' | b'S' => out.push((start_col, word, Token::Kind)),
            b'F' => out.push((start_col, word, Token::Number)),
            b'X' | b'Y' | b'Z' | b'A' | b'B' | b'C' | b'I' | b'J' | b'K' | b'U' | b'V' | b'W'
                if !rest.is_empty() && is_number(rest) =>
            {
                out.push((start_col, &word[..1], Token::Field));
                out.push((start_col + 1, rest, Token::Text));
            }
            _ => out.push((start_col, word, Token::Text)),
        }
    }
    out
}

/// A text and where each of its lines begins.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Numbered {
    text: String,
    /// The byte each line begins at.
    starts: Vec<usize>,
    /// How many characters the longest line has.
    widest: usize,
}

impl Numbered {
    pub fn of(text: String) -> Self {
        let mut starts = Vec::new();
        let mut widest = 0;
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            starts.push(at);
            widest = widest.max(line.trim_end_matches(['\n', '\r']).chars().count());
            at += line.len();
        }
        Self {
            text,
            starts,
            widest,
        }
    }

    /// The text, whole.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How many characters the longest line has.
    pub fn widest(&self) -> usize {
        self.widest
    }

    /// How many lines the text has.
    pub fn len(&self) -> usize {
        self.starts.len()
    }

    /// The line with this number, from one, without its end.
    pub fn line(&self, number: usize) -> Option<&str> {
        let from = *self.starts.get(number.checked_sub(1)?)?;
        let to = self.starts.get(number).copied().unwrap_or(self.text.len());
        Some(self.text[from..to].trim_end_matches(['\n', '\r']))
    }
}

/// The size of the text's letters and the height of one of its lines.
const LETTERS: f32 = 13.0;
const LINE: f32 = 18.0;

/// How wide the line down the left of the lit lines is.
const MARK: f32 = 2.0;

/// The room before a line's number, which the lit lines' mark stands in,
/// and between the number and the line's text.
const BEFORE_NUMBER: f32 = 6.0;
const AFTER_NUMBER: f32 = 12.0;

/// How many lines stay in sight above lines that are scrolled to.
const ABOVE: f32 = 2.0;

/// The room left past the end of the longest line and under the last one,
/// where the bars the text is scrolled by lie over it.
const UNDER_BARS: f32 = 14.0;

/// Width reserved along the right or bottom edge of the viewport when a
/// scrollbar is present, so text never paints underneath the track.
const BAR_INSET: f32 = 10.0;

/// What the widget keeps between frames.
#[derive(Debug, Default)]
struct Measured {
    /// How wide one letter is. Nothing until the first layout measures it.
    letter: Option<f32>,
}

/// The lines themselves, as high as all of them together: what the
/// scrolling moves.
struct Rows<'a, Message> {
    text: &'a Numbered,
    /// The first and last of the lines that are lit, from one.
    lit: Option<(usize, usize)>,
    /// One highlighted line inside `lit` (e.g. the active playhead step).
    active: Option<usize>,
    syntax: Syntax,
    palette: Palette,
    /// Whether pressing a line, from one, chooses anything.
    chooses: Box<dyn Fn(usize) -> bool + 'a>,
    /// What pressing such a line says.
    press: fn(usize) -> Message,
}

fn written<C>(content: C, wide: f32, align_x: text::Alignment) -> text::Text<C, Font> {
    text::Text {
        content,
        bounds: Size::new(wide, LINE),
        size: Pixels(LETTERS),
        line_height: text::LineHeight::Absolute(Pixels(LINE)),
        font: Font::MONOSPACE,
        align_x,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    }
}

impl<Message> Rows<'_, Message> {
    /// How wide the numbers' column is.
    fn numbers(&self, letter: f32) -> f32 {
        let digits = self.text.len().max(1).ilog10() + 1;
        digits as f32 * letter
    }

    /// The line the cursor is over, from one.
    fn under(&self, bounds: Rectangle, cursor: mouse::Cursor, seen: &Rectangle) -> Option<usize> {
        let at = cursor.position().filter(|at| seen.contains(*at))?;
        let down = at.y - bounds.y;
        let line = (down / LINE).floor() as usize + 1;
        (down >= 0.0 && line <= self.text.len()).then_some(line)
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Rows<'_, Message>
where
    Renderer: text::Renderer<Font = Font>,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Measured>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Measured::default())
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        let measured = tree.state.downcast_mut::<Measured>();
        let letter = *measured.letter.get_or_insert_with(|| {
            let one = written("0", f32::INFINITY, text::Alignment::Left);
            Renderer::Paragraph::with_text(one).min_width()
        });
        let wide =
            BEFORE_NUMBER + self.numbers(letter) + AFTER_NUMBER + self.text.widest as f32 * letter;
        layout::Node::new(Size::new(
            wide + UNDER_BARS,
            self.text.len() as f32 * LINE + UNDER_BARS,
        ))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(letter) = tree.state.downcast_ref::<Measured>().letter else {
            return;
        };
        let bar_right = if bounds.height > viewport.height {
            BAR_INSET
        } else {
            0.0
        };
        let bar_bottom = if bounds.width > viewport.width {
            BAR_INSET
        } else {
            0.0
        };
        let visible_width = (viewport.width - bar_right).max(0.0);
        let visible_bottom = (viewport.y + viewport.height - bar_bottom).max(viewport.y);
        let top = viewport.y.max(bounds.y);
        let bottom = visible_bottom.min(bounds.y + bounds.height);
        if bottom <= top || visible_width <= 0.0 {
            return;
        }
        let seen = Rectangle {
            x: viewport.x,
            y: top,
            width: visible_width,
            height: bottom - top,
        };
        if let Some((first, last)) = self.lit {
            // The lit lines stand on one strip, as wide as what is in sight.
            let from = (bounds.y + (first as f32 - 1.0) * LINE).max(top);
            let to = (bounds.y + last as f32 * LINE).min(bottom);
            if to > from {
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle {
                            x: viewport.x,
                            y: from,
                            width: visible_width,
                            height: to - from,
                        },
                        ..Quad::default()
                    },
                    self.palette.lit,
                );
                // And a line down their left says where they begin and end.
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle {
                            x: viewport.x,
                            y: from,
                            width: MARK,
                            height: to - from,
                        },
                        ..Quad::default()
                    },
                    self.palette.accent,
                );
            }
        }
        if let Some(active) = self.active {
            let from = (bounds.y + (active as f32 - 1.0) * LINE).max(top);
            let to = (bounds.y + active as f32 * LINE).min(bottom);
            if to > from {
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle {
                            x: viewport.x,
                            y: from,
                            width: visible_width,
                            height: to - from,
                        },
                        ..Quad::default()
                    },
                    self.palette.chosen,
                );
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle {
                            x: viewport.x,
                            y: from,
                            width: MARK + 1.0,
                            height: to - from,
                        },
                        ..Quad::default()
                    },
                    self.palette.accent,
                );
            }
        }
        let numbers = self.numbers(letter);
        let text_x = bounds.x + BEFORE_NUMBER + numbers + AFTER_NUMBER;
        let first = ((top - bounds.y) / LINE).floor() as usize;
        let last = (((bottom - bounds.y) / LINE).ceil() as usize).min(self.text.len());
        for at in first..last {
            let Some(line) = self.text.line(at + 1) else {
                break;
            };
            let y = (bounds.y + at as f32 * LINE).round();
            let num_color = if self.active == Some(at + 1) {
                self.palette.accent
            } else {
                self.palette.quiet
            };
            renderer.fill_text(
                written((at + 1).to_string(), numbers, text::Alignment::Right),
                Point::new((bounds.x + BEFORE_NUMBER + numbers).round(), y),
                num_color,
                seen,
            );
            if line.is_empty() {
                continue;
            }
            let spans = match self.syntax {
                Syntax::Part => tokenize_part(line),
                Syntax::Gcode => tokenize_gcode(line),
                Syntax::Sheet => tokenize_sheet(line),
            };
            for (col, slice, token) in spans {
                renderer.fill_text(
                    written(slice.to_string(), bounds.width, text::Alignment::Left),
                    Point::new((text_x + col as f32 * letter).round(), y),
                    token.color(&self.palette),
                    seen,
                );
            }
        }
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if shell.is_event_captured() {
            return;
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            let line = self.under(layout.bounds(), cursor, viewport);
            if let Some(line) = line.filter(|line| (self.chooses)(*line)) {
                shell.publish((self.press)(line));
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        match self.under(layout.bounds(), cursor, viewport) {
            Some(line) if (self.chooses)(line) => mouse::Interaction::Pointer,
            _ => mouse::Interaction::None,
        }
    }
}

/// A text with its lines numbered, in a pane it scrolls in both ways. The
/// lines `lit` names, first and last from one, are lit, and `active` marks
/// a single highlighted line (such as the playhead's step in a program).
/// Pressing a line that `chooses` says `press` of its number.
#[allow(clippy::too_many_arguments)]
pub fn view<'a, Message: Clone + 'a>(
    id: Id,
    text: &'a Numbered,
    lit: Option<(usize, usize)>,
    active: Option<usize>,
    syntax: Syntax,
    palette: Palette,
    chooses: impl Fn(usize) -> bool + 'a,
    press: fn(usize) -> Message,
) -> Element<'a, Message> {
    let rows = Rows {
        text,
        lit,
        active,
        syntax,
        palette,
        chooses: Box::new(chooses),
        press,
    };
    scrollable(Element::new(rows))
        .id(id)
        .direction(scrollable::Direction::Both {
            vertical: outline::bar(),
            horizontal: outline::bar(),
        })
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill)
        .into()
}

/// The strip of a text its lines `first` to `last`, from one, stand on:
/// how far down the text its top and its bottom are.
pub fn strip(first: usize, last: usize) -> (f32, f32) {
    (first.saturating_sub(1) as f32 * LINE, last as f32 * LINE)
}

/// Where something `high` of which is in sight, scrolled down by `at`, goes
/// to bring the strip from `top` to `bottom` into sight. Nothing when the
/// strip is in sight already: all of it, or as much as there is room for.
fn brought(top: f32, bottom: f32, at: f32, high: f32) -> Option<f32> {
    let spare = high - (bottom - top);
    let in_sight = if spare >= 0.0 {
        top >= at && bottom <= at + high
    } else {
        // A strip higher than what is in sight fills it, or begins in its
        // upper half.
        top <= at + high / 2.0 && bottom >= at + high
    };
    if in_sight {
        return None;
    }
    // A strip with room to spare has a few lines in sight above it, and a
    // strip higher than what is in sight shows its top under one line.
    let above = if spare >= 0.0 {
        spare.min(ABOVE * LINE)
    } else {
        LINE
    };
    Some((top - above).max(0.0))
}

/// Scrolls what goes by this id until a strip of it is in sight, if it is
/// not. `strip` is given how high all of it is and says how far down it
/// the strip's top and bottom are, if there is such a strip.
pub fn reveal(target: Id, strip: impl Fn(f32) -> Option<(f32, f32)> + Send) -> impl Operation {
    struct Reveal<S> {
        target: Id,
        strip: S,
    }

    impl<S: Fn(f32) -> Option<(f32, f32)> + Send> Operation for Reveal<S> {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&Id>,
            bounds: Rectangle,
            content_bounds: Rectangle,
            translation: Vector,
            state: &mut dyn Scrollable,
        ) {
            if id != Some(&self.target) {
                return;
            }
            let Some((top, bottom)) = (self.strip)(content_bounds.height) else {
                return;
            };
            // The bar along the bottom lies over what is in sight.
            let high = bounds.height - UNDER_BARS;
            if let Some(y) = brought(top, bottom, translation.y, high) {
                state.scroll_to(AbsoluteOffset {
                    x: None,
                    y: Some(y),
                });
            }
        }
    }

    Reveal { target, strip }
}

/// Finds how far down what is scrolled by `within` the thing that goes by
/// `target` stands, and how far down it ends, for [`reveal`] to be told
/// after it.
pub fn find(within: Id, target: Id, strip: Arc<Mutex<Option<(f32, f32)>>>) -> impl Operation {
    struct Find {
        within: Id,
        target: Id,
        /// How far down the window what is scrolled begins.
        top: Option<f32>,
        strip: Arc<Mutex<Option<(f32, f32)>>>,
    }

    impl Operation for Find {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&Id>,
            _bounds: Rectangle,
            content_bounds: Rectangle,
            _translation: Vector,
            _state: &mut dyn Scrollable,
        ) {
            if id == Some(&self.within) {
                self.top = Some(content_bounds.y);
            }
        }

        fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
            if let Some(top) = self.top.filter(|_| id == Some(&self.target)) {
                let from = bounds.y - top;
                if let Ok(mut strip) = self.strip.lock() {
                    *strip = Some((from, from + bounds.height));
                }
            }
        }
    }

    Find {
        within,
        target,
        top: None,
        strip,
    }
}

/// How far what each pane shows is scrolled: the ids of what is scrolled,
/// with how far each was when it was last in sight.
#[derive(Debug, Clone, Default)]
pub struct Places(Vec<(Id, Vector)>);

impl Places {
    /// Scrolls what goes by `id` to where it was when it was last in sight,
    /// or to its top when it never was.
    pub fn back(&self, id: Id) -> impl Operation {
        struct Back {
            id: Id,
            to: Vector,
        }

        impl Operation for Back {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }

            fn scrollable(
                &mut self,
                id: Option<&Id>,
                _bounds: Rectangle,
                _content_bounds: Rectangle,
                _translation: Vector,
                state: &mut dyn Scrollable,
            ) {
                if id == Some(&self.id) {
                    state.scroll_to(AbsoluteOffset {
                        x: Some(self.to.x),
                        y: Some(self.to.y),
                    });
                }
            }
        }

        let was = self.0.iter().find(|(known, _)| *known == id);
        Back {
            to: was.map_or(Vector::ZERO, |(_, to)| *to),
            id,
        }
    }
}

/// Takes down how far everything in sight that goes by an id is scrolled.
impl Operation for Places {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        let Some(id) = id else { return };
        match self.0.iter_mut().find(|(known, _)| known == id) {
            Some((_, to)) => *to = translation,
            None => self.0.push((id.clone(), translation)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_word_that_begins_with_no_ascii_character_is_drawn_as_text() {
        let line = "G1 X1 \u{d8}6 \u{b5}m (\u{e9}t\u{e9}) \u{2300}";
        let words: Vec<&str> = tokenize_gcode(line).iter().map(|span| span.1).collect();
        assert_eq!(
            words,
            [
                "G1",
                "X",
                "1",
                "\u{d8}6",
                "\u{b5}m",
                "(\u{e9}t\u{e9})",
                "\u{2300}"
            ]
        );
        let lone = tokenize_gcode("\u{d8}");
        assert!(lone.iter().all(|span| span.2 == Token::Text));
    }

    #[test]
    fn lines_are_numbered_from_one_and_come_without_their_ends() {
        let text = Numbered::of("units mm\r\n\n# note\nlast".to_string());
        assert_eq!(text.len(), 4);
        assert_eq!(text.line(0), None);
        assert_eq!(text.line(1), Some("units mm"));
        assert_eq!(text.line(2), Some(""));
        assert_eq!(text.line(3), Some("# note"));
        assert_eq!(text.line(4), Some("last"));
        assert_eq!(text.line(5), None);
        assert_eq!(text.widest, 8);

        // A text that ends its last line has no line after it.
        assert_eq!(Numbered::of("a\nb\n".to_string()).len(), 2);
        assert_eq!(Numbered::of(String::new()).len(), 0);
    }

    #[test]
    fn lines_in_sight_stay_where_they_are() {
        // Lines 3 to 5 of a text showing ten lines from its top.
        let (top, bottom) = (2.0 * LINE, 5.0 * LINE);
        assert_eq!(brought(top, bottom, 0.0, 10.0 * LINE), None);
        assert_eq!(brought(top, bottom, 2.0 * LINE, 3.0 * LINE), None);
    }

    #[test]
    fn lines_out_of_sight_are_brought_in_with_lines_above_them() {
        let (top, bottom) = (40.0 * LINE, 42.0 * LINE);
        let high = 10.0 * LINE;
        // From above and from below, the strip lands the same way.
        for at in [0.0, 100.0 * LINE, 40.5 * LINE] {
            assert_eq!(brought(top, bottom, at, high), Some(38.0 * LINE));
        }
        // Near the top of the text there is nothing above to show.
        assert_eq!(brought(0.0, LINE, 50.0 * LINE, high), Some(0.0));
        // One that only just fits has what room there is above it.
        assert_eq!(brought(top, 49.0 * LINE, 0.0, high), Some(39.0 * LINE));
    }

    #[test]
    fn a_strip_higher_than_what_is_in_sight_shows_its_top_or_fills_it() {
        let (top, bottom) = (40.0 * LINE, 80.0 * LINE);
        let high = 10.0 * LINE;
        // Out of sight, or with only its end in sight, it is brought in
        // with one line above its top.
        for at in [0.0, 34.0 * LINE, 75.0 * LINE, 100.0 * LINE] {
            assert_eq!(brought(top, bottom, at, high), Some(39.0 * LINE));
        }
        // Beginning in the upper half of what is in sight, or filling it,
        // it stays.
        for at in [
            35.0 * LINE,
            39.0 * LINE,
            40.0 * LINE,
            55.0 * LINE,
            70.0 * LINE,
        ] {
            assert_eq!(brought(top, bottom, at, high), None);
        }
    }

    #[test]
    fn a_line_stands_on_a_strip_as_high_as_itself() {
        assert_eq!(strip(1, 1), (0.0, LINE));
        assert_eq!(strip(4, 6), (3.0 * LINE, 6.0 * LINE));
    }

    #[test]
    fn part_and_gcode_tokenizers_classify_key_syntax_roles() {
        let part = tokenize_part("tool T5 Endmill(dia=10.0, holder=\"ER20\") # rough");
        assert!(part.contains(&(0, "tool", Token::Keyword)));
        assert!(part.contains(&(5, "T5", Token::Text)));
        assert!(part.contains(&(8, "Endmill", Token::Kind)));
        assert!(part.contains(&(16, "dia", Token::Field)));
        assert!(part.contains(&(20, "10.0", Token::Number)));
        assert!(part.contains(&(26, "holder", Token::Field)));
        assert!(part.contains(&(33, "\"ER20\"", Token::String)));
        assert!(part
            .iter()
            .any(|(_, s, t)| *s == "# rough" && *t == Token::Comment));

        let gcode = tokenize_gcode("G01 X12.500 Y-4.000 F800.000 (cut)");
        assert!(gcode.contains(&(0, "G01", Token::Cut)));
        assert!(gcode.contains(&(4, "X", Token::Field)));
        assert!(gcode.contains(&(5, "12.500", Token::Text)));
        assert!(gcode.contains(&(12, "Y", Token::Field)));
        assert!(gcode.contains(&(13, "-4.000", Token::Text)));
        assert!(gcode.contains(&(20, "F800.000", Token::Number)));
        assert!(gcode.contains(&(29, "(cut)", Token::Comment)));

        let rapid = tokenize_gcode("G00 Z5.000");
        assert!(rapid.contains(&(0, "G00", Token::Rapid)));
        let setup = tokenize_gcode("M06 T5");
        assert!(setup.contains(&(0, "M06", Token::Kind)));
        assert!(setup.contains(&(4, "T5", Token::Kind)));
    }
}
