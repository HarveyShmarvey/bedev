//! How much of a path's cutting meets no material.
//!
//! A cut is planned to remove material, and the stock the runs before
//! left may hold none where it goes. The path is taken in the pieces
//! engagement takes it in, and the stock says of each whether it meets
//! material, after the pieces before it.

use std::fmt;

use bedev_path::{Motion, Path};
use bedev_stock::{Stock, StockError};
use bedev_tool::Silhouette;

use crate::engagement::pieces_for;
use crate::VerifyError;

/// How far the tip goes in some cuts, and how long they take at the
/// feeds the path gives them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Travel {
    /// In millimetres.
    pub length: f64,
    /// In minutes.
    pub minutes: f64,
}

/// Cuts that follow one another with no other move between them, none
/// meeting material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirStretch {
    /// The step of the path its first cut arrives at, from zero.
    pub first: usize,
    /// The step its last cut arrives at.
    pub last: usize,
    pub travel: Travel,
}

/// How much of a path's cutting meets no material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Air {
    /// Every cut of the path.
    pub cuts: Travel,
    /// The cuts, and pieces of cuts, that meet no material.
    pub air: Travel,
    /// The longest stretch of them, by how far the tip goes, and the
    /// first such where two are as long. `None` when every piece of
    /// every cut meets material.
    pub longest: Option<AirStretch>,
}

/// How much of a path's cutting meets no material, and where all of it
/// is.
#[derive(Debug, Clone, PartialEq)]
pub struct AirStretches {
    pub air: Air,
    /// Every stretch of the path's cuts that meets no material, in the
    /// path's order. No two overlap, and their lengths and times
    /// together are what `air` holds of them. A step only some of whose
    /// pieces meet none is the last step of one stretch and may be the
    /// first of the next.
    pub stretches: Vec<AirStretch>,
}

/// Minutes as they are said: minutes, seconds and tenths of a second.
fn clock(minutes: f64) -> String {
    let tenths = (minutes.max(0.0) * 600.0).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// Says how much of the path's cutting meets no material, by how far the
/// tip goes and by the time it takes at the path's feeds, and where the
/// longest stretch of it is, its steps counted from zero.
impl fmt::Display for Air {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(longest) = self.longest else {
            return write!(
                f,
                "every cut meets material: {:.3} mm, {} at their feeds",
                bedev_math::Said(self.cuts.length),
                clock(self.cuts.minutes)
            );
        };
        write!(
            f,
            "{:.3} of {:.3} mm of its cuts meet no material, {} of {} at their feeds; the longest stretch is {:.3} mm, from step {} to step {}",
            bedev_math::Said(self.air.length),
            bedev_math::Said(self.cuts.length),
            clock(self.air.minutes),
            clock(self.cuts.minutes),
            bedev_math::Said(longest.travel.length),
            longest.first,
            longest.last
        )
    }
}

/// How much of the cutting of `path` meets no material in `before`, the
/// stock as it is when the path begins, less what the path's own earlier
/// steps removed.
///
/// Each step is taken in the pieces [`crate::engagement`] takes it in,
/// of at most eight cells of travel, and a piece meets material when
/// cutting it raises what some cell of material holds by more than
/// `tolerance`, as [`Stock::met_by`] says. A piece is judged whole, so a
/// cut that leaves material part way along a piece is in material to the
/// piece's end, and what is said to meet none is never more than does.
/// Material that stands thinner than a cell, with no cell's centre in
/// it, is not in the stock's field and is not met.
///
/// A cut that goes again where an earlier step of the same path went
/// meets nothing, a spring pass among them. Repositions are not counted,
/// but what they remove is gone for the cuts after them, as the stock
/// has it. Time is each piece's length over its feed: a cut that only
/// turns the tool takes none.
pub fn air(
    before: &Stock,
    tool: &Silhouette,
    path: &Path,
    tolerance: f64,
) -> Result<Air, VerifyError> {
    air_stretches(before, tool, path, tolerance).map(|found| found.air)
}

