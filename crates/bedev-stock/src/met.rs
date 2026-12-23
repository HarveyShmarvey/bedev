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

use bedev_math::P3;
use bedev_path::{between, Path};
use bedev_tool::Silhouette;

use crate::sweep::{Cutter, Stamp, AXIS_EPS};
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

/// A sweep, as it is held against the cells of the stock.
#[derive(Clone, Copy)]
struct Near<'a> {
    stock: &'a Stock,
    sweep: &'a Stamp,
    /// The sweep of the step before. Every cell centre it holds is air
    /// already.
    before: Option<&'a Stamp>,
}

impl Near<'_> {
    /// Visits every cell of a cube of the stock that holds material and
    /// that the sweep comes within the band of: the cell's number, its
    /// centre, how far that is from the sweep and what the cell holds.
    fn walk<V>(&self, node: &Node, min: [usize; 3], cells: usize, visit: &mut V)
    where
        V: FnMut(u64, P3, f64, f32),
    {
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
                self.walk(child, omin, half, visit);
            }
            return;
        }
        let held = match node {
            Node::Material => -stock.tau as f32,
            Node::Leaf(brick) => brick[((min[2] % 8) * 8 + min[1] % 8) * 8 + min[0] % 8],
            Node::Air | Node::Branch(_) => return,
        };
        let number = ((min[2] * stock.cells + min[1]) * stock.cells + min[0]) as u64;
        visit(number, centre, d, held);
    }

    /// Visits every such cell of the stock.
    fn cells<V>(&self, visit: &mut V)
    where
        V: FnMut(u64, P3, f64, f32),
    {
        self.walk(&self.stock.root, [0; 3], self.stock.cells, visit);
    }
}

/// One step of a path, and what it takes from the cells it comes near.
struct Meeting<'a> {
    tau: f64,
    /// Whether what the step takes is left as it was for the steps after.
    left_out: bool,
    /// Where the step is a piece of a longer one, what each cell its
    /// pieces have raised held before the first of them.
    held: Option<&'a mut Raised>,
    /// Whether the pieces so far raise some cell by more than the
    /// tolerance together.
    together: bool,
    tolerance: f64,
    raised: &'a mut Raised,
    met: bool,
}

impl Meeting<'_> {
    /// Takes in a cell `d` from the step's sweep, which held `held` when
    /// the path began.
    fn take(&mut self, number: u64, d: f64, held: f32) {
        let now = self.raised.get(&number).copied().unwrap_or(held);
        if now >= 0.0 {
            return;
        }
        // As a cut stores it.
        let swept = (-d).clamp(-self.tau, self.tau) as f32;
        if swept > now {
            self.met |= f64::from(swept) - f64::from(now) > self.tolerance;
            if let Some(held) = &mut self.held {
                let first = *held.entry(number).or_insert(now);
                self.together |= f64::from(swept) - f64::from(first) > self.tolerance;
            }
            if !self.left_out {
                self.raised.insert(number, swept);
            }
        }
    }
}

/// How near the end of a clear way is found, in millimetres.
const CLEAR_WITHIN: f64 = 1e-7;

