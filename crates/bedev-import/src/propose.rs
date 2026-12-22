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

use crate::blank::{Allowance, Bounds};
use crate::faces::{About, Curve, Edge, Leaning, Model, Round, Shape, Walls};
use crate::report::{Surface, Up};
use bedev_math::{snap, Portable, P3, V3};
use bedev_surface::{Break, ToolSide};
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

/// How much a loop written to a tenth of a micron may seem to turn where
/// an arc runs smoothly into the next side: the sine of the angle.
const SMOOTH: f64 = 1e-3;

/// How wide a leaning flat face may be and still be a chamfer, where no
/// walls state it, millimetres. A wider one is a slope.
const CHAMFER_MOST: f64 = 5.0;

/// How many words there are for a work offset, from `G54` to `G59`.
const OFFSETS: usize = 6;

/// How many decimals a length is written with: a tenth of a micron.
pub(crate) const DECIMALS: usize = 4;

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
    pub(crate) fn drawn(&self, p: P3) -> [f64; 2] {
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
    /// low end and looks the way the setup that cuts them does. `edge` is
    /// what the edge at their high end is broken to, and `foot` the radius
    /// of the round between them and the floor at their low end.
    Extrude {
        low: f64,
        high: f64,
        side: ToolSide,
        edge: Option<Break>,
        foot: Option<f64>,
    },
    /// A round hole that goes into the part against the frame's normal,
    /// from its mouth in the frame's plane: a curve, and where `walls`
    /// are known the surface they are. `depth` is how far its wall runs
    /// from the mouth. `through` is whether it comes out of the part
    /// again, and is `None` where the hole runs along none of the part's
    /// axes.
    Hole {
        dia: f64,
        depth: f64,
        through: Option<bool>,
        walls: Option<Drilled>,
    },
    /// Walls ruled between the loop in the frame, which is their low end,
    /// and the loop at their high end, with the tool on `side` of them.
    Ruled { side: ToolSide },
}

/// The high end of ruled walls, and what they are ruled between.
#[derive(Clone, Debug, PartialEq)]
pub struct RuledHigh {
    /// The frame of the high loop: the low loop's moved along its normal.
    pub frame: Frame,
    /// The high loop, each piece paired with the low loop's piece in the
    /// same place.
    pub outline: Outline,
    /// The ids of the flat faces whose loops the low loop and the high
    /// loop are.
    pub between: [String; 2],
    /// The farthest the model's faces lie from the walls.
    pub off: f64,
}

/// The walls of a hole: its circle carried from `low`, a height above
/// the mouth and so below nothing, up to the mouth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drilled {
    pub low: f64,
    /// The angle of the cone under a hole that does not go through, in
    /// degrees between its sides.
    pub point: Option<f64>,
    /// What the edge of the mouth of a hole that goes through is broken
    /// to. The mouth is then where the unbroken walls would end.
    pub edge: Option<Break>,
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
    /// The curves left out of a region, and out of the space inside walls
    /// with the tool inside them: what stands inside the loop.
    pub islands: Vec<Outline>,
    /// The loop that walls with the tool outside them stand in: the space
    /// they say is gone is between the two.
    pub within: Option<Outline>,
    /// Whether that loop is no face's own but is drawn past the blank:
    /// the walls stand beside other things on the part and in nothing,
    /// and the space outside all of them is gone however far it goes.
    pub within_past: bool,
    /// Whether a region's loop is the face's own carried out to the walls
    /// beyond its broken edges.
    pub beyond: bool,
    /// Whether a loop of a region is drawn out to walls that state the
    /// round between it and them.
    pub footed: bool,
    /// The ids of the faces a floor runs out through, where its loop, or
    /// that of the walls round it, is drawn past the blank.
    pub out: Vec<String>,
    /// Whether a region's loop is no face's own but is drawn past the
    /// blank: the whole model lies behind its plane, so all that stands
    /// over the plane is gone.
    pub past: bool,
    /// The ids of the faces walls' loop is closed along that are no walls
    /// of it.
    pub closed: Vec<String>,
    /// For walls that round the edges of a slope: the ids of the faces
    /// along which those edges run. Their loop is drawn in the planes of
    /// those faces and past the blank elsewhere.
    pub along: Vec<String>,
    /// Whether the part stands over both ends of walls, so that no tool
    /// that comes along them reaches them: a groove in the part's side.
    pub overhung: bool,
    /// For ruled walls: their high end.
    pub ruled: Option<RuledHigh>,
    pub kind: Kind,
    /// The ids of the model's faces it is: one for a region, or for one
    /// whose loop is drawn past the blank every face in its plane; the
    /// wall faces in the loop's order for walls; the faces of its wall for
    /// a hole.
    pub faces: Vec<String>,
    /// Which of the proposed setups it is cut in, from zero. `None` when
    /// no setup faces it.
    pub setup: Option<usize>,
}

impl Proposal {
    /// The name of the frame statement: for ruled walls the low loop's.
    pub fn frame_name(&self) -> String {
        match self.kind {
            Kind::Ruled { .. } => format!("{}LowFrame", self.name),
            _ => format!("{}Frame", self.name),
        }
    }

    /// The name of the curve statement that is the surface's loop, or the
    /// hole's circle: for ruled walls the low loop.
    pub fn loop_name(&self) -> String {
        match self.kind {
            Kind::Hole { .. } => self.name.clone(),
            Kind::Ruled { .. } => format!("{}Low", self.name),
            _ => format!("{}Loop", self.name),
        }
    }

    /// The name of the frame statement of ruled walls' high loop.
    pub fn high_frame_name(&self) -> String {
        format!("{}HighFrame", self.name)
    }

    /// The name of the curve statement of ruled walls' high loop.
    pub fn high_name(&self) -> String {
        format!("{}High", self.name)
    }

    /// The name of the curve statement of an island, counted from zero.
    pub fn island_name(&self, island: usize) -> String {
        format!("{}Island{}", self.name, island + 1)
    }

    /// The name of the curve statement of the loop walls stand in.
    pub fn within_name(&self) -> String {
        format!("{}Within", self.name)
    }

    /// The name of the surface statement of a hole's walls.
    pub fn walls_name(&self) -> String {
        format!("{}Walls", self.name)
    }
}

/// The direction of the part's frame that points along the machine's z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Raised {
    /// One of the part's axes.
    Axis(Up),
    /// A direction, of unit length, along none of them.
    Leaning(V3),
}

impl Raised {
    pub fn direction(self) -> V3 {
        match self {
            Raised::Axis(up) => up.direction(),
            Raised::Leaning(out) => out,
        }
    }
}

/// One way the part is held.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub name: String,
    /// What of the part is up.
    pub up: Raised,
    /// The work offset proposed for it.
    pub offset: String,
}

impl Held {
    /// The directions the part's x and z axes point along on the machine.
    /// With one of the part's axes up it is turned a quarter or a half
    /// turn, about the part's x where that does it and about its y where
    /// it does not. With a leaning direction up, what of the part's x is
    /// square to that direction points along the machine's x: a turn about
    /// the part's x or its y alone where one does it. `None` when the
    /// part's z is up, and it is not turned.
    pub fn turned(&self) -> Option<(V3, V3)> {
        let up = match self.up {
            Raised::Axis(up) => up,
            Raised::Leaning(out) => {
                // The part's directions that point along the machine's x
                // and y.
                let across = (V3::X - out * out.dot(V3::X)).unit()?;
                let beside = out.cross(across);
                return Some((
                    V3::new(across.x, beside.x, out.x),
                    V3::new(across.z, beside.z, out.z),
                ));
            }
        };
        let (x, z) = match up {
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

/// Why a face that breaks the edge at an end of proposed walls is no part
/// of what those walls say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Apart {
    /// The walls' edge is not broken alike all the way round.
    Uneven,
    /// The chamfer is not at 45 degrees.
    Angle,
    /// The walls have a corner that points away from the tool. A break in
    /// the text goes round it, and the model's does not.
    Corner,
    /// The break is at the walls' low end, as the setup that cuts them
    /// sees them.
    LowEnd,
    /// The walls are not said as far as the break, or are no higher than
    /// it.
    Short,
}

/// A face that breaks an edge between two others: a chamfer or a rounded
/// edge that no proposed walls say. It is written beside the surfaces as
/// a comment.
#[derive(Clone, Debug, PartialEq)]
pub struct Edging {
    /// The id of the face.
    pub face: String,
    pub what: Broken,
    /// For a break at an end of proposed walls: the walls' name, and why
    /// they do not say it.
    pub apart: Option<(String, Apart)>,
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
            [] => {}
            [one] => write!(f, " beside {one}")?,
            [first, rest @ ..] => write!(f, " between {first} and {}", rest.join(" and "))?,
        }
        match &self.apart {
            None => Ok(()),
            Some((walls, Apart::Uneven)) => write!(
                f,
                "; the edge of `{walls}` is not broken alike all the way round"
            ),
            Some((walls, Apart::Angle)) => write!(
                f,
                "; `{walls}` can state no chamfer but one at 45 degrees"
            ),
            Some((walls, Apart::Corner)) => write!(
                f,
                "; `{walls}` have a corner that points away from the tool, which a break they state would go round"
            ),
            Some((walls, Apart::LowEnd)) => write!(f, "; it is at the low end of `{walls}`"),
            Some((walls, Apart::Short)) => write!(f, "; `{walls}` are not said as far as it"),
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
    /// The faces are walls along one of the part's axes that go round no
    /// loop, and the part stands over both of their ends.
    Overhung,
    /// The faces are walls a proposed setup reaches that go round no
    /// loop.
    OpenWalls,
    /// The face is flat and nothing stands over it, and no proposed setup
    /// faces it or reaches it as a wall.
    NoSetup,
    /// The faces lean between two flat loops and are ruled walls only to
    /// within `by`, more than `within`: their edges are lines and arcs only
    /// that nearly when `drawn` is false, and when it is true the faces
    /// lie that far from the walls ruled between the loops.
    NotRuled { drawn: bool, by: f64, within: f64 },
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
            Why::Overhung => write!(
                f,
                "the part stands over both ends of these walls, which go round no loop"
            ),
            Why::OpenWalls => write!(f, "these walls go round no loop"),
            Why::NoSetup => write!(f, "no setup proposed here reaches it"),
            Why::NotRuled { drawn, by, within } => write!(
                f,
                "these faces lean between two flat loops, and {} only to within {}, more than {}",
                match drawn {
                    false => "their edges are lines and arcs",
                    true => "are walls ruled between them",
                },
                number(length(*by), DECIMALS),
                number(length(*within), DECIMALS)
            ),
        }
    }
}

/// Everything an imported model proposes for a project's text.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposals {
    /// The name of the STEP file.
    pub source: String,
    /// The blank proposed as the stock: the box that bounds the model,
    /// with the allowance past each side of it. Only its owner knows the
    /// true one.
    pub stock: Bounds,
    /// How far the stock stands past the box that bounds the model.
    pub allowance: Allowance,
    /// The ways the part is held: the first with the part's z up, then
    /// the others with one of its axes up, then those with a leaning
    /// direction up.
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

/// A length as it is written, or an angle in degrees: to four decimals,
/// which of a length is a tenth of a micron.
pub(crate) fn length(v: f64) -> f64 {
    let scale = 1e4;
    (snap(v) * scale).round() / scale + 0.0
}

/// A direction as it is written: each part to nine decimals.
fn direction(v: V3) -> V3 {
    V3::new(snap(v.x) + 0.0, snap(v.y) + 0.0, snap(v.z) + 0.0)
}

