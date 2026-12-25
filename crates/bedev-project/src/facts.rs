//! What can be told of a surface or a hole from the project's text alone:
//! where it stands along its axis, which setups reach it, what its loop's
//! corners ask of a tool, and how it is bounded. Nothing is planned for
//! it.

use std::f64::consts::FRAC_1_SQRT_2;
use std::fmt;

use bedev_machine::Machine;
use bedev_math::{Portable as _, P3, V3};
use bedev_ops::DRILL_WITHIN;
use bedev_path::Pose;
use bedev_stock::Blank;
use bedev_surface::{Break, Edge, Extrude, Outline, ToolSide};

use crate::{PlanError, Project, Setup, Surface, SurfaceKind, Thread, Why};

/// How far a corner of a loop may turn and still be taken not to turn, in
/// radians: where a line meets an arc it is tangent to, as the numbers a
/// text is written with put them.
const SHARP: f64 = 1e-3;

/// How far apart two directions may be and be the one, as a run that
/// drills several holes holds their axes to be.
const SAME_AXIS: f64 = 1e-9;

/// The places along each piece of ruled walls at which the tool's axis,
/// laid along the ruling there, is asked of a setup: its start and its
/// middle. The end of one piece is the start of the next.
const ALONG: [f64; 2] = [0.0, 0.5];

/// Where something stands along the direction a tool cutting it stands
/// along. Heights are measured along that direction from the part's
/// origin, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heights {
    /// The direction they are measured along, of unit length.
    pub axis: V3,
    /// The height of its lowest point and of its highest.
    pub low: f64,
    pub high: f64,
    /// The height of the blank's highest point: its top, as a tool
    /// standing along the axis meets it.
    pub top: f64,
    /// How far below the blank's top its lowest point is.
    pub below_top: f64,
}

impl Heights {
    fn of(blank: &Blank, axis: V3, low: f64, high: f64) -> Heights {
        let (_, top) = blank_along(blank, axis);
        Heights {
            axis,
            low,
            high,
            top,
            below_top: top - low,
        }
    }
}

/// The corners of a surface's loops a tool beside them goes into: those
/// that turn toward the side the tool is on, and the arcs that curve round
/// it. A tool leaves material in a sharp one, and in an arc narrower than
/// its own radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InsideCorners {
    /// The radius of the narrowest arc that curves round the tool, in
    /// millimetres. None where no arc does.
    pub radius: Option<f64>,
    /// How many corners turn toward the tool with no arc between their
    /// two sides.
    pub sharp: usize,
}

/// What walls state of themselves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallFacts {
    /// Which side of them the tool is on.
    pub side: ToolSide,
    /// The chamfer or the round at their high end, where they state one.
    pub broken: Option<Break>,
    /// The radius of the round at their foot, where they state one.
    pub foot_round: Option<f64>,
}

/// What can be told of one of a project's surfaces from its text.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceFacts {
    /// The setups that reach it, by their place in the project's list, in
    /// that order: those in which the machine can hold the tool along the
    /// axis a run on the surface stands the tool along, within its
    /// joints' limits. For ruled walls those are their rulings. None where
    /// no machine is given.
    pub setups: Option<Vec<usize>>,
    /// Where it stands along its axis. Walls stand between their two
    /// ends.
    pub heights: Heights,
    /// The corners its loops have that a tool goes into: a region's loop
    /// and its islands', walls' loop, and both loops of ruled walls.
    pub corners: InsideCorners,
    /// Whether a run that goes round it states a `chord`, as reading the
    /// run asks: a `Pocket` on a region, or a `Side` or `Edge` on walls. A
    /// `Pocket` whose tool comes down a helix states one whatever its
    /// floor, and a `Face` none.
    pub chord: bool,
    /// The low and high corners of the box round its loop, measured along
    /// the two directions of the frame it is drawn in. For ruled walls,
    /// their low loop.
    pub bounds: ([f64; 2], [f64; 2]),
    /// How many loops it leaves out: a region's islands, or the loops that
    /// stand in the space on the tool's side of walls.
    pub islands: usize,
    /// The narrowest gap between two of its loops that a tool goes
    /// through to cut all of it, in millimetres: between any two of a
    /// region's loop and its islands, and between walls' loop and each
    /// loop that bounds the space on the tool's side of them. A tool
    /// wider than it leaves material standing there. None where it has
    /// no such loops.
    pub gap: Option<f64>,
    /// What walls state of themselves. None for a region.
    pub walls: Option<WallFacts>,
}

