//! Triangle meshes: reading STL, resting a ball on a triangle, and measuring
//! a point against a closed mesh.
//!
//! A mesh is the one geometry source with no equation. STL carries no units;
//! vertex data is millimetres here. The file's stored facet normals are
//! ignored, because they are unreliable in the wild: normals are recomputed
//! from the vertices wherever one is needed, and nothing here depends on
//! winding order.

use bedev_math::{P3, V3};
use std::fmt;

/// One triangle, three vertices, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tri {
    pub v: [P3; 3],
}

/// Why bytes could not be read as an STL.
#[derive(Clone, Debug, PartialEq)]
pub enum StlError {
    /// Neither a binary file whose length matches its triangle count nor
    /// text that starts with `solid`.
    Unrecognised,
    /// A `vertex` keyword followed by fewer than three coordinates.
    VertexCutShort,
    /// A vertex coordinate that is not a number.
    BadCoordinate(String),
    /// The text holds a number of vertices that is not a multiple of three.
    VertexCount(usize),
    /// A vertex coordinate of this triangle, counted from zero, is infinite
    /// or not a number.
    NotFinite { triangle: usize },
}

impl fmt::Display for StlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StlError::Unrecognised => write!(
                f,
                "not an STL: neither a binary file whose length matches its triangle count nor text starting with 'solid'"
            ),
            StlError::VertexCutShort => {
                write!(f, "STL text: 'vertex' with fewer than 3 coordinates")
            }
            StlError::BadCoordinate(text) => {
                write!(f, "STL text: bad vertex coordinate '{text}'")
            }
            StlError::VertexCount(n) => {
                write!(f, "STL text: vertex count {n} is not a multiple of 3")
            }
            StlError::NotFinite { triangle } => {
                write!(f, "STL: triangle {triangle} has a coordinate that is not finite")
            }
        }
    }
}

impl std::error::Error for StlError {}

/// Read the bytes of an STL file, binary or text, told apart by content.
pub fn parse_stl(bytes: &[u8]) -> Result<Vec<Tri>, StlError> {
    // Binary first: a length that matches the declared triangle count is
    // decisive, and binary files often begin with the bytes "solid" in
    // their free-text header, so the text check cannot go first.
    let tris = if binary_triangle_count(bytes).is_some() {
        parse_stl_binary(bytes)
    } else {
        match std::str::from_utf8(bytes) {
            Ok(text) if text.trim_start().starts_with("solid") => parse_stl_text(text)?,
            _ => return Err(StlError::Unrecognised),
        }
    };
    for (triangle, t) in tris.iter().enumerate() {
        if !t.v.iter().flat_map(|p| arr(*p)).all(f64::is_finite) {
            return Err(StlError::NotFinite { triangle });
        }
    }
    Ok(tris)
}

/// The triangle count a binary STL declares, when the length agrees with it.
fn binary_triangle_count(bytes: &[u8]) -> Option<usize> {
    let count = bytes.get(80..84)?;
    let n = u32::from_le_bytes([count[0], count[1], count[2], count[3]]) as u64;
    (84 + 50 * n == bytes.len() as u64).then_some(n as usize)
}

/// Binary STL: an 80-byte header, a little-endian u32 triangle count, then
/// per triangle twelve little-endian f32 (a normal, ignored, and three
/// vertices) and two attribute bytes. The caller has checked the length.
fn parse_stl_binary(bytes: &[u8]) -> Vec<Tri> {
    let (records, _) = bytes[84..].as_chunks::<50>();
    records
        .iter()
        .map(|record| {
            let coord = |k: usize| {
                let at = 12 + 4 * k;
                let b = [record[at], record[at + 1], record[at + 2], record[at + 3]];
                f32::from_le_bytes(b) as f64
            };
            let vertex = |i: usize| P3::new(coord(3 * i), coord(3 * i + 1), coord(3 * i + 2));
            Tri {
                v: [vertex(0), vertex(1), vertex(2)],
            }
        })
        .collect()
}

