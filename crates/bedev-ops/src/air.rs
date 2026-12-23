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
//! pass. A straight step may be divided for it, where the stretch
//! begins or ends inside the step.

use bedev_math::{rest_to_rest, V3};
use bedev_path::{between, Contact, Motion, Path, Pose, Step};
use bedev_stock::Stock;
use bedev_tool::{Silhouette, Tool};

use crate::approach::{is_down, is_lift, Approach};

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
    let passes = passes_of(path, starts);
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
/// A stretch is steps of one pass, and pieces of its straight steps, one
/// after another, none of which meets material. Where the pass cuts
/// before it, the first of them are kept until they are as long as the
/// tool's radius where it cuts, and as many of its last where the pass
/// cuts after it: the tool leaves what it cut, and comes to what it will
/// cut, along the pass. From the last pose kept the tool lifts along its own axis to the height the pass
/// travels at, goes at that height to over the first pose kept after
/// the stretch, and comes down its axis onto it at `plunge`, in
/// millimetres a minute. A stretch that begins the pass is left from
/// over the pass's start, with no lift, and one that ends it ends at
/// the pose the pass lifts to, with no way down.
///
/// The ways down and the lifts of the path given are at the plunge feed
/// and without cutting whatever `approach` says: [`crate::approached`]
/// divides them after. Here it says how long they will take.
///
/// A straight step is looked at in equal pieces no longer than a cell of
/// the stock or a quarter of the tool's radius, whichever is more, and
/// [`MOST_PIECES`] at most. Each piece is asked of the stock as the
/// whole way the tool goes along it, not at places on it, so a piece
/// that meets material anywhere is one that cuts, and longer pieces
/// leave out less and never more. One piece may take less than the
/// tolerance from a cell and the next as little again; so what is to be
/// left out of a step is asked again in one, with nothing else that is
/// left out cut before it ([`Stock::met_without`]), and a stretch with
/// any of it that meets material is kept. [`straight`] says which steps
/// are looked at so. Every other is one piece.
///
/// Every pose the pass had that is kept is in its place and in its
/// order. A pose that is put in is a pose of the pass moved up its axis
/// to the height the pass travels at, or the end of a piece at which a
/// stretch that is left out begins or ends: on the line of its step, the
/// kept part of which has the step's axis and feed. No step is divided
/// but there.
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
    approach: Option<Approach>,
) -> Path {
    let cutter = Silhouette::of(tool);
    let margin = cutter.cutting_radius();
    // A step that is kept whatever it meets parts the stretches in air
    // as one that cuts does.
    let mut held = vec![false; path.steps.len()];
    for &(from, to) in whole {
        held[from..to].fill(true);
    }
    let longest = stock.cell().max(margin / 4.0);
    let pieces = Pieces::of(&path, starts, &held, longest);
    let Ok((mut parts, met)) = stock.met_in_pieces(&cutter, &pieces.path, &pieces.lasts, tolerance)
    else {
        return path;
    };
    for (part, &step) in parts.iter_mut().zip(&pieces.owners) {
        *part |= held[step];
    }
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
        margin,
        approach: approach.map(|approach| approach.over(stock)),
        least: tolerance,
    };
    let mut gaps: Vec<Gap> = passes
        .iter()
        .flat_map(|&(from, to)| {
            let (from, to) = (pieces.first(from), pieces.first(to));
            gaps_of(&pieces.path, &parts, from, to, &rates)
        })
        .collect();
    loop {
        if gaps.is_empty() {
            return without(&pieces, &passes, &gaps, plunge);
        }
        // A move put in that meets material takes its gap back, and so
        // does what it leaves out of the path where that does.
        let (asked, of, gone) = pieces.asked(&passes, &gaps, plunge);
        let Ok(met) = stock.met_without(&cutter, &asked, &gone, tolerance) else {
            gaps.clear();
            continue;
        };
        let mut sound = vec![true; gaps.len()];
        for (gap, met) in of.iter().zip(met) {
            if let Some(gap) = *gap {
                sound[gap] &= !met;
            }
        }
        if sound.iter().all(|&sound| sound) {
            return without(&pieces, &passes, &gaps, plunge);
        }
        let mut sound = sound.into_iter();
        gaps.retain(|_| sound.next() == Some(true));
    }
}

