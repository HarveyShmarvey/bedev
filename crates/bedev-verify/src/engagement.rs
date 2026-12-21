//! How much of the tool is in the cut.
//!
//! Engagement is read from what the tool removes. The path's sweeps are
//! taken in order, a short stretch of travel at a time, and the cells of
//! material each stretch is the first to reach are measured in the tool's
//! own frame: along its axis and across its travel.

use std::fmt;

use bedev_math::{P3, V3};
use bedev_path::{Motion, Path, Pose, Step};
use bedev_stock::{Stock, StockError};
use bedev_tool::Silhouette;

use crate::reached::Reached;
use crate::VerifyError;

/// The longest piece of travel, in cells, whose sweep is taken in at
/// once.
const PIECE_CELLS: f64 = 8.0;

/// The travel, in cells, a stretch is measured over once it has it.
const STRETCH_CELLS: f64 = 4.0;

/// The most pieces a step is taken in.
const MAX_PIECES: f64 = 4096.0;

/// The cosine of the most a stretch's travel may turn from where it
/// began: fifteen degrees.
const STRAIGHT: f64 = 0.965_925_826_289_068_3;

/// The greatest of something over a path, and the step it happens on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Worst {
    /// The step of the path, from zero.
    pub step: usize,
    /// How much, in millimetres.
    pub amount: f64,
}

/// How much of the tool a path puts in the cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Engagement {
    /// The greatest depth of material the tool met along its axis. `None`
    /// when no cut of the path met material.
    pub axial: Option<Worst>,
    /// The greatest width of material the tool met across its travel:
    /// the band of its diameter that cut. On a move along the tool axis
    /// it is the diameter of the circle about the axis that holds what
    /// was met.
    pub radial: Option<Worst>,
    /// How far up the tool its flutes go, where the tool states it: the
    /// most `axial` can be. Material met above the flutes is not
    /// engagement; [`crate::check_body`] finds it.
    pub flute_length: Option<f64>,
}

/// Says how deep and how wide the tool was in the cut at most, each with
/// its step counted from zero, and how long its flutes are where the tool
/// states it; or that no cut met material.
impl fmt::Display for Engagement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Some(axial), Some(radial)) = (self.axial, self.radial) else {
            return write!(f, "no cut meets material");
        };
        write!(
            f,
            "the tool is at most {:.3} mm deep in the cut, at step {}, and {:.3} mm wide, at step {}",
            axial.amount, axial.step, radial.amount, radial.step
        )?;
        match self.flute_length {
            Some(length) => write!(f, ", with flutes {length:.3} mm long"),
            None => Ok(()),
        }
    }
}

