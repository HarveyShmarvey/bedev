//! The projects the new pipeline can plan, set up by hand.
//!
//! Nothing reads a project's text yet. Until something does, each project
//! the new pipeline is compared on is written out here as the features,
//! tool and choices its text asks for, in the same frame as its old
//! program.
//!
//! The finished part of a case is its blank less everything over its
//! features, which is what the paths are checked against.

use std::fmt;

use bedev_feature::{Flat, FlatError};
use bedev_math::{P3, V3};
use bedev_ops::{face, pocket, Cutting, Direction, OpsError};
use bedev_path::{Path, SetupId, ToolId};
use bedev_stock::{Blank, Stock, StockError};
use bedev_tool::{Kind, Silhouette, Tool};
use bedev_verify::{check, Finding, VerifyError};

/// Why the new pipeline planned no path for a project it has a case for.
#[derive(Debug, Clone, PartialEq)]
pub enum CaseError {
    Feature(FlatError),
    Stock(StockError),
    Plan(OpsError),
}

impl fmt::Display for CaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CaseError::Feature(e) => write!(f, "{e}"),
            CaseError::Stock(e) => write!(f, "{e}"),
            CaseError::Plan(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CaseError {}

/// One project as the new pipeline is given it, and the paths it plans.
#[derive(Debug, Clone)]
pub struct Case {
    /// The stock before any path.
    pub stock: Stock,
    /// The flat regions the paths clear down to.
    pub features: Vec<Flat>,
    /// Each path with the tool that cuts it, in the order they run.
    pub cuts: Vec<(Tool, Path)>,
}

impl Case {
    /// The paths, in the order they run.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.cuts.iter().map(|(_, path)| path)
    }

    /// What checking each path finds, one list for each path. Each path
    /// is cut through the stock the paths before it left.
    pub fn findings(&self, tolerance: f64) -> Result<Vec<Vec<Finding>>, VerifyError> {
        let blank = self.stock.blank();
        let part = |p: P3| {
            self.features
                .iter()
                .fold(blank.distance(p), |d, f| d.max(-f.distance_above(p)))
        };
        let mut stock = self.stock.clone();
        let mut found = Vec::new();
        for (tool, path) in &self.cuts {
            let checked = check(&part, &stock, &Silhouette::of(tool), path, tolerance)?;
            found.push(checked.findings);
            stock = checked.after;
        }
        Ok(found)
    }
}

/// A box blank with its top at the frame's origin height, as the old
/// projects' `stock Box(w, l, h)` lines mean it.
fn block(w: f64, l: f64, h: f64) -> Result<Stock, CaseError> {
    let blank = Blank::Box {
        min: P3::new(0.0, 0.0, -h),
        max: P3::new(w, l, 0.0),
    };
    Stock::new(blank, None).map_err(CaseError::Stock)
}

/// A rectangle lying level at a height, its sides along the frame's.
fn level(z: f64, lo: [f64; 2], hi: [f64; 2]) -> Result<Flat, CaseError> {
    let outline = vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    Flat::new(P3::new(0.0, 0.0, z), V3::X, V3::Y, outline).map_err(CaseError::Feature)
}

/// `floor_work_offset`: a 10 mm end mill takes half a millimetre off the
/// top of a 60 by 60 block.
fn floor_work_offset() -> Result<Case, CaseError> {
    let stock = block(60.0, 60.0, 20.0)?;
    let top = level(-0.5, [0.0, 0.0], [60.0, 60.0])?;
    let how = Cutting {
        stepover: 6.0,
        feed: 800.0,
        plunge: 300.0,
        lift: 5.0,
    };
    let tool = Tool::new(Kind::Endmill, 10.0);
    let path = face(&top, &tool, &stock, &how, SetupId(0), ToolId(1)).map_err(CaseError::Plan)?;
    Ok(Case {
        stock,
        features: vec![top],
        cuts: vec![(tool, path)],
    })
}

/// `profile_pocket_clear`: a 10 mm end mill clears a 60 by 60 pocket,
/// 5 deep, in a 100 by 100 block.
fn profile_pocket_clear() -> Result<Case, CaseError> {
    let stock = block(100.0, 100.0, 20.0)?;
    let floor = level(-5.0, [20.0, 20.0], [80.0, 80.0])?;
    let how = Cutting {
        stepover: 4.0,
        feed: 800.0,
        plunge: 300.0,
        lift: 5.0,
    };
    let tool = Tool::new(Kind::Endmill, 10.0);
    let path = pocket(
        &floor,
        &tool,
        &stock,
        &how,
        Direction::Climb,
        SetupId(0),
        ToolId(5),
    )
    .map_err(CaseError::Plan)?;
    Ok(Case {
        stock,
        features: vec![floor],
        cuts: vec![(tool, path)],
    })
}

/// The new pipeline's case for a project, by its name. `None` for a
/// project there is no case for.
pub fn case(name: &str) -> Option<Result<Case, CaseError>> {
    match name {
        "floor_work_offset" => Some(floor_work_offset()),
        "profile_pocket_clear" => Some(profile_pocket_clear()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_plans_a_path() {
        for name in ["floor_work_offset", "profile_pocket_clear"] {
            let case = case(name).expect("a case").expect("plans");
            assert!(case.paths().all(|p| p.steps.len() > 4), "{name}");
        }
        assert!(case("no_such_project").is_none());
    }

    #[test]
    fn every_case_is_checked_and_nothing_is_found() {
        for name in ["floor_work_offset", "profile_pocket_clear"] {
            let case = case(name).expect("a case").expect("plans");
            let found = case.findings(0.01).expect("checked");
            assert!(found.iter().all(|f| f.is_empty()), "{name}: {found:?}");
        }
    }
}
