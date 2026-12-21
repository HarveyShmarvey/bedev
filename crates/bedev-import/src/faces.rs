//! The sidecar's `faces.json`, as `sidecar/CONTRACT.md` defines it: the
//! box that bounds the imported solid and, for each of its faces, the
//! surface it lies on, the directions it lies open from and its boundary;
//! for a flat face the walls its loops make.
//!
//! The faces are the report's, in the report's order under the report's
//! ids. Reading checks that every face a line refers to is there.

use crate::report::{Surface, Up};
use bedev_math::{P3, V3};
use bedev_surface::{Break, ToolSide};
use serde_json::{Map, Value};
use std::fmt;

/// The schema name every `faces.json` carries.
pub const FACES_SCHEMA: &str = "bedev-model-faces";
/// The schema version this reader understands.
pub const FACES_VERSION: i64 = 2;

/// The kind of curve under an edge, as the kernel names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Curve {
    Line,
    Circle,
    /// A kind this reader has no name for.
    Other(String),
}

impl Curve {
    /// The kernel's word for the kind.
    pub fn word(&self) -> &str {
        match self {
            Curve::Line => "line",
            Curve::Circle => "circle",
            Curve::Other(word) => word,
        }
    }
}

/// What a circular edge lies on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    /// The circle's centre.
    pub centre: P3,
    /// The point midway along the edge, which says which way round the
    /// centre it goes. On a whole circle it lies opposite the edge's end.
    pub mid: P3,
}

/// One edge of a face's boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub curve: Curve,
    /// Where the edge ends, which is where the next one starts.
    pub to: P3,
    /// The id of the face on the other side of the edge.
    pub across: Option<String>,
    /// Present when the edge is an arc of a circle.
    pub arc: Option<Arc>,
}

/// A face that breaks the edge between a flat face and a wall that
/// descends from it: a chamfer or a round.
#[derive(Clone, Debug, PartialEq)]
pub struct Breaking {
    /// The id of the face that is the break.
    pub face: String,
    /// The id of the wall beyond it.
    pub wall: String,
    /// Whether it is a round, and not a chamfer.
    pub round: bool,
    /// How far below the flat face's plane the wall begins.
    pub down: f64,
    /// How far beyond the flat face's edge the wall stands.
    pub across: f64,
}

/// The loop that walls with the tool outside them stand in.
#[derive(Clone, Debug, PartialEq)]
pub struct Within {
    /// The loop, as edges.
    pub edges: Vec<Edge>,
    /// The height above the face's plane, along its normal, up to which
    /// the space between that loop and the walls holds none of the part.
    pub high: f64,
}

/// The rounds between a flat face and walls that rise from them.
#[derive(Clone, Debug, PartialEq)]
pub struct Foot {
    /// The one radius they all have.
    pub radius: f64,
    /// The ids of the faces that are the rounds.
    pub faces: Vec<String>,
}

/// The walls one loop of a flat face makes: the faces across its edges,
/// when each is flat and square to the face or round about a line along
/// its normal, and all lie to one side of it. Or the walls that stand
/// beyond the breaks of the loop's edges, which descend from the face. Or
/// the walls that rise from rounds along the loop's edges.
#[derive(Clone, Debug, PartialEq)]
pub struct Walls {
    /// Which of the face's loops, from zero.
    pub of_loop: usize,
    /// The ids of the wall faces, in the loop's order.
    pub faces: Vec<String>,
    /// How far the walls run whole from the face's plane along its normal.
    /// Negative for walls that descend from it.
    pub height: f64,
    /// The side of the walls that is not the part's material.
    pub side: ToolSide,
    /// Whether that side, between the walls' two ends, holds none of the
    /// part.
    pub clear: bool,
    /// Where the part stands on that side: the least height above the
    /// face's plane, along its normal, from which that side holds none of
    /// the part as far as the walls' end the normal points to. `None`
    /// when the side is clear, and when no part of it is.
    pub clear_above: Option<f64>,
    /// For walls beyond the breaks or the rounds of a loop's edges: the
    /// loop the walls make in the face's plane. `None` for walls across
    /// the loop's own edges, whose loop is the face's. With `foot`, an edge
    /// of it has a face across it where the flat face runs out through a
    /// plane the whole model lies behind, and no other edge has.
    pub trace: Option<Vec<Edge>>,
    /// For walls that rise from rounds all the way round the loop: the
    /// rounds. What is said of the side that is not the part's material is
    /// then said from their radius above the face's plane up.
    pub foot: Option<Foot>,
    /// The faces that break the edge between the face and these walls.
    pub breaks: Vec<Breaking>,
    /// The one break every edge of the walls has, where they all have the
    /// same: a chamfer at 45 degrees of one width, or a round of one
    /// radius.
    pub broken: Option<Break>,
    /// The edges of `trace`, by their places, that have no such break and
    /// along which it would take none of the part.
    pub nothing_along: Vec<usize>,
    /// The faces the walls' loop is closed along that are no walls of it.
    pub closed: Vec<String>,
    /// The loops the part stands on inside walls with the tool inside
    /// them, when the space inside the walls and outside those loops
    /// holds none of the part.
    pub less: Vec<Vec<Edge>>,
    /// The loop that walls with the tool outside them stand in.
    pub within: Option<Within>,
}

/// The two loops of walls that lean, each piece drawn as a line or an arc,
/// and how near the model's faces lie to the walls ruled between them.
#[derive(Clone, Debug, PartialEq)]
pub struct RuledLoops {
    /// The loop in the face's own plane, an edge for each face of the
    /// walls, with that face across it.
    pub trace: Vec<Edge>,
    /// The loop in the other face's plane, its edges paired with
    /// `trace`'s in the same order.
    pub far: Vec<Edge>,
    /// The farthest any point of the walls' faces lies from the walls
    /// ruled between the two loops.
    pub off: f64,
    /// Whether the side of the walls that is not the part's material,
    /// between the two planes, holds none of the part. `None` when `off`
    /// is more than the tolerance and it is not asked.
    pub clear: Option<bool>,
}

