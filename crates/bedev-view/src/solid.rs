//! The solid the viewport turns: a cube, as triangles with a normal each.

/// Floats to a vertex: where it is, then which way its face looks.
pub const FLOATS: usize = 6;

/// The faces of the cube: the way each looks, and the two ways along it.
const FACES: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
    ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
    ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
];

/// The corners of one face as two triangles, counter-clockwise from outside.
const CORNERS: [(f32, f32); 6] = [
    (-1.0, -1.0),
    (1.0, -1.0),
    (1.0, 1.0),
    (-1.0, -1.0),
    (1.0, 1.0),
    (-1.0, 1.0),
];

/// The cube's vertices: where each is, then which way its face looks.
fn corners() -> Vec<[f32; FLOATS]> {
    let mut corners = Vec::new();
    for (normal, u, v) in FACES {
        for (a, b) in CORNERS {
            corners.push(std::array::from_fn(|i| match i {
                0..3 => normal[i] + a * u[i] + b * v[i],
                _ => normal[i - 3],
            }));
        }
    }
    corners
}

/// The cube's vertices as bytes, [`FLOATS`] floats to each.
pub fn vertices() -> Vec<u8> {
    corners()
        .into_iter()
        .flatten()
        .flat_map(f32::to_ne_bytes)
        .collect()
}

/// How many vertices [`vertices`] gives.
pub const COUNT: u32 = (FACES.len() * CORNERS.len()) as u32;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vertex_is_a_corner_of_the_cube_on_the_face_its_normal_names() {
        let corners = corners();
        assert_eq!(corners.len(), COUNT as usize);
        assert_eq!(vertices().len(), corners.len() * FLOATS * 4);
        for vertex in corners {
            let (at, normal) = vertex.split_at(3);
            assert!(at.iter().all(|c| c.abs() == 1.0), "{at:?}");
            let along: f32 = at.iter().zip(normal).map(|(a, n)| a * n).sum();
            assert_eq!(along, 1.0, "{at:?} {normal:?}");
        }
    }

    #[test]
    fn every_triangle_winds_counter_clockwise_seen_from_outside() {
        let corners = corners();
        for [a, b, c] in corners.as_chunks::<3>().0 {
            let ab: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
            let ac: [f32; 3] = std::array::from_fn(|i| c[i] - a[i]);
            let cross = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            let out: f32 = (0..3).map(|i| cross[i] * a[3 + i]).sum();
            assert!(out > 0.0, "{a:?} {b:?} {c:?}");
        }
    }
}
