//! Checks on a path: what it removes that it should not.
//!
//! A path is checked by cutting it through the stock and reading what
//! went. Nothing here knows how the path was planned, and nothing assumes
//! which way the tool stands.
//!
//! Three things are looked for:
//! - a gouge: material the finished part keeps was removed, deeper than a
//!   stated tolerance;
//! - a reposition through material: a move that is not a cut removed
//!   material, deeper than the same tolerance;
//! - growth: the stock holds material after the path where it held none
//!   before it.
//!
//! The stock's cells say where to look, one probe a cell, and the stock's
//! exact distance says what is there. So a finding is a true statement
//! about a point, to the tolerance and not to the cell, but a gouge
//! narrower than a cell can pass between two probes.
//!
//! Four more things are reported, each by its own function and none of
//! them a finding of the three above:
//! - [`air`]: how much of a path's cutting meets no material;
//! - [`leftover`]: what a stock holds that the finished part does not
//!   keep;
//! - [`engagement`]: how much of the tool each cut of a path puts in
//!   material;
//! - [`check_body`]: where the tool above its flutes, its neck, shank or
//!   holder, goes into material;
//! - [`check_fixtures`]: where any part of the tool goes into what holds
//!   the part.

mod air;
mod body;
mod engagement;
mod fixture;
mod leftover;
mod reached;
#[cfg(test)]
mod testing;

pub use air::{air, air_stretches, Air, AirStretch, AirStretches, Travel};
pub use body::{check_body, touch_stretches, BodyChecked, BodyPart, Touch, TouchStretch, Touched};
pub use engagement::{engagement, Engagement, Worst};
pub use fixture::{check_fixtures, Solid};
pub use leftover::{leftover, Leftover, Standing};

use std::collections::BTreeMap;
use std::fmt;

use bedev_math::{Said, P3, V3};
use bedev_path::{Motion, Path, Step};
use bedev_stock::{Stock, StockError};
use bedev_tool::Silhouette;

/// Air nearer to material than this is at the material.
const AT_MATERIAL: f64 = 1e-9;

/// How many times a probe is moved toward the depth it is wanted at.
const PROBE_MOVES: usize = 8;

/// More than what rounding puts into a distance from the part, in
/// millimetres.
const ASKED_SLACK: f64 = 1e-6;

/// How many stops the walk down a gouge makes at most.
const WALK_STOPS: usize = 10_000;

/// The finished part.
pub trait Target {
    /// The signed distance from `p` to the part's surface, negative
    /// inside the part. It may say the surface is nearer than it is, and
    /// never that it is farther.
    fn distance(&self, p: P3) -> f64;

    /// Whether the distance is known to change by no more than the
    /// distance moved. Then what it is at one point settles some points
    /// near it, which are not asked about.
    fn steady(&self) -> bool {
        false
    }
}

impl<F: Fn(P3) -> f64> Target for F {
    fn distance(&self, p: P3) -> f64 {
        self(p)
    }
}

/// Something a path did that it should not have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Finding {
    /// Material the finished part keeps was removed. `step` is the step
    /// of the path that removed it, from zero, `at` the deepest point
    /// found and `depth` how far inside the part that is.
    Gouge { step: usize, at: P3, depth: f64 },
    /// A reposition removed material. `at` is the deepest point found
    /// and `depth` how far inside the material it was.
    RepositionInMaterial { step: usize, at: P3, depth: f64 },
    /// The stock holds material after the path where it held none.
    Grew { at: P3 },
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = |p: &P3| format!("({:.3}, {:.3}, {:.3})", Said(p.x), Said(p.y), Said(p.z));
        match self {
            Finding::Gouge { step, at, depth } => write!(
                f,
                "step {step} cuts {depth:.3} mm into the finished part at {}",
                place(at),
                depth = Said(*depth)
            ),
            Finding::RepositionInMaterial { step, at, depth } => write!(
                f,
                "step {step} is a reposition and goes {depth:.3} mm into material at {}",
                place(at),
                depth = Said(*depth)
            ),
            Finding::Grew { at } => write!(f, "the stock gained material at {}", place(at)),
        }
    }
}

