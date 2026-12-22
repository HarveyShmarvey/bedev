//! What holds the part, as the 3D view draws it: each fixture of a setup
//! a solid seen through, with its edges drawn over it.
//!
//! The solids are the core's, in the part's frame, as
//! [`bedev_project::Setup::solids`] gives them. Nothing here says where a
//! fixture stands: it is drawn where the core says it is.

use bedev_math::{Portable as _, P3, V3};
use bedev_project::{Line, Project};
use bedev_verify::Solid;

use crate::scene::Shape;

/// How many flat sides a cylinder is drawn with.
const SIDES: usize = 48;

/// How many lines are drawn along a cylinder, from one end to the other.
const ALONG: usize = 4;

/// A fixture as the part draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stood {
    /// The setup it is of, by its place among the project's.
    pub setup: usize,
    /// Its statement, by its place in the outline.
    pub statement: Option<usize>,
    /// Which of the part's shapes its faces are, and which its edges.
    pub faces: usize,
    pub edges: usize,
}

/// One fixture to be made a shape of: the setup it is of, its statement,
/// and its solid in the part's frame.
pub struct Held {
    pub setup: usize,
    pub statement: Option<usize>,
    pub solid: Solid,
}

/// Every fixture of a project, in the order the text declares them.
pub fn held(project: &Project) -> Vec<Held> {
    let all = (0..).map_while(|index| project.fixture(index));
    all.enumerate()
        .filter_map(|(index, (setup, fixture))| {
            let of = &project.setups[setup];
            let nth = of.fixtures.iter().position(|f| f.name == fixture.name)?;
            Some(Held {
                setup,
                statement: project.statement(Line::Fixture, index),
                solid: of.solids().swap_remove(nth),
            })
        })
        .collect()
}