/// How much of `tool` each cut of `path` puts in material, against
/// `before`, the stock as it is when the path begins, less what the
/// path's own earlier steps removed.
///
/// A tool states no limit on either amount, so none is compared: the
/// amounts are reported, with the flute length when it is stated.
///
/// Each step is taken in pieces of at most eight cells of travel, and
/// the cells of material whose centres a piece is the first to reach are
/// what it met. Pieces that follow one another are measured together as
/// one stretch, until they have four cells of travel, a reposition comes,
/// or the travel has turned fifteen degrees from where the stretch began.
/// A stretch is measured in the frame of its first pose: the span of the
/// cells' heights along the tool axis, less the stretch's own rise, and
/// the span of their places across its travel. Each span is taken
/// between cell centres and one cell is added, a centre standing for its
/// cell, and neither amount is given as more than the tool has: its flute
/// length and its cutting diameter.
///
/// So an amount may read up to one cell more than is there, and up to two
/// and a half cells less; material thinner than two cells in any
/// direction may read as less than that, or not at all; and what is met
/// at one moment of a stretch and what is met at another are measured as
/// one. A stretch belongs to the step it begins in. The first step has
/// no move and is not measured. A stretch that turns the tool axis is
/// measured along the axis it began with.
pub fn engagement(
    before: &Stock,
    tool: &Silhouette,
    path: &Path,
) -> Result<Engagement, VerifyError> {
    // The path as it is must be one the stock can cut.
    before
        .cutting_sweeps(tool, path)
        .map_err(VerifyError::Stock)?;
    let cell = before.cell();
    let (pieces, owners) = in_pieces(path, PIECE_CELLS * cell);
    let mut reached = Reached::new(before, tool, &pieces).map_err(|e| match e {
        VerifyError::Stock(StockError::Pose { step }) => {
            VerifyError::Stock(StockError::Pose { step: owners[step] })
        }
        VerifyError::Stock(StockError::TurnTooCoarse { step }) => {
            VerifyError::Stock(StockError::TurnTooCoarse { step: owners[step] })
        }
        other => other,
    })?;

    let limits = Limits {
        cell,
        flute_length: tool.cutting_top(),
        diameter: 2.0 * cutting_radius(tool),
    };
    let mut found = Engagement {
        axial: None,
        radial: None,
        flute_length: limits.flute_length,
    };
    let mut close = |stretch: Option<Stretch>| {
        let Some(stretch) = stretch else { return };
        let Some((axial, radial)) = stretch.measure(&limits) else {
            return;
        };
        let keep = |worst: &mut Option<Worst>, amount: f64| {
            if worst.is_none_or(|w| amount > w.amount) {
                *worst = Some(Worst {
                    step: stretch.step,
                    amount,
                });
            }
        };
        keep(&mut found.axial, axial);
        keep(&mut found.radial, radial);
    };

    let mut open: Option<Stretch> = None;
    for (k, piece) in pieces.steps.iter().enumerate() {
        let first = reached.next();
        let cut = matches!(piece.motion, Motion::Cut { .. });
        let from = pieces.steps[k.saturating_sub(1)].pose;
        let travel = piece.pose.tip - from.tip;
        let Some(dir) = travel.unit().filter(|_| k > 0 && cut) else {
            // A reposition, or no move at all: what it reached is not
            // engagement, and the stretch before it ends.
            close(open.take());
            continue;
        };
        if open.as_ref().is_some_and(|s| s.dir.dot(dir) < STRAIGHT) {
            close(open.take());
        }
        let stretch = open.get_or_insert(Stretch {
            step: owners[k],
            from,
            to: from.tip,
            dir,
            travel: 0.0,
            cells: Vec::new(),
        });
        stretch.to = piece.pose.tip;
        stretch.travel += travel.length();
        stretch.cells.extend(first);
        if stretch.travel >= STRETCH_CELLS * cell {
            close(open.take());
        }
    }
    close(open.take());
    Ok(found)
}

/// What an amount cannot exceed, and the size of a cell.
struct Limits {
    cell: f64,
    flute_length: Option<f64>,
    diameter: f64,
}

/// A short run of cutting travel, and the cells it was the first to
/// reach.
struct Stretch {
    /// The step of the path it begins in.
    step: usize,
    /// The pose it begins at.
    from: Pose,
    /// Where the tip is at its end.
    to: P3,
    /// The way its first piece travels.
    dir: V3,
    travel: f64,
    cells: Vec<P3>,
}

impl Stretch {
    /// The axial and the radial amount of what the stretch met. `None`
    /// when it met nothing.
    fn measure(&self, limits: &Limits) -> Option<(f64, f64)> {
        if self.cells.is_empty() {
            return None;
        }
        let axis = self.from.axis;
        let net = self.to - self.from.tip;
        let rise = net.dot(axis);
        let run = net - axis * rise;
        let span = |of: &dyn Fn(V3) -> f64| {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for &c in &self.cells {
                let x = of(c - self.from.tip);
                (lo, hi) = (lo.min(x), hi.max(x));
            }
            hi - lo
        };
        let axial = (span(&|d| d.dot(axis)) - rise.abs()).max(0.0) + limits.cell;
        let axial = limits.flute_length.map_or(axial, |most| axial.min(most));
        let across = run
            .unit()
            .filter(|_| run.length() > 0.5 * limits.cell)
            .map(|along| axis.cross(along));
        let radial = match across {
            Some(across) => span(&|d| d.dot(across)),
            // Along the axis there is no side to measure from: twice the
            // farthest from the axis that anything was met.
            None => {
                let off = |d: V3| (d - axis * d.dot(axis)).length();
                2.0 * self
                    .cells
                    .iter()
                    .map(|&c| off(c - self.from.tip))
                    .fold(0.0, f64::max)
            }
        };
        Some((axial, (radial + limits.cell).min(limits.diameter)))
    }
}