/// What is at the bottom of a hole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bottom {
    /// It goes through: nothing of the finished part lies past the low
    /// end of its walls, whatever of the blank does.
    Through,
    /// The cone a drill's point leaves, with this included angle in
    /// degrees.
    Point(f64),
    /// Its walls end short of the blank's far side, with no cone under
    /// them.
    Flat,
}

/// What can be told of a hole, a `Circle` curve, from the project's text.
#[derive(Debug, Clone, PartialEq)]
pub struct HoleFacts {
    /// Its diameter, in millimetres.
    pub dia: f64,
    /// The centre of its mouth, in the part's frame.
    pub mouth: P3,
    /// Which of the project's surfaces are its walls: round walls on its
    /// circle with the tool inside them. None where no surface is.
    pub walls: Option<usize>,
    /// How far below its mouth its walls go, in millimetres: its depth.
    /// None without walls.
    pub depth: Option<f64>,
    /// What is at its bottom. None without walls.
    pub bottom: Option<Bottom>,
    /// The thread it is cut with. None where its curve states none.
    pub thread: Option<Thread>,
    /// Where it stands along its axis, which points out of its mouth:
    /// from the low end of its full diameter, or its mouth without walls,
    /// up to its mouth.
    pub heights: Heights,
    /// The setups that reach it: those in which the machine can hold the
    /// tool along its axis. None where no machine is given.
    pub setups: Option<Vec<usize>>,
    /// The project's other holes of its diameter, axis, depth, bottom and
    /// thread, by their place in the project's curves, in that order: the
    /// lengths within what a drill may differ from its hole by. Holes
    /// that state no thread are like no hole that states one.
    pub alike: Vec<usize>,
}

/// Why facts could not be told.
#[derive(Debug, Clone, PartialEq)]
pub enum FactsError {
    /// The project has no surface at this place.
    NoSurface(usize),
    /// The project has no curve at this place.
    NoCurve(usize),
    /// The curve with this name is not a `Circle`.
    NotCircle(String),
}

impl fmt::Display for FactsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FactsError::NoSurface(at) => write!(f, "the project has no surface {at}"),
            FactsError::NoCurve(at) => write!(f, "the project has no curve {at}"),
            FactsError::NotCircle(name) => write!(f, "`{name}` is not a `Circle`"),
        }
    }
}

impl std::error::Error for FactsError {}

/// A point's height along a unit direction, from the part's origin.
fn height(p: P3, axis: V3) -> f64 {
    (p - P3::ORIGIN).dot(axis)
}

/// The least and greatest heights the blank reaches along a unit
/// direction.
fn blank_along(blank: &Blank, axis: V3) -> (f64, f64) {
    match *blank {
        Blank::Box { min, max } => {
            let (lo, hi) = ([min.x, min.y, min.z], [max.x, max.y, max.z]);
            let a = [axis.x, axis.y, axis.z];
            (0..3).fold((0.0, 0.0), |(low, high), k| {
                let (one, other) = (lo[k] * a[k], hi[k] * a[k]);
                (low + one.min(other), high + one.max(other))
            })
        }
        Blank::Cylinder {
            base,
            axis: along,
            radius,
            height: tall,
        } => {
            let ends = [height(base, axis), height(base + along * tall, axis)];
            let across = (axis - along * axis.dot(along)).length() * radius;
            (ends[0].min(ends[1]) - across, ends[0].max(ends[1]) + across)
        }
    }
}

/// The axes a run on a surface stands the tool along, each with a point
/// on the part it stands at: the surface's own axis, and for ruled walls
/// each ruling a tool is laid along.
fn stood_along(s: &Surface) -> Vec<(P3, V3)> {
    let axis = s.axis();
    match &s.kind {
        SurfaceKind::Region(floor) => vec![(floor.at([0.0, 0.0], 0.0), axis)],
        SurfaceKind::Extrude(walls) => vec![(walls.at([0.0, 0.0], walls.low()), axis)],
        SurfaceKind::Ruled(walls) => {
            let rulings = (0..walls.pieces())
                .flat_map(|piece| ALONG.iter().map(move |&along| walls.ruling(piece, along)));
            rulings
                .map(|(low, high)| (low, (high - low).unit().unwrap_or(axis)))
                .collect()
        }
    }
}

