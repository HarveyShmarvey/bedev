//! A joint's travel as a small bar: from its least value to its greatest,
//! how far along that a program takes it, and where it stands at the
//! playhead.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Tree, Widget};
use iced::{mouse, Color, Element, Length, Rectangle, Size};

use crate::palette::Palette;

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

/// How a joint's value stands to its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    Within,
    /// Within the last [`NEAR`] of its travel, or at a limit.
    Near,
    Past,
}

/// How large a share of a joint's travel is near a limit, at each end.
pub const NEAR: f64 = 0.05;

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

    pub fn stands(&self, value: f64) -> Stands {
        let share = self.share(value);
        if value < self.min - self.slack || value > self.max + self.slack {
            Stands::Past
        } else if share <= NEAR || share >= 1.0 - NEAR {
            Stands::Near
        } else {
            Stands::Within
        }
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
        let stands = travel.stands(at);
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
        let ground = match stands {
            Stands::Past => palette.fault,
            Stands::Near | Stands::Within => palette.edge,
        };
        let marked = match stands {
            Stands::Within => accent,
            Stands::Near | Stands::Past => palette.fault,
        };
        let faint = Color {
            a: accent.a * SPAN,
            ..accent
        };
        [(rail, ground), (span, faint), (mark, marked)]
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
    fn a_value_at_a_limit_is_near_it_and_only_one_beyond_it_is_past() {
        assert_eq!(TILT.stands(0.0), Stands::Within);
        assert_eq!(TILT.stands(-88.0), Stands::Within);
        for near in [-100.0, -90.0, 110.0, 120.0] {
            assert_eq!(TILT.stands(near), Stands::Near, "{near}");
        }
        // A limit the places of a program's words cut short of.
        let fine = Travel {
            max: 119.9996,
            ..TILT
        };
        assert_eq!(fine.stands(120.0), Stands::Near);
        for past in [-100.001, 120.001, 400.0] {
            assert_eq!(TILT.stands(past), Stands::Past, "{past}");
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
            assert_eq!(round.stands(turn), Stands::Within, "{turn}");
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
        // Its mark moves with it, and says when it is near a limit; past
        // one the whole bar does.
        let [within, near, past] = [0.0, 120.0, 121.0].map(drawn);
        assert!(within[2].0.x < near[2].0.x);
        assert_eq!(within[2].1, palette.accent);
        assert_eq!((near[0].1, near[2].1), (palette.edge, palette.fault));
        assert_eq!((past[0].1, past[2].1), (palette.fault, palette.fault));
        // What the program takes it through stays where it is.
        assert_eq!(within[1], past[1]);
    }
}