fn floats(p: P3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// Adds a flat face of four corners, counter-clockwise from outside,
/// that looks along `out`.
fn face(shape: &mut Shape, corners: [P3; 4], out: V3) {
    let first = shape.vertices.len() as u32;
    for corner in corners {
        let [x, y, z] = floats(corner);
        shape
            .vertices
            .push([x, y, z, out.x as f32, out.y as f32, out.z as f32]);
    }
    shape
        .indices
        .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
}

/// Adds a line from `a` to `b`.
fn line(shape: &mut Shape, a: P3, b: P3) {
    for p in [a, b] {
        let [x, y, z] = floats(p);
        shape.indices.push(shape.vertices.len() as u32);
        shape.vertices.push([x, y, z, 0.0, 0.0, 0.0]);
    }
}

/// Two directions of unit length square to `axis` and to each other, so
/// that the first, the second and the axis are right-handed.
fn across(axis: V3) -> (V3, V3) {
    // The direction of the frame the axis leans least along.
    let lean = [axis.x.abs(), axis.y.abs(), axis.z.abs()];
    let least = if lean[0] <= lean[1] && lean[0] <= lean[2] {
        V3::X
    } else if lean[1] <= lean[2] {
        V3::Y
    } else {
        V3::Z
    };
    let u = axis.cross(least);
    let u = u * (1.0 / u.dot(u).sqrt());
    (u, axis.cross(u))
}

/// A solid's faces, as triangles lit by their normals, and its edges, as
/// lines.
pub fn shapes(solid: &Solid) -> (Shape, Shape) {
    let mut faces = Shape {
        lines: false,
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let mut edges = Shape {
        lines: true,
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    match solid {
        Solid::Box {
            centre,
            along,
            half,
        } => {
            let corner = |signs: [f64; 3]| {
                let mut at = *centre;
                for a in 0..3 {
                    at = at + along[a] * (signs[a] * half[a]);
                }
                at
            };
            for a in 0..3 {
                let (b, c) = ((a + 1) % 3, (a + 2) % 3);
                // The handedness of the box's three directions says which
                // way round a face is seen from outside.
                let right = along[a].cross(along[b]).dot(along[c]) >= 0.0;
                for side in [1.0, -1.0] {
                    let at = |sb: f64, sc: f64| {
                        let mut signs = [0.0; 3];
                        signs[a] = side;
                        signs[b] = sb;
                        signs[c] = sc;
                        corner(signs)
                    };
                    let mut round = [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)];
                    if (side > 0.0) != right {
                        round.reverse();
                    }
                    face(&mut faces, round, along[a] * side);
                    // Each edge along `c` is drawn once, with this face.
                    if side > 0.0 {
                        for sb in [-1.0, 1.0] {
                            for sa in [-1.0, 1.0] {
                                let end = |sc: f64| {
                                    let mut signs = [0.0; 3];
                                    signs[a] = sa;
                                    signs[b] = sb;
                                    signs[c] = sc;
                                    corner(signs)
                                };
                                line(&mut edges, end(-1.0), end(1.0));
                            }
                        }
                    }
                }
            }
        }
        Solid::Cylinder {
            base,
            axis,
            radius,
            height,
        } => {
            let (u, v) = across(*axis);
            let out = |side: usize| {
                let turn = std::f64::consts::TAU * (side % SIDES) as f64 / SIDES as f64;
                let (sin, cos) = turn.psin_cos();
                u * cos + v * sin
            };
            let top = *base + *axis * *height;
            for side in 0..SIDES {
                let (a, b) = (out(side), out(side + 1));
                let (ra, rb) = (a * *radius, b * *radius);
                // The wall, each corner looking straight out from the
                // axis so that it is lit as a round one.
                let first = faces.vertices.len() as u32;
                for (p, n) in [
                    (*base + ra, a),
                    (*base + rb, b),
                    (top + rb, b),
                    (top + ra, a),
                ] {
                    let [x, y, z] = floats(p);
                    faces
                        .vertices
                        .push([x, y, z, n.x as f32, n.y as f32, n.z as f32]);
                }
                faces
                    .indices
                    .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
                // The two ends, a slice of each.
                face(&mut faces, [top, top + ra, top + rb, top], *axis);
                face(&mut faces, [*base, *base + rb, *base + ra, *base], -*axis);
                line(&mut edges, *base + ra, *base + rb);
                line(&mut edges, top + ra, top + rb);
                if side % (SIDES / ALONG) == 0 {
                    line(&mut edges, *base + ra, top + ra);
                }
            }
        }
    }
    (faces, edges)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle of a solid's faces is seen counter-clockwise from
    /// outside it, and every corner of its faces and its edges is on it.
    fn sound(solid: &Solid, middle: P3) {
        let (faces, edges) = shapes(solid);
        assert!(!faces.lines && edges.lines);
        assert_eq!(faces.indices.len() % 3, 0);
        assert_eq!(edges.indices.len() % 2, 0);
        let at = |v: &[f32; 6]| P3::new(v[0] as f64, v[1] as f64, v[2] as f64);
        for shape in [&faces, &edges] {
            for vertex in &shape.vertices {
                let off = solid.distance(at(vertex));
                assert!(off.abs() < 1e-3, "{off} off the solid");
            }
        }
        let mut area = 0.0;
        for corners in faces.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|n| &faces.vertices[corners[n] as usize]);
            let normal = (at(b) - at(a)).cross(at(c) - at(a));
            area += normal.dot(normal).sqrt() / 2.0;
            // A sliver of an end has two corners at one place.
            if normal.dot(normal) < 1e-9 {
                continue;
            }
            let outward = at(a) - middle;
            assert!(normal.dot(outward) > 0.0, "a face looks inward");
            let lit = V3::new(a[3] as f64, a[4] as f64, a[5] as f64);
            assert!(lit.dot(normal) > 0.0, "a face is lit from inside");
        }
        let whole = match solid {
            Solid::Box { half, .. } => {
                8.0 * (half[0] * half[1] + half[1] * half[2] + half[2] * half[0])
            }
            Solid::Cylinder { radius, height, .. } => {
                std::f64::consts::TAU * radius * (radius + height)
            }
        };
        assert!((area - whole).abs() < whole * 0.01, "{area} of {whole}");
    }

    #[test]
    fn a_fixtures_faces_look_outward_and_lie_on_its_solid_however_it_is_turned() {
        let straight = [V3::X, V3::Y, V3::Z];
        // Turned a quarter about x, and mirrored: left-handed directions.
        let turned = [V3::X, V3::Z, -V3::Y];
        let mirrored = [V3::X, V3::Y, -V3::Z];
        for along in [straight, turned, mirrored] {
            let centre = P3::new(10.0, -4.0, 3.0);
            let solid = Solid::Box {
                centre,
                along,
                half: [5.0, 2.0, 8.0],
            };
            sound(&solid, centre);
            let (_, edges) = shapes(&solid);
            assert_eq!(edges.indices.len(), 24, "a box has twelve edges");
        }
        let lean = V3::new(1.0, 2.0, 2.0) * (1.0 / 3.0);
        for axis in [V3::Z, -V3::X, V3::Y, lean] {
            let base = P3::new(-12.0, 50.0, -20.0);
            let solid = Solid::Cylinder {
                base,
                axis,
                radius: 6.0,
                height: 20.0,
            };
            sound(&solid, base + axis * 10.0);
        }
    }

    #[test]
    fn every_fixture_is_held_in_its_setup_in_the_order_the_text_declares_them() {
        let text = "units mm
stock Box(w=100, l=60, h=20, x=0, y=0, z=-20)
setup Top(offset=G54, sits=0 0 0)
setup Side(offset=G55, sits=0 0 0, x=1 0 0, z=0 -1 0)
fixture Stop Cylinder(setup=Side, dia=12, h=20, base=-12 30 -40, axis=0 0 1)
fixture Jaw Box(setup=Top, w=150, l=30, h=40, x=-25, y=-30, z=-48)
";
        let project = Project::read(text).unwrap();
        let held = held(&project);
        assert_eq!(held.iter().map(|h| h.setup).collect::<Vec<_>>(), [1, 0]);
        let lines: Vec<_> = held
            .iter()
            .map(|h| project.statements[h.statement.unwrap()].first)
            .collect();
        assert_eq!(lines, [5, 6]);
        // The solids are the core's, in the part's frame: the side's
        // stop, written along the machine's z, lies along the part's.
        assert_eq!(held[0].solid, project.setups[1].solids()[0]);
        assert_eq!(held[1].solid, project.setups[0].solids()[0]);
    }
}