/// A number's text: no more decimals than it needs.
pub(crate) fn number(v: f64, decimals: usize) -> String {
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
pub(crate) fn axis_of(v: V3) -> Option<Up> {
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
    outline_of(frame, &shape.loops[of_loop])
}

/// A unit direction across a plane, or `None` for no direction.
fn unit2(v: [f64; 2]) -> Option<[f64; 2]> {
    let size = v[0].phypot(v[1]);
    (size > CORNER_EPS).then(|| [v[0] / size, v[1] / size])
}

/// The direction a loop runs in at one end of the side that leaves the
/// corner `from` for the point `to`: where it starts, or where it ends.
fn heading(from: &Corner, to: [f64; 2], at_start: bool) -> Option<[f64; 2]> {
    match from.bend {
        None => unit2([to[0] - from.at[0], to[1] - from.at[1]]),
        Some(bend) => {
            let at = if at_start { from.at } else { to };
            let [x, y] = unit2([at[0] - bend.centre[0], at[1] - bend.centre[1]])?;
            Some(if bend.ccw { [-y, x] } else { [y, -x] })
        }
    }
}

/// Whether a break at the high end of walls round an outline is in the
/// text what it is in a model: the outline has no corner that points away
/// from the tool. A break in the text goes round such a corner, and a
/// model's two breaks meet in a line there. `gone` are corners inside
/// walls where the model has nothing to break.
fn breaks_as_modelled(outline: &Outline, side: ToolSide, gone: &[[f64; 2]]) -> bool {
    let Outline::Loop(corners) = outline else {
        return true;
    };
    let n = corners.len();
    (0..n).all(|i| {
        let (before, here, after) = (
            &corners[(i + n - 1) % n],
            &corners[i],
            &corners[(i + 1) % n],
        );
        let near = |at: &[f64; 2]| (at[0] - here.at[0]).phypot(at[1] - here.at[1]) < OFF;
        if side == ToolSide::Inside && gone.iter().any(near) {
            return true;
        }
        let (Some(a), Some(b)) = (
            heading(before, here.at, false),
            heading(here, after.at, true),
        ) else {
            return false;
        };
        // The loop runs counter-clockwise, so it turns left at a corner
        // that points out of it.
        let turn = a[0] * b[1] - a[1] * b[0];
        match side {
            ToolSide::Outside => turn > -SMOOTH,
            ToolSide::Inside => turn < SMOOTH,
        }
    })
}

/// A loop's edges as the sides it is drawn with in a frame. `None` when
/// an edge of it is neither a line nor an arc of a circle.
fn sides_of(frame: &Frame, edges: &[Edge]) -> Option<Vec<Side>> {
    let mut sides = Vec::new();
    let n = edges.len();
    for (i, edge) in edges.iter().enumerate() {
        let start = edges[(i + n - 1) % n].to;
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
    Some(sides)
}

/// Twice the area sides enclose, from their corners and the middles of
/// their arcs: positive when they run counter-clockwise.
fn sides_area(sides: &[Side]) -> (f64, usize) {
    let mut round = Vec::new();
    for side in sides {
        round.push(side.from);
        if let Some((_, mid, _)) = side.arc {
            round.push(mid);
        }
    }
    (twice_area(&round), round.len())
}

/// Sides turned to run the other way round.
fn reversed(sides: &mut [Side]) {
    sides.reverse();
    for side in sides {
        std::mem::swap(&mut side.from, &mut side.to);
        if let Some((_, _, ccw)) = &mut side.arc {
            *ccw = !*ccw;
        }
    }
}

/// Sides as the corners of a loop as it is written.
fn corners_of(sides: &[Side]) -> Vec<Corner> {
    sides
        .iter()
        .map(|side| Corner {
            at: [length(side.from[0]), length(side.from[1])],
            bend: side.arc.map(|(centre, _, ccw)| Bend {
                centre: [length(centre[0]), length(centre[1])],
                ccw,
            }),
        })
        .collect()
}

/// The place of a loop's least corner, along `u` and then along `v`.
fn least_corner(corners: &[Corner]) -> usize {
    (0..corners.len())
        .min_by(|&a, &b| {
            let (a, b) = (corners[a].at, corners[b].at);
            a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
        })
        .unwrap_or(0)
}

/// The two loops of walls ruled between them, each given as its edges and
/// drawn in its own frame, the pieces of the one paired in order with the
/// other's. The low loop runs counter-clockwise seen along its frame's
/// normal from its least corner, along `u` and then along `v`; the high
/// loop runs the same way from the corner paired with that one. A corner
/// that turns nothing in both loops is a corner of neither. Also the
/// places of the edges in the order they are written, an edge whose
/// corner is gone after the one before it. `None` when an edge is neither
/// a line nor an arc, the two have not as many edges, or the low loop
/// encloses no area.
fn paired_outlines(
    (low_frame, low): (&Frame, &[Edge]),
    (high_frame, high): (&Frame, &[Edge]),
) -> Option<(Outline, Outline, Vec<usize>)> {
    let (mut a, mut b) = (sides_of(low_frame, low)?, sides_of(high_frame, high)?);
    if a.len() != b.len() || a.len() < 2 {
        return None;
    }
    let mut order: Vec<Vec<usize>> = (0..a.len()).map(|i| vec![i]).collect();
    let mut i = 0;
    while a.len() > 2 && i < a.len() {
        let next = (i + 1) % a.len();
        let straight = |s: &[Side]| {
            s[i].arc.is_none()
                && s[next].arc.is_none()
                && straight_on(s[i].from, s[i].to, s[next].to)
        };
        if straight(&a) && straight(&b) {
            a[i].to = a[next].to;
            b[i].to = b[next].to;
            let gone = order[next].clone();
            order[i].extend(gone);
            for list in [&mut a, &mut b] {
                list.remove(next);
            }
            order.remove(next);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    let (area, points) = sides_area(&a);
    if points < 3 || area.abs() < CORNER_EPS {
        return None;
    }
    if area < 0.0 {
        reversed(&mut a);
        reversed(&mut b);
        order.reverse();
        for each in &mut order {
            each.reverse();
        }
    }
    let (mut low, mut high) = (corners_of(&a), corners_of(&b));
    let least = least_corner(&low);
    low.rotate_left(least);
    high.rotate_left(least);
    order.rotate_left(least);
    Some((
        Outline::Loop(low),
        Outline::Loop(high),
        order.into_iter().flatten().collect(),
    ))
}

/// A loop given as its edges, drawn in a frame. `None` when an edge of it
/// is neither a line nor an arc of a circle, or it encloses no area.
fn outline_of(frame: &Frame, edges: &[Edge]) -> Option<Outline> {
    let mut sides = sides_of(frame, edges)?;
    // One edge that ends where it starts is a whole circle.
    if let [Side {
        to,
        arc: Some((centre, _, _)),
        ..
    }] = sides.as_slice()
    {
        let radius = (to[0] - centre[0]).phypot(to[1] - centre[1]);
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
    let (area, points) = sides_area(&sides);
    if points < 3 || area.abs() < CORNER_EPS {
        return None;
    }
    if area < 0.0 {
        reversed(&mut sides);
    }
    let mut corners = corners_of(&sides);
    // The loop begins at its least corner, along `u` and then along `v`.
    let least = least_corner(&corners);
    corners.rotate_left(least);
    Some(Outline::Loop(corners))
}

/// A loop of a flat face with the edges marked in `out` drawn past the
/// blank, and `more` beyond that: the loop's edges, and every corner of it
/// on what was added.
///
/// The whole model lies behind a plane through each marked edge, and so
/// does the face, so none of the model is over what is added. The sides
/// beside a run of marked edges go on as they ran, or square to the edge
/// where they run along it or are no straight line.
fn drawn_out(
    frame: &Frame,
    edges: &[Edge],
    out: &[bool],
    blank: &Bounds,
    more: f64,
) -> (Vec<Edge>, Vec<[f64; 2]>) {
    let n = edges.len();
    let Outline::Loop(past) = blank.passed(frame) else {
        return (edges.to_vec(), Vec::new());
    };
    let end = |i: usize| frame.drawn(edges[i % n].to);
    let start = |i: usize| end(i + n - 1);
    let round: Vec<[f64; 2]> = (0..n)
        .flat_map(|i| {
            let mid = edges[i].arc.map(|arc| frame.drawn(arc.mid));
            mid.into_iter().chain([end(i)])
        })
        .collect();
    let turn = twice_area(&round).signum();
    let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
    let less = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let on = |a: [f64; 2], d: [f64; 2], by: f64| [a[0] + d[0] * by, a[1] + d[1] * by];
    // A straight edge's direction, and for a marked one the way out of the
    // loop across it and how far that way it is drawn.
    let along = |i: usize| match edges[i % n].arc {
        Some(_) => None,
        None => unit2(less(end(i), start(i))),
    };
    let moved = |i: usize| -> Option<([f64; 2], f64)> {
        let run = along(i)?;
        let away = [run[1] * turn, -run[0] * turn];
        let far = past.iter().map(|c| dot(away, less(c.at, start(i))));
        Some((away, far.fold(0.0, f64::max) + more))
    };
    // Where one marked edge and the next meet once they are drawn out. Two
    // on one line have no corner between them.
    let corner = |i: usize| -> Option<[f64; 2]> {
        let ((a, far_a), (b, far_b)) = (moved(i)?, moved(i + 1)?);
        let across = a[0] * b[1] - a[1] * b[0];
        let by = [far_a * b[1] - far_b * a[1], far_b * a[0] - far_a * b[0]];
        (across.abs() > SMOOTH).then(|| on(end(i), by, 1.0 / across))
    };
    // How a side beside a marked edge, that runs to it along `run`, goes
    // on to where that edge is drawn.
    let goes_on = |run: Option<[f64; 2]>, (away, far): ([f64; 2], f64)| {
        let rises = run.map(|d| (d, dot(d, away))).filter(|&(_, r)| r > 0.1);
        let (d, rise) = rises.unwrap_or((away, 1.0));
        [d[0] * far / rise, d[1] * far / rise]
    };
    // The points added for a run of marked edges, from the first one's
    // start to the last one's end.
    let added = |first: usize, last: usize| -> Option<Vec<[f64; 2]>> {
        let (from, to) = (moved(first)?, moved(last)?);
        let (a, b) = (start(first), end(last));
        let back = along(last + 1).map(|d| [-d[0], -d[1]]);
        let (mut by_a, mut by_b) = (goes_on(along(first + n - 1), from), goes_on(back, to));
        // Two sides that would meet before they are past the blank go out
        // square to the edge instead.
        let between = less(on(b, by_b, 1.0), on(a, by_a, 1.0));
        if first == last && along(first).is_some_and(|run| dot(between, run) < OFF) {
            by_a = on([0.0; 2], from.0, from.1);
            by_b = by_a;
        }
        let mut points = vec![a, on(a, by_a, 1.0)];
        points.extend((first..last).filter_map(corner));
        points.extend([on(b, by_b, 1.0), b]);
        Some(points)
    };
    let lines = |points: &[[f64; 2]]| -> Vec<Edge> {
        let line = |&to: &[f64; 2]| Edge {
            curve: Curve::Line,
            to: frame.at(to),
            across: None,
            arc: None,
        };
        points.iter().map(line).collect()
    };
    // The loop from a marked edge with one that is not before it.
    let Some(first) = (0..n).find(|&i| out[i] && !out[(i + n - 1) % n]) else {
        if !out[0] {
            return (edges.to_vec(), Vec::new());
        }
        let corners: Vec<[f64; 2]> = (0..n).filter_map(corner).collect();
        return (lines(&corners), corners);
    };
    let (mut drawn, mut corners) = (Vec::new(), Vec::new());
    let mut i = first;
    while i < first + n {
        let mut last = i;
        while out[i % n] && out[(last + 1) % n] {
            last += 1;
        }
        match added(i, last).filter(|_| out[i % n]) {
            Some(points) => {
                drawn.extend(lines(&points[1..]));
                corners.extend(points);
            }
            None => drawn.extend((i..=last).map(|k| edges[k % n].clone())),
        }
        i = last + 1;
    }
    (drawn, corners)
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

    /// Whether a loop inside a flat face is left out of its region: the
    /// part stands on it, or over it.
    fn island(&self, face: usize, of_loop: usize) -> bool {
        let over = |flat: &crate::faces::Flat| flat.over.contains(&of_loop);
        self.stands_on(face, of_loop) || self.shape(face).flat.as_ref().is_some_and(over)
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
            if of_loop > 0 && !self.island(face, of_loop) {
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

    /// How wide a flat face that leans is: across it from the one to the
    /// other of two faces it lies between as a chamfer does, and failing
    /// that between the two points of its boundary farthest apart.
    fn lean_width(&self, face: usize) -> f64 {
        if let Some((_, _, apart, _)) = self.chamfer_plane(face) {
            return apart;
        }
        let points: Vec<P3> = self.points(face).collect();
        points
            .iter()
            .flat_map(|&a| points.iter().map(move |&b| (b - a).length()))
            .fold(0.0, f64::max)
    }

    /// The slopes, in the order of their faces: each plane the whole model
    /// lies behind that has leaning faces in it which pass `unsaid`, one
    /// of them at least too wide for a chamfer.
    fn slopes(&self, unsaid: impl Fn(usize) -> bool) -> Vec<Slope> {
        let mut slopes: Vec<Slope> = Vec::new();
        for face in (0..self.model.faces.len()).filter(|&face| unsaid(face)) {
            let shape = self.shape(face);
            let Some(flat) = shape.flat.as_ref().filter(|flat| flat.outermost) else {
                continue;
            };
            // Two faces the whole model lies behind that look the same way
            // are in one plane.
            let same = slopes
                .iter_mut()
                .find(|slope| (slope.normal - flat.normal).length() < SQUARE);
            match same {
                Some(slope) => slope.faces.push(face),
                None => slopes.push(Slope {
                    on: shape.loops[0][0].to,
                    normal: flat.normal,
                    faces: vec![face],
                }),
            }
        }
        slopes.retain(|slope| {
            let wide = |&face: &usize| self.lean_width(face) > CHAMFER_MOST + OFF;
            slope.faces.iter().any(wide)
        });
        slopes
    }
}

/// A plane that leans along none of the part's axes with the whole model
/// behind it, and the faces of the model in it that nothing else says.
struct Slope {
    on: P3,
    normal: V3,
    faces: Vec<usize>,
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
/// - A flat face that leans along none of the axes, with the whole model
///   behind its plane, that no walls cut in a setup state and that is too
///   wide for a chamfer, is a slope: a region whose loop is drawn past the
///   blank, in a setup that faces it. Those setups come after the others.
/// - A flat face that a setup faces, with nothing of the part over it, is
///   a region. Each loop inside it that the part stands on is an island.
/// - The walls a loop makes are an extrude over as much of their height
///   as has none of the part on the tool's side, when a setup looks along
///   them from their open end. One set of wall faces is proposed once.
///   Walls the part stands over at both ends are proposed as well, after
///   the others, so that the finished part is without what they bound.
/// - Walls that lean between a loop of one flat face and a loop of another
///   in a parallel plane are ruled between the two, in no setup, when the
///   sidecar finds them so to within its tolerance and nothing of the part
///   on the tool's side of them. Ones it finds farther off are listed.
/// - A round hole is a circle at its mouth.
/// - A chamfer or a rounded edge is listed and no surface.
/// - Names are `Floor`, `Flat`, `Slope`, `Walls` and `Hole` with a number,
///   each counted from one in the order they are written. A floor is a
///   region with the part rising from an edge of its loop.
///
/// The blank is the box that bounds the model. `propose_from` takes a
/// larger one.
pub fn propose(model: &Model) -> Proposals {
    propose_from(model, &Allowance::default())
}

/// What `propose` gives, for a blank that stands past the box that bounds
/// the model.
///
/// Each side the blank stands past is one more region, `Outer` with a
/// number. Its loop is drawn past the blank, and as the whole model lies
/// behind its plane it takes none of it. The faces that lie in that side
/// are then no regions of their own. It is cut in the setup that faces it.
/// No setup is proposed for it alone: where none faces it, it is in none,
/// and the finished part is without what stands past it all the same.
pub fn propose_from(model: &Model, allowance: &Allowance) -> Proposals {
    let bounds = Bounds {
        min: model.min,
        max: model.max,
    };
    let blank = bounds.with(allowance);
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
    // Walls that rise from rounds are said from a floor that is a region
    // and that a tool which comes down on it sees all of them from. The
    // rounds of a face are said together or not at all: the face is drawn
    // out to the walls that state them.
    let footed: BTreeSet<usize> = rings
        .iter()
        .filter(|ring| ring.walls.foot.is_some())
        .map(|ring| ring.base)
        .filter(|&base| {
            r.no_region(base).is_none()
                && match r.facing(base) {
                    Some(up) => rings
                        .iter()
                        .filter(|ring| ring.base == base && ring.walls.foot.is_some())
                        .all(|ring| ring.members.iter().all(|&face| r.open(face, up))),
                    None => r.chamfer_plane(base).is_none(),
                }
        })
        .collect();
    rings.retain(|ring| ring.walls.foot.is_none() || footed.contains(&ring.base));
    // The walls that rise from rounds on a loop of a face.
    let foot_walls = |face: usize, of_loop: usize| -> Option<&Walls> {
        model.faces[face]
            .flat
            .iter()
            .filter(|_| footed.contains(&face))
            .flat_map(|flat| &flat.walls)
            .find(|walls| walls.of_loop == of_loop && walls.foot.is_some())
    };
    // A loop of walls that rise from rounds, or the one they stand in, with
    // the edges a face runs out through drawn past the blank, and the
    // corners that adds. It goes farther than the largest of the face's
    // rounds, so that none of them along those edges stands in the blank.
    let run_out = |frame: &Frame, face: usize, edges: &[Edge]| {
        let out: Vec<bool> = edges.iter().map(|edge| edge.across.is_some()).collect();
        let most = model.faces[face]
            .flat
            .iter()
            .flat_map(|flat| &flat.walls)
            .filter_map(|walls| walls.foot.as_ref())
            .map(|foot| foot.radius)
            .fold(0.0, f64::max);
        drawn_out(frame, edges, &out, &blank, most)
    };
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
    // The faces that break the edge at an end of proposed walls that the
    // walls do not state: the face, the face the walls were found from,
    // and why.
    let mut kept_apart: Vec<(usize, usize, Apart)> = Vec::new();
    let mut done = vec![false; count];

    // Regions: the flat faces a setup faces, and the ones that lean and
    // are no chamfer.
    let region = |face: usize, setup: Option<usize>| -> Result<Draft, Unsaid> {
        let shape = r.shape(face);
        let drawn = shape.flat.as_ref().and_then(|flat| {
            let frame = frame_through(shape.loops[0][0].to, flat.normal, 0.0)?;
            let drawn = |of_loop: usize| match foot_walls(face, of_loop) {
                Some(Walls {
                    trace: Some(edges), ..
                }) => outline_of(&frame, &run_out(&frame, face, edges).0),
                _ => outline_in(&frame, shape, of_loop),
            };
            let outline = match &flat.beyond {
                Some(edges) => outline_of(&frame, edges)?,
                None => drawn(0)?,
            };
            let islands: Option<Vec<Outline>> = (1..shape.loops.len())
                .filter(|&of_loop| r.island(face, of_loop))
                .map(drawn)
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
                within: None,
                within_past: false,
                beyond: shape
                    .flat
                    .as_ref()
                    .is_some_and(|flat| flat.beyond.is_some()),
                footed: footed.contains(&face),
                out: foot_walls(face, 0).map_or(Vec::new(), |walls| walls.closed.clone()),
                past: false,
                closed: Vec::new(),
                along: Vec::new(),
                overhung: false,
                ruled: None,
                kind: Kind::Region,
                faces: vec![shape.id.clone()],
                setup,
            },
        })
    };
    // Walls that lean between two flat loops, each set once: ruled from
    // the loop of the face they rise from along the part's z, or failing
    // that its y or its x, to the other face's loop. They are cut in no
    // setup proposed here. Where the part stands on the tool's side of
    // them they are not said, and their faces are read as they would be
    // without them.
    let rising = |base: usize, leaning: &Leaning| -> V3 {
        let normal = r
            .shape(base)
            .flat
            .as_ref()
            .map_or(V3::Z, |flat| flat.normal);
        normal * leaning.height.signum()
    };
    let upward = |d: V3| {
        [d.z, d.y, d.x]
            .into_iter()
            .find(|part| part.abs() > SQUARE)
            .is_some_and(|part| part > 0.0)
    };
    let mut leaning_sets: BTreeMap<Vec<usize>, (usize, &Leaning)> = BTreeMap::new();
    for (base, shape) in model.faces.iter().enumerate() {
        for leaning in shape.flat.iter().flat_map(|flat| &flat.ruled) {
            let mut key: Vec<usize> = leaning.faces.iter().map(|id| r.index(id)).collect();
            key.sort_unstable();
            let up = upward(rising(base, leaning));
            let held = leaning_sets.get(&key).copied();
            if held.is_none_or(|(other, theirs)| up && !upward(rising(other, theirs))) {
                leaning_sets.insert(key, (base, leaning));
            }
        }
    }
    let mut ruled_faces: BTreeSet<usize> = BTreeSet::new();
    for (members, (base, leaning)) in leaning_sets {
        if members.iter().any(|&face| done[face]) {
            continue;
        }
        let refused = |why| Unsaid {
            faces: leaning.faces.clone(),
            why,
        };
        let why = match &leaning.drawn {
            None => Some(Why::NotRuled {
                drawn: false,
                by: leaning.fit,
                within: leaning.tolerance,
            }),
            Some(drawn) if drawn.off > leaning.tolerance => Some(Why::NotRuled {
                drawn: true,
                by: drawn.off,
                within: leaning.tolerance,
            }),
            Some(_) => None,
        };
        let Some(drawn) = leaning.drawn.as_ref().filter(|_| why.is_none()) else {
            for &face in &members {
                done[face] = true;
            }
            unsaid.extend(why.map(refused));
            continue;
        };
        if drawn.clear != Some(true) {
            continue;
        }
        for &face in &members {
            done[face] = true;
        }
        let up = rising(base, leaning);
        let frames = (
            frame_through(drawn.trace[0].to, up, 0.0),
            frame_through(drawn.far[0].to, up, 0.0),
        );
        let paired = match frames {
            (Some(low), Some(high)) => {
                paired_outlines((&low, &drawn.trace), (&high, &drawn.far)).map(|p| (low, high, p))
            }
            _ => None,
        };
        let Some((low_frame, high_frame, (low, high, order))) = paired else {
            unsaid.push(refused(Why::NoArea));
            continue;
        };
        ruled_faces.extend(&members);
        let faces = order
            .iter()
            .filter_map(|&at| drawn.trace[at].across.clone())
            .collect();
        drafts.push(Draft {
            anchor: base,
            word: "Walls",
            proposal: Proposal {
                name: String::new(),
                frame: low_frame,
                outline: low,
                islands: Vec::new(),
                within: None,
                within_past: false,
                beyond: false,
                footed: false,
                out: Vec::new(),
                past: false,
                closed: Vec::new(),
                along: Vec::new(),
                overhung: false,
                ruled: Some(RuledHigh {
                    frame: high_frame,
                    outline: high,
                    between: [r.id(base), leaning.to.clone()],
                    off: drawn.off,
                }),
                kind: Kind::Ruled { side: leaning.side },
                faces,
                setup: None,
            },
        });
    }

    let regions: Vec<usize> = (0..count)
        .filter(|&face| region_ok[face] && !done[face])
        .collect();
    for face in regions {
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
    // First the walls a setup sees from an end, and then the ones the part
    // stands over at both, where nothing said before holds all of them: a
    // pocket lying on its side is walls too, seen from one of its own.
    let both = [false, true];
    for (under, found) in both
        .iter()
        .flat_map(|&under| sets.values().map(move |found| (under, found)))
    {
        // For each face that makes them, the setups that look along them,
        // towards the face or away from it: `None` for a face that leans.
        let mut looked: Vec<(&Ring, Option<usize>)> = Vec::new();
        for ring in found {
            match r.facing(ring.base) {
                Some(up) => {
                    // Walls that rise from rounds are cut from above them.
                    let below = ring.walls.foot.is_none().then_some(up.opposite());
                    let setups = [Some(up), below].into_iter().flatten().filter_map(setup_of);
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
        // Walls with the part over both of their ends are seen from
        // neither, and what they bound is gone from the finished part all
        // the same.
        let overhung = !looked.iter().any(sees) && {
            let (ring, _) = looked[0];
            let axis = r.facing(ring.base).map(Up::axis);
            axis.is_some_and(|axis| ring.members.iter().all(|&face| r.shut(face, axis)))
        };
        if overhung != under || (under && found[0].members.iter().all(|&face| done[face])) {
            continue;
        }
        let Some(&(ring, setup)) =
            looked
                .iter()
                .filter(|at| overhung || sees(at))
                .min_by_key(|(ring, setup)| {
                    // Of the faces that make them, the one they rise from
                    // in a round, then the one that knows how their edge is
                    // broken, and then the one they rise from.
                    let descends = ring.walls.height < 0.0;
                    (
                        ring.walls.foot.is_none(),
                        setup.unwrap_or(usize::MAX),
                        ring.walls.trace.is_none(),
                        descends,
                        ring.base,
                    )
                })
        else {
            // Walls a setup reaches from the side are left to what
            // follows.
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
        let shape = r.shape(ring.base);
        let Some(flat) = &shape.flat else { continue };
        // Along the face's normal the walls run from `foot` to `head`. The
        // frame looks the way the setup does, from the walls' low end as
        // the setup sees them.
        let (foot, head) = (walls.height.min(0.0), walls.height.max(0.0));
        let away = setup.is_some_and(|setup| held[setup].direction().dot(flat.normal) < 0.0);
        let (out, lift) = if away {
            (-flat.normal, -head)
        } else {
            (flat.normal, foot)
        };
        // A stretch of the walls between two heights along the face's
        // normal, as heights above the frame's plane.
        let above = |(from, to): (f64, f64)| {
            if away {
                (length(head - to), length(head - from))
            } else {
                (length(from - foot), length(to - foot))
            }
        };
        let own = match &walls.trace {
            Some(edges) => edges.as_slice(),
            None => shape.loops[walls.of_loop].as_slice(),
        };
        let (less_loops, stood_in) = (walls.less.as_slice(), walls.within.as_ref());
        let round = walls.foot.as_ref();
        let drawn = frame_through(shape.loops[0][0].to, out, lift).and_then(|frame| {
            let run_out = |edges: &[Edge]| match round {
                Some(_) => run_out(&frame, ring.base, edges),
                None => (edges.to_vec(), Vec::new()),
            };
            let (own, added) = run_out(own);
            let outline = outline_of(&frame, &own)?;
            let less: Option<Vec<Outline>> = less_loops
                .iter()
                .map(|edges| outline_of(&frame, edges))
                .collect();
            let within = match stood_in {
                Some(within) => Some(outline_of(&frame, &run_out(&within.edges).0)?),
                None => None,
            };
            Some((frame, outline, less?, within, added))
        });
        let Some((frame, outline, less, mut within, added)) = drawn else {
            unsaid.push(refused(Why::NoArea));
            continue;
        };
        // Walls with the tool outside them that stand in no loop, with
        // others beside them and nothing else outside them all, stand in a
        // loop drawn past the blank: what is beyond it is no blank.
        let past_within =
            walls.side == ToolSide::Outside && !walls.clear && !less.is_empty() && within.is_none();
        if past_within {
            within = Some(blank.passed_wide(&frame));
        }
        // The stretches of the walls that can be said, each with whether
        // it is said of the space between the walls and the loop they
        // stand in. The part stands on the tool's side of the rest.
        // What stands inside walls with the tool inside them is left out of
        // all of their height. What else stands in the loop walls with the
        // tool outside them stand in is left out where they stand in it.
        let whole = (foot, head);
        let mut stretches: Vec<((f64, f64), bool)> = Vec::new();
        let inside = walls.side == ToolSide::Inside;
        if walls.clear || (inside && !less.is_empty()) {
            stretches.push((whole, false));
        } else if past_within {
            stretches.push((whole, true));
        } else {
            let free = walls.clear_above.filter(|&free| free < head - OFF);
            if let Some(free) = free {
                stretches.push(((free, head), false));
            }
            if let Some(stood) = stood_in {
                let top = free.map_or(stood.high, |free| free.min(stood.high));
                if top > foot + OFF {
                    stretches.push(((foot, top), true));
                }
            }
            let all = stretches
                .iter()
                .any(|&((_, to), stood)| stood && to > free.unwrap_or(head) - OFF);
            match stretches.first() {
                None => {
                    unsaid.push(refused(Why::ToolSideTaken(walls.side)));
                    continue;
                }
                Some(&(stretch, _)) if !all => {
                    let (low, high) = above(stretch);
                    unsaid.push(refused(Why::ToolSideTakenPartly {
                        side: walls.side,
                        low,
                        high,
                    }));
                }
                Some(_) => {}
            }
        }
        // The break at the walls' high end is theirs to state when it is
        // one break all the way round, at the end the frame's normal
        // points to, on walls that are said as far as it and are no
        // lower than it, round a loop with no corner a break in the text
        // would go round.
        let reaches = |&((from, to), _): &((f64, f64), bool)| {
            to > head - OFF && walls.broken.is_some_and(|b| b.size() < to - from + OFF)
        };
        let gone: Vec<[f64; 2]> = walls
            .nothing_along
            .iter()
            .flat_map(|&at| [own[(at + own.len() - 1) % own.len()].to, own[at].to])
            .map(|p| frame.drawn(p))
            .chain(added)
            .collect();
        let apart = if walls.breaks.is_empty() {
            None
        } else if away {
            Some(Apart::LowEnd)
        } else if walls
            .breaks
            .iter()
            .any(|b| !b.round && (b.down - b.across).abs() > OFF)
        {
            Some(Apart::Angle)
        } else if walls.broken.is_none() {
            Some(Apart::Uneven)
        } else if !breaks_as_modelled(&outline, walls.side, &gone) {
            Some(Apart::Corner)
        } else if !stretches.iter().any(reaches) {
            Some(Apart::Short)
        } else {
            None
        };
        let stated = walls.broken.filter(|_| apart.is_none());
        let breaks: Vec<usize> = walls.breaks.iter().map(|b| r.index(&b.face)).collect();
        match apart {
            Some(why) => kept_apart.extend(breaks.iter().map(|&face| (face, ring.base, why))),
            None => {
                for &face in &breaks {
                    done[face] = true;
                }
            }
        }
        for stretch in &stretches {
            let &(span, stood) = stretch;
            let (low, high) = above(span);
            let edge = stated.filter(|_| reaches(stretch));
            let mut faces = walls.faces.clone();
            if edge.is_some() {
                faces.extend(walls.breaks.iter().map(|b| b.face.clone()));
            }
            let round = round.filter(|_| span.0 < foot + OFF);
            for id in round.iter().flat_map(|round| &round.faces) {
                done[r.index(id)] = true;
                faces.push(id.clone());
            }
            let closed = walls.closed.clone();
            let (closed, run_out) = match round {
                Some(_) => (Vec::new(), closed),
                None => (closed, Vec::new()),
            };
            drafts.push(Draft {
                anchor: ring.base,
                word: "Walls",
                proposal: Proposal {
                    name: String::new(),
                    frame,
                    outline: outline.clone(),
                    islands: if inside || stood {
                        less.clone()
                    } else {
                        Vec::new()
                    },
                    within: within.clone().filter(|_| stood),
                    within_past: past_within && stood,
                    beyond: false,
                    footed: false,
                    out: run_out,
                    past: false,
                    closed,
                    along: Vec::new(),
                    overhung,
                    ruled: None,
                    kind: Kind::Extrude {
                        low,
                        high,
                        side: walls.side,
                        edge,
                        foot: round.map(|round| length(round.radius)),
                    },
                    faces,
                    setup,
                },
            });
        }
    }

    // A face that leans is a region in no setup only while no walls cut
    // in a setup say it.
    let walled: BTreeSet<String> = drafts
        .iter()
        .filter(|draft| matches!(draft.proposal.kind, Kind::Extrude { .. }))
        .filter(|draft| draft.proposal.setup.is_some())
        .flat_map(|draft| draft.proposal.faces.iter().cloned())
        .collect();
    drafts.retain(|draft| {
        let p = &draft.proposal;
        let leaning = p.kind == Kind::Region && p.setup.is_none() && !p.past;
        !leaning || !p.faces.iter().all(|id| walled.contains(id))
    });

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
        let through = axis_of(round.along).map(|_| ends.len() == 2);
        // The edge of the mouth of a hole that goes through may be
        // broken: its wall is then the wall beyond the break of a loop of
        // the face the mouth is in, and the mouth is in that face's plane.
        let broken = model.faces.iter().find_map(|shape| {
            let flat = shape.flat.as_ref()?;
            let faces_out = flat.normal.dot(out) > 1.0 - SQUARE && through == Some(true);
            flat.walls.iter().filter(|_| faces_out).find_map(|walls| {
                let edge = walls.broken?;
                let [id] = walls.faces.as_slice() else {
                    return None;
                };
                let lift = out.dot(shape.loops[0][0].to - on_axis);
                let at_mouth = walls.trace.is_some()
                    && hole.contains(&r.index(id))
                    && (lift - edge.size()).abs() < OFF;
                at_mouth.then_some((edge, walls))
            })
        });
        let over_mouth = broken.map_or(0.0, |(edge, _)| edge.size());
        let on_axis = on_axis + out * over_mouth;
        let Some(frame) = frame_through(on_axis, out, 0.0) else {
            continue;
        };
        let centre = frame.drawn(on_axis);
        // The cone a drill's point leaves under a hole that does not go
        // through: a cone on the hole's axis with the part outside it,
        // that meets the hole's wall and nothing else.
        let point = hole.iter().find_map(|&face| {
            r.across(face, |_, edge| edge.curve == Curve::Circle)
                .into_iter()
                .find_map(|other| {
                    let cone = r.shape(other).round.as_ref()?;
                    let About::Cone { half_angle } = cone.about else {
                        return None;
                    };
                    let on_axis = cone.along.cross(round.along).length() < SQUARE
                        && (cone.at - round.at).length() < OFF;
                    let alone = r.across(other, |_, _| true) == [face];
                    (!cone.convex && on_axis && alone && !done[other])
                        .then_some((other, length(2.0 * half_angle)))
                })
        });
        // Its walls are said when all that is inside them is known to be
        // gone: it goes through, or it ends in a drill's point.
        let depth = length(top - bottom + over_mouth);
        let walls = match (through, point) {
            (Some(true), _) => Some(Drilled {
                low: -depth,
                point: None,
                edge: broken.map(|(edge, _)| edge),
            }),
            (Some(false), Some((_, angle))) => Some(Drilled {
                low: -depth,
                point: Some(angle),
                edge: None,
            }),
            _ => None,
        };
        let mut faces = r.ids(hole);
        if let (Some(Drilled { point: Some(_), .. }), Some((cone, _))) = (walls, point) {
            done[cone] = true;
            faces.push(r.id(cone));
        }
        for breaking in broken.iter().flat_map(|(_, walls)| &walls.breaks) {
            done[r.index(&breaking.face)] = true;
            faces.push(breaking.face.clone());
        }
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
                within: None,
                within_past: false,
                beyond: false,
                footed: false,
                out: Vec::new(),
                past: false,
                closed: Vec::new(),
                along: Vec::new(),
                overhung: false,
                ruled: None,
                kind: Kind::Hole {
                    dia: length(2.0 * radius),
                    depth,
                    through,
                    walls,
                },
                faces,
                setup: from.and_then(setup_of),
            },
        });
    }

    // A region that all of the blank on the outer side of a plane stands
    // over, for a plane the whole model lies behind.
    let past = |word, on: P3, out: V3, faces: &[usize], setup| -> Option<Draft> {
        let frame = frame_through(on, out, 0.0)?;
        Some(Draft {
            anchor: faces.first().copied().unwrap_or(0),
            word,
            proposal: Proposal {
                name: String::new(),
                frame,
                outline: blank.passed(&frame),
                islands: Vec::new(),
                within: None,
                within_past: false,
                beyond: false,
                footed: false,
                out: Vec::new(),
                past: true,
                closed: Vec::new(),
                along: Vec::new(),
                overhung: false,
                ruled: None,
                kind: Kind::Region,
                faces: r.ids(faces),
                setup,
            },
        })
    };
    // The faces such a region says.
    let mut passed: BTreeSet<usize> = BTreeSet::new();

    // Slopes, each in a setup of its own after the ones held along an
    // axis.
    let stated: BTreeSet<usize> = drafts
        .iter()
        .filter(|draft| matches!(draft.proposal.kind, Kind::Extrude { .. }))
        .filter(|draft| draft.proposal.setup.is_some())
        .flat_map(|draft| draft.proposal.faces.iter().map(|id| r.index(id)))
        .collect();
    let slopes = r.slopes(|face| !stated.contains(&face) && !ruled_faces.contains(&face));
    for (i, slope) in slopes.iter().enumerate() {
        let setup = Some(held.len() + i);
        for &face in &slope.faces {
            done[face] = true;
            passed.insert(face);
        }
        drafts.extend(past("Slope", slope.on, slope.normal, &slope.faces, setup));
    }
    // The edges of a slope rounded where it meets faces square to it whose
    // planes the whole part lies behind. They are walls in the slope's
    // setup, as high as the round and with the slope's plane at their high
    // end, that state it. Their loop is drawn in the planes of those faces
    // and past the blank everywhere else, so all that is on the tool's side
    // of them is outside the part or the blank, and the round they state
    // runs the whole length of each edge: the sidecar says the corner
    // there holds none of the part beyond the model's own round.
    for (i, slope) in slopes.iter().enumerate() {
        let setup = Some(held.len() + i);
        // Each round, the face it meets the slope along, and its radius.
        let mut rounds: Vec<(usize, usize, f64)> = Vec::new();
        for face in (0..count).filter(|&face| !done[face]) {
            let Some((round, radius)) = r.cylinder(face) else {
                continue;
            };
            if !round.runs_out {
                continue;
            }
            let beside = r.across(face, |from, edge| {
                edge.curve == Curve::Line
                    && (edge.to - from)
                        .unit()
                        .is_some_and(|d| d.cross(round.along).length() < SQUARE)
            });
            let side = match beside[..] {
                [a, b] if slope.faces.contains(&a) && !slope.faces.contains(&b) => b,
                [a, b] if slope.faces.contains(&b) && !slope.faces.contains(&a) => a,
                _ => continue,
            };
            let square = r.shape(side).flat.as_ref().is_some_and(|flat| {
                flat.normal.dot(slope.normal).abs() < SQUARE
                    && flat.normal.dot(round.along).abs() < SQUARE
            });
            if square {
                rounds.push((face, side, length(radius)));
            }
        }
        let mut radii: Vec<f64> = Vec::new();
        for &(_, _, radius) in &rounds {
            if !radii.contains(&radius) {
                radii.push(radius);
            }
        }
        for radius in radii {
            let Some(frame) = frame_through(slope.on, slope.normal, -radius) else {
                continue;
            };
            let Outline::Loop(passed) = blank.passed(&frame) else {
                continue;
            };
            // Past the blank by the round's radius more, so that the round
            // along the loop's other sides stands outside the blank too.
            let mut low = passed[0].at.map(|at| length(at - radius));
            let mut high = passed[2].at.map(|at| length(at + radius));
            let mut faces: Vec<usize> = Vec::new();
            let mut along: Vec<usize> = Vec::new();
            for &(face, side, _) in rounds.iter().filter(|round| round.2 == radius) {
                let Some(flat) = &r.shape(side).flat else {
                    continue;
                };
                let axes = [frame.u, frame.v()];
                let Some(k) = (0..2).find(|&k| flat.normal.dot(axes[k]).abs() > 1.0 - SQUARE)
                else {
                    continue;
                };
                let at = length(frame.drawn(r.shape(side).loops[0][0].to)[k]);
                if flat.normal.dot(axes[k]) > 0.0 {
                    high[k] = at;
                } else {
                    low[k] = at;
                }
                faces.push(face);
                if !along.contains(&side) {
                    along.push(side);
                }
            }
            if faces.is_empty() {
                continue;
            }
            for &face in &faces {
                done[face] = true;
            }
            let corner = |u: f64, v: f64| Corner {
                at: [u, v],
                bend: None,
            };
            drafts.push(Draft {
                anchor: slope.faces[0],
                word: "Walls",
                proposal: Proposal {
                    name: String::new(),
                    frame,
                    outline: Outline::Loop(vec![
                        corner(low[0], low[1]),
                        corner(high[0], low[1]),
                        corner(high[0], high[1]),
                        corner(low[0], high[1]),
                    ]),
                    islands: Vec::new(),
                    within: None,
                    within_past: false,
                    beyond: false,
                    footed: false,
                    out: Vec::new(),
                    past: false,
                    closed: Vec::new(),
                    along: r.ids(&along),
                    overhung: false,
                    ruled: None,
                    kind: Kind::Extrude {
                        low: 0.0,
                        high: radius,
                        side: ToolSide::Outside,
                        edge: Some(Break::Round(radius)),
                        foot: None,
                    },
                    faces: r.ids(&faces),
                    setup,
                },
            });
        }
    }
    // A floor that runs out through a slope: no more of the part stands
    // beyond the edge there, and the blank that does is for the slope's own
    // setup to cut.
    for draft in drafts.iter_mut().filter(|draft| draft.word == "Floor") {
        let p = &mut draft.proposal;
        let edges = &r.shape(draft.anchor).loops[0];
        let slope_at = |edge: &Edge| {
            let face = r.index(edge.across.as_ref()?);
            let faces_out = |slope: &&Slope| {
                slope.faces.contains(&face) && slope.normal.dot(p.frame.normal) > -SQUARE
            };
            let straight = edge.curve == Curve::Line;
            straight.then(|| slopes.iter().find(faces_out))??;
            edge.across.clone()
        };
        let through: Vec<Option<String>> = edges.iter().map(slope_at).collect();
        if p.beyond || !p.out.is_empty() || through.iter().all(Option::is_none) {
            continue;
        }
        let out: Vec<bool> = through.iter().map(Option::is_some).collect();
        let (edges, _) = drawn_out(&p.frame, edges, &out, &blank, 0.0);
        if let Some(outline) = outline_of(&p.frame, &edges) {
            p.outline = outline;
            p.out = through.into_iter().flatten().collect();
            p.out.dedup();
        }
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

    // The sides of the model's box that the blank stands past.
    for (side, _) in allowance.sides() {
        let faces: Vec<usize> = (0..count)
            .filter(|&face| on_box[face] && r.facing(face) == Some(side))
            .collect();
        passed.extend(&faces);
        let on = match faces.first() {
            Some(&face) => r.shape(face).loops[0][0].to,
            None if side.positive() => bounds.max,
            None => bounds.min,
        };
        drafts.extend(past("Outer", on, side.direction(), &faces, setup_of(side)));
    }
    // A face such a region says is no region of its own and is not unsaid.
    drafts.retain(|draft| {
        let own = draft.proposal.kind == Kind::Region && !draft.proposal.past;
        !(own && passed.contains(&draft.anchor))
    });
    unsaid.retain_mut(|unsaid| {
        let said = |id: &String| passed.contains(&r.index(id));
        if unsaid.faces.iter().all(said) {
            return matches!(unsaid.why, Why::ToolSideTakenPartly { .. });
        }
        if matches!(unsaid.why, Why::OpenWalls | Why::Overhung) {
            unsaid.faces.retain(|id| !said(id));
        }
        true
    });
    // What else looks the way a slope does and lies open from over it is
    // cut in the slope's setup: a region, and walls that end at the slope.
    for draft in &mut drafts {
        let p = &mut draft.proposal;
        let ends = match p.kind {
            Kind::Region => None,
            Kind::Extrude { high, .. } => Some(high),
            Kind::Hole { .. } | Kind::Ruled { .. } => continue,
        };
        if p.setup.is_some() {
            continue;
        }
        p.setup = slopes
            .iter()
            .position(|slope| {
                let under = slope.normal.dot(slope.on - p.frame.origin);
                (slope.normal - p.frame.normal).length() < SQUARE
                    && ends.is_none_or(|high| (under - high).abs() < OFF)
            })
            .map(|i| held.len() + i);
    }

    // Setup by setup, the sides the blank stands past, the surfaces in the
    // order of their faces and then the holes; and each kind of name counted in that order.
    drafts.sort_by_key(|draft| {
        (
            draft.proposal.setup.unwrap_or(usize::MAX),
            draft.word != "Outer",
            draft.word == "Hole",
            draft.anchor,
            draft.word == "Walls",
            draft.proposal.within.is_some(),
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
                matches!(p.kind, Kind::Extrude { .. } | Kind::Ruled { .. }) == walls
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
        .map(|(face, what, beside)| {
            // The walls it breaks the edge of go by the name of the first
            // of them that was proposed from the face they were found
            // from.
            let apart = kept_apart
                .iter()
                .find(|(broken, _, _)| *broken == face)
                .and_then(|&(_, base, why)| {
                    let walls = rings.iter().find(|ring| {
                        ring.base == base
                            && ring.walls.breaks.iter().any(|b| r.index(&b.face) == face)
                    })?;
                    let said = surfaces.iter().find(|p| {
                        matches!(p.kind, Kind::Extrude { .. })
                            && walls.walls.faces.iter().all(|id| p.faces.contains(id))
                    })?;
                    Some((said.name.clone(), why))
                });
            Edging {
                face: r.id(face),
                what,
                apart,
                between: beside.into_iter().map(named).collect(),
                setup: seen_from(face),
            }
        })
        .collect();
    unsaid.sort_by_key(|unsaid| unsaid.faces.iter().map(|id| face_number(id)).min());
    let (mut sides, mut tilts) = (0, 0);
    let ways = held
        .iter()
        .map(|&up| Raised::Axis(up))
        .chain(slopes.iter().map(|slope| Raised::Leaning(slope.normal)));
    let setups = ways
        .enumerate()
        .map(|(i, up)| Held {
            name: match up {
                Raised::Axis(Up::ZPlus) => "Top".to_string(),
                Raised::Axis(Up::ZMinus) => "Back".to_string(),
                Raised::Axis(_) => {
                    sides += 1;
                    format!("Side{sides}")
                }
                Raised::Leaning(_) => {
                    tilts += 1;
                    format!("Tilt{tilts}")
                }
            },
            up,
            // `G59` is the last word of the kind. A setup past it has that
            // one too, and the text says so.
            offset: format!("G{}", 54 + i.min(OFFSETS - 1)),
        })
        .collect();
    Proposals {
        source: model.source.clone(),
        stock: blank,
        allowance: *allowance,
        setups,
        surfaces,
        edgings,
        unsaid,
    }
}

impl Proposals {
    /// The statements as `.part` text: its `version`, `units`, the bounding box as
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
            "version 1\n# The surfaces of {}, as `cargo bedev import` reads them.\nunits mm\n",
            self.source
        );
        let past: Vec<String> = self
            .allowance
            .sides()
            .map(|(side, past)| format!("{} {}", side.word(), size(past)))
            .collect();
        let past = match past.is_empty() {
            true => String::new(),
            false => format!(", and past it {}", past.join(", ")),
        };
        let _ = writeln!(
            out,
            "# The box that bounds the model{past}. The blank is yours to say.\n\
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
        if self.setups.len() > OFFSETS {
            let _ = writeln!(
                out,
                "# There are more setups than work offsets: every one past the first {OFFSETS}\n\
                 # has G59 too. Give no two that are cut in one program the same."
            );
        }
        for held in &self.setups {
            let turned = held.turned().map_or(String::new(), |(x, z)| {
                format!(
                    ", x={}, z={}",
                    triple(x.x, x.y, x.z, 9),
                    triple(z.x, z.y, z.z, 9)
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
                    let up = match held.up {
                        Raised::Axis(up) => up.word().to_string(),
                        Raised::Leaning(V3 { x, y, z }) => {
                            format!("direction {}", triple(x, y, z, 9))
                        }
                    };
                    writeln!(out, "\n# Cut in {}, the part's {up} up.", held.name)
                }
                None => writeln!(out, "\n# Cut in no setup proposed here."),
            };
            for p in &surfaces {
                write_proposal(&mut out, p, &self.said_past(p));
            }
            // The holes one run can drill: of one diameter, and all
            // through or all as deep as each other. A run that drills
            // through goes deeper than the deepest of its holes.
            let mut alike: BTreeMap<(String, String), (f64, Vec<&str>)> = BTreeMap::new();
            for p in &surfaces {
                if let (
                    Some(_),
                    Kind::Hole {
                        dia,
                        depth,
                        through,
                        ..
                    },
                ) = (group, p.kind)
                {
                    let how = match through {
                        Some(true) => "through".to_string(),
                        Some(false) => format!("{} deep", number(depth, DECIMALS)),
                        None => continue,
                    };
                    let group = alike.entry((number(dia, DECIMALS), how)).or_default();
                    group.0 = group.0.max(depth);
                    group.1.push(&p.name);
                }
            }
            for ((dia, how), (deepest, names)) in &alike {
                if names.len() < 2 {
                    continue;
                }
                let names = names.join(" ");
                let how = match how.as_str() {
                    "through" => {
                        format!("through, the deepest {} deep", number(*deepest, DECIMALS))
                    }
                    _ => how.clone(),
                };
                let _ = writeln!(
                    out,
                    "\n# {names}: holes of dia {dia}, {how}, that one `run Drill` takes with `holes={names}`"
                );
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

impl Proposals {
    /// What the comment over a region whose loop is drawn past the blank
    /// says of it. Nothing for any other proposal.
    fn said_past(&self, p: &Proposal) -> String {
        if !p.past {
            return String::new();
        }
        let faces = p.faces.join(" ");
        let Some(side) = axis_of(p.frame.normal) else {
            return format!("{faces}, out past the blank");
        };
        let mut said = format!("The model's {} side", side.word());
        if !faces.is_empty() {
            said.push_str(&format!(" with {faces} in it"));
        }
        said.push_str(", out past the blank");
        // A side no setup faces may be cut as walls all the same.
        let walls = self.surfaces.iter().find_map(|walls| {
            let stand = matches!(walls.kind, Kind::Extrude { .. })
                && !walls.overhung
                && walls.faces.iter().any(|id| p.faces.contains(id));
            let setup = walls.setup.filter(|_| stand && p.setup.is_none())?;
            Some((&walls.name, &self.setups[setup].name))
        });
        if let Some((walls, setup)) = walls {
            said.push_str(&format!(": `{walls}`, cut in {setup}, stand in it"));
        }
        said
    }
}

/// One proposal's statements, under a comment that names its faces. `past`
/// is that comment for a region whose loop is drawn past the blank.
fn write_proposal(out: &mut String, p: &Proposal, past: &str) {
    use fmt::Write;
    let Frame { normal, .. } = p.frame;
    // Writing to a `String` cannot fail.
    let _ = match p.kind {
        Kind::Ruled { .. } => {
            let (between, off) = p.ruled.as_ref().map_or((String::new(), 0.0), |high| {
                (high.between.join(" to "), high.off)
            });
            let within = match number(length(off), DECIMALS).as_str() {
                "0" => String::new(),
                some => format!(", to within {some}"),
            };
            writeln!(
                out,
                "\n# {}, ruled from {between}{within}: they lean, and no setup proposed here turns the tool along their rulings",
                p.faces.join(" ")
            )
        }
        Kind::Hole {
            dia,
            depth,
            through,
            walls,
        } => writeln!(
            out,
            "\n# {}: a hole of dia {}, {} deep along {}{}{}",
            p.faces.join(" "),
            number(dia, DECIMALS),
            number(depth, DECIMALS),
            triple(-normal.x, -normal.y, -normal.z, 9),
            match through {
                Some(true) => ", through",
                Some(false) => ", blind",
                None => "",
            },
            match walls.and_then(|walls| walls.point) {
                Some(angle) => format!(", to a point of {} degrees", number(angle, DECIMALS)),
                None => String::new(),
            }
        ),
        _ if p.past => writeln!(out, "\n# {past}"),
        _ if !p.along.is_empty() => writeln!(
            out,
            "\n# {}, the slope's edges at {} rounded, the loop out past the blank elsewhere",
            p.faces.join(" "),
            p.along.join(" ")
        ),
        _ if p.beyond => writeln!(
            out,
            "\n# {}, out to the walls beyond its broken edges",
            p.faces.join(" ")
        ),
        _ => writeln!(
            out,
            "\n# {}{}{}{}{}{}",
            p.faces.join(" "),
            match p.footed {
                true => ", out to the walls beyond the rounds at their foot",
                false => "",
            },
            match p.within_past {
                true => ", standing in a loop out past the blank",
                false => "",
            },
            match p.closed.is_empty() {
                true => String::new(),
                false => format!(", their loop closed along {}", p.closed.join(" ")),
            },
            match p.out.is_empty() {
                true => String::new(),
                false => format!(", out past the blank through {}", p.out.join(" ")),
            },
            match p.overhung {
                true => ", with the part over both of their ends: no tool comes down to them",
                false => "",
            }
        ),
    };
    let frame = |out: &mut String, name: &str, frame: &Frame| {
        let Frame { origin, normal, u } = *frame;
        let _ = writeln!(
            out,
            "frame {name}(origin={}, normal={}, u={})",
            triple(origin.x, origin.y, origin.z, DECIMALS),
            triple(normal.x, normal.y, normal.z, 9),
            triple(u.x, u.y, u.z, 9)
        );
    };
    frame(out, &p.frame_name(), &p.frame);
    if let Some(high) = &p.ruled {
        frame(out, &p.high_frame_name(), &high.frame);
    }
    let curve_in = |out: &mut String, name: &str, outline: &Outline, frame: &str| {
        let _ = match outline {
            Outline::Circle { centre, dia } => writeln!(
                out,
                "curve {name} Circle(frame={frame}, centre={}, dia={})",
                pair(*centre),
                number(*dia, DECIMALS)
            ),
            Outline::Loop(corners) => {
                let _ = writeln!(out, "curve {name} Loop(frame={frame}");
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
    let curve = |out: &mut String, name: &str, outline: &Outline| {
        curve_in(out, name, outline, &p.frame_name());
    };
    curve(out, &p.loop_name(), &p.outline);
    if let Some(high) = &p.ruled {
        curve_in(out, &p.high_name(), &high.outline, &p.high_frame_name());
    }
    for (i, island) in p.islands.iter().enumerate() {
        curve(out, &p.island_name(i), island);
    }
    if let Some(within) = &p.within {
        curve(out, &p.within_name(), within);
    }
    let less: Vec<String> = (0..p.islands.len()).map(|i| p.island_name(i)).collect();
    let mut left = match less.is_empty() {
        true => String::new(),
        false => format!(", less={}", less.join(" ")),
    };
    if p.within.is_some() {
        left.push_str(&format!(", within={}", p.within_name()));
    }
    let _ = match p.kind {
        Kind::Hole { walls: None, .. } => Ok(()),
        Kind::Ruled { side } => writeln!(
            out,
            "surface {} Ruled(low={}, high={}, side={})",
            p.name,
            p.loop_name(),
            p.high_name(),
            match side {
                ToolSide::Inside => "inside",
                ToolSide::Outside => "outside",
            }
        ),
        Kind::Hole {
            walls: Some(walls), ..
        } => writeln!(
            out,
            "surface {} Extrude(loop={}, low={}, high=0, side=inside{})",
            p.walls_name(),
            p.loop_name(),
            number(walls.low, DECIMALS),
            match (walls.point, walls.edge) {
                (Some(angle), _) => format!(", point={}", number(angle, DECIMALS)),
                (None, Some(how)) => {
                    format!(", {}={}", how.word(), number(how.size(), DECIMALS))
                }
                (None, None) => String::new(),
            }
        ),
        Kind::Region => writeln!(
            out,
            "surface {} Region(loop={}{left})",
            p.name,
            p.loop_name()
        ),
        Kind::Extrude {
            low,
            high,
            side,
            edge,
            foot,
        } => writeln!(
            out,
            "surface {} Extrude(loop={}{left}, low={}, high={}, side={}{}{})",
            p.name,
            p.loop_name(),
            number(low, DECIMALS),
            number(high, DECIMALS),
            match side {
                ToolSide::Inside => "inside",
                ToolSide::Outside => "outside",
            },
            match edge {
                Some(how) => format!(", {}={}", how.word(), number(how.size(), DECIMALS)),
                None => String::new(),
            },
            match foot {
                Some(radius) => format!(", foot_round={}", number(radius, DECIMALS)),
                None => String::new(),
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
        assert_eq!(names.len(), 38);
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

    /// The walls of the model a proposal says: the set with its wall
    /// faces, and of two such the one found beyond the breaks of a loop.
    fn walls_of<'a>(model: &'a Model, p: &Proposal) -> &'a Walls {
        let mut found: Vec<&Walls> = model
            .faces
            .iter()
            .flat_map(|shape| shape.flat.iter().flat_map(|flat| &flat.walls))
            .filter(|walls| {
                let mut theirs = walls.faces.clone();
                theirs.sort();
                let mut own: Vec<String> = p
                    .faces
                    .iter()
                    .filter(|id| walls.faces.contains(id))
                    .cloned()
                    .collect();
                own.sort();
                own == theirs
                    && p.faces.iter().all(|id| {
                        walls.faces.contains(id)
                            || walls.breaks.iter().any(|b| &b.face == id)
                            || walls.foot.iter().any(|foot| foot.faces.contains(id))
                    })
                    && walls.foot.is_some() == matches!(p.kind, Kind::Extrude { foot: Some(_), .. })
            })
            .collect();
        found.sort_by_key(|walls| walls.trace.is_none());
        found
            .first()
            .unwrap_or_else(|| panic!("{} is no walls of the model", p.name))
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

    /// A point on an outline.
    fn on(outline: &Outline) -> [f64; 2] {
        match outline {
            Outline::Loop(corners) => corners[0].at,
            Outline::Circle { centre, dia } => [centre[0] + dia / 2.0, centre[1]],
        }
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
                up: Raised::Axis(up),
                offset: format!("G{}", 54 + i),
            })
            .collect();
        let proposals = Proposals {
            source: "none.step".to_string(),
            stock: Bounds {
                min: P3::ORIGIN,
                max: P3::new(1.0, 1.0, 1.0),
            },
            allowance: Allowance::default(),
            setups: setups.clone(),
            surfaces: Vec::new(),
            edgings: Vec::new(),
            unsaid: Vec::new(),
        };
        let text = proposals.text();
        // A text newly made says its version first.
        assert!(text.starts_with("version 1\n# The surfaces of none.step"));
        let project = Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(project.setups.len(), 6);
        for (read, held) in project.setups.iter().zip(&setups) {
            let seen = match &read.turned {
                Some(turned) => turned.on_machine(held.up.direction()),
                None => held.up.direction(),
            };
            assert!((seen - V3::Z).length() < 1e-12, "{}: {seen:?}", held.name);
            assert_eq!(read.turned.is_none(), held.up == Raised::Axis(Up::ZPlus));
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
                            let up = Raised::Axis(axis_of(normal).unwrap());
                            assert!(proposals.setups.iter().all(|s| s.up != up), "{name}: {id}");
                        }
                        _ => {}
                    }
                }
            }
            // A setup is proposed once, the first with the part's z up, and
            // each is the first setup of something.
            assert_eq!(proposals.setups[0].up, Raised::Axis(Up::ZPlus), "{name}");
            for (i, held) in proposals.setups.iter().enumerate() {
                let same =
                    |other: &Held| (other.up.direction() - held.up.direction()).length() < SQUARE;
                assert!(!proposals.setups[..i].iter().any(same), "{name}");
            }
            for p in &proposals.surfaces {
                assert!(p.setup.is_none_or(|s| s < proposals.setups.len()), "{name}");
            }
        }
    }

    #[test]
    fn the_text_reads_as_a_project_with_what_is_proposed() {
        let (mut arcs, mut circles, mut bounded) = (0, 0, 0);
        let (mut broken, mut drilled_walls, mut pointed, mut ruled) = (0, 0, 0, 0);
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
                // A leaning direction is written to nine decimals.
                let near = match held.up {
                    Raised::Axis(_) => 1e-12,
                    Raised::Leaning(_) => 1e-8,
                };
                assert!((seen - V3::Z).length() < near, "{name}: {}", held.name);
            }
            // A hole with walls is a surface too, written with the hole.
            let surfaces: Vec<&Proposal> = proposals
                .surfaces
                .iter()
                .filter(|p| !matches!(p.kind, Kind::Hole { walls: None, .. }))
                .collect();
            assert_eq!(project.surfaces.len(), surfaces.len(), "{name}");
            for (read, p) in project.surfaces.iter().zip(&surfaces) {
                assert_eq!(project.curves[read.curve].name, p.loop_name(), "{name}");
                assert_eq!(read.less.len(), p.islands.len(), "{name}: {}", p.name);
                assert_eq!(
                    read.within.map(|c| project.curves[c].name.clone()),
                    p.within.as_ref().map(|_| p.within_name()),
                    "{name}: {}",
                    p.name
                );
                let walls = p.kind != Kind::Region;
                bounded += (walls && !(p.islands.is_empty() && p.within.is_none())) as usize;
                for (i, &less) in read.less.iter().enumerate() {
                    assert_eq!(project.curves[less].name, p.island_name(i), "{name}");
                }
                match (&read.kind, p.kind) {
                    (SurfaceKind::Region(_), Kind::Region) => assert_eq!(read.name, p.name),
                    (
                        SurfaceKind::Extrude(walls),
                        Kind::Extrude {
                            low,
                            high,
                            side,
                            edge,
                            foot,
                        },
                    ) => {
                        assert_eq!(read.name, p.name, "{name}");
                        assert_eq!(
                            (walls.low(), walls.high(), walls.tool_side(), walls.broken()),
                            (low, high, side, edge),
                            "{name}: {}",
                            p.name
                        );
                        assert_eq!(walls.foot(), foot.unwrap_or(0.0), "{name}: {}", p.name);
                        assert!(0.0 <= low && low < high, "{name}: {}", p.name);
                        assert!(read.point.is_none(), "{name}: {}", p.name);
                        broken += edge.is_some() as usize;
                    }
                    (
                        SurfaceKind::Extrude(walls),
                        Kind::Hole {
                            dia,
                            walls: Some(drilled),
                            ..
                        },
                    ) => {
                        assert_eq!(read.name, p.walls_name(), "{name}");
                        assert_eq!(
                            (walls.low(), walls.high(), walls.tool_side(), walls.broken()),
                            (drilled.low, 0.0, ToolSide::Inside, drilled.edge),
                            "{name}: {}",
                            p.name
                        );
                        assert!(drilled.low < 0.0, "{name}: {}", p.name);
                        let point = read.point.map(|point| (point.angle, 2.0 * point.radius));
                        assert_eq!(point, drilled.point.map(|angle| (angle, dia)), "{name}");
                        drilled_walls += 1;
                        pointed += drilled.point.is_some() as usize;
                    }
                    (SurfaceKind::Ruled(walls), Kind::Ruled { side }) => {
                        assert_eq!(read.name, p.name, "{name}");
                        assert_eq!(walls.tool_side(), side, "{name}: {}", p.name);
                        assert_eq!(
                            project.curves[read.high.unwrap()].name,
                            p.high_name(),
                            "{name}"
                        );
                        let high = p.ruled.as_ref().unwrap();
                        let (outline, frame) = read_outline(&project, &p.high_name());
                        assert!((frame.normal - p.frame.normal).length() < 1e-12, "{name}");
                        assert!((frame.origin - high.frame.origin).length() < 1e-9, "{name}");
                        let Outline::Loop(corners) = &high.outline else {
                            panic!("{name}: {} has no loop at its high end", p.name)
                        };
                        assert_eq!(outline.corners().len(), corners.len(), "{name}");
                        assert_eq!(walls.pieces(), corners.len(), "{name}");
                        ruled += 1;
                    }
                    (read, _) => panic!("{name}: {} reads as a {}", p.name, read.word()),
                }
                // The tool stands along the direction of the setup the
                // surface is cut in.
                if let Some(setup) = p.setup {
                    let up = proposals.setups[setup].up.direction();
                    assert!((read.axis() - up).length() < 1e-8, "{name}: {}", p.name);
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
        assert!(bounded >= 10, "{bounded} walls bounded");
        assert!(
            broken >= 5 && drilled_walls >= 8 && pointed >= 2,
            "{broken} broken, {drilled_walls} holes with walls, {pointed} with a point"
        );
        assert!(ruled >= 3, "{ruled} ruled walls");
    }

    #[test]
    fn every_region_lies_on_its_face_with_its_normal_out_of_the_material() {
        let (mut regions, mut islands, mut carried_out, mut rounds) = (0, 0, 0, 0);
        for (name, model, proposals) in carried() {
            let project = Project::read(&proposals.text()).unwrap();
            let own = |p: &&Proposal| p.kind == Kind::Region && !p.past;
            for p in proposals.surfaces.iter().filter(own) {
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
                // that is read back, and in its plane. A loop carried out
                // to the walls beyond the face's broken edges goes round
                // the face's own, no farther off than the widest break, or
                // its diagonal where two breaks meet at a sharp corner.
                let reach = flat
                    .walls
                    .iter()
                    .flat_map(|walls| &walls.breaks)
                    .map(|b| b.across * std::f64::consts::SQRT_2)
                    .fold(0.0, f64::max);
                // Walls that rise from rounds stand no farther off than the
                // rounds' radius, round the face or within an island of it.
                let foot = |of_loop: usize| {
                    let feet = flat.walls.iter().filter(|walls| walls.of_loop == of_loop);
                    feet.filter_map(|walls| walls.foot.as_ref())
                        .map(|foot| foot.radius)
                        .find(|_| p.footed)
                };
                let mut on_curve = |curve: &str, of_loop: usize, beyond: bool| {
                    let (outline, frame) = read_outline(&project, curve);
                    for point in points_of(shape, of_loop) {
                        let height = frame.normal.dot(point - frame.origin);
                        assert!(height.abs() < NEAR, "{name}: {id} is {height} off");
                        let at = frame.drawn(point);
                        let off = outline.off(at);
                        if let Some(radius) = foot(of_loop) {
                            assert!((off - radius).abs() < NEAR, "{name}: {curve} is {off} off");
                            assert_eq!(outline.holds(at), of_loop == 0, "{name}: {curve}");
                            rounds += 1;
                        } else if beyond {
                            assert!(off < reach + NEAR, "{name}: {curve} is {off} off {point:?}");
                            assert!(off < NEAR || outline.holds(at), "{name}: {curve}");
                        } else {
                            assert!(off < NEAR, "{name}: {curve} is {off} off {point:?}");
                        }
                    }
                    outline
                };
                assert_eq!(p.beyond, flat.beyond.is_some(), "{name}: {id}");
                carried_out += p.beyond as usize;
                let outer = on_curve(&p.loop_name(), 0, p.beyond);
                // The loops left out are the ones the part stands on or
                // over, each inside the outer one.
                let stood: Vec<usize> = (1..shape.loops.len())
                    .filter(|&of_loop| {
                        flat.over.contains(&of_loop)
                            || shape.loops[of_loop].iter().any(|edge| {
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
                    let island = on_curve(&p.island_name(i), of_loop, false);
                    assert!(outer.holds(island.corners()[0]), "{name}: {id}");
                }
            }
        }
        assert!(
            regions > 120 && islands >= 8 && carried_out >= 6,
            "{regions} regions, {islands} islands, {carried_out} carried out"
        );
        assert!(rounds >= 20, "{rounds} points where a round begins");
    }

    #[test]
    fn every_extrude_is_its_wall_faces_with_the_tool_on_their_open_side() {
        let (mut inside_sets, mut outside_sets, mut round, mut stated) = (0, 0, 0, 0);
        let (mut less, mut within, mut beside, mut past_within) = (0, 0, 0, 0);
        for (name, model, proposals) in carried() {
            let project = Project::read(&proposals.text()).unwrap();
            let mut seen = BTreeSet::new();
            for p in &proposals.surfaces {
                let Kind::Extrude {
                    low,
                    high,
                    side,
                    edge,
                    foot,
                } = p.kind
                else {
                    continue;
                };
                // Walls that round a slope's edges stand in the planes of
                // faces other walls are, and are tested on their own.
                if !p.along.is_empty() {
                    continue;
                }
                match side {
                    ToolSide::Inside => inside_sets += 1,
                    ToolSide::Outside => outside_sets += 1,
                }
                let ring = walls_of(&model, p);
                // One set of walls is proposed once, or once free and once
                // in the loop it stands in.
                let mut key = ring.faces.clone();
                key.sort();
                assert!(
                    seen.insert((key, p.within.is_some())),
                    "{name}: {} twice",
                    p.name
                );
                let (outline, frame) = read_outline(&project, &p.loop_name());
                // What stands in the walls is inside their loop and clear
                // of it, and the loop they stand in goes round theirs: each
                // is a loop of the model's walls, drawn in their plane.
                // Walls with the tool outside them leave out what else
                // stands in the loop they stand in, beside them in it.
                let bounded = side == ToolSide::Inside || p.within.is_some();
                let wanted = if bounded { ring.less.len() } else { 0 };
                assert_eq!(p.islands.len(), wanted, "{name}: {}", p.name);
                for (i, island) in p.islands.iter().enumerate() {
                    let (read, _) = read_outline(&project, &p.island_name(i));
                    assert_eq!(
                        outline.holds(on(island)),
                        side == ToolSide::Inside,
                        "{name}: {}",
                        p.name
                    );
                    assert!(outline.off(on(island)) > NEAR, "{name}: {}", p.name);
                    assert!(!read.holds(on(&p.outline)), "{name}: {}", p.name);
                    if side == ToolSide::Outside {
                        let (round, _) = read_outline(&project, &p.within_name());
                        assert!(round.holds(on(island)), "{name}: {}", p.name);
                        beside += 1;
                    }
                    less += 1;
                }
                if let Some(round) = &p.within {
                    assert_eq!(side, ToolSide::Outside, "{name}: {}", p.name);
                    // The loop is the model's, or drawn past the blank
                    // where they stand in none.
                    assert_eq!(ring.within.is_none(), p.within_past, "{name}: {}", p.name);
                    let (read, _) = read_outline(&project, &p.within_name());
                    if p.within_past {
                        let blank = proposals.stock;
                        for corner in 0..8 {
                            let pick = |bit: usize, low: f64, high: f64| match corner & bit {
                                0 => low,
                                _ => high,
                            };
                            let point = P3::new(
                                pick(1, blank.min.x, blank.max.x),
                                pick(2, blank.min.y, blank.max.y),
                                pick(4, blank.min.z, blank.max.z),
                            );
                            let off = read.off(frame.drawn(point));
                            assert!(read.holds(frame.drawn(point)), "{name}: {}", p.name);
                            assert!(off > NEAR, "{name}: {}", p.name);
                        }
                        past_within += 1;
                    }
                    assert!(read.holds(on(&p.outline)), "{name}: {}", p.name);
                    assert!(read.off(on(&p.outline)) > NEAR, "{name}: {}", p.name);
                    assert!(!outline.holds(on(round)), "{name}: {}", p.name);
                    within += 1;
                }
                let radius = ring.foot.as_ref().map(|foot| foot.radius);
                assert_eq!(foot, radius, "{name}: {}", p.name);
                // A break the walls state is the one break of the model's
                // walls: its faces lie along the loop, no farther from it
                // than the break is wide and no lower under the walls' high
                // end.
                assert!(edge.is_none() || edge == ring.broken, "{name}: {}", p.name);
                for breaking in ring.breaks.iter().filter(|_| edge.is_some()) {
                    let size = edge.map_or(0.0, Break::size);
                    assert!(size <= high - low + NEAR, "{name}: {}", p.name);
                    for point in points_of(model.face(&breaking.face).unwrap(), 0) {
                        let height = frame.normal.dot(point - frame.origin);
                        assert!(
                            height > high - size - NEAR && height < high + NEAR,
                            "{name}: {} is at {height}",
                            breaking.face
                        );
                        let off = outline.off(frame.drawn(point));
                        assert!(off < size + NEAR, "{name}: {} is {off} off", breaking.face);
                    }
                    stated += 1;
                }
                let mut tallest = f64::MIN;
                for id in &ring.faces {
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
                // The walls end where the shortest of them does, or where
                // it would if its edge were not broken.
                let broken = ring.breaks.iter().map(|b| b.down).fold(0.0, f64::max);
                assert!(
                    high < tallest + broken + NEAR,
                    "{name}: {} to {high}",
                    p.name
                );
            }
        }
        assert!(
            inside_sets >= 10 && outside_sets >= 15 && round >= 20 && stated >= 10,
            "{inside_sets} {outside_sets} {round} {stated}"
        );
        assert!(
            less >= 5 && within >= 5 && beside >= 2 && past_within >= 2,
            "{less} less, {within} within, {beside} beside, {past_within} past the blank"
        );
    }

    #[test]
    fn every_hole_is_a_circle_on_its_axis_at_its_mouth() {
        let (mut holes, mut with_walls, mut edged) = (0, 0, 0);
        for (name, model, proposals) in carried() {
            for p in &proposals.surfaces {
                let Kind::Hole {
                    dia,
                    depth,
                    through,
                    walls,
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
                let over_mouth = walls.and_then(|walls| walls.edge).map_or(0.0, Break::size);
                let (mut low, mut high) = (f64::MAX, f64::MIN);
                let mut cone = None;
                for id in &p.faces {
                    let shape = model.face(id).unwrap();
                    let wall = shape.round.as_ref().unwrap();
                    assert!(
                        p.frame.normal.cross(wall.along).length() < 1e-6,
                        "{name}: {id}"
                    );
                    let off = mouth - wall.at;
                    let beside = off - wall.along * off.dot(wall.along);
                    assert!(beside.length() < NEAR, "{name}: {id} is off its axis");
                    let radius = match wall.about {
                        About::Cylinder { radius } => radius,
                        // The cone under a hole that ends in a point, or
                        // the break of the edge of its mouth.
                        About::Cone { half_angle } => {
                            cone = Some(2.0 * half_angle);
                            continue;
                        }
                        About::Torus { .. } => continue,
                    };
                    assert!(!wall.convex, "{name}: {id}");
                    assert!((2.0 * radius - dia).abs() < NEAR, "{name}: {id}");
                    // The hole goes into the part from its mouth.
                    for point in points_of(shape, 0) {
                        let height = p.frame.normal.dot(point - mouth);
                        assert!(height < NEAR, "{name}: {id} rises {height} from its mouth");
                        low = low.min(height);
                        high = high.max(height);
                    }
                    if let (Some(setup), Some(through)) = (p.setup, through) {
                        let Raised::Axis(up) = proposals.setups[setup].up else {
                            panic!("{name}: {id}")
                        };
                        assert!(shape.open.contains(&up), "{name}: {id}");
                        assert_eq!(shape.open.contains(&up.opposite()), through, "{name}: {id}");
                    }
                }
                assert!((high + over_mouth).abs() < NEAR, "{name}: {}", p.name);
                assert!((-low - depth).abs() < NEAR, "{name}: {}", p.name);
                // Walls are said of a hole that goes through, and of one
                // that ends in a point, from the mouth to where its full
                // diameter ends.
                if let Some(walls) = walls {
                    with_walls += 1;
                    assert_eq!(walls.low, -depth, "{name}: {}", p.name);
                    match walls.point {
                        Some(angle) => {
                            assert_eq!(through, Some(false), "{name}: {}", p.name);
                            assert!((cone.unwrap() - angle).abs() < 1e-4, "{name}");
                        }
                        None => assert_eq!(through, Some(true), "{name}: {}", p.name),
                    }
                    edged += walls.edge.is_some() as usize;
                } else {
                    assert_ne!(through, Some(true), "{name}: {}", p.name);
                }
            }
        }
        assert!(
            with_walls >= 8 && edged >= 1,
            "{with_walls} with walls, {edged} with a broken mouth"
        );
        assert!(holes >= 8, "{holes} holes");
    }

    #[test]
    fn a_block_cut_from_two_sides_is_two_setups_with_arcs_in_its_loops() {
        let (_, proposals) = proposed("round_corners.faces.golden.json");
        let setups: Vec<(&str, Raised)> = proposals
            .setups
            .iter()
            .map(|s| (s.name.as_str(), s.up))
            .collect();
        assert_eq!(
            setups,
            [
                ("Top", Raised::Axis(Up::ZPlus)),
                ("Back", Raised::Axis(Up::ZMinus))
            ]
        );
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
        // Its walls are said whole, less the boss that stands inside them,
        // and the boss is said within the pocket's loop.
        let walls = named("Walls3");
        assert_eq!(walls.faces.len(), 8);
        assert_eq!(
            walls.kind,
            Kind::Extrude {
                low: 0.0,
                high: 8.0,
                side: ToolSide::Inside,
                edge: None,
                foot: None,
            }
        );
        assert_eq!(walls.islands, floor.islands);
        let boss = named("Walls4");
        assert_eq!(boss.faces, ["F28"]);
        assert_eq!(
            boss.kind,
            Kind::Extrude {
                low: 0.0,
                high: 5.0,
                side: ToolSide::Outside,
                edge: None,
                foot: None,
            }
        );
        assert_eq!(boss.within.as_ref(), Some(&walls.outline));
        assert_eq!(boss.outline, floor.islands[0]);
        let text = proposals.text();
        for line in [
            "surface Walls3 Extrude(loop=Walls3Loop, less=Walls3Island1, low=0, high=8, side=inside)",
            "surface Walls4 Extrude(loop=Walls4Loop, within=Walls4Within, low=0, high=5, side=outside)",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
        // Nothing of the pocket or the boss is left unsaid.
        let listed = |id: &str| {
            proposals
                .unsaid
                .iter()
                .any(|u| u.faces.iter().any(|f| f == id))
        };
        assert!(!listed("F28") && !walls.faces.iter().any(|id| listed(id)));

        // The recess in the back: its floor looks down, and its walls are
        // whole, cut in the second setup.
        let recess = on(&["F27"]);
        assert_eq!(recess.setup, Some(1));
        assert_eq!(recess.frame.normal, -V3::Z);
        assert_eq!(recess.frame.origin, P3::new(0.0, 0.0, 3.0));
        let back_walls = named("Walls5");
        assert_eq!(back_walls.setup, Some(1));
        assert_eq!(
            back_walls.kind,
            Kind::Extrude {
                low: 0.0,
                high: 3.0,
                side: ToolSide::Inside,
                edge: None,
                foot: None,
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
                through: Some(true),
                walls: Some(Drilled {
                    low: -20.0,
                    point: None,
                    edge: None
                })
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
                side: ToolSide::Inside,
                edge: None,
                foot: None,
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
                apart: None,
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
            apart: None,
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
        let (model, proposals) = proposed("foot_rounds.faces.golden.json");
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
        // Beside the boss and the plateau on this plate stands a mushroom,
        // whose cap stands over its neck: no loop says what is beside
        // them, and none of the three is said.
        let (_, proposals) = proposed("outer_profile.faces.golden.json");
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
    }

    #[test]
    fn two_posts_in_a_pocket_each_stand_in_its_loop_less_the_other() {
        // Two posts stand in this pocket. Its walls are said less both,
        // and each post's walls within its loop, less the other post.
        let (_, proposals) = proposed("pocket_post.faces.golden.json");
        assert!(!proposals
            .unsaid
            .iter()
            .any(|u| matches!(u.why, Why::ToolSideTaken(_))));
        let pocket = proposals
            .surfaces
            .iter()
            .find(|p| matches!(p.kind, Kind::Extrude { .. }) && p.islands.len() == 2)
            .unwrap();
        assert_eq!(pocket.faces, ["F7", "F8", "F9", "F10"]);
        let floor = proposals
            .surfaces
            .iter()
            .find(|p| p.kind == Kind::Region && p.islands.len() == 2)
            .unwrap();
        assert_eq!(floor.islands, pocket.islands);
        let posts: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| p.within.is_some())
            .collect();
        assert_eq!(posts.len(), 2);
        for (post, other) in [(posts[0], posts[1]), (posts[1], posts[0])] {
            assert_eq!(post.within.as_ref(), Some(&pocket.outline));
            assert!(!post.within_past);
            assert_eq!(post.islands, std::slice::from_ref(&other.outline));
        }
    }

    #[test]
    fn things_on_a_floor_no_loop_goes_round_stand_in_a_loop_past_the_blank() {
        // The owner's ribbed disc: two L-shaped bosses on its floor, and
        // two pads at its rim, whose outer walls are the disc's side. The
        // bosses stand within the floor's loop, each less the other; the
        // pads, which cut into that loop, in a loop past the blank, each
        // less the other three. Their faces are said by nothing else.
        let (_, proposals) = proposed("disc_ribs.faces.golden.json");
        assert!(proposals.unsaid.is_empty(), "{:?}", proposals.unsaid);
        let floor = proposals
            .surfaces
            .iter()
            .find(|p| p.faces == ["F2"])
            .unwrap();
        let standing: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| p.within.is_some())
            .collect();
        assert_eq!(standing.len(), 4);
        let outlines: Vec<&Outline> = standing.iter().map(|p| &p.outline).collect();
        for p in &standing {
            let Kind::Extrude {
                low, high, side, ..
            } = p.kind
            else {
                panic!("{} is no walls", p.name)
            };
            assert_eq!(
                (low, high, side),
                (0.0, 10.0, ToolSide::Outside),
                "{}",
                p.name
            );
            assert_eq!(p.setup, Some(0));
            let rim = p.faces.contains(&"F1".to_string());
            assert_eq!(p.within_past, rim, "{}", p.name);
            if !rim {
                assert_eq!(p.within.as_ref(), Some(&floor.outline), "{}", p.name);
            }
            // The others, and those alone, are left out.
            let others: Vec<&Outline> = outlines
                .iter()
                .copied()
                .filter(|o| *o != &p.outline)
                .collect();
            let wanted = if rim { 3 } else { 1 };
            assert_eq!(p.islands.len(), wanted, "{}", p.name);
            assert!(p.islands.iter().all(|i| others.contains(&i)), "{}", p.name);
        }
        // No face of the walls is a region besides.
        for p in proposals.surfaces.iter().filter(|p| p.kind == Kind::Region) {
            for id in &p.faces {
                assert!(standing.iter().all(|w| !w.faces.contains(id)), "{id}");
            }
        }
    }

    #[test]
    fn a_groove_round_the_part_is_walls_that_no_tool_comes_down_to() {
        let (model, proposals) = proposed("side_groove.faces.golden.json");
        let grooves: Vec<&Proposal> = proposals.surfaces.iter().filter(|p| p.overhung).collect();
        assert_eq!(grooves.len(), 1, "{grooves:?}");
        let groove = grooves[0];
        // Three flat walls and the two round corners between them, closed
        // along the side the groove runs out through at both ends.
        assert_eq!((groove.faces.len(), groove.closed.len()), (5, 1));
        assert!(proposals
            .unsaid
            .iter()
            .all(|u| !u.faces.iter().any(|id| groove.faces.contains(id))));

        // The finished part is the block less the groove, which goes 5
        // deep into three sides from 10 to 16, and less the pocket, which
        // runs out through the fourth side. The fixture is drawn with
        // both, so a point of either is outside the part and one just past
        // their walls is in it.
        let text = proposals.text();
        assert!(text.contains("with the part over both of their ends"));
        let project = Project::read(&text).unwrap();
        for (x, y, z, inside) in [
            (30.0, 2.0, 13.0, false),
            (58.0, 20.0, 13.0, false),
            (30.0, 38.0, 13.0, false),
            (30.0, 5.5, 13.0, true),
            (54.5, 20.0, 13.0, true),
            (0.5, 20.0, 13.0, true),
            (30.0, 2.0, 9.5, true),
            (30.0, 2.0, 16.5, true),
            (5.0, 20.0, 26.0, false),
            (21.0, 20.0, 26.0, true),
            (5.0, 20.0, 21.5, true),
        ] {
            let p = P3::new(x, y, z);
            assert_eq!(project.finished(p) < 0.0, inside, "{p:?}");
        }
        assert_eq!(model.faces.len(), 22);
    }

    /// Points spread through a box and off its sides by the same steps,
    /// none of them on a round number of millimetres.
    fn spread(within: &Bounds, each: usize) -> Vec<P3> {
        let along =
            |low: f64, high: f64, i: usize| low + (high - low) * (i as f64 + 0.4871) / each as f64;
        let Bounds { min, max } = within;
        (0..each * each * each)
            .map(|i| {
                P3::new(
                    along(min.x, max.x, i % each),
                    along(min.y, max.y, i / each % each),
                    along(min.z, max.z, i / each / each),
                )
            })
            .collect()
    }

    #[test]
    fn a_larger_blank_leaves_the_same_finished_part() {
        let allowance = Allowance::parse("2,bottom=3,x+=5.5").unwrap();
        for (name, model, plain) in carried() {
            assert_eq!(propose_from(&model, &Allowance::default()), plain, "{name}");
            let grown = propose_from(&model, &allowance);
            assert_eq!(grown.setups, plain.setups, "{name}");
            let text = grown.text();
            let read = Project::read(&text).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            let (min, max) = (model.min, model.max);
            assert_eq!(
                read.stock,
                Blank::Box {
                    min: min + V3::new(-2.0, -2.0, -3.0),
                    max: max + V3::new(5.5, 2.0, 2.0),
                },
                "{name}"
            );
            // One region for each side, in the setup that faces it.
            for side in Up::ALL {
                let outer: Vec<&Proposal> = grown
                    .surfaces
                    .iter()
                    .filter(|p| p.name.starts_with("Outer"))
                    .filter(|p| p.frame.normal == side.direction())
                    .collect();
                assert_eq!(outer.len(), 1, "{name} {}", side.word());
                let faced = grown
                    .setups
                    .iter()
                    .position(|held| held.up == Raised::Axis(side));
                assert_eq!(outer[0].setup, faced, "{name} {}", side.word());
            }
            // Every face is accounted for as it was.
            for shape in &model.faces {
                let said = grown.surfaces.iter().any(|p| p.faces.contains(&shape.id))
                    || grown.edgings.iter().any(|e| e.face == shape.id)
                    || grown.unsaid.iter().any(|u| u.faces.contains(&shape.id));
                assert!(said, "{name}: {}", shape.id);
            }

            // Between the model and the blank nothing is the finished
            // part, and in the model's box it is what it was.
            let before = Project::read(&plain.text()).unwrap();
            let (mut past, mut kept) = (0, 0);
            for p in spread(&grown.stock, 17) {
                let in_box = min.x < p.x
                    && p.x < max.x
                    && min.y < p.y
                    && p.y < max.y
                    && min.z < p.z
                    && p.z < max.z;
                let finished = read.finished(p) < 0.0;
                if in_box {
                    assert_eq!(finished, before.finished(p) < 0.0, "{name}: {p:?}");
                    kept += finished as usize;
                } else {
                    assert!(!finished, "{name}: {p:?} is left standing");
                    past += 1;
                }
            }
            assert!(past > 100 && kept > 0, "{name}: {past} past, {kept} kept");
        }
    }

    /// A point of a flat face a little way in from one of its corners, or
    /// from the edge of a round one.
    fn near_corner(shape: &Shape) -> P3 {
        let points = points_of(shape, 0);
        points[1] + ((points[0] - points[1]) + (points[2 % points.len()] - points[1])) * 0.08
    }

    #[test]
    fn the_part_ends_at_its_slopes_and_at_the_sides_of_its_box() {
        let names = [
            "sloped_block",
            "block_level",
            "block_outline",
            "open_pocket",
            "trim_wire",
        ];
        for name in names {
            let model = Model::parse(&fixture(&format!("{name}.faces.golden.json"))).unwrap();
            for words in ["0", "4"] {
                let allowance = Allowance::parse(words).unwrap();
                let proposals = propose_from(&model, &allowance);
                let project = Project::read(&proposals.text()).unwrap();
                let slopes: Vec<&Proposal> = proposals
                    .surfaces
                    .iter()
                    .filter(|p| p.name.starts_with("Slope"))
                    .collect();
                assert!(!slopes.is_empty(), "{name}");
                for p in proposals.surfaces.iter().filter(|p| p.past) {
                    // The whole model is behind the plane.
                    for shape in &model.faces {
                        for of_loop in 0..shape.loops.len() {
                            for q in points_of(shape, of_loop) {
                                let over = p.frame.normal.dot(q - p.frame.origin);
                                assert!(over < NEAR, "{name}: {} under {q:?}", p.name);
                            }
                        }
                    }
                    for id in &p.faces {
                        let at = near_corner(model.face(id).unwrap());
                        let out = p.frame.normal * 0.02;
                        assert!(project.finished(at + out) > 0.0, "{name}: {} {id}", p.name);
                        assert!(project.finished(at + -out) < 0.0, "{name}: {} {id}", p.name);
                    }
                }
                // Each slope has a setup that faces it, after the others.
                let leaning = |held: &Held| matches!(held.up, Raised::Leaning(_));
                let first = proposals.setups.iter().position(leaning).unwrap();
                assert!(proposals.setups[first..].iter().all(leaning), "{name}");
                let cut_in: Vec<Option<usize>> = slopes.iter().map(|p| p.setup).collect();
                let in_turn: Vec<Option<usize>> =
                    (first..proposals.setups.len()).map(Some).collect();
                assert_eq!(cut_in, in_turn, "{name}");
            }
        }
    }

    #[test]
    fn a_slope_the_whole_part_lies_behind_has_a_setup_and_a_chamfer_has_none() {
        let (_, proposals) = proposed("sloped_block.faces.golden.json");
        let setups: Vec<&str> = proposals.setups.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(setups, ["Top", "Tilt1", "Tilt2"]);
        let named = |name: &str| proposals.surfaces.iter().find(|p| p.name == name).unwrap();
        let slope = named("Slope2");
        assert_eq!((slope.faces.len(), slope.setup), (2, Some(2)));
        // The pocket in the slope is cut in the slope's setup too.
        let floor = named("Floor1");
        assert_eq!((floor.kind, floor.setup), (Kind::Region, Some(2)));
        assert_eq!(floor.frame.normal, slope.frame.normal);
        let walls: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| matches!(p.kind, Kind::Extrude { .. }) && p.setup == Some(2))
            .collect();
        assert_eq!(walls.len(), 1);
        assert_eq!(walls[0].outline, floor.outline);
        // The chamfer under the block is a comment and no setup.
        assert!(proposals.edgings.iter().any(|e| e.what
            == Broken::Chamfer {
                size: 1.0,
                angle: 45.0
            }));
        // Chamfers the whole part lies behind that its walls state are no
        // slopes either.
        let (_, proposals) = proposed("broken_edges.faces.golden.json");
        assert!(!proposals.surfaces.iter().any(|p| p.past));

        // A slope turned about the part's y alone.
        let text = propose_from(
            &Model::parse(&fixture("sloped_block.faces.golden.json")).unwrap(),
            &Allowance::parse("2").unwrap(),
        )
        .text();
        for line in [
            "# The box that bounds the model, and past it z+ 2, z- 2, x- 2, x+ 2, y- 2, y+ 2. The blank is yours to say.",
            "stock Box(w=84, l=54, h=34, x=-2, y=-2, z=32)",
            "setup Tilt2(offset=G56, sits=0 0 0, x=0.707106781 0 0.707106781, z=-0.707106781 0 0.707106781)",
            "# Cut in Tilt2, the part's direction 0.707106781 0 0.707106781 up.",
            "# The model's z+ side with F4 in it, out past the blank",
            "# The model's x- side with F1 in it, out past the blank: `Walls1`, cut in Top, stand in it",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
    }

    /// The rounds of a slope's edges that walls state, each with the
    /// directions out of the slope and out of the face it meets there.
    fn slope_rounds<'a>(model: &'a Model, walls: &Proposal) -> Vec<(&'a Round, V3, V3)> {
        walls
            .faces
            .iter()
            .map(|id| {
                let shape = model.face(id).unwrap();
                let side = shape.loops[0]
                    .iter()
                    .filter_map(|edge| edge.across.as_ref())
                    .find(|id| walls.along.contains(id))
                    .unwrap();
                let side = model.face(side).unwrap().flat.as_ref().unwrap().normal;
                (shape.round.as_ref().unwrap(), walls.frame.normal, side)
            })
            .collect()
    }

    /// The walls that round the edges of `block_outline`'s slope.
    fn rounding(proposals: &Proposals) -> &Proposal {
        let rounding: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| !p.along.is_empty())
            .collect();
        let [walls] = rounding[..] else {
            panic!("{} walls round the slope's edges", rounding.len())
        };
        walls
    }

    #[test]
    fn the_edges_of_a_slope_rounded_where_it_meets_the_parts_sides_are_walls_that_state_it() {
        let model = Model::parse(&fixture("block_outline.faces.golden.json")).unwrap();
        for words in ["0", "2"] {
            let proposals = propose_from(&model, &Allowance::parse(words).unwrap());
            let walls = rounding(&proposals);
            assert_eq!(
                (walls.faces.join(" "), walls.along.join(" ")),
                ("F3 F8".to_string(), "F16 F21".to_string())
            );
            assert!(proposals
                .edgings
                .iter()
                .all(|e| !walls.faces.contains(&e.face)));
            assert_eq!(
                walls.kind,
                Kind::Extrude {
                    low: 0.0,
                    high: 1.0,
                    side: ToolSide::Outside,
                    edge: Some(Break::Round(1.0)),
                    foot: None,
                }
            );
            // In the slope's setup, with their high end in its plane.
            let slope = proposals
                .surfaces
                .iter()
                .find(|p| p.name == "Slope1")
                .unwrap();
            assert_eq!(walls.setup, slope.setup);
            assert!((walls.frame.normal - slope.frame.normal).length() < 1e-12);
            let high = walls.frame.origin + walls.frame.normal;
            assert!(slope.frame.normal.dot(high - slope.frame.origin).abs() < NEAR);

            // The finished part ends at each round all along it, where
            // without the walls it would keep the sharp edge, and the walls
            // take nothing else of it: in the corner between the slope and
            // the side, only what the model's round leaves, from one end of
            // the part's box to the other.
            let text = proposals.text();
            let mut without = proposals.clone();
            without.surfaces.retain(|p| p.along.is_empty());
            let (with, without) = (
                Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}")),
                Project::read(&without.text()).unwrap(),
            );
            let (mut on, mut taken) = (0, 0);
            for (round, out, side) in slope_rounds(&model, walls) {
                let void = (out + side).unit().unwrap();
                for i in 0..=40 {
                    let t = round.span[0]
                        + 1.5
                        + (round.span[1] - round.span[0] - 3.0) * i as f64 / 40.0;
                    let p = round.at + round.along * t + void;
                    assert!(with.finished(p).abs() < NEAR, "{p:?}");
                    for by in [0.05, -0.05] {
                        let off = with.finished(p + void * by);
                        assert!((off - by).abs() < NEAR, "{p:?} by {by} is {off} off");
                    }
                    assert!(without.finished(p + void * 0.05) < 0.0, "{p:?}");
                    on += 1;
                }
                for i in 0..=120 {
                    let t = -10.0 + 0.4871 * i as f64;
                    for (a, b) in (0..64).map(|k| (k % 8, k / 8)) {
                        // Across the corner, from a radius and a half
                        // inside each plane to a quarter outside it.
                        let (into_slope, into_side) =
                            (1.5 - 0.2513 * a as f64, 1.5 - 0.2513 * b as f64);
                        let corner = round.at + round.along * t + (out + side);
                        let p = corner + out * -into_slope + side * -into_side;
                        let kept = with.finished(p) < 0.0;
                        if kept == (without.finished(p) < 0.0) {
                            continue;
                        }
                        let off_axis = (p - round.at) - round.along * round.along.dot(p - round.at);
                        assert!(
                            !kept && into_slope < 1.0 && into_side < 1.0 && off_axis.length() > 1.0,
                            "{p:?}"
                        );
                        taken += 1;
                    }
                }
            }
            assert!(on == 82 && taken > 40, "{on} on the rounds, {taken} taken");
        }
    }

    #[test]
    #[ignore = "slow"]
    fn the_rounded_edges_of_a_slope_are_cut_with_nothing_gouged() {
        let model = Model::parse(&fixture("block_outline.faces.golden.json")).unwrap();
        let proposals = propose(&model);
        let walls = rounding(&proposals);
        let mut text = proposals.text();
        text.push_str(&format!(
            "tool T1 Endmill(dia=10, flute_len=30)\n\
             tool T2 CornerRounder(radius=1.0, effective_dia=4.0, gauge_z=2.0, dia=6.0, pilot=3.9)\n\
             run Face(setup=Tilt1, tool=T1, on=Slope1, stepover=6, stepdown=4, feed=800, plunge=300, lift=5, spindle=6000, coolant=on)\n\
             run Edge(setup=Tilt1, tool=T2, walls={}, direction=climb, chord=0.001, feed=400, plunge=150, lift=5, spindle=6000, coolant=on)\n",
            walls.name
        ));
        let project = Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let planned = project.plan().unwrap_or_else(|e| panic!("{e}\n{text}"));
        let found = project.check(&planned, 0.05).unwrap();
        assert!(found.iter().all(Vec::is_empty), "{found:?}");
        // The rounds stand, and nothing more does: before the run along
        // them the sharp edge did.
        let (faced, edged) = (&planned[0].after, &planned[1].after);
        for (round, out, side) in slope_rounds(&model, walls) {
            let void = (out + side).unit().unwrap();
            for i in 0..=20 {
                let t =
                    round.span[0] + 1.5 + (round.span[1] - round.span[0] - 3.0) * i as f64 / 20.0;
                let p = round.at + round.along * t + void;
                let (over, under) = (p + void * 0.06, p + -void * 0.02);
                assert!(
                    faced.distance_at(over) < 0.0,
                    "{p:?} is not left by the face"
                );
                assert!(edged.distance_at(over) > 0.0, "{p:?} is left");
                assert!(edged.distance_at(under) < 0.0, "{p:?} is cut");
            }
        }
    }

    #[test]
    fn a_round_that_a_slope_cuts_short_is_stated_all_the_way() {
        let model = Model::parse(&fixture("sloped_rim.faces.golden.json")).unwrap();
        let proposals = propose(&model);
        let round = Some(Break::Round(1.0));
        let rounded: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| matches!(p.kind, Kind::Extrude { edge, .. } if edge == round))
            .collect();
        assert_eq!(rounded.len(), 2, "the block's own walls and the pocket's");
        assert!(proposals.edgings.is_empty(), "{:?}", proposals.edgings);

        // Under the top at 20 by a tenth of a millimetre a round of 1
        // stands back from its wall by 1 less the root of 1 less 0.9
        // squared, 0.564. Round the block and round the pocket, whose
        // walls stand at y 10 and 30 and at x 40, a point either side of
        // that; and past the slope's top edge at x 10, where nothing is
        // broken, the part is whole between the two.
        let project = Project::read(&proposals.text()).unwrap();
        for (x, y, inside) in [
            (30.0, 0.5, false),
            (30.0, 0.63, true),
            (30.0, 39.5, false),
            (30.0, 39.37, true),
            (59.5, 20.0, false),
            (59.37, 20.0, true),
            (30.0, 9.5, false),
            (30.0, 9.37, true),
            (30.0, 30.5, false),
            (30.0, 30.63, true),
            (40.5, 20.0, false),
            (40.63, 20.0, true),
            (10.2, 5.0, true),
            (9.8, 5.0, false),
        ] {
            let p = P3::new(x, y, 19.9);
            assert_eq!(project.finished(p) < 0.0, inside, "{p:?}");
        }
    }

    /// Points on the rounds at the foot of a floor's walls, half way up
    /// each, with the direction out of the material there: over the middle
    /// of every edge of the floor with a round across it.
    fn round_points(model: &Model, floor: &Shape) -> Vec<(P3, V3)> {
        let flat = floor.flat.as_ref().unwrap();
        let mut found = Vec::new();
        for walls in &flat.walls {
            let Some(foot) = &walls.foot else { continue };
            for (from, edge) in floor.edges(walls.of_loop) {
                let id = edge.across.as_ref().unwrap();
                if !foot.faces.contains(id) {
                    continue;
                }
                // Away from the floor: across a straight edge to where the
                // round reaches, and for an arc along its radius.
                let at = edge
                    .arc
                    .map_or(from + (edge.to - from) * 0.5, |arc| arc.mid);
                let out = match edge.arc {
                    Some(arc) => (arc.mid - arc.centre).unit().unwrap(),
                    None => (edge.to - from).cross(flat.normal).unit().unwrap(),
                };
                let round = model.face(id).unwrap();
                let points: Vec<P3> = (0..round.loops.len())
                    .flat_map(|of_loop| points_of(round, of_loop))
                    .collect();
                let reaches = |way: V3| {
                    let along = points.iter().map(|&q| way.dot(q - at));
                    along.fold(f64::MIN, f64::max)
                };
                let outward = match edge.arc {
                    Some(arc) => {
                        let from_axis = |q: P3| flat.normal.cross(q - arc.centre).length();
                        points.iter().any(|&q| from_axis(q) > from_axis(at) + NEAR)
                    }
                    None => reaches(out) > reaches(-out),
                };
                let out = if outward { out } else { -out };
                let middle = at + flat.normal * foot.radius;
                let void = (flat.normal - out).unit().unwrap();
                found.push((middle + -void * foot.radius, void));
            }
        }
        found
    }

    #[test]
    fn the_finished_part_ends_at_the_rounds_at_the_foot_of_its_walls() {
        for (name, floors, rounds) in [
            ("foot_rounds", 2, 14),
            ("open_pocket", 1, 5),
            ("footed_bosses", 1, 17),
        ] {
            let model = Model::parse(&fixture(&format!("{name}.faces.golden.json"))).unwrap();
            for words in ["0", "3"] {
                let proposals = propose_from(&model, &Allowance::parse(words).unwrap());
                let text = proposals.text();
                let project = Project::read(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
                let footed: Vec<&Proposal> =
                    proposals.surfaces.iter().filter(|p| p.footed).collect();
                assert_eq!(footed.len(), floors, "{name}");
                let points: Vec<(P3, V3)> = footed
                    .iter()
                    .flat_map(|p| round_points(&model, model.face(&p.faces[0]).unwrap()))
                    .collect();
                assert_eq!(points.len(), rounds, "{name}");
                for (p, void) in points {
                    let off = project.finished(p);
                    assert!(off.abs() < NEAR, "{name}: {p:?} is {off} off");
                    for by in [0.05, -0.05] {
                        let off = project.finished(p + void * by);
                        assert!(
                            (off - by).abs() < NEAR,
                            "{name}: {p:?} by {by} is {off} off"
                        );
                    }
                }
            }
        }
        // A round along some of the walls only is a comment, and the floor
        // and its walls are said as if each ended where the model's does.
        let (_, proposals) = proposed("foot_rounds.faces.golden.json");
        let text = proposals.text();
        assert_eq!(
            text.matches("an inside corner rounded by 1 between")
                .count(),
            5
        );
        assert!(!text.contains("rounded by 1.5") && !text.contains("rounded by 2"));
    }

    #[test]
    fn things_that_stand_on_one_floor_each_state_the_round_at_their_foot() {
        let (_, proposals) = proposed("footed_bosses.faces.golden.json");
        let text = proposals.text();
        assert!(!text.contains("an inside corner rounded"), "{text}");
        assert!(proposals.unsaid.is_empty(), "{:?}", proposals.unsaid);
        let footed: Vec<&Proposal> = proposals.surfaces.iter().filter(|p| p.footed).collect();
        let [floor] = footed[..] else {
            panic!("{} floors", footed.len())
        };
        assert_eq!(floor.islands.len(), 2);
        let bosses: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| p.within.is_some())
            .collect();
        let [one, other] = bosses[..] else {
            panic!("{} bosses", bosses.len())
        };
        for (boss, beside) in [(one, other), (other, one)] {
            assert_eq!(
                boss.kind,
                Kind::Extrude {
                    low: 0.0,
                    high: 5.0,
                    side: ToolSide::Outside,
                    edge: None,
                    foot: Some(1.5),
                },
                "{}",
                boss.name
            );
            // Each stands inside the floor's loop beside the other, the
            // loops drawn where the floor's are.
            assert_eq!(boss.within.as_ref(), Some(&floor.outline), "{}", boss.name);
            assert_eq!(
                boss.islands,
                std::slice::from_ref(&beside.outline),
                "{}",
                boss.name
            );
            assert!(floor.islands.contains(&boss.outline), "{}", boss.name);
        }
        Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    }

    #[test]
    #[ignore = "slow"]
    fn things_that_stand_on_one_floor_are_cut_to_their_foot_rounds_with_nothing_gouged() {
        let model = Model::parse(&fixture("footed_bosses.faces.golden.json")).unwrap();
        let proposals = propose(&model);
        let named = |keep: &dyn Fn(&Proposal) -> bool| -> Vec<String> {
            let kept = proposals.surfaces.iter().filter(|p| keep(p));
            kept.map(|p| p.name.clone()).collect()
        };
        let floor = &named(&|p| p.footed)[0];
        let tops = named(&|p| p.kind == Kind::Region && p.frame.origin.z == 17.0);
        let walls = named(&|p| matches!(p.kind, Kind::Extrude { foot: Some(_), .. }));
        assert_eq!((tops.len(), walls.len()), (2, 3));
        let mut text = proposals.text();
        text.push_str("tool T1 Endmill(dia=6, corner_radius=1.5, flute_len=20)\n");
        let how =
            "direction=climb, chord=0.005, feed=800, plunge=300, lift=5, spindle=3000, coolant=on";
        text.push_str(&format!(
            "run Pocket(setup=Top, tool=T1, floor={floor}, stepover=2, stepdown=3, entry=helix, ramp=3, helix=2, {how})\n"
        ));
        for top in &tops {
            text.push_str(&format!(
                "run Face(setup=Top, tool=T1, on={top}, stepover=2, stepdown=3, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)\n"
            ));
        }
        for walls in &walls {
            text.push_str(&format!(
                "run Side(setup=Top, tool=T1, walls={walls}, stepdown=3, {how})\n"
            ));
        }
        let project = Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let planned = project.plan().unwrap_or_else(|e| panic!("{e}\n{text}"));
        let checks = bedev_project::Checks {
            findings: true,
            leftover: true,
            ..bedev_project::Checks::NONE
        };
        let report = project.report(&planned, checks, 0.05).unwrap();
        for (run, found) in project.runs.iter().zip(&report.runs) {
            assert_eq!(
                found.findings.as_deref(),
                Some(&[][..]),
                "line {}",
                run.line
            );
        }
        let left = report.leftover.unwrap();
        assert_eq!(left.cells, 0, "{left:?}");
        // On the rounds the part stands and nothing more does.
        let after = &planned.last().unwrap().after;
        let floor = model.face(&proposals.surfaces.iter().find(|p| p.footed).unwrap().faces[0]);
        let points = round_points(&model, floor.unwrap());
        assert_eq!(points.len(), 17);
        for (p, void) in points {
            assert!(after.distance_at(p + void * 0.06) > 0.0, "{p:?} is left");
            assert!(after.distance_at(p + -void * 0.02) < 0.0, "{p:?} is cut");
        }
    }

    #[test]
    fn a_floor_that_runs_out_through_a_slope_is_drawn_past_the_blank() {
        for (name, through) in [
            ("sloped_rim", "F2"),
            ("open_pocket", "F1"),
            ("foot_rounds", "F1"),
        ] {
            let model = Model::parse(&fixture(&format!("{name}.faces.golden.json"))).unwrap();
            for words in ["0", "4"] {
                let proposals = propose_from(&model, &Allowance::parse(words).unwrap());
                let out: Vec<&Proposal> = proposals
                    .surfaces
                    .iter()
                    .filter(|p| p.kind == Kind::Region && !p.out.is_empty())
                    .collect();
                let [floor] = out.as_slice() else {
                    panic!("{name}: {} floors run out", out.len())
                };
                assert_eq!(floor.out, [through], "{name}");
                let Outline::Loop(corners) = &floor.outline else {
                    panic!("{name}")
                };
                // Past the blank, with the walls beside it going on as they
                // ran: every corner is past the blank or on the walls.
                let past: Vec<_> = corners
                    .iter()
                    .filter(|c| c.at[0] < proposals.stock.min.x - 0.9)
                    .collect();
                assert_eq!(past.len(), 2, "{name}");
                let slope = proposals
                    .surfaces
                    .iter()
                    .find(|p| p.name.starts_with("Slope"))
                    .unwrap();
                for corner in past {
                    let over = slope
                        .frame
                        .normal
                        .dot(floor.frame.at(corner.at) - slope.frame.origin);
                    assert!(over > 0.5, "{name}");
                    let wall = corners.iter().any(|c| {
                        c.at[0] > proposals.stock.min.x && (c.at[1] - corner.at[1]).abs() < NEAR
                    });
                    assert!(wall, "{name}: {corner:?}");
                }
                // The finished part is what it is with the floor's edge
                // where the model's is.
                let mut plain = proposals.clone();
                for p in &mut plain.surfaces {
                    if p.out.is_empty() && p.within.is_none() {
                        continue;
                    }
                    let stop = slope.frame.origin.x + (p.frame.origin.z - slope.frame.origin.z);
                    for outline in [Some(&mut p.outline), p.within.as_mut()]
                        .into_iter()
                        .flatten()
                    {
                        let Outline::Loop(corners) = outline else {
                            continue;
                        };
                        for corner in corners {
                            corner.at[0] = corner.at[0].max(stop - 1.6);
                        }
                    }
                }
                let (drawn, plain) = (
                    Project::read(&proposals.text()).unwrap(),
                    Project::read(&plain.text()).unwrap(),
                );
                let mut kept = 0;
                for p in spread(&proposals.stock, 23) {
                    let finished = drawn.finished(p) < 0.0;
                    assert_eq!(finished, plain.finished(p) < 0.0, "{name}: {p:?}");
                    kept += finished as usize;
                }
                assert!(kept > 100, "{name}");
            }
        }
    }

    #[test]
    fn edges_drawn_out_leave_the_loop_and_add_only_what_is_beyond_them() {
        let frame = frame_through(P3::ORIGIN, V3::Z, 0.0).unwrap();
        let blank = Bounds {
            min: P3::new(-20.0, -20.0, -5.0),
            max: P3::new(40.0, 30.0, 5.0),
        };
        let side = |x: f64, y: f64| Edge {
            curve: Curve::Line,
            to: P3::new(x, y, 0.0),
            across: None,
            arc: None,
        };
        let square = vec![
            side(10.0, 0.0),
            side(10.0, 10.0),
            side(0.0, 10.0),
            side(0.0, 0.0),
        ];
        // Sides that draw together as they run to the last edge, so that
        // going on they would meet, and ones that draw apart.
        let narrowing = vec![
            side(10.0, 0.0),
            side(10.0, 10.0),
            side(0.0, 6.0),
            side(0.0, 4.0),
        ];
        let widening = vec![
            side(10.0, 4.0),
            side(10.0, 6.0),
            side(0.0, 10.0),
            side(0.0, 0.0),
        ];
        let cases: [(&[Edge], &[usize]); 7] = [
            (&square, &[3]),
            (&square, &[2, 3]),
            (&square, &[0, 3]),
            (&square, &[1, 3]),
            (&square, &[0, 1, 2, 3]),
            (&narrowing, &[3]),
            (&widening, &[3]),
        ];
        for backwards in [false, true] {
            for (edges, marked) in cases {
                let points: Vec<[f64; 2]> = edges.iter().map(|e| frame.drawn(e.to)).collect();
                let mut out: Vec<bool> = (0..4).map(|i| marked.contains(&i)).collect();
                let mut edges = edges.to_vec();
                if backwards {
                    // The edge that ended at a corner starts there.
                    let ends: Vec<P3> = edges.iter().map(|e| e.to).collect();
                    for (i, edge) in edges.iter_mut().enumerate() {
                        edge.to = ends[(i + 3) % 4];
                    }
                    edges.reverse();
                    out.reverse();
                }
                let (drawn, added) = drawn_out(&frame, &edges, &out, &blank, 2.0);
                let loops = |edges: &[Edge]| {
                    let text: Vec<[f64; 2]> = edges.iter().map(|e| frame.drawn(e.to)).collect();
                    text
                };
                let round = loops(&drawn);
                let inside = |polygon: &[[f64; 2]], p: [f64; 2]| {
                    let n = polygon.len();
                    (0..n).fold(false, |held, i| {
                        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
                        let crosses = (a[1] > p[1]) != (b[1] > p[1])
                            && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                        held != crosses
                    })
                };
                // Whether a point is beyond a marked edge, which looks away
                // from the middle of the loop.
                let beyond = |p: [f64; 2]| {
                    marked.iter().any(|&i| {
                        let (a, b) = (points[(i + 3) % 4], points[i]);
                        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) < 0.0
                    })
                };
                let mut gained = 0;
                for i in 0..60 {
                    for j in 0..50 {
                        let p = [-19.63 + i as f64, -19.41 + j as f64];
                        let (was, is) = (inside(&points, p), inside(&round, p));
                        assert!(is || !was, "{marked:?}: {p:?} is lost");
                        assert!(!is || was || beyond(p), "{marked:?}: {p:?} is gained");
                        gained += (is && !was) as usize;
                    }
                }
                assert!(gained > 20, "{marked:?}: {gained}");
                // The marked edges are past the blank by 1 and 2 more.
                let far = added
                    .iter()
                    .map(|p| {
                        (-20.0 - p[0])
                            .max(p[0] - 40.0)
                            .max(-20.0 - p[1])
                            .max(p[1] - 30.0)
                    })
                    .fold(f64::MIN, f64::max);
                assert!(far > 3.0 - 1e-6, "{marked:?}: {far}");
            }
        }
    }

    #[test]
    #[ignore = "slow"]
    fn a_proposed_floor_is_cut_out_to_its_slope_and_its_rounds_with_nothing_gouged() {
        for (name, runs) in [
            ("sloped_rim", "tool T1 Endmill(dia=9)\n"),
            (
                "foot_rounds",
                "tool T1 Endmill(dia=8, corner_radius=1.5)\ntool T2 Endmill(dia=8, corner_radius=2)\n",
            ),
        ] {
            let model = Model::parse(&fixture(&format!("{name}.faces.golden.json"))).unwrap();
            let proposals = propose_from(&model, &Allowance::parse("2").unwrap());
            let mut text = format!("{}\n{runs}", proposals.text());
            let mut pocket = |floor: &str, tool: &str| {
                text.push_str(&format!(
                    "run Pocket(setup=Top, tool={tool}, floor={floor}, stepover=3, stepdown=3, chord=0.005, direction=climb, entry=helix, ramp=3, helix=2, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)\n"
                ));
            };
            pocket("Floor1", "T1");
            if name == "foot_rounds" {
                pocket("Floor3", "T2");
            }
            let project = Project::read(&text).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            let planned = project.plan().unwrap_or_else(|e| panic!("{name}: {e}"));
            let found = project.check(&planned, 0.05).unwrap();
            assert!(found.iter().all(Vec::is_empty), "{name}: {found:?}");
            let after = &planned.last().unwrap().after;
            // On the rounds the part stands and nothing more does.
            let footed = proposals.surfaces.iter().filter(|p| p.footed);
            for (p, void) in
                footed.flat_map(|p| round_points(&model, model.face(&p.faces[0]).unwrap()))
            {
                let (over, under) = (p + void * 0.06, p + -void * 0.02);
                assert!(after.distance_at(over) > 0.0, "{name}: {p:?} is left");
                assert!(after.distance_at(under) < 0.0, "{name}: {p:?} is cut");
            }
            // Over the floor, out to the model's own edge at the slope,
            // nothing stands beside the walls: no corner is left there.
            let floor = proposals.surfaces.iter().find(|p| p.name == "Floor1").unwrap();
            let shape = model.face(&floor.faces[0]).unwrap();
            let (from, edge) = shape
                .edges(0)
                .find(|(_, edge)| edge.across.as_ref() == floor.out.first())
                .unwrap();
            let into = V3::X;
            for i in 0..=40 {
                let p = from + (edge.to - from) * (0.005 + 0.99 * i as f64 / 40.0);
                let p = p + into * 0.05 + V3::Z * 0.06;
                assert!(after.distance_at(p) > 0.0, "{name}: {p:?} is left standing");
            }
        }
    }

    #[test]
    fn setups_that_have_to_share_a_work_offset_are_said_to() {
        let mut proposals =
            propose(&Model::parse(&fixture("sloped_block.faces.golden.json")).unwrap());
        let shared = "# There are more setups than work offsets";
        assert!(proposals.setups.len() <= OFFSETS && !proposals.text().contains(shared));
        let last = proposals.setups.last().unwrap().clone();
        proposals.setups.resize(OFFSETS + 1, last);
        assert!(proposals.text().contains(shared));
    }

    #[test]
    #[ignore = "slow"]
    fn each_region_past_the_blank_is_faced_with_nothing_gouged() {
        for name in ["sloped_block", "side_groove"] {
            let model = Model::parse(&fixture(&format!("{name}.faces.golden.json"))).unwrap();
            let proposals = propose_from(&model, &Allowance::parse("2").unwrap());
            let past: Vec<&Proposal> = proposals.surfaces.iter().filter(|p| p.past).collect();
            let mut text = proposals.text();
            text.push_str("\ntool T1 Endmill(dia=20)\n");
            for p in &past {
                let setup = &proposals.setups[p.setup.unwrap_or(0)].name;
                text.push_str(&format!(
                    "run Face(setup={setup}, tool=T1, on={}, stepover=14, stepdown=30, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)\n",
                    p.name
                ));
            }
            let project = Project::read(&text).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            let planned = project
                .plan()
                .unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            assert_eq!(planned.len(), past.len(), "{name}");
            let found = project.check(&planned, 0.05).unwrap();
            assert!(found.iter().all(Vec::is_empty), "{name}: {found:?}");
            // Nothing stands any more between the model and the blank.
            let after = &planned.last().unwrap().after;
            for p in spread(&proposals.stock, 13) {
                let over = past
                    .iter()
                    .map(|past| past.frame.normal.dot(p - past.frame.origin))
                    .fold(f64::MIN, f64::max);
                if over > 0.5 {
                    assert!(after.distance_at(p) > 0.0, "{name}: {p:?} is left standing");
                }
            }
        }
    }

    #[test]
    fn a_break_is_as_modelled_where_no_corner_points_away_from_the_tool() {
        let corner = |at| Corner { at, bend: None };
        let square = Outline::Loop(vec![
            corner([0.0, 0.0]),
            corner([4.0, 0.0]),
            corner([4.0, 4.0]),
            corner([0.0, 4.0]),
        ]);
        // Every corner of a square points at a tool outside it and away
        // from one inside it.
        assert!(breaks_as_modelled(&square, ToolSide::Outside, &[]));
        assert!(!breaks_as_modelled(&square, ToolSide::Inside, &[]));
        // An outline that turns inward has a corner that points the other
        // way.
        let ell = Outline::Loop(vec![
            corner([0.0, 0.0]),
            corner([4.0, 0.0]),
            corner([4.0, 2.0]),
            corner([2.0, 2.0]),
            corner([2.0, 4.0]),
            corner([0.0, 4.0]),
        ]);
        assert!(!breaks_as_modelled(&ell, ToolSide::Outside, &[]));
        assert!(!breaks_as_modelled(&ell, ToolSide::Inside, &[]));
        // Arcs that run smoothly into the sides they join make no corner.
        let arc = |at, centre| Corner {
            at,
            bend: Some(Bend { centre, ccw: true }),
        };
        let slot = Outline::Loop(vec![
            corner([0.0, 0.0]),
            arc([4.0, 0.0], [4.0, 1.0]),
            corner([4.0, 2.0]),
            arc([0.0, 2.0], [0.0, 1.0]),
        ]);
        assert!(breaks_as_modelled(&slot, ToolSide::Outside, &[]));
        assert!(breaks_as_modelled(&slot, ToolSide::Inside, &[]));
        let circle = Outline::Circle {
            centre: [0.0, 0.0],
            dia: 2.0,
        };
        assert!(breaks_as_modelled(&circle, ToolSide::Inside, &[]));
    }

    #[test]
    fn walls_state_the_break_of_their_high_end_and_the_face_above_runs_out_to_them() {
        let (_, proposals) = proposed("broken_edges.faces.golden.json");
        let with = |id: &str| -> Vec<&Proposal> {
            let has = |p: &&Proposal| p.faces.iter().any(|f| f == id);
            proposals.surfaces.iter().filter(has).collect()
        };
        let edge_of = |p: &Proposal| match p.kind {
            Kind::Extrude { edge, .. } => edge,
            _ => None,
        };

        // The block's outline: four walls and the four chamfers of their
        // top edge, whose corners point at the tool.
        let [outline] = with("F17")[..] else { panic!() };
        assert_eq!(outline.faces.len(), 8);
        assert_eq!(
            outline.kind,
            Kind::Extrude {
                low: 0.0,
                high: 20.0,
                side: ToolSide::Outside,
                edge: Some(Break::Chamfer(1.0)),
                foot: None,
            }
        );
        let Outline::Loop(corners) = &outline.outline else {
            panic!()
        };
        let at: Vec<[f64; 2]> = corners.iter().map(|c| c.at).collect();
        assert_eq!(at, [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]]);
        // The top inside those chamfers is said out to the walls, less the
        // mouth of the pocket, which the boss rises through.
        // No chamfer or round of the part is left to a comment.
        assert!(proposals.edgings.is_empty(), "{:?}", proposals.edgings);
        // The pocket's walls go round the boss and state the round of
        // their mouth; the boss is said again within the pocket's loop,
        // up to where it stands clear.
        let [pocket] = with("F24")[..] else { panic!() };
        assert_eq!(pocket.faces.len(), 16);
        assert_eq!(
            pocket.kind,
            Kind::Extrude {
                low: 0.0,
                high: 8.0,
                side: ToolSide::Inside,
                edge: Some(Break::Round(1.0)),
                foot: None,
            }
        );
        let [free, stood] = with("F31")[..] else {
            panic!()
        };
        assert_eq!(
            pocket.islands.as_slice(),
            std::slice::from_ref(&free.outline)
        );
        assert_eq!(
            (free.within.as_ref(), stood.within.as_ref()),
            (None, Some(&pocket.outline))
        );
        assert_eq!(
            (free.kind, stood.kind),
            (
                Kind::Extrude {
                    low: 8.0,
                    high: 12.0,
                    side: ToolSide::Outside,
                    edge: Some(Break::Chamfer(1.0)),
                    foot: None,
                },
                Kind::Extrude {
                    low: 0.0,
                    high: 8.0,
                    side: ToolSide::Outside,
                    edge: None,
                    foot: None,
                }
            )
        );
        let [top] = with("F1")[..] else { panic!() };
        assert!(top.beyond && top.kind == Kind::Region);
        assert_eq!(top.outline, outline.outline);
        assert_eq!(top.islands.len(), 1);

        // The boss: its wall and its chamfer, above the pocket it stands
        // in, and its top out to the wall's circle.
        let boss: Vec<&Proposal> = with("F32");
        let [boss] = boss[..] else { panic!() };
        assert_eq!(boss.faces, ["F31", "F32"]);
        assert_eq!(edge_of(boss), Some(Break::Chamfer(1.0)));
        let wall = Outline::Circle {
            centre: [24.0, 20.0],
            dia: 10.0,
        };
        assert_eq!(boss.outline, wall);
        let [cap] = with("F33")[..] else { panic!() };
        assert!(cap.beyond);
        assert_eq!(cap.outline, wall);
        assert_eq!(cap.frame.origin, P3::new(0.0, 0.0, 24.0));

        // The drilled hole ends in its point, and the other goes through.
        let [drilled] = with("F20")[..] else { panic!() };
        assert_eq!(
            drilled.kind,
            Kind::Hole {
                dia: 3.0,
                depth: 6.0,
                through: Some(false),
                walls: Some(Drilled {
                    low: -6.0,
                    point: Some(118.0),
                    edge: None
                })
            }
        );
        let text = proposals.text();
        for line in [
            "# F1, out to the walls beyond its broken edges",
            "# F17 F19 F18 F16 F3 F5 F4 F2",
            "surface Walls1 Extrude(loop=Walls1Loop, low=0, high=20, side=outside, chamfer=1)",
            "# F6 F20: a hole of dia 3, 6 deep along 0 0 -1, blind, to a point of 118 degrees",
            "surface Hole1Walls Extrude(loop=Hole1, low=-6, high=0, side=inside, point=118)",
            "surface Hole2Walls Extrude(loop=Hole2, low=-20, high=0, side=inside)",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
    }

    #[test]
    fn a_break_its_walls_cannot_state_is_a_comment_with_the_reason() {
        // The chamfer of a pocket's mouth meets in a line at each of the
        // pocket's sharp corners, where a break in the text goes round.
        let (_, proposals) = proposed("chamfer_plate.faces.golden.json");
        let apart: Vec<&Edging> = proposals
            .edgings
            .iter()
            .filter(|e| e.apart.is_some())
            .collect();
        assert_eq!(apart.len(), 4);
        for edging in apart {
            let (walls, why) = edging.apart.as_ref().unwrap();
            assert_eq!(*why, Apart::Corner, "{edging}");
            let said = proposals
                .surfaces
                .iter()
                .find(|p| &p.name == walls)
                .unwrap();
            assert!(
                matches!(
                    said.kind,
                    Kind::Extrude {
                        side: ToolSide::Inside,
                        edge: None,
                        ..
                    }
                ),
                "{edging}"
            );
            assert!(edging.to_string().ends_with(&format!(
                "; `{walls}` have a corner that points away from the tool, which a break they state would go round"
            )));
        }
        // Chamfers of two widths round one boss.
        let (_, proposals) = proposed("uneven_bevels.faces.golden.json");
        let apart: Vec<Apart> = proposals
            .edgings
            .iter()
            .filter_map(|e| e.apart.as_ref().map(|(_, why)| *why))
            .collect();
        assert_eq!(apart, [Apart::Uneven; 4]);
        assert!(proposals
            .text()
            .contains("; the edge of `Walls2` is not broken alike all the way round\n"));
        // Each of the others reads as it is written.
        let edging = |why| Edging {
            face: "F9".to_string(),
            what: Broken::Chamfer {
                size: 2.0,
                angle: 30.0,
            },
            apart: Some(("Walls1".to_string(), why)),
            between: Vec::new(),
            setup: None,
        };
        assert_eq!(
            edging(Apart::Angle).to_string(),
            "F9: a chamfer of 2 at 30 degrees; `Walls1` can state no chamfer but one at 45 degrees"
        );
        assert!(edging(Apart::LowEnd)
            .to_string()
            .ends_with("; it is at the low end of `Walls1`"));
        assert!(edging(Apart::Short)
            .to_string()
            .ends_with("; `Walls1` are not said as far as it"));
    }

    #[test]
    fn the_mouth_of_a_hole_that_goes_through_may_be_broken() {
        // Seen from the back, the chamfer of this hole is at its mouth.
        let (_, proposals) = proposed("through_chamfer_back.faces.golden.json");
        let hole = proposals
            .surfaces
            .iter()
            .find(|p| matches!(p.kind, Kind::Hole { .. }))
            .unwrap();
        assert_eq!(hole.faces, ["F7", "F2"]);
        assert_eq!(
            hole.kind,
            Kind::Hole {
                dia: 12.0,
                depth: 12.0,
                through: Some(true),
                walls: Some(Drilled {
                    low: -12.0,
                    point: None,
                    edge: Some(Break::Chamfer(1.0))
                })
            }
        );
        // The mouth is in the face the chamfer runs up to.
        assert_eq!(hole.frame.origin, P3::new(0.0, 0.0, 0.0));
        assert!(proposals.text().contains(
            "surface Hole1Walls Extrude(loop=Hole1, low=-12, high=0, side=inside, chamfer=1)\n"
        ));
        // Seen from the top it is at the far end, and a comment.
        let (_, proposals) = proposed("through_chamfer.faces.golden.json");
        let hole = proposals
            .surfaces
            .iter()
            .find(|p| matches!(p.kind, Kind::Hole { .. }))
            .unwrap();
        assert_eq!(hole.faces, ["F7"]);
        assert!(proposals.edgings.iter().any(|e| e.face == "F2"));
    }

    #[test]
    fn holes_one_run_can_drill_are_named_together() {
        let (_, proposals) = proposed("split_hole.faces.golden.json");
        let text = proposals.text();
        let line = "# Hole1 Hole2: holes of dia 4, through, the deepest 20 deep, that one `run Drill` takes with `holes=Hole1 Hole2`";
        assert!(text.lines().any(|l| l == line), "{text}");
        // One hole of a size is no group.
        let (_, proposals) = proposed("round_corners.faces.golden.json");
        assert!(!proposals.text().contains("run Drill"));
    }

    /// The tube of `drafted_tube`, its faces.json edited by `change`.
    fn tube_edited(change: impl Fn(&mut serde_json::Value)) -> (Model, Proposals) {
        let mut json: serde_json::Value =
            serde_json::from_str(&fixture("drafted_tube.faces.golden.json")).unwrap();
        for face in json["faces"].as_array_mut().unwrap() {
            for ruled in face
                .get_mut("ruled")
                .into_iter()
                .flat_map(|r| r.as_array_mut().unwrap())
            {
                change(ruled);
            }
        }
        let model = Model::parse(&json.to_string()).unwrap();
        let proposals = propose(&model);
        (model, proposals)
    }

    #[test]
    fn walls_that_lean_between_two_flat_loops_are_ruled_between_them() {
        let (model, proposals) = proposed("drafted_tube.faces.golden.json");
        let ruled: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| matches!(p.kind, Kind::Ruled { .. }))
            .collect();
        let ids = |from: usize, to: usize| -> BTreeSet<String> {
            (from..=to)
                .filter(|&f| f != 2 && f != 4)
                .map(|f| format!("F{f}"))
                .collect()
        };
        let [outside, inside] = ruled.as_slice() else {
            panic!("{ruled:?}")
        };
        assert_eq!(
            outside.kind,
            Kind::Ruled {
                side: ToolSide::Outside
            }
        );
        assert_eq!(
            inside.kind,
            Kind::Ruled {
                side: ToolSide::Inside
            }
        );
        assert_eq!(
            outside.faces.iter().cloned().collect::<BTreeSet<_>>(),
            ids(1, 10)
        );
        assert_eq!(
            inside.faces.iter().cloned().collect::<BTreeSet<_>>(),
            ids(11, 18)
        );
        // The comment names the faces in the loop's order, from its first
        // corner, and says how near the model lies.
        let text = proposals.text();
        assert!(
            text.contains(
                "# F5 F1 F3 F7 F9 F10 F8 F6, ruled from F2 to F4, to within 0.0001: they lean, \
                 and no setup proposed here turns the tool along their rulings"
            ),
            "{text}"
        );
        // They are cut in no setup, and the rounds of their corners are in
        // their loops: no line says them, and no other surface.
        for p in &ruled {
            assert_eq!(p.setup, None);
            assert_eq!(p.frame.normal, V3::Z);
            let high = p.ruled.as_ref().unwrap();
            assert_eq!(high.between, ["F2".to_string(), "F4".to_string()]);
            assert!((high.frame.origin.z - 10.0).abs() < 1e-12);
            let Outline::Loop(corners) = &p.outline else {
                panic!()
            };
            assert_eq!(corners.iter().filter(|c| c.bend.is_some()).count(), 5);
        }
        assert!(proposals.edgings.is_empty(), "{:?}", proposals.edgings);
        let listed: Vec<&String> = proposals.unsaid.iter().flat_map(|u| &u.faces).collect();
        assert_eq!(listed, ["F2", "F4"], "{:?}", proposals.unsaid);
        // Read back, the walls go through every point the model gives of
        // their faces' boundaries, as near as the model's faces lie to
        // them and the text is written.
        let project = Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        for p in &ruled {
            let read = project.surfaces.iter().find(|s| s.name == p.name).unwrap();
            let walls = read.ruled().unwrap();
            assert!((walls.height() - 10.0).abs() < 1e-12);
            let off = p.ruled.as_ref().unwrap().off;
            for id in &p.faces {
                for point in points_of(model.face(id).unwrap(), 0) {
                    let d = read.distance_tool_side(point);
                    assert!(
                        d.abs() < off + 1e-4,
                        "{}: {id} {point:?} is {d} off",
                        p.name
                    );
                }
            }
        }
        // The tube is what is left between them, its front wall leaning
        // in as it rises, outside and in.
        let at = |y: f64, z: f64| project.finished(P3::new(0.0, y, z));
        assert!(at(0.0, 5.0) > 3.0);
        assert!(at(-7.0, 5.0) < -0.5);
        assert!(
            at(-7.6, 0.5) < 0.0 && at(-7.6, 9.9) > 0.0,
            "{} {}",
            at(-7.6, 0.5),
            at(-7.6, 9.9)
        );
        assert!(
            at(-5.8, 0.5) > 0.0 && at(-5.8, 9.9) < 0.0,
            "{} {}",
            at(-5.8, 0.5),
            at(-5.8, 9.9)
        );
    }

    #[test]
    fn walls_that_lean_but_are_not_ruled_closely_enough_are_listed_with_how_near() {
        // The faces lie farther from the walls than the sidecar allows.
        let (_, proposals) = tube_edited(|ruled| ruled["off"] = 0.0213.into());
        assert!(!proposals.text().contains("Ruled("));
        let [outside, inside] = proposals
            .unsaid
            .iter()
            .filter(|u| u.faces.len() == 8)
            .collect::<Vec<_>>()[..]
        else {
            panic!("{:?}", proposals.unsaid)
        };
        assert_eq!(
            outside.why,
            Why::NotRuled {
                drawn: true,
                by: 0.0213,
                within: 0.01
            }
        );
        assert!(inside.faces.contains(&"F11".to_string()));
        assert_eq!(
            outside.to_string(),
            "F6 F8 F10 F9 F7 F3 F1 F5: these faces lean between two flat loops, and are walls ruled between them only to within 0.0213, more than 0.01"
        );
        // Their edges are no lines and arcs as near as that.
        let (_, proposals) = tube_edited(|ruled| {
            let map = ruled.as_object_mut().unwrap();
            for field in ["trace", "far", "off", "clear"] {
                map.remove(field);
            }
            map.insert("fit".to_string(), 0.05.into());
        });
        let said: Vec<String> = proposals.unsaid.iter().map(|u| u.to_string()).collect();
        assert!(
            said.iter().any(|u| u.ends_with(
                "these faces lean between two flat loops, and their edges are lines and arcs only to within 0.05, more than 0.01"
            )),
            "{said:?}"
        );
        // Walls with the part on the tool's side are not said, and their
        // faces are read as they would be without them.
        let (_, proposals) = tube_edited(|ruled| ruled["clear"] = false.into());
        assert!(!proposals.text().contains("Ruled("));
        let curved = proposals
            .unsaid
            .iter()
            .filter(|u| matches!(u.why, Why::Curved(_)))
            .count();
        assert_eq!(curved, 16, "{:?}", proposals.unsaid);
    }

    #[test]
    fn what_the_text_notes_above_a_statement_is_read_with_it_and_its_holes_have_facts() {
        for (name, _, proposals) in carried() {
            let text = proposals.text();
            let project = Project::read(&text).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"));
            let lines: Vec<&str> = text.lines().collect();
            let noted = |at: usize| lines[at].trim_start().starts_with('#');
            // Each comment line whose run of comment lines ends right
            // above a statement belongs to that statement.
            let firsts: Vec<usize> = project.statements.iter().map(|s| s.first).collect();
            let kept = (0..lines.len())
                .filter(|&at| noted(at))
                .filter(|&at| {
                    let end = (at..lines.len()).find(|&below| !noted(below));
                    end.is_some_and(|end| firsts.contains(&(end + 1)))
                })
                .count();
            let read: usize = project.comments.iter().map(Vec::len).sum();
            assert_eq!(read, kept, "{name}");
            assert!(kept > 0, "{name}");
            for (at, surface) in project.surfaces.iter().enumerate() {
                let facts = project.surface_facts(at, None).expect("a surface");
                assert_eq!(facts.walls.is_none(), surface.region().is_some(), "{name}");
            }
            for (at, curve) in project.curves.iter().enumerate() {
                let Some((_, dia)) = curve.circle() else {
                    continue;
                };
                let facts = project.hole_facts(at, None).expect("a hole");
                assert_eq!(facts.dia, dia, "{name}: {}", curve.name);
                if let Some(walls) = facts.walls {
                    assert_eq!(project.surfaces[walls].curve, at, "{name}");
                }
            }
        }
    }

    #[test]
    fn a_hole_through_the_model_goes_through_whatever_blank_is_left_under_it() {
        use bedev_project::Bottom;
        let bottoms = |allowance: &str| {
            let (model, _) = proposed("drilled_plate.faces.golden.json");
            let allowance = Allowance::parse(allowance).unwrap();
            let text = propose_from(&model, &allowance).text();
            let project = Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
            let holes = (0..project.curves.len()).filter(|&c| project.curves[c].circle().is_some());
            let bottoms: Vec<(String, Option<Bottom>)> = holes
                .map(|c| {
                    let facts = project.hole_facts(c, None).unwrap();
                    (project.curves[c].name.clone(), facts.bottom)
                })
                .collect();
            bottoms
        };
        // The hole through the plate, the one that stops with a drill's
        // point, and the round walls that stop flat.
        let plain = bottoms("0");
        let said: Vec<(&str, Option<Bottom>)> =
            plain.iter().map(|(name, b)| (name.as_str(), *b)).collect();
        assert!(
            said.contains(&("Hole1", Some(Bottom::Through))),
            "{plain:?}"
        );
        assert!(
            said.contains(&("Walls2Loop", Some(Bottom::Flat))),
            "{plain:?}"
        );
        let pointed = said
            .iter()
            .filter(|(_, b)| matches!(b, Some(Bottom::Point(_))));
        assert_eq!(pointed.count(), 1, "{plain:?}");
        for allowance in ["2,bottom=5", "2", "bottom=5"] {
            assert_eq!(bottoms(allowance), plain, "{allowance}");
        }
    }
}