/// Whether the machine can hold the tool, in a setup, along every one of
/// these axes, each with a point on the part it stands at.
fn reaches(machine: &Machine, setup: &Setup, axes: &[(P3, V3)]) -> bool {
    axes.iter().all(|&(tip, axis)| {
        let pose = setup.on_machine(&Pose { tip, axis });
        machine.values(&pose, setup.sits).is_some()
    })
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

impl InsideCorners {
    const NONE: InsideCorners = InsideCorners {
        radius: None,
        sharp: 0,
    };

    /// Counts in the corners of a loop that runs counter-clockwise, with
    /// the tool inside it or outside.
    fn add(&mut self, outline: &Outline, tool: ToolSide) {
        for corner in inside(outline, tool) {
            match corner {
                Inside::Arc { radius, .. } => {
                    self.radius = Some(self.radius.map_or(radius, |least| least.min(radius)));
                }
                Inside::Sharp { .. } => self.sharp += 1,
            }
        }
    }
}

/// A corner of a loop that a tool beside it goes into, and where on the
/// loop it is, along the two directions the loop is drawn in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Inside {
    /// An arc that curves round the tool: its radius, in millimetres,
    /// and the point half way along it.
    Arc { radius: f64, middle: [f64; 2] },
    /// A corner that turns toward the tool with no arc between its two
    /// sides.
    Sharp { at: [f64; 2] },
}

/// The corners of a loop that runs counter-clockwise that a tool inside
/// it or outside goes into, in the order the loop has them: at each of
/// its corners the arc that leaves it, where that curves round the tool,
/// and then the corner itself where it is sharp.
pub(crate) fn inside(outline: &Outline, tool: ToolSide) -> Vec<Inside> {
    let inside = tool == ToolSide::Inside;
    let n = outline.corners().len();
    let mut found = Vec::new();
    for i in 0..n {
        let (arrives, leaves) = (outline.piece((i + n - 1) % n), outline.piece(i));
        // An arc counter-clockwise round a loop that runs that way
        // curves round a tool inside the loop, and one clockwise
        // round a tool outside it.
        if let Edge::Arc { centre, ccw } = leaves.edge {
            if ccw == inside {
                let half = leaves.sweep() / 2.0;
                let (sin, cos) = (if ccw { half } else { -half }).psin_cos();
                let d = [leaves.from[0] - centre[0], leaves.from[1] - centre[1]];
                found.push(Inside::Arc {
                    radius: leaves.radius(),
                    middle: [
                        centre[0] + d[0] * cos - d[1] * sin,
                        centre[1] + d[0] * sin + d[1] * cos,
                    ],
                });
            }
        }
        let (a, b) = (arrives.arrives(), leaves.leaves());
        let turn = cross(a, b).patan2(dot(a, b));
        let toward = if inside { turn } else { -turn };
        if toward > SHARP {
            found.push(Inside::Sharp { at: leaves.from });
        }
    }
    found
}

impl Surface {
    /// Whether a run that goes round the surface goes round a corner or
    /// along an arc, which it writes as chords and so states a `chord`
    /// for: a tool outside walls goes round every corner, and one inside
    /// a loop round those where it turns inward, or beside an arc of it.
    /// A region's islands turn inward. A `Pocket` whose tool comes down
    /// a helix states one as well, whatever its floor.
    pub fn needs_chord(&self) -> bool {
        self.kind.goes_round()
    }
}