/// Why a path could not be checked.
#[derive(Debug, Clone, PartialEq)]
pub enum VerifyError {
    /// The tolerance is not a positive length.
    Tolerance,
    /// The path could not be cut through the stock.
    Stock(StockError),
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VerifyError::Tolerance => write!(f, "the tolerance must be a positive length"),
            VerifyError::Stock(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for VerifyError {}

/// A path that has been checked.
#[derive(Debug, Clone)]
pub struct Checked {
    /// The stock once the path has been cut.
    pub after: Stock,
    /// What was found, in the order of the path's steps. At most one
    /// gouge and one reposition through material for a step: the deepest.
    pub findings: Vec<Finding>,
}

/// Cuts `path` through `stock` with `tool` and reports what it should not
/// have done, measured against `target`. Nothing shallower than
/// `tolerance`, in millimetres, is reported.
pub fn check(
    target: &dyn Target,
    stock: &Stock,
    tool: &Silhouette,
    path: &Path,
    tolerance: f64,
) -> Result<Checked, VerifyError> {
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err(VerifyError::Tolerance);
    }
    let after = stock.cut(tool, path).map_err(VerifyError::Stock)?;
    let findings = check_cut(target, stock, &after, tool, path, tolerance)?;
    Ok(Checked { after, findings })
}

/// What [`check`] reports, for a path that has been cut already: `after`
/// is `before` with `path` cut through it by `tool`, and nothing else.
pub fn check_cut(
    target: &dyn Target,
    before: &Stock,
    after: &Stock,
    tool: &Silhouette,
    path: &Path,
    tolerance: f64,
) -> Result<Vec<Finding>, VerifyError> {
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err(VerifyError::Tolerance);
    }
    let mut findings = Vec::new();
    let (gouges, grew) = gouges(target, before, after, tolerance);
    let through = repositions_in_material(before, tool, path, tolerance)?;
    let mut by_step: BTreeMap<(usize, u8), Finding> = BTreeMap::new();
    for (step, (depth, at)) in gouges {
        by_step.insert((step, 0), Finding::Gouge { step, at, depth });
    }
    for (step, (depth, at)) in through {
        by_step.insert((step, 1), Finding::RepositionInMaterial { step, at, depth });
    }
    findings.extend(by_step.into_values());
    findings.extend(grew.map(|at| Finding::Grew { at }));
    Ok(findings)
}

/// The deepest of something found at each step: how deep, and where.
type Deepest = BTreeMap<usize, (f64, P3)>;

fn keep_deepest(found: &mut Deepest, step: usize, depth: f64, at: P3) {
    let entry = found.entry(step).or_insert((depth, at));
    if depth > entry.0 {
        *entry = (depth, at);
    }
}

/// The direction in which the target's distance falls fastest at `p`:
/// into the part. `None` where the distance does not change.
fn inward(target: &dyn Target, p: P3, h: f64) -> Option<V3> {
    let slope = |d: V3| target.distance(p + d * h) - target.distance(p + d * -h);
    (-V3::new(slope(V3::X), slope(V3::Y), slope(V3::Z))).unit()
}

