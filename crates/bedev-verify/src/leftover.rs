//! What is left standing: material the stock holds that the finished part
//! does not keep.
//!
//! This is a report on a stock, not on a path. The stock's cells say
//! where the leftover is and how much of it there is; the stock's exact
//! distance says how thick it is at the places looked at closely.

use std::collections::BTreeMap;
use std::fmt;

use bedev_math::{Said, P3};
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
const APART: usize = 16;
const APART_CELLS: f64 = APART as f64;

/// How many times as far the other side of a cell's centre as the point
/// of the part found nearest it the part is looked for again, where
/// nothing stands on that point.
const BACK: [f64; 2] = [2.0, 4.0];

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
            Said(self.thickness),
            Said(self.at.x),
            Said(self.at.y),
            Said(self.at.z)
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
            Said(self.volume)
        )?;
        if let Some(deepest) = self.deepest {
            write!(
                f,
                ", the thickest {:.3} mm at ({:.3}, {:.3}, {:.3})",
                Said(deepest.thickness),
                Said(deepest.at.x),
                Said(deepest.at.y),
                Said(deepest.at.z)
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
/// cell along the leftover's surface. A cell whose centre is no deeper
/// in the stock than the tolerance is looked at closely, and counts only
/// where that finds a place: so what stands thinner than the tolerance
/// all through, a film a pass left beside the blank's own side, is not
/// counted, and nothing is counted that a place could not be found for
/// but cells deeper in the stock than that.
///
/// Thickness is measured from the part's surface: each cell looked at
/// closely is brought to the nearest point of the part, and the stock's
/// exact distance there is the thickness. A target's distance may fall
/// to nothing where no part is, and where nothing stands on the point
/// found the part is looked for again from the other side of the cell. Sixty-four of the other cells
/// near the stock's surface are looked at: the cell whose stored
/// distances promise the thickest of each cube of sixteen cells a side,
/// then those cubes' second cells, and so on, passing over a cell that
/// promises no more than the thickest found. Where the sixty-four find
/// no place the rest are looked at until one does. Of the cells deeper
/// than the stock's band, as many are looked at as two million sweep
/// distances pay for, each look costing one for every sweep cut from
/// the stock: sixty-four at least and 4096 at most, taken evenly from
/// among them, and as many again where nothing has been found until
/// something is; `unprobed` says how many were not looked at. Two places
/// listed are at least sixteen cells apart.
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
    let look = |centre: P3| stands_under(target, stock, centre, tolerance);
    let mut cells = 0usize;
    let mut found: Vec<Standing> = Vec::new();
    // A cell near the stock's surface, with how far its centre is outside
    // the part and inside the stock together, no less than the thickness
    // at the point of the part nearest to it, and the cube of cells it is
    // in, of those as wide as two places listed are apart.
    let mut shallow: Vec<(f64, P3, [usize; 3])> = Vec::new();
    let mut deep: Vec<P3> = Vec::new();
    stock.material_inside(
        &|p| tolerance - target.distance(p),
        &mut |inside| match inside {
            Inside::Cell {
                at,
                centre,
                value,
                solid,
            } => {
                if f64::from(value) >= -tolerance {
                    // Its centre is no deeper in the stock than the
                    // tolerance: it counts where what stands on the part
                    // under it is thicker than that.
                    if let Some(standing) = look(centre) {
                        cells += 1;
                        found.push(standing);
                    }
                    return;
                }
                cells += 1;
                if value > -band {
                    let estimate = tolerance - solid - f64::from(value);
                    shallow.push((estimate, centre, at.map(|a| a / APART)));
                } else {
                    deep.push(centre);
                }
            }
            Inside::Cube { cells: side, .. } => cells += side * side * side,
        },
    );

    // Each cube's most promising cell comes before any cube's second,
    // so that no one piece of leftover takes every look.
    shallow.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut seen: BTreeMap<[usize; 3], usize> = BTreeMap::new();
    let mut order: Vec<(usize, usize)> = (0..shallow.len())
        .map(|n| {
            let nth = seen.entry(shallow[n].2).or_default();
            *nth += 1;
            (*nth - 1, n)
        })
        .collect();
    order.sort();
    let mut thickest = found.iter().fold(0.0_f64, |t, s| t.max(s.thickness));
    let mut looks = 0;
    for (nth, n) in order {
        let (estimate, centre, _) = shallow[n];
        // Once the looks are spent, only a place is still looked for,
        // where none has been found.
        if looks >= CLOSE_LOOKS && !found.is_empty() {
            break;
        }
        if nth > 0 && estimate <= thickest + ESTIMATE_SLACK {
            continue;
        }
        looks += 1;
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
    if found.is_empty() {
        // Nothing was found where it was looked: the cells passed over
        // are looked at, as many again at most, until one gives a place.
        let passed = (0..deep.len()).filter(|n| n % stride != 0);
        for n in passed.take(MOST_DEEP_LOOKS) {
            looked += 1;
            found.extend(look(deep[n]));
            if !found.is_empty() {
                break;
            }
        }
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

/// What stands on the part at the point of it nearest `centre`, a point
/// of leftover: where, and how far under the stock's surface that is.
/// Where no more than the tolerance stands at the nearest point, the
/// part is looked for from twice and then four times as far the other
/// side of `centre`. None where that finds no more either.
fn stands_under(
    target: &dyn Target,
    stock: &Stock,
    centre: P3,
    tolerance: f64,
) -> Option<Standing> {
    let h = stock.cell() * 1e-3;
    let mut from = centre;
    let mut backs = BACK.into_iter();
    loop {
        let at = foot(target, from, h, tolerance)?;
        let thickness = -stock.distance_at(at);
        if thickness > tolerance {
            return Some(Standing { at, thickness });
        }
        // The part's distance may fall to nothing where no part is: at
        // the end of the space on the tool's side of a surface, where
        // the stock ends too. The part is then the other way.
        from = centre + (centre - at) * backs.next()?;
    }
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
    fn a_place_a_hair_under_nothing_is_never_said_as_negative_nothing() {
        let place = Standing {
            at: P3::new(-0.0001, -4.0, -0.0),
            thickness: 0.25,
        };
        assert_eq!(
            place.to_string(),
            "0.250 mm stands on the finished part at (0.000, -4.000, 0.000)"
        );
        let left = Leftover {
            cells: 1,
            volume: 2.0,
            deepest: Some(place),
            places: vec![place],
            unprobed: 0,
        };
        assert_eq!(
            left.to_string(),
            "2.0 cubic mm is left standing that the finished part does not keep, the thickest 0.250 mm at (0.000, -4.000, 0.000)"
        );
    }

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

    /// A trench 12 wide whose floor is 4 below the frame's origin, open
    /// above and at both ends, cut by one slot along each of its walls
    /// with a tool 6 across, so that a fence `thick` wide stands between
    /// the two slots: what is left standing of it.
    fn fence(thick: f64) -> (Bench, Leftover) {
        let bench = Bench::new(20.0);
        let blank = bench.stock.blank().clone();
        let part = {
            let bench = Bench::new(20.0);
            move |p: P3| {
                let (_, b, h) = bench.local(p);
                blank.distance(p).max(-(b.abs() - 6.0).max(-4.0 - h))
            }
        };
        let beside = 3.0 + 0.5 * thick;
        let spots = [
            (-26.0, -beside, -4.0),
            (26.0, -beside, -4.0),
            (26.0, beside, -4.0),
            (-26.0, beside, -4.0),
        ];
        let slots = bench.cuts(&spots[..2]);
        let cut = bench.stock.cut(&bench.rod(6.0), &slots).expect("cut");
        let slots = bench.cuts(&spots[2..]);
        let cut = cut.cut(&bench.rod(6.0), &slots).expect("cut");
        let left = leftover(&part, &cut, 0.01, 8).expect("leftover");
        (bench, left)
    }

    #[test]
    fn what_stands_thinner_than_the_tolerance_is_not_counted() {
        // A fence 0.016 wide is nowhere deeper than 0.008.
        let (_, left) = fence(0.016);
        assert_eq!((left.cells, left.volume), (0, 0.0), "{left:?}");
        assert_eq!((left.deepest, left.places.len()), (None, 0));
    }

    #[test]
    fn whatever_is_counted_is_said_with_where_it_stands() {
        // A fence 0.2 wide, 6 high: far thinner than a cell, and counted
        // by the cells whose centres it holds.
        let (bench, left) = fence(0.2);
        assert!(left.cells > 0, "{left:?}");
        // On the floor under the fence, and no deeper than its middle.
        let deepest = left.deepest.expect("a place");
        assert!(deepest.thickness > 0.01 && deepest.thickness <= 0.1 + 1e-6);
        let (_, b, h) = bench.local(deepest.at);
        assert!(b.abs() < 0.1 + 1e-6 && (h + 4.0).abs() < 1e-4, "{deepest}");
        assert_eq!(left.places.first(), Some(&deepest));
    }

    #[test]
    fn what_stands_is_found_from_a_point_nearer_where_the_part_only_seems_to_be() {
        // A layer 0.4 thick to come off the top of the blank, given as
        // the space between two heights: its distance falls to nothing
        // at the blank's top too, where no part is.
        let bench = Bench::new(20.0);
        let blank = bench.stock.blank().clone();
        let part = {
            let bench = Bench::new(20.0);
            move |p: P3| {
                let h = bench.local(p).2;
                blank.distance(p).max((h - 1.6).min(2.0 - h))
            }
        };
        // From nearer the top than the part, and from nearer the part.
        for h in [1.9, 1.7] {
            let found = stands_under(&part, &bench.stock, bench.at(1.0, -2.0, h), 0.01);
            let found = found.expect("the layer stands on the part");
            assert!((bench.local(found.at).2 - 1.6).abs() < 1e-4, "{found}");
            assert!((found.thickness - 0.4).abs() < 1e-4, "{found}");
        }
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
