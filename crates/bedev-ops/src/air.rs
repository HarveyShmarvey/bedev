//! Passes that meet no material, left out of a path.
//!
//! A generator lays its path out in passes: the tool comes over a pass's
//! start at the height it travels at, comes down, cuts, and lifts to
//! that height again. A pass the stock has nothing for is all air. With
//! such passes left out the tool goes, at the height it travels at,
//! from where it lifted to where it next comes down.

use bedev_path::{Motion, Path, Step};
use bedev_stock::Stock;
use bedev_tool::{Silhouette, Tool};

/// `path` without its passes that meet no material in `stock`, to within
/// `tolerance`, in millimetres, as [`Stock::met_by`] says it.
///
/// `starts` is the step each pass begins at, in their order, the first
/// at the path's first step: a pass runs to where the next begins, its
/// first step takes the tool over its start at the height it travels
/// at, and its last leaves the tool lifted to that height.
///
/// No pose is put in that the path did not have, and the poses that are
/// kept are in the order they were. Where a pass is left out, the tool
/// goes straight from where it lifted to over the next pass's start; a
/// pass is kept all the same when that move would meet material in the
/// stock as it is before the path. A path with no pass that meets
/// material is given whole: there is nothing of it to keep in the place
/// of the rest. So is a path the stock cannot follow, which cutting it
/// refuses.
pub(crate) fn less_air(
    stock: &Stock,
    tool: &Tool,
    path: Path,
    starts: &[usize],
    tolerance: f64,
) -> Path {
    let kept = kept_of(stock, tool, &path, starts, tolerance);
    let mut steps = Vec::with_capacity(path.steps.len());
    for &(from, to) in &kept {
        steps.extend_from_slice(&path.steps[from..to]);
    }
    Path { steps, ..path }
}