/// The tool above what it cuts with, its neck, shank and holder, each as
/// a rod from where it begins up without end. What stands over a part of
/// the tool is no narrower than it here, so no part is left out where
/// two overlap.
fn body_of(tool: &Silhouette) -> Vec<Cutter> {
    let top = tool.cutting_top();
    let mut bottoms = tool.rung_heights();
    bottoms.retain(|h| top.is_none_or(|top| *h > top));
    bottoms.extend(top);
    bottoms
        .into_iter()
        // At the height itself the part below may still answer.
        .map(|h| Cutter::rung(tool.radius_at(h + 1e-9), h, None))
        .collect()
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
        self.met_without(tool, path, &[], tolerance)
    }

    /// What [`Stock::met_by`] says of a path some steps of which are not
    /// to be cut, those `left_out` says so of, by their numbers; a step
    /// past its end is cut. Each step is asked after the steps before it
    /// that are cut, and a step left out as if it alone were not.
    ///
    /// So where no step left out meets material, a cell that is material
    /// with them in or out holds no more than `tolerance` from what it
    /// holds with them in, however many of them each took a little of it.
    pub fn met_without(
        &self,
        tool: &Silhouette,
        path: &Path,
        left_out: &[bool],
        tolerance: f64,
    ) -> Result<Vec<bool>, StockError> {
        let (met, _) = self.met_of(tool, path, left_out, &[], tolerance)?;
        Ok(met)
    }

    /// What [`Stock::met_by`] says of each step of a path whose steps are
    /// pieces of longer ones, and with it what it says of each longer
    /// step cut whole. `lasts` is the last piece of each longer step, in
    /// their order, and the path's last step is the last of them.
    ///
    /// A longer step may meet material though none of its pieces does,
    /// where each takes less than `tolerance` of one cell.
    pub fn met_in_pieces(
        &self,
        tool: &Silhouette,
        path: &Path,
        lasts: &[usize],
        tolerance: f64,
    ) -> Result<(Vec<bool>, Vec<bool>), StockError> {
        self.met_of(tool, path, &[], lasts, tolerance)
    }

    fn met_of(
        &self,
        tool: &Silhouette,
        path: &Path,
        left_out: &[bool],
        lasts: &[usize],
        tolerance: f64,
    ) -> Result<(Vec<bool>, Vec<bool>), StockError> {
        let out = |k: usize| left_out.get(k) == Some(&true);
        let stamps = self.stamps_of(Arc::new(Cutter::of(tool)), path)?;
        let mut raised = Raised::default();
        let mut held = Raised::default();
        let mut met = Vec::with_capacity(stamps.len());
        let mut whole = Vec::with_capacity(lasts.len());
        let (mut first, mut together) = (0, false);
        for (k, sweep) in stamps.iter().enumerate() {
            let last = lasts.get(whole.len()).copied();
            let near = Near {
                stock: self,
                sweep,
                before: k
                    .checked_sub(1)
                    .filter(|&before| !out(before))
                    .map(|before| &stamps[before]),
            };
            let mut meeting = Meeting {
                tau: self.tau,
                left_out: out(k),
                held: last.is_some_and(|last| last > first).then_some(&mut held),
                together,
                tolerance,
                raised: &mut raised,
                met: false,
            };
            near.cells(&mut |number, _, d, held| meeting.take(number, d, held));
            met.push(meeting.met);
            together = meeting.together || meeting.met;
            if last == Some(k) {
                whole.push(together);
                held.clear();
                (first, together) = (k + 1, false);
            }
        }
        Ok((met, whole))
    }

    /// How far the tool goes along each of some steps of `path` before
    /// any part of it, its neck, shank and holder too, meets material, in
    /// millimetres: as far as the step goes where no part meets any.
    /// `moves` is the steps asked of, by their numbers, in their order.
    ///
    /// Each is asked after the steps before it are cut, and as whole ways
    /// from where it starts, never at places along it: what the tool
    /// sweeps on the way given meets nothing, as [`Stock::met_by`] says
    /// it, and what it sweeps going farther does. A flat end that comes
    /// down square onto a flat top so goes `tolerance` into it. A step
    /// that turns the tool's axis is given nothing.
    pub fn clear_along(
        &self,
        tool: &Silhouette,
        path: &Path,
        moves: &[usize],
        tolerance: f64,
    ) -> Result<Vec<f64>, StockError> {
        let cutter = Arc::new(Cutter::of(tool));
        let stamps = self.stamps_of(cutter.clone(), path)?;
        let body = body_of(tool).into_iter().map(Arc::new);
        let parts: Vec<Arc<Cutter>> = [cutter].into_iter().chain(body).collect();
        let mut raised = Raised::default();
        let mut clear = Vec::with_capacity(moves.len());
        for (k, sweep) in stamps.iter().enumerate() {
            let Some(&asked) = moves.get(clear.len()) else {
                break;
            };
            let before = k.checked_sub(1).map(|before| &stamps[before]);
            if asked == k {
                clear.push(self.clear_of(&parts, path, k, before, &raised, tolerance)?);
            }
            let near = Near {
                stock: self,
                sweep,
                before,
            };
            let mut meeting = Meeting {
                tau: self.tau,
                left_out: false,
                held: None,
                together: false,
                tolerance,
                raised: &mut raised,
                met: false,
            };
            near.cells(&mut |number, _, d, held| meeting.take(number, d, held));
        }
        Ok(clear)
    }

    /// How far step `k` of a path takes a tool of these parts before one
    /// of them meets material, the cells the steps before it `raised`
    /// holding what they do now.
    fn clear_of(
        &self,
        parts: &[Arc<Cutter>],
        path: &Path,
        k: usize,
        before: Option<&Stamp>,
        raised: &Raised,
        tolerance: f64,
    ) -> Result<f64, StockError> {
        let to = path.steps[k].pose;
        let from = k.checked_sub(1).map_or(to, |from| path.steps[from].pose);
        let long = (to.tip - from.tip).length();
        if (to.axis - from.axis).length() > AXIS_EPS || long <= 0.0 {
            return Ok(0.0);
        }
        let reach = self.reach();
        // The sweep of a part as far as this along the step. The axis
        // does not turn, so there is always one.
        let swept = |part: &Arc<Cutter>, far: f64| {
            let to = between(&from, &to, far / long);
            Stamp::new(self.cuts, k, part.clone(), &from, &to, &reach)
                .ok_or(StockError::TurnTooCoarse { step: k })
        };
        let takes = |d: f64, now: f32| {
            let swept = (-d).clamp(-self.tau, self.tau) as f32;
            f64::from(swept) - f64::from(now) > tolerance
        };
        let mut clear = long;
        for part in parts {
            // The cells the part takes something of on the way that is
            // clear of the parts before it, with what each holds.
            let whole = swept(part, clear)?;
            let mut met: Vec<(P3, f32)> = Vec::new();
            let near = Near {
                stock: self,
                sweep: &whole,
                before,
            };
            near.cells(&mut |number, centre, d, held| {
                let now = raised.get(&number).copied().unwrap_or(held);
                if now < 0.0 && takes(d, now) {
                    met.push((centre, now));
                }
            });
            // Farther along a step is more swept, so the way is clear up
            // to one place and not past it. A cell that is not met on the
            // way still clear shortens it no more.
            let mut least = whole;
            for (centre, now) in met {
                if !takes(least.distance(centre), now) {
                    continue;
                }
                let (mut free, mut meets) = (0.0, clear);
                while meets - free > CLEAR_WITHIN {
                    let half = 0.5 * (free + meets);
                    if takes(swept(part, half)?.distance(centre), now) {
                        meets = half;
                    } else {
                        free = half;
                    }
                }
                clear = free;
                least = swept(part, clear)?;
            }
        }
        Ok(clear)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sweep::tests::{ball, cornered, flat, lcg, pose};
    use crate::tests::{block, path};
    use bedev_math::V3;
    use bedev_path::Pose;
    use bedev_tool::{Kind, Tool};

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
    fn steps_left_out_are_each_asked_as_if_none_of_them_had_been_cut() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        // The same way along the top again and again, each time 0.008
        // deeper: each takes less than the tolerance from what the one
        // before it left, and all but the first more than it from what
        // stood.
        let along = path(
            &[0.008, 0.016, 0.024]
                .map(|depth| [-4.0, 20.0].map(|x| pose([x, 6.0, -depth], V3::Z)))
                .concat(),
        );
        let met = |left_out: &[bool]| {
            stock
                .met_without(&flat(4.0), &along, left_out, TOLERANCE)
                .expect("met")
        };
        assert_eq!(met(&[]), [false; 6]);
        assert_eq!(
            met(&[]),
            stock.met_by(&flat(4.0), &along, TOLERANCE).expect("met")
        );
        assert_eq!(met(&[true; 6])[1..], [false, true, true, true, true]);
        // After one that is cut, the next is asked of what it left.
        assert!(!met(&[false, false, true, true])[3]);
    }

    #[test]
    fn a_step_in_pieces_meets_what_it_meets_whole_and_its_pieces_what_they_do() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        for depth in [0.005, 0.012, 0.05, 3.0] {
            // Along the block and off it, back, and along again deeper.
            let at = |x: f64, z: f64| pose([x, 6.0, -z], V3::Z);
            let whole = path(&[at(-8.0, depth), at(30.0, depth), at(-8.0, depth)]);
            let mut poses = vec![at(-8.0, depth)];
            poses.extend((1..=38).map(|k| at(-8.0 + f64::from(k), depth)));
            poses.push(at(-8.0, depth));
            let pieces = path(&poses);
            let (each, steps) = stock
                .met_in_pieces(&flat(4.0), &pieces, &[0, 38, 39], TOLERANCE)
                .expect("met");
            let met = |path: &Path| stock.met_by(&flat(4.0), path, TOLERANCE).expect("met");
            assert_eq!(steps, met(&whole), "{depth}");
            assert_eq!(each, met(&pieces), "{depth}");
            // Off the block no piece meets any.
            assert!(!each[1] && !each[38] && !each[39], "{depth}");
        }
    }

    #[test]
    fn the_way_down_that_is_clear_ends_where_what_is_swept_going_on_meets_material() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        // Down onto the block's top, into the slot cut before and on
        // into its floor, down beside the block, and up out of the slot.
        let down = path(&[
            pose([3.0, 6.0, 5.0], V3::Z),
            pose([3.0, 6.0, -3.0], V3::Z),
            pose([12.0, 6.0, -3.0], V3::Z),
            pose([12.0, 6.0, 5.0], V3::Z),
            pose([8.0, 6.0, 5.0], V3::Z),
            pose([8.0, 6.0, -5.0], V3::Z),
            pose([-9.0, 6.0, 5.0], V3::Z),
            pose([-9.0, 6.0, -5.0], V3::Z),
        ]);
        let clear = stock
            .clear_along(&flat(4.0), &down, &[1, 3, 5, 7], TOLERANCE)
            .expect("clear");
        for (clear, is) in clear
            .iter()
            .zip([5.0 + TOLERANCE, 8.0, 8.0 + TOLERANCE, 10.0])
        {
            assert!((clear - is).abs() < 1e-5, "{clear} for {is}");
        }
        // Tools of every end, leaning every way: the way given meets
        // nothing whole, and a little more of it does.
        let mut seed = 7;
        let mut ended = 0;
        for case in 0..60 {
            let mut some = |lo: f64, hi: f64| lo + (hi - lo) * lcg(&mut seed);
            let tool = match case % 3 {
                0 => flat(some(1.0, 3.0)),
                1 => ball(some(1.0, 3.0)),
                _ => cornered(some(1.5, 3.0), 1.0, None),
            };
            let axis = V3::new(some(-0.6, 0.6), some(-0.6, 0.6), 1.0);
            let axis = axis.unit().expect("a direction");
            let end = pose([some(-2.0, 18.0), some(-2.0, 14.0), some(-6.0, 1.0)], axis);
            let from = Pose {
                tip: end.tip + axis * some(8.0, 16.0),
                axis,
            };
            let long = (end.tip - from.tip).length();
            let clear = stock
                .clear_along(&tool, &path(&[from, end]), &[1], TOLERANCE)
                .expect("clear")[0];
            let met = |far: f64| {
                let to = between(&from, &end, far / long);
                let way = path(&[from, to]);
                stock.met_by(&tool, &way, TOLERANCE).expect("met")[1]
            };
            assert!(!met(clear), "case {case}");
            if clear < long {
                ended += 1;
                assert!(met(clear + 1e-4), "case {case}: {clear} of {long}");
            }
        }
        assert!((20..60).contains(&ended), "{ended}");
    }

    #[test]
    fn a_shank_or_a_holder_that_meets_material_ends_the_way_that_is_clear() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        // Down beside the block, its side 1 off the tool's: a shank or a
        // holder wider than that by more stands over the block's top.
        let down = path(&[
            pose([-3.0, 6.0, 9.0], V3::Z),
            pose([-3.0, 6.0, -6.0], V3::Z),
        ]);
        let mut tool = Tool::new(Kind::Endmill, 4.0);
        tool.flute_len = Some(3.0);
        let clear = |tool: &Tool| {
            let tool = Silhouette::of(tool);
            let clear = stock.clear_along(&tool, &down, &[1], TOLERANCE);
            clear.expect("clear")[0]
        };
        assert_eq!(clear(&tool), 15.0);
        let mut wide = tool.clone();
        wide.shank_dia = Some(10.0);
        assert!((clear(&wide) - (12.0 + TOLERANCE)).abs() < 1e-5);
        tool.stickout = Some(5.0);
        tool.holder_nose_dia = Some(30.0);
        assert!((clear(&tool) - (14.0 + TOLERANCE)).abs() < 1e-5);
        // Clear of the block's top it ends nothing.
        tool.stickout = Some(6.5);
        assert_eq!(clear(&tool), 15.0);
    }

    #[test]
    fn a_step_that_turns_the_axis_is_given_no_way_that_is_clear() {
        let stock = Stock::new(block(), Some(0.25)).expect("stock");
        let lean = V3::new(0.6, 0.0, 0.8);
        let turning = path(&[pose([3.0, 6.0, 9.0], V3::Z), pose([3.0, 6.0, 8.0], lean)]);
        let clear = stock
            .clear_along(&flat(2.0), &turning, &[0, 1], TOLERANCE)
            .expect("clear");
        assert_eq!(clear, [0.0, 0.0]);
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