/// What [`air`] says of a path, and with it every stretch of its cuts
/// that meets no material.
pub fn air_stretches(
    before: &Stock,
    tool: &Silhouette,
    path: &Path,
    tolerance: f64,
) -> Result<AirStretches, VerifyError> {
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err(VerifyError::Tolerance);
    }
    // The path as it is must be one the stock can cut.
    before
        .cutting_sweeps(tool, path)
        .map_err(VerifyError::Stock)?;
    let (pieces, owners) = pieces_for(before, tool, path);
    let met = before
        .met_by(tool, &pieces, tolerance)
        .map_err(|e| match e {
            StockError::Pose { step } => StockError::Pose { step: owners[step] },
            StockError::TurnTooCoarse { step } => StockError::TurnTooCoarse { step: owners[step] },
            other => other,
        })
        .map_err(VerifyError::Stock)?;

    let mut found = Air {
        cuts: Travel::default(),
        air: Travel::default(),
        longest: None,
    };
    let mut stretches = Vec::new();
    let mut open: Option<AirStretch> = None;
    let mut close = |stretch: Option<AirStretch>| {
        let Some(stretch) = stretch else { return };
        stretches.push(stretch);
        if found
            .longest
            .is_none_or(|longest| stretch.travel.length > longest.travel.length)
        {
            found.longest = Some(stretch);
        }
    };
    let mut cuts = Travel::default();
    let mut in_air = Travel::default();
    for (k, piece) in pieces.steps.iter().enumerate() {
        let feed = match piece.motion {
            Motion::Cut { feed, .. } if k > 0 => feed,
            _ => {
                close(open.take());
                continue;
            }
        };
        let length = (piece.pose.tip - pieces.steps[k - 1].pose.tip).length();
        let minutes = if feed > 0.0 { length / feed } else { 0.0 };
        cuts.length += length;
        cuts.minutes += minutes;
        if met[k] {
            close(open.take());
            continue;
        }
        in_air.length += length;
        in_air.minutes += minutes;
        let stretch = open.get_or_insert(AirStretch {
            first: owners[k],
            last: owners[k],
            travel: Travel::default(),
        });
        stretch.last = owners[k];
        stretch.travel.length += length;
        stretch.travel.minutes += minutes;
    }
    close(open.take());
    found.cuts = cuts;
    found.air = in_air;
    Ok(AirStretches {
        air: found,
        stretches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    const TOLERANCE: f64 = 0.01;

    #[test]
    fn what_cuts_air_is_said_in_one_line() {
        let travel = |length, minutes| Travel { length, minutes };
        let mut found = Air {
            cuts: travel(120.0, 0.5),
            air: travel(30.25, 0.125),
            longest: Some(AirStretch {
                first: 4,
                last: 6,
                travel: travel(20.0, 0.1),
            }),
        };
        assert_eq!(
            found.to_string(),
            "30.250 of 120.000 mm of its cuts meet no material, 0:07.5 of 0:30.0 at their feeds; the longest stretch is 20.000 mm, from step 4 to step 6"
        );
        found.longest = None;
        found.air = Travel::default();
        assert_eq!(
            found.to_string(),
            "every cut meets material: 120.000 mm, 0:30.0 at their feeds"
        );
    }

    #[test]
    fn a_slot_cut_twice_cuts_air_the_second_time_and_out_past_the_blank() {
        let bench = Bench::new(20.0);
        let tool = bench.rod(6.0);
        // Five below the blank's top from air to air, back the same way,
        // and across where nothing has been.
        let path = bench.cuts(&[
            (-30.0, 0.0, -3.0),
            (30.0, 0.0, -3.0),
            (-30.0, 0.0, -3.0),
            (-30.0, 9.0, -3.0),
            (30.0, 9.0, -3.0),
        ]);
        let found = air(&bench.stock, &tool, &path, TOLERANCE).expect("air");
        let whole = 60.0 + 60.0 + 9.0 + 60.0;
        assert!((found.cuts.length - whole).abs() < 1e-9, "{found:?}");
        assert!((found.cuts.minutes - whole / 500.0).abs() < 1e-9);
        // The blank is 40 across at the slot: seven at either end of the
        // first cut are in air, less the pieces judged whole, then all of
        // the way back and across to the next, and as much at the ends
        // of the last, a little more as the blank is narrower there.
        let longest = found.longest.expect("some air");
        assert_eq!((longest.first, longest.last), (1, 4));
        // Every stretch is given, in the path's order: the start of the
        // first cut, the longest, and the end of the last.
        let all = air_stretches(&bench.stock, &tool, &path, TOLERANCE).expect("air");
        assert_eq!(all.air, found);
        let stretches = all.stretches;
        let steps: Vec<(usize, usize)> = stretches.iter().map(|s| (s.first, s.last)).collect();
        assert_eq!(steps, [(1, 1), (1, 4), (4, 4)]);
        assert!(stretches.contains(&longest));
        let sum = |of: fn(&Travel) -> f64| stretches.iter().map(|s| of(&s.travel)).sum::<f64>();
        assert!((sum(|t| t.length) - found.air.length).abs() < 1e-9);
        assert!((sum(|t| t.minutes) - found.air.minutes).abs() < 1e-9);
        for stretch in &stretches {
            assert!(stretch.travel.length <= longest.travel.length);
        }
        let piece = 8.0 * bench.stock.cell();
        let most = 7.0 + 60.0 + 9.0 + 7.0 + (20.0 - (400.0f64 - 81.0).sqrt()) + 3.0;
        let length = longest.travel.length;
        assert!(
            length <= most && length >= most - 2.0 * piece - 1.0,
            "{found:?}"
        );
        assert!(found.air.length >= length && found.air.length <= length + 2.0 * most);
        assert!((found.air.minutes - found.air.length / 500.0).abs() < 1e-9);

        // Through the stock the path left, every cut is in air, in one
        // stretch.
        let cut = bench.stock.cut(&tool, &path).expect("cut");
        let again = air(&cut, &tool, &path, TOLERANCE).expect("air");
        assert_eq!(again.air, again.cuts);
        let longest = again.longest.expect("all air");
        assert_eq!((longest.first, longest.last), (1, 4));
        assert_eq!(longest.travel, again.cuts);
    }

    #[test]
    fn a_reposition_ends_a_stretch_and_is_not_counted() {
        let bench = Bench::new(20.0);
        let tool = bench.rod(6.0);
        let mut path = bench.cuts(&[
            (-30.0, 0.0, 6.0),
            (0.0, 0.0, 6.0),
            (0.0, 9.0, 6.0),
            (30.0, 9.0, 6.0),
        ]);
        path.steps[2].motion = Motion::Reposition;
        let found = air(&bench.stock, &tool, &path, TOLERANCE).expect("air");
        assert!((found.cuts.length - 60.0).abs() < 1e-9, "{found:?}");
        assert_eq!(found.air, found.cuts);
        let longest = found.longest.expect("all air");
        assert_eq!((longest.first, longest.last), (1, 1));
        assert!((longest.travel.length - 30.0).abs() < 1e-9);
    }

    #[test]
    fn a_cut_wholly_in_material_cuts_no_air_and_a_tolerance_must_be_positive() {
        let bench = Bench::new(20.0);
        let tool = bench.rod(6.0);
        let path = bench.cuts(&[(-8.0, 0.0, -3.0), (8.0, 0.0, -3.0)]);
        let found = air(&bench.stock, &tool, &path, TOLERANCE).expect("air");
        assert_eq!(found.air, Travel::default());
        assert_eq!(found.longest, None);
        let all = air_stretches(&bench.stock, &tool, &path, TOLERANCE).expect("air");
        assert_eq!(all.stretches, []);
        assert_eq!(
            air(&bench.stock, &tool, &path, 0.0),
            Err(VerifyError::Tolerance)
        );
    }
}
