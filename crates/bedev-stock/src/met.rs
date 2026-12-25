//! Which steps of a path meet material.
//!
//! Cutting a step makes the stock's field the greater of itself and the
//! negated distance to the step's sweep. A step meets material when that
//! raises what some cell of material holds by more than a tolerance.
//! The path's steps are taken in order, and what each raises is kept, so
//! that a step is judged against the stock as the steps before it left
//! it without the stock being cut again for each.

use std::cell::Cell;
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

/// What each cell that the pieces of a longer step have raised held
/// before the first of them, by the cell's number.
type Held = HashMap<u64, f32, BuildHasherDefault<CellHasher>>;

/// Which of the 64 cubes of eight cells that a cube of eight cells a
/// side is made of hold a cell of material, a bit for each, x fastest.
fn material_in(cells: &[f32; 512]) -> u64 {
    let mut cubes = 0;
    for (at, value) in cells.iter().enumerate() {
        if *value < 0.0 {
            cubes |= 1 << cube_of(at);
        }
    }
    cubes
}

/// The cube of eight cells a cell is in, of the 64 that the cube of
/// eight cells a side it is in is made of: both counted x fastest.
fn cube_of(at: usize) -> usize {
    let (i, j, k) = (at % 8, at / 8 % 8, at / 64);
    (k / 2 * 4 + j / 2) * 4 + i / 2
}

/// A cube of eight cells a side, as the steps of a path so far leave it.
struct Cube {
    /// What each cell holds now, x fastest.
    now: [f32; 512],
    /// Which of its 64 cubes of eight cells hold material now, as
    /// `material_in` marks them.
    material: u64,
}

/// What the cells a path's steps have come near hold now, a cube of
/// eight cells a side at a time: a brick of the stock, or as much of a
/// cube that is all material. A cube is kept from the first time a step
/// comes near it.
#[derive(Default)]
struct Raised {
    /// Where in `cubes` each cube is, by the number of its least cell.
    places: HashMap<u64, usize, BuildHasherDefault<CellHasher>>,
    cubes: Vec<Cube>,
}

impl Raised {
    /// Where the cube whose least cell has this `number` is kept. A cube
    /// not kept yet is kept as it was when the path began: holding
    /// `began`, or without it `deep` in every cell.
    fn place(&mut self, number: u64, began: Option<&[f32; 512]>, deep: f32) -> usize {
        let next = self.cubes.len();
        let place = *self.places.entry(number).or_insert(next);
        if place == next {
            self.cubes.push(match began {
                Some(began) => Cube {
                    now: *began,
                    material: material_in(began),
                },
                None => Cube {
                    now: [deep; 512],
                    material: if deep < 0.0 { u64::MAX } else { 0 },
                },
            });
        }
        place
    }

    /// Has the cell `at` of the cube kept at `place` hold `value`.
    fn raise(&mut self, place: usize, at: usize, value: f32) {
        let cube = &mut self.cubes[place];
        cube.now[at] = value;
        if value >= 0.0 {
            // The cell's cube of eight may hold no material now.
            let least = at - (at % 2 + at / 8 % 2 * 8 + at / 64 % 2 * 64);
            let material = [0, 1, 8, 9, 64, 65, 72, 73]
                .iter()
                .any(|off| cube.now[least + off] < 0.0);
            if !material {
                cube.material &= !(1 << cube_of(at));
            }
        }
    }
}

/// What a walk over the cells a sweep comes near is for.
trait Taking {
    /// Turns to a cube of eight cells a side, the cube whose least cell
    /// has this `number`: a brick that held `began` when the path began,
    /// or without it a cube all deep in material. Says which of its 64
    /// cubes of eight cells hold material now, as `material_in` marks
    /// them.
    fn turn_to(&mut self, number: u64, began: Option<&[f32; 512]>) -> u64;

    /// What the cell `at` of the cube turned to holds now.
    fn now(&self, at: usize) -> f32;

    /// Whether anything is taken of a cell of material that holds `now`
    /// by a sweep `d` from its centre.
    fn wants(&self, d: f64, now: f32) -> bool;

