//! How a tool comes down to material and leaves it.
//!
//! A pass begins with a way down the tool's own axis, from the height the
//! run travels at, and ends with a lift up it. Most of both is through
//! air. A generator lays the whole of the way down at the plunge feed and
//! the lift without cutting. Here the way down is divided, a stated
//! height above where the tool first meets material, and what is above
//! that goes without cutting or at a feed for ways through air; and the
//! lift goes at that feed where one is stated.

use bedev_path::{Motion, Path, Pose, Step, Wear};
use bedev_stock::Stock;
use bedev_tool::{Silhouette, Tool};

use crate::air::{Rapid, LEVEL};
use crate::{positive, OpsError};

/// How a tool comes down to material and leaves it, where a path does
/// not go all the way down at the plunge feed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Approach {
    /// How far above material, along the tool's own axis, the plunge feed
    /// begins, in millimetres.
    pub feed_height: f64,
    /// The feed down to there and the feed of the lift, in millimetres a
    /// minute. With none both are moves that do not cut.
    pub fast_feed: Option<f64>,
}

impl Approach {
    /// The same, with the plunge feed begun no nearer material than a cell
    /// of the stock is long: what stands is not known finer than its
    /// cells, but under a flat end.
    pub(crate) fn over(self, stock: &Stock) -> Approach {
        Approach {
            feed_height: self.feed_height.max(stock.cell()),
            ..self
        }
    }

    /// The minutes a way down through air of `high` millimetres takes,
    /// the plunge feed at `plunge` and a move without cutting counted
    /// with `rapid`. A way no longer than `least` is not put in.
    pub(crate) fn down(&self, high: f64, plunge: f64, rapid: &Rapid, least: f64) -> f64 {
        let fast = high - self.feed_height;
        if fast <= least {
            return high / plunge;
        }
        let above = match self.fast_feed {
            Some(feed) => fast / feed,
            None => rapid.minutes(fast),
        };
        above + self.feed_height / plunge
    }
}

/// Whether step `i` goes down the tool's own axis at a feed, from where
/// the tool was brought without cutting: the way down to a pass.
pub(crate) fn is_down(steps: &[Step], i: usize) -> bool {
    along(steps, i).is_some_and(|(before, step, rise)| {
        before.motion == Motion::Reposition && step.motion != Motion::Reposition && rise < -LEVEL
    })
}

/// Whether step `i` goes up the tool's own axis without cutting from
/// where a cut ends: the lift from a pass.
pub(crate) fn is_lift(steps: &[Step], i: usize) -> bool {
    along(steps, i).is_some_and(|(before, step, rise)| {
        before.motion != Motion::Reposition && step.motion == Motion::Reposition && rise > LEVEL
    })
}

/// Step `i`, the step before it, and how far it goes up the tool's axis,
/// where it goes along that and nowhere across it. `None` where it goes
/// another way, or turns the axis.
fn along(steps: &[Step], i: usize) -> Option<(Step, Step, f64)> {
    let (before, step) = (*steps.get(i.checked_sub(1)?)?, *steps.get(i)?);
    let axis = step.pose.axis;
    let way = step.pose.tip - before.pose.tip;
    let rise = way.dot(axis);
    let square = before.pose.axis == axis && (way - axis * rise).length() <= LEVEL;
    square.then_some((before, step, rise))
}

/// `path`, with its ways down and its lifts as `how` says them, and the
/// wear compensation said beside it said of the same steps.
///
/// Each way down the tool's own axis from where the tool was brought
/// without cutting is divided `how.feed_height` above where any part of
/// the tool, its holder too, first meets material in `stock` as the
/// steps before leave it, or above the pose it ends at where it meets
/// none. Down to there it goes at `how.fast_feed`, or without cutting
/// where none is stated, and on from there as it did. A way down with no
/// more than `tolerance` above that is as it was. With a `fast_feed` each
/// lift up the tool's axis from a cut goes at it, and one that meets
/// material stays a move without cutting, which checking finds.
///
/// Where material is met is asked of the stock as the whole way the tool
/// goes, to `tolerance`, as [`Stock::clear_along`] says it, and the
/// height is counted from no lower than the material and is no less than
/// a cell of the stock. So nothing put in meets any.
///
/// The pose put in is on the way down, with its axis. Every other is in
/// its place and its order, and where the tool goes is the same, so what
/// stands after the path is too. No step the shift of wear compensation
/// is on during, comes on during or goes off during is changed. A path
/// the stock cannot follow is given as it is: cutting it refuses it.
pub fn approached(
    stock: &Stock,
    tool: &Tool,
    path: Path,
    worn: &[Wear],
    how: &Approach,
    tolerance: f64,
) -> Result<(Path, Vec<Wear>), OpsError> {
    if !positive(how.feed_height) {
        return Err(OpsError::FeedHeight);
    }
    if !how.fast_feed.is_none_or(positive) {
        return Err(OpsError::Feed);
    }
    let how = &how.over(stock);
    let shifted = |i: usize| worn.iter().any(|wear| (wear.on..=wear.off).contains(&i));
    let ways: Vec<usize> = (1..path.steps.len())
        .filter(|&i| !shifted(i))
        .filter(|&i| {
            is_down(&path.steps, i) || (how.fast_feed.is_some() && is_lift(&path.steps, i))
        })
        .collect();
    let Ok(clear) = stock.clear_along(&Silhouette::of(tool), &path, &ways, tolerance) else {
        return Ok((path, worn.to_vec()));
    };
    let mut steps: Vec<Step> = Vec::with_capacity(path.steps.len() + ways.len());
    // Where each step of the path is in the path given.
    let mut places = Vec::with_capacity(path.steps.len());
    let mut asked = ways.iter().zip(clear).peekable();
    for (i, step) in path.steps.iter().enumerate() {
        let mut step = *step;
        if let Some((_, clear)) = asked.next_if(|(&way, _)| way == i) {
            let before = path.steps[i - 1];
            let long = (step.pose.tip - before.pose.tip).length();
            let through_air = clear >= long;
            match (step.motion, before.motion) {
                (Motion::Cut { contact, .. }, _) => {
                    // The way that is clear goes the tolerance into what
                    // it ends at.
                    let above = if through_air { long } else { clear - tolerance };
                    let fast = above - how.feed_height;
                    if fast > tolerance {
                        let axis = step.pose.axis;
                        steps.push(Step {
                            pose: Pose {
                                tip: step.pose.tip + axis * (long - fast),
                                axis,
                            },
                            motion: match how.fast_feed {
                                Some(feed) => Motion::Cut { contact, feed },
                                None => Motion::Reposition,
                            },
                        });
                    }
                }
                (Motion::Reposition, Motion::Cut { contact, .. }) if through_air => {
                    if let Some(feed) = how.fast_feed {
                        step.motion = Motion::Cut { contact, feed };
                    }
                }
                (Motion::Reposition, _) => {}
            }
        }
        places.push(steps.len());
        steps.push(step);
    }
    let worn = worn
        .iter()
        .map(|wear| Wear {
            on: places.get(wear.on).copied().unwrap_or(wear.on),
            off: places.get(wear.off).copied().unwrap_or(wear.off),
            side: wear.side,
        })
        .collect();
    Ok((Path { steps, ..path }, worn))
}

#[cfg(test)]
mod tests;
