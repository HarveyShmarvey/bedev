//! What is left standing: material the stock holds that the finished part
//! does not keep.
//!
//! This is a report on a stock, not on a path. The stock's cells say
//! where the leftover is and how much of it there is; the stock's exact
//! distance says how thick it is at the places looked at closely.

use std::fmt;

use bedev_math::P3;
use bedev_stock::{Inside, Stock};

use crate::{inward, Target, VerifyError, PROBE_MOVES};

/// How many cells near the stock's surface are looked at closely, and the
/// fewest of those deeper in the stock than its band.
const CLOSE_LOOKS: usize = 64;

/// The most cells deeper than the band that are looked at closely.
const MOST_DEEP_LOOKS: usize = 4096;

/// How many sweep distances the looks at cells deeper than the band may
/// cost together, where that allows more than the fewest.
const DEEP_WORK: usize = 1 << 21;

/// How far apart, in cells, two places of leftover are listed.
const APART_CELLS: f64 = 16.0;

/// An estimate this much over the thickest place found is not looked at.
const ESTIMATE_SLACK: f64 = 1e-9;

/// A place where material stands on the finished part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing {
    /// A point of the finished part's surface, to the tolerance.
    pub at: P3,
    /// How far under the stock's surface that point lies: the least
    /// distance from it to air. Never more than is there.
    pub thickness: f64,
}

impl fmt::Display for Standing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.3} mm stands on the finished part at ({:.3}, {:.3}, {:.3})",
            self.thickness, self.at.x, self.at.y, self.at.z
        )
    }
}

/// What a stock holds that the finished part does not keep.
#[derive(Debug, Clone, PartialEq)]
pub struct Leftover {
    /// How many cells have material at their centre, with the centre
    /// farther outside the finished part than the tolerance.
    pub cells: usize,
    /// Those cells' volume, cubic millimetres.
    pub volume: f64,
    /// The thickest place found. `None` when nothing is left.
    pub deepest: Option<Standing>,
    /// The thickest places found that are apart from each other, the
    /// thickest first, no more than were asked for.
    pub places: Vec<Standing>,
    /// How many cells of leftover lie deeper in the stock than its band
    /// and were not looked at closely. When this is not zero, leftover
    /// may stand thicker somewhere than `deepest` says.
    pub unprobed: usize,
}

/// Says how much is left standing and the thickest place found, and
/// whether it may be thicker where it was not measured; or that nothing is
/// left standing.
impl fmt::Display for Leftover {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.cells == 0 {
            return write!(
                f,
                "nothing is left standing that the finished part does not keep"
            );
        }
        write!(
            f,
            "{:.1} cubic mm is left standing that the finished part does not keep",
            self.volume
        )?;
        if let Some(deepest) = self.deepest {
            write!(
                f,
                ", the thickest {:.3} mm at ({:.3}, {:.3}, {:.3})",
                deepest.thickness, deepest.at.x, deepest.at.y, deepest.at.z
            )?;
        }
        if self.unprobed > 0 {
            write!(f, ", and it may be thicker where it was not measured")?;
        }
        Ok(())
    }
}