/// The most pieces one step is looked at in. The pieces of a step that
/// is longer than so many are longer.
const MOST_PIECES: f64 = 4096.0;

/// The least cosine of the angle two chords of an arc turn by: of 30
/// degrees.
const ARC_TURN: f64 = 0.866_025_403_784_438_6;

/// Whether step `i` of a path may be divided: a straight cut square to
/// the tool's axis, which is the same at both its ends, and no chord of
/// an arc.
///
/// The stock measures the sweep of a step that goes along the axis and
/// across it at once by sampling it, so one in two parts leaves other
/// distances in its cells than one in one. Going round a part of a step
/// that goes along the axis alone takes the tool the same way down.
///
/// A path has no arcs, only their chords. A step is taken for one where
/// the cut before it or after it is as long, to a hundredth, and turns
/// from it, by no more than 30 degrees: a pose on a chord would be off
/// the arc the chords stand for.
fn straight(path: &Path, i: usize) -> bool {
    let way = |k: usize| {
        let step = path.steps.get(k)?;
        let before = path.steps.get(k.checked_sub(1)?)?;
        let cuts = matches!(step.motion, Motion::Cut { .. });
        (cuts && step.pose.axis == before.pose.axis).then(|| step.pose.tip - before.pose.tip)
    };
    let Some(along) = way(i) else {
        return false;
    };
    let long = along.length();
    let rise = along.dot(path.steps[i].pose.axis).abs();
    if long <= LEVEL || rise > LEVEL {
        return false;
    }
    let chord = |other: Option<V3>| {
        other.is_some_and(|other| {
            let both = long * other.length();
            (long - other.length()).abs() <= 0.01 * long
                && along.dot(other) >= ARC_TURN * both
                && along.cross(other).length() > 1e-6 * both
        })
    };
    !chord(i.checked_sub(1).and_then(way)) && !chord(way(i + 1))
}

/// A path with its straight steps in pieces.
struct Pieces {
    /// The pieces as steps, one after another.
    path: Path,
    /// For each piece, the step of the path it is a piece of.
    owners: Vec<usize>,
    /// For each step of the path, its last piece, which ends at the
    /// step's own pose.
    lasts: Vec<usize>,
}

impl Pieces {
    /// `path` with the straight steps of its passes, which begin at
    /// `starts`, in pieces no longer than `longest`, but for those `held`
    /// and those of a pass nothing is left out of the inside of.
    fn of(path: &Path, starts: &[usize], held: &[bool], longest: f64) -> Pieces {
        let mut divides = vec![false; path.steps.len()];
        for (from, to) in passes_of(path, starts) {
            if goes_round(path, from, to) {
                for i in from + 1..to - 1 {
                    divides[i] = !held[i] && straight(path, i);
                }
            }
        }
        let mut steps = Vec::with_capacity(path.steps.len());
        let mut owners = Vec::with_capacity(path.steps.len());
        let mut lasts = Vec::with_capacity(path.steps.len());
        for (i, step) in path.steps.iter().enumerate() {
            if divides[i] {
                let from = path.steps[i - 1].pose;
                let long = (step.pose.tip - from.tip).length();
                let count = (long / longest).ceil().clamp(1.0, MOST_PIECES);
                for k in 1..count as usize {
                    steps.push(Step {
                        pose: between(&from, &step.pose, k as f64 / count),
                        motion: step.motion,
                    });
                    owners.push(i);
                }
            }
            lasts.push(steps.len());
            steps.push(*step);
            owners.push(i);
        }
        let path = Path {
            steps,
            setup: path.setup,
            tool: path.tool,
        };
        Pieces {
            path,
            owners,
            lasts,
        }
    }

    /// The first piece of a step, or past the last of all for the step
    /// past the last.
    fn first(&self, step: usize) -> usize {
        step.checked_sub(1)
            .map_or(0, |before| self.lasts[before] + 1)
    }

    /// Whether a piece ends where its step does.
    fn ends(&self, piece: usize) -> bool {
        self.lasts[self.owners[piece]] == piece
    }