    /// Takes in a cell it wants, the cell `at` of the cube turned to.
    fn take(&mut self, number: u64, at: usize, centre: P3, d: f64, now: f32);
}

/// A cube of a walk, which may be all inside the sweep of the step
/// before. That is asked only when a cell of the cube is wanted, and
/// then once: of the cubes round it first, the largest before the rest.
struct Cleared<'a> {
    /// The cube this one is an eighth of.
    around: Option<&'a Cleared<'a>>,
    centre: P3,
    /// No cell centre of the cube is farther than this from the cube's.
    reach: f64,
    known: Cell<Option<bool>>,
}

impl Cleared<'_> {
    /// Whether the sweep is found to hold every cell centre of this cube
    /// or of a cube round it.
    fn by(&self, before: &Stamp) -> bool {
        if let Some(known) = self.known.get() {
            return known;
        }
        let cleared = self.around.is_some_and(|around| around.by(before))
            || before.distance(self.centre) < -self.reach;
        self.known.set(Some(cleared));
        cleared
    }
}

/// Whether a cube of two or four cells a side, from the cell `min` of the
/// stock, has any of the cubes of eight cells marked in `material`.
fn any_in(material: u64, min: [usize; 3], cells: usize) -> bool {
    let from = min.map(|m| m % 8 / 2);
    let each = 0..cells / 2;
    each.clone().any(|k| {
        each.clone().any(|j| {
            each.clone().any(|i| {
                let at = ((from[2] + k) * 4 + from[1] + j) * 4 + from[0] + i;
                material & (1 << at) != 0
            })
        })
    })
}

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
    /// Has `taking` take every cell it wants of a cube of the stock that
    /// the sweep comes within the band of, but those in a cube the sweep
    /// of the step before holds all of.
    ///
    /// A cell that holds no material now is wanted by nothing, so it is
    /// passed over before anything is measured from its centre, and so
    /// is a cube of two or four cells a side that holds none. `material`
    /// is the cubes of eight cells that hold some, in the cube of eight
    /// cells a side that the cube is in.
    fn walk<T: Taking>(
        &self,
        node: &Node,
        min: [usize; 3],
        cells: usize,
        material: u64,
        around: Option<&Cleared>,
        taking: &mut T,
    ) {
        if matches!(node, Node::Air) {
            return;
        }
        let stock = self.stock;
        let cell = if cells == 1 {
            let at = ((min[2] % 8) * 8 + min[1] % 8) * 8 + min[0] % 8;
            let now = taking.now(at);
            if now >= 0.0 {
                return;
            }
            Some((at, now))
        } else {
            if cells < 8 && !any_in(material, min, cells) {
                return;
            }
            None
        };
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
        let cleared = Cleared {
            around,
            centre,
            reach,
            known: Cell::new(None),
        };
        let number = ((min[2] * stock.cells + min[1]) * stock.cells + min[0]) as u64;
        if let Some((at, now)) = cell {
            let wanted = taking.wants(d, now);
            if wanted && !self.before.is_some_and(|before| cleared.by(before)) {
                taking.take(number, at, centre, d, now);
            }
            return;
        }
        let material = match node {
            Node::Leaf(brick) if cells == 8 => taking.turn_to(number, Some(brick)),
            Node::Material if cells == 8 => taking.turn_to(number, None),
            _ => material,
        };
        // A brick, or a cube of one value, is divided as a branch is.
        let half = cells / 2;
        for oct in 0..8 {
            let omin = [0, 1, 2].map(|a| min[a] + if oct & (1 << a) != 0 { half } else { 0 });
            let child = match node {
                Node::Branch(ch) => &ch[oct],
                whole => whole,
            };
            self.walk(child, omin, half, material, Some(&cleared), taking);
        }
    }

    /// Has `taking` take every such cell of the stock.
    fn cells<T: Taking>(&self, taking: &mut T) {
        #[cfg(test)]
        if plainly::asked() {
            return self.cells_plainly(taking);
        }
        let root = &self.stock.root;
        self.walk(root, [0; 3], self.stock.cells, u64::MAX, None, taking);
    }
}

