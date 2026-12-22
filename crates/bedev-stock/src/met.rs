//! Which steps of a path meet material.
//!
//! Cutting a step makes the stock's field the greater of itself and the
//! negated distance to the step's sweep. A step meets material when that
//! raises what some cell of material holds by more than a tolerance.
//! The path's steps are taken in order, and what each raises is kept, so
//! that a step is judged against the stock as the steps before it left
//! it without the stock being cut again for each.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

use bedev_path::Path;
use bedev_tool::Silhouette;

use crate::sweep::{Cutter, Stamp};
use crate::{to_point, Node, Stock, StockError};

/// Mixes a cell's number into a hash. The numbers are small and evenly
/// spread, so a multiply and a turn keep neighbours apart.
#[derive(Default)]
struct CellHasher(u64);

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
}

/// What the cells the path's steps have raised hold now, by the cell's
/// number.
type Raised = HashMap<u64, f32, BuildHasherDefault<CellHasher>>;

/// One step of a path, as it is held against the stock.
struct Meeting<'a> {
    stock: &'a Stock,
    sweep: &'a Stamp,
    /// The sweep of the step before. Every cell centre it holds is air
    /// already.
    before: Option<&'a Stamp>,
    tolerance: f64,
    raised: &'a mut Raised,
    met: bool,
}

impl Meeting<'_> {
    /// Takes in every cell of a cube of the stock that the step's sweep
    /// comes within the band of.
    fn walk(&mut self, node: &Node, min: [usize; 3], cells: usize) {
        if matches!(node, Node::Air) {
            return;
        }
        let stock = self.stock;
        let middle = (cells - 1) as f64 * 0.5;
        let centre = stock.lattice_point(min.map(|m| m as f64 + middle));
        // No cell centre of the cube is farther than this from the cube's.
        let reach = middle * stock.cell * 3f64.sqrt();
        // A sweep the band or more from a cell's centre raises nothing
        // there: what the cell holds is no less than the band's low end.
        if !self
            .sweep
            .intersects(centre, centre, stock.tau + reach + self.sweep.eps)
        {
            return;
        }
        let centre = to_point(centre);
        let d = self.sweep.distance(centre);
        if d >= stock.tau + reach {
            return;
        }
        if self
            .before
            .is_some_and(|before| before.distance(centre) < -reach)
        {
            return;
        }
        if cells > 1 {
            // A brick, or a cube of one value, is divided as a branch is.
            let half = cells / 2;
            for oct in 0..8 {
                let omin = [0, 1, 2].map(|a| min[a] + if oct & (1 << a) != 0 { half } else { 0 });
                let child = match node {
                    Node::Branch(ch) => &ch[oct],
                    whole => whole,
                };
                self.walk(child, omin, half);
            }
            return;
        }
        let held = match node {
            Node::Material => -stock.tau as f32,
            Node::Leaf(brick) => brick[((min[2] % 8) * 8 + min[1] % 8) * 8 + min[0] % 8],
            Node::Air | Node::Branch(_) => return,
        };
        let number = ((min[2] * stock.cells + min[1]) * stock.cells + min[0]) as u64;
        let now = self.raised.get(&number).copied().unwrap_or(held);
        if now >= 0.0 {
            return;
        }
        // As a cut stores it.
        let swept = (-d).clamp(-stock.tau, stock.tau) as f32;
        if swept > now {
            self.met |= f64::from(swept) - f64::from(now) > self.tolerance;
            self.raised.insert(number, swept);
        }
    }
}

