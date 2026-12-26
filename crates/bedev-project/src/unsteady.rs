//! What a project is warned of where its finished part is drawn: walls
//! whose distance is unsteady by a cell or more of the stock.

use std::fmt;

use crate::{Line, Project};

/// Walls the finished part may be drawn open at. Their distance may
/// change by more than the distance moved, by a cell of the stock or
/// more, and [`Project::finished_surface`] is closed only where that is
/// less than a cell. It is of what is drawn alone: checking passes
/// nothing over by a distance that is not steady.
#[derive(Debug, Clone, PartialEq)]
pub struct Unsteady {
    /// The line the surface's statement begins on.
    pub line: usize,
    /// The surface's name.
    pub surface: String,
    /// What the surface's distance is unsteady by, in millimetres
    /// ([`crate::Surface::unsteady_by`]).
    pub by: f64,
    /// The side of a cell of the stock, in millimetres.
    pub cell: f64,
}

impl fmt::Display for Unsteady {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}: the arcs of `{}` turn through different angles at its two loops, so how far a point is from it is unsteady by {:.3} mm, no less than the stock's cells of {:.3} mm, and the finished part may be drawn with gaps there",
            self.line,
            self.surface,
            bedev_math::Said(self.by),
            bedev_math::Said(self.cell),
        )
    }
}

impl Project {
    /// The surfaces whose distance is unsteady by `cell` or more, in
    /// their order: where the finished part may not be drawn closed over
    /// a stock whose cells are that size.
    ///
    /// `cell` is the side of a cell of the stock
    /// [`Project::finished_surface`] is given, as `Stock::cell` says it,
    /// which for the stock [`Project::stock`] gives is the cell of
    /// [`Project::fineness`]. Nothing is measured: each surface says
    /// what it is unsteady by.
    pub fn unsteady(&self, cell: f64) -> Vec<Unsteady> {
        let open = |(at, surface): (usize, &crate::Surface)| {
            let by = surface.unsteady_by();
            (by > 0.0 && by >= cell).then(|| Unsteady {
                line: self
                    .statement(Line::Surface, at)
                    .map_or(0, |s| self.statements[s].first),
                surface: surface.name.clone(),
                by,
                cell,
            })
        };
        self.surfaces.iter().enumerate().filter_map(open).collect()
    }
}
