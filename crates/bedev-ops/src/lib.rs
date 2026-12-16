//! Path generators. Pure functions of geometry, tool, parameters and stock.
//!
//! Each takes a surface, the tool, the choices that are the user's to make
//! and the stock as it is when the path starts, and gives a path of poses
//! or a reason it cannot. Every pose stands along the surface's own axis:
//! nothing here knows which way is up.
//!
//! Two things are read from the stock and never asked for: how much
//! material stands over the surface, which says how deep the cut is, and
//! where its top is, which says how high the tool travels between cuts.

mod face;
mod outline;
mod pocket;

use std::fmt;

use bedev_path::{Contact, Motion, Pose, Step};
use bedev_stock::Stock;
use bedev_surface::Region;
use bedev_tool::{Kind, Silhouette, Tool, ToolError};

pub use face::face;
pub use pocket::pocket;

/// Lengths nearer than this are the same length.
const EPS: f64 = 1e-9;

/// The choices a path is cut with. None has a default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cutting {
    /// The most that neighbouring passes may lie apart, in millimetres.
    /// No more than the tool's diameter.
    pub stepover: f64,
    /// The feed along a pass, in millimetres a minute.
    pub feed: f64,
    /// The feed coming down along the tool axis, in millimetres a minute.
    pub plunge: f64,
    /// How far above the stock's top, along the tool axis, the tool
    /// travels between cuts, in millimetres.
    pub lift: f64,
}

/// Which way the cutting edge meets the material, for a cutter that turns
/// clockwise seen from the spindle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The edge enters at full chip and leaves at none.
    Climb,
    /// The edge enters at no chip and leaves at full.
    Conventional,
}

/// Why a path could not be planned.
#[derive(Debug, Clone, PartialEq)]
pub enum OpsError {
    /// The tool's own numbers do not describe one possible tool.
    BadTool(ToolError),
    /// This path is not planned for this kind of tool.
    Tool(Kind),
    /// The stepover is not a length between nothing and the tool's
    /// diameter.
    Stepover,
    /// A feed is not a positive speed.
    Feed,
    /// The lift is not a positive length.
    Lift,
    /// The outline turns inward, which these paths do not yet follow.
    NotConvex,
    /// No material stands over the surface, so there is nothing to cut.
    NothingStands,
    /// More material stands over the surface than the tool's flutes are
    /// long.
    TooDeep { stands: f64, cuts: f64 },
    /// The tool does not fit inside the outline.
    NoRoom,
}

impl fmt::Display for OpsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpsError::BadTool(e) => write!(f, "{e}"),
            OpsError::Tool(kind) => {
                write!(f, "this path is not planned for a {}", kind.name())
            }
            OpsError::Stepover => write!(
                f,
                "the stepover must be more than nothing and no more than the tool's diameter"
            ),
            OpsError::Feed => write!(f, "a feed must be a positive speed"),
            OpsError::Lift => write!(f, "the lift must be a positive length"),
            OpsError::NotConvex => write!(f, "the outline turns inward"),
            OpsError::NothingStands => write!(f, "no material stands over the surface"),
            OpsError::TooDeep { stands, cuts } => write!(
                f,
                "{stands:.3} mm of material stands over the surface and the tool cuts {cuts:.3} mm deep"
            ),
            OpsError::NoRoom => write!(f, "the tool does not fit inside the outline"),
        }
    }
}

impl std::error::Error for OpsError {}

/// The radius of the flat-ended tool these paths are planned for, once
/// the tool, the choices and the outline have been found sound.
fn flat_radius(flat: &Region, tool: &Tool, how: &Cutting) -> Result<f64, OpsError> {
    tool.check().map_err(OpsError::BadTool)?;
    let r = match Silhouette::of(tool) {
        Silhouette::Flat { r, .. } => r,
        _ => return Err(OpsError::Tool(tool.kind)),
    };
    let positive = |v: f64| v.is_finite() && v > 0.0;
    if !(positive(how.stepover) && how.stepover <= 2.0 * r + EPS) {
        return Err(OpsError::Stepover);
    }
    if !(positive(how.feed) && positive(how.plunge)) {
        return Err(OpsError::Feed);
    }
    if !positive(how.lift) {
        return Err(OpsError::Lift);
    }
    if !flat.is_convex() {
        return Err(OpsError::NotConvex);
    }
    Ok(r)
}

