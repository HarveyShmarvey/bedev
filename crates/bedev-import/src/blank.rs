//! The blank an imported model is cut from: the box that bounds the model
//! and how far past each side of it the blank stands.

use crate::propose::{length, Corner, Frame, Outline};
use crate::report::Up;
use bedev_math::P3;
use std::fmt;

/// How far past the blank a loop that reaches past it is drawn,
/// millimetres.
const PAST: f64 = 1.0;

/// How far below a plane a corner of the blank may lie and still be taken
/// to be in it, millimetres.
const ON: f64 = 1e-3;

/// The sides of a blank, by the words an allowance names them with.
const SIDES: [(&str, Up); 6] = [
    ("top", Up::ZPlus),
    ("bottom", Up::ZMinus),
    ("x-", Up::XMinus),
    ("x+", Up::XPlus),
    ("y-", Up::YMinus),
    ("y+", Up::YPlus),
];

/// How far the blank stands past each side of the box that bounds the
/// model, in the part's frame, millimetres. The default is a blank that
/// is that box.
///
/// The sidecar reads the model's faces alike whatever the blank is. A
/// `Setup` carries one only for what the sidecar proposes of its own, and
/// says it to the sidecar side by side (`words`), so the sidecar never
/// reads a bare length for itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Allowance {
    /// One for each of `SIDES`.
    past: [f64; 6],
}

/// Why words do not say an allowance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AllowanceError {
    /// The word is neither a length nor a side with one.
    Word(String),
    /// The side is given twice.
    Twice(&'static str),
}

impl fmt::Display for AllowanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AllowanceError::Word(word) => write!(
                f,
                "`{word}` is no allowance: give one length in mm for every side, or a side and its own, of top=, bottom=, x-=, x+=, y-= and y+=, as in `2` or `2,bottom=5,x+=10`"
            ),
            AllowanceError::Twice(side) => write!(f, "the allowance gives `{side}` twice"),
        }
    }
}

impl std::error::Error for AllowanceError {}

impl Allowance {
    /// Reads an allowance: a length for every side, then any side with a
    /// length of its own, with commas between them. Without the first, a
    /// side that is not named has none.
    pub fn parse(words: &str) -> Result<Allowance, AllowanceError> {
        let mut every = 0.0;
        let mut own = [None; 6];
        for (i, word) in words.split(',').map(str::trim).enumerate() {
            let refused = || AllowanceError::Word(word.to_string());
            let size = |text: &str| {
                let size = text.trim().parse::<f64>().ok();
                size.filter(|v| v.is_finite() && *v >= 0.0)
                    .ok_or_else(refused)
            };
            match word.rsplit_once('=') {
                None if i == 0 => every = size(word)?,
                None => return Err(refused()),
                Some((side, text)) => {
                    let at = SIDES.iter().position(|(name, _)| *name == side.trim());
                    let at = at.ok_or_else(refused)?;
                    if own[at].replace(size(text)?).is_some() {
                        return Err(AllowanceError::Twice(SIDES[at].0));
                    }
                }
            }
        }
        Ok(Allowance {
            past: own.map(|own| own.unwrap_or(every)),
        })
    }

    /// The words that say this allowance with every side named, as `parse`
    /// and the sidecar's `--allowance` both read them.
    pub fn words(&self) -> String {
        let said: Vec<String> = SIDES
            .iter()
            .zip(self.past)
            .map(|((name, _), past)| format!("{name}={past}"))
            .collect();
        said.join(",")
    }

    /// How far the blank stands past the side of the model's box that
    /// looks this way.
    pub fn past(&self, side: Up) -> f64 {
        SIDES
            .iter()
            .zip(self.past)
            .find(|((_, up), _)| *up == side)
            .map_or(0.0, |(_, past)| past)
    }

    /// The sides the blank stands past, and how far.
    pub fn sides(&self) -> impl Iterator<Item = (Up, f64)> + '_ {
        SIDES
            .iter()
            .zip(self.past)
            .filter(|(_, past)| *past > 0.0)
            .map(|((_, up), past)| (*up, past))
    }
}

/// A box along the part's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: P3,
    pub max: P3,
}