    /// A path to ask the stock of all at once whether the `gaps` are
    /// sound; for each of its steps the gap it says that of, if one; and
    /// whether the step is not cut.
    ///
    /// It is the path with its steps divided where the gaps begin and
    /// end, what they leave out in its place. After what a gap leaves out
    /// the path goes back to where the gap begins and then round it, with
    /// the moves [`without`] puts in. Nothing left out is cut, nor is a
    /// step of no pass that is kept, nor a move put in.
    fn asked(
        &self,
        passes: &[(usize, usize)],
        gaps: &[Gap],
        plunge: f64,
    ) -> (Path, Vec<Option<usize>>, Vec<bool>) {
        let mut kept = vec![false; self.lasts.len()];
        for &(from, to) in passes {
            kept[from..to].fill(true);
        }
        let mut steps = Vec::with_capacity(self.lasts.len() + 6 * gaps.len());
        let mut of = Vec::with_capacity(steps.capacity());
        let mut gone = Vec::with_capacity(steps.capacity());
        let mut next = 0;
        for (k, &step) in self.path.steps.iter().enumerate() {
            let inside = gaps.get(next).filter(|gap| gap.after < k).map(|_| next);
            let ends = inside.is_some_and(|gap| gaps[gap].to == k);
            let begins = gaps[next + usize::from(ends)..]
                .first()
                .is_some_and(|gap| gap.after == k);
            if self.ends(k) || begins || ends {
                steps.push(step);
                of.push(inside);
                gone.push(inside.is_some() || !kept[self.owners[k]]);
            }
            if ends {
                let gap = &gaps[next];
                steps.push(Step {
                    motion: Motion::Reposition,
                    ..self.path.steps[gap.after]
                });
                of.push(None);
                let round = round(&self.path, gap, plunge);
                of.extend(round.iter().map(|_| Some(next)));
                steps.extend(round);
                gone.resize(steps.len(), true);
                next += 1;
            }
        }
        let asked = Path {
            steps,
            setup: self.path.setup,
            tool: self.path.tool,
        };
        (asked, of, gone)
    }
}

/// The passes of a path that have a step, each from its first to past
/// its last, given the step each begins at.
fn passes_of(path: &Path, starts: &[usize]) -> Vec<(usize, usize)> {
    let ends = starts.iter().skip(1).copied().chain([path.steps.len()]);
    let passes = starts.iter().copied().zip(ends);
    passes.filter(|(from, to)| from < to).collect()
}

/// Whether stretches may be left out of the pass from step `from` to
/// before step `to`, where it lifts to its last through air: its poses
/// have one axis, and it begins and ends at one height along it with
/// none of its poses above that.
fn goes_round(path: &Path, from: usize, to: usize) -> bool {
    let steps = &path.steps;
    if to < from + 4 {
        return false;
    }
    let (first, last) = (steps[from].pose, steps[to - 1].pose);
    let axis = first.axis;
    let below = |i: usize| (first.tip - steps[i].pose.tip).dot(axis);
    steps[from..to].iter().all(|step| step.pose.axis == axis)
        && (first.tip - last.tip).dot(axis).abs() <= LEVEL
        && steps[to - 1].motion == Motion::Reposition
        && (from + 1..to - 1).all(|i| below(i) >= -LEVEL)
}

/// Pieces left out of a pass: those after `after` and before `to`, and
/// the way onto the end of `to`. The tool goes from the one to the other
/// at the height the pass travels at, `up` above the first and `down`
/// above the second along the pass's axis.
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
    /// How the tool comes down and lifts, where that is stated.
    approach: Option<Approach>,
    /// The least of a way down that is divided from the rest of it.
    least: f64,
}

impl Rates {
    /// The minutes a way down through air of `high` millimetres takes.
    fn down(&self, high: f64) -> f64 {
        match &self.approach {
            Some(approach) => approach.down(high, self.plunge, &self.rapid, self.least),
            None => high / self.plunge,
        }
    }

    /// The feed of a lift, where it goes at one.
    fn lift_feed(&self) -> Option<f64> {
        self.approach.and_then(|approach| approach.fast_feed)
    }

    /// The minutes a lift of `up` millimetres and then a way over of
    /// `over` take.
    fn lift_and_over(&self, up: f64, over: f64) -> f64 {
        match (self.lift_feed(), self.rapid.acceleration) {
            (Some(feed), _) => up / feed + self.rapid.minutes(over),
            // At one rate from end to end, the two are their lengths
            // together at it.
            (None, None) => (up + over) / self.rapid.rate,
            (None, Some(_)) => self.rapid.minutes(up) + self.rapid.minutes(over),
        }
    }
}