/// How far the stock's top stands above the plane, at most, over these
/// points of it. The tool must cut that deep and no deeper.
fn stands(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    over: impl Iterator<Item = [f64; 2]>,
) -> Result<f64, OpsError> {
    let axis = flat.axis();
    let stands = over
        .map(|uv| stock.top_above(flat.at(uv, 0.0), axis))
        .fold(0.0, f64::max);
    if stands <= EPS {
        return Err(OpsError::NothingStands);
    }
    match Silhouette::of(tool).cutting_top() {
        Some(cuts) if stands > cuts + EPS => Err(OpsError::TooDeep { stands, cuts }),
        _ => Ok(stands),
    }
}

/// The steps of a path being laid over a flat region.
struct Steps<'a> {
    flat: &'a Region,
    steps: Vec<Step>,
}

impl Steps<'_> {
    fn pose(&self, uv: [f64; 2], height: f64) -> Pose {
        Pose {
            tip: self.flat.at(uv, height),
            axis: self.flat.axis(),
        }
    }

    /// Move to a place without cutting.
    fn go(&mut self, uv: [f64; 2], height: f64) {
        let pose = self.pose(uv, height);
        self.steps.push(Step {
            pose,
            motion: Motion::Reposition,
        });
    }

    /// Move to a place at a feed.
    fn cut(&mut self, uv: [f64; 2], height: f64, contact: Contact, feed: f64) {
        let pose = self.pose(uv, height);
        self.steps.push(Step {
            pose,
            motion: Motion::Cut { contact, feed },
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bedev_math::{P3, V3};
    use bedev_stock::Blank;

    pub(crate) fn endmill(dia: f64) -> Tool {
        Tool::new(Kind::Endmill, dia)
    }

    pub(crate) const HOW: Cutting = Cutting {
        stepover: 3.0,
        feed: 800.0,
        plunge: 300.0,
        lift: 5.0,
    };

    /// A frame that stands along nothing in particular.
    pub(crate) fn leaning() -> (P3, V3, V3) {
        let u = V3::new(0.6, 0.8, 0.0);
        let w = V3::new(0.0, 0.6, 0.8);
        let v = w.cross(u).unit().expect("not parallel");
        let u = v.cross(u.cross(v)).unit().expect("square");
        (P3::new(3.0, -2.0, 7.0), u, v)
    }

    /// A round blank about a flat region's axis: `under` below its plane
    /// and `over` above, wide enough to hold a region within `reach` of
    /// the origin.
    pub(crate) fn round_blank(flat: &Region, reach: f64, under: f64, over: f64) -> Stock {
        let blank = Blank::Cylinder {
            base: flat.at([0.0, 0.0], -under),
            axis: flat.axis(),
            radius: reach,
            height: under + over,
        };
        Stock::new(blank, Some(0.5)).expect("stock")
    }

    /// What checking a path against a finished part finds.
    pub(crate) fn findings(
        part: &dyn bedev_verify::Target,
        tool: &Tool,
        stock: &Stock,
        path: &bedev_path::Path,
    ) -> Vec<bedev_verify::Finding> {
        bedev_verify::check(part, stock, &Silhouette::of(tool), path, 0.01)
            .expect("checked")
            .findings
    }

    #[test]
    fn choices_that_make_no_sense_are_refused() {
        let flat = Region::new(
            P3::ORIGIN,
            V3::X,
            V3::Y,
            vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]],
        )
        .expect("flat");
        let with = |change: fn(&mut Cutting)| {
            let mut how = HOW;
            change(&mut how);
            flat_radius(&flat, &endmill(6.0), &how)
        };
        assert_eq!(with(|_| {}), Ok(3.0));
        assert_eq!(with(|h| h.stepover = 0.0), Err(OpsError::Stepover));
        assert_eq!(with(|h| h.stepover = 6.5), Err(OpsError::Stepover));
        assert_eq!(with(|h| h.feed = -1.0), Err(OpsError::Feed));
        assert_eq!(with(|h| h.plunge = f64::NAN), Err(OpsError::Feed));
        assert_eq!(with(|h| h.lift = 0.0), Err(OpsError::Lift));
        assert_eq!(
            flat_radius(&flat, &Tool::new(Kind::Ballmill, 6.0), &HOW),
            Err(OpsError::Tool(Kind::Ballmill))
        );
        assert!(matches!(
            flat_radius(&flat, &endmill(-6.0), &HOW),
            Err(OpsError::BadTool(_))
        ));
    }
}