/// One step of a path, and what it takes from the cells it comes near.
struct Meeting<'a> {
    tau: f64,
    /// Whether what the step takes is left as it was for the steps after.
    left_out: bool,
    /// Where the step is a piece of a longer one, what each cell its
    /// pieces have raised held before the first of them.
    held: Option<&'a mut Held>,
    /// Whether the pieces so far raise some cell by more than the
    /// tolerance together.
    together: bool,
    tolerance: f64,
    raised: &'a mut Raised,
    /// Where the cube turned to is kept.
    place: usize,
    met: bool,
}

impl Meeting<'_> {
    /// What a cut stores for a cell `d` from a sweep.
    fn swept(&self, d: f64) -> f32 {
        (-d).clamp(-self.tau, self.tau) as f32
    }
}

impl Taking for Meeting<'_> {
    fn turn_to(&mut self, number: u64, began: Option<&[f32; 512]>) -> u64 {
        self.place = self.raised.place(number, began, -self.tau as f32);
        self.raised.cubes[self.place].material
    }

    fn now(&self, at: usize) -> f32 {
        self.raised.cubes[self.place].now[at]
    }

    /// A step takes of a cell what it raises it by.
    fn wants(&self, d: f64, now: f32) -> bool {
        self.swept(d) > now
    }

    fn take(&mut self, number: u64, at: usize, _: P3, d: f64, now: f32) {
        let swept = self.swept(d);
        self.met |= f64::from(swept) - f64::from(now) > self.tolerance;
        if let Some(held) = &mut self.held {
            let first = *held.entry(number).or_insert(now);
            self.together |= f64::from(swept) - f64::from(first) > self.tolerance;
        }
        if !self.left_out {
            self.raised.raise(self.place, at, swept);
        }
    }
}

/// The cells a part of the tool takes more than a tolerance of on its
/// way, with what each holds.
struct Shortening<'a, F: Fn(f64, f32) -> bool> {
    tau: f64,
    raised: &'a mut Raised,
    /// Where the cube turned to is kept.
    place: usize,
    takes: F,
    met: Vec<(P3, f32)>,
}