/// Text STL: a liberal scan of whitespace-separated tokens that collects
/// `vertex x y z` triples. Every three vertices form one triangle.
/// `endsolid` is not required.
fn parse_stl_text(text: &str) -> Result<Vec<Tri>, StlError> {
    let mut verts: Vec<P3> = Vec::new();
    let mut tokens = text.split_whitespace();
    while let Some(tok) = tokens.next() {
        if tok == "vertex" {
            let mut v = [0.0f64; 3];
            for coord in &mut v {
                let t = tokens.next().ok_or(StlError::VertexCutShort)?;
                *coord = t
                    .parse::<f64>()
                    .map_err(|_| StlError::BadCoordinate(t.to_string()))?;
            }
            verts.push(P3::new(v[0], v[1], v[2]));
        }
    }
    if !verts.len().is_multiple_of(3) {
        return Err(StlError::VertexCount(verts.len()));
    }
    let (triples, _) = verts.as_chunks::<3>();
    Ok(triples.iter().map(|&v| Tri { v }).collect())
}

fn arr(p: P3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

// ---------------------------------------------------------------- ball drop

/// Squared-length floor below which a face normal or an edge is degenerate.
const EPS_AREA: f64 = 1e-12;
/// Floor for the normal's component along the line, below which a face
/// counts as parallel to the line.
const EPS_PARALLEL: f64 = 1e-9;

/// Bring a ball of radius `r` along a line onto one triangle.
///
/// The ball's centre stays on the line through `from` in the direction
/// `axis`, a unit vector, and the ball approaches from the `+axis` side.
/// Returns how far along `axis` from `from` the centre is when the ball
/// comes to rest on the triangle: the greatest such distance at which the
/// ball touches. `None` if the ball passes the triangle without touching.
///
/// Contact is the closed triangle inflated by `r`, in three cases: face,
/// edge and vertex. The answer is the greatest over the cases that apply. A
/// caller taking the greatest over all triangles of a mesh gets the envelope
/// seen from `+axis`, which keeps the centre at least `r` from every
/// triangle, concave regions included.
pub fn drop_ball(tri: &Tri, from: P3, axis: V3, r: f64) -> Option<f64> {
    // Work in a frame whose third direction is `axis` and whose origin is
    // `from`: the line becomes the local third axis, and the answer is the
    // centre's third coordinate.
    let (e1, e2) = across(axis);
    let local = |p: P3| {
        let d = p - from;
        [d.dot(e1), d.dot(e2), d.dot(axis)]
    };
    let [a, b, c] = tri.v.map(local);

    [
        face_drop(a, b, c, r),
        edge_drop(a, b, r),
        edge_drop(b, c, r),
        edge_drop(c, a, r),
        vertex_drop(a, r),
        vertex_drop(b, r),
        vertex_drop(c, r),
    ]
    .into_iter()
    .flatten()
    .reduce(f64::max)
}

/// Two unit vectors that with `axis` make a right-handed orthonormal frame.
/// The first is built from the coordinate direction `axis` leans on least,
/// so the choice is the same wherever it is computed.
fn across(axis: V3) -> (V3, V3) {
    let (x, y, z) = (axis.x.abs(), axis.y.abs(), axis.z.abs());
    let least = if x <= y && x <= z {
        V3::X
    } else if y <= z {
        V3::Y
    } else {
        V3::Z
    };
    let e1 = least
        .cross(axis)
        .unit()
        .expect("the axis of a ball drop is a unit vector");
    (e1, axis.cross(e1))
}

/// Face contact, in the local frame: the ball touches the triangle's
/// interior. The centre sits at `q + r·n`, where `q` is on the plane and `n`
/// is the unit normal on the side the ball comes from. With the centre on
/// the line, `q` is at `(-r·n.0, -r·n.1)` across it. Accepted when `q`
/// projects inside the triangle, which is sound because `n.2 > 0` makes the
/// projection invertible. Faces parallel to the line are skipped: their
/// silhouette belongs to the edge case. Zero-area triangles are skipped:
/// their edges and vertices still take part.
fn face_drop(a: [f64; 3], b: [f64; 3], c: [f64; 3], r: f64) -> Option<f64> {
    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let raw = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    let len2 = raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2];
    if len2 < EPS_AREA {
        return None;
    }
    let len = len2.sqrt();
    let mut n = [raw[0] / len, raw[1] / len, raw[2] / len];
    if n[2] < 0.0 {
        n = [-n[0], -n[1], -n[2]];
    }
    if n[2] < EPS_PARALLEL {
        return None;
    }

    let qx = -r * n[0];
    let qy = -r * n[1];
    if !inside_across(qx, qy, a, b, c) {
        return None;
    }
    // The plane through `a` with normal `n`: n·q = n·a, solved for q.2.
    let n_dot_a = n[0] * a[0] + n[1] * a[1] + n[2] * a[2];
    let qz = (n_dot_a - n[0] * qx - n[1] * qy) / n[2];
    Some(qz + r * n[2])
}

