//! The stock part of the way through a run, and where the tool is between
//! two poses of a path.

use bedev_math::{Portable as _, V3};
use bedev_path::{Motion, Path, Pose, Step};
use bedev_stock::{Stock, StockError};
use bedev_tool::{Silhouette, Tool};

/// The pose a share of the way through the move from one pose of a path to
/// the next, as a path says a tool moves: its tip along the straight line
/// between the two tips, and its axis along the shortest arc between the
/// two axes. Between two axes that are opposite there is no shortest arc,
/// and the first stands until the move is done.
pub fn between(from: &Pose, to: &Pose, share: f64) -> Pose {
    Pose {
        tip: from.tip + (to.tip - from.tip) * share,
        axis: arc(from.axis, to.axis, share),
    }
}

/// The direction a share of the way along the shortest arc from one
/// direction to another, both of length one.
fn arc(from: V3, to: V3, share: f64) -> V3 {
    let cos = from.dot(to).clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).sqrt();
    if sin < 1e-9 {
        return if share < 1.0 { from } else { to };
    }
    let angle = cos.pacos();
    let (a, b) = (
        ((1.0 - share) * angle).psin() / sin,
        (share * angle).psin() / sin,
    );
    (from * a + to * b).unit().unwrap_or(to)
}

/// Where the tool is once it has gone through `steps` steps of a path, the
/// last of them in part. `steps` is at least one and no more than the
/// path has.
fn after(path: &Path, steps: f64) -> Pose {
    let whole = steps.floor();
    let last = &path.steps[whole as usize - 1].pose;
    match path.steps.get(whole as usize) {
        Some(next) if steps > whole => between(last, &next.pose, steps - whole),
        _ => *last,
    }
}

