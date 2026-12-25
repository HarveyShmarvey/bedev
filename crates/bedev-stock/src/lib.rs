//! Material state. Each operation takes one and returns one.
//!
//! The stock is a signed distance field: negative in material, positive in
//! air, and occupancy is the sign. It starts as a blank. Cutting it with a
//! tool along a path removes the solid the tool's cutting part sweeps, one
//! stamp for each step of the path: the field becomes the greater of
//! itself and the negated distance to the sweep.
//!
//! The field is kept in an octree over a cube that holds the blank. A cube
//! of the tree that is certainly all air or all material is one node. Only
//! cubes near the surface are divided down to bricks of 8x8x8 cells, each
//! holding the distance at its cell centres, clamped to a band either side
//! of the surface. Subtrees are shared between a stock and the stocks cut
//! from it, so keeping every state of a program costs what changed.
//!
//! The stock and the paths that cut it are in one frame, the part's,
//! however the part is held on a machine. So the stock one setup leaves
//! is the stock the next starts from, as it is.
//!
//! A check that has to know what a path met on its way asks for the
//! path's sweeps, one solid for each step, for the cells of material
//! inside a solid, and for which steps of a path meet material.

mod met;
mod surface;
mod sweep;
mod threads;

pub use surface::{Surface, SurfacePiece, SurfacePieces};
pub use threads::{most_threads, side_by_side};

use bedev_math::{P3, V3};
use bedev_path::Path;
use bedev_tool::Silhouette;
use std::fmt;
use std::sync::Arc;
use sweep::{Cutter, Reach, Stamp};

/// Cells along the blank's longest edge when no cell size is asked for.
pub const DEFAULT_CELLS: f64 = 256.0;

/// How close to material the search for the stock's top stops.
const TOP_EPS: f64 = 1e-9;

/// How many stops the search for the stock's top makes at most.
const TOP_STOPS: usize = 10_000;

/// The most cells along the cube's edge.
const MAX_CELLS: usize = 1 << 14;

/// How far either side of the surface distances are kept, in cells. One so
/// that both cells either side of a crossing hold a distance and not a
/// clamp, and one spare.
const TAU_CELLS: f64 = 2.0;

/// The shape the stock starts as.
#[derive(Clone, Debug, PartialEq)]
pub enum Blank {
    /// A box with its edges along the frame's axes, between two corners.
    Box { min: P3, max: P3 },
    /// A cylinder from the centre of its base along a unit `axis`.
    Cylinder {
        base: P3,
        axis: V3,
        radius: f64,
        height: f64,
    },
}

impl Blank {
    /// Whether the blank's numbers describe a solid: finite, with volume,
    /// and a cylinder's axis of unit length.
    pub fn check(&self) -> Result<(), StockError> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        match self {
            Blank::Box { min, max } => {
                let (lo, hi) = (to_array(*min), to_array(*max));
                let solid = (0..3).all(|a| lo[a].is_finite() && positive(hi[a] - lo[a]));
                solid.then_some(()).ok_or(StockError::NoVolume)
            }
            Blank::Cylinder {
                base,
                axis,
                radius,
                height,
            } => {
                let placed = to_array(*base).iter().all(|v| v.is_finite());
                if !(placed && positive(*radius) && positive(*height)) {
                    return Err(StockError::NoVolume);
                }
                is_unit(*axis).then_some(()).ok_or(StockError::BlankAxis)
            }
        }
    }

    /// The corners of a box that holds the blank, its edges along the
    /// frame's axes: the least and the greatest.
    pub fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        match self {
            Blank::Box { min, max } => (to_array(*min), to_array(*max)),
            Blank::Cylinder {
                base,
                axis,
                radius,
                height,
            } => {
                let (a, b) = (to_array(*base), to_array(*base + *axis * *height));
                let u = [axis.x, axis.y, axis.z];
                // A disc across the axis reaches this far along each of
                // the frame's axes.
                let reach = u.map(|c| radius * (1.0 - c * c).max(0.0).sqrt());
                (
                    [0, 1, 2].map(|i| a[i].min(b[i]) - reach[i]),
                    [0, 1, 2].map(|i| a[i].max(b[i]) + reach[i]),
                )
            }
        }
    }

    /// Signed distance to the blank, negative inside.
    pub fn distance(&self, p: P3) -> f64 {
        let gaps: [f64; 3] = match self {
            Blank::Box { min, max } => [
                (min.x - p.x).max(p.x - max.x),
                (min.y - p.y).max(p.y - max.y),
                (min.z - p.z).max(p.z - max.z),
            ],
            Blank::Cylinder {
                base,
                axis,
                radius,
                height,
            } => {
                let v = p - *base;
                let h = v.dot(*axis);
                let rho = (v.dot(v) - h * h).max(0.0).sqrt();
                // One distance across the axis; the third gap never limits.
                [rho - radius, (-h).max(h - height), f64::NEG_INFINITY]
            }
        };
        if gaps.iter().all(|g| *g <= 0.0) {
            gaps.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        } else {
            let out = gaps.map(|g| g.max(0.0));
            (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt()
        }
    }
}

/// Why a stock could not be made or cut.
#[derive(Clone, Debug, PartialEq)]
pub enum StockError {
    /// The blank has no volume, or a size or place that is not a number.
    NoVolume,
    /// The blank's axis is not a unit vector.
    BlankAxis,
    /// The cell size asked for is not a positive number.
    CellSize,
    /// A pose of the path is not finite, or its axis is not a unit vector.
    /// `step` counts from zero.
    Pose { step: usize },
    /// The tool axis turns too far in the move arriving at `step` to be
    /// simulated at the stock's cell size.
    TurnTooCoarse { step: usize },
}

impl fmt::Display for StockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StockError::NoVolume => write!(f, "the blank has no volume"),
            StockError::BlankAxis => write!(f, "the blank's axis is not a unit vector"),
            StockError::CellSize => write!(f, "the stock's cell size must be a positive number"),
            StockError::Pose { step } => write!(
                f,
                "step {step} of the path has a pose that is not finite or an axis that is not a unit vector"
            ),
            StockError::TurnTooCoarse { step } => write!(
                f,
                "the tool axis turns too far in the move arriving at step {step} to be simulated at the stock's cell size: the path must take the turn in smaller steps"
            ),
        }
    }
}

impl std::error::Error for StockError {}

/// As many sweeps as make a cut worth more than one thread.
const MANY_SWEEPS: usize = 32;

/// How much farther than its place says a sweep's box is taken to reach
/// when a sweep is passed over by it, in millimetres: far over what
/// rounding puts into either.
const BOX_SLACK: f64 = 1e-6;

