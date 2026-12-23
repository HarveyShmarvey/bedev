//! Passes that meet no material, left out of a path.
//!
//! A generator lays its path out in passes: the tool comes over a pass's
//! start at the height it travels at, comes down, cuts, and lifts to
//! that height again. A pass the stock has nothing for is all air. With
//! such passes left out the tool goes, at the height it travels at,
//! from where it lifted to where it next comes down.
//!
//! Inside a pass that is kept, a stretch of steps that meet no material
//! may be left out as well: the tool lifts along its own axis, goes at
//! the same height and comes down its axis onto a later pose of the
//! pass.

use bedev_math::rest_to_rest;
use bedev_path::{Contact, Motion, Path, Pose, Step};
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
    kept_passes(stock, &tool, path, starts, tolerance, &met).unwrap_or(whole)
}

/// The passes of a path that are kept where those that meet no material
/// are left out, each from its first step to past its last, given what
/// [`Stock::met_by`] says of each step. `None` where no pass meets
/// material: there is nothing of the path to keep in the place of the
/// rest.
fn kept_passes(
    stock: &Stock,
    tool: &Silhouette,
    path: &Path,
    starts: &[usize],
    tolerance: f64,
    met: &[bool],
) -> Option<Vec<(usize, usize)>> {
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
    if !keep.iter().any(|&keep| keep) {
        return None;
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
                .met_by(tool, &joined, tolerance)
                .is_ok_and(|met| met.iter().all(|&met| !met));
            if !clear {
                keep[before + 1..k].fill(true);
            }
        }
        last = Some(k);
    }
    let kept = passes.iter().zip(&keep).filter(|(_, &keep)| keep);
    Some(kept.map(|(&pass, _)| pass).collect())
}

/// How fast a machine goes where it does not cut, for a path to be
/// planned with: a rate and an acceleration that no straight move of the
/// machine without cutting is slower than, whichever way it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rapid {
    /// The rate, in millimetres a minute.
    pub rate: f64,
    /// How fast the rate is gained and lost, in millimetres a second
    /// squared. `None` where a move is counted at the rate from end to
    /// end.
    pub acceleration: Option<f64>,
}

impl Rapid {
    /// The minutes a straight move of `far` millimetres takes, from rest
    /// to rest where the acceleration is known.
    pub fn minutes(&self, far: f64) -> f64 {
        match self.acceleration {
            // A second squared is a 3600th of a minute squared.
            Some(gain) => rest_to_rest(far, self.rate, gain * 3600.0),
            None => far / self.rate,
        }
    }
}

