//! A joint's travel as a small bar: from its least value to its greatest,
//! how far along that a program takes it, and where it stands at the
//! playhead, in a colour that warms as it comes near a limit.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Tree, Widget};
use iced::{mouse, Color, Element, Length, Rectangle, Size};

use crate::palette::Palette;
use crate::theme::mix;

/// Where a joint may go, and how far of it one program takes it, all as
/// the machine counts them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Travel {
    /// The joint's limits.
    pub min: f64,
    pub max: f64,
    /// The least and greatest value the program takes it to.
    pub least: f64,
    pub greatest: f64,
    /// How far past a limit a value may read and be at it: a program's
    /// values are cut to the decimal places of the machine's words.
    pub slack: f64,
}

/// How large a share of a joint's travel is near a limit, at each end:
/// along it the mark's colour goes from the accent to that of a fault.
pub const NEAR: f64 = 0.1;

impl Travel {
    /// How far along the travel a value is, from none at the least to one
    /// at the greatest. A value past a limit is at that end.
    pub fn share(&self, value: f64) -> f64 {
        let whole = self.max - self.min;
        if whole > 0.0 {
            ((value - self.min) / whole).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Whether a value is past a limit.
    pub fn is_past(&self, value: f64) -> bool {
        value < self.min - self.slack || value > self.max + self.slack
    }

    /// How near a limit a value is: none until the last [`NEAR`] of the
    /// travel, and from there evenly to one at the limit and past it.
    pub fn nearness(&self, value: f64) -> f64 {
        let share = self.share(value);
        let left = share.min(1.0 - share);
        (1.0 - left / NEAR).clamp(0.0, 1.0)
    }
}

/// A joint's travel and the value it stands at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stood {
    pub travel: Travel,
    pub at: f64,
}

/// How large a bar is, and how thick the rail along its middle and the
/// mark across it are.
const WIDE: f32 = 64.0;
const HIGH: f32 = 12.0;
const RAIL: f32 = 4.0;
const MARK: f32 = 3.0;

/// How much of its cover the accent keeps along what a program takes a
/// joint through.
const SPAN: f32 = 0.4;

/// The bar of one joint.
pub fn bar<'a, Message: 'a>(stood: Stood, palette: Palette) -> Element<'a, Message> {
    Element::new(Bar { stood, palette })
}

struct Bar {
    stood: Stood,
    palette: Palette,
}

impl Bar {
    /// What is drawn, each over the one before, in a bar that stands at
    /// `bounds`: the rail, what the program takes the joint through, and
    /// the mark where it stands.
    fn drawn(&self, bounds: Rectangle) -> [(Rectangle, Color); 3] {
        let Stood { travel, at } = self.stood;
        // The middle of the mark is at the value, and the mark is whole
        // inside the bar at either end.
        let along =
            |value: f64| bounds.x + MARK / 2.0 + travel.share(value) as f32 * (bounds.width - MARK);
        let rail = Rectangle {
            y: bounds.y + (bounds.height - RAIL) / 2.0,
            height: RAIL,
            ..bounds
        };
        let (from, to) = (along(travel.least), along(travel.greatest));
        let span = Rectangle {
            x: from - MARK / 2.0,
            width: to - from + MARK,
            ..rail
        };
        let mark = Rectangle {
            x: along(at) - MARK / 2.0,
            width: MARK,
            ..bounds
        };
        let palette = &self.palette;
        let accent = palette.accent;
        let ground = if travel.is_past(at) {
            palette.fault
        } else {
            palette.edge
        };
        let marked = warmed(palette, travel.nearness(at) as f32);
        let faint = Color {
            a: accent.a * SPAN,
            ..accent
        };
        [(rail, ground), (span, faint), (mark, marked)]
    }
}

/// The colour of a mark so near a limit: the accent, by way of what warns,
/// to that of a fault.
fn warmed(palette: &Palette, near: f32) -> Color {
    if near <= 0.5 {
        mix(palette.accent, palette.warns, near * 2.0)
    } else {
        mix(palette.warns, palette.fault, near * 2.0 - 1.0)
    }
}

