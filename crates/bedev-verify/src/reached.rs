//! Which cells of a stock a path's cutting has reached, step by step.
//!
//! The stock before a path and the stock after it say nothing of the
//! moments between. Those are found by taking the path's sweeps in order
//! and noting the cells each is the first to hold: a cell that held
//! material when the path began holds it until a sweep reaches its centre.

use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};

use bedev_math::P3;
use bedev_path::Path;
use bedev_stock::{Inside, Stock, Sweep};
use bedev_tool::Silhouette;

use crate::VerifyError;

/// Mixes a cell's index into one number. The indices are small and
/// evenly spread, so a multiply and a turn for each is enough to keep
/// neighbours apart.
#[derive(Default)]
pub(crate) struct CellHasher(u64);

impl Hasher for CellHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

/// The cells of a stock that the first steps of a path have cut.
pub(crate) struct Reached<'a> {
    stock: &'a Stock,
    sweeps: Vec<Sweep>,
    held: HashSet<[usize; 3], BuildHasherDefault<CellHasher>>,
    /// How many steps have been taken in.
    steps: usize,
}

impl<'a> Reached<'a> {
    /// Nothing reached yet: `stock` as it is before `tool` follows `path`.
    pub(crate) fn new(
        stock: &'a Stock,
        tool: &Silhouette,
        path: &Path,
    ) -> Result<Reached<'a>, VerifyError> {
        Ok(Reached {
            stock,
            sweeps: stock
                .cutting_sweeps(tool, path)
                .map_err(VerifyError::Stock)?,
            held: HashSet::default(),
            steps: 0,
        })
    }

    /// What the tool's cutting part sweeps in each step taken in so far.
    pub(crate) fn sweeps(&self) -> &[Sweep] {
        &self.sweeps[..self.steps]
    }

    /// Takes in the next step, and gives the centres of the cells of
    /// material it was the first to reach, in the stock's own order.
    pub(crate) fn next(&mut self) -> Vec<P3> {
        let mut first = Vec::new();
        let Some(sweep) = self.sweeps.get(self.steps) else {
            return first;
        };
        // A step begins where the one before it ended, and everything in
        // that step's sweep has been reached already: only what lies
        // outside it is looked through.
        let before = self.steps.checked_sub(1).map(|k| &self.sweeps[k]);
        let fresh = |p: P3| {
            let d = sweep.distance(p);
            match before {
                // Outside this step's sweep its own distance is the least
                // the two together can be.
                Some(before) if d <= 0.0 => d.max(-before.distance(p)),
                _ => d,
            }
        };
        let (stock, held) = (self.stock, &mut self.held);
        stock.material_inside(&fresh, &mut |found| match found {
            Inside::Cell { at, centre, .. } => {
                if held.insert(at) {
                    first.push(centre);
                }
            }
            Inside::Cube { min, cells } => {
                for at in cells_of(min, cells) {
                    if held.insert(at) {
                        first.push(stock.cell_centre(at[0], at[1], at[2]));
                    }
                }
            }
        });
        self.steps += 1;
        first
    }

    /// Takes in every step before the one numbered `steps`.
    pub(crate) fn through(&mut self, steps: usize) {
        while self.steps < steps.min(self.sweeps.len()) {
            self.next();
        }
    }

    /// Whether the steps taken in have cut the centre of the cell at an
    /// index, which held material before them.
    pub(crate) fn holds(&self, at: [usize; 3]) -> bool {
        self.held.contains(&at)
    }
}

/// The index of every cell of a cube, from its least and its cells along
/// an edge.
pub(crate) fn cells_of(min: [usize; 3], cells: usize) -> impl Iterator<Item = [usize; 3]> {
    (0..cells * cells * cells).map(move |n| {
        [
            min[0] + n % cells,
            min[1] + n / cells % cells,
            min[2] + n / (cells * cells),
        ]
    })
}