/// Walls that lean between a loop of a flat face and a loop of another
/// flat face in a parallel plane: each edge of the loop has across it a
/// face that runs to an edge of the other loop.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaning {
    /// Which of the face's loops, from zero.
    pub of_loop: usize,
    /// The ids of the wall faces, in the loop's order.
    pub faces: Vec<String>,
    /// How far the other loop's plane is from the face's along its normal,
    /// negative behind it.
    pub height: f64,
    /// The side of the walls that is not the part's material.
    pub side: ToolSide,
    /// The id of the other flat face, and which of its loops.
    pub to: String,
    pub to_loop: usize,
    /// The farthest any edge of the loops lies from the line or the arc it
    /// is drawn as, both edges of a face drawn as one kind.
    pub fit: f64,
    /// The most `fit` and `RuledLoops::off` may be for the faces to be the
    /// walls ruled between the two loops.
    pub tolerance: f64,
    /// Present when `fit` is within the tolerance.
    pub drawn: Option<RuledLoops>,
}

/// What `faces.json` says of a flat face.
#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    /// The unit normal that points out of the material.
    pub normal: V3,
    /// Whether the part's own material stands somewhere over the face,
    /// along that normal.
    pub covered: bool,
    /// Whether the face leans along none of the model's axes and the whole
    /// solid lies behind its plane.
    pub outermost: bool,
    /// The walls its loops make, and then the walls that stand beyond the
    /// breaks of its loops' edges.
    pub walls: Vec<Walls>,
    /// The face's outer loop carried out to the walls beyond its breaks,
    /// when the part stands over none of what that adds.
    pub beyond: Option<Vec<Edge>>,
    /// The loops inside the face, from one, that the part stands over
    /// and not on: something rises through the mouth of a pocket.
    pub over: Vec<usize>,
    /// The walls that lean between its loops and loops of other flat
    /// faces.
    pub ruled: Vec<Leaning>,
}

/// What a face that goes round a line goes round it as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum About {
    Cylinder {
        radius: f64,
    },
    /// `half_angle` is the angle between the face and its axis, degrees.
    Cone {
        half_angle: f64,
    },
    /// A ring of radius `major` about the axis, `minor` thick.
    Torus {
        major: f64,
        minor: f64,
    },
}

/// What `faces.json` says of a face that goes round a line: a cylinder, a
/// cone or a torus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    /// A point of the axis: the one nearest the origin, or a torus's
    /// centre.
    pub at: P3,
    /// The axis's direction, of unit length.
    pub along: V3,
    /// Whether the material is on the face's inner side: inside a
    /// cylinder or a cone, inside a torus's tube.
    pub convex: bool,
    /// How far along the axis from `at` the face's boundary runs: its
    /// least and greatest heights.
    pub span: [f64; 2],
    pub about: About,
    /// For a cylinder that rounds the edge between two flat faces whose
    /// planes the whole solid lies behind, one of them leaning: whether
    /// the corner between the two planes, outside the cylinder, holds none
    /// of the solid along the whole of the axis. False for any other face.
    pub runs_out: bool,
}

/// One face of the imported solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// `F1`, `F2` and so on: the report's id for the same face.
    pub id: String,
    pub surface: Surface,
    /// The directions the face lies open from, each named as the axis of
    /// the model that points along it: from points spread over the face,
    /// a line along the direction meets none of the part.
    pub open: Vec<Up>,
    /// The face's boundary, the outer loop first.
    pub loops: Vec<Vec<Edge>>,
    /// Present when the face is flat.
    pub flat: Option<Flat>,
    /// Present when the face is a cylinder, a cone or a torus.
    pub round: Option<Round>,
}

impl Shape {
    /// The edges of one loop, each with the point it starts at.
    pub fn edges(&self, of_loop: usize) -> impl Iterator<Item = (P3, &Edge)> {
        let edges = &self.loops[of_loop];
        let n = edges.len();
        (0..n).map(move |i| (edges[(i + n - 1) % n].to, &edges[i]))
    }
}

/// The imported solid's faces, in the frame the import's setup leaves it
/// in. Lengths are millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// The name of the STEP file, without its folder.
    pub source: String,
    /// The low corner of the box that bounds the solid.
    pub min: P3,
    /// The high corner of that box.
    pub max: P3,
    pub faces: Vec<Shape>,
}

/// Why text is not a `faces.json` this reader accepts.
#[derive(Clone, Debug, PartialEq)]
pub enum ModelError {
    /// The text is not JSON, or its top level is not an object.
    NotJson(String),
    /// A field is absent or is not the type the contract gives it. `face`
    /// is the position of the face entry, from zero, when the field is one
    /// of a face's.
    Field {
        face: Option<usize>,
        field: &'static str,
    },
    /// The schema name is not `FACES_SCHEMA`.
    Schema(String),
    /// The schema version is not `FACES_VERSION`.
    Version(i64),
    /// The units are not millimetres.
    Units(String),
    /// A face's id is not `F` and its position from one.
    FaceId { position: usize, found: String },
    /// A flat face has no loop, or a loop with no edge.
    NoBoundary { face: String },
    /// A face names a face, or a loop of its own, that is not there.
    Dangling { face: String, reference: String },
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ModelError::*;
        match self {
            NotJson(e) => write!(f, "faces.json is not a JSON object: {e}"),
            Field { face: None, field } => write!(f, "faces.json has no usable `{field}`"),
            Field {
                face: Some(i),
                field,
            } => write!(f, "face entry {i} of faces.json has no usable `{field}`"),
            Schema(found) => write!(f, "faces.json's schema is `{found}`, not `{FACES_SCHEMA}`"),
            Version(found) => write!(f, "faces.json is version {found}, not {FACES_VERSION}"),
            Units(found) => write!(f, "faces.json's units are `{found}`, not `mm`"),
            FaceId { position, found } => write!(
                f,
                "face entry {position} of faces.json is `{found}`, not `F{}`",
                position + 1
            ),
            NoBoundary { face } => write!(f, "flat face {face} has a boundary with nothing in it"),
            Dangling { face, reference } => write!(
                f,
                "face {face} refers to `{reference}`, which faces.json does not hold"
            ),
        }
    }
}