/// Whether a point is inside a triangle, both projected along the line.
/// Edge sign tests, either winding: inside when all three cross products
/// share a sign. The boundary counts as inside, where the edge case finds
/// the same answer anyway.
fn inside_across(px: f64, py: f64, a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> bool {
    let s0 = (b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0]);
    let s1 = (c[0] - b[0]) * (py - b[1]) - (c[1] - b[1]) * (px - b[0]);
    let s2 = (a[0] - c[0]) * (py - c[1]) - (a[1] - c[1]) * (px - c[0]);
    let has_neg = s0 < 0.0 || s1 < 0.0 || s2 < 0.0;
    let has_pos = s0 > 0.0 || s1 > 0.0 || s2 > 0.0;
    !(has_neg && has_pos)
}

/// Edge contact, in the local frame: the centre is on the line at distance
/// `r` from the segment AB, so the line meets the cylinder of radius `r`
/// around the edge. With `w = -A` and `u` the unit edge direction, the
/// squared distance from the centre at `(0, 0, s)` to the edge's line is
/// `|w + s·e|² - ((w + s·e)·u)²`, where `e` is the line's direction, giving
///   `(1 - u.2²)·s² + 2(w.2 - (w·u)·u.2)·s + (|w|² - (w·u)² - r²) = 0`.
/// The larger root is the contact on the side the ball comes from. Edges
/// parallel to the line are skipped: their ends, the vertex case, own them.
/// Accepted when the nearest point of the edge's line is within the segment.
fn edge_drop(a: [f64; 3], b: [f64; 3], r: f64) -> Option<f64> {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if len2 < EPS_AREA {
        return None;
    }
    let len = len2.sqrt();
    let u = [d[0] / len, d[1] / len, d[2] / len];
    let qa = 1.0 - u[2] * u[2];
    if qa < EPS_AREA {
        return None;
    }
    let w = [-a[0], -a[1], -a[2]];
    let w_dot_u = w[0] * u[0] + w[1] * u[1] + w[2] * u[2];
    let w2 = w[0] * w[0] + w[1] * w[1] + w[2] * w[2];
    let qb = 2.0 * (w[2] - w_dot_u * u[2]);
    let qc = w2 - w_dot_u * w_dot_u - r * r;
    let disc = qb * qb - 4.0 * qa * qc;
    if disc < 0.0 {
        return None;
    }
    let s = (-qb + disc.sqrt()) / (2.0 * qa);
    // Where along the edge the point nearest the centre falls.
    let t = (w_dot_u + s * u[2]) / len;
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    Some(s)
}

/// Vertex contact, in the local frame: the ball rests on one point. The
/// centre is `sqrt(r² - d²)` past the vertex, where `d` is the vertex's
/// distance from the line. A miss when `d > r`.
fn vertex_drop(v: [f64; 3], r: f64) -> Option<f64> {
    let d2 = v[0] * v[0] + v[1] * v[1];
    if d2 > r * r {
        return None;
    }
    Some(v[2] + (r * r - d2).sqrt())
}

// ---------------------------------------------------------------- solid

/// A closed triangle mesh that a point can be measured against: how far
/// the point stands from the surface, and on which side.
///
/// The triangles are binned in a grid, so a point near the surface asks
/// only a few of them. The side is decided by a ray along the frame's +z
/// that counts crossings, which needs the mesh closed and nothing of its
/// winding.
pub struct Solid {
    tris: Vec<[[f64; 3]; 3]>,
    lo: [f64; 3],
    cell: f64,
    n: [usize; 3],
    /// The triangles whose box touches each grid cell.
    bins: Vec<Vec<u32>>,
    /// The triangles whose box touches each column of cells along z, for
    /// the ray.
    columns: Vec<Vec<u32>>,
}