impl Project {
    /// What can be told of the surface at this place in the project's
    /// list from the text alone. Which setups reach it is told only with
    /// the machine the project is cut on.
    pub fn surface_facts(
        &self,
        surface: usize,
        machine: Option<&Machine>,
    ) -> Result<SurfaceFacts, FactsError> {
        let s = self
            .surfaces
            .get(surface)
            .ok_or(FactsError::NoSurface(surface))?;
        let axis = s.axis();
        let mut corners = InsideCorners::NONE;
        let mut gap: Option<f64> = None;
        let mut narrows = |apart: f64| gap = Some(gap.map_or(apart, |least| least.min(apart)));
        let (heights, bounds, walls) = match &s.kind {
            SurfaceKind::Region(floor) => {
                corners.add(floor.true_outline(), ToolSide::Inside);
                for island in floor.true_islands() {
                    corners.add(island, ToolSide::Outside);
                }
                let loops: Vec<&Outline> = std::iter::once(floor.true_outline())
                    .chain(floor.true_islands())
                    .collect();
                for (i, one) in loops.iter().enumerate() {
                    for other in &loops[i + 1..] {
                        narrows(one.apart(other));
                    }
                }
                let at = height(floor.at([0.0, 0.0], 0.0), axis);
                ((at, at), floor.true_outline().bounds(), None)
            }
            SurfaceKind::Extrude(walls) => {
                corners.add(walls.true_outline(), walls.tool_side());
                for bound in walls.bounding() {
                    narrows(walls.true_outline().apart(bound));
                }
                let (low, high) = (
                    walls.at([0.0, 0.0], walls.low()),
                    walls.at([0.0, 0.0], walls.high()),
                );
                let foot = walls.foot();
                (
                    (height(low, axis), height(high, axis)),
                    walls.true_outline().bounds(),
                    Some(WallFacts {
                        side: walls.tool_side(),
                        broken: walls.broken(),
                        foot_round: (foot > 0.0).then_some(foot),
                    }),
                )
            }
            SurfaceKind::Ruled(walls) => {
                corners.add(walls.low(), walls.tool_side());
                corners.add(walls.high(), walls.tool_side());
                let (low, high) = (
                    walls.at([0.0, 0.0], 0.0),
                    walls.at([0.0, 0.0], walls.height()),
                );
                (
                    (height(low, axis), height(high, axis)),
                    walls.low().bounds(),
                    Some(WallFacts {
                        side: walls.tool_side(),
                        broken: None,
                        foot_round: None,
                    }),
                )
            }
        };
        Ok(SurfaceFacts {
            setups: machine.map(|machine| self.reaching(machine, &stood_along(s))),
            heights: Heights::of(&self.stock, axis, heights.0, heights.1),
            corners,
            chord: s.needs_chord(),
            bounds,
            islands: s.less.len(),
            gap,
            walls,
        })
    }

    /// What can be told of the hole a `Circle` curve, at this place in
    /// the project's list, is from the text alone. Which setups reach it
    /// is told only with the machine the project is cut on.
    pub fn hole_facts(
        &self,
        curve: usize,
        machine: Option<&Machine>,
    ) -> Result<HoleFacts, FactsError> {
        let shape = self.shape(curve)?;
        let alike = (0..self.curves.len())
            .filter(|&other| other != curve)
            .filter(|&other| self.shape(other).is_ok_and(|s| s.like(&shape)))
            .collect();
        let mouth = height(shape.mouth, shape.axis);
        let low = shape.depth.map_or(mouth, |depth| mouth - depth);
        Ok(HoleFacts {
            dia: shape.dia,
            mouth: shape.mouth,
            walls: shape.walls,
            depth: shape.depth,
            bottom: shape.bottom,
            thread: shape.thread,
            heights: Heights::of(&self.stock, shape.axis, low, mouth),
            setups: machine.map(|machine| self.reaching(machine, &[(shape.mouth, shape.axis)])),
            alike,
        })
    }

    /// The setups in which the machine can hold the tool along every one
    /// of these axes, each with a point on the part it stands at.
    fn reaching(&self, machine: &Machine, axes: &[(P3, V3)]) -> Vec<usize> {
        (0..self.setups.len())
            .filter(|&at| reaches(machine, &self.setups[at], axes))
            .collect()
    }

    /// Whether every run is in a setup that reaches what it is pointed
    /// at, as [`SurfaceFacts::setups`] and [`HoleFacts::setups`] say
    /// which do: the first run that is not, in the runs' order, with its
    /// setup and what it is pointed at by name.
    ///
    /// A run in a setup that does not reach what it cuts cannot be
    /// written as a program. Planning knows no machine and would plan
    /// it, and what it cut would be gone from the stock every later run
    /// and every check starts from. So a project with such a run is
    /// refused whole, here, before it is planned.
    pub fn reached(&self, machine: &Machine) -> Result<(), PlanError> {
        (0..self.runs.len()).try_for_each(|run| self.run_reached(machine, run))
    }