/// The steps of a path that [`less_air`] keeps: each stretch from its
/// first step to past its last, in the path's order. The path it gives
/// is those stretches one after another.
pub(crate) fn kept_of(
    stock: &Stock,
    tool: &Tool,
    path: &Path,
    starts: &[usize],
    tolerance: f64,
) -> Vec<(usize, usize)> {
    let whole = vec![(0, path.steps.len())];
    let tool = Silhouette::of(tool);
    let Ok(met) = stock.met_by(&tool, path, tolerance) else {
        return whole;
    };
    // Each pass that has a step, from its first to past its last.
    let ends = starts.iter().skip(1).copied().chain([path.steps.len()]);
    let passes: Vec<(usize, usize)> = starts
        .iter()
        .copied()
        .zip(ends)
        .filter(|(from, to)| from < to)
        .collect();
    let mut keep: Vec<bool> = passes
        .iter()
        .map(|&(from, to)| met[from..to].iter().any(|&met| met))
        .collect();
    if keep.iter().all(|&keep| keep) || !keep.iter().any(|&keep| keep) {
        return whole;
    }
    // The move that joins two passes kept with others left out between
    // them is one the path did not have: where it meets material, the
    // passes between are kept.
    let mut last: Option<usize> = None;
    for k in 0..passes.len() {
        if !keep[k] {
            continue;
        }
        if let Some(before) = last.filter(|&before| before + 1 < k) {
            let from = Step {
                motion: Motion::Reposition,
                ..path.steps[passes[before].1 - 1]
            };
            let joined = Path {
                steps: vec![from, path.steps[passes[k].0]],
                ..path.clone()
            };
            let clear = stock
                .met_by(&tool, &joined, tolerance)
                .is_ok_and(|met| met.iter().all(|&met| !met));
            if !clear {
                keep[before + 1..k].fill(true);
            }
        }
        last = Some(k);
    }
    let kept = passes.iter().zip(&keep).filter(|(_, &keep)| keep);
    kept.map(|(&pass, _)| pass).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::endmill;
    use bedev_math::{P3, V3};
    use bedev_path::{Contact, Pose, SetupId, ToolId};
    use bedev_stock::Blank;

    const TOLERANCE: f64 = 0.01;

    /// A block 40 by 30 and 10 high, its top at nothing.
    fn block() -> Stock {
        let blank = Blank::Box {
            min: P3::new(0.0, 0.0, -10.0),
            max: P3::new(40.0, 30.0, 0.0),
        };
        Stock::new(blank, Some(0.5)).expect("stock")
    }

    fn step(x: f64, y: f64, z: f64, cut: bool) -> Step {
        Step {
            pose: Pose {
                tip: P3::new(x, y, z),
                axis: V3::Z,
            },
            motion: if cut {
                Motion::Cut {
                    contact: Contact::Face,
                    feed: 500.0,
                }
            } else {
                Motion::Reposition
            },
        }
    }

    /// A pass along the block at a place across it and a depth: over its
    /// start at 5 above the block, down, along, and up.
    fn pass(y: f64, depth: f64) -> Vec<Step> {
        vec![
            step(-6.0, y, 5.0, false),
            step(-6.0, y, -depth, true),
            step(46.0, y, -depth, true),
            step(46.0, y, 5.0, false),
        ]
    }

    fn path(passes: &[Vec<Step>]) -> (Path, Vec<usize>) {
        let mut starts = Vec::new();
        let mut steps = Vec::new();
        for pass in passes {
            starts.push(steps.len());
            steps.extend_from_slice(pass);
        }
        let path = Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps,
        };
        (path, starts)
    }

    #[test]
    fn a_pass_that_meets_no_material_is_left_out_and_the_stock_is_what_it_was() {
        let stock = block();
        let tool = endmill(6.0);
        // A slot, the same slot again, and one beside it.
        let (whole, starts) = path(&[pass(8.0, 3.0), pass(8.0, 3.0), pass(20.0, 3.0)]);
        let less = less_air(&stock, &tool, whole.clone(), &starts, TOLERANCE);
        let (kept, _) = path(&[pass(8.0, 3.0), pass(20.0, 3.0)]);
        assert_eq!(less, kept);
        // What is cut is the same either way, to the tolerance.
        let cutter = Silhouette::of(&tool);
        let with = stock.cut(&cutter, &whole).expect("cut");
        let without = stock.cut(&cutter, &less).expect("cut");
        let mut seen = 0;
        with.rebuilt_since(&stock, &mut |centre, _, held| {
            let other = without.value(centre);
            if held < 0.0 || other < 0.0 {
                seen += 1;
                assert!(f64::from((held - other).abs()) <= TOLERANCE, "{centre:?}");
            }
        });
        assert!(seen > 0);
        // Left out again, nothing more goes.
        let starts = [0, 4];
        assert_eq!(
            less_air(&stock, &tool, less.clone(), &starts, TOLERANCE),
            less
        );
    }

    #[test]
    fn a_path_whose_passes_all_meet_material_or_all_meet_none_is_given_whole() {
        let stock = block();
        let tool = endmill(6.0);
        let (whole, starts) = path(&[pass(8.0, 3.0), pass(20.0, 3.0)]);
        assert_eq!(
            less_air(&stock, &tool, whole.clone(), &starts, TOLERANCE),
            whole
        );
        let cut = stock.cut(&Silhouette::of(&tool), &whole).expect("cut");
        assert_eq!(
            less_air(&cut, &tool, whole.clone(), &starts, TOLERANCE),
            whole
        );
        // A path the stock cannot follow is given whole too.
        let mut bent = whole.clone();
        bent.steps[1].pose.axis = V3::new(0.0, 0.0, 2.0);
        assert_eq!(
            less_air(&stock, &tool, bent.clone(), &starts, TOLERANCE),
            bent
        );
    }

    #[test]
    fn a_pass_in_air_is_kept_where_the_way_past_it_would_meet_material() {
        let stock = block();
        let tool = endmill(6.0);
        // The tool travels 2 below the block's top, beside the block:
        // a pass along its near side, one in air that takes the tool
        // back along what that cut and round the block's end, and one
        // along its far side. Straight from where the first lifts to
        // where the last comes down is through the block.
        let low = |y: f64, x: f64, to: f64| {
            vec![
                step(x, y, -2.0, false),
                step(x, y, -5.0, true),
                step(to, y, -5.0, true),
                step(to, y, -2.0, false),
            ]
        };
        let round = vec![
            step(48.0, -2.0, -2.0, false),
            step(48.0, -2.0, -5.0, true),
            step(48.0, 32.0, -5.0, true),
            step(48.0, 32.0, -2.0, false),
        ];
        let (whole, starts) = path(&[low(-2.0, 46.0, -6.0), round, low(32.0, 46.0, -6.0)]);
        let met = stock
            .met_by(&Silhouette::of(&tool), &whole, TOLERANCE)
            .expect("met");
        assert!(met[4..8].iter().all(|&met| !met), "{met:?}");
        assert_eq!(
            less_air(&stock, &tool, whole.clone(), &starts, TOLERANCE),
            whole
        );
        // With the last pass begun where the tool can go straight to
        // it, the pass in air is left out.
        let (whole, starts) = path(&[
            low(-2.0, -6.0, 46.0),
            vec![
                step(48.0, -2.0, -2.0, false),
                step(48.0, -2.0, -5.0, true),
                step(52.0, -2.0, -5.0, true),
                step(52.0, -2.0, -2.0, false),
            ],
            low(-1.0, 46.0, -6.0),
        ]);
        let less = less_air(&stock, &tool, whole.clone(), &starts, TOLERANCE);
        assert_eq!(less.steps.len(), 8);
        assert_eq!(less.steps[..4], whole.steps[..4]);
        assert_eq!(less.steps[4..], whole.steps[8..]);
    }
}