/// The gouges between two stocks, the deepest for each step, and a place
/// where the later stock has material the earlier had not, if there is
/// one.
fn gouges(
    target: &dyn Target,
    before: &Stock,
    after: &Stock,
    tolerance: f64,
) -> (Deepest, Option<P3>) {
    let cell = before.cell();
    // A cell's centre is no farther than this from any point of it.
    let reach = cell * 0.75_f64.sqrt();
    // A probe is wanted a little deeper than the tolerance, so that it
    // is past it for certain.
    let margin = tolerance * 1e-3;
    let h = cell * 1e-3;
    let mut found = Deepest::new();
    let mut grew = None;
    let steady = target.steady();
    // The last centre the part was asked about, and what it said.
    let mut asked: Option<(P3, f64)> = None;
    after.rebuilt_since(before, &mut |centre, old, new| {
        if new < old && grew.is_none() {
            grew = Some(centre);
        }
        if let Some((there, said)) = asked.filter(|_| steady) {
            let moved = (centre - there).length() + ASKED_SLACK;
            // No point of this cell is inside the part.
            if said - moved >= reach {
                return;
            }
            // The centre is deeper than the tolerance, and was not
            // material or is not air.
            if said + moved <= -tolerance && (new <= 0.0 || old >= 0.0) {
                return;
            }
        }
        let mut t = target.distance(centre);
        asked = Some((centre, t));
        if t >= reach {
            // No point of this cell is inside the part.
            return;
        }
        let mut q = centre;
        if t > -tolerance {
            // Near the part's surface the cut may pass between cell
            // centres. Move from the centre to where the part is just
            // deeper than the tolerance.
            for _ in 0..PROBE_MOVES {
                let short = t + tolerance + margin;
                if short.abs() <= 0.5 * margin {
                    break;
                }
                let Some(dir) = inward(target, q, h) else {
                    return;
                };
                q = q + dir * short;
                t = target.distance(q);
            }
            if t > -tolerance {
                return;
            }
        }
        // Both fields change by no more than the distance moved, so the
        // stored values rule most probes out without the exact ones.
        let moved = (q - centre).length();
        if f64::from(new) + moved <= 0.0 || f64::from(old) - moved >= 0.0 {
            return;
        }
        if !(after.distance_at(q) > AT_MATERIAL && before.distance_at(q) < 0.0) {
            return;
        }
        // `q` is inside the part, was material and is air. The first
        // sweep to hold it is one of this path's, because it was material
        // when the path began.
        let Some((_, step)) = after.first_cut_at(q) else {
            return;
        };
        // Go on into the part until the cut ends, to find how deep it is.
        let (mut depth, mut at) = (-t, q);
        if let Some(dir) = inward(target, q, h) {
            let mut along = 0.0;
            for _ in 0..WALK_STOPS {
                let p = q + dir * along;
                let d = -target.distance(p);
                if d <= 0.0 {
                    break;
                }
                if d > depth {
                    (depth, at) = (d, p);
                }
                let air = after.distance_at(p);
                if air <= AT_MATERIAL {
                    break;
                }
                along += air;
            }
        }
        keep_deepest(&mut found, step, depth, at);
    });
    (found, grew)
}

fn is_reposition(step: &Step) -> bool {
    matches!(step.motion, Motion::Reposition)
}