/// The widest the cutting part of a tool gets.
fn cutting_radius(tool: &Silhouette) -> f64 {
    match tool {
        Silhouette::Flat { r, .. }
        | Silhouette::Cornered { r, .. }
        | Silhouette::Ball { r, .. }
        | Silhouette::Pointed { r, .. } => *r,
        Silhouette::Profile { pts, .. }
        | Silhouette::Rounder { pts, .. }
        | Silhouette::Chamfer { pts, .. } => pts.iter().map(|p| p.r).fold(0.0, f64::max),
    }
}

/// `path` with every step taken in pieces no longer than `longest`, and
/// for each piece the step of `path` it is a piece of. The tip goes
/// straight and the axis turns along its arc, as a path's steps do.
fn in_pieces(path: &Path, longest: f64) -> (Path, Vec<usize>) {
    let mut steps: Vec<Step> = Vec::with_capacity(path.steps.len());
    let mut owners = Vec::with_capacity(path.steps.len());
    for (i, step) in path.steps.iter().enumerate() {
        let from = path.steps[i.saturating_sub(1)].pose;
        let travel = step.pose.tip - from.tip;
        let pieces = (travel.length() / longest).ceil();
        let pieces = if pieces.is_finite() {
            pieces.clamp(1.0, MAX_PIECES) as usize
        } else {
            1
        };
        for k in 1..pieces {
            let t = k as f64 / pieces as f64;
            let between = from.axis * (1.0 - t) + step.pose.axis * t;
            steps.push(Step {
                pose: Pose {
                    tip: from.tip + travel * t,
                    axis: between.unit().unwrap_or(from.axis),
                },
                motion: step.motion,
            });
            owners.push(i);
        }
        steps.push(*step);
        owners.push(i);
    }
    let pieces = Path {
        setup: path.setup,
        tool: path.tool,
        steps,
    };
    (pieces, owners)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;
    use bedev_tool::{Kind, Tool};

    /// Whether an amount is what it should be, as nearly as cells tell.
    fn about(found: Option<Worst>, step: usize, amount: f64) -> bool {
        found.is_some_and(|w| {
            w.step == step && w.amount <= amount + 0.5 && w.amount >= amount - 1.25
        })
    }

    #[test]
    fn what_a_path_put_in_the_cut_is_said_in_one_line() {
        let worst = |step, amount| Some(Worst { step, amount });
        let mut found = Engagement {
            axial: worst(3, 2.0),
            radial: worst(1, 6.12345),
            flute_length: None,
        };
        assert_eq!(
            found.to_string(),
            "the tool is at most 2.000 mm deep in the cut, at step 3, and 6.123 mm wide, at step 1"
        );
        found.flute_length = Some(22.0);
        assert!(found.to_string().ends_with(", with flutes 22.000 mm long"));
        found.axial = None;
        assert_eq!(found.to_string(), "no cut meets material");
    }

    #[test]
    fn a_slot_is_cut_with_the_whole_diameter_and_as_deep_as_what_stood() {
        let bench = Bench::new(20.0);
        // Five below the blank's top, from air to air.
        let slot = bench.cuts(&[(-26.0, 0.0, -3.0), (26.0, 0.0, -3.0)]);
        let found = engagement(&bench.stock, &bench.rod(6.0), &slot).expect("engagement");
        assert!(about(found.radial, 1, 6.0), "{found:?}");
        assert!(about(found.axial, 1, 5.0), "{found:?}");
        assert_eq!(found.flute_length, None);
        // Never more than the tool is wide.
        assert!(found.radial.is_some_and(|w| w.amount <= 6.0));
    }

    #[test]
    fn a_pass_beside_a_slot_is_cut_with_its_stepover() {
        let bench = Bench::new(20.0);
        let slot = bench.cuts(&[(-26.0, 0.0, -3.0), (26.0, 0.0, -3.0)]);
        let tool = bench.rod(6.0);
        let cut = bench.stock.cut(&tool, &slot).expect("cut");
        for over in [2.0, 4.0] {
            let beside = bench.cuts(&[(26.0, over, -3.0), (-26.0, over, -3.0)]);
            let found = engagement(&cut, &tool, &beside).expect("engagement");
            assert!(about(found.radial, 1, over), "{over}: {found:?}");
            assert!(about(found.axial, 1, 5.0), "{over}: {found:?}");
        }
        // The same slot again meets nothing.
        let found = engagement(&cut, &tool, &slot).expect("engagement");
        assert_eq!((found.axial, found.radial), (None, None));
    }

    #[test]
    fn a_pass_in_air_and_a_reposition_through_material_engage_nothing() {
        let bench = Bench::new(20.0);
        let tool = bench.rod(6.0);
        let over = bench.cuts(&[(-26.0, 0.0, 6.0), (26.0, 0.0, 6.0)]);
        let found = engagement(&bench.stock, &tool, &over).expect("engagement");
        assert_eq!((found.axial, found.radial), (None, None));
        let mut through = bench.cuts(&[(-26.0, 0.0, -3.0), (26.0, 0.0, -3.0)]);
        through.steps[1].motion = Motion::Reposition;
        let found = engagement(&bench.stock, &tool, &through).expect("engagement");
        assert_eq!((found.axial, found.radial), (None, None));
    }

    #[test]
    fn the_worst_is_the_deepest_pass_and_the_flutes_bound_it() {
        let bench = Bench::new(20.0);
        let fluted = Silhouette::of(&Tool {
            flute_len: Some(4.0),
            ..Tool::new(Kind::Endmill, 6.0)
        });
        // One deep, across, three deep and back beside it, then five
        // deep: more than the flutes are long.
        let path = bench.cuts(&[
            (-26.0, -9.0, 1.0),
            (26.0, -9.0, 1.0),
            (26.0, 0.0, -1.0),
            (-26.0, 0.0, -1.0),
            (-26.0, 9.0, -3.0),
            (26.0, 9.0, -3.0),
        ]);
        let found = engagement(&bench.stock, &fluted, &path).expect("engagement");
        assert_eq!(found.flute_length, Some(4.0));
        assert!(about(found.axial, 5, 4.0), "{found:?}");
        assert!(found.axial.is_some_and(|w| w.amount <= 4.0));
        let shallow = Path {
            steps: path.steps[..4].to_vec(),
            ..path
        };
        let found = engagement(&bench.stock, &fluted, &shallow).expect("engagement");
        assert!(about(found.axial, 3, 3.0), "{found:?}");
    }

    #[test]
    fn a_plunge_meets_material_with_its_whole_end() {
        let bench = Bench::new(20.0);
        let plunge = bench.cuts(&[(0.0, 0.0, 6.0), (0.0, 0.0, -3.0)]);
        let found = engagement(&bench.stock, &bench.rod(6.0), &plunge).expect("engagement");
        assert!(about(found.radial, 1, 6.0), "{found:?}");
        // The end of a flat tool meets material at one height.
        assert!(found.axial.is_some_and(|w| w.amount <= 1.0), "{found:?}");
    }

    #[test]
    fn a_path_the_stock_cannot_cut_is_refused_by_its_own_step() {
        let bench = Bench::new(20.0);
        let mut path = bench.cuts(&[(-26.0, 0.0, -3.0), (26.0, 0.0, -3.0), (26.0, 9.0, -3.0)]);
        path.steps[2].pose.axis = V3::new(0.0, 0.0, 2.0);
        assert_eq!(
            engagement(&bench.stock, &bench.rod(6.0), &path).err(),
            Some(VerifyError::Stock(StockError::Pose { step: 2 }))
        );
    }
}
