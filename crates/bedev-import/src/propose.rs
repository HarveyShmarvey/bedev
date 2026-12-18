//! From an imported model's faces, the statements of a `.part` file that
//! say its surfaces: the setups it is cut in, and for each surface a
//! frame, the curves drawn in it, and a region or the walls a loop makes.
//!
//! The model is taken to stand in the part's frame, as the import's
//! `Setup` turned it: its x, y and z are the part's, and its z is up in
//! the first setup. Nothing here moves it.
//!
//! What today's text cannot say is not proposed and not approximated. It
//! is listed, each face with the reason by name.

use crate::faces::{About, Curve, Edge, Model, Round, Shape, Walls};
use crate::report::{Surface, Up};
use bedev_math::{snap, Portable, P3, V3};
use bedev_surface::ToolSide;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// How near its neighbours' line a corner may lie and still be a corner,
/// millimetres.
const CORNER_EPS: f64 = 1e-6;

/// How nearly along each other, or square to each other, two directions
/// must be to count as it: the sine of the angle between them.
const SQUARE: f64 = 1e-6;

/// How far off a plane a point must stand to be off it, millimetres.
const OFF: f64 = 1e-3;

/// How many decimals a length is written with: a tenth of a micron.
const DECIMALS: usize = 4;

/// A plane to draw in. Its normal and its direction across are of unit
/// length and square to each other.
///
/// `normal` points out of the material. `u` is the part's x made square
/// to the normal, or the part's y where the normal lies within thirty
/// degrees of x. `origin` is the point of the plane nearest the part's
/// origin, so a plane square to one of the part's axes draws in the
/// part's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: P3,
    pub normal: V3,
    pub u: V3,
}

impl Frame {
    /// The second direction across the plane: the normal crossed with `u`.
    pub fn v(&self) -> V3 {
        self.normal.cross(self.u)
    }

    /// Where a point drawn in the frame is.
    pub fn at(&self, [u, v]: [f64; 2]) -> P3 {
        self.origin + self.u * u + self.v() * v
    }

    /// Where a point is along the frame's two directions.
    fn drawn(&self, p: P3) -> [f64; 2] {
        let d = p - self.origin;
        [d.dot(self.u), d.dot(self.v())]
    }
}

/// The arc that leaves a corner of a loop for the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// The arc's centre, along the frame's two directions.
    pub centre: [f64; 2],
    /// Whether it goes round the centre counter-clockwise, seen from the
    /// side the frame's normal points to.
    pub ccw: bool,
}

/// One corner of a loop and the side that leaves it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    /// Where the corner is, along the frame's two directions.
    pub at: [f64; 2],
    /// Present when the side from this corner to the next is an arc.
    pub bend: Option<Bend>,
}

/// A closed curve drawn in a frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    /// Corners joined by lines and arcs, running counter-clockwise seen
    /// from the side the frame's normal points to, from the corner least
    /// along `u`, then along `v`.
    Loop(Vec<Corner>),
    /// One whole circle.
    Circle { centre: [f64; 2], dia: f64 },
}

/// What kind of thing a proposal is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The flat inside the loop, less its islands, with the tool over it.
    Region,
    /// The walls the loop makes between two heights above the frame's
    /// plane, with the tool on `side` of them. The frame is at the walls'
    /// low end and looks the way the setup that cuts them does.
    Extrude { low: f64, high: f64, side: ToolSide },
    /// A round hole that goes into the part against the frame's normal,
    /// from its mouth in the frame's plane. It is a curve and no
    /// surface. `through` is whether it comes out of the part again, and
    /// is `None` where the hole runs along none of the part's axes.
    Hole {
        dia: f64,
        depth: f64,
        through: Option<bool>,
    },
}

/// One thing the text can say: a frame, the curves drawn in it, and for a
/// region or walls the surface they make.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// The surface's name, or the hole's. Its frame is this with `Frame`
    /// after it. A surface's loop is this with `Loop` after it and its
    /// islands this with `Island1`, `Island2` and so on. A hole's circle
    /// has the name itself.
    pub name: String,
    pub frame: Frame,
    pub outline: Outline,
    /// The curves left out of a region: what stands inside its loop.
    pub islands: Vec<Outline>,
    pub kind: Kind,
    /// The ids of the model's faces it is: one for a region, the wall
    /// faces in the loop's order for walls, the faces of its wall for a
    /// hole.
    pub faces: Vec<String>,
    /// Which of the proposed setups it is cut in, from zero. `None` when
    /// it faces along none of the part's axes, or no setup faces it.
    pub setup: Option<usize>,
}

impl Proposal {
    /// The name of the frame statement.
    pub fn frame_name(&self) -> String {
        format!("{}Frame", self.name)
    }

    /// The name of the curve statement that is the surface's loop, or the
    /// hole's circle.
    pub fn loop_name(&self) -> String {
        match self.kind {
            Kind::Hole { .. } => self.name.clone(),
            _ => format!("{}Loop", self.name),
        }
    }

    /// The name of the curve statement of an island, counted from zero.
    pub fn island_name(&self, island: usize) -> String {
        format!("{}Island{}", self.name, island + 1)
    }
}

/// One way the part is held: the direction of the part's frame that
/// points along the machine's z in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub name: String,
    /// The axis of the part that is up.
    pub up: Up,
    /// The work offset proposed for it.
    pub offset: String,
}

impl Held {
    /// The directions the part's x and z axes point along on the machine:
    /// the part turned a quarter or a half turn so that `up` is the
    /// machine's z, about the part's x where that does it and about its y
    /// where it does not. `None` when the part's z is up, and it is not
    /// turned.
    pub fn turned(&self) -> Option<(V3, V3)> {
        let (x, z) = match self.up {
            Up::ZPlus => return None,
            Up::ZMinus => (V3::X, -V3::Z),
            Up::YPlus => (V3::X, -V3::Y),
            Up::YMinus => (V3::X, V3::Y),
            Up::XPlus => (V3::Z, -V3::X),
            Up::XMinus => (-V3::Z, V3::X),
        };
        Some((x, z))
    }
}

/// What an edge of the part was broken to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Broken {
    /// A flat or conical face along the edge. `size` is how far it runs
    /// along the tool's axis and `angle` how far it leans from that axis,
    /// in degrees.
    Chamfer { size: f64, angle: f64 },
    /// A round face along the edge. `inside` is whether it fills an
    /// inside corner, as a floor's does where it meets a wall.
    Rounded { radius: f64, inside: bool },
}

/// A face that breaks an edge between two others: a chamfer or a rounded
/// edge. No surface is proposed for it. It is written beside the
/// surfaces as a comment.
#[derive(Clone, Debug, PartialEq)]
pub struct Edging {
    /// The id of the face.
    pub face: String,
    pub what: Broken,
    /// What it lies between: a proposed surface's name between backticks,
    /// or a face's id.
    pub between: Vec<String>,
    /// The first of the proposed setups it lies open from, from zero.
    pub setup: Option<usize>,
}

impl fmt::Display for Edging {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.face)?;
        match self.what {
            Broken::Chamfer { size, angle } => write!(
                f,
                "a chamfer of {} at {} degrees",
                number(size, DECIMALS),
                number(angle, 3)
            )?,
            Broken::Rounded {
                radius,
                inside: false,
            } => write!(f, "an edge rounded by {}", number(radius, DECIMALS))?,
            Broken::Rounded {
                radius,
                inside: true,
            } => write!(
                f,
                "an inside corner rounded by {}",
                number(radius, DECIMALS)
            )?,
        }
        match self.between.as_slice() {
            [] => Ok(()),
            [one] => write!(f, " beside {one}"),
            [first, rest @ ..] => write!(f, " between {first} and {}", rest.join(" and ")),
        }
    }
}

/// Why faces of the model are not among the proposals.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// The face is not flat, and is nothing else the import knows.
    Curved(Surface),
    /// The face is flat and an edge of its boundary is neither a line nor
    /// an arc of a circle.
    CurvedEdge(Curve),
    /// The part's own material stands over the face, so the space over a
    /// region there would take some of the part, and the face is in no
    /// walls that are proposed.
    Covered,
    /// The face's boundary encloses no area.
    NoArea,
    /// The faces are the walls of a loop, and the part's own material
    /// stands on this side of them, where the tool would be.
    ToolSideTaken(ToolSide),
    /// The faces are the walls of a loop, and the part's own material
    /// stands on this side of them but for the heights from `low` to
    /// `high` above their low end, as the setup that cuts them sees it.
    /// That much of them is proposed.
    ToolSideTakenPartly { side: ToolSide, low: f64, high: f64 },
    /// The faces are walls along one of the part's axes, and the part
    /// stands over both of their ends.
    Overhung,
    /// The faces are walls a proposed setup reaches that go round no
    /// loop.
    OpenWalls,
    /// The face is flat and nothing stands over it, and no proposed setup
    /// faces it or reaches it as a wall.
    NoSetup,
}

/// Faces of the model that today's text cannot say, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Unsaid {
    /// One face, or the faces of one set of walls.
    pub faces: Vec<String>,
    pub why: Why,
}

impl fmt::Display for Unsaid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.faces.join(" "))?;
        let side = |side: &ToolSide| match side {
            ToolSide::Inside => "inside",
            ToolSide::Outside => "outside",
        };
        match &self.why {
            Why::Curved(surface) => write!(f, "the face is not flat ({})", surface.word()),
            Why::CurvedEdge(curve) => write!(
                f,
                "an edge of its boundary is neither a line nor an arc of a circle ({})",
                curve.word()
            ),
            Why::Covered => write!(f, "the part stands over it"),
            Why::NoArea => write!(f, "its boundary encloses no area"),
            Why::ToolSideTaken(ToolSide::Inside) => {
                write!(
                    f,
                    "the part stands inside these walls, where the tool would be"
                )
            }
            Why::ToolSideTaken(ToolSide::Outside) => write!(
                f,
                "the part stands outside these walls between their ends, where the tool would be"
            ),
            Why::ToolSideTakenPartly { side: s, low, high } => write!(
                f,
                "the part stands {} these walls, where the tool would be, but for {} to {} above their low end; that much of them is said",
                side(s),
                number(*low, DECIMALS),
                number(*high, DECIMALS)
            ),
            Why::Overhung => write!(f, "the part stands over both ends of these walls"),
            Why::OpenWalls => write!(f, "these walls go round no loop"),
            Why::NoSetup => write!(f, "no setup proposed here reaches it"),
        }
    }
}

