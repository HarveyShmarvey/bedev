//! The core path type: tool poses with an axis, in a setup frame.
//!
//! This is the representation every stage after path generation reads.
//! G-code is produced from it at the very end and is never read back as
//! the source of truth.
//!
//! Rules this type enforces by shape:
//! - Every pose has a tool axis. A 3-axis path is one whose axes are all
//!   equal. There is no separate 3-axis type and no "Z level".
//! - Poses are in a setup frame, never in machine axes. Machine axes
//!   appear only inside `bedev-machine`.
//! - Arcs do not exist here. They are a compression `bedev-machine` may
//!   apply on output.
//! - A step is motion and nothing else. A wait is a [`Dwell`], said
//!   beside a path by the step it follows.
//! - A pose is where the tool's own axis is. A shift the machine may add
//!   to one side of a stretch of a path, by a length entered at the
//!   machine, is a [`Wear`], said beside the path and never in its poses.

use bedev_math::{Portable as _, P3, V3};

/// Where the tool is and how it is oriented.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Tool tip: the point on the tool axis at the cutting end.
    pub tip: P3,
    /// Unit vector from the tip toward the spindle.
    pub axis: V3,
}

/// Which part of the tool is meant to touch the target surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contact {
    /// The tip point, as with a ball tool on a scalloped surface.
    Tip,
    /// The end face.
    Face,
    /// The side of the tool.
    Flank,
}

/// What the move arriving at a pose is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    /// Removing material. `feed` is tip speed relative to the part, mm/min.
    Cut { contact: Contact, feed: f64 },
    /// Moving without cutting. Speed is the machine's business.
    Reposition,
}

/// One pose and the motion that arrives at it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub pose: Pose,
    pub motion: Motion,
}

/// A path: one tool, one setup, an ordered list of steps.
///
/// Between consecutive steps the tip moves in a straight line and the axis
/// turns along the shortest arc. Generators sample densely enough that this
/// stays within their stated tolerance.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub setup: SetupId,
    pub tool: ToolId,
    pub steps: Vec<Step>,
}

/// A wait in a path: once the move that arrives at a step is done, the
/// tool stays at that step's pose, the spindle turning, for a time.
///
/// A path's steps are its motion and nothing else, so a wait is said
/// beside them, as the spindle's speed and the coolant are said beside a
/// path where a program is written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dwell {
    /// Which of the path's steps the tool waits at, from zero.
    pub step: usize,
    /// How long it waits, in seconds.
    pub seconds: f64,
}

/// Which side of the way the tool goes a machine shifts it to, seen from
/// where the tool's axis points to: from the spindle's end of the tool,
/// looking toward its tip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shifted {
    Left,
    Right,
}

impl Shifted {
    /// The other side.
    pub fn other(self) -> Shifted {
        match self {
            Shifted::Left => Shifted::Right,
            Shifted::Right => Shifted::Left,
        }
    }
}

/// Wear compensation over a stretch of a path: the machine shifts the
/// tool to one side of the way it goes by a length the operator enters
/// at the machine, which is nothing until they do, so that walls can be
/// brought to size without the program being written again.
///
/// The path's poses are where the tool's axis goes with nothing entered,
/// and are not changed by it. Like a [`Dwell`], it is said beside a path.
/// The shift comes on during the move that arrives at step `on` and goes
/// off during the move that arrives at step `off`; the cuts between the
/// two are made with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wear {
    /// The step whose move the shift comes on during, from zero.
    pub on: usize,
    /// The step whose move the shift goes off during.
    pub off: usize,
    /// The side the tool is shifted to by a length more than nothing:
    /// the side away from the walls the stretch cuts.
    pub side: Shifted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SetupId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToolId(pub u32);

impl Path {
    /// True when every pose shares one axis. Three-axis work is this case.
    pub fn has_fixed_axis(&self) -> bool {
        match self.steps.split_first() {
            None => true,
            Some((first, rest)) => rest.iter().all(|s| s.pose.axis == first.pose.axis),
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn step(z: f64, axis: V3) -> Step {
        Step {
            pose: Pose {
                tip: P3 { x: 0.0, y: 0.0, z },
                axis,
            },
            motion: Motion::Reposition,
        }
    }

    #[test]
    fn three_axis_is_a_fixed_axis_path() {
        let p = Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps: vec![step(5.0, V3::Z), step(0.0, V3::Z)],
        };
        assert!(p.has_fixed_axis());
    }

    #[test]
    fn a_tilted_step_is_not_fixed_axis() {
        let tilt = V3 {
            x: 0.6,
            y: 0.0,
            z: 0.8,
        };
        let p = Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps: vec![step(5.0, V3::Z), step(0.0, tilt)],
        };
        assert!(!p.has_fixed_axis());
    }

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
        let whole = V3::Z.dot(lean).pacos();
        for share in [0.1, 0.25, 0.5, 0.9] {
            let axis = between(&from, &to, share).axis;
            assert!((axis.length() - 1.0).abs() < 1e-12);
            assert!(axis.dot(V3::Z.cross(lean)).abs() < 1e-12);
            assert!((V3::Z.dot(axis).pacos() - whole * share).abs() < 1e-9);
            assert!((axis.dot(lean).pacos() - whole * (1.0 - share)).abs() < 1e-9);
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
}