fn to_array(p: P3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn to_point(p: [f64; 3]) -> P3 {
    P3::new(p[0], p[1], p[2])
}

fn is_unit(v: V3) -> bool {
    let len = v.length();
    len.is_finite() && (len - 1.0).abs() <= 1e-9
}

/// Puts the bricks given in place of the tree's, in the order of its
/// eighths, depth first.
fn set_bricks(node: &mut Node, bricks: &mut impl Iterator<Item = Arc<[f32; 512]>>) {
    match node {
        Node::Leaf(brick) => {
            if let Some(next) = bricks.next() {
                *brick = next;
            }
        }
        Node::Branch(children) => {
            for child in Arc::make_mut(children) {
                set_bricks(child, bricks);
            }
        }
        Node::Air | Node::Material => {}
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Air,
    Material,
    /// One 8x8x8 brick of cells, x fastest.
    Leaf(Arc<[f32; 512]>),
    Branch(Arc<[Node; 8]>),
}

/// Where two stocks differ: the stamps one has and the other lacks. `None`
/// is everywhere.
#[derive(Clone, Debug)]
pub struct Changed(Option<Vec<Stamp>>);

impl Changed {
    /// Whether a value within `reach` of the box `lo..hi` may differ
    /// between the two stocks. A stamp's distance is 1-Lipschitz, so one
    /// that reads more than the band plus the box's half diagonal at the
    /// box's centre reads past the band all through it, and a stamp past
    /// the band moves no stored value.
    fn touches(&self, lo: [f64; 3], hi: [f64; 3], reach: f64) -> bool {
        let Some(stamps) = &self.0 else { return true };
        let centre = to_point([0, 1, 2].map(|a| (lo[a] + hi[a]) * 0.5));
        let pad = reach + 0.5 * (to_point(hi) - to_point(lo)).length();
        stamps
            .iter()
            .any(|s| s.intersects(lo, hi, pad + s.eps) && s.distance(centre) <= pad + s.eps)
    }
}

/// The solid something round sweeps in one step of a path: the cutting
/// part of a tool, or a rod that stands on the tool's axis.
#[derive(Clone, Debug)]
pub struct Sweep(Stamp);

impl Sweep {
    /// The signed distance from `p` to the solid, negative inside it. It
    /// changes by no more than the distance moved and never overstates.
    /// On a step that turns the tool axis, a point nearer the outside of
    /// the solid than a quarter of a cell may read as outside.
    pub fn distance(&self, p: P3) -> f64 {
        self.0.distance(p)
    }

    /// Whether the solid may come within `pad` of `p`. Where it says no,
    /// `distance` is more than `pad`.
    pub fn near(&self, p: P3, pad: f64) -> bool {
        let q = to_array(p);
        self.0.intersects(q, q, pad + self.0.eps)
    }
}

/// Material that [`Stock::material_inside`] found inside a solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inside {
    /// One cell with material at its centre, and its centre inside the
    /// solid: the cell's index along each axis, its centre, the stored
    /// distance there and the solid's distance there.
    Cell {
        at: [usize; 3],
        centre: P3,
        value: f32,
        solid: f64,
    },
    /// A cube of cells, every one of material deeper than the band and
    /// with its centre inside the solid: the least index along each axis
    /// and the cells along the cube's edge.
    Cube { min: [usize; 3], cells: usize },
}

/// The material that remains.
#[derive(Clone, Debug)]
pub struct Stock {
    blank: Blank,
    /// The cube's least corner. Its side is `cells * cell`.
    origin: [f64; 3],
    /// Cells along the cube's edge: a power of two, at least 8.
    cells: usize,
    /// A cell's side, millimetres.
    cell: f64,
    /// Stored distances lie in `[-tau, tau]`.
    tau: f64,
    root: Node,
    /// Every sweep cut from the blank so far, in order.
    stamps: Vec<Stamp>,
    /// How many times this stock has been cut.
    cuts: usize,
}

/// A solid a field is to hold: its signed distance, negative inside, and
/// the most that may change by over the distance moved, in millimetres.
struct Solid<'a> {
    distance: &'a (dyn Fn(P3) -> f64 + Sync),
    unsteady_by: f64,
}

/// The stock a cut is made in, as the stock it leaves is built from it.
struct Before {
    /// Where the cut changes it.
    changed: Changed,
    /// How many sweeps it has. The cut's own come after them.
    stamps: usize,
}

impl Stock {
    /// The side of a cell of the stock [`Stock::new`] makes of a blank,
    /// in millimetres, without making it.
    pub fn cell_of_blank(blank: &Blank, cell: Option<f64>) -> Result<f64, StockError> {
        let (side, cells) = Stock::divided(blank, cell)?;
        Ok(side / cells as f64)
    }

    /// A blank's longest edge and the cells it is divided into.
    fn divided(blank: &Blank, cell: Option<f64>) -> Result<(f64, usize), StockError> {
        blank.check()?;
        let (lo, hi) = blank.bounds();
        let side = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
        let target = match cell {
            Some(c) if c.is_finite() && c > 0.0 => c,
            Some(_) => return Err(StockError::CellSize),
            None => side / DEFAULT_CELLS,
        };
        let mut cells: usize = 8;
        while side / cells as f64 > target && cells < MAX_CELLS {
            cells *= 2;
        }
        Ok((side, cells))
    }

    /// An uncut blank. `cell` is the greatest cell size wanted, in
    /// millimetres; the cells divide the blank's longest edge by a power of
    /// two. Without one the longest edge is divided into 256.
    pub fn new(blank: Blank, cell: Option<f64>) -> Result<Stock, StockError> {
        let (side, cells) = Stock::divided(&blank, cell)?;
        let (lo, _) = blank.bounds();
        let cell = side / cells as f64;
        let mut stock = Stock {
            blank,
            origin: lo,
            cells,
            cell,
            tau: TAU_CELLS * cell,
            root: Node::Air,
            stamps: Vec::new(),
            cuts: 0,
        };
        stock.root = stock.build_node(lo, cells, &[], None);
        Ok(stock)
    }

    /// The stock after `tool` has followed `path`: what this stock holds,
    /// less everything the tool's cutting part swept. Every step removes
    /// material, a reposition as much as a cut, because the tool went
    /// there. The first step removes what the tool occupies standing at
    /// its pose; how the tool came to it is not in the path.
    pub fn cut(&self, tool: &Silhouette, path: &Path) -> Result<Stock, StockError> {
        let added = self.stamps_of(Arc::new(Cutter::of(tool)), path)?;
        let mut next = Stock {
            stamps: self.stamps.iter().chain(&added).cloned().collect(),
            cuts: self.cuts + 1,
            ..self.clone()
        };
        let all: Vec<usize> = (0..next.stamps.len()).collect();
        let before = Before {
            changed: Changed(Some(added)),
            stamps: self.stamps.len(),
        };
        next.root = next.build_node(next.origin, next.cells, &all, Some((&self.root, &before)));
        Ok(next)
    }

    /// The ball round the cube the field is kept in.
    fn reach(&self) -> Reach {
        let half = 0.5 * self.cells as f64 * self.cell;
        Reach {
            centre: to_point(self.origin.map(|o| o + half)),
            radius: half * 3f64.sqrt(),
            cell: self.cell,
        }
    }

    /// The sweep of `cutter` for each step of `path`, as this stock's next
    /// cut would stamp them.
    fn stamps_of(&self, cutter: Arc<Cutter>, path: &Path) -> Result<Vec<Stamp>, StockError> {
        let reach = self.reach();
        let mut stamps = Vec::with_capacity(path.steps.len());
        for (i, step) in path.steps.iter().enumerate() {
            let pose = &step.pose;
            if !(to_array(pose.tip).iter().all(|v| v.is_finite()) && is_unit(pose.axis)) {
                return Err(StockError::Pose { step: i });
            }
            let from = if i == 0 {
                pose
            } else {
                &path.steps[i - 1].pose
            };
            let stamp = Stamp::new(self.cuts, i, cutter.clone(), from, pose, &reach);
            stamps.push(stamp.ok_or(StockError::TurnTooCoarse { step: i })?);
        }
        Ok(stamps)
    }

    /// What the cutting part of `tool` sweeps in each step of `path`: the
    /// solids [`Stock::cut`] removes, one for each step and in their
    /// order. The first is the tool standing at the first pose.
    pub fn cutting_sweeps(&self, tool: &Silhouette, path: &Path) -> Result<Vec<Sweep>, StockError> {
        let stamps = self.stamps_of(Arc::new(Cutter::of(tool)), path)?;
        Ok(stamps.into_iter().map(Sweep).collect())
    }

    /// What a rod on the tool's axis sweeps in each step of `path`, one
    /// solid for each step and in their order. The rod has a `radius` and
    /// stands from `bottom` above the tip to `top` above it, or without
    /// end. A rod with no radius or no height sweeps nothing that holds a
    /// point.
    pub fn rod_sweeps(
        &self,
        radius: f64,
        bottom: f64,
        top: Option<f64>,
        path: &Path,
    ) -> Result<Vec<Sweep>, StockError> {
        let stamps = self.stamps_of(Arc::new(Cutter::rung(radius, bottom, top)), path)?;
        Ok(stamps.into_iter().map(Sweep).collect())
    }

    /// Where this stock differs from another. Two stocks of one blank at
    /// one cell size differ only near the sweeps they do not share.
    pub fn changed_from(&self, other: &Stock) -> Changed {
        if self.blank != other.blank || self.cells != other.cells {
            return Changed(None);
        }
        let shared = self
            .stamps
            .iter()
            .zip(&other.stamps)
            .take_while(|(a, b)| a == b)
            .count();
        let differing = self.stamps[shared..].iter().chain(&other.stamps[shared..]);
        Changed(Some(differing.cloned().collect()))
    }

    /// The distance at `p` from the blank and the stamps listed, not
    /// clamped. Taking the greater of the blank's distance and each negated
    /// sweep distance understates the distance to material and never
    /// overstates it, and stays 1-Lipschitz.
    fn raw_value(&self, p: P3, which: &[usize]) -> f64 {
        let mut f = self.blank.distance(p);
        for &i in which {
            f = f.max(-self.stamps[i].distance(p));
        }
        f
    }

