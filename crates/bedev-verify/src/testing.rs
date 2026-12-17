//! A blank on a frame that stands along nothing in particular, for tests.

use bedev_math::{P3, V3};
use bedev_path::{Contact, Motion, Path, Pose, SetupId, Step, ToolId};
use bedev_stock::{Blank, Stock};
use bedev_tool::{Kind, Silhouette, Tool};

/// A round blank about a leaning frame's axis, from 10 below the frame's
/// origin to 2 above it, in cells no larger than half a millimetre.
pub(crate) struct Bench {
    pub origin: P3,
    pub u: V3,
    pub v: V3,
    pub axis: V3,
    pub stock: Stock,
}

impl Bench {
    pub(crate) fn new(radius: f64) -> Bench {
        let u = V3::new(0.6, 0.8, 0.0);
        let w = V3::new(0.0, 0.6, 0.8);
        let v = w.cross(u).unit().expect("not parallel");
        let u = v.cross(u.cross(v)).unit().expect("square");
        let (origin, axis) = (P3::new(3.0, -2.0, 7.0), u.cross(v));
        let blank = Blank::Cylinder {
            base: origin + axis * -10.0,
            axis,
            radius,
            height: 12.0,
        };
        Bench {
            origin,
            u,
            v,
            axis,
            stock: Stock::new(blank, Some(0.5)).expect("stock"),
        }
    }

    /// The point at two distances across the frame and a height along
    /// its axis.
    pub(crate) fn at(&self, a: f64, b: f64, h: f64) -> P3 {
        self.origin + self.u * a + self.v * b + self.axis * h
    }

    /// A point's two distances across the frame and its height.
    pub(crate) fn local(&self, p: P3) -> (f64, f64, f64) {
        let d = p - self.origin;
        (d.dot(self.u), d.dot(self.v), d.dot(self.axis))
    }

    /// An endmill of a diameter with nothing else declared.
    pub(crate) fn rod(&self, dia: f64) -> Silhouette {
        Silhouette::of(&Tool::new(Kind::Endmill, dia))
    }

    pub(crate) fn step(&self, (a, b, h): (f64, f64, f64), cut: bool) -> Step {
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

    /// A path that cuts from each spot to the next, the tool standing
    /// along the frame's axis.
    pub(crate) fn cuts(&self, spots: &[(f64, f64, f64)]) -> Path {
        Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps: spots.iter().map(|&spot| self.step(spot, true)).collect(),
        }
    }
}