/// What `stock` holds that the finished part, `target`, does not keep.
/// Nothing nearer the part than `tolerance`, in millimetres, is counted.
/// `places` is the most places to list.
///
/// Leftover is counted by cell: a cell counts when its centre is material
/// and outside the part by more than the tolerance, so leftover that
/// holds no cell centre is not seen, and the volume is true to about a
/// cell along the leftover's surface.
///
/// Thickness is measured from the part's surface: each cell looked at
/// closely is brought to the nearest point of the part, and the stock's
/// exact distance there is the thickness. Sixty-four cells near the
/// stock's surface are looked at, those whose stored distances promise
/// the thickest first. Of the cells deeper than the stock's band, as
/// many are looked at as two million sweep distances pay for, each look
/// costing one for every sweep cut from the stock: sixty-four at least
/// and 4096 at most, taken evenly from among them, and `unprobed` says
/// how many were not. Two places listed are at least sixteen cells apart.
pub fn leftover(
    target: &dyn Target,
    stock: &Stock,
    tolerance: f64,
    places: usize,
) -> Result<Leftover, VerifyError> {
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err(VerifyError::Tolerance);
    }
    let cell = stock.cell();
    let band = stock.band() as f32;
    let mut cells = 0usize;
    // A cell near the stock's surface, with how far its centre is outside
    // the part and inside the stock together: no less than the thickness
    // at the point of the part nearest to it.
    let mut shallow: Vec<(f64, P3)> = Vec::new();
    let mut deep: Vec<P3> = Vec::new();
    stock.material_inside(
        &|p| tolerance - target.distance(p),
        &mut |found| match found {
            Inside::Cell {
                centre,
                value,
                solid,
                ..
            } => {
                cells += 1;
                if value > -band {
                    shallow.push((tolerance - solid - f64::from(value), centre));
                } else {
                    deep.push(centre);
                }
            }
            Inside::Cube { cells: side, .. } => cells += side * side * side,
        },
    );

    let look = |centre: P3| -> Option<Standing> {
        let at = foot(target, centre, cell * 1e-3, tolerance)?;
        let thickness = -stock.distance_at(at);
        (thickness > tolerance).then_some(Standing { at, thickness })
    };
    let mut found: Vec<Standing> = Vec::new();
    shallow.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut thickest = 0.0_f64;
    for &(estimate, centre) in shallow.iter().take(CLOSE_LOOKS) {
        if estimate <= thickest + ESTIMATE_SLACK {
            break;
        }
        if let Some(standing) = look(centre) {
            thickest = thickest.max(standing.thickness);
            found.push(standing);
        }
    }
    let looks = (DEEP_WORK / stock.sweeps_cut().max(1)).clamp(CLOSE_LOOKS, MOST_DEEP_LOOKS);
    let stride = deep.len().div_ceil(looks).max(1);
    let mut looked = 0;
    for &centre in deep.iter().step_by(stride) {
        looked += 1;
        found.extend(look(centre));
    }

    found.sort_by(|a, b| b.thickness.total_cmp(&a.thickness));
    let mut listed: Vec<Standing> = Vec::new();
    for standing in &found {
        if listed.len() == places {
            break;
        }
        let apart = |other: &Standing| (other.at - standing.at).length() >= APART_CELLS * cell;
        if listed.iter().all(apart) {
            listed.push(*standing);
        }
    }
    Ok(Leftover {
        cells,
        volume: cells as f64 * cell * cell * cell,
        deepest: found.first().copied(),
        places: listed,
        unprobed: deep.len() - looked,
    })
}

