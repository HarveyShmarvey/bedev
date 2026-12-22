//! Compares two sets of legs by where the tool cut, not by how the moves
//! were written.
//!
//! Each side's cutting legs are sampled, and every sample is measured to
//! the nearest point of the other side's cutting legs. Two programs that
//! cut the same lines in different pieces, or in a different order, measure
//! as the same. Repositions are not compared: how a tool travels between
//! cuts is a choice, and two sound programs may make it differently.

use std::collections::HashMap;

use bedev_math::{Portable, P3, V3};
use bedev_path::{Motion, Path, Pose};

use crate::read::Leg;

/// How far apart two programs' cuts may lie and still be called the same,
/// in millimetres. The old programs carry three decimals and their arcs are
/// read as chords, so nothing finer can be told from them.
pub const TOLERANCE: f64 = 0.01;

/// How far two tool axes may differ and still be called the same, in
/// degrees.
pub const TURN_TOLERANCE: f64 = 0.01;

/// The longest gap between two samples along a cutting leg, in
/// millimetres. Both ends of every leg are always sampled.
pub const SPACING: f64 = 1.0;

/// The side of one cell of the grid that finds nearby legs.
const CELL: f64 = 4.0;

/// How many rings of cells are searched before every leg is measured.
const RINGS: i64 = 4;

/// The worst that one side's cuts stray from the other's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stray {
    /// The farthest any sampled point lies from the other side's cuts.
    /// Infinite when the other side cuts nothing.
    pub distance: f64,
    /// The sampled point that lies that far.
    pub at: P3,
    /// The most the tool axis at any sampled point differs from the axis
    /// at the nearest point of the other side, in degrees.
    pub turn: f64,
}

/// How two programs' cuts differ, each measured against the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Difference {
    /// Cuts the old program makes, measured to the new one. `None` when
    /// the old program cuts nothing.
    pub old: Option<Stray>,
    /// Cuts the new path makes, measured to the old program. `None` when
    /// the new path cuts nothing.
    pub new: Option<Stray>,
}

impl Difference {
    /// True when neither side cuts anywhere the other does not, within the
    /// stated tolerances.
    pub fn agrees(&self) -> bool {
        [self.old, self.new]
            .iter()
            .flatten()
            .all(|s| s.distance <= TOLERANCE && s.turn <= TURN_TOLERANCE)
    }
}

/// The legs of a path: one for each step after the first.
pub fn legs(path: &Path) -> Vec<Leg> {
    path.steps
        .windows(2)
        .map(|w| Leg {
            from: w[0].pose,
            to: w[1].pose,
            feed: match w[1].motion {
                Motion::Cut { feed, .. } => Some(feed),
                Motion::Reposition => None,
            },
        })
        .collect()
}

/// Measure the old legs and the new legs against each other.
pub fn compare(old: &[Leg], new: &[Leg]) -> Difference {
    let old_cuts = Cuts::of(old);
    let new_cuts = Cuts::of(new);
    Difference {
        old: old_cuts.stray_from(&new_cuts),
        new: new_cuts.stray_from(&old_cuts),
    }
}

/// One side's cutting legs, with a grid over them.
struct Cuts {
    legs: Vec<Leg>,
    cells: HashMap<[i64; 3], Vec<usize>>,
}

fn cell(p: P3) -> [i64; 3] {
    [
        (p.x / CELL).floor() as i64,
        (p.y / CELL).floor() as i64,
        (p.z / CELL).floor() as i64,
    ]
}

/// The pose a fraction `t` of the way along a leg.
fn along(leg: &Leg, t: f64) -> Pose {
    let axis = leg.from.axis + (leg.to.axis - leg.from.axis) * t;
    Pose {
        tip: leg.from.tip + (leg.to.tip - leg.from.tip) * t,
        axis: axis.unit().unwrap_or(leg.from.axis),
    }
}

/// The angle between two unit vectors, in degrees.
fn turn(a: V3, b: V3) -> f64 {
    a.dot(b).clamp(-1.0, 1.0).pacos().to_degrees()
}