    /// Whether the run at this place is in a setup that reaches what it
    /// is pointed at.
    pub(crate) fn run_reached(&self, machine: &Machine, run: usize) -> Result<(), PlanError> {
        let run = &self.runs[run];
        let axes: Vec<(P3, V3)> = match run.cut.surface() {
            Some(at) => stood_along(&self.surfaces[at]),
            // A curve that is no circle is no hole, which planning says.
            None => {
                let holes = run.cut.holes().iter();
                holes
                    .filter_map(|&curve| self.shape(curve).ok())
                    .map(|hole| (hole.mouth, hole.axis))
                    .collect()
            }
        };
        let setup = &self.setups[run.setup];
        if reaches(machine, setup, &axes) {
            return Ok(());
        }
        Err(PlanError {
            line: run.line,
            why: Why::NotReached {
                setup: setup.name.clone(),
                target: self.cut_names(&run.cut),
            },
        })
    }

    /// Whether nothing of the finished part lies just past the low end of
    /// round walls with the tool inside them, anywhere across their
    /// circle: the hole they are goes through the part, however much of
    /// the blank is left under it. Looked at a drill's tolerance past the
    /// low end, at the circle's centre and at eight points round it most
    /// of the way to its edge.
    fn opens_under(&self, walls: &Extrude, centre: [f64; 2], radius: f64) -> bool {
        let (r, d) = (0.9 * radius, 0.9 * radius * FRAC_1_SQRT_2);
        let across = [
            [0.0, 0.0],
            [r, 0.0],
            [d, d],
            [0.0, r],
            [-d, d],
            [-r, 0.0],
            [-d, -d],
            [0.0, -r],
            [d, -d],
        ];
        let below = walls.low() - DRILL_WITHIN;
        across.iter().all(|[u, v]| {
            let p = walls.at([centre[0] + u, centre[1] + v], below);
            self.finished(p) > 0.0
        })
    }

    /// What a hole is: a `Circle` curve and the walls on it.
    fn shape(&self, curve: usize) -> Result<Shape, FactsError> {
        let c = self.curves.get(curve).ok_or(FactsError::NoCurve(curve))?;
        let (centre, dia) = c
            .circle()
            .ok_or_else(|| FactsError::NotCircle(c.name.clone()))?;
        let frame = &self.frames[c.frame];
        let axis = frame.normal;
        let walls = self.surfaces.iter().enumerate().find_map(|(at, s)| {
            let extrude = s.extrude().filter(|w| w.tool_side() == ToolSide::Inside);
            extrude.filter(|_| s.curve == curve).map(|w| (at, s, w))
        });
        let (depth, bottom) = match walls {
            Some((_, s, extrude)) => {
                let bottom = match s.point {
                    Some(point) => Bottom::Point(point.angle),
                    None if self.opens_under(extrude, centre, dia / 2.0) => Bottom::Through,
                    None => Bottom::Flat,
                };
                (Some(-extrude.low()), Some(bottom))
            }
            None => (None, None),
        };
        Ok(Shape {
            dia,
            mouth: frame.at(centre),
            axis,
            walls: walls.map(|(at, _, _)| at),
            depth,
            bottom,
            thread: c.thread,
        })
    }
}

/// What a hole is, as [`Project::hole_facts`] tells it and holes are
/// found alike by.
struct Shape {
    dia: f64,
    mouth: P3,
    axis: V3,
    walls: Option<usize>,
    depth: Option<f64>,
    bottom: Option<Bottom>,
    thread: Option<Thread>,
}

impl Shape {
    /// Whether two holes are of one diameter, axis, depth, bottom and
    /// thread.
    fn like(&self, other: &Shape) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= DRILL_WITHIN;
        let depth = match (self.depth, other.depth) {
            (Some(a), Some(b)) => near(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        near(self.dia, other.dia)
            && (self.axis - other.axis).length() <= SAME_AXIS
            && depth
            && self.bottom == other.bottom
            && match (self.thread, other.thread) {
                (Some(a), Some(b)) => near(a.dia, b.dia) && near(a.pitch, b.pitch),
                (a, b) => a.is_none() && b.is_none(),
            }
    }
}