/// The box that bounds the model, along the part's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: P3,
    pub max: P3,
}

/// Everything an imported model proposes for a project's text.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposals {
    /// The name of the STEP file.
    pub source: String,
    /// The box that bounds the model, proposed as the stock. It is not
    /// the blank: only its owner knows that.
    pub stock: Bounds,
    /// The ways the part is held, the first with the part's z up.
    pub setups: Vec<Held>,
    /// The surfaces and the holes, setup by setup in the order of the
    /// faces they come from, a setup's holes after its surfaces. Those in
    /// no setup come last.
    pub surfaces: Vec<Proposal>,
    /// The chamfers and rounded edges, in the order of their faces.
    pub edgings: Vec<Edging>,
    /// What is in none of them. Every face of the model is in a proposal,
    /// an edging or here.
    pub unsaid: Vec<Unsaid>,
}

/// A length as it is written: to a tenth of a micron.
fn length(v: f64) -> f64 {
    let scale = 1e4;
    (snap(v) * scale).round() / scale + 0.0
}

/// A direction as it is written: each part to nine decimals.
fn direction(v: V3) -> V3 {
    V3::new(snap(v.x) + 0.0, snap(v.y) + 0.0, snap(v.z) + 0.0)
}

/// A number's text: no more decimals than it needs.
fn number(v: f64, decimals: usize) -> String {
    let text = format!("{v:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    match text {
        "-0" | "" => "0".to_string(),
        text => text.to_string(),
    }
}

fn triple(x: f64, y: f64, z: f64, decimals: usize) -> String {
    format!(
        "{} {} {}",
        number(x, decimals),
        number(y, decimals),
        number(z, decimals)
    )
}

fn pair([a, b]: [f64; 2]) -> String {
    format!("{} {}", number(a, DECIMALS), number(b, DECIMALS))
}

/// Which of the part's axes a direction points along, if it is one.
fn axis_of(v: V3) -> Option<Up> {
    let parts = [v.x, v.y, v.z];
    (0..3)
        .find(|&axis| parts[axis].abs() > 1.0 - SQUARE)
        .map(|axis| Up::along(axis, parts[axis] > 0.0))
}

/// How far a direction points along one of the part's axes.
fn part_along(v: V3, axis: usize) -> f64 {
    [v.x, v.y, v.z][axis]
}

/// One side of a loop as it is drawn, before it is written.
#[derive(Clone, Copy)]
struct Side {
    from: [f64; 2],
    to: [f64; 2],
    /// An arc's centre, the point midway along it, and whether it goes
    /// counter-clockwise.
    arc: Option<([f64; 2], [f64; 2], bool)>,
}