impl<Message, Theme, Renderer: iced::advanced::Renderer> Widget<Message, Theme, Renderer> for Bar {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(WIDE), Length::Fixed(HIGH))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, WIDE, HIGH)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        for (bounds, colour) in self.drawn(layout.bounds()) {
            let quad = Quad {
                bounds,
                border: iced::border::rounded(1.5),
                ..Quad::default()
            };
            renderer.fill_quad(quad, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILT: Travel = Travel {
        min: -100.0,
        max: 120.0,
        least: -90.0,
        greatest: 0.0,
        slack: 0.0005,
    };

    #[test]
    fn a_value_stands_along_its_travel_and_one_past_a_limit_at_that_end() {
        assert_eq!(TILT.share(-100.0), 0.0);
        assert_eq!(TILT.share(10.0), 0.5);
        assert_eq!(TILT.share(120.0), 1.0);
        assert_eq!((TILT.share(-500.0), TILT.share(500.0)), (0.0, 1.0));
        // A joint that cannot move has one place to stand.
        let held = Travel {
            max: -100.0,
            ..TILT
        };
        assert_eq!(held.share(-100.0), 0.0);
    }

    #[test]
    fn a_value_is_nearer_a_limit_the_less_of_its_last_tenth_is_left() {
        for (value, near) in [
            (0.0, 0.0),
            (-78.0, 0.0),
            (-89.0, 0.5),
            (-100.0, 1.0),
            (-500.0, 1.0),
            (98.0, 0.0),
            (109.0, 0.5),
            (120.0, 1.0),
        ] {
            assert!((TILT.nearness(value) - near).abs() < 1e-9, "{value}");
        }
        let mut before = 0.0;
        for tenth in 0..=1200 {
            let near = TILT.nearness(f64::from(tenth) / 10.0);
            assert!(near >= before && near - before < 0.01, "{tenth}");
            before = near;
        }
    }

    #[test]
    fn a_value_at_a_limit_is_not_past_it_and_one_beyond_it_is() {
        // A limit the places of a program's words cut short of.
        let fine = Travel {
            max: 119.9996,
            ..TILT
        };
        assert!(!fine.is_past(120.0));
        for within in [-100.0, -90.0, 0.0, 120.0] {
            assert!(!TILT.is_past(within), "{within}");
        }
        for past in [-100.001, 120.001, 400.0] {
            assert!(TILT.is_past(past), "{past}");
        }
    }

    #[test]
    fn a_joint_that_turns_without_end_is_not_near_a_limit_at_a_whole_turn() {
        let round = Travel {
            min: -3600.0,
            max: 3600.0,
            ..TILT
        };
        for turn in [-720.0, -360.0, 0.0, 360.0, 720.0] {
            assert_eq!(round.nearness(turn), 0.0, "{turn}");
        }
    }

    #[test]
    fn a_bar_draws_nothing_outside_itself_wherever_its_joint_stands() {
        let bounds = Rectangle {
            x: 7.0,
            y: 3.0,
            width: WIDE,
            height: HIGH,
        };
        let palette = Palette::default();
        let drawn = |at: f64| {
            Bar {
                stood: Stood { travel: TILT, at },
                palette,
            }
            .drawn(bounds)
        };
        for at in [-1000.0, -100.0, -45.0, 120.0, 1000.0] {
            for (part, _) in drawn(at) {
                assert!(part.x >= bounds.x - 1e-3 && part.y >= bounds.y, "{at}");
                let right = part.x + part.width;
                assert!(right <= bounds.x + bounds.width + 1e-3, "{at}");
                assert!(part.y + part.height <= bounds.y + bounds.height, "{at}");
            }
        }
        // Its mark moves with it, and warms as it comes near a limit;
        // past one the whole bar is a fault's.
        let [within, warm, near, past] = [0.0, 109.0, 120.0, 121.0].map(drawn);
        assert!(within[2].0.x < warm[2].0.x && warm[2].0.x < near[2].0.x);
        assert_eq!(within[2].1, palette.accent);
        assert_eq!(warm[0].1, palette.edge);
        let (is, warns) = (warm[2].1, palette.warns);
        for (is, warns) in [(is.r, warns.r), (is.g, warns.g), (is.b, warns.b)] {
            assert!((is - warns).abs() < 1e-5, "{is} {warns}");
        }
        assert_eq!((near[0].1, near[2].1), (palette.edge, palette.fault));
        assert_eq!((past[0].1, past[2].1), (palette.fault, palette.fault));
        // What the program takes it through stays where it is.
        assert_eq!(within[1], past[1]);
    }
}