impl Stock {
    /// For each step of `path`, whether it meets material: whether
    /// cutting it, after the steps before it, raises what some cell of
    /// material holds by more than `tolerance`, in millimetres. The
    /// first step is the tool standing at its pose, and a reposition is
    /// asked as a cut is, as [`Stock::cut`] takes both.
    ///
    /// So with the steps that meet nothing left out of a cut, no cell
    /// that is material either way holds a distance more than
    /// `tolerance` from what it holds with them in. Material that stands
    /// thinner than a cell with no cell's centre in it is not in the
    /// field, and is not met.
    pub fn met_by(
        &self,
        tool: &Silhouette,
        path: &Path,
        tolerance: f64,
    ) -> Result<Vec<bool>, StockError> {
        let stamps = self.stamps_of(Arc::new(Cutter::of(tool)), path)?;
        let mut raised = Raised::default();
        let mut met = Vec::with_capacity(stamps.len());
        for (k, sweep) in stamps.iter().enumerate() {
            let mut meeting = Meeting {
                stock: self,
                sweep,
                before: k.checked_sub(1).map(|before| &stamps[before]),
                tolerance,
                raised: &mut raised,
                met: false,
            };
            meeting.walk(&self.root, [0; 3], self.cells);
            met.push(meeting.met);
        }
        Ok(met)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sweep::tests::{flat, pose};
    use crate::tests::{block, path};
    use bedev_math::V3;

    const TOLERANCE: f64 = 0.01;

    /// A slot 3 deep along the block, there and back and there again a
    /// millimetre deeper, from above the block and out to above it.
    fn there_and_back() -> Path {
        path(&[
            pose([3.0, 6.0, 2.0], V3::Z),
            pose([3.0, 6.0, -3.0], V3::Z),
            pose([12.0, 6.0, -3.0], V3::Z),
            pose([3.0, 6.0, -3.0], V3::Z),
            pose([12.0, 6.0, -3.0], V3::Z),
            pose([12.0, 6.0, -4.0], V3::Z),
            pose([3.0, 6.0, -4.0], V3::Z),
            pose([3.0, 6.0, 2.0], V3::Z),
        ])
    }

    #[test]
    fn a_step_meets_material_only_where_no_step_before_it_went() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        let met = stock
            .met_by(&flat(4.0), &there_and_back(), TOLERANCE)
            .expect("met");
        // Standing above the block, down into it and along; back and
        // along again where the slot is; deeper, along, and up the way
        // it came.
        assert_eq!(met, [false, true, true, false, false, true, true, false]);
        // The same path through the stock it left meets nothing.
        let cut = stock.cut(&flat(4.0), &there_and_back()).expect("cut");
        let again = cut
            .met_by(&flat(4.0), &there_and_back(), TOLERANCE)
            .expect("met");
        assert_eq!(again, [false; 8]);
    }

    #[test]
    fn a_skim_no_deeper_than_the_tolerance_meets_nothing_and_a_deeper_one_does() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        let skim = |depth: f64| {
            let along = path(&[
                pose([-4.0, 6.0, -depth], V3::Z),
                pose([20.0, 6.0, -depth], V3::Z),
            ]);
            stock.met_by(&flat(4.0), &along, TOLERANCE).expect("met")[1]
        };
        assert!(!skim(-1.0));
        assert!(!skim(0.0));
        assert!(!skim(0.005));
        // Shallower than a cell, and no cell's centre in it.
        assert!(skim(0.05));
        assert!(skim(0.12));
    }

    #[test]
    fn a_cut_without_the_steps_that_meet_nothing_leaves_the_same_material() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        let whole = there_and_back();
        let met = stock.met_by(&flat(4.0), &whole, TOLERANCE).expect("met");
        // The path with the way back and along again left out: the tool
        // is where it was, and what goes there and back meets nothing.
        assert_eq!(met[3..5], [false, false]);
        let mut less = whole.clone();
        less.steps.drain(3..5);
        let with = stock.cut(&flat(4.0), &whole).expect("cut");
        let without = stock.cut(&flat(4.0), &less).expect("cut");
        let mut seen = 0;
        with.rebuilt_since(&stock, &mut |centre, _, held| {
            let other = without.value(centre);
            if held < 0.0 || other < 0.0 {
                seen += 1;
                assert!(
                    f64::from((held - other).abs()) <= TOLERANCE,
                    "{centre:?}: {held} and {other}"
                );
            }
        });
        assert!(seen > 0);
    }

    #[test]
    fn a_path_the_stock_cannot_cut_is_refused_by_its_step() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        let mut bent = there_and_back();
        bent.steps[2].pose.axis = V3::new(0.0, 0.0, 2.0);
        assert_eq!(
            stock.met_by(&flat(4.0), &bent, TOLERANCE).err(),
            Some(StockError::Pose { step: 2 })
        );
    }
}