impl std::error::Error for ModelError {}

/// Reads the fields of one JSON object, saying where it sits when one is
/// missing.
struct Entry<'a> {
    map: &'a Map<String, Value>,
    face: Option<usize>,
}

impl<'a> Entry<'a> {
    fn of(value: &'a Value, face: Option<usize>, field: &'static str) -> Result<Self, ModelError> {
        match value.as_object() {
            Some(map) => Ok(Entry { map, face }),
            None => Err(ModelError::Field { face, field }),
        }
    }

    fn missing(&self, field: &'static str) -> ModelError {
        ModelError::Field {
            face: self.face,
            field,
        }
    }

    fn get(&self, field: &'static str) -> Result<&'a Value, ModelError> {
        self.map.get(field).ok_or(self.missing(field))
    }

    fn text(&self, field: &'static str) -> Result<&'a str, ModelError> {
        self.get(field)?.as_str().ok_or(self.missing(field))
    }

    fn list(&self, field: &'static str) -> Result<&'a Vec<Value>, ModelError> {
        self.get(field)?.as_array().ok_or(self.missing(field))
    }

    fn flag(&self, field: &'static str) -> Result<bool, ModelError> {
        self.get(field)?.as_bool().ok_or(self.missing(field))
    }

    fn number(&self, field: &'static str) -> Result<f64, ModelError> {
        self.get(field)?.as_f64().ok_or(self.missing(field))
    }

    fn triple(&self, field: &'static str) -> Result<[f64; 3], ModelError> {
        let found: Option<Vec<f64>> = self.list(field)?.iter().map(Value::as_f64).collect();
        found
            .and_then(|v| <[f64; 3]>::try_from(v).ok())
            .ok_or(self.missing(field))
    }

    fn point(&self, field: &'static str) -> Result<P3, ModelError> {
        let [x, y, z] = self.triple(field)?;
        Ok(P3::new(x, y, z))
    }

    /// A direction, which must have a length to be one.
    fn direction(&self, field: &'static str) -> Result<V3, ModelError> {
        let [x, y, z] = self.triple(field)?;
        V3::new(x, y, z).unit().ok_or(self.missing(field))
    }
}

impl Model {
    /// Read the text of a `faces.json` and check what it refers to.
    pub fn parse(text: &str) -> Result<Model, ModelError> {
        let json: Value =
            serde_json::from_str(text).map_err(|e| ModelError::NotJson(e.to_string()))?;
        let top = Entry {
            map: json
                .as_object()
                .ok_or(ModelError::NotJson("the top level is not an object".into()))?,
            face: None,
        };
        let schema = top.text("schema")?;
        if schema != FACES_SCHEMA {
            return Err(ModelError::Schema(schema.to_string()));
        }
        let version = top.get("version")?.as_i64().ok_or(top.missing("version"))?;
        if version != FACES_VERSION {
            return Err(ModelError::Version(version));
        }
        let units = top.text("units")?;
        if units != "mm" {
            return Err(ModelError::Units(units.to_string()));
        }
        let bounds = Entry::of(top.get("box")?, None, "box")?;
        let faces = top
            .list("faces")?
            .iter()
            .enumerate()
            .map(|(position, entry)| shape(position, entry))
            .collect::<Result<Vec<Shape>, ModelError>>()?;
        let model = Model {
            source: top.text("source")?.to_string(),
            min: bounds.point("min")?,
            max: bounds.point("max")?,
            faces,
        };
        model.check_refs()?;
        Ok(model)
    }

    /// The face with this id.
    pub fn face(&self, id: &str) -> Option<&Shape> {
        let number: usize = id.strip_prefix('F')?.parse().ok()?;
        self.faces.get(number.checked_sub(1)?)
    }

    /// Every face and loop a face names is there.
    fn check_refs(&self) -> Result<(), ModelError> {
        for shape in &self.faces {
            let dangling = |reference: &str| ModelError::Dangling {
                face: shape.id.clone(),
                reference: reference.to_string(),
            };
            let walls = shape.flat.iter().flat_map(|flat| &flat.walls);
            let traces = walls.clone().flat_map(|walls| {
                let within = walls.within.iter().flat_map(|within| &within.edges);
                walls.trace.iter().flatten().chain(within)
            });
            let named = shape
                .loops
                .iter()
                .flatten()
                .chain(traces)
                .filter_map(|edge| edge.across.as_ref())
                .chain(
                    walls
                        .clone()
                        .filter_map(|walls| walls.foot.as_ref())
                        .flat_map(|foot| &foot.faces),
                )
                .chain(walls.clone().flat_map(|walls| &walls.faces))
                .chain(walls.clone().flat_map(|walls| &walls.closed))
                .chain(
                    walls
                        .clone()
                        .flat_map(|walls| &walls.breaks)
                        .flat_map(|b| [&b.face, &b.wall]),
                );
            for id in named {
                if self.face(id).is_none() {
                    return Err(dangling(id));
                }
            }
            for walls in walls {
                if walls.of_loop >= shape.loops.len() {
                    return Err(dangling(&format!("loop {}", walls.of_loop)));
                }
            }
            for leaning in shape.flat.iter().flat_map(|flat| &flat.ruled) {
                if leaning.of_loop >= shape.loops.len() {
                    return Err(dangling(&format!("loop {}", leaning.of_loop)));
                }
                let Some(other) = self.face(&leaning.to) else {
                    return Err(dangling(&leaning.to));
                };
                if other.flat.is_none() || leaning.to_loop >= other.loops.len() {
                    let at = format!("loop {} of {}", leaning.to_loop, leaning.to);
                    return Err(dangling(&at));
                }
                let drawn = leaning
                    .drawn
                    .iter()
                    .flat_map(|d| d.trace.iter().chain(&d.far));
                let named = leaning
                    .faces
                    .iter()
                    .chain(drawn.filter_map(|edge| edge.across.as_ref()));
                for id in named {
                    if self.face(id).is_none() {
                        return Err(dangling(id));
                    }
                }
            }
            for &of_loop in shape.flat.iter().flat_map(|flat| &flat.over) {
                if of_loop == 0 || of_loop >= shape.loops.len() {
                    return Err(dangling(&format!("loop {of_loop}")));
                }
            }
        }
        Ok(())
    }
}

fn shape(position: usize, entry: &Value) -> Result<Shape, ModelError> {
    let at = Some(position);
    let entry = Entry::of(entry, at, "id")?;
    let id = entry.text("id")?.to_string();
    if id != format!("F{}", position + 1) {
        return Err(ModelError::FaceId {
            position,
            found: id,
        });
    }
    let surface = Surface::from_word(entry.text("surface")?);
    let mut loops = Vec::new();
    for edges in entry.list("loops")? {
        let edges = edges.as_array().ok_or(entry.missing("loops"))?;
        let read: Result<Vec<Edge>, ModelError> = edges.iter().map(|e| edge(e, at)).collect();
        loops.push(read?);
    }
    if loops.is_empty() || loops.iter().any(Vec::is_empty) {
        return Err(ModelError::NoBoundary { face: id });
    }
    let open: Option<Vec<Up>> = entry
        .list("open")?
        .iter()
        .map(|word| word.as_str().and_then(Up::from_word))
        .collect();
    let flat = if surface == Surface::Plane {
        let mut found = Vec::new();
        for field in ["walls", "walls_beyond"] {
            if entry.map.contains_key(field) {
                for w in entry.list(field)? {
                    found.push(walls(w, at, field)?);
                }
            }
        }
        let beyond = match entry.map.get("loop_beyond") {
            None => None,
            Some(value) => Some(edges(value, at, "loop_beyond")?),
        };
        let over = match entry.map.get("over") {
            None => Vec::new(),
            Some(_) => {
                let loops: Option<Vec<usize>> = entry
                    .list("over")?
                    .iter()
                    .map(|k| k.as_u64().map(|k| k as usize))
                    .collect();
                loops.ok_or(entry.missing("over"))?
            }
        };
        let mut ruled = Vec::new();
        if entry.map.contains_key("ruled") {
            for value in entry.list("ruled")? {
                ruled.push(leaning(value, at)?);
            }
        }
        Some(Flat {
            normal: entry.direction("normal")?,
            covered: entry.flag("covered")?,
            outermost: match entry.map.get("outermost") {
                None => false,
                Some(_) => entry.flag("outermost")?,
            },
            walls: found,
            beyond,
            over,
            ruled,
        })
    } else {
        None
    };
    let about = match surface {
        Surface::Cylinder => Some(About::Cylinder {
            radius: entry.number("radius")?,
        }),
        Surface::Cone => Some(About::Cone {
            half_angle: entry.number("half_angle")?,
        }),
        Surface::Torus => Some(About::Torus {
            major: entry.number("major")?,
            minor: entry.number("minor")?,
        }),
        _ => None,
    };
    let round = match about {
        None => None,
        Some(about) => {
            let span: Option<Vec<f64>> = entry.list("span")?.iter().map(Value::as_f64).collect();
            let span = span.and_then(|v| <[f64; 2]>::try_from(v).ok());
            Some(Round {
                at: entry.point("at")?,
                along: entry.direction("along")?,
                convex: entry.flag("convex")?,
                span: span.ok_or(entry.missing("span"))?,
                about,
                runs_out: match entry.map.get("runs_out") {
                    None => false,
                    Some(_) => entry.flag("runs_out")?,
                },
            })
        }
    };
    Ok(Shape {
        id,
        surface,
        open: open.ok_or(entry.missing("open"))?,
        loops,
        flat,
        round,
    })
}

fn edge(value: &Value, face: Option<usize>) -> Result<Edge, ModelError> {
    let entry = Entry::of(value, face, "loops")?;
    let curve = match entry.text("curve")? {
        "line" => Curve::Line,
        "circle" => Curve::Circle,
        other => Curve::Other(other.to_string()),
    };
    let across = match entry.map.get("across") {
        None => None,
        Some(_) => Some(entry.text("across")?.to_string()),
    };
    let arc = if curve == Curve::Circle {
        Some(Arc {
            centre: entry.point("centre")?,
            mid: entry.point("mid")?,
        })
    } else {
        None
    };
    Ok(Edge {
        curve,
        to: entry.point("to")?,
        across,
        arc,
    })
}

/// A loop written as its edges, which must be at least one.
fn edges(value: &Value, face: Option<usize>, field: &'static str) -> Result<Vec<Edge>, ModelError> {
    let missing = ModelError::Field { face, field };
    let list = value.as_array().ok_or(missing.clone())?;
    if list.is_empty() {
        return Err(missing);
    }
    list.iter().map(|e| edge(e, face)).collect()
}

fn walls(value: &Value, face: Option<usize>, field: &'static str) -> Result<Walls, ModelError> {
    let entry = Entry::of(value, face, field)?;
    let faces: Option<Vec<String>> = entry
        .list("faces")?
        .iter()
        .map(|id| id.as_str().map(str::to_string))
        .collect();
    let side = side_of(&entry)?;
    let of_loop = entry.get("loop")?.as_u64().ok_or(entry.missing("loop"))?;
    let clear_above = match entry.map.get("clear_above") {
        None => None,
        Some(_) => Some(entry.number("clear_above")?),
    };
    let trace = match (field, entry.map.get("trace")) {
        ("walls_beyond", None) => return Err(entry.missing("trace")),
        (_, None) => None,
        (_, Some(value)) => Some(edges(value, face, "trace")?),
    };
    let mut breaks = Vec::new();
    if entry.map.contains_key("breaks") {
        for value in entry.list("breaks")? {
            let b = Entry::of(value, face, "breaks")?;
            breaks.push(Breaking {
                face: b.text("face")?.to_string(),
                wall: b.text("wall")?.to_string(),
                round: kind_is_round(&b)?,
                down: b.number("down")?,
                across: b.number("across")?,
            });
        }
    }
    let mut nothing_along = Vec::new();
    let broken = match entry.map.get("break") {
        None => None,
        Some(value) => {
            let b = Entry::of(value, face, "break")?;
            if b.map.contains_key("nothing_along") {
                let count = trace.as_ref().map_or(0, Vec::len);
                for at in b.list("nothing_along")? {
                    let at = at.as_u64().and_then(|at| usize::try_from(at).ok());
                    nothing_along.push(
                        at.filter(|&at| at < count)
                            .ok_or(b.missing("nothing_along"))?,
                    );
                }
            }
            let size = b.number("size")?;
            Some(match kind_is_round(&b)? {
                true => Break::Round(size),
                false => Break::Chamfer(size),
            })
        }
    };
    let closed = match entry.map.get("closed") {
        None => Vec::new(),
        Some(_) => {
            let ids: Option<Vec<String>> = entry
                .list("closed")?
                .iter()
                .map(|id| id.as_str().map(str::to_string))
                .collect();
            ids.ok_or(entry.missing("closed"))?
        }
    };
    let foot = match entry.map.get("foot") {
        None => None,
        Some(value) => {
            let f = Entry::of(value, face, "foot")?;
            let ids: Option<Vec<String>> = f
                .list("faces")?
                .iter()
                .map(|id| id.as_str().map(str::to_string))
                .collect();
            Some(Foot {
                radius: f.number("radius")?,
                faces: ids.ok_or(f.missing("faces"))?,
            })
        }
    };
    let mut less = Vec::new();
    if entry.map.contains_key("less") {
        for value in entry.list("less")? {
            less.push(edges(value, face, "less")?);
        }
    }
    let within = match entry.map.get("within") {
        None => None,
        Some(value) => {
            let w = Entry::of(value, face, "within")?;
            Some(Within {
                edges: edges(w.get("loop")?, face, "within")?,
                high: w.number("high")?,
            })
        }
    };
    Ok(Walls {
        of_loop: of_loop as usize,
        faces: faces.ok_or(entry.missing("faces"))?,
        height: entry.number("height")?,
        side,
        clear: entry.flag("clear")?,
        clear_above,
        trace,
        foot,
        breaks,
        broken,
        nothing_along,
        closed,
        less,
        within,
    })
}

/// The side of walls that is not the part's material.
fn side_of(entry: &Entry) -> Result<ToolSide, ModelError> {
    match entry.text("side")? {
        "inside" => Ok(ToolSide::Inside),
        "outside" => Ok(ToolSide::Outside),
        _ => Err(entry.missing("side")),
    }
}

fn leaning(value: &Value, face: Option<usize>) -> Result<Leaning, ModelError> {
    let entry = Entry::of(value, face, "ruled")?;
    let faces: Option<Vec<String>> = entry
        .list("faces")?
        .iter()
        .map(|id| id.as_str().map(str::to_string))
        .collect();
    let to = Entry::of(entry.get("to")?, face, "to")?;
    let index = |e: &Entry, field| -> Result<usize, ModelError> {
        let at = e.get(field)?.as_u64().and_then(|k| usize::try_from(k).ok());
        at.ok_or(e.missing(field))
    };
    let drawn = match entry.map.get("trace") {
        None => None,
        Some(value) => Some(RuledLoops {
            trace: edges(value, face, "trace")?,
            far: edges(entry.get("far")?, face, "far")?,
            off: entry.number("off")?,
            clear: match entry.map.get("clear") {
                None => None,
                Some(_) => Some(entry.flag("clear")?),
            },
        }),
    };
    if let Some(d) = &drawn {
        if d.trace.len() != d.far.len() {
            return Err(entry.missing("far"));
        }
    }
    Ok(Leaning {
        of_loop: index(&entry, "loop")?,
        faces: faces.ok_or(entry.missing("faces"))?,
        height: entry.number("height")?,
        side: side_of(&entry)?,
        to: to.text("face")?.to_string(),
        to_loop: index(&to, "loop")?,
        fit: entry.number("fit")?,
        tolerance: entry.number("tolerance")?,
        drawn,
    })
}

/// Whether an entry's `kind` says a round: `round`, and not `chamfer`.
fn kind_is_round(entry: &Entry) -> Result<bool, ModelError> {
    match entry.text("kind")? {
        "round" => Ok(true),
        "chamfer" => Ok(false),
        _ => Err(entry.missing("kind")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fixture, fixtures_named};
    use crate::Report;

    const SMALL: &str = r#"{
     "schema": "bedev-model-faces", "version": 2, "source": "a.step", "units": "mm",
     "box": {"min": [0.0, 0.0, 0.0], "max": [4.0, 3.0, 2.0]},
     "faces": [
      {"id": "F1", "surface": "plane", "normal": [0.0, 0.0, 1.0], "covered": false,
       "open": ["z+"],
       "walls": [{"loop": 0, "faces": ["F2"], "height": -2.0, "side": "outside",
                  "clear": false, "clear_above": -1.0}],
       "loops": [[
        {"curve": "line", "to": [4.0, 0.0, 2.0], "across": "F2"},
        {"curve": "circle", "to": [0.0, 0.0, 2.0],
         "centre": [2.0, 0.0, 2.0], "mid": [2.0, 2.0, 2.0]}
       ]]},
      {"id": "F2", "surface": "cylinder", "open": ["x+", "z-"],
       "at": [2.0, 0.0, 0.0], "along": [0.0, 0.0, 1.0], "radius": 2.0,
       "convex": true, "span": [0.0, 2.0],
       "loops": [[{"curve": "ellipse", "to": [4.0, 0.0, 2.0], "across": "F1"}]]}
     ]
    }"#;

    /// `SMALL` with one piece of its text replaced.
    fn refused(from: &str, to: &str) -> ModelError {
        assert!(SMALL.contains(from), "{from}");
        Model::parse(&SMALL.replacen(from, to, 1)).expect_err("the change must be refused")
    }

    #[test]
    fn the_faces_read_to_their_boundaries_and_walls() {
        let m = Model::parse(SMALL).unwrap();
        assert_eq!((m.min, m.max), (P3::ORIGIN, P3::new(4.0, 3.0, 2.0)));
        let top = m.face("F1").unwrap();
        let flat = top.flat.as_ref().unwrap();
        assert_eq!(top.loops[0][0].across.as_deref(), Some("F2"));
        assert_eq!(top.loops[0][0].arc, None);
        assert_eq!(top.loops[0][1].curve, Curve::Circle);
        assert_eq!(
            top.loops[0][1].arc,
            Some(Arc {
                centre: P3::new(2.0, 0.0, 2.0),
                mid: P3::new(2.0, 2.0, 2.0)
            })
        );
        assert_eq!(top.open, [Up::ZPlus]);
        // Each edge starts where the one before it ends.
        let starts: Vec<P3> = top.edges(0).map(|(start, _)| start).collect();
        assert_eq!(starts, [P3::new(0.0, 0.0, 2.0), P3::new(4.0, 0.0, 2.0)]);
        assert!(!flat.outermost);
        let (plain, said) = (
            r#""covered": false,"#,
            r#""covered": false, "outermost": true,"#,
        );
        let leaning = Model::parse(&SMALL.replacen(plain, said, 1)).unwrap();
        assert!(leaning.faces[0].flat.as_ref().unwrap().outermost);
        assert_eq!(flat.walls[0].side, ToolSide::Outside);
        assert_eq!(flat.walls[0].height, -2.0);
        assert_eq!(
            (flat.walls[0].clear, flat.walls[0].clear_above),
            (false, Some(-1.0))
        );
        let side = m.face("F2").unwrap();
        assert!(side.flat.is_none() && top.round.is_none());
        assert_eq!(side.open, [Up::XPlus, Up::ZMinus]);
        assert_eq!(
            side.round,
            Some(Round {
                at: P3::new(2.0, 0.0, 0.0),
                along: V3::new(0.0, 0.0, 1.0),
                convex: true,
                span: [0.0, 2.0],
                about: About::Cylinder { radius: 2.0 },
                runs_out: false,
            })
        );
        assert_eq!(side.loops[0][0].curve, Curve::Other("ellipse".to_string()));
        assert!(m.face("F3").is_none() && m.face("F0").is_none());
        let (plain, said) = (r#""convex": true,"#, r#""convex": true, "runs_out": true,"#);
        let runs_out = Model::parse(&SMALL.replacen(plain, said, 1)).unwrap();
        assert!(runs_out.faces[1].round.unwrap().runs_out);
    }

    /// `SMALL` with its top face's walls found beyond the break of its
    /// edge, which is a face of its own.
    fn broken() -> String {
        let walls = r#""walls": [{"loop": 0, "faces": ["F2"], "height": -2.0, "side": "outside",
                  "clear": false, "clear_above": -1.0}],"#;
        let beyond = r#""walls_beyond": [{"loop": 0, "faces": ["F2"], "height": -2.0,
                  "side": "outside", "clear": false,
                  "trace": [{"curve": "circle", "to": [5.0, 0.0, 2.0],
                             "centre": [2.0, 0.0, 2.0], "mid": [-1.0, 0.0, 2.0]}],
                  "breaks": [{"face": "F3", "wall": "F2", "kind": "chamfer",
                              "down": 1.0, "across": 1.0}],
                  "break": {"kind": "chamfer", "size": 1.0}, "closed": ["F3"],
                  "less": [[{"curve": "line", "to": [1.0, 0.0, 2.0]},
                            {"curve": "line", "to": [2.0, 1.0, 2.0]},
                            {"curve": "line", "to": [3.0, 0.0, 2.0]}]],
                  "within": {"high": -0.5, "loop": [
                      {"curve": "circle", "to": [9.0, 0.0, 2.0],
                       "centre": [2.0, 0.0, 2.0], "mid": [-5.0, 0.0, 2.0]}]}}],
       "loop_beyond": [{"curve": "circle", "to": [5.0, 0.0, 2.0],
                        "centre": [2.0, 0.0, 2.0], "mid": [-1.0, 0.0, 2.0]}],
       "over": [1],"#;
        let third = r#",
      {"id": "F3", "surface": "cone", "open": ["z+"],
       "at": [2.0, 0.0, 0.0], "along": [0.0, 0.0, 1.0], "half_angle": 45.0,
       "convex": true, "span": [1.0, 2.0],
       "loops": [[{"curve": "circle", "to": [4.0, 0.0, 2.0], "across": "F1",
                   "centre": [2.0, 0.0, 2.0], "mid": [0.0, 0.0, 2.0]}]]}
     ]
    }"#;
        assert!(SMALL.contains(walls));
        let text = SMALL.replacen(walls, beyond, 1);
        // The face has a second loop, which the part stands over.
        let loops = r#"{"curve": "circle", "to": [0.0, 0.0, 2.0],
         "centre": [2.0, 0.0, 2.0], "mid": [2.0, 2.0, 2.0]}
       ]]},"#;
        let two = r#"{"curve": "circle", "to": [0.0, 0.0, 2.0],
         "centre": [2.0, 0.0, 2.0], "mid": [2.0, 2.0, 2.0]}
       ], [{"curve": "circle", "to": [2.5, 0.5, 2.0],
            "centre": [2.0, 0.5, 2.0], "mid": [1.5, 0.5, 2.0]}]]},"#;
        assert!(text.contains(loops));
        let text = text.replacen(loops, two, 1);
        let end = text.rfind("\n     ]\n    }").unwrap();
        format!("{}{third}", &text[..end])
    }

    #[test]
    fn walls_beyond_the_breaks_of_a_loop_read_with_their_loop_and_their_breaks() {
        let m = Model::parse(&broken()).unwrap_or_else(|e| panic!("{e}\n{}", broken()));
        let flat = m.face("F1").unwrap().flat.as_ref().unwrap();
        let [walls] = flat.walls.as_slice() else {
            panic!("{:?}", flat.walls)
        };
        assert_eq!(walls.faces, ["F2"]);
        let trace = walls.trace.as_ref().unwrap();
        assert_eq!(trace.len(), 1);
        assert_eq!(trace[0].to, P3::new(5.0, 0.0, 2.0));
        assert_eq!(trace[0].across, None);
        assert_eq!(
            walls.breaks,
            [Breaking {
                face: "F3".to_string(),
                wall: "F2".to_string(),
                round: false,
                down: 1.0,
                across: 1.0
            }]
        );
        assert_eq!(walls.broken, Some(Break::Chamfer(1.0)));
        assert_eq!(walls.closed, ["F3"]);
        assert_eq!(walls.less.len(), 1);
        assert_eq!(walls.less[0].len(), 3);
        let within = walls.within.as_ref().unwrap();
        assert_eq!((within.edges.len(), within.high), (1, -0.5));
        assert_eq!(flat.beyond.as_ref().map(Vec::len), Some(1));
        assert_eq!(flat.over, [1]);
        // Walls across a loop's own edges have none of it.
        let plain = Model::parse(SMALL).unwrap();
        let walls = &plain.face("F1").unwrap().flat.as_ref().unwrap().walls[0];
        assert_eq!(
            (&walls.trace, walls.broken, &walls.within),
            (&None, None, &None)
        );
        assert!(walls.breaks.is_empty() && walls.closed.is_empty() && walls.less.is_empty());

        let refused = |from: &str, to: &str| {
            let text = broken();
            assert!(text.contains(from), "{from}");
            Model::parse(&text.replacen(from, to, 1)).expect_err("the change must be refused")
        };
        let field = |field| ModelError::Field {
            face: Some(0),
            field,
        };
        assert_eq!(
            refused(r#""kind": "chamfer", "size""#, r#""kind": "bevel", "size""#),
            field("kind")
        );
        assert_eq!(
            refused(r#""wall": "F2""#, r#""wall": "F9""#),
            ModelError::Dangling {
                face: "F1".to_string(),
                reference: "F9".to_string()
            }
        );
        assert_eq!(
            refused(r#""over": [1]"#, r#""over": [2]"#),
            ModelError::Dangling {
                face: "F1".to_string(),
                reference: "loop 2".to_string()
            }
        );
        assert_eq!(refused(r#""less": [["#, r#""less": [[], ["#), field("less"));
        // Walls beyond a break have a loop of their own.
        let start = broken().find(r#""trace""#).unwrap();
        let end = broken().find(r#""breaks""#).unwrap();
        let text = format!("{}{}", &broken()[..start], &broken()[end..]);
        assert_eq!(Model::parse(&text), Err(field("trace")));
    }

    #[test]
    fn walls_that_rise_from_rounds_read_with_the_rounds_and_where_the_face_runs_out() {
        let walls = r#""trace": [{"#;
        let footed = r#""foot": {"radius": 0.5, "faces": ["F3"]},
                  "trace": [{"across": "F2", "#;
        let text = broken().replacen(walls, footed, 1);
        let m = Model::parse(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let read = &m.face("F1").unwrap().flat.as_ref().unwrap().walls[0];
        let foot = Foot {
            radius: 0.5,
            faces: vec!["F3".to_string()],
        };
        assert_eq!(read.foot, Some(foot));
        let trace = read.trace.as_ref().unwrap();
        assert_eq!(trace[0].across.as_deref(), Some("F2"));
        let refused = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            Model::parse(&text.replacen(from, to, 1)).expect_err("the change must be refused")
        };
        let dangling = ModelError::Dangling {
            face: "F1".to_string(),
            reference: "F9".to_string(),
        };
        assert_eq!(
            refused(r#""faces": ["F3"]}"#, r#""faces": ["F9"]}"#),
            dangling
        );
        assert_eq!(
            refused(r#"{"across": "F2", "#, r#"{"across": "F9", "#),
            dangling
        );
        assert_eq!(
            refused(r#""radius": 0.5, "#, ""),
            ModelError::Field {
                face: Some(0),
                field: "radius"
            }
        );
    }

    #[test]
    fn walls_that_lean_read_with_the_two_loops_they_are_ruled_between() {
        let text = fixture("drafted_tube.faces.golden.json");
        let m = Model::parse(&text).unwrap();
        let foot = m.face("F2").unwrap().flat.as_ref().unwrap();
        let [outside, inside] = foot.ruled.as_slice() else {
            panic!("{:?}", foot.ruled)
        };
        assert_eq!((outside.of_loop, inside.of_loop), (0, 1));
        assert_eq!(
            (outside.side, inside.side),
            (ToolSide::Outside, ToolSide::Inside)
        );
        assert_eq!((outside.to.as_str(), outside.to_loop), ("F4", 0));
        assert_eq!(outside.height, -10.0);
        assert_eq!(outside.faces.len(), 8);
        let drawn = outside.drawn.as_ref().unwrap();
        assert_eq!((drawn.trace.len(), drawn.far.len()), (8, 8));
        assert!(drawn.off <= outside.tolerance && outside.fit <= outside.tolerance);
        assert_eq!(drawn.clear, Some(true));
        // Each edge of the two loops has the wall face it bounds across it,
        // the same face in the same place of both.
        for (k, (low, high)) in drawn.trace.iter().zip(&drawn.far).enumerate() {
            assert_eq!(low.across.as_ref(), Some(&outside.faces[k]));
            assert_eq!(high.across, low.across);
            assert_eq!(low.curve, high.curve);
        }
        let refused = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            Model::parse(&text.replacen(from, to, 1)).expect_err("the change must be refused")
        };
        assert_eq!(
            refused(
                r#""to": {"face": "F4", "loop": 0}"#,
                r#""to": {"face": "F4", "loop": 7}"#
            ),
            ModelError::Dangling {
                face: "F2".to_string(),
                reference: "loop 7 of F4".to_string()
            }
        );
        assert_eq!(
            refused(r#""to": {"face": "F4""#, r#""to": {"face": "F1""#),
            ModelError::Dangling {
                face: "F2".to_string(),
                reference: "loop 0 of F1".to_string()
            }
        );
        assert_eq!(
            refused(r#""tolerance": 0.01, "#, ""),
            ModelError::Field {
                face: Some(1),
                field: "tolerance"
            }
        );
    }

    #[test]
    fn a_file_that_breaks_its_contract_is_refused_with_the_reason() {
        assert!(matches!(Model::parse("[]"), Err(ModelError::NotJson(_))));
        assert_eq!(
            refused("bedev-model-faces", "other"),
            ModelError::Schema("other".to_string())
        );
        assert_eq!(
            refused("\"version\": 2", "\"version\": 1"),
            ModelError::Version(1)
        );
        assert_eq!(
            refused("\"mm\"", "\"inch\""),
            ModelError::Units("inch".to_string())
        );
        assert_eq!(
            refused("\"id\": \"F2\"", "\"id\": \"F5\""),
            ModelError::FaceId {
                position: 1,
                found: "F5".to_string()
            }
        );
        assert_eq!(
            refused("\"across\": \"F2\"", "\"across\": \"F9\""),
            ModelError::Dangling {
                face: "F1".to_string(),
                reference: "F9".to_string()
            }
        );
        assert_eq!(
            refused("\"loop\": 0", "\"loop\": 1"),
            ModelError::Dangling {
                face: "F1".to_string(),
                reference: "loop 1".to_string()
            }
        );
        assert_eq!(
            refused("\"covered\": false,", ""),
            ModelError::Field {
                face: Some(0),
                field: "covered"
            }
        );
        assert_eq!(
            refused("[4.0, 0.0, 2.0]", "[4.0, 0.0]"),
            ModelError::Field {
                face: Some(0),
                field: "to"
            }
        );
        assert_eq!(
            refused("\"side\": \"outside\"", "\"side\": \"up\""),
            ModelError::Field {
                face: Some(0),
                field: "side"
            }
        );
        assert_eq!(
            refused("\"centre\": [2.0, 0.0, 2.0], ", ""),
            ModelError::Field {
                face: Some(0),
                field: "centre"
            }
        );
        assert_eq!(
            refused("\"open\": [\"z+\"],", "\"open\": [\"up\"],"),
            ModelError::Field {
                face: Some(0),
                field: "open"
            }
        );
        assert_eq!(
            refused("\"radius\": 2.0,", ""),
            ModelError::Field {
                face: Some(1),
                field: "radius"
            }
        );
        assert_eq!(
            refused("\"along\": [0.0, 0.0, 1.0]", "\"along\": [0.0, 0.0, 0.0]"),
            ModelError::Field {
                face: Some(1),
                field: "along"
            }
        );
    }

    #[test]
    fn every_carried_faces_file_holds_its_reports_faces() {
        let files = fixtures_named(".faces.golden.json");
        assert_eq!(files.len(), 38);
        for name in files {
            let model = Model::parse(&fixture(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            let report = name.replace(".faces.", ".report.");
            let report = Report::parse(&fixture(&report)).unwrap();
            assert_eq!(model.source, report.source, "{name}");
            assert_eq!(model.faces.len(), report.faces.len(), "{name}");
            for (shape, face) in model.faces.iter().zip(&report.faces) {
                assert_eq!((&shape.id, &shape.surface), (&face.id, &face.surface));
                assert_eq!(
                    shape.flat.is_some(),
                    shape.surface == Surface::Plane,
                    "{name} {}",
                    shape.id
                );
                let round = matches!(
                    shape.surface,
                    Surface::Cylinder | Surface::Cone | Surface::Torus
                );
                assert_eq!(shape.round.is_some(), round, "{name} {}", shape.id);
                // A loop closes: an arc's middle is as far from its centre
                // as its ends are.
                for (start, edge) in (0..shape.loops.len()).flat_map(|l| shape.edges(l)) {
                    let Some(arc) = edge.arc else { continue };
                    let radius = (arc.mid - arc.centre).length();
                    for end in [start, edge.to] {
                        let off = ((end - arc.centre).length() - radius).abs();
                        assert!(off < 1e-4, "{name} {}: {off}", shape.id);
                    }
                }
            }
        }
    }
}