/// Cells along the mesh's longest side.
const SOLID_CELLS: f64 = 32.0;

impl fmt::Debug for Solid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Solid({} triangles)", self.tris.len())
    }
}

impl Solid {
    pub fn new(tris: &[Tri]) -> Solid {
        let tris: Vec<[[f64; 3]; 3]> = tris.iter().map(|t| t.v.map(arr)).collect();
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for p in tris.iter().flatten() {
            lo = [0, 1, 2].map(|a| lo[a].min(p[a]));
            hi = [0, 1, 2].map(|a| hi[a].max(p[a]));
        }
        if tris.is_empty() {
            (lo, hi) = ([0.0; 3], [0.0; 3]);
        }
        let longest = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
        let cell = (longest / SOLID_CELLS).max(1e-6);
        let n = [0, 1, 2].map(|a| ((hi[a] - lo[a]) / cell) as usize + 1);
        let mut bins = vec![Vec::new(); n[0] * n[1] * n[2]];
        let mut columns = vec![Vec::new(); n[0] * n[1]];
        let at = |v: f64, a: usize| (((v - lo[a]) / cell) as usize).min(n[a] - 1);
        for (i, t) in tris.iter().enumerate() {
            let span = |a: usize| {
                let (l, h) = t
                    .iter()
                    .fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[a]), h.max(p[a])));
                at(l, a)..=at(h, a)
            };
            for ix in span(0) {
                for iy in span(1) {
                    columns[ix + n[0] * iy].push(i as u32);
                    for iz in span(2) {
                        bins[ix + n[0] * (iy + n[1] * iz)].push(i as u32);
                    }
                }
            }
        }
        Solid {
            tris,
            lo,
            cell,
            n,
            bins,
            columns,
        }
    }

    /// The distance from `p` to the surface: positive outside the solid,
    /// negative inside it.
    pub fn signed_distance(&self, p: P3) -> f64 {
        if self.tris.is_empty() {
            return f64::INFINITY;
        }
        let p = arr(p);
        let c = [0, 1, 2].map(|a| {
            (((p[a] - self.lo[a]) / self.cell).max(0.0) as usize).min(self.n[a] - 1) as i64
        });
        let n = self.n.map(|n| n as i64);
        let mut best = f64::INFINITY;
        // The cells a ring at a time, out from the one nearest `p`. Every
        // cell past ring `r` is at least `r` cells away, so the search
        // stops when what it holds is nearer than that.
        for r in 0..=n[0].max(n[1]).max(n[2]) {
            if best <= (r - 1).max(0) as f64 * self.cell {
                break;
            }
            for dz in -r..=r {
                for dy in -r..=r {
                    let whole_row = dz.abs() == r || dy.abs() == r;
                    let mut dx = -r;
                    while dx <= r {
                        let (x, y, z) = (c[0] + dx, c[1] + dy, c[2] + dz);
                        if (0..n[0]).contains(&x)
                            && (0..n[1]).contains(&y)
                            && (0..n[2]).contains(&z)
                        {
                            let cell = x + n[0] * (y + n[1] * z);
                            for &i in &self.bins[cell as usize] {
                                best = best.min(dist_point_tri(p, &self.tris[i as usize]));
                            }
                        }
                        // Inside the ring's face only its two ends are on the ring.
                        dx += if whole_row || r == 0 { 1 } else { 2 * r };
                    }
                }
            }
        }
        if self.holds(p) {
            -best
        } else {
            best
        }
    }

    /// Whether `p` is inside: a ray along +z crosses the surface an odd
    /// number of times. The ray is moved a hair off `p` so it does not run
    /// down an edge two triangles share; a point within that hair of a wall
    /// can read either side, and is on the surface for any use of the sign.
    fn holds(&self, p: [f64; 3]) -> bool {
        let (x, y) = (p[0] + 1.37e-5, p[1] + 2.11e-5);
        let (fx, fy) = ((x - self.lo[0]) / self.cell, (y - self.lo[1]) / self.cell);
        if fx < 0.0 || fy < 0.0 || fx as usize >= self.n[0] || fy as usize >= self.n[1] {
            return false;
        }
        let mut crossings = 0;
        for &i in &self.columns[fx as usize + self.n[0] * fy as usize] {
            let [a, b, c] = self.tris[i as usize];
            let side =
                |u: [f64; 3], v: [f64; 3]| (v[0] - u[0]) * (y - u[1]) - (v[1] - u[1]) * (x - u[0]);
            let (w0, w1, w2) = (side(b, c), side(c, a), side(a, b));
            let area = w0 + w1 + w2;
            let within = (w0 > 0.0 && w1 > 0.0 && w2 > 0.0) || (w0 < 0.0 && w1 < 0.0 && w2 < 0.0);
            if within && (w0 * a[2] + w1 * b[2] + w2 * c[2]) / area > p[2] {
                crossings += 1;
            }
        }
        crossings % 2 == 1
    }
}