/// The repositions of a path that remove material from the stock as it is
/// when each begins, the deepest place for each step.
fn repositions_in_material(
    stock: &Stock,
    tool: &Silhouette,
    path: &Path,
    tolerance: f64,
) -> Result<Deepest, VerifyError> {
    let part = |steps: &[Step]| Path {
        setup: path.setup,
        tool: path.tool,
        steps: steps.to_vec(),
    };
    let cut =
        |stock: &Stock, steps: &[Step]| stock.cut(tool, &part(steps)).map_err(VerifyError::Stock);
    let steps = &path.steps;
    let mut found = Deepest::new();
    let mut now = stock.clone();
    let mut start = 0;
    while start < steps.len() {
        // A run of steps that are all repositions or all cuts.
        let reposition = is_reposition(&steps[start]);
        let run = steps[start..]
            .iter()
            .take_while(|s| is_reposition(s) == reposition)
            .count();
        let end = start + run;
        // The run begins where the step before it ended.
        let first = start.saturating_sub(1);
        if !reposition {
            // No reposition goes through what the last cuts leave.
            if end == steps.len() {
                break;
            }
            now = cut(&now, &steps[first..end])?;
            start = end;
            continue;
        }
        // Where the tool already stands it has already cut, and that is
        // not the reposition's doing.
        let stood = if start > 0 {
            cut(&now, &steps[first..start])?
        } else {
            now
        };
        let next = cut(&stood, &steps[first..end])?;
        let mut removed = Vec::new();
        next.rebuilt_since(&stood, &mut |centre, old, new| {
            if new > 0.0 && f64::from(old) <= -tolerance {
                removed.push(centre);
            }
        });
        for centre in removed {
            // The first sweep to hold the centre is one of this run's,
            // because it was material when the run began.
            if let Some((_, k)) = next.first_cut_at(centre) {
                let depth = -stood.distance_at(centre);
                keep_deepest(&mut found, (first + k).max(start), depth, centre);
            }
        }
        now = next;
        start = end;
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_path::{Contact, Pose, SetupId, ToolId};
    use bedev_stock::Blank;
    use bedev_tool::{Kind, Tool};

    /// A frame that stands along nothing in particular: an origin, two
    /// directions across and the axis square to both.
    fn leaning() -> (P3, V3, V3, V3) {
        let u = V3::new(0.6, 0.8, 0.0);
        let w = V3::new(0.0, 0.6, 0.8);
        let v = w.cross(u).unit().expect("not parallel");
        let u = v.cross(u.cross(v)).unit().expect("square");
        (P3::new(3.0, -2.0, 7.0), u, v, u.cross(v))
    }

    /// A round blank about the frame's axis, 10 below its origin and 2
    /// above, and the part it is to become: everything below the origin.
    struct Case {
        origin: P3,
        u: V3,
        v: V3,
        axis: V3,
        stock: Stock,
        tool: Silhouette,
    }

    impl Case {
        fn new() -> Case {
            let (origin, u, v, axis) = leaning();
            let blank = Blank::Cylinder {
                base: origin + axis * -10.0,
                axis,
                radius: 20.0,
                height: 12.0,
            };
            Case {
                origin,
                u,
                v,
                axis,
                stock: Stock::new(blank, Some(0.5)).expect("stock"),
                tool: Silhouette::of(&Tool::new(Kind::Endmill, 6.0)),
            }
        }

        fn at(&self, a: f64, b: f64, h: f64) -> P3 {
            self.origin + self.u * a + self.v * b + self.axis * h
        }

        fn height(&self, p: P3) -> f64 {
            (p - self.origin).dot(self.axis)
        }

        /// The part: the blank below the plane through the origin, moved
        /// up by `raise`.
        fn check(&self, raise: f64, path: &Path) -> Vec<Finding> {
            let blank = self.stock.blank().clone();
            let target = move |p: P3| blank.distance(p).max(self.height(p) - raise);
            check(&target, &self.stock, &self.tool, path, 0.01)
                .expect("checked")
                .findings
        }

        fn step(&self, a: f64, b: f64, h: f64, cut: bool) -> Step {
            Step {
                pose: Pose {
                    tip: self.at(a, b, h),
                    axis: self.axis,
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

        /// Down from above the blank, across it at a height, and up.
        fn pass(&self, h: f64) -> Path {
            Path {
                setup: SetupId(0),
                tool: ToolId(1),
                steps: vec![
                    self.step(-10.0, 0.0, 6.0, false),
                    self.step(-10.0, 0.0, h, true),
                    self.step(10.0, 0.0, h, true),
                    self.step(10.0, 0.0, 6.0, false),
                ],
            }
        }
    }

    #[test]
    fn a_finding_never_says_a_coordinate_is_negative_nothing() {
        let finding = Finding::Gouge {
            step: 3,
            at: P3::new(-0.0, -4.0, -0.0001),
            depth: 0.25,
        };
        assert_eq!(
            finding.to_string(),
            "step 3 cuts 0.250 mm into the finished part at (0.000, -4.000, 0.000)"
        );
    }

    #[test]
    fn a_cut_to_the_part_and_no_deeper_finds_nothing() {
        let case = Case::new();
        assert_eq!(case.check(0.0, &case.pass(0.0)), vec![]);
        // Within the tolerance is not a finding either.
        assert_eq!(case.check(0.0, &case.pass(-0.005)), vec![]);
    }

    #[test]
    fn a_cut_past_the_part_is_a_gouge_as_deep_as_it_went() {
        let case = Case::new();
        // Far less than a cell, and more than one.
        for deep in [0.05, 1.3] {
            let found = case.check(0.0, &case.pass(-deep));
            assert!(!found.is_empty(), "{deep}");
            for f in &found {
                match f {
                    Finding::Gouge { step, at, depth } => {
                        assert!(*step == 1 || *step == 2, "{step}");
                        assert!((depth - deep).abs() < 1e-6, "{deep}: {depth}");
                        assert!((case.height(*at) + deep).abs() < 1e-6);
                    }
                    other => panic!("{other:?}"),
                }
            }
            assert!(found
                .iter()
                .any(|f| matches!(f, Finding::Gouge { step: 2, .. })));
        }
    }

    #[test]
    fn a_gouge_is_measured_from_the_part_and_not_from_the_stock() {
        let case = Case::new();
        // The same pass against a part that stands a millimetre higher.
        let found = case.check(1.0, &case.pass(0.0));
        assert!(found.iter().any(
            |f| matches!(f, Finding::Gouge { step: 2, depth, .. } if (depth - 1.0).abs() < 1e-6)
        ));
    }

    #[test]
    fn a_reposition_through_material_is_found_and_one_through_a_cut_is_not() {
        let case = Case::new();
        let mut path = case.pass(0.0);
        // Up and back over the slot just cut: through air.
        path.steps.push(case.step(-10.0, 0.0, 6.0, false));
        path.steps.push(case.step(-10.0, 0.0, 0.0, false));
        path.steps.push(case.step(10.0, 0.0, 0.0, false));
        assert_eq!(case.check(0.0, &path), vec![]);
        // Across beside the slot, a millimetre under the stock's top.
        path.steps.push(case.step(10.0, 0.0, 6.0, false));
        path.steps.push(case.step(10.0, 9.0, 6.0, false));
        path.steps.push(case.step(10.0, 9.0, 1.0, false));
        path.steps.push(case.step(-10.0, 9.0, 1.0, false));
        let found = case.check(0.0, &path);
        assert!(found.len() == 1 || found.len() == 2, "{found:?}");
        for f in &found {
            match f {
                Finding::RepositionInMaterial { step, at, depth } => {
                    assert!(*step == 9 || *step == 10, "{step}");
                    assert!(*depth > 0.01 && *depth < 1.0 + 1e-9, "{depth}");
                    assert!(case.height(*at) > 1.0);
                }
                other => panic!("{other:?}"),
            }
        }
        assert!(found
            .iter()
            .any(|f| matches!(f, Finding::RepositionInMaterial { step: 10, .. })));
    }

    #[test]
    fn a_path_that_starts_in_material_is_found_at_its_first_step() {
        let case = Case::new();
        let path = Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps: vec![case.step(0.0, 0.0, 1.0, false)],
        };
        let found = case.check(0.0, &path);
        assert!(
            matches!(found[..], [Finding::RepositionInMaterial { step: 0, .. }]),
            "{found:?}"
        );
    }

    #[test]
    fn what_cannot_be_checked_is_refused() {
        let case = Case::new();
        let target = |_: P3| 1.0;
        let with = |tolerance| check(&target, &case.stock, &case.tool, &case.pass(0.0), tolerance);
        assert_eq!(with(0.0).err(), Some(VerifyError::Tolerance));
        assert_eq!(with(f64::NAN).err(), Some(VerifyError::Tolerance));
        let mut path = case.pass(0.0);
        path.steps[2].pose.axis = V3::new(0.0, 0.0, 2.0);
        assert_eq!(
            check(&target, &case.stock, &case.tool, &path, 0.01).err(),
            Some(VerifyError::Stock(StockError::Pose { step: 2 }))
        );
    }

    #[test]
    fn a_stock_that_gained_material_is_found() {
        let case = Case::new();
        let cut = case.stock.cut(&case.tool, &case.pass(0.0)).expect("cut");
        let target = |_: P3| 1.0;
        // Read backwards, the cut is material appearing.
        let (found, grew) = gouges(&target, &cut, &case.stock, 0.01);
        assert!(found.is_empty() && grew.is_some());
        let (_, grew) = gouges(&target, &case.stock, &cut, 0.01);
        assert!(grew.is_none());
    }

    #[test]
    fn the_stock_given_back_is_the_path_cut_once() {
        let case = Case::new();
        let path = case.pass(0.0);
        let blank = case.stock.blank().clone();
        let target = move |p: P3| blank.distance(p);
        let checked = check(&target, &case.stock, &case.tool, &path, 0.01).expect("checked");
        let cut = case.stock.cut(&case.tool, &path).expect("cut");
        let mut differing = 0;
        assert!(checked
            .after
            .rebuilt_since(&cut, &mut |_, a, b| differing += usize::from(a != b)));
        assert_eq!(differing, 0);
    }
}