/// Twice the area a closed run of points encloses, positive when it runs
/// counter-clockwise.
fn twice_area(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// Whether the corner `b` between two straight sides turns nothing.
fn straight_on(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let (ac, ab) = ([c[0] - a[0], c[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
    let span = (ac[0] * ac[0] + ac[1] * ac[1]).sqrt();
    let off = (ac[0] * ab[1] - ac[1] * ab[0]).abs();
    let along = ac[0] * ab[0] + ac[1] * ab[1];
    span > CORNER_EPS && off < CORNER_EPS * span && along > 0.0 && along < span * span
}

/// The frame of the plane through `on` with the normal `out`, moved
/// `lift` along it. `None` when the normal has no length.
fn frame_through(on: P3, out: V3, lift: f64) -> Option<Frame> {
    // Each direction is rounded as it is written and made unit again, as
    // the text's reader makes it, so what is drawn is measured in the
    // frame that is read back.
    let normal = direction(out.unit()?).unit()?;
    let across = |axis: V3| axis - normal * normal.dot(axis);
    let u = Some(across(V3::X)).filter(|rest| rest.length() >= 0.5);
    let u = direction(u.unwrap_or(across(V3::Y)).unit()?).unit()?;
    let u = across(u).unit()?;
    let at = normal * (normal.dot(on - P3::ORIGIN) + lift);
    Some(Frame {
        origin: P3::new(length(at.x), length(at.y), length(at.z)),
        normal,
        u,
    })
}

/// One loop of a face drawn in a frame. `None` when an edge of it is
/// neither a line nor an arc of a circle, or it encloses no area.
fn outline_in(frame: &Frame, shape: &Shape, of_loop: usize) -> Option<Outline> {
    let mut sides = Vec::new();
    for (start, edge) in shape.edges(of_loop) {
        let (from, to) = (frame.drawn(start), frame.drawn(edge.to));
        let arc = match (&edge.curve, edge.arc) {
            (Curve::Line, _) => None,
            (Curve::Circle, Some(arc)) => {
                let (centre, mid) = (frame.drawn(arc.centre), frame.drawn(arc.mid));
                let (a, b) = (
                    [from[0] - centre[0], from[1] - centre[1]],
                    [mid[0] - centre[0], mid[1] - centre[1]],
                );
                Some((centre, mid, a[0] * b[1] - a[1] * b[0] > 0.0))
            }
            _ => return None,
        };
        sides.push(Side { from, to, arc });
    }
    // One edge that ends where it starts is a whole circle.
    if let [Side {
        to,
        arc: Some((centre, _, _)),
        ..
    }] = sides.as_slice()
    {
        let radius = (to[0] - centre[0]).hypot(to[1] - centre[1]);
        if radius < CORNER_EPS {
            return None;
        }
        return Some(Outline::Circle {
            centre: [length(centre[0]), length(centre[1])],
            dia: length(2.0 * radius),
        });
    }
    // A corner between two straight sides that turns nothing is not one.
    let mut i = 0;
    while sides.len() > 2 && i < sides.len() {
        let next = (i + 1) % sides.len();
        let (a, b) = (sides[i], sides[next]);
        if a.arc.is_none() && b.arc.is_none() && straight_on(a.from, a.to, b.to) {
            sides[i].to = b.to;
            sides.remove(next);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    // Which way round it runs, from its corners and the middles of its
    // arcs.
    let mut round = Vec::new();
    for side in &sides {
        round.push(side.from);
        if let Some((_, mid, _)) = side.arc {
            round.push(mid);
        }
    }
    let area = twice_area(&round);
    if round.len() < 3 || area.abs() < CORNER_EPS {
        return None;
    }
    if area < 0.0 {
        sides.reverse();
        for side in &mut sides {
            std::mem::swap(&mut side.from, &mut side.to);
            if let Some((_, _, ccw)) = &mut side.arc {
                *ccw = !*ccw;
            }
        }
    }
    let mut corners: Vec<Corner> = sides
        .iter()
        .map(|side| Corner {
            at: [length(side.from[0]), length(side.from[1])],
            bend: side.arc.map(|(centre, _, ccw)| Bend {
                centre: [length(centre[0]), length(centre[1])],
                ccw,
            }),
        })
        .collect();
    // The loop begins at its least corner, along `u` and then along `v`.
    let least = (0..corners.len())
        .min_by(|&a, &b| {
            let (a, b) = (corners[a].at, corners[b].at);
            a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
        })
        .unwrap_or(0);
    corners.rotate_left(least);
    Some(Outline::Loop(corners))
}

/// A face's number, for putting ids in order.
fn face_number(id: &str) -> usize {
    id.strip_prefix('F')
        .and_then(|n| n.parse().ok())
        .unwrap_or(usize::MAX)
}

/// The first edge of a loop that is neither a line nor an arc of a
/// circle.
fn odd_edge(edges: &[Edge]) -> Option<&Curve> {
    edges
        .iter()
        .map(|edge| &edge.curve)
        .find(|curve| !matches!(curve, Curve::Line | Curve::Circle))
}

/// A model with what is asked of its faces again and again. A face is
/// named here by its place among the model's faces, from zero.
struct Reading<'a> {
    model: &'a Model,
}

impl<'a> Reading<'a> {
    fn shape(&self, face: usize) -> &'a Shape {
        &self.model.faces[face]
    }

    fn index(&self, id: &str) -> usize {
        face_number(id) - 1
    }

    fn id(&self, face: usize) -> String {
        self.model.faces[face].id.clone()
    }

    fn ids(&self, faces: &[usize]) -> Vec<String> {
        faces.iter().map(|&face| self.id(face)).collect()
    }

    fn open(&self, face: usize, from: Up) -> bool {
        self.shape(face).open.contains(&from)
    }

    /// Whether the part stands over both ends of a face along an axis.
    fn shut(&self, face: usize, axis: usize) -> bool {
        !self.open(face, Up::along(axis, true)) && !self.open(face, Up::along(axis, false))
    }

    /// A face that is a cylinder, with its radius.
    fn cylinder(&self, face: usize) -> Option<(&'a Round, f64)> {
        let round = self.shape(face).round.as_ref()?;
        match round.about {
            About::Cylinder { radius } => Some((round, radius)),
            _ => None,
        }
    }

    /// Whether a face stands along one of the part's axes: flat and
    /// square to a plane across the axis, or a cylinder about a line
    /// along it.
    fn upright(&self, face: usize, axis: usize) -> bool {
        let shape = self.shape(face);
        if let Some(flat) = &shape.flat {
            return part_along(flat.normal, axis).abs() < SQUARE;
        }
        self.cylinder(face)
            .is_some_and(|(round, _)| part_along(round.along, axis).abs() > 1.0 - SQUARE)
    }

    /// The direction a flat face looks along, when it is one of the
    /// part's axes.
    fn facing(&self, face: usize) -> Option<Up> {
        axis_of(self.shape(face).flat.as_ref()?.normal)
    }

    /// Every point the model gives of a face's boundary.
    fn points(&self, face: usize) -> impl Iterator<Item = P3> + 'a {
        self.shape(face)
            .loops
            .iter()
            .flatten()
            .flat_map(|edge| std::iter::once(edge.to).chain(edge.arc.map(|arc| arc.mid)))
    }

    /// Whether any of a face stands above the plane through `on` with the
    /// normal `n`.
    fn rises(&self, face: usize, on: P3, n: V3) -> bool {
        self.points(face).any(|p| n.dot(p - on) > OFF)
    }

    /// Whether the part stands on a loop of a flat face: a face across
    /// one of its edges rises from the face's plane.
    fn stands_on(&self, face: usize, of_loop: usize) -> bool {
        let shape = self.shape(face);
        let Some(flat) = &shape.flat else {
            return false;
        };
        let on = shape.loops[0][0].to;
        shape.loops[of_loop]
            .iter()
            .filter_map(|edge| edge.across.as_deref())
            .any(|id| self.rises(self.index(id), on, flat.normal))
    }

    /// Whether a face is a cylinder that goes the whole way round its
    /// axis: an edge of it is a whole circle.
    fn whole_cylinder(&self, face: usize) -> bool {
        self.cylinder(face).is_some()
            && (0..self.shape(face).loops.len()).any(|of_loop| {
                self.shape(face).edges(of_loop).any(|(start, edge)| {
                    edge.curve == Curve::Circle && (start - edge.to).length() < OFF
                })
            })
    }

    /// The faces across the edges of a face that pass `keep`, each once,
    /// in the order of the edges.
    fn across(&self, face: usize, keep: impl Fn(P3, &Edge) -> bool) -> Vec<usize> {
        let shape = self.shape(face);
        let mut found = Vec::new();
        for of_loop in 0..shape.loops.len() {
            for (start, edge) in shape.edges(of_loop) {
                let Some(id) = &edge.across else { continue };
                let other = self.index(id);
                if keep(start, edge) && !found.contains(&other) {
                    found.push(other);
                }
            }
        }
        found
    }

    /// Why a flat face cannot be a region, if it cannot: its loop, or a
    /// loop the part stands on, has an edge that is neither a line nor an
    /// arc; or the part stands over it.
    fn no_region(&self, face: usize) -> Option<Why> {
        let shape = self.shape(face);
        let flat = shape.flat.as_ref()?;
        if flat.covered {
            return Some(Why::Covered);
        }
        for (of_loop, edges) in shape.loops.iter().enumerate() {
            if of_loop > 0 && !self.stands_on(face, of_loop) {
                continue;
            }
            if let Some(curve) = odd_edge(edges) {
                return Some(Why::CurvedEdge(curve.clone()));
            }
        }
        None
    }

    /// A flat face that leans, as a chamfer between two flat faces it
    /// meets along lines that run side by side: the two faces, how far
    /// apart the lines are, and the chamfer's normal. Of several pairs,
    /// the one whose lines lie farthest apart.
    fn chamfer_plane(&self, face: usize) -> Option<(usize, usize, f64, V3)> {
        let shape = self.shape(face);
        let normal = shape.flat.as_ref()?.normal;
        if axis_of(normal).is_some() {
            return None;
        }
        let lines: Vec<(usize, P3, V3, V3)> = shape
            .edges(0)
            .filter(|(_, edge)| edge.curve == Curve::Line)
            .filter_map(|(start, edge)| {
                let other = self.index(edge.across.as_deref()?);
                let other_normal = self.shape(other).flat.as_ref()?.normal;
                Some((other, start, (edge.to - start).unit()?, other_normal))
            })
            .collect();
        let mut best: Option<(usize, usize, f64, V3)> = None;
        for (i, &(a, at_a, along_a, normal_a)) in lines.iter().enumerate() {
            for &(b, at_b, along_b, normal_b) in &lines[i + 1..] {
                if a == b || along_a.cross(along_b).length() > SQUARE {
                    continue;
                }
                // The chamfer leans between the two: its normal is some of
                // each of theirs and nothing else.
                let (aa, ab, bb) = (
                    normal_a.dot(normal_a),
                    normal_a.dot(normal_b),
                    normal_b.dot(normal_b),
                );
                let det = aa * bb - ab * ab;
                if det.abs() < SQUARE {
                    continue;
                }
                let (pa, pb) = (normal.dot(normal_a), normal.dot(normal_b));
                let (of_a, of_b) = ((pa * bb - pb * ab) / det, (pb * aa - pa * ab) / det);
                let rest = normal - normal_a * of_a - normal_b * of_b;
                if of_a <= SQUARE || of_b <= SQUARE || rest.length() > 1e-4 {
                    continue;
                }
                let gap = at_b - at_a;
                let apart = (gap - along_a * gap.dot(along_a)).length();
                if best.is_none_or(|(_, _, held, _)| apart > held + OFF) {
                    best = Some((a, b, apart, normal));
                }
            }
        }
        best
    }
}

/// One set of walls as the model gives it: the face whose loop makes
/// them, the walls, and their faces by number.
struct Ring<'a> {
    base: usize,
    walls: &'a Walls,
    members: Vec<usize>,
}

/// Something proposed, before it has its name.
struct Draft {
    /// The face it is put in order by.
    anchor: usize,
    word: &'static str,
    proposal: Proposal,
}

/// The surfaces of a model that today's `.part` text can say, the setups
/// they are cut in, and the faces it cannot say.
///
/// - The part is held once for each direction it is cut from: first with
///   its z up, and then with another of its axes up for as long as a
///   flat face or a hole is reached by no setup yet, the axis that
///   reaches most of them first. A flat face is reached by a setup that
///   faces it with nothing over it, or that it stands along and lies open
///   from. Flat faces that stand in one chain of walls with a round one,
///   under the part at both ends, ask for no setup, and neither does one
///   that lies in a side of the box that bounds the model: that one is a
///   region in no setup when nothing reaches it.
/// - A flat face that a setup faces, with nothing of the part over it, is
///   a region. Each loop inside it that the part stands on is an island.
/// - The walls a loop makes are an extrude over as much of their height
///   as has none of the part on the tool's side, when a setup looks along
///   them from their open end. One set of wall faces is proposed once.
/// - A round hole is a circle at its mouth.
/// - A chamfer or a rounded edge is listed and no surface.
/// - Names are `Floor`, `Flat`, `Walls` and `Hole` with a number, each
///   counted from one in the order they are written. A floor is a region
///   with the part rising from an edge of its loop.
pub fn propose(model: &Model) -> Proposals {
    let r = Reading { model };
    let count = model.faces.len();

    // Every set of walls the model gives.
    let mut rings: Vec<Ring> = Vec::new();
    for (base, shape) in model.faces.iter().enumerate() {
        for walls in shape.flat.iter().flat_map(|flat| &flat.walls) {
            let members = walls.faces.iter().map(|id| r.index(id)).collect();
            rings.push(Ring {
                base,
                walls,
                members,
            });
        }
    }
    // A whole cylinder with the part outside it is a hole, unless it
    // rises from a floor of its own: then it is the wall of a round
    // pocket.
    let pocket_wall = |face: usize| {
        rings.iter().any(|ring| {
            ring.members == [face] && ring.walls.of_loop == 0 && ring.walls.height > 0.0
        })
    };
    let is_hole: Vec<bool> = (0..count)
        .map(|face| {
            r.whole_cylinder(face)
                && r.cylinder(face).is_some_and(|(round, _)| !round.convex)
                && !pocket_wall(face)
        })
        .collect();
    rings.retain(|ring| !ring.members.iter().all(|&face| is_hole[face]));

    // Holes on one line, of one size and open from the same ends, are one
    // hole: one the part is cut away across.
    let mut holes: BTreeMap<Vec<i64>, Vec<usize>> = BTreeMap::new();
    for face in (0..count).filter(|&face| is_hole[face]) {
        let Some((round, radius)) = r.cylinder(face) else {
            continue;
        };
        let thousandths = |v: f64| (v * 1e3).round() as i64;
        let mut key = vec![
            thousandths(round.at.x),
            thousandths(round.at.y),
            thousandths(round.at.z),
            thousandths(round.along.x * 1e3),
            thousandths(round.along.y * 1e3),
            thousandths(round.along.z * 1e3),
            thousandths(radius),
        ];
        if let Some(up) = axis_of(round.along) {
            key.push(r.open(face, up) as i64);
            key.push(r.open(face, up.opposite()) as i64);
        }
        holes.entry(key).or_default().push(face);
    }
    let holes: Vec<Vec<usize>> = holes.into_values().collect();
    // The directions a hole can be drilled from.
    let hole_ends = |hole: &[usize]| -> Vec<Up> {
        let along = r
            .cylinder(hole[0])
            .and_then(|(round, _)| axis_of(round.along));
        along
            .into_iter()
            .flat_map(|up| [up, up.opposite()])
            .filter(|&up| r.open(hole[0], up))
            .collect()
    };

    // The flat faces that would be regions if a setup faced them.
    let region_ok: Vec<bool> = (0..count)
        .map(|face| r.shape(face).flat.is_some() && r.no_region(face).is_none())
        .collect();
    // The flat faces that lie in a side of the box that bounds the model,
    // looking out of it. A blank may have them already.
    let on_box: Vec<bool> = (0..count)
        .map(|face| {
            r.facing(face).is_some_and(|up| {
                let side = if up.positive() { model.max } else { model.min };
                let off = r.shape(face).loops[0][0].to - side;
                part_along(off, up.axis()).abs() < OFF
            })
        })
        .collect();

    // The chains of walls along one of the part's axes that the part
    // stands over at both ends: from each round wall with the part inside
    // it that no setup sees, through the edges that run along the axis.
    let chains = |held: &[Up]| -> Vec<Vec<usize>> {
        let mut seen = vec![false; count];
        let mut chains = Vec::new();
        for axis in 0..3 {
            if !held.iter().any(|up| up.axis() == axis) {
                continue;
            }
            for start in 0..count {
                let anchors = r.cylinder(start).is_some_and(|(round, _)| round.convex)
                    && r.upright(start, axis)
                    && r.shut(start, axis)
                    && !held.iter().any(|&up| r.open(start, up));
                if !anchors || seen[start] {
                    continue;
                }
                let mut chain = vec![start];
                seen[start] = true;
                let mut next = 0;
                while next < chain.len() {
                    let beside = r.across(chain[next], |from, edge| {
                        edge.curve == Curve::Line
                            && (edge.to - from)
                                .unit()
                                .is_some_and(|d| part_along(d, axis).abs() > 1.0 - SQUARE)
                    });
                    for other in beside {
                        if !seen[other] && r.upright(other, axis) && r.shut(other, axis) {
                            seen[other] = true;
                            chain.push(other);
                        }
                    }
                    next += 1;
                }
                chain.sort_unstable();
                chains.push(chain);
            }
        }
        chains
    };

    // The setups: the part's z up, and then whichever axis reaches most
    // of what no setup reaches yet.
    let mut held = vec![Up::ZPlus];
    loop {
        let chained: BTreeSet<usize> = chains(&held).into_iter().flatten().collect();
        let wants = |up: Up| -> usize {
            let regions = (0..count)
                .filter(|&face| region_ok[face] && r.facing(face) == Some(up))
                .filter(|&face| {
                    !on_box[face]
                        && !chained.contains(&face)
                        && !held
                            .iter()
                            .any(|&h| r.upright(face, h.axis()) && r.open(face, h))
                })
                .count();
            let drilled = holes
                .iter()
                .map(|hole| hole_ends(hole))
                .filter(|ends| ends.contains(&up) && !ends.iter().any(|end| held.contains(end)))
                .count();
            regions + drilled
        };
        let order = [Up::ZMinus, Up::XMinus, Up::XPlus, Up::YMinus, Up::YPlus];
        let mut best: Option<(Up, usize)> = None;
        for up in order.into_iter().filter(|up| !held.contains(up)) {
            let wanted = wants(up);
            if wanted > best.map_or(0, |(_, most)| most) {
                best = Some((up, wanted));
            }
        }
        match best {
            Some((up, _)) => held.push(up),
            None => break,
        }
    }
    let setup_of = |up: Up| held.iter().position(|&h| h == up);
    // The first setup a face lies open from.
    let seen_from = |face: usize| held.iter().position(|&up| r.open(face, up));

    let mut drafts: Vec<Draft> = Vec::new();
    let mut unsaid: Vec<Unsaid> = Vec::new();
    // An edging before its neighbours have names: the face, what it is,
    // the faces it lies between.
    let mut edged: Vec<(usize, Broken, Vec<usize>)> = Vec::new();
    let mut done = vec![false; count];

    // Regions: the flat faces a setup faces, and the ones that lean and
    // are no chamfer.
    let region = |face: usize, setup: Option<usize>| -> Result<Draft, Unsaid> {
        let shape = r.shape(face);
        let drawn = shape.flat.as_ref().and_then(|flat| {
            let frame = frame_through(shape.loops[0][0].to, flat.normal, 0.0)?;
            let outline = outline_in(&frame, shape, 0)?;
            let islands: Option<Vec<Outline>> = (1..shape.loops.len())
                .filter(|&of_loop| r.stands_on(face, of_loop))
                .map(|of_loop| outline_in(&frame, shape, of_loop))
                .collect();
            Some((frame, outline, islands?))
        });
        let Some((frame, outline, islands)) = drawn else {
            return Err(Unsaid {
                faces: vec![shape.id.clone()],
                why: Why::NoArea,
            });
        };
        Ok(Draft {
            anchor: face,
            word: if r.stands_on(face, 0) {
                "Floor"
            } else {
                "Flat"
            },
            proposal: Proposal {
                name: String::new(),
                frame,
                outline,
                islands,
                kind: Kind::Region,
                faces: vec![shape.id.clone()],
                setup,
            },
        })
    };
    for face in (0..count).filter(|&face| region_ok[face]) {
        let setup = match r.facing(face) {
            Some(up) => match setup_of(up) {
                Some(setup) => Some(setup),
                None => continue,
            },
            None if r.chamfer_plane(face).is_some() => continue,
            None => None,
        };
        done[face] = true;
        match region(face, setup) {
            Ok(draft) => drafts.push(draft),
            Err(refused) => unsaid.push(refused),
        }
    }

    // Walls: each set once, from the loop of a face that a setup looks
    // along or that leans, where the setup sees the walls from their open
    // end.
    let mut sets: BTreeMap<Vec<usize>, Vec<&Ring>> = BTreeMap::new();
    for ring in &rings {
        let mut key = ring.members.clone();
        key.sort_unstable();
        sets.entry(key).or_default().push(ring);
    }
    for found in sets.values() {
        // For each face that makes them, the setups that look along them,
        // towards the face or away from it: `None` for a face that leans.
        let mut looked: Vec<(&Ring, Option<usize>)> = Vec::new();
        for ring in found {
            match r.facing(ring.base) {
                Some(up) => {
                    let setups = [up, up.opposite()].into_iter().filter_map(setup_of);
                    looked.extend(setups.map(|setup| (*ring, Some(setup))));
                }
                None => looked.push((*ring, None)),
            }
        }
        if looked.is_empty() {
            continue;
        }
        let sees = |(ring, setup): &(&Ring, Option<usize>)| {
            setup.is_none_or(|setup| ring.members.iter().all(|&face| r.open(face, held[setup])))
        };
        let Some(&(ring, setup)) =
            looked
                .iter()
                .filter(|at| sees(at))
                .min_by_key(|(ring, setup)| {
                    // Of the faces that make them, the one they rise from.
                    let descends = ring.walls.height < 0.0;
                    (setup.unwrap_or(usize::MAX), descends, ring.base)
                })
        else {
            // No setup sees them from an end. Walls a setup reaches from
            // the side are left to what follows.
            let (ring, _) = looked[0];
            let axis = r.facing(ring.base).map(Up::axis);
            if axis.is_some_and(|axis| ring.members.iter().all(|&face| r.shut(face, axis))) {
                for &face in &ring.members {
                    done[face] = true;
                }
                unsaid.push(Unsaid {
                    faces: r.ids(&ring.members),
                    why: Why::Overhung,
                });
            }
            continue;
        };
        for &face in &ring.members {
            done[face] = true;
        }
        let walls = ring.walls;
        let refused = |why| Unsaid {
            faces: walls.faces.clone(),
            why,
        };
        // Along the face's normal the walls run from `foot` to `head`, and
        // the tool's side of them is free of the part from `free` up.
        let (foot, head) = (walls.height.min(0.0), walls.height.max(0.0));
        let free = match (walls.clear, walls.clear_above) {
            (true, _) => foot,
            (false, Some(above)) => above,
            (false, None) => {
                unsaid.push(refused(Why::ToolSideTaken(walls.side)));
                continue;
            }
        };
        let shape = r.shape(ring.base);
        let Some(flat) = &shape.flat else { continue };
        // The frame looks the way the setup does, from the walls' low end
        // as the setup sees them.
        let away = setup.is_some_and(|setup| held[setup].direction().dot(flat.normal) < 0.0);
        let (out, lift, low, high) = if away {
            (-flat.normal, -head, 0.0, head - free)
        } else {
            (flat.normal, foot, free - foot, head - foot)
        };
        let drawn = frame_through(shape.loops[0][0].to, out, lift).and_then(|frame| {
            let outline = outline_in(&frame, shape, walls.of_loop)?;
            Some((frame, outline))
        });
        let Some((frame, outline)) = drawn else {
            unsaid.push(refused(Why::NoArea));
            continue;
        };
        if !walls.clear {
            unsaid.push(refused(Why::ToolSideTakenPartly {
                side: walls.side,
                low: length(low),
                high: length(high),
            }));
        }
        drafts.push(Draft {
            anchor: ring.base,
            word: "Walls",
            proposal: Proposal {
                name: String::new(),
                frame,
                outline,
                islands: Vec::new(),
                kind: Kind::Extrude {
                    low: length(low),
                    high: length(high),
                    side: walls.side,
                },
                faces: walls.faces.clone(),
                setup,
            },
        });
    }

    // Holes: a circle at the mouth, on a frame that looks out of it.
    for hole in &holes {
        let Some((round, radius)) = r.cylinder(hole[0]) else {
            continue;
        };
        for &face in hole {
            done[face] = true;
        }
        let ends = hole_ends(hole);
        let from = held.iter().copied().find(|up| ends.contains(up));
        let out = from.map_or(round.along, Up::direction);
        let spans = hole.iter().filter_map(|&face| r.cylinder(face));
        let (bottom, top) = spans.fold((f64::MAX, f64::MIN), |(low, high), (round, _)| {
            (low.min(round.span[0]), high.max(round.span[1]))
        });
        let mouth = if out.dot(round.along) > 0.0 {
            top
        } else {
            bottom
        };
        let on_axis = round.at + round.along * mouth;
        let Some(frame) = frame_through(on_axis, out, 0.0) else {
            continue;
        };
        let centre = frame.drawn(on_axis);
        drafts.push(Draft {
            anchor: hole[0],
            word: "Hole",
            proposal: Proposal {
                name: String::new(),
                frame,
                outline: Outline::Circle {
                    centre: [length(centre[0]), length(centre[1])],
                    dia: length(2.0 * radius),
                },
                islands: Vec::new(),
                kind: Kind::Hole {
                    dia: length(2.0 * radius),
                    depth: length(top - bottom),
                    through: axis_of(round.along).map(|_| ends.len() == 2),
                },
                faces: r.ids(hole),
                setup: from.and_then(setup_of),
            },
        });
    }

    // Walls the part stands over at both ends.
    for chain in chains(&held) {
        let left: Vec<usize> = chain.into_iter().filter(|&face| !done[face]).collect();
        if left.is_empty() {
            continue;
        }
        for &face in &left {
            done[face] = true;
        }
        unsaid.push(Unsaid {
            faces: r.ids(&left),
            why: Why::Overhung,
        });
    }

    // Chamfers: a flat face that leans between two it meets along lines
    // side by side, and a cone between two faces. And the round of a
    // corner, which is part of a ring.
    let left: Vec<usize> = (0..count).filter(|&face| !done[face]).collect();
    for face in left {
        let shape = r.shape(face);
        if let Some((a, b, apart, normal)) = r.chamfer_plane(face) {
            // Measured along the direction one of the two faces a setup
            // from, and failing that along the first one's normal.
            let normals = [a, b].map(|other| r.shape(other).flat.as_ref().map(|f| f.normal));
            let axis = normals
                .into_iter()
                .flatten()
                .find(|&n| axis_of(n).is_some_and(|up| setup_of(up).is_some()))
                .or(normals[0]);
            let Some(axis) = axis else { continue };
            let lean = normal.dot(axis).abs().min(1.0);
            done[face] = true;
            edged.push((
                face,
                Broken::Chamfer {
                    size: length(apart * (1.0 - lean * lean).sqrt()),
                    angle: snap(lean.pasin().to_degrees()),
                },
                vec![a, b],
            ));
            continue;
        }
        let Some(round) = &shape.round else { continue };
        let rims = r.across(face, |_, edge| edge.curve == Curve::Circle);
        match round.about {
            About::Cone { half_angle } if rims.len() == 2 => {
                done[face] = true;
                edged.push((
                    face,
                    Broken::Chamfer {
                        size: length(round.span[1] - round.span[0]),
                        angle: snap(half_angle),
                    },
                    rims,
                ));
            }
            About::Torus { minor, .. } => {
                // The faces whose edge it rounds meet it along arcs about
                // its own axis.
                let about_axis = |edge: &Edge| {
                    edge.arc.is_some_and(|arc| {
                        let off = arc.centre - round.at;
                        (off - round.along * off.dot(round.along)).length() < OFF
                    })
                };
                done[face] = true;
                edged.push((
                    face,
                    Broken::Rounded {
                        radius: length(minor),
                        inside: !round.convex,
                    },
                    r.across(face, |_, edge| about_axis(edge)),
                ));
            }
            _ => {}
        }
    }

    // Setup by setup: the walls it reaches that go round no loop, and the
    // round faces it sees that are no walls of its own, which are edges
    // rounded.
    let rounded = |face: usize| -> Option<(Broken, Vec<usize>)> {
        let (round, radius) = r.cylinder(face)?;
        let beside = r.across(face, |from, edge| {
            edge.curve == Curve::Line
                && (edge.to - from)
                    .unit()
                    .is_some_and(|d| d.cross(round.along).length() < SQUARE)
        });
        (beside.len() >= 2).then_some((
            Broken::Rounded {
                radius: length(radius),
                inside: !round.convex,
            },
            beside,
        ))
    };
    for &up in &held {
        let mut left: BTreeSet<usize> = (0..count)
            .filter(|&face| !done[face] && r.upright(face, up.axis()) && r.open(face, up))
            .collect();
        // The ones that meet along an edge are one line.
        while let Some(start) = left.pop_first() {
            let mut chain = vec![start];
            let mut next = 0;
            while next < chain.len() {
                for other in r.across(chain[next], |_, _| true) {
                    if left.remove(&other) {
                        chain.push(other);
                    }
                }
                next += 1;
            }
            chain.sort_unstable();
            for &face in &chain {
                done[face] = true;
            }
            unsaid.push(Unsaid {
                faces: r.ids(&chain),
                why: Why::OpenWalls,
            });
        }
        let seen: Vec<usize> = (0..count)
            .filter(|&face| !done[face] && r.open(face, up))
            .collect();
        for face in seen {
            if let Some((what, beside)) = rounded(face) {
                done[face] = true;
                edged.push((face, what, beside));
            }
        }
    }

    // What is left.
    for face in (0..count).filter(|&face| !done[face]) {
        let shape = r.shape(face);
        if let Some((what, beside)) = rounded(face) {
            edged.push((face, what, beside));
            continue;
        }
        let why = if shape.flat.is_none() {
            Why::Curved(shape.surface.clone())
        } else if let Some(why) = r.no_region(face) {
            why
        } else if on_box[face] {
            // A side of the box that nothing here reaches is still a
            // region, in no setup.
            match region(face, None) {
                Ok(draft) => drafts.push(draft),
                Err(refused) => unsaid.push(refused),
            }
            continue;
        } else {
            Why::NoSetup
        };
        unsaid.push(Unsaid {
            faces: vec![shape.id.clone()],
            why,
        });
    }

    // Setup by setup, the surfaces in the order of their faces and then
    // the holes; and each kind of name counted in that order.
    drafts.sort_by_key(|draft| {
        (
            draft.proposal.setup.unwrap_or(usize::MAX),
            draft.word == "Hole",
            draft.anchor,
            draft.word == "Walls",
        )
    });
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let surfaces: Vec<Proposal> = drafts
        .into_iter()
        .map(|draft| {
            let n = counts.entry(draft.word).or_insert(0);
            *n += 1;
            Proposal {
                name: format!("{}{n}", draft.word),
                ..draft.proposal
            }
        })
        .collect();
    // A face goes by the name of the walls it is in, or of its region.
    let named = |face: usize| -> String {
        let id = r.id(face);
        let of = |walls: bool| {
            surfaces.iter().find(|p| {
                matches!(p.kind, Kind::Extrude { .. }) == walls
                    && !matches!(p.kind, Kind::Hole { .. })
                    && p.faces.contains(&id)
            })
        };
        match of(true).or(of(false)) {
            Some(p) => format!("`{}`", p.name),
            None => id,
        }
    };
    edged.sort_by_key(|(face, _, _)| *face);
    let edgings = edged
        .into_iter()
        .map(|(face, what, beside)| Edging {
            face: r.id(face),
            what,
            between: beside.into_iter().map(named).collect(),
            setup: seen_from(face),
        })
        .collect();
    unsaid.sort_by_key(|unsaid| unsaid.faces.iter().map(|id| face_number(id)).min());
    let mut sides = 0;
    let setups = held
        .iter()
        .enumerate()
        .map(|(i, &up)| Held {
            name: match up {
                Up::ZPlus => "Top".to_string(),
                Up::ZMinus => "Back".to_string(),
                _ => {
                    sides += 1;
                    format!("Side{sides}")
                }
            },
            up,
            offset: format!("G{}", 54 + i),
        })
        .collect();
    Proposals {
        source: model.source.clone(),
        stock: Bounds {
            min: model.min,
            max: model.max,
        },
        setups,
        surfaces,
        edgings,
        unsaid,
    }
}

impl Proposals {
    /// The statements as `.part` text: `units`, the bounding box as
    /// `stock`, a `setup` for each way the part is held, and setup by
    /// setup each surface's frame, its curves and itself, each hole's
    /// frame and circle, and as comments the chamfers and rounded edges
    /// that setup sees. There are no tools and no runs, which are
    /// choices.
    ///
    /// Lengths are written to a tenth of a micron and directions to nine
    /// decimals, so the same proposals are the same bytes wherever they
    /// are written.
    pub fn text(&self) -> String {
        use fmt::Write;
        let mut out = String::new();
        let Bounds { min, max } = self.stock;
        let size = |v: f64| number(length(v), DECIMALS);
        // Writing to a `String` cannot fail.
        let _ = writeln!(
            out,
            "# The surfaces of {}, as `cargo bedev import` reads them.\nunits mm\n",
            self.source
        );
        let _ = writeln!(
            out,
            "# The box that bounds the model. The blank is yours to say.\n\
             stock Box(w={}, l={}, h={}, x={}, y={}, z={})",
            size(max.x - min.x),
            size(max.y - min.y),
            size(max.z - min.z),
            size(min.x),
            size(min.y),
            size(max.z)
        );
        let _ = writeln!(
            out,
            "\n# How the part is held, once for each direction it is cut from. The work\n\
             # offsets, and where each setup sits, are yours to say."
        );
        for held in &self.setups {
            let turned = held.turned().map_or(String::new(), |(x, z)| {
                format!(
                    ", x={}, z={}",
                    triple(x.x, x.y, x.z, 0),
                    triple(z.x, z.y, z.z, 0)
                )
            });
            let _ = writeln!(
                out,
                "setup {}(offset={}, sits=0 0 0{turned})",
                held.name, held.offset
            );
        }
        let groups = (0..self.setups.len()).map(Some).chain([None]);
        for group in groups {
            let surfaces: Vec<&Proposal> =
                self.surfaces.iter().filter(|p| p.setup == group).collect();
            let edgings: Vec<&Edging> = self.edgings.iter().filter(|e| e.setup == group).collect();
            if surfaces.is_empty() && edgings.is_empty() {
                continue;
            }
            let _ = match group {
                Some(setup) => {
                    let held = &self.setups[setup];
                    writeln!(
                        out,
                        "\n# Cut in {}, the part's {} up.",
                        held.name,
                        held.up.word()
                    )
                }
                None => writeln!(out, "\n# Cut in no setup proposed here."),
            };
            for p in surfaces {
                write_proposal(&mut out, p);
            }
            if !edgings.is_empty() {
                let _ = writeln!(out, "\n# Edges broken, which no surface here says:");
                for edging in edgings {
                    let _ = writeln!(out, "# {edging}");
                }
            }
        }
        out
    }
}

/// One proposal's statements, under a comment that names its faces.
fn write_proposal(out: &mut String, p: &Proposal) {
    use fmt::Write;
    let Frame { origin, normal, u } = p.frame;
    // Writing to a `String` cannot fail.
    let _ = match p.kind {
        Kind::Hole {
            dia,
            depth,
            through,
        } => writeln!(
            out,
            "\n# {}: a hole of dia {}, {} deep along {}{}",
            p.faces.join(" "),
            number(dia, DECIMALS),
            number(depth, DECIMALS),
            triple(-normal.x, -normal.y, -normal.z, 9),
            match through {
                Some(true) => ", through",
                Some(false) => ", blind",
                None => "",
            }
        ),
        _ => writeln!(out, "\n# {}", p.faces.join(" ")),
    };
    let _ = writeln!(
        out,
        "frame {}(origin={}, normal={}, u={})",
        p.frame_name(),
        triple(origin.x, origin.y, origin.z, DECIMALS),
        triple(normal.x, normal.y, normal.z, 9),
        triple(u.x, u.y, u.z, 9)
    );
    let curve = |out: &mut String, name: &str, outline: &Outline| {
        let _ = match outline {
            Outline::Circle { centre, dia } => writeln!(
                out,
                "curve {name} Circle(frame={}, centre={}, dia={})",
                p.frame_name(),
                pair(*centre),
                number(*dia, DECIMALS)
            ),
            Outline::Loop(corners) => {
                let _ = writeln!(out, "curve {name} Loop(frame={}", p.frame_name());
                for corner in corners {
                    let _ = writeln!(out, "    {}", pair(corner.at));
                    if let Some(bend) = corner.bend {
                        let _ = writeln!(
                            out,
                            "    arc {} {}",
                            pair(bend.centre),
                            if bend.ccw { "ccw" } else { "cw" }
                        );
                    }
                }
                writeln!(out, ")")
            }
        };
    };
    curve(out, &p.loop_name(), &p.outline);
    for (i, island) in p.islands.iter().enumerate() {
        curve(out, &p.island_name(i), island);
    }
    let _ = match p.kind {
        Kind::Hole { .. } => Ok(()),
        Kind::Region => {
            let less: Vec<String> = (0..p.islands.len()).map(|i| p.island_name(i)).collect();
            let less = match less.is_empty() {
                true => String::new(),
                false => format!(", less={}", less.join(" ")),
            };
            writeln!(
                out,
                "surface {} Region(loop={}{less})",
                p.name,
                p.loop_name()
            )
        }
        Kind::Extrude { low, high, side } => writeln!(
            out,
            "surface {} Extrude(loop={}, low={}, high={}, side={})",
            p.name,
            p.loop_name(),
            number(low, DECIMALS),
            number(high, DECIMALS),
            match side {
                ToolSide::Inside => "inside",
                ToolSide::Outside => "outside",
            }
        ),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fixture, fixtures_named};
    use bedev_project::{Project, SurfaceKind};
    use bedev_stock::Blank;

    /// How far a point of the model, written to a millionth, may lie from
    /// where a proposal written to a tenth of a micron puts it.
    const NEAR: f64 = 2e-3;

    /// Every carried model with what it proposes.
    fn carried() -> Vec<(String, Model, Proposals)> {
        let names = fixtures_named(".faces.golden.json");
        assert_eq!(names.len(), 30);
        names
            .into_iter()
            .map(|name| {
                let model = Model::parse(&fixture(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
                let proposals = propose(&model);
                (name, model, proposals)
            })
            .collect()
    }

    fn proposed(name: &str) -> (Model, Proposals) {
        let model = Model::parse(&fixture(name)).unwrap();
        let proposals = propose(&model);
        (model, proposals)
    }

    /// The points the model gives of one loop of a face: where each edge
    /// ends, and the middle of each arc.
    fn points_of(shape: &Shape, of_loop: usize) -> Vec<P3> {
        shape.loops[of_loop]
            .iter()
            .flat_map(|edge| std::iter::once(edge.to).chain(edge.arc.map(|arc| arc.mid)))
            .collect()
    }

    /// The outline a proposal's curve reads back as.
    fn read_outline(project: &Project, name: &str) -> (bedev_surface::Outline, Frame) {
        let curve = project
            .curves
            .iter()
            .find(|curve| curve.name == name)
            .unwrap_or_else(|| panic!("no curve {name}"));
        let frame = &project.frames[curve.frame];
        let frame = Frame {
            origin: frame.origin,
            normal: frame.normal,
            u: frame.u,
        };
        (
            curve.outline().unwrap_or_else(|e| panic!("{name}: {e:?}")),
            frame,
        )
    }

    #[test]
    fn a_number_is_written_with_no_more_decimals_than_it_needs() {
        assert_eq!(number(10.0, 4), "10");
        assert_eq!(number(-0.0, 4), "0");
        assert_eq!(number(length(-1e-12), 4), "0");
        assert_eq!(number(length(0.1 + 0.2), 4), "0.3");
        assert_eq!(number(-12.5, 4), "-12.5");
        assert_eq!(number(length(8.000011765512), 4), "8");
        assert_eq!(number(0.939683631, 9), "0.939683631");
    }

    #[test]
    fn a_frame_draws_in_the_parts_coordinates_where_it_can() {
        let on = P3::new(1.0, 2.0, 3.0);
        let frame = frame_through(on, V3::Z, 0.0).unwrap();
        assert_eq!(
            (frame.origin, frame.normal, frame.u),
            (P3::new(0.0, 0.0, 3.0), V3::Z, V3::X)
        );
        assert_eq!(frame.drawn(on), [1.0, 2.0]);
        // Seen from below, and the plane moved with the lift.
        let frame = frame_through(on, -V3::Z, -2.0).unwrap();
        assert_eq!(
            (frame.origin, frame.normal, frame.u),
            (P3::new(0.0, 0.0, 5.0), -V3::Z, V3::X)
        );
        assert_eq!(frame.drawn(on), [1.0, -2.0]);
        // Normal along x: the part's y is the direction across.
        let frame = frame_through(on, V3::X, 0.0).unwrap();
        assert_eq!((frame.origin, frame.u), (P3::new(1.0, 0.0, 0.0), V3::Y));
        assert!(frame_through(on, V3::new(0.0, 0.0, 0.0), 0.0).is_none());
    }

    #[test]
    fn each_setup_stands_its_direction_along_the_machines_z() {
        let setups: Vec<Held> = Up::ALL
            .into_iter()
            .enumerate()
            .map(|(i, up)| Held {
                name: format!("S{i}"),
                up,
                offset: format!("G{}", 54 + i),
            })
            .collect();
        let proposals = Proposals {
            source: "none.step".to_string(),
            stock: Bounds {
                min: P3::ORIGIN,
                max: P3::new(1.0, 1.0, 1.0),
            },
            setups: setups.clone(),
            surfaces: Vec::new(),
            edgings: Vec::new(),
            unsaid: Vec::new(),
        };
        let text = proposals.text();
        let project = Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(project.setups.len(), 6);
        for (read, held) in project.setups.iter().zip(&setups) {
            let seen = match &read.turned {
                Some(turned) => turned.on_machine(held.up.direction()),
                None => held.up.direction(),
            };
            assert!(
                (seen - V3::Z).length() < 1e-12,
                "{}: {seen:?}",
                held.up.word()
            );
            assert_eq!(read.turned.is_none(), held.up == Up::ZPlus);
        }
    }

    #[test]
    fn the_same_model_proposes_the_same_bytes() {
        for (name, model, proposals) in carried() {
            let again = propose(&model);
            assert_eq!(proposals, again, "{name}");
            assert_eq!(proposals.text(), again.text(), "{name}");
        }
    }

    #[test]
    fn every_face_is_proposed_or_an_edging_or_listed_with_its_reason() {
        for (name, model, proposals) in carried() {
            let said: BTreeSet<&String> =
                proposals.surfaces.iter().flat_map(|p| &p.faces).collect();
            let edged: BTreeSet<&String> = proposals.edgings.iter().map(|e| &e.face).collect();
            let listed: BTreeSet<&String> =
                proposals.unsaid.iter().flat_map(|u| &u.faces).collect();
            for shape in &model.faces {
                let places = [&said, &edged, &listed]
                    .iter()
                    .filter(|set| set.contains(&shape.id))
                    .count();
                assert!(places > 0, "{name}: {} is dropped", shape.id);
                // An edging is nothing else.
                assert!(
                    !edged.contains(&shape.id) || places == 1,
                    "{name}: {}",
                    shape.id
                );
            }
            for unsaid in &proposals.unsaid {
                assert!(!unsaid.to_string().is_empty());
                let all_said = unsaid.faces.iter().all(|id| said.contains(id));
                // Only walls said in part are both said and listed.
                assert_eq!(
                    matches!(unsaid.why, Why::ToolSideTakenPartly { .. }),
                    all_said,
                    "{name}: {unsaid}"
                );
                for id in &unsaid.faces {
                    let shape = model.face(id).unwrap();
                    match &unsaid.why {
                        Why::Curved(surface) => {
                            assert!(shape.flat.is_none() && &shape.surface == surface)
                        }
                        Why::CurvedEdge(curve) => assert!(
                            shape.loops.iter().flatten().any(|e| &e.curve == curve),
                            "{name}: {id}"
                        ),
                        Why::Covered => {
                            assert!(shape.flat.as_ref().unwrap().covered, "{name}: {id}")
                        }
                        Why::NoSetup => {
                            let normal = shape.flat.as_ref().unwrap().normal;
                            let up = axis_of(normal).unwrap();
                            assert!(proposals.setups.iter().all(|s| s.up != up), "{name}: {id}");
                        }
                        _ => {}
                    }
                }
            }
            // A setup is proposed once, the first with the part's z up, and
            // each is the first setup of something.
            assert_eq!(proposals.setups[0].up, Up::ZPlus, "{name}");
            let ups: BTreeSet<&str> = proposals.setups.iter().map(|s| s.up.word()).collect();
            assert_eq!(ups.len(), proposals.setups.len(), "{name}");
            for p in &proposals.surfaces {
                assert!(p.setup.is_none_or(|s| s < proposals.setups.len()), "{name}");
            }
        }
    }

    #[test]
    fn the_text_reads_as_a_project_with_what_is_proposed() {
        let (mut arcs, mut circles) = (0, 0);
        for (name, _, proposals) in carried() {
            let text = proposals.text();
            let project = Project::read(&text).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            assert_eq!(
                project.stock,
                Blank::Box {
                    min: proposals.stock.min,
                    max: proposals.stock.max
                },
                "{name}"
            );
            assert_eq!(project.setups.len(), proposals.setups.len(), "{name}");
            for (read, held) in project.setups.iter().zip(&proposals.setups) {
                assert_eq!((&read.name, &read.offset), (&held.name, &held.offset));
                let seen = match &read.turned {
                    Some(turned) => turned.on_machine(held.up.direction()),
                    None => held.up.direction(),
                };
                assert!((seen - V3::Z).length() < 1e-12, "{name}: {}", held.name);
            }
            let surfaces: Vec<&Proposal> = proposals
                .surfaces
                .iter()
                .filter(|p| !matches!(p.kind, Kind::Hole { .. }))
                .collect();
            assert_eq!(project.surfaces.len(), surfaces.len(), "{name}");
            for (read, p) in project.surfaces.iter().zip(&surfaces) {
                assert_eq!(read.name, p.name, "{name}");
                assert_eq!(project.curves[read.curve].name, p.loop_name(), "{name}");
                assert_eq!(read.less.len(), p.islands.len(), "{name}: {}", p.name);
                for (i, &less) in read.less.iter().enumerate() {
                    assert_eq!(project.curves[less].name, p.island_name(i), "{name}");
                }
                match (&read.kind, p.kind) {
                    (SurfaceKind::Region(_), Kind::Region) => {}
                    (SurfaceKind::Extrude(walls), Kind::Extrude { low, high, side }) => {
                        assert_eq!(
                            (walls.low(), walls.high(), walls.tool_side()),
                            (low, high, side),
                            "{name}: {}",
                            p.name
                        );
                        assert!(0.0 <= low && low < high, "{name}: {}", p.name);
                    }
                    (read, _) => panic!("{name}: {} reads as a {}", p.name, read.word()),
                }
                // The tool stands along the direction of the setup the
                // surface is cut in.
                if let Some(setup) = p.setup {
                    let up = proposals.setups[setup].up.direction();
                    assert!((read.axis() - up).length() < 1e-9, "{name}: {}", p.name);
                }
            }
            for p in &proposals.surfaces {
                let (read, frame) = read_outline(&project, &p.loop_name());
                assert!((frame.normal - p.frame.normal).length() < 1e-8, "{name}");
                assert!((frame.u - p.frame.u).length() < 1e-8, "{name}");
                assert!((frame.origin - p.frame.origin).length() < 1e-9, "{name}");
                assert!(read.twice_area() > 0.0, "{name}: {}", p.name);
                match &p.outline {
                    Outline::Circle { .. } => circles += 1,
                    Outline::Loop(corners) => {
                        assert_eq!(read.corners().len(), corners.len(), "{name}: {}", p.name);
                        arcs += corners.iter().filter(|c| c.bend.is_some()).count();
                    }
                }
            }
        }
        assert!(
            arcs >= 30 && circles >= 30,
            "{arcs} arcs, {circles} circles"
        );
    }

    #[test]
    fn every_region_lies_on_its_face_with_its_normal_out_of_the_material() {
        let (mut regions, mut islands) = (0, 0);
        for (name, model, proposals) in carried() {
            let project = Project::read(&proposals.text()).unwrap();
            for p in proposals.surfaces.iter().filter(|p| p.kind == Kind::Region) {
                regions += 1;
                let [id] = p.faces.as_slice() else {
                    panic!("{name}: {} is of {:?}", p.name, p.faces)
                };
                let shape = model.face(id).unwrap();
                let flat = shape.flat.as_ref().unwrap();
                assert!(!flat.covered, "{name}: {id}");
                assert!(p.frame.normal.dot(flat.normal) > 1.0 - 1e-9, "{name}: {id}");
                assert!(p.frame.normal.dot(p.frame.u).abs() < 1e-9, "{name}: {id}");
                // Every point the model gives of the loop is on the curve
                // that is read back, and in its plane.
                let on_curve = |curve: &str, of_loop: usize| {
                    let (outline, frame) = read_outline(&project, curve);
                    for point in points_of(shape, of_loop) {
                        let height = frame.normal.dot(point - frame.origin);
                        assert!(height.abs() < NEAR, "{name}: {id} is {height} off");
                        let off = outline.off(frame.drawn(point));
                        assert!(off < NEAR, "{name}: {curve} is {off} off {point:?}");
                    }
                    outline
                };
                let outer = on_curve(&p.loop_name(), 0);
                // The loops left out are the ones the part stands on, each
                // inside the outer one.
                let stood: Vec<usize> = (1..shape.loops.len())
                    .filter(|&of_loop| {
                        shape.loops[of_loop].iter().any(|edge| {
                            let other = model.face(edge.across.as_deref().unwrap()).unwrap();
                            (0..other.loops.len())
                                .flat_map(|l| points_of(other, l))
                                .any(|q| flat.normal.dot(q - edge.to) > NEAR)
                        })
                    })
                    .collect();
                assert_eq!(stood.len(), p.islands.len(), "{name}: {id}");
                for (i, &of_loop) in stood.iter().enumerate() {
                    islands += 1;
                    let island = on_curve(&p.island_name(i), of_loop);
                    assert!(outer.holds(island.corners()[0]), "{name}: {id}");
                }
            }
        }
        assert!(
            regions > 120 && islands >= 8,
            "{regions} regions, {islands}"
        );
    }

    #[test]
    fn every_extrude_is_its_wall_faces_with_the_tool_on_their_open_side() {
        let (mut inside_sets, mut outside_sets, mut round) = (0, 0, 0);
        for (name, model, proposals) in carried() {
            let project = Project::read(&proposals.text()).unwrap();
            let mut seen = BTreeSet::new();
            for p in &proposals.surfaces {
                let Kind::Extrude { high, side, .. } = p.kind else {
                    continue;
                };
                match side {
                    ToolSide::Inside => inside_sets += 1,
                    ToolSide::Outside => outside_sets += 1,
                }
                // One set of walls is proposed once.
                let mut key = p.faces.clone();
                key.sort();
                assert!(seen.insert(key), "{name}: {} twice", p.name);
                let (outline, frame) = read_outline(&project, &p.loop_name());
                let mut tallest = f64::MIN;
                for id in &p.faces {
                    let wall = model.face(id).unwrap();
                    if wall.round.is_some() {
                        round += 1;
                    }
                    // A wall stands over the loop along one side of it at
                    // least. It may go on past the side's ends, as a wall
                    // a step cuts across does.
                    let mut over = 0;
                    let points = points_of(wall, 0);
                    for point in &points {
                        let height = frame.normal.dot(*point - frame.origin);
                        tallest = tallest.max(height);
                        if outline.off(frame.drawn(*point)) < NEAR {
                            over += 1;
                        }
                    }
                    assert!(over >= 2, "{name}: {id} is off {}", p.loop_name());
                    // A flat wall's normal points to the tool's side: a
                    // step along it from the middle of one of its edges
                    // along the loop is inside the loop for a tool inside,
                    // and outside it otherwise.
                    let Some(flat) = &wall.flat else { continue };
                    assert!(frame.normal.dot(flat.normal).abs() < 1e-6, "{name}: {id}");
                    let (from, edge) = wall
                        .edges(0)
                        .find(|(from, edge)| {
                            edge.curve == Curve::Line
                                && frame.normal.dot(edge.to - *from).abs() < NEAR
                        })
                        .unwrap();
                    let middle = from + (edge.to - from) * 0.5 + flat.normal * 0.01;
                    assert_eq!(
                        outline.holds(frame.drawn(middle)),
                        side == ToolSide::Inside,
                        "{name}: {id}"
                    );
                }
                // The walls end where the shortest of them does.
                assert!(high < tallest + NEAR, "{name}: {} to {high}", p.name);
            }
        }
        assert!(
            inside_sets >= 10 && outside_sets >= 15 && round >= 20,
            "{inside_sets} {outside_sets} {round}"
        );
    }

    #[test]
    fn every_hole_is_a_circle_on_its_axis_at_its_mouth() {
        let mut holes = 0;
        for (name, model, proposals) in carried() {
            for p in &proposals.surfaces {
                let Kind::Hole {
                    dia,
                    depth,
                    through,
                } = p.kind
                else {
                    continue;
                };
                holes += 1;
                let Outline::Circle { centre, dia: drawn } = p.outline else {
                    panic!("{name}: {} is no circle", p.name)
                };
                assert_eq!(dia, drawn, "{name}: {}", p.name);
                let mouth = p.frame.at(centre);
                let (mut low, mut high) = (f64::MAX, f64::MIN);
                for id in &p.faces {
                    let shape = model.face(id).unwrap();
                    let wall = shape.round.as_ref().unwrap();
                    let About::Cylinder { radius } = wall.about else {
                        panic!("{name}: {id} is no cylinder")
                    };
                    assert!(!wall.convex, "{name}: {id}");
                    assert!((2.0 * radius - dia).abs() < NEAR, "{name}: {id}");
                    assert!(
                        p.frame.normal.cross(wall.along).length() < 1e-6,
                        "{name}: {id}"
                    );
                    let off = mouth - wall.at;
                    let beside = off - wall.along * off.dot(wall.along);
                    assert!(beside.length() < NEAR, "{name}: {id} is off its axis");
                    // The hole goes into the part from its mouth.
                    for point in points_of(shape, 0) {
                        let height = p.frame.normal.dot(point - mouth);
                        assert!(height < NEAR, "{name}: {id} rises {height} from its mouth");
                        low = low.min(height);
                        high = high.max(height);
                    }
                    if let (Some(setup), Some(through)) = (p.setup, through) {
                        let up = proposals.setups[setup].up;
                        assert!(shape.open.contains(&up), "{name}: {id}");
                        assert_eq!(shape.open.contains(&up.opposite()), through, "{name}: {id}");
                    }
                }
                assert!((high - low - depth).abs() < NEAR, "{name}: {}", p.name);
            }
        }
        assert!(holes >= 8, "{holes} holes");
    }

    #[test]
    fn a_block_cut_from_two_sides_is_two_setups_with_arcs_in_its_loops() {
        let (_, proposals) = proposed("round_corners.faces.golden.json");
        let setups: Vec<(&str, Up)> = proposals
            .setups
            .iter()
            .map(|s| (s.name.as_str(), s.up))
            .collect();
        assert_eq!(setups, [("Top", Up::ZPlus), ("Back", Up::ZMinus)]);
        let named = |name: &str| proposals.surfaces.iter().find(|p| p.name == name).unwrap();
        let on = |faces: &[&str]| {
            let mut wanted: Vec<String> = faces.iter().map(|id| id.to_string()).collect();
            wanted.sort();
            proposals
                .surfaces
                .iter()
                .find(|p| {
                    let mut own = p.faces.clone();
                    own.sort();
                    own == wanted
                })
                .unwrap()
        };

        // The pocket's floor: four lines and four arcs, less the boss.
        let floor = on(&["F26"]);
        assert_eq!((floor.name.as_str(), floor.setup), ("Floor2", Some(0)));
        assert_eq!(floor.frame.origin, P3::new(0.0, 0.0, 12.0));
        let Outline::Loop(corners) = &floor.outline else {
            panic!("{:?}", floor.outline)
        };
        assert_eq!(corners.len(), 8);
        assert_eq!(
            corners[0],
            Corner {
                at: [8.0, 12.0],
                bend: Some(Bend {
                    centre: [12.0, 12.0],
                    ccw: true
                })
            }
        );
        assert_eq!(corners[1].bend, None);
        assert_eq!(
            floor.islands,
            [Outline::Circle {
                centre: [24.0, 20.0],
                dia: 10.0
            }]
        );
        // Its walls are said only above the boss that stands inside them.
        let walls = named("Walls3");
        assert_eq!(walls.faces.len(), 8);
        assert_eq!(
            walls.kind,
            Kind::Extrude {
                low: 5.0,
                high: 8.0,
                side: ToolSide::Inside
            }
        );
        assert!(proposals.unsaid.iter().any(|u| u.faces == walls.faces
            && u.why
                == Why::ToolSideTakenPartly {
                    side: ToolSide::Inside,
                    low: 5.0,
                    high: 8.0
                }));
        // The boss has the block outside it all the way up, and is listed.
        let boss = proposals
            .unsaid
            .iter()
            .find(|u| u.faces == ["F28"])
            .unwrap();
        assert_eq!(boss.why, Why::ToolSideTaken(ToolSide::Outside));

        // The recess in the back: its floor looks down, and its walls are
        // whole, cut in the second setup.
        let recess = on(&["F27"]);
        assert_eq!(recess.setup, Some(1));
        assert_eq!(recess.frame.normal, -V3::Z);
        assert_eq!(recess.frame.origin, P3::new(0.0, 0.0, 3.0));
        let back_walls = named("Walls4");
        assert_eq!(back_walls.setup, Some(1));
        assert_eq!(
            back_walls.kind,
            Kind::Extrude {
                low: 0.0,
                high: 3.0,
                side: ToolSide::Inside
            }
        );
        assert_eq!(back_walls.outline, recess.outline);

        // The through hole is a circle at its mouth in the top. The blind
        // one has a flat floor, and is a round pocket.
        let hole = named("Hole1");
        assert_eq!(
            hole.kind,
            Kind::Hole {
                dia: 4.0,
                depth: 20.0,
                through: Some(true)
            }
        );
        assert_eq!(
            hole.outline,
            Outline::Circle {
                centre: [50.0, 20.0],
                dia: 4.0
            }
        );
        assert_eq!(hole.frame.origin, P3::new(0.0, 0.0, 20.0));
        let bottom = on(&["F25"]);
        let bore = on(&["F7"]);
        assert_eq!(bottom.kind, Kind::Region);
        assert_eq!(
            bore.kind,
            Kind::Extrude {
                low: 0.0,
                high: 6.0,
                side: ToolSide::Inside
            }
        );
        assert_eq!(bore.outline, bottom.outline);

        let text = proposals.text();
        for line in [
            "setup Back(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)",
            "# Cut in Back, the part's z- up.",
            "    arc 12 12 ccw",
            "curve Floor2Island1 Circle(frame=Floor2Frame, centre=24 20, dia=10)",
            "surface Floor2 Region(loop=Floor2Loop, less=Floor2Island1)",
            "# F16: a hole of dia 4, 20 deep along 0 0 -1, through",
            "curve Hole1 Circle(frame=Hole1Frame, centre=50 20, dia=4)",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
    }

    #[test]
    fn a_plain_plate_is_one_setup_and_its_back_is_a_region_in_none() {
        let (_, proposals) = proposed("pocket_plate.faces.golden.json");
        assert_eq!(proposals.setups.len(), 1);
        let back: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| p.frame.normal == -V3::Z)
            .collect();
        assert_eq!(back.len(), 1);
        assert_eq!((back[0].kind, back[0].setup), (Kind::Region, None));
        assert!(proposals
            .text()
            .contains("\n# Cut in no setup proposed here.\n"));
    }

    #[test]
    fn chamfers_and_rounded_edges_are_lines_and_no_surfaces() {
        let (model, proposals) = proposed("through_chamfer.faces.golden.json");
        let chamfers: Vec<&Edging> = proposals
            .edgings
            .iter()
            .filter(|e| matches!(e.what, Broken::Chamfer { .. }))
            .collect();
        assert!(!chamfers.is_empty());
        for edging in &chamfers {
            assert_eq!(model.face(&edging.face).unwrap().surface, Surface::Cone);
            assert_eq!(edging.between.len(), 2, "{edging}");
            let Broken::Chamfer { size, angle } = edging.what else {
                unreachable!()
            };
            assert!(size > 0.0 && angle > 0.0 && angle < 90.0, "{edging}");
            assert!(edging.to_string().contains(" degrees between "), "{edging}");
        }
        let text = proposals.text();
        assert!(text.contains("\n# Edges broken, which no surface here says:\n"));
        for edging in &proposals.edgings {
            assert!(text.contains(&format!("\n# {edging}\n")), "{edging}");
        }
        assert_eq!(
            Edging {
                face: "F9".to_string(),
                what: Broken::Chamfer {
                    size: 1.0,
                    angle: 45.0
                },
                between: vec!["`Flat1`".to_string(), "`Walls2`".to_string()],
                setup: Some(0),
            }
            .to_string(),
            "F9: a chamfer of 1 at 45 degrees between `Flat1` and `Walls2`"
        );
        let rounded = |inside| Edging {
            face: "F4".to_string(),
            what: Broken::Rounded {
                radius: 1.5,
                inside,
            },
            between: vec!["F2".to_string(), "`Floor1`".to_string()],
            setup: None,
        };
        assert_eq!(
            rounded(false).to_string(),
            "F4: an edge rounded by 1.5 between F2 and `Floor1`"
        );
        assert_eq!(
            rounded(true).to_string(),
            "F4: an inside corner rounded by 1.5 between F2 and `Floor1`"
        );
        // A model with rounded edges lists them, each a cylinder or a
        // torus.
        let (model, proposals) = proposed("block_level.faces.golden.json");
        let rounds: Vec<&Edging> = proposals
            .edgings
            .iter()
            .filter(|e| matches!(e.what, Broken::Rounded { .. }))
            .collect();
        assert!(rounds.len() >= 5, "{}", rounds.len());
        for edging in rounds {
            let surface = &model.face(&edging.face).unwrap().surface;
            assert!(
                matches!(surface, Surface::Cylinder | Surface::Torus),
                "{edging}"
            );
        }
    }

    #[test]
    fn walls_with_the_part_on_the_tools_side_are_listed_not_proposed() {
        // A post stands in this pocket, so inside its walls is not empty.
        let (_, proposals) = proposed("pocket_post.faces.golden.json");
        let taken: Vec<&Unsaid> = proposals
            .unsaid
            .iter()
            .filter(|u| matches!(u.why, Why::ToolSideTaken(_)))
            .collect();
        assert_eq!(taken.len(), 3);
        for unsaid in taken {
            let mut key = unsaid.faces.clone();
            key.sort();
            for p in &proposals.surfaces {
                let mut said = p.faces.clone();
                said.sort();
                assert_ne!(said, key, "{} is proposed", p.name);
            }
        }
        // The pocket is still said, by its floor less what stands on it.
        let floor = proposals
            .surfaces
            .iter()
            .find(|p| p.islands.len() == 2)
            .unwrap();
        assert_eq!(floor.kind, Kind::Region);
    }
}