/// The distance from a point to a triangle: to its face where the point
/// stands over it, to the nearest edge or corner otherwise.
fn dist_point_tri(p: [f64; 3], t: &[[f64; 3]; 3]) -> f64 {
    let sub = |u: [f64; 3], v: [f64; 3]| [u[0] - v[0], u[1] - v[1], u[2] - v[2]];
    let dot = |u: [f64; 3], v: [f64; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let cross = |u: [f64; 3], v: [f64; 3]| {
        [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]
    };
    let [a, b, c] = *t;
    let n = cross(sub(b, a), sub(c, a));
    let nn = dot(n, n);
    if nn > EPS_AREA {
        // Over the face: the foot of the perpendicular is inside all three edges.
        let inside = |u: [f64; 3], v: [f64; 3]| dot(cross(sub(v, u), sub(p, u)), n) >= 0.0;
        if inside(a, b) && inside(b, c) && inside(c, a) {
            return dot(sub(p, a), n).abs() / nn.sqrt();
        }
    }
    let to_edge = |u: [f64; 3], v: [f64; 3]| {
        let (e, w) = (sub(v, u), sub(p, u));
        let ee = dot(e, e);
        let s = if ee > 0.0 {
            (dot(w, e) / ee).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = sub(w, [e[0] * s, e[1] * s, e[2] * s]);
        dot(d, d).sqrt()
    };
    to_edge(a, b).min(to_edge(b, c)).min(to_edge(c, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: f64 = 3.0;

    fn tri(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> Tri {
        let p = |v: [f64; 3]| P3::new(v[0], v[1], v[2]);
        Tri {
            v: [p(a), p(b), p(c)],
        }
    }

    /// A drop along +z down the line through `(x, y, 0)`.
    fn drop_z(t: &Tri, x: f64, y: f64) -> Option<f64> {
        drop_ball(t, P3::new(x, y, 0.0), V3::Z, R)
    }

    #[test]
    fn a_ball_rests_its_radius_above_a_face_square_to_the_line() {
        let t = tri([0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [0.0, 10.0, 5.0]);
        let s = drop_z(&t, 2.0, 2.0).unwrap();
        assert!((s - 8.0).abs() < 1e-12, "s = {s}");
    }

    #[test]
    fn a_ball_on_a_45_degree_face_rests_root_two_radii_above_it() {
        // The plane z = x. Over (5, 2) the contact is at x = 5 + r/√2, so
        // the centre is at 5 + 2·r/√2 = 5 + r·√2.
        let t = tri([0.0, 0.0, 0.0], [10.0, 0.0, 10.0], [0.0, 10.0, 0.0]);
        let t2 = tri([10.0, 0.0, 10.0], [10.0, 10.0, 10.0], [0.0, 10.0, 0.0]);
        let s = [&t, &t2]
            .into_iter()
            .filter_map(|t| drop_z(t, 5.0, 2.0))
            .fold(f64::NEG_INFINITY, f64::max);
        let expect = 5.0 + R * 2.0f64.sqrt();
        assert!((s - expect).abs() < 1e-9, "s = {s}, expect {expect}");
    }

    #[test]
    fn a_ball_over_a_ridge_rides_the_cylinder_around_its_edge() {
        // Two 45° faces meeting at the ridge y = 5, z = 5. Over the ridge
        // the centre is the ridge plus r. Off it by δ < r across the ridge,
        // the centre is at ridge + sqrt(r² - δ²).
        let tris = [
            tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 5.0, 5.0]),
            tri([0.0, 0.0, 0.0], [10.0, 5.0, 5.0], [0.0, 5.0, 5.0]),
            tri([0.0, 5.0, 5.0], [10.0, 5.0, 5.0], [10.0, 10.0, 0.0]),
            tri([0.0, 5.0, 5.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
        ];
        let drop = |x: f64, y: f64| {
            tris.iter()
                .filter_map(|t| drop_z(t, x, y))
                .fold(f64::NEG_INFINITY, f64::max)
        };

        let over = drop(5.0, 5.0);
        assert!((over - (5.0 + R)).abs() < 1e-9, "over ridge: {over}");

        let delta = 1.5;
        let off = drop(5.0, 5.0 + delta);
        let expect = 5.0 + (R * R - delta * delta).sqrt();
        assert!(
            (off - expect).abs() < 1e-9,
            "off ridge: {off} expect {expect}"
        );
    }

    #[test]
    fn a_ball_over_an_apex_rests_on_the_vertex() {
        let t = tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [5.0, 5.0, 8.0]);
        let over = drop_z(&t, 5.0, 5.0).unwrap();
        assert!((over - 11.0).abs() < 1e-9, "over apex: {over}");

        let d = 2.0;
        let near = drop_z(&t, 5.0 + d, 5.0).unwrap();
        let vertex_only = 8.0 + (R * R - d * d).sqrt();
        assert!(
            near >= vertex_only - 1e-9,
            "near apex: {near} >= {vertex_only}"
        );

        // Farther than r from every part of the triangle: no contact.
        assert!(drop_z(&t, 5.0, 20.0).is_none());
    }

    #[test]
    fn a_zero_area_triangle_still_holds_the_ball_on_its_edges() {
        let t = tri([0.0, 0.0, 4.0], [5.0, 0.0, 4.0], [10.0, 0.0, 4.0]);
        let s = drop_z(&t, 5.0, 0.0).unwrap();
        assert!((s - 7.0).abs() < 1e-12, "s = {s}");
    }

    #[test]
    fn along_any_axis_the_ball_rests_touching_and_is_clear_beyond() {
        let t = tri([0.0, 0.0, 0.0], [10.0, 0.0, 3.0], [2.0, 8.0, -1.0]);
        let local = t.v.map(arr);
        let axes = [
            V3::Z,
            V3::new(0.6, 0.0, 0.8),
            V3::new(0.0, -1.0, 0.0),
            V3::new(1.0 / 3.0, 2.0 / 3.0, -2.0 / 3.0),
            V3::new(-0.8, 0.6, 0.0),
        ];
        let (mut hits, mut misses) = (0, 0);
        for axis in axes {
            for i in -4..=4 {
                for j in -4..=4 {
                    for k in [-3.0, 2.0] {
                        let from = P3::new(4.0 + 2.5 * i as f64, 3.0 + 2.5 * j as f64, k);
                        let gap = |s: f64| dist_point_tri(arr(from + axis * s), &local);
                        match drop_ball(&t, from, axis, R) {
                            Some(s) => {
                                hits += 1;
                                assert!((gap(s) - R).abs() < 1e-9, "resting gap {}", gap(s));
                                for beyond in [0.01, 0.5, 4.0, 50.0] {
                                    assert!(gap(s + beyond) > R, "not clear at +{beyond}");
                                }
                            }
                            None => {
                                misses += 1;
                                for step in -400..=400 {
                                    let s = step as f64 * 0.1;
                                    assert!(gap(s) > R - 1e-9, "a miss touches at {s}");
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(hits > 50 && misses > 50, "{hits} hits, {misses} misses");
    }

    #[test]
    fn turning_the_triangle_and_the_line_together_changes_nothing() {
        // The same drop seen in a frame turned a quarter turn about x:
        // (x, y, z) becomes (x, -z, y), so +z becomes -y.
        let turn = |v: [f64; 3]| [v[0], -v[2], v[1]];
        let (a, b, c) = ([0.0, 0.0, 0.0], [10.0, 0.0, 3.0], [2.0, 8.0, -1.0]);
        let plain = tri(a, b, c);
        let turned = tri(turn(a), turn(b), turn(c));
        let minus_y = V3::new(0.0, -1.0, 0.0);
        for (x, y) in [(3.0, 2.0), (9.5, 1.0), (-1.0, -1.0), (2.0, 9.0)] {
            let along_z = drop_ball(&plain, P3::new(x, y, 0.0), V3::Z, R).unwrap();
            let along_y = drop_ball(&turned, P3::new(x, 0.0, y), minus_y, R).unwrap();
            assert!((along_z - along_y).abs() < 1e-12, "{along_z} vs {along_y}");
        }
    }

    const TEXT_STL: &str = "solid tent\n\
        facet normal 0 0 1\n\
         outer loop\n\
          vertex 0 0 0\n\
          vertex 10 0 0\n\
          vertex 10 5 5\n\
         endloop\n\
        endfacet\n\
        endsolid tent\n";

    fn binary_stl(verts: [[f32; 3]; 3]) -> Vec<u8> {
        let mut bytes = b"solid in a binary header".to_vec();
        bytes.resize(80, 0);
        bytes.extend_from_slice(&1u32.to_le_bytes());
        for _ in 0..3 {
            bytes.extend_from_slice(&0f32.to_le_bytes()); // the stored normal
        }
        for c in verts.into_iter().flatten() {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        bytes.extend_from_slice(&[0u8; 2]); // the attribute bytes
        bytes
    }

    #[test]
    fn text_and_binary_stl_read_to_the_same_triangle() {
        let expect = vec![tri([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 5.0, 5.0])];
        assert_eq!(parse_stl(TEXT_STL.as_bytes()).unwrap(), expect);
        // The binary header starts with "solid": the length decides.
        let bytes = binary_stl([[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 5.0, 5.0]]);
        assert_eq!(parse_stl(&bytes).unwrap(), expect);
    }

    #[test]
    fn a_broken_stl_is_refused_with_its_reason() {
        let stl = |text: &str| parse_stl(text.as_bytes());
        assert_eq!(
            stl("solid bad\nvertex 0 0 0\nvertex 1 0 0\nendsolid bad\n"),
            Err(StlError::VertexCount(2))
        );
        assert_eq!(stl("solid bad\nvertex 0 0"), Err(StlError::VertexCutShort));
        assert_eq!(
            stl("solid bad\nvertex 0 zero 0\n"),
            Err(StlError::BadCoordinate("zero".to_string()))
        );
        assert_eq!(stl("not a mesh"), Err(StlError::Unrecognised));
        assert_eq!(
            parse_stl(&binary_stl([
                [0.0, 0.0, 0.0],
                [f32::NAN, 0.0, 0.0],
                [1.0, 1.0, 0.0]
            ])),
            Err(StlError::NotFinite { triangle: 0 })
        );
    }

    /// A box 10 x 20 x 30 as twelve triangles, wound any way.
    fn box_solid() -> Solid {
        let c = |i: usize| {
            let pick = |bit: usize, size: f64| if i & bit != 0 { size } else { 0.0 };
            [pick(1, 10.0), pick(2, 20.0), pick(4, 30.0)]
        };
        let quads = [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ];
        let tris: Vec<Tri> = quads
            .iter()
            .flat_map(|q| {
                [
                    tri(c(q[0]), c(q[1]), c(q[2])),
                    tri(c(q[0]), c(q[2]), c(q[3])),
                ]
            })
            .collect();
        Solid::new(&tris)
    }

    #[test]
    fn a_solid_measures_a_point_from_its_surface_and_knows_the_side() {
        let s = box_solid();
        let check = |p: [f64; 3], want: f64| {
            let got = s.signed_distance(P3::new(p[0], p[1], p[2]));
            assert!((got - want).abs() < 1e-9, "{got} is not {want}");
        };
        check([5.0, 10.0, 33.0], 3.0); // over the top face
        check([5.0, 10.0, 29.0], -1.0); // a millimetre under it
        check([5.0, 10.0, 15.0], -5.0); // the middle: the nearest wall
        check([13.0, 24.0, 15.0], 5.0); // off an edge, 3-4-5
        check([-60.0, 10.0, 15.0], 60.0); // far outside the grid
        check([5.0, 10.0, -2.0], 2.0); // under the bottom
    }
}