/// `path` without its passes that meet no material in `stock`, as
/// [`less_air`] leaves them out, and without the stretches inside a pass
/// that meet none.
///
/// A stretch is steps of one pass, one after another, none of which
/// meets material. Where the pass cuts before it, the first of its steps
/// are kept until they are as long as the tool's radius, and as many of
/// its last where the pass cuts after it: the tool leaves what it cut,
/// and comes to what it will cut, along the pass. From the last pose
/// kept the tool lifts along its own axis to the height the pass
/// travels at, goes at that height to over the first pose kept after
/// the stretch, and comes down its axis onto it at `plunge`, in
/// millimetres a minute. A stretch that begins the pass is left from
/// over the pass's start, with no lift, and one that ends it ends at
/// the pose the pass lifts to, with no way down.
///
/// Every pose the pass had that is kept is in its place and in its
/// order. A pose that is put in is a pose of the pass moved up its axis
/// to the height the pass travels at.
///
/// A stretch is left out only where that takes less time than cutting
/// it: its steps at their feeds, against the lift, the way over and the
/// way down. A move without cutting is counted with `rapid`, each from
/// rest to rest: the lift is one and the way over another. Where no
/// rate is known for one, `rapid` is `None`, and it is counted at the
/// fastest feed of the path, which a machine is no slower than: a
/// straight stretch is then never left out. And a stretch is left out
/// only where the moves put in meet no material themselves, in the
/// stock as the steps before them leave it.
///
/// A pass whose poses do not all have one axis, or that does not begin
/// and end at one height along it, is kept whole. So are the steps of
/// `whole`, each stretch of it from its first step to past its last,
/// whatever they meet: no stretch that is left out has one of them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn trimmed(
    stock: &Stock,
    tool: &Tool,
    path: Path,
    starts: &[usize],
    whole: &[(usize, usize)],
    tolerance: f64,
    plunge: f64,
    rapid: Option<Rapid>,
) -> Path {
    let cutter = Silhouette::of(tool);
    let Ok(met) = stock.met_by(&cutter, &path, tolerance) else {
        return path;
    };
    let Some(passes) = kept_passes(stock, &cutter, &path, starts, tolerance, &met) else {
        return path;
    };
    let fastest = path
        .steps
        .iter()
        .filter_map(|step| match step.motion {
            Motion::Cut { feed, .. } => Some(feed),
            Motion::Reposition => None,
        })
        .fold(plunge, f64::max);
    let rates = Rates {
        plunge,
        rapid: rapid.unwrap_or(Rapid {
            rate: fastest,
            acceleration: None,
        }),
        margin: cutter.max_radius(),
    };
    // A step that is kept whatever it meets parts the stretches in air
    // as one that cuts does.
    let mut parts = met.clone();
    for &(from, to) in whole {
        parts[from..to].fill(true);
    }
    let mut gaps: Vec<Gap> = passes
        .iter()
        .flat_map(|&(from, to)| gaps_of(&path, &parts, from, to, &rates))
        .collect();
    loop {
        let (less, put_in) = without(&path, &passes, &gaps, plunge);
        if gaps.is_empty() {
            return less;
        }
        // A move put in that meets material takes its gap back.
        let Ok(met) = stock.met_by(&cutter, &less, tolerance) else {
            gaps.clear();
            continue;
        };
        let mut sound = vec![true; gaps.len()];
        for (step, gap) in put_in.iter().enumerate() {
            if let Some(gap) = *gap {
                sound[gap] &= !met[step];
            }
        }
        if sound.iter().all(|&sound| sound) {
            return less;
        }
        let mut sound = sound.into_iter();
        gaps.retain(|_| sound.next() == Some(true));
    }
}

/// Steps left out of a pass: those after `after` and before `to`. The
/// tool goes from the one to the other at the height the pass travels
/// at, `up` above the first and `down` above the second along the
/// pass's axis.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Gap {
    after: usize,
    to: usize,
    up: f64,
    down: f64,
}

/// What a gap's time is counted with.
struct Rates {
    /// The feed down the tool's axis.
    plunge: f64,
    /// What a move without cutting is counted with.
    rapid: Rapid,
    /// How long a stretch in air is kept beside one that cuts.
    margin: f64,
}

/// A height along the axis no farther than this from the height a pass
/// travels at is that height.
const LEVEL: f64 = 1e-9;

/// The gaps of the pass from step `from` to before step `to`, as
/// [`trimmed`] says them.
fn gaps_of(path: &Path, met: &[bool], from: usize, to: usize, rates: &Rates) -> Vec<Gap> {
    let steps = &path.steps;
    if to < from + 4 {
        return Vec::new();
    }
    let (first, last) = (steps[from].pose, steps[to - 1].pose);
    let axis = first.axis;
    // How far below the height the pass travels at a step's pose is.
    let below = |i: usize| (first.tip - steps[i].pose.tip).dot(axis);
    let one_axis = steps[from..to].iter().all(|step| step.pose.axis == axis);
    let lifted = (first.tip - last.tip).dot(axis).abs() <= LEVEL
        && steps[to - 1].motion == Motion::Reposition
        && !met[to - 1];
    if !one_axis || !lifted || (from + 1..to - 1).any(|i| below(i) < -LEVEL) {
        return Vec::new();
    }
    let long = |i: usize| (steps[i].pose.tip - steps[i - 1].pose.tip).length();
    let time = |i: usize| match steps[i].motion {
        Motion::Cut { feed, .. } => long(i) / feed,
        Motion::Reposition => rates.rapid.minutes(long(i)),
    };
    let mut gaps = Vec::new();
    let mut i = from + 1;
    while i < to - 1 {
        if met[i] {
            i += 1;
            continue;
        }
        // The stretch in air from step `i` to step `end`.
        let mut end = i;
        while end + 1 < to - 1 && !met[end + 1] {
            end += 1;
        }
        let stretch = (i, end);
        i = end + 1;
        // The last pose kept before the gap.
        let after = if stretch.0 == from + 1 {
            Some(from)
        } else {
            let mut gone = 0.0;
            (stretch.0..=stretch.1).find(|&k| {
                gone += long(k);
                gone >= rates.margin
            })
        };
        // The first pose kept after it.
        let before = if stretch.1 == to - 2 {
            Some(to - 1)
        } else {
            let mut gone = 0.0;
            (stretch.0..=stretch.1)
                .rev()
                .find(|&k| {
                    gone += long(k);
                    gone >= rates.margin
                })
                .map(|k| k - 1)
        };
        let (Some(after), Some(before)) = (after, before) else {
            continue;
        };
        if before < after + 2 {
            continue;
        }
        let (up, down) = (below(after).max(0.0), below(before).max(0.0));
        let (up, down) = (
            if up <= LEVEL { 0.0 } else { up },
            if down <= LEVEL { 0.0 } else { down },
        );
        let over = (steps[before].pose.tip + axis * down) - (steps[after].pose.tip + axis * up);
        let cut: f64 = (after + 1..=before).map(time).sum();
        let gone_round = match rates.rapid.acceleration {
            // At one rate from end to end, the lift and the way over are
            // their lengths together at it.
            None => (up + over.length()) / rates.rapid.rate + down / rates.plunge,
            Some(_) => {
                rates.rapid.minutes(up) + rates.rapid.minutes(over.length()) + down / rates.plunge
            }
        };
        if gone_round < cut {
            gaps.push(Gap {
                after,
                to: before,
                up,
                down,
            });
        }
    }
    gaps
}

