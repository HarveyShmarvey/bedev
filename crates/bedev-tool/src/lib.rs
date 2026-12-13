//! A tool is a profile revolved about an axis, plus flute data and limits.
//!
//! Everything here is in the tool's own frame: a radius from the tool axis
//! and a height from the tip along it. Nothing knows how the tool is held
//! in space; a pose supplies that.
//!
//! - `Tool` is the tool as declared: its kind, its diameters and lengths,
//!   and for the ground forms the numbers a presetter measures.
//! - `GroundArc` and `GroundCone` are the exact cutting forms of a corner
//!   rounder and a chamfer mill, and all that positioning may read of them.
//! - `Silhouette` is the tool's solid: how wide it is at each height, where
//!   it stops cutting, and what stands above the flutes.
//! - `Tool::check` says whether the declared numbers describe one possible
//!   tool.

mod check;
mod silhouette;
mod tool;

pub use check::ToolError;
pub use silhouette::{BodyLadder, HolderRungs, ShankRung, Silhouette, CHORD_TOL};
pub use tool::{Chamfer, GroundArc, GroundCone, Kind, Pt, Rounder, Tool};