/// The point of the part's surface that `from` is brought to by moving
/// it the distance the part says, the way the distance falls fastest.
/// `None` where that does not arrive within the tolerance.
fn foot(target: &dyn Target, from: P3, h: f64, tolerance: f64) -> Option<P3> {
    let mut q = from;
    for _ in 0..PROBE_MOVES {
        let t = target.distance(q);
        if t.abs() <= tolerance * 1e-3 {
            return Some(q);
        }
        q = q + inward(target, q, h)? * t;
    }
    (target.distance(q).abs() <= tolerance).then_some(q)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    #[test]
    fn what_is_left_standing_is_said_in_one_line() {
        let mut left = Leftover {
            cells: 0,
            volume: 0.0,
            deepest: None,
            places: Vec::new(),
            unprobed: 0,
        };
        assert_eq!(
            left.to_string(),
            "nothing is left standing that the finished part does not keep"
        );
        left.cells = 12;
        left.volume = 36.04;
        assert_eq!(
            left.to_string(),
            "36.0 cubic mm is left standing that the finished part does not keep"
        );
        left.deepest = Some(Standing {
            at: P3::new(1.0, -2.0, 3.5),
            thickness: 0.25,
        });
        left.unprobed = 4;
        assert_eq!(
            left.to_string(),
            "36.0 cubic mm is left standing that the finished part does not keep, the thickest 0.250 mm at (1.000, -2.000, 3.500), and it may be thicker where it was not measured"
        );
    }

    /// A square pocket 16 across whose floor is 4 below the frame's
    /// origin, open above, as a signed distance: negative inside it.
    fn pocket(bench: &Bench, p: P3) -> f64 {
        let (a, b, h) = bench.local(p);
        (a.abs() - 8.0).max(b.abs() - 8.0).max(-4.0 - h)
    }

    #[test]
    fn a_round_tool_leaves_the_four_corners_of_a_square_pocket() {
        let bench = Bench::new(20.0);
        let blank = bench.stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-pocket(&bench, p));
        // A tool of radius 3 around the pocket's walls, and then along
        // every line of the pocket it fits.
        let mut spots = vec![
            (-5.0, -5.0, -4.0),
            (5.0, -5.0, -4.0),
            (5.0, 5.0, -4.0),
            (-5.0, 5.0, -4.0),
        ];
        for (n, b) in [-5.0, -2.0, 1.0, 4.0, 5.0].into_iter().enumerate() {
            let (from, to) = if n % 2 == 0 { (-5.0, 5.0) } else { (5.0, -5.0) };
            spots.push((from, b, -4.0));
            spots.push((to, b, -4.0));
        }
        let cut = bench
            .stock
            .cut(&bench.rod(6.0), &bench.cuts(&spots))
            .expect("cut");
        let left = leftover(&part, &cut, 0.01, 8).expect("leftover");

        // Each corner keeps what a square has over a quarter circle, the
        // pocket's depth through.
        let each = (9.0 - 9.0 * std::f64::consts::FRAC_PI_4) * 6.0;
        assert!(
            (left.volume - 4.0 * each).abs() < 0.1 * 4.0 * each,
            "{}",
            left.volume
        );
        let cell = cut.cell();
        assert_eq!(left.cells as f64 * cell * cell * cell, left.volume);
        assert_eq!(left.places.len(), 4, "{:?}", left.places);
        let thickest = 3.0 * (2f64.sqrt() - 1.0);
        for place in &left.places {
            // On the pocket's corner edge, and as thick as the corner of a
            // square stands off the circle inside it.
            let (a, b, h) = bench.local(place.at);
            assert!((a.abs() - 8.0).abs() < 0.3 && (b.abs() - 8.0).abs() < 0.3);
            assert!(h > -4.0 - 1e-6 && h < 2.0 + 1e-6);
            assert!(
                place.thickness <= thickest + 1e-6 && place.thickness > thickest - 0.25,
                "{}",
                place.thickness
            );
        }
        let mut corners: Vec<(bool, bool)> = left
            .places
            .iter()
            .map(|p| (bench.local(p.at).0 > 0.0, bench.local(p.at).1 > 0.0))
            .collect();
        corners.sort();
        corners.dedup();
        assert_eq!(corners.len(), 4);
        assert_eq!(left.deepest, left.places.first().copied());
    }

    #[test]
    fn a_block_faced_all_over_leaves_nothing() {
        let bench = Bench::new(10.0);
        let blank = bench.stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(bench.local(p).2);
        let mut spots = Vec::new();
        for n in 0..7 {
            let b = -12.0 + 4.0 * f64::from(n);
            let (from, to) = if n % 2 == 0 {
                (-14.0, 14.0)
            } else {
                (14.0, -14.0)
            };
            spots.push((from, b, 0.0));
            spots.push((to, b, 0.0));
        }
        let cut = bench
            .stock
            .cut(&bench.rod(6.0), &bench.cuts(&spots))
            .expect("cut");
        let left = leftover(&part, &cut, 0.01, 8).expect("leftover");
        assert_eq!((left.cells, left.volume), (0, 0.0));
        assert_eq!((left.deepest, left.places.len()), (None, 0));

        // Faced a millimetre short, a millimetre stands all over.
        let short = |p: P3| blank.distance(p).max(bench.local(p).2 + 1.0);
        let left = leftover(&short, &cut, 0.01, 8).expect("leftover");
        let deepest = left.deepest.expect("leftover");
        assert!((deepest.thickness - 1.0).abs() < 1e-6, "{deepest:?}");
        assert!((bench.local(deepest.at).2 + 1.0).abs() < 1e-4);
    }

    #[test]
    fn an_uncut_blank_holds_everything_that_is_to_go() {
        let bench = Bench::new(20.0);
        let blank = bench.stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-pocket(&bench, p));
        let left = leftover(&part, &bench.stock, 0.01, 3).expect("leftover");
        // The pocket is 16 square and the blank stands 6 over its floor.
        let whole = 16.0 * 16.0 * 6.0;
        // One cell of doubt all over the pocket's walls and floor.
        let skin = (16.0 * 16.0 + 4.0 * 16.0 * 6.0) * bench.stock.cell();
        assert!((left.volume - whole).abs() < skin, "{}", left.volume);
        let deepest = left.deepest.expect("leftover");
        assert!(deepest.thickness > 0.01 && deepest.thickness <= 6.0 + 1e-6);
        assert!(left.places.len() <= 3 && !left.places.is_empty());
        assert_eq!(
            leftover(&part, &bench.stock, 0.0, 3).err(),
            Some(VerifyError::Tolerance)
        );
    }
}
