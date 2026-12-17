//! From an imported model's faces, the statements of a `.part` file that
//! say its surfaces: for each a frame, a loop drawn in it, and a region or
//! the walls the loop makes.
//!
//! The model is taken to stand in the setup's frame, as the import's
//! `Setup` turned it: its x, y and z are the setup's, and nothing here
//! moves it.
//!
//! What today's text cannot say is not proposed and not approximated. It
//! is listed, each face with the reason by name.

use crate::faces::{Curve, Flat, Model, Walls};
use crate::report::Surface;
use bedev_math::{snap, P3, V3};
use bedev_surface::ToolSide;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// How near its neighbours' line a corner may lie and still be a corner,
/// millimetres.
const CORNER_EPS: f64 = 1e-6;

/// A plane to draw in. Its normal and its direction across are of unit
/// length and square to each other.
///
/// `normal` points out of the material. `u` is the setup's x made square
/// to the normal, or the setup's y where the normal lies within thirty
/// degrees of x. `origin` is the point of the plane nearest the setup's
/// origin, so a plane square to a setup axis draws in the setup's own
/// coordinates.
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
}

/// What kind of surface a proposal is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The flat inside the loop, with the tool over it.
    Region,
    /// The walls the loop makes between two heights above the frame's
    /// plane, with the tool on `side` of them. The frame is at the walls'
    /// low end.
    Extrude { low: f64, high: f64, side: ToolSide },
}

/// One surface the text can say: three statements, a frame, a loop and a
/// surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// The surface's name. Its frame is this with `Frame` after it and its
    /// loop this with `Loop`.
    pub name: String,
    pub frame: Frame,
    /// The loop's corners along the frame's two directions, running
    /// counter-clockwise seen from the tool from the one least along `u`,
    /// then along `v`. Each is a vertex of the model.
    pub corners: Vec<[f64; 2]>,
    pub kind: Kind,
    /// The ids of the model's faces the surface is: one for a region, the
    /// wall faces in the loop's order for walls.
    pub faces: Vec<String>,
}

impl Proposal {
    /// The name of the frame statement.
    pub fn frame_name(&self) -> String {
        format!("{}Frame", self.name)
    }

    /// The name of the curve statement.
    pub fn loop_name(&self) -> String {
        format!("{}Loop", self.name)
    }
}

/// Why faces of the model are not among the proposals.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// The face is not flat.
    Curved(Surface),
    /// The face is flat and an edge of its boundary is not straight.
    CurvedEdge(Curve),
    /// The face is flat and straight-sided, with this many loops inside
    /// its outer one.
    InnerLoops(usize),
    /// The part's own material stands over the face, so the space over a
    /// region there would take some of the part, and the face is in no
    /// walls that are proposed.
    Covered,
    /// The face's boundary encloses no area.
    NoArea,
    /// The faces are the walls of a loop, and the part's own material
    /// stands on this side of them, where the tool would be.
    ToolSideTaken(ToolSide),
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
        match &self.why {
            Why::Curved(surface) => write!(f, "the face is not flat ({})", surface.word()),
            Why::CurvedEdge(curve) => write!(
                f,
                "an edge of its boundary is not straight ({})",
                curve.word()
            ),
            Why::InnerLoops(1) => write!(f, "it has a loop inside its boundary"),
            Why::InnerLoops(n) => write!(f, "it has {n} loops inside its boundary"),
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
        }
    }
}

/// The box that bounds the model, along the setup's axes.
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
    /// The surfaces, in the order of the faces they come from.
    pub surfaces: Vec<Proposal>,
    /// What is not among them. Every face of the model is in a proposal
    /// or here.
    pub unsaid: Vec<Unsaid>,
}

/// A length as it is written: to a millionth of a millimetre.
fn length(v: f64) -> f64 {
    (snap(v) * 1e6).round() / 1e6 + 0.0
}

/// A direction as it is written: each part to nine decimals.
fn direction(v: V3) -> V3 {
    V3::new(snap(v.x) + 0.0, snap(v.y) + 0.0, snap(v.z) + 0.0)
}