/// A height along the axis no farther than this from the height a pass
/// travels at is that height.
pub(crate) const LEVEL: f64 = 1e-9;

/// Two times no farther apart than this share of them are one: a stretch
/// in pieces is no longer than the way straight over it but for the
/// rounding of their sum.
const ROUNDING: f64 = 1e-9;

/// The gaps of the pass from piece `from` to before piece `to` of a path
/// in pieces, as [`trimmed`] says them.
fn gaps_of(path: &Path, met: &[bool], from: usize, to: usize, rates: &Rates) -> Vec<Gap> {
    let steps = &path.steps;
    if met[to - 1] || !goes_round(path, from, to) {
        return Vec::new();
    }
    let first = steps[from].pose;
    let axis = first.axis;
    // How far below the height the pass travels at a step's pose is.
    let below = |i: usize| (first.tip - steps[i].pose.tip).dot(axis);
    let long = |i: usize| (steps[i].pose.tip - steps[i - 1].pose.tip).length();
    let time = |i: usize| match (steps[i].motion, rates.lift_feed()) {
        (Motion::Cut { .. }, _) if rates.approach.is_some() && is_down(steps, i) => {
            rates.down(long(i))
        }
        (Motion::Cut { feed, .. }, _) => long(i) / feed,
        (Motion::Reposition, Some(feed)) if is_lift(steps, i) => long(i) / feed,
        (Motion::Reposition, _) => rates.rapid.minutes(long(i)),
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
        let gone_round = rates.lift_and_over(up, over.length()) + rates.down(down);
        if cut - gone_round > ROUNDING * cut {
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

/// The moves that go round a gap in the place of what it leaves out, of
/// a path in pieces: the lift, the way over and the way down.
fn round(path: &Path, gap: &Gap, plunge: f64) -> Vec<Step> {
    let (from, onto) = (path.steps[gap.after].pose, path.steps[gap.to]);
    let axis = from.axis;
    let over = |pose: Pose, high: f64| Step {
        pose: Pose {
            tip: pose.tip + axis * high,
            axis,
        },
        motion: Motion::Reposition,
    };
    let mut steps = Vec::with_capacity(3);
    if gap.up > 0.0 {
        steps.push(over(from, gap.up));
    }
    if gap.down > 0.0 {
        steps.push(over(onto.pose, gap.down));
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
    steps
}

/// The kept passes of a path one after another, without the pieces its
/// gaps leave out and with the moves that go round each put in, and with
/// a step divided only where a gap begins or ends inside it.
fn without(pieces: &Pieces, passes: &[(usize, usize)], gaps: &[Gap], plunge: f64) -> Path {
    let path = &pieces.path;
    let mut steps = Vec::with_capacity(pieces.lasts.len() + 3 * gaps.len());
    let mut gaps = gaps.iter().peekable();
    for &(from, to) in passes {
        let (mut at, to) = (pieces.first(from), pieces.first(to));
        while at < to {
            let mut gap = gaps.next_if(|gap| gap.after == at);
            if pieces.ends(at) || gap.is_some() {
                steps.push(path.steps[at]);
            }
            while let Some(round_it) = gap {
                steps.extend(round(path, round_it, plunge));
                at = round_it.to;
                gap = gaps.next_if(|gap| gap.after == at);
            }
            at += 1;
        }
    }
    Path {
        steps,
        setup: path.setup,
        tool: path.tool,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::endmill;
    use bedev_math::{Portable as _, P3};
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

        /// A pass 3 deep through the places given, one step to each:
        /// over its start at `travel`, down, along, up.
        fn pass_in_legs(self, places: &[[f64; 2]], travel: f64) -> Vec<Step> {
            let [x, y] = places[0];
            let mut steps = vec![
                self.step(x, y, travel, None),
                self.step(x, y, -3.0, Some(PLUNGE)),
            ];
            let legs = places[1..].iter();
            steps.extend(legs.map(|&[x, y]| self.step(x, y, -3.0, Some(500.0))));
            let [x, y] = places[places.len() - 1];
            steps.push(self.step(x, y, travel, None));
            steps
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

    /// Whether the pose of a step of `less` is one the way along `whole`
    /// comes to, for each, taking them in order: a move to one that is
    /// not is put in.
    fn had(less: &Path, whole: &Path) -> Vec<bool> {
        places(less, whole).iter().map(Option::is_some).collect()
    }

    /// Where along the way of `whole` each pose of `less` is, taking them
    /// in order: the step, and how far along it.
    fn places(less: &Path, whole: &Path) -> Vec<Option<(usize, f64)>> {
        let mut now = (0, 0.0);
        let mut place = |pose: &Pose| {
            (now.0..whole.steps.len()).find_map(|k| {
                let end = whole.steps[k].pose;
                let from = whole.steps[k.saturating_sub(1)].pose;
                let (way, gone) = (end.tip - from.tip, pose.tip - from.tip);
                let long = way.length();
                let along = way.unit().map_or(0.0, |way| gone.dot(way));
                let off = (gone - way.unit().map_or(way, |way| way * along)).length();
                let on = off < 1e-9 && along > -1e-9 && along < long + 1e-9;
                let ahead = k > now.0 || along > now.1 - 1e-9;
                (on && ahead && pose.axis == end.axis).then(|| {
                    now = (k, along.clamp(0.0, long));
                    now
                })
            })
        };
        less.steps.iter().map(|step| place(&step.pose)).collect()
    }

    /// What must be so of a path and of it trimmed: what is left out of
    /// it meets no material as the stock stands when the whole path comes
    /// to it; what is kept is the path's own, and with what is left out
    /// is as long as the path; a move put in meets none; a step is
    /// divided only where one is put in; and what stands is what stood.
    /// Gives how many moves were put in, how far down the axis cutting,
    /// and the length left out.
    fn proved(stock: &Stock, tool: &Tool, whole: &Path, less: &Path) -> (usize, f64) {
        let cutter = Silhouette::of(tool);
        let long = |k: usize| {
            let from = whole.steps[k.saturating_sub(1)].pose.tip;
            (whole.steps[k].pose.tip - from).length()
        };
        let places = places(less, whole);
        let now = stock.met_by(&cutter, less, TOLERANCE).expect("met");
        // The parts of each step that are kept.
        let mut kept = vec![Vec::new(); whole.steps.len()];
        let mut put_in = 0;
        let mut is_put_in = vec![false; less.steps.len()];
        for j in 1..less.steps.len() {
            let own = places[j - 1].zip(places[j]).and_then(|(from, to)| {
                let from = if from.0 == to.0 {
                    from.1
                } else if from.0 + 1 == to.0 && (from.1 - long(from.0)).abs() < 1e-9 {
                    0.0
                } else {
                    return None;
                };
                let same = whole.steps[to.0].motion == less.steps[j].motion;
                same.then_some((to.0, from, to.1))
            });
            if let Some((k, from, to)) = own {
                kept[k].push((from, to));
            } else {
                put_in += 1;
                is_put_in[j] = true;
                assert!(!now[j], "move {j} put in meets material");
            }
        }
        for j in 1..less.steps.len() - 1 {
            let (k, along) = places[j].unwrap_or((0, 0.0));
            if places[j].is_some() && along < long(k) - 1e-9 {
                assert!(
                    is_put_in[j] || is_put_in[j + 1],
                    "{j} is divided for nothing"
                );
            }
        }
        // The whole path again, divided where what is kept begins and
        // ends, and which of its steps are left out.
        let mut divided = Vec::new();
        let mut out = Vec::new();
        let (mut stays, mut goes, mut all) = (0.0, 0.0, 0.0);
        for (k, step) in whole.steps.iter().enumerate() {
            let from = whole.steps[k.saturating_sub(1)].pose;
            let mut at = 0.0;
            let mut to = |end: f64, gone: bool| {
                if k == 0 || end > at + 1e-9 {
                    let share = if k == 0 { 1.0 } else { end / long(k) };
                    divided.push(Step {
                        pose: between(&from, &step.pose, share),
                        motion: step.motion,
                    });
                    out.push(gone && k > 0);
                    *(if gone { &mut goes } else { &mut stays }) += end - at;
                    at = end;
                }
            };
            for &(begins, ends) in &kept[k] {
                to(begins, true);
                to(ends, false);
            }
            to(long(k), true);
            all += long(k);
        }
        assert!((stays + goes - all).abs() < 1e-6, "{stays} {goes} {all}");
        let divided = Path {
            steps: divided,
            ..whole.clone()
        };
        let met = stock.met_by(&cutter, &divided, TOLERANCE).expect("met");
        for (k, out) in out.iter().enumerate() {
            assert!(!(*out && met[k]), "left out {k} of {divided:?}");
        }
        if goes < 1e-9 {
            assert_eq!(less, whole);
        }
        let with = stock.cut(&cutter, whole).expect("cut");
        let without = stock.cut(&cutter, less).expect("cut");
        with.rebuilt_since(stock, &mut |centre, _, held| {
            let other = without.value(centre);
            if held < 0.0 || other < 0.0 {
                assert!(f64::from((held - other).abs()) <= TOLERANCE, "{centre:?}");
            }
        });
        (put_in, goes)
    }

    const QUICK: Rapid = Rapid {
        rate: 60000.0,
        acceleration: Some(19613.3),
    };

    fn trim(stock: &Stock, tool: &Tool, whole: &Path, starts: &[usize]) -> Path {
        let quick = Some(QUICK);
        let whole = whole.clone();
        trimmed(
            stock,
            tool,
            whole,
            starts,
            &[],
            TOLERANCE,
            PLUNGE,
            quick,
            None,
        )
    }

    #[test]
    fn a_straight_step_is_divided_where_the_way_in_air_beside_a_cut_ends() {
        for set in [Set::UPRIGHT, Set::ON_ITS_SIDE] {
            let tool = endmill(6.0);
            let cutter = Silhouette::of(&tool);
            let (slot, _) = path(&[set.pass_in_legs(&[[40.0, 8.0], [160.0, 8.0]], 5.0)]);
            let stock = set.long_block().cut(&cutter, &slot).expect("cut");
            // One step along the whole block, with 126 of it in a slot.
            let (whole, starts) = path(&[set.pass_in_legs(&[[-6.0, 8.0], [203.0, 8.0]], 5.0)]);
            let less = trim(&stock, &tool, &whole, &starts);
            assert_eq!(less.steps.len(), whole.steps.len() + 4, "{less:?}");
            // The kept part, up, over, down, and the rest of the step.
            let (left, came) = (less.steps[2], less.steps[5]);
            assert_eq!(left.motion, whole.steps[2].motion);
            assert_eq!(less.steps[6], whole.steps[2]);
            let along = |step: Step| (step.pose.tip - set.at(0.0, 8.0, -3.0)).length();
            // The tool leaves material with its axis at 40 and comes to
            // more at 160. What is kept beside each is its radius of 3,
            // and no more than two pieces of 0.75 and a cell over.
            assert!((43.0..45.5).contains(&along(left)), "{left:?}");
            assert!((154.5..157.0).contains(&along(came)), "{came:?}");
            let (put_in, gone) = proved(&stock, &tool, &whole, &less);
            assert_eq!(put_in, 3);
            assert!((109.0..114.0).contains(&gone), "{gone}");
            assert_eq!(less, trim(&stock, &tool, &whole, &starts));
            // Held, or its axis turned, it is whole; and so is a path all
            // of which cuts, pose for pose.
            let held = trimmed(
                &stock,
                &tool,
                whole.clone(),
                &starts,
                &[(2, 3)],
                TOLERANCE,
                PLUNGE,
                Some(QUICK),
                None,
            );
            assert_eq!(held, whole);
            assert_eq!(trim(&set.long_block(), &tool, &whole, &starts), whole);
        }
    }

    #[test]
    fn the_way_kept_beside_a_cut_is_as_long_whatever_holds_the_tool() {
        let set = Set::UPRIGHT;
        let tool = endmill(6.0);
        let cutter = Silhouette::of(&tool);
        let (slot, _) = path(&[set.pass_in_legs(&[[40.0, 8.0], [160.0, 8.0]], 5.0)]);
        let stock = set.long_block().cut(&cutter, &slot).expect("cut");
        let (whole, starts) = path(&[set.pass_in_legs(&[[-6.0, 8.0], [203.0, 8.0]], 5.0)]);
        let mut held = tool.clone();
        held.flute_len = Some(20.0);
        held.stickout = Some(30.0);
        held.holder_nose_dia = Some(60.0);
        assert!(Silhouette::of(&held).max_radius() > 25.0);
        assert_eq!(
            trim(&stock, &held, &whole, &starts),
            trim(&stock, &tool, &whole, &starts)
        );
    }

    #[test]
    fn material_thinner_than_a_piece_in_the_way_of_a_long_step_is_cut() {
        let set = Set::UPRIGHT;
        let tool = endmill(20.0);
        let cutter = Silhouette::of(&tool);
        // Two slots end a rib's thickness apart, nearer than the 2.5 a
        // piece of a step is long.
        for thick in [0.6, 1.0, 2.0] {
            let slots = [
                [[30.0, 20.0], [90.0, 20.0]],
                [[110.0 + thick, 20.0], [170.0, 20.0]],
            ];
            let slots = slots.map(|slot| set.pass_in_legs(&slot, 5.0));
            let stock = set.long_block().cut(&cutter, &path(&slots).0).expect("cut");
            let (whole, starts) = path(&[set.pass_in_legs(&[[-12.0, 20.0], [212.0, 20.0]], 5.0)]);
            let less = trim(&stock, &tool, &whole, &starts);
            let (put_in, _) = proved(&stock, &tool, &whole, &less);
            assert_eq!(put_in, 6, "{thick}");
        }
    }

    #[test]
    fn chords_of_an_arc_and_moves_that_rise_or_turn_are_not_divided() {
        let set = Set::UPRIGHT;
        let round = |k: f64| {
            let (sin, cos) = ((k * 0.2_f64).psin(), (k * 0.2_f64).pcos());
            [60.0 * sin, 60.0 - 60.0 * cos]
        };
        let mut places = vec![[-50.0, 0.0]];
        places.extend((0..6).map(|k| round(f64::from(k))));
        let (arc, _) = path(&[set.pass_in_legs(&places, 5.0)]);
        // Over the start, down, the line that comes to the arc, its five
        // chords, and up.
        let says: Vec<bool> = (0..arc.steps.len()).map(|i| straight(&arc, i)).collect();
        assert_eq!(
            says,
            [false, false, true, false, false, false, false, false, false]
        );
        // The sides of a square are straight, and so are steps on a line.
        let square = [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]];
        let (square, _) = path(&[set.pass_in_legs(&square, 5.0)]);
        assert!((2..5).all(|i| straight(&square, i)));
        let (line, _) = path(&[set.pass_in_legs(&[[0.0, 0.0], [9.0, 0.0], [18.0, 0.0]], 5.0)]);
        assert!(straight(&line, 2) && straight(&line, 3));
        // A step that rises as it goes, or whose axis turns, is not.
        let mut rises = line.clone();
        rises.steps[2].pose.tip = rises.steps[2].pose.tip + set.up * 0.5;
        assert!(!straight(&rises, 2) && !straight(&rises, 3));
        let mut turns = square.clone();
        turns.steps[3].pose.axis = V3::X;
        assert!(straight(&turns, 2) && !straight(&turns, 3) && !straight(&turns, 4));
    }

    #[test]
    fn what_is_left_out_of_a_path_meets_nothing_and_leaves_what_stood() {
        let (trims, divided) = proved_of_some(0..6);
        assert!(trims > 2 && divided > 4, "{trims} {divided}");
    }

    #[test]
    #[ignore = "slow"]
    fn what_is_left_out_of_any_path_meets_nothing_and_leaves_what_stood() {
        let (trims, divided) = proved_of_some(6..60);
        assert!(trims > 27 && divided > 54, "{trims} {divided}");
    }

    /// Holds paths made by chance through slots made by chance to
    /// [`proved`], and gives how many of them had a stretch left out and
    /// how many poses were put on their steps.
    fn proved_of_some(cases: std::ops::Range<usize>) -> (usize, usize) {
        let mut state = cases.start as u64 + 7;
        let mut some = |from: f64, to: f64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            from + (to - from) * ((state >> 40) as f64 / (1_u64 << 24) as f64)
        };
        let (mut trims, mut divided) = (0, 0);
        for case in cases {
            let set = [Set::UPRIGHT, Set::ON_ITS_SIDE][case % 2];
            let tool = endmill([6.0, 10.0, 16.0][case % 3]);
            let cutter = Silhouette::of(&tool);
            // Slots cut before, anywhere, some a skim shallower than the
            // path or deeper; and a pass of long steps, some sloping.
            let mut slots = Vec::new();
            for _ in 0..3 {
                let legs = [0, 1, 2].map(|_| [some(-10.0, 210.0), some(0.0, 60.0)]);
                let mut slot = set.pass_in_legs(&legs, 5.0);
                let off = [some(-0.03, 0.03), some(-2.0, 2.0)][case / 2 % 2];
                for step in &mut slot[1..4] {
                    step.pose.tip = step.pose.tip + set.up * off;
                }
                slots.push(slot);
            }
            let stock = set.long_block().cut(&cutter, &path(&slots).0).expect("cut");
            let mut legs = vec![[-12.0, some(0.0, 60.0)]];
            legs.extend((0..4).map(|k| [some(0.0, 50.0) + 50.0 * f64::from(k), some(0.0, 60.0)]));
            let mut pass = set.pass_in_legs(&legs, 5.0);
            // Where a slot went, the pass goes again for a part.
            let (a, b) = (slots[0][1].pose.tip, slots[0][2].pose.tip);
            for (k, tip) in [(2, a), (3, b)] {
                pass[k].pose.tip = tip;
            }
            if case % 4 == 3 {
                pass[4].pose.tip = pass[4].pose.tip + set.up * some(0.0, 2.0);
            }
            let (whole, starts) = path(&[pass.clone(), pass]);
            let less = trim(&stock, &tool, &whole, &starts);
            assert_eq!(less, trim(&stock, &tool, &whole, &starts));
            let once = Path {
                steps: whole.steps[..starts[1]].to_vec(),
                ..whole.clone()
            };
            // The second time round is all in air and is gone.
            let (put_in, _) = proved(&stock, &tool, &once, &less);
            trims += usize::from(put_in > 0);
            let own = |step: &Step| whole.steps.iter().any(|had| had.pose == step.pose);
            let new = less.steps.iter().filter(|step| !own(step));
            divided += new
                .filter(|step| matches!(step.motion, Motion::Cut { .. }))
                .count();
        }
        (trims, divided)
    }

    #[test]
    fn a_stretch_in_air_is_left_out_by_a_lift_and_a_way_down_the_tools_own_axis() {
        for set in [Set::UPRIGHT, Set::ON_ITS_SIDE] {
            let stock = hooked(set, 40.0, 160.0, 48.0);
            let tool = endmill(6.0);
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
                None,
            );
            assert_eq!(less, again);

            // Every pose is on the way of the pass, in its order, but
            // two: one straight up the axis from the pose before it, at
            // the height the pass travels at, and the next at that
            // height straight up from the pose after it, which the tool
            // comes down onto at the plunge feed.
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
            assert_eq!(proved(&stock, &tool, &whole, &less).0, 3);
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
            None,
        );
        let (n, m) = (whole.steps.len(), less.steps.len());
        assert!(m < n - 8, "{m} of {n}");
        assert_eq!(less.steps[0], whole.steps[0]);
        assert!(straight_up(&less.steps[1], &less.steps[2]));
        assert_eq!(less.steps[3..], whole.steps[n - (m - 3)..]);
        proved(&stock, &tool, &whole, &less);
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
            None,
        );
        let (n, m) = (whole.steps.len(), less.steps.len());
        assert!(m < n - 8, "{m} of {n}");
        assert_eq!(less.steps[..m - 3], whole.steps[..m - 3]);
        proved(&stock, &tool, &whole, &less);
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
        let (whole, starts) = path(&[set.pass_through(&[[-6.0, 8.0], [203.0, 8.0]], 5.0)]);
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
                None,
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
                None,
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
            trimmed(
                &stock,
                &tool,
                both,
                &starts,
                &[],
                TOLERANCE,
                PLUNGE,
                None,
                None
            ),
            trimmed(
                &stock,
                &tool,
                alone,
                &one,
                &[],
                TOLERANCE,
                PLUNGE,
                None,
                None
            )
        );
    }
}