impl<F: Fn(f64, f32) -> bool> Taking for Shortening<'_, F> {
    fn turn_to(&mut self, number: u64, began: Option<&[f32; 512]>) -> u64 {
        self.place = self.raised.place(number, began, -self.tau as f32);
        self.raised.cubes[self.place].material
    }

    fn now(&self, at: usize) -> f32 {
        self.raised.cubes[self.place].now[at]
    }

    fn wants(&self, d: f64, now: f32) -> bool {
        (self.takes)(d, now)
    }

    fn take(&mut self, _: u64, _: usize, centre: P3, _: f64, now: f32) {
        self.met.push((centre, now));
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
        let mut held = Held::default();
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
                place: 0,
                met: false,
            };
            near.cells(&mut meeting);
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
                clear.push(self.clear_of(&parts, path, k, before, &mut raised, tolerance)?);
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
                place: 0,
                met: false,
            };
            near.cells(&mut meeting);
        }
        Ok(clear)
    }

    /// How far step `k` of a path takes a tool of these parts before one
    /// of them meets material, the cells the steps before it `raised`
    /// holding what they do now. None is raised by this.
    fn clear_of(
        &self,
        parts: &[Arc<Cutter>],
        path: &Path,
        k: usize,
        before: Option<&Stamp>,
        raised: &mut Raised,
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
            let near = Near {
                stock: self,
                sweep: &whole,
                before,
            };
            let mut shortening = Shortening {
                tau: self.tau,
                raised: &mut *raised,
                place: 0,
                takes,
                met: Vec::new(),
            };
            near.cells(&mut shortening);
            // Farther along a step is more swept, so the way is clear up
            // to one place and not past it. A cell that is not met on the
            // way still clear shortens it no more.
            let mut least = whole;
            for (centre, now) in shortening.met {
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

/// The walk with nothing passed over that the sweeps do not pass over
/// themselves, to hold the walk against.
#[cfg(test)]
mod plainly {
    use super::*;

    thread_local! {
        static ASKED: Cell<bool> = const { Cell::new(false) };
    }

    /// Whether this thread's walks are to be made plainly.
    pub(super) fn asked() -> bool {
        ASKED.get()
    }

    /// What `of` gives with every walk it makes made plainly.
    pub(super) fn made<R>(of: impl FnOnce() -> R) -> R {
        ASKED.set(true);
        let made = of();
        ASKED.set(false);
        made
    }

    impl Near<'_> {
        /// Has `taking` take every cell it wants of a cube of the stock
        /// that the sweep comes within the band of, but those the sweep
        /// of the step before holds. Every cube is measured from both
        /// sweeps before it is divided, and every cell before it is
        /// asked about.
        fn walk_plainly<T: Taking>(
            &self,
            node: &Node,
            min: [usize; 3],
            cells: usize,
            taking: &mut T,
        ) {
            if matches!(node, Node::Air) {
                return;
            }
            let stock = self.stock;
            let middle = (cells - 1) as f64 * 0.5;
            let centre = stock.lattice_point(min.map(|m| m as f64 + middle));
            let reach = middle * stock.cell * 3f64.sqrt();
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
            let number = ((min[2] * stock.cells + min[1]) * stock.cells + min[0]) as u64;
            if cells > 1 {
                match node {
                    Node::Leaf(brick) if cells == 8 => taking.turn_to(number, Some(brick)),
                    Node::Material if cells == 8 => taking.turn_to(number, None),
                    _ => 0,
                };
                let half = cells / 2;
                for oct in 0..8 {
                    let omin =
                        [0, 1, 2].map(|a| min[a] + if oct & (1 << a) != 0 { half } else { 0 });
                    let child = match node {
                        Node::Branch(ch) => &ch[oct],
                        whole => whole,
                    };
                    self.walk_plainly(child, omin, half, taking);
                }
                return;
            }
            let at = ((min[2] % 8) * 8 + min[1] % 8) * 8 + min[0] % 8;
            let now = taking.now(at);
            if now < 0.0 && taking.wants(d, now) {
                taking.take(number, at, centre, d, now);
            }
        }

        /// Has `taking` take every such cell of the stock.
        pub(super) fn cells_plainly<T: Taking>(&self, taking: &mut T) {
            self.walk_plainly(&self.stock.root, [0; 3], self.stock.cells, taking);
        }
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
    fn a_cube_kept_holds_what_its_cells_were_raised_to_and_knows_where_material_is() {
        let mut seed = 5;
        let mut some = |lo: f64, hi: f64| lo + (hi - lo) * lcg(&mut seed);
        let mut brick = [0f32; 512];
        for value in &mut brick {
            *value = some(-1.0, 0.4) as f32;
        }
        let mut raised = Raised::default();
        for (number, began) in [(0, Some(&brick)), (8, None), (16, Some(&[1.0; 512]))] {
            let mut cells = began.copied().unwrap_or([-1.0; 512]);
            let place = raised.place(number, began, -1.0);
            for _ in 0..3000 {
                assert!(raised.cubes[place].now == cells);
                assert_eq!(raised.cubes[place].material, material_in(&cells));
                // Kept once, wherever it is turned to from.
                assert_eq!(raised.place(number, None, 0.5), place);
                let at = some(0.0, 512.0) as usize;
                let to = cells[at].max(some(-1.0, 1.0) as f32);
                cells[at] = to;
                raised.raise(place, at, to);
            }
            // Most of the cubes of eight that held material hold none.
            let (began, left) = (began.map_or(u64::MAX, material_in), material_in(&cells));
            assert!(left.count_ones() * 2 <= began.count_ones(), "{number}");
        }
        assert_eq!(raised.cubes.len(), 3);
    }

    #[test]
    fn what_is_passed_over_unmeasured_changes_nothing_that_is_said() {
        let blank = Stock::new(block(), Some(0.5)).expect("stock");
        let cut = blank.cut(&ball(2.0), &crate::tests::slot()).expect("cut");
        let drawn = Silhouette::Profile {
            pts: [(0.0, 0.0), (2.0, 2.0), (2.0, 5.0), (1.0, 5.0), (1.0, 9.0)]
                .map(|(r, h)| bedev_tool::Pt { r, h })
                .to_vec(),
            shank_r: 1.0,
        };
        let mut seed = 11;
        let (mut met_some, mut met_none, mut ended, mut turned) = (0, 0, 0, 0);
        for case in 0..48 {
            let mut some = |lo: f64, hi: f64| lo + (hi - lo) * lcg(&mut seed);
            let stock = if case % 2 == 0 { &blank } else { &cut };
            let tool = match case % 6 {
                0 => flat(some(1.0, 3.0)),
                1 => ball(some(1.0, 3.0)),
                2 => cornered(some(1.5, 3.0), 1.0, None),
                3 => crate::sweep::tests::fluted(some(1.0, 3.0), false, 4.0),
                4 => crate::sweep::tests::fluted(2.0, true, 1.5),
                _ => drawn.clone(),
            };
            // A way that goes over its own steps, along, down and up
            // and aslant, its axis leaning and now and then turning.
            let lean = V3::new(some(-0.4, 0.4), some(-0.4, 0.4), 1.0);
            let mut axis = lean.unit().expect("a direction");
            let mut poses: Vec<Pose> = Vec::new();
            for _ in 0..14 {
                let at = [some(-3.0, 19.0), some(-3.0, 15.0), some(-6.0, 2.0)];
                let mut next = pose(at, axis);
                if let Some(last) = poses.last().copied() {
                    let kind = some(0.0, 7.0);
                    if kind < 1.0 {
                        next = poses[poses.len().saturating_sub(2)];
                    } else if kind < 2.0 {
                        next.tip = last.tip + axis * some(-3.0, 3.0);
                    } else if kind < 3.0 {
                        next.tip = last.tip + V3::new(some(-9.0, 9.0), some(-9.0, 9.0), 0.0);
                    } else if kind < 3.5 {
                        next.tip = last.tip + V3::new(0.004, 0.0, -0.004);
                    } else if kind < 4.5 {
                        let turn = V3::new(some(-0.08, 0.08), some(-0.08, 0.08), 0.0);
                        axis = (axis + turn).unit().expect("a direction");
                        next.axis = axis;
                        turned += 1;
                    }
                }
                poses.push(next);
            }
            let way = path(&poses);
            let left_out: Vec<bool> = (0..9).map(|_| some(0.0, 1.0) < 0.3).collect();
            let mut lasts: Vec<usize> = (0..13).filter(|_| some(0.0, 1.0) < 0.4).collect();
            lasts.push(13);
            let moves: Vec<usize> = (0..14).filter(|_| some(0.0, 1.0) < 0.5).collect();
            let all = || {
                (
                    stock.met_by(&tool, &way, TOLERANCE),
                    stock.met_without(&tool, &way, &left_out, TOLERANCE),
                    stock.met_in_pieces(&tool, &way, &lasts, TOLERANCE),
                    stock
                        .clear_along(&tool, &way, &moves, TOLERANCE)
                        .map(|clear| clear.iter().map(|c| c.to_bits()).collect::<Vec<u64>>()),
                )
            };
            let said = all();
            assert_eq!(said, plainly::made(all), "case {case}");
            let (met, clear) = (said.0.expect("met"), said.3.expect("clear"));
            met_some += met.iter().filter(|met| **met).count();
            met_none += met.iter().filter(|met| !**met).count();
            ended += moves
                .iter()
                .zip(clear)
                .filter(|(k, clear)| {
                    let step = poses[**k].tip - poses[k.saturating_sub(1)].tip;
                    f64::from_bits(*clear) < step.length()
                })
                .count();
        }
        assert!(met_some > 100 && met_none > 100, "{met_some} {met_none}");
        assert!(ended > 20 && turned > 40, "{ended} {turned}");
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
