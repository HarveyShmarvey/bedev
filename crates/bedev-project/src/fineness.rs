//! How finely checking looks: the size of the stock's cells and the
//! tolerance, the one place both are stated.

use std::fmt;

use bedev_stock::{Stock, StockError};

use crate::Project;

/// How many cells a project's stock has along its blank's longest edge.
pub use bedev_stock::DEFAULT_CELLS as CELLS;

/// How deep a gouge or a reposition through material must be to be found,
/// and how far outside the finished part leftover must stand to be
/// counted, in millimetres.
pub const TOLERANCE: f64 = 0.01;

/// How finely a check looked. The stock's cells say where it looked, so
/// what is narrower than a cell can be missed; what it found there was
/// measured exactly and held to the tolerance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fineness {
    /// The side of a cell of the stock, in millimetres.
    pub cell: f64,
    /// Nothing shallower than this, in millimetres, was reported.
    pub tolerance: f64,
}

impl Fineness {
    /// How finely a check of `stock` at `tolerance` looks.
    pub fn of(stock: &Stock, tolerance: f64) -> Fineness {
        Fineness {
            cell: stock.cell(),
            tolerance,
        }
    }
}

impl fmt::Display for Fineness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cells of {:.3} mm, tolerance {} mm",
            bedev_math::Said(self.cell),
            self.tolerance
        )
    }
}

impl Project {
    /// How finely checking this project at `tolerance` looks. It is the
    /// blank that is asked, so no stock is made.
    pub fn fineness(&self, tolerance: f64) -> Result<Fineness, StockError> {
        Ok(Fineness {
            cell: Stock::cell_of_blank(&self.stock, None)?,
            tolerance,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Checks;

    fn block(w: f64) -> Project {
        Project::read(&format!(
            "units mm\nstock Box(w={w}, l=40, h=20, x=0, y=0, z=0)\n"
        ))
        .expect("read")
    }

    #[test]
    fn a_project_says_how_finely_its_checking_looks() {
        // The blank's longest edge is divided into the cells stated.
        for (w, cell) in [(100.0, 0.390625), (760.0, 2.96875)] {
            let project = block(w);
            let fine = project.fineness(TOLERANCE).expect("a blank");
            assert_eq!(fine.cell, w / CELLS);
            assert_eq!(fine.cell, cell);
            assert_eq!(fine.tolerance, TOLERANCE);
            // It is the cell of the stock that is checked.
            let stock = project.stock().expect("a stock");
            assert_eq!(fine, Fineness::of(&stock, TOLERANCE));
        }
        assert_eq!(
            block(760.0)
                .fineness(TOLERANCE)
                .expect("a blank")
                .to_string(),
            "cells of 2.969 mm, tolerance 0.01 mm"
        );
    }

    #[test]
    fn a_report_says_how_finely_it_looked() {
        let project = block(100.0);
        let planned = project.plan().expect("planned");
        for tolerance in [TOLERANCE, 0.05] {
            let report = project
                .report(&planned, Checks::ALL, tolerance)
                .expect("reported");
            assert_eq!(
                report.fineness,
                Fineness {
                    cell: 0.390625,
                    tolerance
                }
            );
        }
    }
}