    /// What `raw_value` gives at a point of the cube the field is kept in,
    /// or, where that is more than `enough`, something that is too.
    ///
    /// A sweep is no nearer than the box that holds it, so one whose box is
    /// farther off than the depth in material found so far does not decide.
    fn value_up_to(&self, p: P3, which: &[usize], enough: f64) -> f64 {
        let q = to_array(p);
        let mut f = self.blank.distance(p);
        for &i in which {
            if f > enough {
                return f;
            }
            let s = &self.stamps[i];
            if s.box_distance(q) <= s.eps + BOX_SLACK - f.min(0.0) {
                f = f.max(-s.distance(p));
            }
        }
        f
    }

    /// The sweeps among those listed that may raise a value kept in a brick
    /// centred at `centre`, each after how far it is from there at least,
    /// the nearest first.
    fn nearest_first(&self, centre: P3, which: &[usize]) -> Vec<(f64, usize)> {
        let reach = self.tau + 3.5 * self.cell * 3f64.sqrt();
        let q = to_array(centre);
        let mut near: Vec<(f64, usize)> = which
            .iter()
            .filter(|&&i| {
                let s = &self.stamps[i];
                s.box_distance(q) <= reach + s.eps + BOX_SLACK
            })
            .map(|&i| (self.stamps[i].least_from(centre), i))
            .filter(|(least, _)| *least <= reach)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near
    }

    /// The value kept for a cell centred at `p` that held `value` before
    /// the sweeps given: the greatest of that and each negated sweep
    /// distance, clamped to the band. The sweeps are as `nearest_first`
    /// gives them for a point `off` from `p`: once one is too far from
    /// there to raise the value, so is every one after it.
    fn stored(&self, value: f32, p: P3, off: f64, near: &[(f64, usize)]) -> f32 {
        let most = self.tau as f32;
        let mut value = value;
        for &(least, i) in near {
            if value >= most {
                return most;
            }
            if off - least <= f64::from(value) {
                return value;
            }
            let swept = -self.stamps[i].distance(p);
            value = value.max(swept.clamp(-self.tau, self.tau) as f32);
        }
        value
    }

    /// `old` is the same cube of the stock this one is cut from, with
    /// what the cut adds. A cube out of reach of all of that is the
    /// earlier stock's, shared. In any other, what the earlier stock
    /// holds for a cell is the greatest of the blank and every sweep it
    /// had, so only the sweeps added are measured. Clamping and rounding
    /// keep the order of two values, so the greatest of stored values is
    /// the stored greatest, to the bit.
    fn build_node(
        &self,
        min: [f64; 3],
        node_cells: usize,
        stamps: &[usize],
        old: Option<(&Node, &Before)>,
    ) -> Node {
        let side = node_cells as f64 * self.cell;
        let half_diag = side * 0.5 * 3f64.sqrt();
        let hi = min.map(|v| v + side);
        if let Some((node, before)) = old {
            // What is air stays air.
            if matches!(node, Node::Air) || !before.changed.touches(min, hi, self.tau) {
                return node.clone();
            }
        }

        // A stamp left out reads more than the band plus the half diagonal
        // plus its own understatement everywhere in the cube, so it can
        // neither reach the band nor win the comparison inside it.
        let local: Vec<usize> = stamps
            .iter()
            .copied()
            .filter(|&i| {
                let s = &self.stamps[i];
                s.intersects(min, hi, self.tau + half_diag + s.eps)
            })
            .collect();

        // The field is 1-Lipschitz, so the value at the centre and the
        // half diagonal bracket every value in the cube.
        let middle = to_point(min.map(|v| v + side * 0.5));
        let centre = self.value_up_to(middle, &local, self.tau + half_diag + BOX_SLACK);
        if centre - half_diag > self.tau {
            return Node::Air;
        }
        if centre + half_diag < -self.tau {
            return Node::Material;
        }
        if node_cells == 8 {
            let (held, added) = match old {
                Some((Node::Leaf(held), before)) => (Some(&**held), before.stamps),
                Some((Node::Material, before)) => (Some(&[-self.tau as f32; 512]), before.stamps),
                _ => (None, 0),
            };
            let measured = &local[local.partition_point(|&i| i < added)..];
            let near = self.nearest_first(middle, measured);
            let mut brick = [0f32; 512];
            for k in 0..8 {
                for j in 0..8 {
                    for i in 0..8 {
                        let p = [i, j, k].map(|n| (n as f64 + 0.5) * self.cell);
                        let p = to_point([min[0] + p[0], min[1] + p[1], min[2] + p[2]]);
                        let at = (k * 8 + j) * 8 + i;
                        let off = (p - middle).length();
                        brick[at] = match held {
                            Some(held) => self.stored(held[at], p, off, &near),
                            None => {
                                let blank = self.blank.distance(p).clamp(-self.tau, self.tau);
                                self.stored(blank as f32, p, off, &near)
                            }
                        };
                    }
                }
            }
            return Node::Leaf(Arc::new(brick));
        }
        let half_cells = node_cells / 2;
        let hs = half_cells as f64 * self.cell;
        let child = |oct: usize| {
            let omin = [0, 1, 2].map(|a| min[a] + if oct & (1 << a) != 0 { hs } else { 0.0 });
            let old = match old {
                Some((Node::Branch(ch), before)) => Some((&ch[oct], before)),
                // A cube of one value is that value in each eighth.
                Some((whole, before)) => Some((whole, before)),
                None => None,
            };
            self.build_node(omin, half_cells, &local, old)
        };
        // The eighths of the whole cube are built at once when there is
        // enough to build: none depends on another.
        let added = local.len() - old.map_or(0, |(_, b)| local.partition_point(|&i| i < b.stamps));
        let children: [Node; 8] = if node_cells == self.cells && added >= MANY_SWEEPS {
            <[Node; 8]>::try_from(side_by_side(8, child))
                .unwrap_or_else(|_| unreachable!("eight eighths were built"))
        } else {
            std::array::from_fn(child)
        };
        Node::Branch(Arc::new(children))
    }

    /// A field over this stock's cells that holds a solid's distance,
    /// clamped to the band, in place of the blank's and the sweeps'.
    /// Which cubes are bricks is settled first, and the bricks are then
    /// measured side by side. The solid's distance changes by no more
    /// than the distance moved and `unsteady_by` more.
    fn holding(&self, solid: &(dyn Fn(P3) -> f64 + Sync), unsteady_by: f64) -> Stock {
        let mut bricks = Vec::new();
        let unmeasured = Arc::new([0f32; 512]);
        let solid = Solid {
            distance: solid,
            unsteady_by,
        };
        let mut root = self.solid_node(self.origin, self.cells, &solid, &unmeasured, &mut bricks);
        let solid = solid.distance;
        let measured = side_by_side(bricks.len(), |n| {
            let min = bricks[n];
            let mut brick = [0f32; 512];
            for k in 0..8 {
                for j in 0..8 {
                    for i in 0..8 {
                        let p = [i, j, k].map(|n| (n as f64 + 0.5) * self.cell);
                        let p = to_point([min[0] + p[0], min[1] + p[1], min[2] + p[2]]);
                        brick[(k * 8 + j) * 8 + i] = solid(p).clamp(-self.tau, self.tau) as f32;
                    }
                }
            }
            Arc::new(brick)
        });
        set_bricks(&mut root, &mut measured.into_iter());
        Stock {
            blank: self.blank.clone(),
            origin: self.origin,
            cells: self.cells,
            cell: self.cell,
            tau: self.tau,
            root,
            stamps: Vec::new(),
            cuts: 0,
        }
    }

