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

use bedev_math::{P3, V3};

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
}