impl Bounds {
    /// This box with an allowance past each side of it.
    pub fn with(&self, allowance: &Allowance) -> Bounds {
        let past = |side| allowance.past(side);
        let Bounds { min, max } = *self;
        Bounds {
            min: P3::new(
                min.x - past(Up::XMinus),
                min.y - past(Up::YMinus),
                min.z - past(Up::ZMinus),
            ),
            max: P3::new(
                max.x + past(Up::XPlus),
                max.y + past(Up::YPlus),
                max.z + past(Up::ZPlus),
            ),
        }
    }

    /// A loop in a frame's plane that everything of this box on the side
    /// the frame's normal points to stands over, with room to spare.
    pub(crate) fn passed(&self, frame: &Frame) -> Outline {
        self.passed_by(frame, false)
    }

    /// The loop `passed` gives carried out as far again as the box is
    /// across over the plane, the wider way: a tool that fits over the box
    /// fits between the loop and anything in the box.
    pub(crate) fn passed_wide(&self, frame: &Frame) -> Outline {
        self.passed_by(frame, true)
    }

    fn passed_by(&self, frame: &Frame, wide: bool) -> Outline {
        let Bounds { min, max } = *self;
        let corner = |i: usize| {
            let pick = |bit: usize, low: f64, high: f64| if i & bit == 0 { low } else { high };
            P3::new(
                pick(1, min.x, max.x),
                pick(2, min.y, max.y),
                pick(4, min.z, max.z),
            )
        };
        let height = |p: P3| frame.normal.dot(p - frame.origin);
        // What stands over the plane is bounded by the box's corners over
        // it and the points where the box's edges cross it.
        let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
        let mut take = |p: P3| {
            for (k, at) in frame.drawn(p).into_iter().enumerate() {
                low[k] = low[k].min(at);
                high[k] = high[k].max(at);
            }
        };
        for i in 0..8 {
            let (a, up_a) = (corner(i), height(corner(i)));
            if up_a > -ON {
                take(a);
            }
            for bit in [1, 2, 4] {
                let (b, up_b) = (corner(i ^ bit), height(corner(i ^ bit)));
                if up_a > 0.0 && up_b < 0.0 {
                    take(a + (b - a) * (up_a / (up_a - up_b)));
                }
            }
        }
        let at = |u: f64, v: f64| Corner {
            at: [length(u), length(v)],
            bend: None,
        };
        let across = (high[0] - low[0]).max(high[1] - low[1]);
        let by = PAST + if wide { across } else { 0.0 };
        let ([u0, v0], [u1, v1]) = (low.map(|v| v - by), high.map(|v| v + by));
        Outline::Loop(vec![at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_allowance_is_one_length_and_the_sides_that_have_their_own() {
        let past = |words: &str| {
            let read = Allowance::parse(words).unwrap_or_else(|e| panic!("{words}: {e}"));
            SIDES.map(|(_, up)| read.past(up))
        };
        assert_eq!(past("0"), [0.0; 6]);
        assert_eq!(past("2.5"), [2.5; 6]);
        assert_eq!(past("1, bottom=3,x+=10"), [1.0, 3.0, 1.0, 10.0, 1.0, 1.0]);
        assert_eq!(past("top=4"), [4.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        for words in [
            "", "-1", "inf", "nan", "2,3", "left=2", "2,top", "top=-1", "2,",
        ] {
            let refused = Allowance::parse(words);
            assert!(
                matches!(refused, Err(AllowanceError::Word(_))),
                "{words}: {refused:?}"
            );
        }
        assert_eq!(
            Allowance::parse("1,x-=2,x-=3"),
            Err(AllowanceError::Twice("x-"))
        );
        for words in ["0", "2.5", "1, bottom=3,x+=10", "top=4", "0.1,y-=1e-3"] {
            let read = Allowance::parse(words).unwrap();
            assert_eq!(Allowance::parse(&read.words()), Ok(read), "{words}");
        }
        assert_eq!(
            Allowance::parse("1,bottom=3").unwrap().words(),
            "top=1,bottom=3,x-=1,x+=1,y-=1,y+=1"
        );
        let one_without = Allowance::parse("1,x+=0").unwrap();
        let sides: Vec<Up> = one_without.sides().map(|(side, _)| side).collect();
        assert_eq!(
            sides,
            [Up::ZPlus, Up::ZMinus, Up::XMinus, Up::YMinus, Up::YPlus]
        );
    }
}