/// The stock once `tool` has gone through the first `steps` steps of
/// `path`. `earlier` is the stock after the first `done` of them: with
/// none done, the stock the run before left, or the blank. What the
/// earlier stock holds that the later steps do not reach is shared with it
/// and not copied, as [`Stock::cut`] shares it.
///
/// A count of steps may end in a share of one: two and a half is the
/// first two steps and half of the move that arrives at the third, as
/// [`between`] says the tool makes it. Nothing arrives at the first step,
/// so any share of it is all of it.
///
/// More steps than the path has are all of them, and no more steps than
/// are done leave the earlier stock as it is. After every step the stock
/// is, to within what a cell holds, the one [`crate::Planned::after`]
/// gives; it is not the same value, since it was cut in more than one go.
pub fn through(
    tool: &Tool,
    path: &Path,
    earlier: &Stock,
    done: f64,
    steps: f64,
) -> Result<Stock, StockError> {
    let count = path.steps.len();
    let steps = steps.min(count as f64);
    // The comparison is false of a count that is no number, too.
    let more = steps > done && steps > 0.0;
    if !more {
        return Ok(earlier.clone());
    }
    let steps = steps.max(1.0);
    let mut rest = Vec::new();
    if done >= 1.0 {
        // Where the tool stands to begin with. It has cut there already,
        // and cuts nothing more by standing.
        rest.push(Step {
            pose: after(path, done.min(count as f64)),
            motion: Motion::Reposition,
        });
    }
    let (begun, whole) = (done.max(0.0).floor() as usize, steps.floor() as usize);
    rest.extend_from_slice(&path.steps[begun.min(whole)..whole]);
    if let Some(next) = path.steps.get(whole).filter(|_| steps > whole as f64) {
        rest.push(Step {
            pose: after(path, steps),
            motion: next.motion,
        });
    }
    let rest = Path {
        setup: path.setup,
        tool: path.tool,
        steps: rest,
    };
    earlier.cut(&Silhouette::of(tool), &rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;
    use bedev_math::P3;

    #[test]
    fn between_two_poses_the_tip_is_on_the_line_and_the_axis_on_the_shortest_arc() {
        let lean = V3::new(0.0, -0.6, 0.8);
        let from = Pose {
            tip: P3::new(0.0, 0.0, 10.0),
            axis: V3::Z,
        };
        let to = Pose {
            tip: P3::new(10.0, 4.0, 0.0),
            axis: lean,
        };
        assert_eq!(between(&from, &to, 0.0), from);
        assert_eq!(between(&from, &to, 1.0), to);
        let quarter = between(&from, &to, 0.25);
        assert!((quarter.tip - P3::new(2.5, 1.0, 7.5)).length() < 1e-12);

        // The axis is of length one, in the plane of the two it is
        // between, and has turned its share of the angle between them.
        let whole = V3::Z.dot(lean).acos();
        for share in [0.1, 0.25, 0.5, 0.9] {
            let axis = between(&from, &to, share).axis;
            assert!((axis.length() - 1.0).abs() < 1e-12);
            assert!(axis.dot(V3::Z.cross(lean)).abs() < 1e-12);
            assert!((V3::Z.dot(axis).acos() - whole * share).abs() < 1e-9);
            assert!((axis.dot(lean).acos() - whole * (1.0 - share)).abs() < 1e-9);
        }
        // The long way round is never taken: an axis that turns through
        // nearly half a circle passes the direction halfway between.
        let far = V3::new(0.0, 0.6, -0.8);
        let half = arc(lean, V3::new(0.6, 0.0, 0.8), 0.5);
        assert!(half.dot(lean) > 0.0 && half.x > 0.0);
        // Two axes that are one stay it, and opposite ones stand.
        assert_eq!(arc(lean, lean, 0.4), lean);
        assert_eq!(arc(lean, far, 0.4), lean);
        assert_eq!(arc(lean, far, 1.0), far);
    }

    const TEXT: &str = "units mm
stock Box(w=40, l=30, h=10, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Low(origin=0 0 -4, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Low
    0 0
    40 0
    40 30
    0 30
)
surface Top Region(loop=Rim)
run Face(setup=Top, tool=T1, on=Top, stepover=6.0, stepdown=2,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    /// The centres of cells spread through the stock's cube.
    fn samples(stock: &Stock) -> Vec<P3> {
        let cells = stock.cells();
        let mut at = Vec::new();
        for i in (0..cells).step_by(5) {
            for j in (0..cells).step_by(5) {
                for k in (0..cells).step_by(3) {
                    at.push(stock.cell_centre(i, j, k));
                }
            }
        }
        at
    }

    #[test]
    fn the_stock_through_a_run_opens_from_the_stock_before_to_the_stock_after() {
        let project = Project::read(TEXT).unwrap();
        let before = project.stock().unwrap();
        let planned = project.plan().unwrap();
        let (tool, path) = (&project.tools[0].tool, &planned[0].path);
        let count = path.steps.len() as f64;
        let at = samples(&before);
        let near = 1.5 * before.cell() as f32;

        // No step cuts nothing.
        let none = through(tool, path, &before, 0.0, 0.0).unwrap();
        assert!(at.iter().all(|p| none.value(*p) == before.value(*p)));

        // Rung by rung, each cut from the one before, no place gains
        // material, whether a rung ends at a step or part of the way
        // through a move.
        let half = (count / 2.0).floor() + 0.5;
        let rungs = [0.4, 1.0, 2.5, 3.0, half, count];
        let (mut earlier, mut done) = (before.clone(), 0.0);
        let mut cut = Vec::new();
        for steps in rungs {
            let later = through(tool, path, &earlier, done, steps).unwrap();
            let mut less = 0;
            for p in &at {
                // A value is the distance to the surface, less inside the
                // material, so one that never falls is material never
                // gained.
                assert!(later.value(*p) >= earlier.value(*p), "{steps} {p:?}");
                less += usize::from(later.value(*p) > earlier.value(*p));
            }
            cut.push(less);
            (earlier, done) = (later, steps);
            if steps == half {
                // Cut in one go from the stock before, it is the same
                // stock.
                let once = through(tool, path, &before, 0.0, steps).unwrap();
                for p in &at {
                    assert!((once.value(*p) - earlier.value(*p)).abs() <= near);
                }
            }
        }
        // Any share of the first step is the tool standing at it, and
        // half a move cuts something and leaves something for the rest.
        assert_eq!(cut[1], 0);
        assert!(cut[2] > 0 && cut[3] > 0, "{cut:?}");
        // Every step leaves what the whole run does.
        let after = &planned[0].after;
        for p in &at {
            assert!((earlier.value(*p) - after.value(*p)).abs() <= near, "{p:?}");
            assert_eq!(earlier.material_at(*p), after.material_at(*p), "{p:?}");
        }

        // More steps than there are is all of them, and no more than are
        // done is the earlier stock.
        let past = through(tool, path, &before, 0.0, count + 9.0).unwrap();
        assert!(at.iter().all(|p| past.value(*p) == earlier.value(*p)));
        for steps in [3.0, count, f64::NAN] {
            let back = through(tool, path, &earlier, count, steps).unwrap();
            assert!(at.iter().all(|p| back.value(*p) == earlier.value(*p)));
        }
    }
}