impl Cuts {
    fn of(legs: &[Leg]) -> Cuts {
        let legs: Vec<Leg> = legs.iter().filter(|l| l.feed.is_some()).copied().collect();
        let mut cells: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (i, leg) in legs.iter().enumerate() {
            // A leg is entered piece by piece, each no longer than a cell,
            // into every cell its piece's box touches. So every cell the
            // leg passes through holds it.
            let pieces = (leg.length() / CELL).ceil().max(1.0) as usize;
            for k in 0..pieces {
                let a = cell(along(leg, k as f64 / pieces as f64).tip);
                let b = cell(along(leg, (k + 1) as f64 / pieces as f64).tip);
                for x in a[0].min(b[0])..=a[0].max(b[0]) {
                    for y in a[1].min(b[1])..=a[1].max(b[1]) {
                        for z in a[2].min(b[2])..=a[2].max(b[2]) {
                            let held = cells.entry([x, y, z]).or_default();
                            if held.last() != Some(&i) {
                                held.push(i);
                            }
                        }
                    }
                }
            }
        }
        Cuts { legs, cells }
    }

    /// The distance from a pose's tip to one leg, and the turn between
    /// the pose's axis and the leg's axis at that nearest point.
    fn to_leg(&self, i: usize, p: Pose) -> (f64, f64) {
        let leg = &self.legs[i];
        let ab = leg.to.tip - leg.from.tip;
        let len2 = ab.dot(ab);
        let t = if len2 > 0.0 {
            ((p.tip - leg.from.tip).dot(ab) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let near = along(leg, t);
        ((p.tip - near.tip).length(), turn(p.axis, near.axis))
    }

    /// The distance from a pose to the nearest cut, and the turn there.
    /// `None` when there are no cuts.
    fn nearest(&self, p: Pose) -> Option<(f64, f64)> {
        if self.legs.is_empty() {
            return None;
        }
        let home = cell(p.tip);
        let mut best = (f64::INFINITY, 0.0);
        for ring in 0..=RINGS {
            for dx in -ring..=ring {
                for dy in -ring..=ring {
                    for dz in -ring..=ring {
                        if dx.abs().max(dy.abs()).max(dz.abs()) != ring {
                            continue;
                        }
                        let Some(held) =
                            self.cells.get(&[home[0] + dx, home[1] + dy, home[2] + dz])
                        else {
                            continue;
                        };
                        for &i in held {
                            let found = self.to_leg(i, p);
                            if found.0 < best.0 {
                                best = found;
                            }
                        }
                    }
                }
            }
            // Anything in a ring not yet searched is at least this far
            // away, so a nearer find cannot be beaten.
            if best.0 <= ring as f64 * CELL {
                return Some(best);
            }
        }
        for i in 0..self.legs.len() {
            let found = self.to_leg(i, p);
            if found.0 < best.0 {
                best = found;
            }
        }
        Some(best)
    }

    /// The worst these cuts stray from the other side's. `None` when
    /// there are no cuts here.
    fn stray_from(&self, other: &Cuts) -> Option<Stray> {
        let mut worst: Option<Stray> = None;
        for leg in &self.legs {
            let n = (leg.length() / SPACING).ceil().max(1.0) as usize;
            for k in 0..=n {
                let p = along(leg, k as f64 / n as f64);
                let (distance, turn) = other.nearest(p).unwrap_or((f64::INFINITY, 0.0));
                match &mut worst {
                    None => {
                        worst = Some(Stray {
                            distance,
                            at: p.tip,
                            turn,
                        })
                    }
                    Some(w) => {
                        if distance > w.distance {
                            w.distance = distance;
                            w.at = p.tip;
                        }
                        w.turn = w.turn.max(turn);
                    }
                }
            }
        }
        worst
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_path::{Contact, SetupId, Step, ToolId};

    fn pose(x: f64, y: f64, z: f64) -> Pose {
        Pose {
            tip: P3::new(x, y, z),
            axis: V3::Z,
        }
    }

    fn cut(a: [f64; 3], b: [f64; 3]) -> Leg {
        Leg {
            from: pose(a[0], a[1], a[2]),
            to: pose(b[0], b[1], b[2]),
            feed: Some(100.0),
        }
    }

    fn travel(a: [f64; 3], b: [f64; 3]) -> Leg {
        Leg {
            feed: None,
            ..cut(a, b)
        }
    }

    /// A square pass at one depth, as four legs.
    fn square(depth: f64) -> Vec<Leg> {
        let c = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]];
        (0..4)
            .map(|i| {
                let (a, b) = (c[i], c[(i + 1) % 4]);
                cut([a[0], a[1], depth], [b[0], b[1], depth])
            })
            .collect()
    }

    #[test]
    fn a_program_agrees_with_itself() {
        let d = compare(&square(-2.0), &square(-2.0));
        assert!(d.agrees());
        assert_eq!(d.old.unwrap().distance, 0.0);
        assert_eq!(d.new.unwrap().distance, 0.0);
    }

    #[test]
    fn the_same_cut_in_other_pieces_and_another_order_agrees() {
        let mut pieces = Vec::new();
        for leg in square(-2.0).iter().rev() {
            for k in 0..7 {
                let a = along(leg, k as f64 / 7.0).tip;
                let b = along(leg, (k + 1) as f64 / 7.0).tip;
                // Each piece runs backwards as well.
                pieces.push(cut([b.x, b.y, b.z], [a.x, a.y, a.z]));
            }
        }
        let d = compare(&square(-2.0), &pieces);
        assert!(d.agrees(), "{d:?}");
        assert!(d.old.unwrap().distance < 1e-9);
    }

    #[test]
    fn a_shifted_cut_is_reported_by_how_far_it_shifted() {
        let d = compare(&square(-2.0), &square(-2.3));
        assert!(!d.agrees());
        assert!((d.old.unwrap().distance - 0.3).abs() < 1e-9);
        assert!((d.new.unwrap().distance - 0.3).abs() < 1e-9);
    }

    #[test]
    fn a_pass_only_one_side_makes_is_laid_to_that_side() {
        let mut new = square(-2.0);
        new.push(cut([10.0, 10.0, -2.0], [30.0, 10.0, -2.0]));
        let d = compare(&square(-2.0), &new);
        assert!(!d.agrees());
        assert!(d.old.unwrap().distance < 1e-9);
        let extra = d.new.unwrap();
        assert!((extra.distance - 10.0).abs() < 1e-9, "{extra:?}");
        assert_eq!((extra.at.y, extra.at.z), (10.0, -2.0));
    }

    #[test]
    fn repositions_are_not_compared() {
        let mut old = square(-2.0);
        old.push(travel([0.0, 0.0, -2.0], [0.0, 0.0, 50.0]));
        let mut new = square(-2.0);
        new.insert(0, travel([200.0, 200.0, 5.0], [0.0, 0.0, -2.0]));
        assert!(compare(&old, &new).agrees());
    }

    #[test]
    fn a_side_that_cuts_nothing_is_infinitely_far() {
        let none = [travel([0.0, 0.0, 5.0], [9.0, 0.0, 5.0])];
        let d = compare(&square(-2.0), &none);
        assert_eq!(d.new, None);
        assert_eq!(d.old.unwrap().distance, f64::INFINITY);
        assert!(!d.agrees());
        let both = compare(&none, &none);
        assert_eq!((both.old, both.new), (None, None));
        assert!(both.agrees());
    }

    #[test]
    fn cuts_far_beyond_the_grids_reach_are_still_measured() {
        let far: Vec<Leg> = square(-2.0)
            .iter()
            .map(|l| {
                cut(
                    [l.from.tip.x + 500.0, l.from.tip.y, -2.0],
                    [l.to.tip.x + 500.0, l.to.tip.y, -2.0],
                )
            })
            .collect();
        let d = compare(&square(-2.0), &far);
        // The nearest corner of the far square is 460 from this one's.
        assert!((d.old.unwrap().distance - 500.0).abs() < 1e-9);
        assert!((d.new.unwrap().distance - 500.0).abs() < 1e-9);
    }

    #[test]
    fn the_same_line_cut_with_the_tool_leaning_is_reported_as_a_turn() {
        let lean = V3::new(0.0, 0.6, 0.8);
        let mut leaning = cut([0.0, 0.0, 0.0], [20.0, 0.0, 0.0]);
        leaning.from.axis = lean;
        leaning.to.axis = lean;
        let d = compare(&[cut([0.0, 0.0, 0.0], [20.0, 0.0, 0.0])], &[leaning]);
        let stray = d.new.unwrap();
        assert!(stray.distance < 1e-9);
        assert!((stray.turn - 0.6_f64.pasin().to_degrees()).abs() < 1e-6);
        assert!(!d.agrees());
    }

    #[test]
    fn a_paths_legs_take_the_motion_that_arrives() {
        let step = |x: f64, motion| Step {
            pose: pose(x, 0.0, 0.0),
            motion,
        };
        let path = Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps: vec![
                step(0.0, Motion::Reposition),
                step(
                    5.0,
                    Motion::Cut {
                        contact: Contact::Face,
                        feed: 250.0,
                    },
                ),
                step(9.0, Motion::Reposition),
            ],
        };
        let legs = legs(&path);
        assert_eq!(legs.len(), 2);
        assert_eq!((legs[0].feed, legs[1].feed), (Some(250.0), None));
        assert_eq!(legs[1].from.tip.x, 5.0);
    }
}