    /// The cube of `node_cells` cells from `min` of the field
    /// [`Stock::holding`] makes, its bricks all `unmeasured` and their
    /// least corners added to `bricks` in the order [`set_bricks`] meets
    /// them. No point of the cube is farther than the half diagonal from
    /// its centre, so the value at the centre, the half diagonal and what
    /// the solid's distance is unsteady by bracket every value in the
    /// cube.
    fn solid_node(
        &self,
        min: [f64; 3],
        node_cells: usize,
        solid: &Solid,
        unmeasured: &Arc<[f32; 512]>,
        bricks: &mut Vec<[f64; 3]>,
    ) -> Node {
        let side = node_cells as f64 * self.cell;
        let half_diag = side * 0.5 * 3f64.sqrt();
        let centre = (solid.distance)(to_point(min.map(|v| v + side * 0.5)));
        if centre - half_diag - solid.unsteady_by > self.tau {
            return Node::Air;
        }
        if centre + half_diag + solid.unsteady_by < -self.tau {
            return Node::Material;
        }
        if node_cells == 8 {
            bricks.push(min);
            return Node::Leaf(unmeasured.clone());
        }
        let half_cells = node_cells / 2;
        let hs = half_cells as f64 * self.cell;
        let children: [Node; 8] = std::array::from_fn(|oct| {
            let omin = [0, 1, 2].map(|a| min[a] + if oct & (1 << a) != 0 { hs } else { 0.0 });
            self.solid_node(omin, half_cells, solid, unmeasured, bricks)
        });
        Node::Branch(Arc::new(children))
    }

    /// Cells along the edge of the cube the field is kept in.
    pub fn cells(&self) -> usize {
        self.cells
    }

    /// A cell's side, millimetres.
    pub fn cell(&self) -> f64 {
        self.cell
    }

    /// The greatest distance either side of the surface that is kept,
    /// millimetres. `value` reads no further than this.
    pub fn band(&self) -> f64 {
        self.tau
    }

    /// How many sweeps have been cut from the blank, one for each step of
    /// each path: what one reading of `distance_at` goes through.
    pub fn sweeps_cut(&self) -> usize {
        self.stamps.len()
    }

    /// The blank this stock was cut from.
    pub fn blank(&self) -> &Blank {
        &self.blank
    }

    /// The centre of the cell at an index along each axis.
    pub fn cell_centre(&self, i: usize, j: usize, k: usize) -> P3 {
        to_point(self.lattice_point([i as f64, j as f64, k as f64]))
    }