/// A number's text: no more decimals than it needs.
fn number(v: f64, decimals: usize) -> String {
    let text = format!("{v:.decimals$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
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

/// Twice the area a loop encloses, positive when it runs counter-clockwise.
fn twice_area(corners: &[[f64; 2]]) -> f64 {
    let n = corners.len();
    (0..n)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// A loop without the corners that lie on the line between their
/// neighbours, which turn nothing.
fn turning(mut corners: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut i = 0;
    while corners.len() > 3 && i < corners.len() {
        let n = corners.len();
        let (a, b, c) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
        let (ac, ab) = ([c[0] - a[0], c[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
        let span = (ac[0] * ac[0] + ac[1] * ac[1]).sqrt();
        let off = (ac[0] * ab[1] - ac[1] * ab[0]).abs();
        let along = ac[0] * ab[0] + ac[1] * ab[1];
        if span > CORNER_EPS && off < CORNER_EPS * span && along > 0.0 && along < span * span {
            corners.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    corners
}

/// The frame of the plane through a loop's points and the loop drawn in
/// it, the plane moved `lift` along its normal. `out` says which of the
/// plane's two sides the normal is on. `None` when the points enclose no
/// area.
fn drawn(points: &[P3], out: V3, lift: f64) -> Option<(Frame, Vec<[f64; 2]>)> {
    // The plane's normal from all of the corners at once.
    let mut sum = V3::new(0.0, 0.0, 0.0);
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        sum = sum
            + V3::new(
                (a.y - b.y) * (a.z + b.z),
                (a.z - b.z) * (a.x + b.x),
                (a.x - b.x) * (a.y + b.y),
            );
    }
    let sum = if sum.dot(out) < 0.0 { -sum } else { sum };
    // Each direction is rounded as it is written and made unit again, as
    // the text's reader makes it, so the corners are measured in the
    // frame that is read back.
    let normal = direction(sum.unit()?).unit()?;
    let across = |axis: V3| axis - normal * normal.dot(axis);
    let u = Some(across(V3::X)).filter(|rest| rest.length() >= 0.5);
    let u = direction(u.unwrap_or(across(V3::Y)).unit()?).unit()?;
    let u = across(u).unit()?;
    let height = points
        .iter()
        .map(|p| normal.dot(*p - P3::ORIGIN))
        .sum::<f64>()
        / points.len() as f64;
    let at = normal * (height + lift);
    let frame = Frame {
        origin: P3::new(length(at.x), length(at.y), length(at.z)),
        normal,
        u,
    };
    let v = frame.v();
    let corners = points
        .iter()
        .map(|p| {
            let d = *p - frame.origin;
            [length(d.dot(u)), length(d.dot(v))]
        })
        .collect();
    let mut corners = turning(corners);
    let area = twice_area(&corners);
    if corners.len() < 3 || area.abs() < CORNER_EPS {
        return None;
    }
    if area < 0.0 {
        corners.reverse();
    }
    // The loop begins at its least corner, along `u` and then along `v`.
    let least = (0..corners.len())
        .min_by(|&a, &b| {
            let (a, b) = (corners[a], corners[b]);
            a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
        })
        .unwrap_or(0);
    corners.rotate_left(least);
    Some((frame, corners))
}

/// The first edge of a flat face's boundary that is not straight.
fn curved_edge(flat: &Flat) -> Option<&Curve> {
    flat.loops
        .iter()
        .flatten()
        .map(|edge| &edge.curve)
        .find(|curve| **curve != Curve::Line)
}

fn ends(edges: &[crate::faces::Edge]) -> Vec<P3> {
    edges.iter().map(|edge| edge.to).collect()
}

/// A face's number, for putting ids in order.
fn face_number(id: &str) -> usize {
    id.strip_prefix('F')
        .and_then(|n| n.parse().ok())
        .unwrap_or(usize::MAX)
}

/// The surfaces of a model that today's `.part` text can say, and the
/// faces it cannot.
///
/// - A flat face with one straight-sided loop and nothing of the part
///   over it is a region.
/// - The walls a loop makes are an extrude, when the tool's side of them
///   holds none of the part. One set of wall faces is proposed once: of
///   the faces whose loops make it, from the one whose normal points most
///   along the setup's z, and of those the first.
/// - Names are `Floor`, `Flat` and `Walls` with a number, each counted
///   from one in the order of the model's faces. A floor is a region
///   whose every edge has a wall rising from it.
pub fn propose(model: &Model) -> Proposals {
    // Each set of walls, by its faces, with the face and loop that make it
    // best: the one whose normal points most along the setup's z.
    let mut sets: BTreeMap<Vec<usize>, (usize, &Walls)> = BTreeMap::new();
    for (at, shape) in model.faces.iter().enumerate() {
        let Some(flat) = &shape.flat else { continue };
        for walls in &flat.walls {
            let mut key: Vec<usize> = walls.faces.iter().map(|id| face_number(id)).collect();
            key.sort_unstable();
            let better = |held: &(usize, &Walls)| {
                let held_z = model.faces[held.0]
                    .flat
                    .as_ref()
                    .map_or(0.0, |f| f.normal.z);
                flat.normal.z > held_z
            };
            if sets.get(&key).is_none_or(better) {
                sets.insert(key, (at, walls));
            }
        }
    }
    // The faces that are in walls which will be proposed.
    let walled: BTreeSet<&str> = sets
        .values()
        .filter(|(_, walls)| walls.clear)
        .flat_map(|(_, walls)| walls.faces.iter().map(String::as_str))
        .collect();

    let mut surfaces = Vec::new();
    let mut unsaid = Vec::new();
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut name = |word: &'static str| {
        let count = counts.entry(word).or_insert(0);
        *count += 1;
        format!("{word}{count}")
    };
    for (at, shape) in model.faces.iter().enumerate() {
        let alone = |why| Unsaid {
            faces: vec![shape.id.clone()],
            why,
        };
        let Some(flat) = &shape.flat else {
            unsaid.push(alone(Why::Curved(shape.surface.clone())));
            continue;
        };
        let region = if let Some(curve) = curved_edge(flat) {
            Err(Why::CurvedEdge(curve.clone()))
        } else if flat.loops.len() > 1 {
            Err(Why::InnerLoops(flat.loops.len() - 1))
        } else if flat.covered {
            Err(Why::Covered)
        } else {
            drawn(&ends(&flat.loops[0]), flat.normal, 0.0).ok_or(Why::NoArea)
        };
        match region {
            Ok((frame, corners)) => {
                let floor = flat
                    .walls
                    .iter()
                    .any(|walls| walls.of_loop == 0 && walls.height > 0.0);
                surfaces.push(Proposal {
                    name: name(if floor { "Floor" } else { "Flat" }),
                    frame,
                    corners,
                    kind: Kind::Region,
                    faces: vec![shape.id.clone()],
                });
            }
            Err(why) => {
                if !walled.contains(shape.id.as_str()) {
                    unsaid.push(alone(why));
                }
            }
        }
        for walls in &flat.walls {
            let chosen = sets
                .values()
                .any(|(face, held)| *face == at && std::ptr::eq(*held, walls));
            if !chosen {
                continue;
            }
            let refused = |why| Unsaid {
                faces: walls.faces.clone(),
                why,
            };
            if !walls.clear {
                unsaid.push(refused(Why::ToolSideTaken(walls.side)));
                continue;
            }
            // The frame is at the walls' low end, which for walls that
            // descend from the face is below it.
            let points = ends(&flat.loops[walls.of_loop]);
            match drawn(&points, flat.normal, walls.height.min(0.0)) {
                Some((frame, corners)) => surfaces.push(Proposal {
                    name: name("Walls"),
                    frame,
                    corners,
                    kind: Kind::Extrude {
                        low: 0.0,
                        high: length(walls.height.abs()),
                        side: walls.side,
                    },
                    faces: walls.faces.clone(),
                }),
                None => unsaid.push(refused(Why::NoArea)),
            }
        }
    }
    Proposals {
        source: model.source.clone(),
        stock: Bounds {
            min: model.min,
            max: model.max,
        },
        surfaces,
        unsaid,
    }
}

impl Proposals {
    /// The statements as `.part` text: `units`, the bounding box as
    /// `stock`, and for each surface its frame, its loop and itself.
    /// There are no tools, setups or runs, which are choices.
    ///
    /// Lengths are written to a millionth of a millimetre and directions
    /// to nine decimals, so the same proposals are the same bytes
    /// wherever they are written.
    pub fn text(&self) -> String {
        use fmt::Write;
        let mut out = String::new();
        let Bounds { min, max } = self.stock;
        let size = |v: f64| number(length(v), 6);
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
        for p in &self.surfaces {
            let Frame { origin, normal, u } = p.frame;
            let _ = writeln!(out, "\n# {}", p.faces.join(" "));
            let _ = writeln!(
                out,
                "frame {}(origin={}, normal={}, u={})",
                p.frame_name(),
                triple(origin.x, origin.y, origin.z, 6),
                triple(normal.x, normal.y, normal.z, 9),
                triple(u.x, u.y, u.z, 9)
            );
            let _ = writeln!(out, "curve {} Loop(frame={}", p.loop_name(), p.frame_name());
            for [a, b] in &p.corners {
                let _ = writeln!(out, "    {} {}", number(*a, 6), number(*b, 6));
            }
            let _ = writeln!(out, ")");
            let _ = match p.kind {
                Kind::Region => {
                    writeln!(out, "surface {} Region(loop={})", p.name, p.loop_name())
                }
                Kind::Extrude { low, high, side } => writeln!(
                    out,
                    "surface {} Extrude(loop={}, low={}, high={}, side={})",
                    p.name,
                    p.loop_name(),
                    number(low, 6),
                    number(high, 6),
                    match side {
                        ToolSide::Inside => "inside",
                        ToolSide::Outside => "outside",
                    }
                ),
            };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fixture, fixtures_named};
    use bedev_project::{Project, SurfaceKind};
    use bedev_stock::Blank;

    /// How far a corner of the model, written to three decimals, may lie
    /// from where a proposal puts it.
    const NEAR: f64 = 2e-3;

    /// Every carried model with what it proposes.
    fn carried() -> Vec<(String, Model, Proposals)> {
        let names = fixtures_named(".faces.golden.json");
        assert_eq!(names.len(), 29);
        names
            .into_iter()
            .map(|name| {
                let model = Model::parse(&fixture(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
                let proposals = propose(&model);
                (name, model, proposals)
            })
            .collect()
    }

    fn flat<'a>(model: &'a Model, id: &str) -> &'a Flat {
        model.face(id).unwrap().flat.as_ref().unwrap()
    }

    fn far(a: P3, b: P3) -> f64 {
        (a - b).length()
    }

    /// Whether a point drawn in a loop's frame is inside the loop.
    fn inside(corners: &[[f64; 2]], p: [f64; 2]) -> bool {
        let mut within = false;
        for (i, a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                within = !within;
            }
        }
        within
    }

    #[test]
    fn a_number_is_written_with_no_more_decimals_than_it_needs() {
        assert_eq!(number(10.0, 6), "10");
        assert_eq!(number(-0.0, 6), "0");
        assert_eq!(number(length(-1e-12), 6), "0");
        assert_eq!(number(length(0.1 + 0.2), 6), "0.3");
        assert_eq!(number(-12.5, 6), "-12.5");
        assert_eq!(number(0.939683631, 9), "0.939683631");
    }

    #[test]
    fn a_frame_draws_in_the_setups_coordinates_where_it_can() {
        let square = |z: f64| {
            [
                P3::new(1.0, 2.0, z),
                P3::new(5.0, 2.0, z),
                P3::new(5.0, 4.0, z),
                P3::new(1.0, 4.0, z),
            ]
        };
        // Normal along z: drawn in the setup's x and y.
        let (frame, corners) = drawn(&square(3.0), V3::Z, 0.0).unwrap();
        assert_eq!(
            (frame.origin, frame.normal, frame.u),
            (P3::new(0.0, 0.0, 3.0), V3::Z, V3::X)
        );
        assert_eq!(corners, [[1.0, 2.0], [5.0, 2.0], [5.0, 4.0], [1.0, 4.0]]);
        // The same loop seen from below runs the other way, and the plane
        // moves with the lift.
        let (frame, corners) = drawn(&square(3.0), -V3::Z, -2.0).unwrap();
        assert_eq!(
            (frame.origin, frame.normal, frame.u),
            (P3::new(0.0, 0.0, 5.0), -V3::Z, V3::X)
        );
        assert_eq!(
            corners,
            [[1.0, -4.0], [5.0, -4.0], [5.0, -2.0], [1.0, -2.0]]
        );
        // Normal along x: the setup's y is the direction across.
        let wall = [
            P3::new(7.0, 0.0, 0.0),
            P3::new(7.0, 3.0, 0.0),
            P3::new(7.0, 3.0, 2.0),
            P3::new(7.0, 0.0, 2.0),
        ];
        let (frame, corners) = drawn(&wall, V3::X, 0.0).unwrap();
        assert_eq!((frame.origin, frame.u), (P3::new(7.0, 0.0, 0.0), V3::Y));
        assert_eq!(corners, [[0.0, 0.0], [3.0, 0.0], [3.0, 2.0], [0.0, 2.0]]);
    }

    #[test]
    fn a_corner_that_turns_nothing_is_dropped_and_no_area_is_refused() {
        let with_midpoint = [
            P3::new(0.0, 0.0, 0.0),
            P3::new(2.0, 0.0, 0.0),
            P3::new(4.0, 0.0, 0.0),
            P3::new(4.0, 3.0, 0.0),
            P3::new(0.0, 3.0, 0.0),
        ];
        let (_, corners) = drawn(&with_midpoint, V3::Z, 0.0).unwrap();
        assert_eq!(corners, [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]]);
        assert!(drawn(&with_midpoint[..3], V3::Z, 0.0).is_none());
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
    fn every_face_is_proposed_or_listed_with_its_reason() {
        for (name, model, proposals) in carried() {
            let said: BTreeSet<&String> =
                proposals.surfaces.iter().flat_map(|p| &p.faces).collect();
            let listed: BTreeSet<&String> =
                proposals.unsaid.iter().flat_map(|u| &u.faces).collect();
            for shape in &model.faces {
                assert!(
                    said.contains(&shape.id) || listed.contains(&shape.id),
                    "{name}: {} is dropped",
                    shape.id
                );
                // A face that is not flat is never proposed, and one that
                // is flat is never called curved.
                let curved = proposals
                    .unsaid
                    .iter()
                    .any(|u| u.faces == [shape.id.clone()] && matches!(u.why, Why::Curved(_)));
                assert_eq!(curved, shape.flat.is_none(), "{name}: {}", shape.id);
                assert!(shape.flat.is_some() || !said.contains(&shape.id), "{name}");
            }
            // A flat face alone on the list has a reason that is true of it.
            for unsaid in &proposals.unsaid {
                assert!(!unsaid.to_string().is_empty());
                let [id] = unsaid.faces.as_slice() else {
                    assert!(matches!(unsaid.why, Why::ToolSideTaken(_)), "{name}");
                    continue;
                };
                let Some(flat) = &model.face(id).unwrap().flat else {
                    continue;
                };
                match &unsaid.why {
                    Why::CurvedEdge(curve) => assert_eq!(curved_edge(flat), Some(curve)),
                    Why::InnerLoops(n) => assert_eq!(flat.loops.len(), n + 1),
                    Why::Covered => assert!(flat.covered && flat.loops.len() == 1),
                    other => panic!("{name}: {id} is listed as {other:?}"),
                }
            }
        }
    }

    #[test]
    fn every_region_lies_on_its_face_with_its_normal_out_of_the_material() {
        let mut regions = 0;
        for (name, model, proposals) in carried() {
            for p in proposals.surfaces.iter().filter(|p| p.kind == Kind::Region) {
                regions += 1;
                let [id] = p.faces.as_slice() else {
                    panic!("{name}: {} is of {:?}", p.name, p.faces)
                };
                let face = flat(&model, id);
                assert!(!face.covered && face.loops.len() == 1, "{name}: {id}");
                assert!(p.frame.normal.dot(face.normal) > 0.999, "{name}: {id}");
                assert!(p.frame.normal.dot(p.frame.u).abs() < 1e-9, "{name}: {id}");
                assert!(twice_area(&p.corners) > 0.0, "{name}: {id}");
                let vertices = ends(&face.loops[0]);
                // Each corner is a vertex of the model, and each vertex is
                // in the frame's plane.
                for corner in &p.corners {
                    let at = p.frame.at(*corner);
                    assert!(
                        vertices.iter().any(|v| far(at, *v) < NEAR),
                        "{name}: {id} has a corner at {at:?}"
                    );
                }
                for v in &vertices {
                    let off = p.frame.normal.dot(*v - p.frame.origin);
                    assert!(off.abs() < NEAR, "{name}: {id} is {off} off its plane");
                }
            }
        }
        assert!(regions > 150, "{regions} regions");
    }

    #[test]
    fn every_extrude_is_its_wall_faces_with_the_tool_on_their_open_side() {
        let (mut inside_sets, mut outside_sets) = (0, 0);
        for (name, model, proposals) in carried() {
            let mut seen = BTreeSet::new();
            for p in &proposals.surfaces {
                let Kind::Extrude { low, high, side } = p.kind else {
                    continue;
                };
                match side {
                    ToolSide::Inside => inside_sets += 1,
                    ToolSide::Outside => outside_sets += 1,
                }
                assert!(low == 0.0 && high > 0.0, "{name}: {}", p.name);
                assert!(twice_area(&p.corners) > 0.0, "{name}: {}", p.name);
                assert_eq!(p.faces.len(), p.corners.len(), "{name}: {}", p.name);
                // One set of walls is proposed once.
                let mut key = p.faces.clone();
                key.sort();
                assert!(seen.insert(key), "{name}: {} twice", p.name);
                let (u, v) = (p.frame.u, p.frame.v());
                for id in &p.faces {
                    let wall = flat(&model, id);
                    assert!(p.frame.normal.dot(wall.normal).abs() < 1e-3, "{name}: {id}");
                    let vertices = ends(&wall.loops[0]);
                    let mut middle = [0.0, 0.0];
                    for vertex in &vertices {
                        let d = *vertex - p.frame.origin;
                        let height = d.dot(p.frame.normal);
                        assert!(
                            height.abs() < NEAR || (height - high).abs() < NEAR,
                            "{name}: {id} has a vertex at height {height}"
                        );
                        // Each of a wall's vertices stands over a corner.
                        let at = [d.dot(u), d.dot(v)];
                        assert!(
                            p.corners
                                .iter()
                                .any(|c| (c[0] - at[0]).hypot(c[1] - at[1]) < NEAR),
                            "{name}: {id} has a vertex off the loop"
                        );
                        middle[0] += at[0] / vertices.len() as f64;
                        middle[1] += at[1] / vertices.len() as f64;
                    }
                    // The wall's normal points to the tool's side: a step
                    // along it from the wall's middle is inside the loop
                    // for a tool inside, and outside it otherwise.
                    let step = [
                        middle[0] + 0.01 * wall.normal.dot(u),
                        middle[1] + 0.01 * wall.normal.dot(v),
                    ];
                    assert_eq!(
                        inside(&p.corners, step),
                        side == ToolSide::Inside,
                        "{name}: {id}"
                    );
                }
            }
        }
        assert!(
            inside_sets >= 3 && outside_sets >= 10,
            "{inside_sets} {outside_sets}"
        );
    }

    #[test]
    fn the_text_reads_as_a_project_with_the_surfaces_proposed() {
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
            assert_eq!(project.surfaces.len(), proposals.surfaces.len(), "{name}");
            for (read, p) in project.surfaces.iter().zip(&proposals.surfaces) {
                assert_eq!(read.name, p.name, "{name}");
                assert_eq!(project.curves[read.curve].name, p.loop_name(), "{name}");
                let frame = &project.frames[project.curves[read.curve].frame];
                assert_eq!(frame.name, p.frame_name(), "{name}");
                assert!((frame.normal - p.frame.normal).length() < 1e-8, "{name}");
                assert!((frame.u - p.frame.u).length() < 1e-8, "{name}");
                let outline = match (&read.kind, p.kind) {
                    (SurfaceKind::Region(region), Kind::Region) => region.outline(),
                    (SurfaceKind::Extrude(walls), Kind::Extrude { low, high, side }) => {
                        assert_eq!(
                            (walls.low(), walls.high(), walls.tool_side()),
                            (low, high, side),
                            "{name}: {}",
                            p.name
                        );
                        walls.outline()
                    }
                    (read, _) => panic!("{name}: {} reads as a {}", p.name, read.word()),
                };
                assert_eq!(outline, p.corners, "{name}: {}", p.name);
                for corner in &p.corners {
                    let gap = far(frame.at(*corner), p.frame.at(*corner));
                    assert!(gap < 1e-6, "{name}: {} moves {gap}", p.name);
                }
            }
        }
    }

    #[test]
    fn a_pocket_is_its_floor_and_its_walls() {
        let model = Model::parse(&fixture("pocket_plate.faces.golden.json")).unwrap();
        let proposals = propose(&model);
        let named = |name: &str| proposals.surfaces.iter().find(|p| p.name == name).unwrap();
        let floor = named("Floor1");
        assert_eq!(floor.faces, ["F27"]);
        assert_eq!(floor.frame.origin, P3::new(0.0, 0.0, 9.0));
        assert_eq!(
            floor.corners,
            [[10.0, 10.0], [40.0, 10.0], [40.0, 30.0], [10.0, 30.0]]
        );
        let walls = proposals
            .surfaces
            .iter()
            .find(|p| p.faces.contains(&"F7".to_string()))
            .unwrap();
        assert_eq!(
            walls.kind,
            Kind::Extrude {
                low: 0.0,
                high: 6.0,
                side: ToolSide::Inside
            }
        );
        assert_eq!(walls.frame.origin, P3::new(0.0, 0.0, 9.0));
        assert_eq!(walls.frame.normal, V3::Z);
        // The pocket's walls are covered and still said, as walls.
        assert!(!proposals
            .unsaid
            .iter()
            .any(|u| u.faces.contains(&"F7".to_string())));
        // The plate's top has pockets in it, and the round-cornered
        // pocket's floor has arcs.
        let why = |id: &str| {
            let alone = [id.to_string()];
            &proposals
                .unsaid
                .iter()
                .find(|u| u.faces == alone)
                .unwrap()
                .why
        };
        assert_eq!(why("F3"), &Why::CurvedEdge(Curve::Circle));
        assert_eq!(why("F28"), &Why::CurvedEdge(Curve::Circle));
        assert_eq!(why("F12"), &Why::Curved(Surface::Cylinder));
        assert_eq!(why("F30"), &Why::InnerLoops(1));
    }

    #[test]
    fn walls_with_the_part_on_the_tools_side_are_listed_not_proposed() {
        // A post stands in this pocket, so inside its walls is not empty.
        let model = Model::parse(&fixture("pocket_post.faces.golden.json")).unwrap();
        let proposals = propose(&model);
        let taken: Vec<&Unsaid> = proposals
            .unsaid
            .iter()
            .filter(|u| matches!(u.why, Why::ToolSideTaken(_)))
            .collect();
        assert!(!taken.is_empty());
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
}