/// The kept passes of a path one after another, without the steps its
/// gaps leave out and with the moves that go round each put in: the
/// path, and for each of its steps the gap whose move it is, if it is
/// one's. A move is a gap's where the path did not have it: the lift,
/// the way over and the way down.
fn without(
    path: &Path,
    passes: &[(usize, usize)],
    gaps: &[Gap],
    plunge: f64,
) -> (Path, Vec<Option<usize>>) {
    let mut steps = Vec::with_capacity(path.steps.len());
    let mut put_in = Vec::with_capacity(path.steps.len());
    let mut next = 0;
    for &(from, to) in passes {
        let mut at = from;
        while at < to {
            let step = path.steps[at];
            steps.push(step);
            put_in.push(None);
            at += 1;
            let Some(gap) = gaps.get(next).filter(|gap| gap.after + 1 == at) else {
                continue;
            };
            let axis = step.pose.axis;
            if gap.up > 0.0 {
                steps.push(Step {
                    pose: Pose {
                        tip: step.pose.tip + axis * gap.up,
                        axis,
                    },
                    motion: Motion::Reposition,
                });
                put_in.push(Some(next));
            }
            let onto = path.steps[gap.to];
            if gap.down > 0.0 {
                steps.push(Step {
                    pose: Pose {
                        tip: onto.pose.tip + axis * gap.down,
                        axis,
                    },
                    motion: Motion::Reposition,
                });
                put_in.push(Some(next));
                steps.push(Step {
                    pose: onto.pose,
                    motion: Motion::Cut {
                        contact: Contact::Face,
                        feed: plunge,
                    },
                });
            } else {
                steps.push(onto);
            }
            put_in.push(Some(next));
            at = gap.to + 1;
            next += 1;
        }
    }
    let less = Path {
        steps,
        setup: path.setup,
        tool: path.tool,
    };
    (less, put_in)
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

    /// A frame a long block is set in: where a place along it, across
    /// it and up from its top is, and the direction that is up, which
    /// the tool's axis is along.
    #[derive(Clone, Copy)]
    struct Set {
        up: V3,
    }

    impl Set {
        const UPRIGHT: Set = Set { up: V3::Z };
        const ON_ITS_SIDE: Set = Set { up: V3::X };

        fn at(self, along: f64, across: f64, above: f64) -> P3 {
            if self.up == V3::Z {
                P3::new(along, across, above)
            } else {
                P3::new(above, along, across)
            }
        }

        /// A block 200 by 60 and 10 high, its top at nothing.
        fn long_block(self) -> Stock {
            let (a, b) = (self.at(0.0, 0.0, -10.0), self.at(200.0, 60.0, 0.0));
            Stock::new(Blank::Box { min: a, max: b }, Some(0.5)).expect("stock")
        }

        fn step(self, along: f64, across: f64, above: f64, feed: Option<f64>) -> Step {
            Step {
                pose: Pose {
                    tip: self.at(along, across, above),
                    axis: self.up,
                },
                motion: feed.map_or(Motion::Reposition, |feed| Motion::Cut {
                    contact: Contact::Flank,
                    feed,
                }),
            }
        }

        /// A pass 3 deep through the places given, 8 apart or nearer
        /// along each leg: over its start at `travel`, down, along, up.
        fn pass_through(self, places: &[[f64; 2]], travel: f64) -> Vec<Step> {
            let [x, y] = places[0];
            let mut steps = vec![
                self.step(x, y, travel, None),
                self.step(x, y, -3.0, Some(PLUNGE)),
            ];
            for leg in places.windows(2) {
                let ([x0, y0], [x1, y1]) = (leg[0], leg[1]);
                let parts = ((x1 - x0).abs().max((y1 - y0).abs()) / 8.0).ceil();
                for k in 1..=parts as usize {
                    let t = k as f64 / parts;
                    let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                    steps.push(self.step(x, y, -3.0, Some(500.0)));
                }
            }
            let [x, y] = places[places.len() - 1];
            steps.push(self.step(x, y, travel, None));
            steps
        }
    }

    const PLUNGE: f64 = 300.0;

    /// How far up a place is, in the frame a block is set in.
    fn high(set: Set, at: P3) -> f64 {
        (at - P3::new(0.0, 0.0, 0.0)).dot(set.up)
    }

    /// A hook: along the block's near side as far as `from`, across the
    /// block as far as `deep`, along it to `to`, and back.
    fn hook(from: f64, to: f64, deep: f64) -> [[f64; 2]; 4] {
        [[from, 8.0], [from, deep], [to, deep], [to, 8.0]]
    }

    /// The block with a slot cut in it along a hook.
    fn hooked(set: Set, from: f64, to: f64, deep: f64) -> Stock {
        let (slot, _) = path(&[set.pass_through(&hook(from, to, deep), 5.0)]);
        let cutter = Silhouette::of(&endmill(6.0));
        set.long_block().cut(&cutter, &slot).expect("cut")
    }

    /// A pass onto the block from its end, round a hook from 40 to 160,
    /// and off its other end.
    fn along(set: Set, deep: f64) -> (Path, Vec<usize>) {
        let [a, b, c, d] = hook(40.0, 160.0, deep);
        path(&[set.pass_through(&[[-6.0, 8.0], a, b, c, d, [206.0, 8.0]], 5.0)])
    }

    /// Whether a step of `less` is a step of `whole`, for each, taking
    /// them in order: one that is not is a move put in.
    fn had(less: &Path, whole: &Path) -> Vec<bool> {
        let mut rest = whole.steps.iter();
        less.steps
            .iter()
            .map(|step| {
                let mut ahead = rest.clone();
                let found = ahead.any(|other| other.pose == step.pose);
                if found {
                    rest = ahead;
                }
                found
            })
            .collect()
    }

    #[test]
    fn a_stretch_in_air_is_left_out_by_a_lift_and_a_way_down_the_tools_own_axis() {
        for set in [Set::UPRIGHT, Set::ON_ITS_SIDE] {
            let stock = hooked(set, 40.0, 160.0, 48.0);
            let tool = endmill(6.0);
            let cutter = Silhouette::of(&tool);
            let (whole, starts) = along(set, 48.0);
            let less = trimmed(
                &stock,
                &tool,
                whole.clone(),
                &starts,
                &[],
                TOLERANCE,
                PLUNGE,
                None,
            );
            assert!(less.steps.len() < whole.steps.len() - 8, "{less:?}");
            // The same again gives the same steps.
            let again = trimmed(
                &stock,
                &tool,
                whole.clone(),
                &starts,
                &[],
                TOLERANCE,
                PLUNGE,
                None,
            );
            assert_eq!(less, again);

            // Every pose is one the pass had, in its order, but three:
            // one straight up the axis from the pose before it, at the
            // height the pass travels at, the next at that height
            // straight up from the pose after it, and that pose, which
            // the pass had, come down onto at the plunge feed.
            let had = had(&less, &whole);
            let put_in: Vec<usize> = (0..had.len()).filter(|&i| !had[i]).collect();
            assert_eq!(put_in.len(), 2, "{put_in:?}");
            let (lift, over) = (put_in[0], put_in[1]);
            assert_eq!(over, lift + 1);
            let travel = high(set, whole.steps[0].pose.tip);
            let pose = |i: usize| less.steps[i].pose;
            for (moved, from) in [(lift, lift - 1), (over, over + 1)] {
                assert_eq!(less.steps[moved].motion, Motion::Reposition);
                assert_eq!(pose(moved).axis, set.up);
                let rise = pose(moved).tip - pose(from).tip;
                assert!(rise.cross(set.up).length() < 1e-12, "{rise:?}");
                assert!((high(set, pose(moved).tip) - travel).abs() < 1e-12);
            }
            assert_eq!(
                less.steps[over + 1].motion,
                Motion::Cut {
                    contact: Contact::Face,
                    feed: PLUNGE
                }
            );
            // The steps that cut are kept, with the way in air beside
            // them as long as the tool's radius.
            let met = stock.met_by(&cutter, &whole, TOLERANCE).expect("met");
            let was = |step: &Step| whole.steps.iter().position(|other| other == step);
            for (i, step) in whole.steps.iter().enumerate() {
                if met[i] {
                    assert!(less.steps.contains(step), "step {i}");
                }
            }
            let (left, came) = (
                was(&less.steps[lift - 1]),
                whole.steps.iter().position(|s| s.pose == pose(over + 1)),
            );
            let (left, came) = (left.expect("had"), came.expect("had"));
            assert!(!met[left] && !met[came] && !met[came + 1]);
            assert!(met[..left].iter().any(|&met| met) && met[came..].iter().any(|&met| met));

            // No move put in meets material, and the way down is at a
            // pose the pass came to through air.
            let now = stock.met_by(&cutter, &less, TOLERANCE).expect("met");
            assert!(!now[lift] && !now[over] && !now[over + 1], "{now:?}");

            // What stands is what stood, to the tolerance.
            let with = stock.cut(&cutter, &whole).expect("cut");
            let without = stock.cut(&cutter, &less).expect("cut");
            let mut seen = 0;
            with.rebuilt_since(&set.long_block(), &mut |centre, _, held| {
                let other = without.value(centre);
                if held < 0.0 || other < 0.0 {
                    seen += 1;
                    assert!(f64::from((held - other).abs()) <= TOLERANCE, "{centre:?}");
                }
            });
            assert!(seen > 0);
            // Trimmed again, nothing more goes.
            let starts = [0];
            let twice = trimmed(
                &stock,
                &tool,
                less.clone(),
                &starts,
                &[],
                TOLERANCE,
                PLUNGE,
                None,
            );
            assert_eq!(twice, less);
        }
    }

    #[test]
    fn a_stretch_that_begins_or_ends_a_pass_is_left_from_over_its_start_or_to_its_lift() {
        let set = Set::ON_ITS_SIDE;
        let tool = endmill(6.0);
        let stock = hooked(set, 40.0, 160.0, 48.0);
        let [a, b, c, d] = hook(40.0, 160.0, 48.0);
        let straight_up = |high: &Step, low: &Step| {
            high.motion == Motion::Reposition
                && (high.pose.tip - low.pose.tip).cross(set.up).length() < 1e-12
        };
        // A pass that begins round the hook: from over its start the
        // tool goes to over a pose of the pass and comes down onto it.
        let (whole, starts) = path(&[set.pass_through(&[a, b, c, d, [206.0, 8.0]], 5.0)]);
        let less = trimmed(
            &stock,
            &tool,
            whole.clone(),
            &starts,
            &[],
            TOLERANCE,
            PLUNGE,
            None,
        );
        let (n, m) = (whole.steps.len(), less.steps.len());
        assert!(m < n - 8, "{m} of {n}");
        assert_eq!(less.steps[0], whole.steps[0]);
        assert!(straight_up(&less.steps[1], &less.steps[2]));
        assert_eq!(less.steps[2].pose, whole.steps[n - (m - 2)].pose);
        assert_eq!(less.steps[3..], whole.steps[n - (m - 3)..]);
        // One that ends round it: the tool lifts from a pose of the
        // pass and goes to where the pass lifted to.
        let (whole, starts) = path(&[set.pass_through(&[[-6.0, 8.0], a, b, c, d], 5.0)]);
        let less = trimmed(
            &stock,
            &tool,
            whole.clone(),
            &starts,
            &[],
            TOLERANCE,
            PLUNGE,
            None,
        );
        let (n, m) = (whole.steps.len(), less.steps.len());
        assert!(m < n - 8, "{m} of {n}");
        assert_eq!(less.steps[..m - 2], whole.steps[..m - 2]);
        assert!(straight_up(&less.steps[m - 2], &less.steps[m - 3]));
        assert_eq!(less.steps[m - 1], whole.steps[n - 1]);
    }

    #[test]
    fn a_stretch_is_kept_where_going_round_it_takes_no_less_time_than_cutting_it() {
        let set = Set::UPRIGHT;
        let tool = endmill(6.0);
        // A hook 14 deep is 148 round, of which 132 could go at most,
        // for a lift of 8, 120 over and 8 down at the plunge feed: with
        // a move that does not cut counted no faster than one that
        // does, that is no quicker.
        let stock = hooked(set, 40.0, 160.0, 22.0);
        let (whole, starts) = along(set, 22.0);
        let met = stock
            .met_by(&Silhouette::of(&tool), &whole, TOLERANCE)
            .expect("met");
        assert!(met[8..24].iter().all(|&met| !met), "{met:?}");
        let less = trimmed(
            &stock,
            &tool,
            whole.clone(),
            &starts,
            &[],
            TOLERANCE,
            PLUNGE,
            None,
        );
        assert_eq!(less, whole);
        // A straight stretch is never quicker to go over than to cut.
        let (slot, _) = path(&[set.pass_through(&[[40.0, 8.0], [160.0, 8.0]], 5.0)]);
        let stock = set
            .long_block()
            .cut(&Silhouette::of(&tool), &slot)
            .expect("cut");
        let (whole, starts) = path(&[set.pass_through(&[[-6.0, 8.0], [206.0, 8.0]], 5.0)]);
        let less = trimmed(
            &stock,
            &tool,
            whole.clone(),
            &starts,
            &[],
            TOLERANCE,
            PLUNGE,
            None,
        );
        assert_eq!(less, whole);
    }

    #[test]
    fn a_straight_stretch_is_left_out_where_a_machines_rates_make_going_over_it_quicker() {
        let set = Set::UPRIGHT;
        let tool = endmill(6.0);
        let cutter = Silhouette::of(&tool);
        let slotted = |from: f64, to: f64| {
            let (slot, _) = path(&[set.pass_through(&[[from, 8.0], [to, 8.0]], 5.0)]);
            set.long_block().cut(&cutter, &slot).expect("cut")
        };
        let (whole, starts) = path(&[set.pass_through(&[[-6.0, 8.0], [206.0, 8.0]], 5.0)]);
        let with = |stock: &Stock, rapid: Option<Rapid>| {
            trimmed(
                stock,
                &tool,
                whole.clone(),
                &starts,
                &[],
                TOLERANCE,
                PLUNGE,
                rapid,
            )
        };
        let quick = Rapid {
            rate: 60000.0,
            acceleration: Some(19613.3),
        };
        // A slot 120 long, cut before: with no rate known the pass goes
        // along it in air, and at a machine's rates the tool lifts 8,
        // goes over and comes down 8 at the plunge feed in less time.
        let stock = slotted(40.0, 160.0);
        assert_eq!(with(&stock, None), whole);
        let less = with(&stock, Some(quick));
        assert!(less.steps.len() < whole.steps.len() - 8, "{less:?}");
        let had = had(&less, &whole);
        let put_in: Vec<usize> = (0..had.len()).filter(|&i| !had[i]).collect();
        assert_eq!(put_in.len(), 2, "{put_in:?}");
        let now = stock.met_by(&cutter, &less, TOLERANCE).expect("met");
        assert!(put_in.iter().all(|&i| !now[i]) && !now[put_in[1] + 1]);
        // What stands is what stood, to the tolerance.
        let (stood, stands) = (
            stock.cut(&cutter, &whole).expect("cut"),
            stock.cut(&cutter, &less).expect("cut"),
        );
        let mut seen = 0;
        stood.rebuilt_since(&set.long_block(), &mut |centre, _, held| {
            let other = stands.value(centre);
            if held < 0.0 || other < 0.0 {
                seen += 1;
                assert!(f64::from((held - other).abs()) <= TOLERANCE, "{centre:?}");
            }
        });
        assert!(seen > 0);
        // A machine no faster than the feed goes along it, and so does
        // one that takes long to come to its rate.
        let slow = Rapid {
            rate: 500.0,
            acceleration: None,
        };
        assert_eq!(with(&stock, Some(slow)), whole);
        let heavy = Rapid {
            rate: 60000.0,
            acceleration: Some(0.01),
        };
        assert_eq!(with(&stock, Some(heavy)), whole);
        // With no acceleration stated the rate is gone at from end to
        // end, and the stretch is left out the same.
        let flat = Rapid {
            rate: 60000.0,
            acceleration: None,
        };
        assert_eq!(with(&stock, Some(flat)), less);
        // A short slot is quicker cut along than come down into at the
        // plunge feed, however fast the machine.
        assert_eq!(with(&slotted(40.0, 56.0), Some(quick)), whole);
    }

    #[test]
    fn a_stretch_is_kept_where_the_way_over_it_would_meet_material() {
        let set = Set::UPRIGHT;
        let tool = endmill(6.0);
        let cutter = Silhouette::of(&tool);
        // Round the block's near side and far end in air, where a pass
        // went before, and back along its other side, cutting. The way
        // over from the start to the far end is across the block.
        let round = [[-6.0, -2.0], [204.0, -2.0], [204.0, 62.0], [-6.0, 62.0]];
        let before = [[-6.0, -2.0], [204.0, -2.0]];
        for (travel, trims) in [(-2.0, false), (5.0, true)] {
            let (first, _) = path(&[set.pass_through(&before, travel)]);
            let stock = set.long_block().cut(&cutter, &first).expect("cut");
            let (whole, starts) = path(&[set.pass_through(&round, travel)]);
            let met = stock.met_by(&cutter, &whole, TOLERANCE).expect("met");
            assert!(met[1..30].iter().all(|&met| !met), "{met:?}");
            let less = trimmed(
                &stock,
                &tool,
                whole.clone(),
                &starts,
                &[],
                TOLERANCE,
                PLUNGE,
                None,
            );
            assert_eq!(less.steps.len() < whole.steps.len(), trims, "{travel}");
            if !trims {
                assert_eq!(less, whole);
            }
        }
    }

    #[test]
    fn a_pass_whose_axis_turns_is_kept_whole_and_passes_in_air_still_go() {
        let set = Set::UPRIGHT;
        let tool = endmill(6.0);
        let stock = hooked(set, 40.0, 160.0, 48.0);
        let (mut whole, starts) = along(set, 48.0);
        let leaning = V3::new(0.0, 0.0, 1.0 + 1e-9);
        whole.steps[1].pose.axis = leaning;
        assert_eq!(
            trimmed(
                &stock,
                &tool,
                whole.clone(),
                &starts,
                &[],
                TOLERANCE,
                PLUNGE,
                None
            ),
            less_air(&stock, &tool, whole.clone(), &starts, TOLERANCE)
        );
        // Steps that are to be kept whatever they meet are kept, and
        // no stretch that is left out has one of them.
        let (whole, starts) = along(set, 48.0);
        let free = trimmed(
            &stock,
            &tool,
            whole.clone(),
            &starts,
            &[],
            TOLERANCE,
            PLUNGE,
            None,
        );
        let kept = [(14, 17)];
        let held = trimmed(
            &stock,
            &tool,
            whole.clone(),
            &starts,
            &kept,
            TOLERANCE,
            PLUNGE,
            None,
        );
        for step in &whole.steps[14..17] {
            assert!(!free.steps.contains(step) && held.steps.contains(step));
        }
        let all = [(0, whole.steps.len())];
        let held = trimmed(
            &stock,
            &tool,
            whole.clone(),
            &starts,
            &all,
            TOLERANCE,
            PLUNGE,
            None,
        );
        assert_eq!(held, whole);
        // Two passes: the hook again, all in air, and the whole way
        // along. The first goes whole, and the second is trimmed.
        let (alone, one) = along(set, 48.0);
        let (both, starts) = path(&[
            set.pass_through(&hook(40.0, 160.0, 48.0), 5.0),
            alone.steps.clone(),
        ]);
        assert_eq!(
            trimmed(&stock, &tool, both, &starts, &[], TOLERANCE, PLUNGE, None),
            trimmed(&stock, &tool, alone, &one, &[], TOLERANCE, PLUNGE, None)
        );
    }
}