    /// The point at a cell index that need not be whole. Whole indices
    /// are cell centres, which is where the stored values are true.
    fn lattice_point(&self, p: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|a| self.origin[a] + (p[a] + 0.5) * self.cell)
    }

    /// The stored distance at the cell holding `p`: negative in material,
    /// clamped to the band, and the band's positive end outside the cube.
    pub fn value(&self, p: P3) -> f32 {
        let p = to_array(p);
        let mut at = [0usize; 3];
        for a in 0..3 {
            let t = (p[a] - self.origin[a]) / self.cell;
            if !(t >= 0.0 && t < self.cells as f64) {
                return self.tau as f32;
            }
            at[a] = t as usize;
        }
        let mut node = &self.root;
        let mut cells = self.cells;
        loop {
            match node {
                Node::Air => return self.tau as f32,
                Node::Material => return -self.tau as f32,
                Node::Leaf(brick) => return brick[(at[2] * 8 + at[1]) * 8 + at[0]],
                Node::Branch(ch) => {
                    let half = cells / 2;
                    let oct = (0..3).fold(0, |o, a| o | (usize::from(at[a] >= half) << a));
                    at = at.map(|v| v % half);
                    cells = half;
                    node = &ch[oct];
                }
            }
        }
    }

    /// The index along each axis of the cell holding `p`. `None` outside
    /// the cube the field is kept in.
    pub fn cell_of(&self, p: P3) -> Option<[usize; 3]> {
        let p = to_array(p);
        let mut at = [0usize; 3];
        for a in 0..3 {
            let t = (p[a] - self.origin[a]) / self.cell;
            if !(t >= 0.0 && t < self.cells as f64) {
                return None;
            }
            at[a] = t as usize;
        }
        Some(at)
    }

    /// Calls `visit` for the material inside a solid: every cell whose
    /// stored distance is negative and whose centre the solid holds, once,
    /// alone or in a cube of such cells. Cubes that are all air are passed
    /// over, and so are cubes the solid does not reach.
    ///
    /// `solid` is the solid's signed distance, negative inside. It must
    /// not change by more than the distance moved, or else must never
    /// overstate the distance to the solid's surface on either side.
    pub fn material_inside(&self, solid: &dyn Fn(P3) -> f64, visit: &mut dyn FnMut(Inside)) {
        self.walk_inside(&self.root, [0; 3], self.cells, solid, visit);
    }

    fn walk_inside(
        &self,
        node: &Node,
        min: [usize; 3],
        cells: usize,
        solid: &dyn Fn(P3) -> f64,
        visit: &mut dyn FnMut(Inside),
    ) {
        if matches!(node, Node::Air) {
            return;
        }
        let middle = (cells - 1) as f64 * 0.5;
        let centre = to_point(self.lattice_point(min.map(|m| m as f64 + middle)));
        // No cell centre of the cube is farther than this from the cube's.
        let reach = middle * self.cell * 3f64.sqrt();
        let d = solid(centre);
        if d > reach {
            return;
        }
        let value = match node {
            Node::Branch(_) => None,
            Node::Material if d < -reach => return visit(Inside::Cube { min, cells }),
            Node::Material => Some(-self.tau as f32),
            Node::Leaf(brick) => Some(brick[((min[2] % 8) * 8 + min[1] % 8) * 8 + min[0] % 8]),
            Node::Air => return,
        };
        if let (1, Some(value)) = (cells, value) {
            if value < 0.0 && d < 0.0 {
                visit(Inside::Cell {
                    at: min,
                    centre,
                    value,
                    solid: d,
                });
            }
            return;
        }
        // A brick, or a cube of one value, is divided as a branch is: each
        // eighth of it is read from the same node.
        let half = cells / 2;
        for oct in 0..8 {
            let omin = [0, 1, 2].map(|a| min[a] + if oct & (1 << a) != 0 { half } else { 0 });
            let child = match node {
                Node::Branch(ch) => &ch[oct],
                whole => whole,
            };
            self.walk_inside(child, omin, half, solid, visit);
        }
    }

    /// Whether the cell holding `p` is material.
    pub fn material_at(&self, p: P3) -> bool {
        self.value(p) < 0.0
    }

    /// The distance at exactly `p`, from the blank and every sweep, neither
    /// clamped nor read from a cell. It understates the distance to
    /// material and never overstates it. Outside the cube the field is
    /// kept in, it is the distance to the blank.
    pub fn distance_at(&self, p: P3) -> f64 {
        let q = to_array(p);
        let side = self.cells as f64 * self.cell;
        if (0..3).any(|a| q[a] < self.origin[a] || q[a] > self.origin[a] + side) {
            return self.blank.distance(p);
        }
        // A sweep is no nearer than the box that holds it. So a point
        // outside the box is outside the sweep, by the distance to the box
        // at least, and where that is more than the depth in material found
        // so far the sweep does not decide.
        self.stamps.iter().fold(self.blank.distance(p), |f, s| {
            if s.box_distance(q) > s.eps + BOX_SLACK - f.min(0.0) {
                f
            } else {
                f.max(-s.distance(p))
            }
        })
    }

    /// How far along the unit direction `axis` from `p` the stock's top
    /// lies: the height above `p` below which there is material and above
    /// which there is none. Zero when nothing stands over `p`.
    ///
    /// It is found by coming down from beyond the blank by the distance
    /// to material at each stop, so it is never lower than the true top.
    /// The distance is from the blank and every sweep wherever the stop
    /// is, in the cube the field is kept in or out of it: a way down that
    /// meets the blank's side from outside goes on through what a cut has
    /// taken behind it.
    pub fn top_above(&self, p: P3, axis: V3) -> f64 {
        let (lo, hi) = self.blank.bounds();
        let mut h = 0.0_f64;
        for corner in 0..8 {
            let c = [0, 1, 2].map(|a| if corner >> a & 1 == 0 { lo[a] } else { hi[a] });
            h = h.max((to_point(c) - p).dot(axis));
        }
        // Until the top is met the distance at a stop is more than nothing,
        // so a sweep decides there only if it holds the stop: one whose
        // box the way down does not meet never does. A sweep without a
        // top goes on past its box beyond the field.
        let (start, end) = (to_array(p + axis * h), to_array(p));
        let least = [0, 1, 2].map(|a| start[a].min(end[a]));
        let most = [0, 1, 2].map(|a| start[a].max(end[a]));
        let reach = self.reach();
        let in_field = [p, p + axis * h]
            .iter()
            .all(|&q| (q - reach.centre).length() <= reach.radius);
        let met: Vec<usize> = (0..self.stamps.len())
            .filter(|&i| {
                let s = &self.stamps[i];
                (!in_field && !s.ends()) || s.intersects(least, most, s.eps + BOX_SLACK)
            })
            .collect();
        for _ in 0..TOP_STOPS {
            if h <= 0.0 {
                return 0.0;
            }
            let d = self.raw_value(p + axis * h, &met);
            if d <= TOP_EPS {
                return h;
            }
            h -= d;
        }
        h.max(0.0)
    }

    /// How far material goes on from `p` along the unit direction `way`
    /// before the first air: nothing when `p` is in air.
    ///
    /// It is found by going on from `p` by the depth in material at each
    /// stop, and by `within` where that is less, and then by halving
    /// between the last stop in material and the first in air until they
    /// are `within` apart. So it is never more than stands there but for
    /// a gap of air narrower than `within`, which may be stepped over,
    /// and is less than what stands by no more than `within`.
    pub fn stands_along(&self, p: P3, way: V3, within: f64) -> f64 {
        let (lo, hi) = self.blank.bounds();
        let mut far = 0.0_f64;
        for corner in 0..8 {
            let c = [0, 1, 2].map(|a| if corner >> a & 1 == 0 { lo[a] } else { hi[a] });
            far = far.max((to_point(c) - p).dot(way));
        }
        // Only a sweep whose box the way meets holds a stop on it. A
        // sweep without a top goes on past its box beyond the field.
        let (start, end) = (to_array(p), to_array(p + way * far));
        let least = [0, 1, 2].map(|a| start[a].min(end[a]));
        let most = [0, 1, 2].map(|a| start[a].max(end[a]));
        let reach = self.reach();
        let in_field = [p, p + way * far]
            .iter()
            .all(|&q| (q - reach.centre).length() <= reach.radius);
        let met: Vec<usize> = (0..self.stamps.len())
            .filter(|&i| {
                let s = &self.stamps[i];
                (!in_field && !s.ends()) || s.intersects(least, most, s.eps + BOX_SLACK)
            })
            .collect();
        let step = within.max(TOP_EPS);
        let (mut inside, mut t) = (0.0_f64, 0.0_f64);
        for _ in 0..TOP_STOPS {
            let d = self.raw_value(p + way * t, &met);
            if d >= 0.0 {
                break;
            }
            inside = t;
            t += (-d).max(step);
        }
        // Past the blank's far side all is air.
        let mut air = t;
        while air - inside > step {
            let middle = 0.5 * (inside + air);
            if self.raw_value(p + way * middle, &met) < 0.0 {
                inside = middle;
            } else {
                air = middle;
            }
        }
        inside
    }

    /// Which sweep was the first to hold `p`, and so removed what was
    /// there: the number of the cut it belongs to and of the step within
    /// that cut's path, both from zero. `None` where no sweep holds the
    /// point.
    pub fn first_cut_at(&self, p: P3) -> Option<(usize, usize)> {
        let q = to_array(p);
        self.stamps
            .iter()
            .find(|s| s.intersects(q, q, s.eps) && s.distance(p) < 0.0)
            .map(|s| (s.cut, s.step))
    }

    /// Calls `visit` for every cell whose stored value may differ between
    /// this stock and an `earlier` one: with the cell's centre, the value
    /// the earlier stock holds there and the value this one does. Cubes
    /// the two stocks share are passed over, and so are cubes that are
    /// all air in both or all material in both.
    ///
    /// False, with nothing visited, when the two are not of one blank at
    /// one cell size.
    pub fn rebuilt_since(&self, earlier: &Stock, visit: &mut dyn FnMut(P3, f32, f32)) -> bool {
        if self.blank != earlier.blank || self.cells != earlier.cells {
            return false;
        }
        self.walk_rebuilt(&earlier.root, &self.root, [0; 3], self.cells, visit);
        true
    }

    fn walk_rebuilt(
        &self,
        old: &Node,
        new: &Node,
        min: [usize; 3],
        cells: usize,
        visit: &mut dyn FnMut(P3, f32, f32),
    ) {
        let shared = match (old, new) {
            (Node::Air, Node::Air) | (Node::Material, Node::Material) => true,
            (Node::Leaf(a), Node::Leaf(b)) => Arc::ptr_eq(a, b),
            (Node::Branch(a), Node::Branch(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if shared {
            return;
        }
        if let (Node::Branch(_), _) | (_, Node::Branch(_)) = (old, new) {
            let half = cells / 2;
            for oct in 0..8 {
                fn child(node: &Node, oct: usize) -> &Node {
                    match node {
                        Node::Branch(ch) => &ch[oct],
                        uniform => uniform,
                    }
                }
                let omin = [0, 1, 2].map(|a| min[a] + if oct & (1 << a) != 0 { half } else { 0 });
                self.walk_rebuilt(child(old, oct), child(new, oct), omin, half, visit);
            }
            return;
        }
        // Neither is divided further: each is one value throughout or a
        // brick of this cube's cells.
        let tau = self.tau as f32;
        for k in 0..cells {
            for j in 0..cells {
                for i in 0..cells {
                    let read = |node: &Node| match node {
                        Node::Air => tau,
                        Node::Material => -tau,
                        Node::Leaf(brick) => brick[(k * 8 + j) * 8 + i],
                        Node::Branch(_) => unreachable!("a divided cube was walked into"),
                    };
                    let centre = self.cell_centre(min[0] + i, min[1] + j, min[2] + k);
                    visit(centre, read(old), read(new));
                }
            }
        }
    }

    /// Which sweep reaches deepest past `p`, as the number of the cut it
    /// belongs to and of the step within that cut's path, both from zero.
    /// `None` where no sweep holds the point.
    pub fn cut_at(&self, p: P3) -> Option<(usize, usize)> {
        let q = to_array(p);
        let mut deepest: Option<(f64, &Stamp)> = None;
        for s in &self.stamps {
            if !s.intersects(q, q, s.eps) {
                continue;
            }
            let d = s.distance(p);
            if d < 0.0 && deepest.is_none_or(|(least, _)| d < least) {
                deepest = Some((d, s));
            }
        }
        deepest.map(|(_, s)| (s.cut, s.step))
    }

    /// One stored value by cell index. Outside the cube reads as air, as
    /// `value` does.
    fn sample(&self, i: isize, j: isize, k: isize) -> f32 {
        let n = self.cells as isize;
        if i < 0 || j < 0 || k < 0 || i >= n || j >= n || k >= n {
            return self.tau as f32;
        }
        self.value(self.cell_centre(i as usize, j as usize, k as usize))
    }

    /// The least corner, by cell index, of every brick.
    fn leaves(&self) -> Vec<[usize; 3]> {
        fn walk(node: &Node, min: [usize; 3], node_cells: usize, out: &mut Vec<[usize; 3]>) {
            match node {
                Node::Leaf(_) => out.push(min),
                Node::Branch(ch) => {
                    let half = node_cells / 2;
                    for (oct, child) in ch.iter().enumerate() {
                        let m =
                            [0, 1, 2].map(|a| min[a] + if oct & (1 << a) != 0 { half } else { 0 });
                        walk(child, m, half, out);
                    }
                }
                Node::Air | Node::Material => {}
            }
        }
        let mut out = Vec::new();
        walk(&self.root, [0; 3], self.cells, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sweep::tests::{ball, cornered, flat, fluted, lcg, pose};
    use bedev_math::Portable as _;
    use bedev_path::{Contact, Motion, Pose, SetupId, Step, ToolId};

    pub(crate) fn block() -> Blank {
        Blank::Box {
            min: P3::new(0.0, 0.0, -8.0),
            max: P3::new(16.0, 12.0, 0.0),
        }
    }

    pub(crate) fn path(poses: &[Pose]) -> Path {
        let motion = Motion::Cut {
            contact: Contact::Face,
            feed: 300.0,
        };
        Path {
            setup: SetupId(0),
            tool: ToolId(1),
            steps: poses.iter().map(|&pose| Step { pose, motion }).collect(),
        }
    }

    /// A slot across the block, a plunge and a ramp.
    pub(crate) fn slot() -> Path {
        path(&[
            pose([3.0, 6.0, 2.0], V3::Z),
            pose([3.0, 6.0, -3.0], V3::Z),
            pose([12.0, 6.0, -3.0], V3::Z),
            pose([13.0, 3.0, -5.0], V3::Z),
        ])
    }

    #[test]
    fn a_blank_says_the_cell_its_stock_has_without_making_it() {
        for cell in [None, Some(1.5), Some(0.3)] {
            let said = Stock::cell_of_blank(&block(), cell).expect("a blank");
            assert_eq!(said, Stock::new(block(), cell).expect("a stock").cell());
        }
        // Asked for nothing, the longest edge is divided into the cells
        // stated.
        let said = Stock::cell_of_blank(&block(), None).expect("a blank");
        assert_eq!(said, 16.0 / DEFAULT_CELLS);
        assert!(matches!(
            Stock::cell_of_blank(&block(), Some(0.0)),
            Err(StockError::CellSize)
        ));
    }

    /// Every cell centre of the cube.
    fn cell_centres(stock: &Stock) -> impl Iterator<Item = P3> + '_ {
        let n = stock.cells();
        (0..n * n * n).map(move |at| stock.cell_centre(at % n, at / n % n, at / (n * n)))
    }

    #[test]
    fn a_blank_is_material_inside_and_air_outside() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        assert_eq!((stock.cells(), stock.cell(), stock.band()), (32, 0.5, 1.0));
        assert!(stock.material_at(P3::new(8.0, 6.0, -4.0)));
        assert!(!stock.material_at(P3::new(8.0, 6.0, 0.3)));
        assert!(
            !stock.material_at(P3::new(8.0, 12.3, -4.0)),
            "inside the cube, outside the box"
        );
        assert!(!stock.material_at(P3::new(-50.0, 6.0, -4.0)));
        assert_eq!(stock.distance_at(P3::new(8.0, 6.0, -1.25)), -1.25);
        assert_eq!(stock.distance_at(P3::new(19.0, 6.0, 4.0)), 5.0);
    }

    #[test]
    fn the_top_is_where_material_ends_along_any_direction() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        // From inside the block, up to its top face and across to a side.
        let p = P3::new(8.0, 6.0, -3.0);
        assert!((stock.top_above(p, V3::Z) - 3.0).abs() < 1e-6);
        assert!((stock.top_above(p, V3::X) - 8.0).abs() < 1e-6);
        assert!((stock.top_above(p, -V3::Y) - 6.0).abs() < 1e-6);
        // Nothing stands over a point beside the block, or above it.
        assert_eq!(stock.top_above(P3::new(30.0, 6.0, -3.0), V3::Z), 0.0);
        assert_eq!(stock.top_above(P3::new(8.0, 6.0, 1.0), V3::Z), 0.0);
        // Over the slot the top is the slot's floor.
        let cut = stock.cut(&flat(2.0), &slot()).unwrap();
        let under = P3::new(8.0, 6.0, -6.0);
        assert!((cut.top_above(under, V3::Z) - 3.0).abs() < 1e-6);
        assert!((cut.top_above(P3::new(8.0, 10.0, -6.0), V3::Z) - 6.0).abs() < 1e-6);
    }

    #[test]
    fn material_stands_along_a_direction_as_far_as_the_first_air() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let p = P3::new(8.0, 6.0, -3.0);
        let lean = V3::new(0.6, 0.0, 0.8);
        for (way, far) in [(V3::Z, 3.0), (V3::X, 8.0), (-V3::Y, 6.0), (lean, 3.75)] {
            let stands = stock.stands_along(p, way, 1e-4);
            assert!(
                stands <= far + 1e-9 && stands > far - 1e-4,
                "{way:?} {stands}"
            );
        }
        // Nothing stands from a point in air.
        assert_eq!(stock.stands_along(P3::new(8.0, 6.0, 1.0), V3::Z, 1e-4), 0.0);
        assert_eq!(
            stock.stands_along(P3::new(30.0, 6.0, -3.0), V3::X, 1e-4),
            0.0
        );
        // Across the slot material stands as far as the slot's near wall,
        // where the top the other way is the block's far side.
        let cut = stock.cut(&flat(2.0), &slot()).unwrap();
        let beside = P3::new(8.0, 1.0, -1.0);
        let stands = cut.stands_along(beside, V3::Y, 1e-4);
        assert!(stands <= 3.0 + 1e-9 && stands > 3.0 - 1e-4, "{stands}");
        assert!((cut.top_above(beside, V3::Y) - 11.0).abs() < 1e-6);
        // Under the slot it stands up to the slot's floor.
        let under = P3::new(8.0, 6.0, -6.0);
        let stands = cut.stands_along(under, V3::Z, 1e-4);
        assert!(stands <= 3.0 + 1e-9 && stands > 3.0 - 1e-4, "{stands}");
    }

    #[test]
    fn the_top_is_found_through_a_side_of_the_blank_that_a_cut_has_opened() {
        // A tool that leans out over the block's side and stands in it:
        // straight up its axis the way leaves the block through that
        // side, below the block's top, where the tool has taken what
        // stood behind the side.
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let axis = V3::new(0.0, -0.6, 0.8);
        let stands = pose([8.0, 1.0, -4.0], axis);
        let cut = stock.cut(&flat(2.0), &path(&[stands])).unwrap();
        let under = stands.tip + axis * -3.0;
        assert!((cut.top_above(under, axis) - 3.0).abs() < 1e-6);
        // Before the cut the top there is the block's side.
        let side = 3.0 + 1.0 / 0.6;
        assert!((stock.top_above(under, axis) - side).abs() < 1e-6);
    }

    #[test]
    fn a_cylinder_blank_measures_from_its_own_axis() {
        let axis = V3::new(0.6, 0.0, 0.8);
        let blank = Blank::Cylinder {
            base: P3::new(1.0, 2.0, 3.0),
            axis,
            radius: 5.0,
            height: 20.0,
        };
        let across = V3::Y;
        let mid = P3::new(1.0, 2.0, 3.0) + axis * 10.0;
        assert!((blank.distance(mid) + 5.0).abs() < 1e-12);
        assert!((blank.distance(mid + across * 7.0) - 2.0).abs() < 1e-12);
        assert!((blank.distance(mid + axis * 13.0) - 3.0).abs() < 1e-12);
        let corner = mid + axis * 13.0 + across * 9.0;
        assert!((blank.distance(corner) - 5.0).abs() < 1e-12);
        // The box that holds it holds every point of its two rims.
        let (lo, hi) = blank.bounds();
        let other = axis.cross(across);
        for n in 0..64 {
            let (s, c) = (f64::from(n) * 0.1).psin_cos();
            for end in [0.0, 20.0] {
                let rim =
                    to_array(P3::new(1.0, 2.0, 3.0) + axis * end + (across * c + other * s) * 5.0);
                assert!((0..3).all(|a| rim[a] >= lo[a] - 1e-9 && rim[a] <= hi[a] + 1e-9));
            }
        }
    }

    #[test]
    fn a_blank_or_a_cell_that_makes_no_stock_is_refused() {
        let flat_box = Blank::Box {
            min: P3::ORIGIN,
            max: P3::new(4.0, 0.0, 4.0),
        };
        assert_eq!(
            Stock::new(flat_box, None).unwrap_err(),
            StockError::NoVolume
        );
        let leaning = Blank::Cylinder {
            base: P3::ORIGIN,
            axis: V3::new(0.0, 1.0, 1.0),
            radius: 2.0,
            height: 5.0,
        };
        assert_eq!(
            Stock::new(leaning, None).unwrap_err(),
            StockError::BlankAxis
        );
        for cell in [0.0, -1.0, f64::NAN] {
            assert_eq!(
                Stock::new(block(), Some(cell)).unwrap_err(),
                StockError::CellSize
            );
        }
    }

    #[test]
    fn the_tree_holds_what_evaluating_every_sweep_gives() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let cut = stock.cut(&ball(2.0), &slot()).unwrap();
        let all: Vec<usize> = (0..cut.stamps.len()).collect();
        let mut bricks = 0;
        for p in cell_centres(&cut) {
            let whole = cut.raw_value(p, &all).clamp(-cut.tau, cut.tau) as f32;
            assert_eq!(cut.value(p), whole, "{p:?}");
            bricks += usize::from(whole.abs() < cut.tau as f32);
        }
        assert!(
            bricks > 1000,
            "the comparison read the band, not only the clamps"
        );
    }

    #[test]
    fn a_stock_cut_again_holds_what_measuring_every_sweep_gives() {
        let lean = V3::new(0.0, -0.6, 0.8);
        let turned = path(&[
            pose([4.0, 4.0, 1.0], V3::Z),
            pose([4.0, 4.0, -2.0], V3::Z),
            pose([9.0, 8.0, -3.0], lean),
            pose([12.0, 8.0, -1.0], lean),
        ]);
        let tools = [
            ball(1.5),
            fluted(1.5, false, 5.0),
            cornered(2.0, 0.7, Some(4.0)),
        ];
        let mut cut = Stock::new(block(), Some(0.5)).unwrap();
        for tool in &tools {
            for along in [slot(), turned.clone()] {
                cut = cut.cut(tool, &along).unwrap();
            }
        }
        let all: Vec<usize> = (0..cut.stamps.len()).collect();
        for p in cell_centres(&cut) {
            let whole = cut.raw_value(p, &all).clamp(-cut.tau, cut.tau) as f32;
            assert_eq!(cut.value(p), whole, "{p:?}");
        }
    }

    #[test]
    fn a_point_is_answered_as_measuring_every_sweep_answers_it() {
        let lean = V3::new(0.0, -0.6, 0.8);
        let turned = path(&[pose([4.0, 4.0, -2.0], V3::Z), pose([9.0, 8.0, -3.0], lean)]);
        let stopped = fluted(1.5, false, 5.0);
        assert!(stopped.cutting_top().is_some());
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let cut = stock.cut(&ball(2.0), &slot()).unwrap();
        let cut = cut.cut(&stopped, &turned).unwrap();
        let all: Vec<usize> = (0..cut.stamps.len()).collect();
        let (lo, hi) = cut.blank.bounds();
        let mut state = 7;
        let mut rng = || lcg(&mut state);
        let mut tops = 0;
        for _ in 0..4000 {
            let p = P3::new(rng() * 18.0 - 1.0, rng() * 14.0 - 1.0, rng() * 10.0 - 9.0);
            let q = to_array(p);
            let side = cut.cells as f64 * cut.cell;
            if (0..3).all(|a| q[a] >= cut.origin[a] && q[a] <= cut.origin[a] + side) {
                let whole = cut.raw_value(p, &all);
                assert_eq!(cut.distance_at(p).to_bits(), whole.to_bits(), "{p:?}");
            }
            for axis in [V3::Z, V3::X, lean] {
                // The way down, with every sweep measured at every stop.
                let mut h = 0.0_f64;
                for corner in 0..8 {
                    let c = [0, 1, 2].map(|a| if corner >> a & 1 == 0 { lo[a] } else { hi[a] });
                    h = h.max((to_point(c) - p).dot(axis));
                }
                for _ in 0..TOP_STOPS {
                    if h <= 0.0 {
                        break;
                    }
                    let d = cut.raw_value(p + axis * h, &all);
                    if d <= TOP_EPS {
                        break;
                    }
                    h -= d;
                }
                let h = h.max(0.0);
                assert_eq!(cut.top_above(p, axis).to_bits(), h.to_bits(), "{p:?}");
                tops += usize::from(h > 0.0);
            }
        }
        assert!(tops > 1000, "{tops} ways down met material");
    }

    #[test]
    fn stock_never_grows() {
        let mut stock = Stock::new(block(), Some(0.5)).unwrap();
        let passes = [
            (flat(2.0), slot()),
            (
                ball(1.5),
                path(&[
                    pose([2.0, 2.0, -1.0], V3::Z),
                    pose([14.0, 10.0, -6.0], V3::Z),
                ]),
            ),
            (
                flat(1.0),
                path(&[
                    pose([8.0, 2.0, -2.0], V3::new(0.0, -0.6, 0.8)),
                    pose([8.0, 9.0, -2.0], V3::new(0.2, -0.5, 0.8)),
                ]),
            ),
        ];
        for (tool, path) in &passes {
            let next = stock.cut(tool, path).unwrap();
            let mut removed = 0;
            for p in cell_centres(&stock) {
                assert!(
                    next.value(p) >= stock.value(p),
                    "material appeared at {p:?}"
                );
                removed += usize::from(stock.material_at(p) && !next.material_at(p));
            }
            assert!(removed > 0, "the pass cut something");
            stock = next;
        }
    }

    #[test]
    fn cutting_in_turn_gives_the_stock_built_from_nothing() {
        let blank = Stock::new(block(), Some(0.5)).unwrap();
        let first = blank.cut(&flat(2.0), &slot()).unwrap();
        let across = path(&[
            pose([3.0, 1.0, -2.0], V3::Z),
            pose([3.0, 11.0, -2.0], V3::Z),
        ]);
        let second = first.cut(&ball(1.5), &across).unwrap();

        let all: Vec<usize> = (0..second.stamps.len()).collect();
        let scratch = second.build_node(second.origin, second.cells, &all, None);
        assert!(second.root == scratch);
        // Far from the second pass the first stock's bricks are the very
        // same ones, not copies.
        let (Node::Branch(a), Node::Branch(b)) = (&first.root, &second.root) else {
            panic!("a cut block is not one node");
        };
        let shared = (0..8).filter(|&o| match (&a[o], &b[o]) {
            (Node::Branch(x), Node::Branch(y)) => Arc::ptr_eq(x, y),
            _ => false,
        });
        assert!(shared.count() > 0);
    }

    #[test]
    fn every_cell_a_cut_changed_is_visited_with_both_its_values() {
        let before = Stock::new(block(), Some(0.5)).expect("stock");
        let after = before.cut(&flat(3.0), &slot()).expect("cut");
        let mut seen = std::collections::HashMap::new();
        assert!(after.rebuilt_since(&before, &mut |p, old, new| {
            assert_eq!((before.value(p), after.value(p)), (old, new));
            seen.insert([p.x.to_bits(), p.y.to_bits(), p.z.to_bits()], ());
        }));
        let mut changed = 0;
        for p in cell_centres(&before) {
            if before.value(p) != after.value(p) {
                changed += 1;
                assert!(seen.contains_key(&[p.x.to_bits(), p.y.to_bits(), p.z.to_bits()]));
            }
        }
        assert!(changed > 0 && seen.len() < before.cells().pow(3));

        let mut none = 0;
        assert!(after.rebuilt_since(&after.clone(), &mut |_, _, _| none += 1));
        assert_eq!(none, 0);
        let other = Stock::new(block(), Some(1.0)).expect("stock");
        assert!(!after.rebuilt_since(&other, &mut |_, _, _| none += 1));
        assert_eq!(none, 0);
    }

    #[test]
    fn the_same_cut_gives_the_same_stock() {
        let blank = Stock::new(block(), Some(0.5)).unwrap();
        let a = blank.cut(&ball(2.0), &slot()).unwrap();
        let b = blank.cut(&ball(2.0), &slot()).unwrap();
        assert!(a.root == b.root);
        assert!(a.changed_from(&b).0.is_some_and(|stamps| stamps.is_empty()));
        assert!(a
            .changed_from(&blank)
            .0
            .is_some_and(|stamps| stamps.len() == 4));
        let finer = Stock::new(block(), Some(0.25)).unwrap();
        assert!(a.changed_from(&finer).0.is_none());
    }

    #[test]
    fn a_tool_lying_over_cuts_what_the_same_tool_cuts_standing_up() {
        // A block and a pass, and the same block and pass turned a quarter
        // about the first axis, so the tool comes in along -Y. Turning
        // maps (x, y, z) to (x, -z, y).
        let turn = |p: P3| P3::new(p.x, -p.z, p.y);
        let up = Stock::new(block(), Some(0.5)).unwrap();
        let over = Blank::Box {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(16.0, 8.0, 12.0),
        };
        let over = Stock::new(over, Some(0.5)).unwrap();
        let turned: Vec<Pose> = slot()
            .steps
            .iter()
            .map(|s| Pose {
                tip: turn(s.pose.tip),
                axis: V3::new(0.0, -1.0, 0.0),
            })
            .collect();
        let up = up.cut(&ball(2.0), &slot()).unwrap();
        let over = over.cut(&ball(2.0), &path(&turned)).unwrap();
        let mut state = 3u64;
        let mut cut = 0;
        for _ in 0..4000 {
            let p = P3::new(
                lcg(&mut state) * 16.0,
                lcg(&mut state) * 12.0,
                lcg(&mut state) * -8.0,
            );
            let (a, b) = (up.distance_at(p), over.distance_at(turn(p)));
            assert!((a - b).abs() < 1e-9, "{p:?}: {a} vs {b}");
            cut += usize::from(a > 0.0);
        }
        assert!(cut > 100);
    }

    #[test]
    fn a_point_in_a_cut_names_the_step_that_cut_it() {
        let blank = Stock::new(block(), Some(0.5)).unwrap();
        let first = blank.cut(&flat(2.0), &slot()).unwrap();
        let across = path(&[
            pose([8.0, 1.0, -6.0], V3::Z),
            pose([8.0, 11.0, -6.0], V3::Z),
        ]);
        let second = first.cut(&flat(1.0), &across).unwrap();
        assert_eq!(second.cut_at(P3::new(5.0, 6.0, -2.5)), Some((0, 2)));
        assert_eq!(second.cut_at(P3::new(8.0, 9.5, -5.5)), Some((1, 1)));
        assert_eq!(second.cut_at(P3::new(1.0, 1.0, -7.0)), None);
    }

    #[test]
    fn a_point_cut_twice_names_the_step_that_cut_it_first() {
        let stock = Stock::new(block(), Some(0.5)).expect("stock");
        // Down, along, and back the same way.
        let there_and_back = path(&[
            pose([3.0, 6.0, 2.0], V3::Z),
            pose([3.0, 6.0, -3.0], V3::Z),
            pose([12.0, 6.0, -3.0], V3::Z),
            pose([3.0, 6.0, -3.0], V3::Z),
        ]);
        let cut = stock.cut(&flat(3.0), &there_and_back).expect("cut");
        assert_eq!(cut.first_cut_at(P3::new(3.0, 6.0, 2.5)), Some((0, 0)));
        assert_eq!(cut.first_cut_at(P3::new(3.0, 6.0, -2.5)), Some((0, 1)));
        assert_eq!(cut.first_cut_at(P3::new(9.0, 6.0, -2.5)), Some((0, 2)));
        assert_eq!(cut.first_cut_at(P3::new(9.0, 11.0, -2.5)), None);
        let again = cut.cut(&flat(3.0), &there_and_back).expect("cut");
        assert_eq!(again.first_cut_at(P3::new(9.0, 6.0, -2.5)), Some((0, 2)));
    }

    #[test]
    fn the_material_inside_a_solid_is_every_cell_of_it_once() {
        // A block deep enough to hold cubes of one value, and a slot.
        let blank = Blank::Box {
            min: P3::new(0.0, 0.0, -32.0),
            max: P3::new(32.0, 32.0, 0.0),
        };
        let stock = Stock::new(blank, Some(1.0)).unwrap();
        let cut = stock
            .cut(
                &ball(3.0),
                &path(&[
                    pose([4.0, 16.0, -6.0], V3::Z),
                    pose([28.0, 16.0, -9.0], V3::Z),
                ]),
            )
            .unwrap();
        for (centre, radius) in [
            (P3::new(16.0, 16.0, -14.0), 11.0),
            (P3::new(30.0, 3.0, -1.0), 4.5),
            (P3::new(16.0, 16.0, 9.0), 4.0),
        ] {
            let solid = |p: P3| (p - centre).length() - radius;
            let mut found = std::collections::HashMap::new();
            let mut cubes = 0;
            cut.material_inside(&solid, &mut |inside| match inside {
                Inside::Cell {
                    at,
                    centre,
                    value,
                    solid: d,
                } => {
                    assert_eq!(centre, cut.cell_centre(at[0], at[1], at[2]));
                    assert_eq!((value, d), (cut.value(centre), solid(centre)));
                    assert!(found.insert(at, ()).is_none(), "{at:?} twice");
                }
                Inside::Cube { min, cells } => {
                    cubes += 1;
                    for n in 0..cells * cells * cells {
                        let at = [
                            min[0] + n % cells,
                            min[1] + n / cells % cells,
                            min[2] + n / (cells * cells),
                        ];
                        assert!(found.insert(at, ()).is_none(), "{at:?} twice");
                    }
                }
            });
            let n = cut.cells();
            let mut held = 0;
            for at in 0..n * n * n {
                let at = [at % n, at / n % n, at / (n * n)];
                let p = cut.cell_centre(at[0], at[1], at[2]);
                assert_eq!(cut.cell_of(p), Some(at));
                let inside = cut.value(p) < 0.0 && solid(p) < 0.0;
                assert_eq!(found.contains_key(&at), inside, "{at:?}");
                held += usize::from(inside);
            }
            assert_eq!(found.len(), held);
            // The first ball is deep in the block, the last is over it.
            assert_eq!(cubes > 0, radius == 11.0, "{radius}");
            assert_eq!(held > 0, centre.z < 0.0);
        }
        assert_eq!(cut.cell_of(P3::new(-0.5, 3.0, -3.0)), None);
    }

    #[test]
    fn a_rod_above_the_tip_sweeps_what_a_cutter_carried_up_sweeps() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let axis = V3::new(0.0, -0.6, 0.8);
        let tips = [[3.0, 9.0, 1.0], [12.0, 9.0, 1.0], [13.0, 4.0, -2.0]];
        let low = path(&tips.map(|tip| pose(tip, axis)));
        // The same path with the tip where the rod's foot is, and a
        // cutter whose flutes are as long as the rod.
        let (bottom, top) = (2.5, 6.0);
        let raised = path(&tips.map(|tip| Pose {
            tip: P3::new(tip[0], tip[1], tip[2]) + axis * bottom,
            axis,
        }));
        let fluted = Silhouette::Flat {
            r: 1.5,
            body: Some(bedev_tool::BodyLadder {
                shank: Some(bedev_tool::ShankRung {
                    flute_top: top - bottom,
                    shank_r: 1.5,
                    neck: None,
                }),
                holder: None,
            }),
        };
        let rods = stock.rod_sweeps(1.5, bottom, Some(top), &low).unwrap();
        let cutters = stock.cutting_sweeps(&fluted, &raised).unwrap();
        assert_eq!((rods.len(), cutters.len()), (3, 3));
        let mut state = 11u64;
        let mut inside = 0;
        for _ in 0..3000 {
            let p = P3::new(
                lcg(&mut state) * 18.0,
                lcg(&mut state) * 14.0,
                lcg(&mut state) * 12.0 - 4.0,
            );
            for (rod, cutter) in rods.iter().zip(&cutters) {
                let (a, b) = (rod.distance(p), cutter.distance(p));
                assert!((a - b).abs() < 1e-9, "{p:?}: {a} vs {b}");
                assert!(rod.near(p, a.max(0.0)));
                inside += usize::from(a < 0.0);
            }
        }
        assert!(inside > 50);

        // On a step that turns, the rod stands on the turned axis: its
        // middle is inside the sweep and a point under its foot is not.
        let turned = V3::new(0.05, -0.6, 0.8).unit().unwrap();
        let turning = path(&[
            pose(tips[0], axis),
            Pose {
                tip: P3::new(3.0, 9.0, 1.0),
                axis: turned,
            },
        ]);
        let rod = &stock.rod_sweeps(1.5, 10.0, None, &turning).unwrap()[1];
        let foot = P3::new(3.0, 9.0, 1.0) + turned * 10.0;
        assert!(rod.distance(foot + turned * 4.0) < -1.0);
        assert!(rod.distance(foot + turned * -1.0) > 0.5);
    }

    #[test]
    fn a_path_that_cannot_be_simulated_is_refused_whole() {
        let blank = Stock::new(block(), Some(0.5)).unwrap();
        let mut bent = slot();
        bent.steps[2].pose.axis = V3::new(0.0, 0.0, 2.0);
        assert_eq!(
            blank.cut(&flat(2.0), &bent).unwrap_err(),
            StockError::Pose { step: 2 }
        );
        let mut lost = slot();
        lost.steps[1].pose.tip.x = f64::INFINITY;
        assert_eq!(
            blank.cut(&flat(2.0), &lost).unwrap_err(),
            StockError::Pose { step: 1 }
        );
        let mut flipped = slot();
        flipped.steps[3].pose.axis = V3::new(0.0, 0.6, -0.8);
        assert_eq!(
            blank.cut(&flat(2.0), &flipped).unwrap_err(),
            StockError::TurnTooCoarse { step: 3 }
        );
        // A path with no steps cuts nothing.
        let same = blank.cut(&flat(2.0), &path(&[])).unwrap();
        assert!(same.root == blank.root);
    }
}
