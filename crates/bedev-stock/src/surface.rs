//! The stock's surface, drawn from the field as triangles.
//!
//! One vertex is placed in each cube of eight neighbouring cell centres
//! whose values do not agree in sign, at the centroid of the crossings on
//! the cube's edges. One quad joins the four cubes around each edge between
//! neighbouring cell centres that changes sign. A vertex is shared by every
//! quad that touches its cube, so the mesh is closed.
//!
//! Walking the bricks alone finds every crossing. The field is 1-Lipschitz
//! and neighbouring cell centres are one cell apart, so their values differ
//! by at most a cell, while the band is wider than that either side. Both
//! ends of an edge that changes sign are therefore inside the band, and
//! inside bricks. The one exception is at the faces of the cube the field
//! is kept in, where the blank's longest edge ends: outside reads as air by
//! rule and not by measurement, so an edge that starts one cell outside
//! belongs to the brick of its other end. A wall standing on such a face
//! is placed to within about a third of a cell.
//!
//! The mesh is a picture of the field. Nothing is measured from it.

use crate::{side_by_side, to_point, Changed, Stock};
use bedev_math::{P3, V3};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// The surface as one closed mesh. `normals[i]` belongs to `verts[i]` and
/// points out of the material.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub verts: Vec<P3>,
    pub normals: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
}

/// One brick's share of the surface: its vertices, with the cube of cell
/// centres each stands in, and triangles that index them. A vertex on a
/// brick's face is in both bricks' pieces, at the same place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfacePiece {
    pub cubes: Vec<[i32; 3]>,
    pub verts: Vec<P3>,
    pub normals: Vec<V3>,
    pub tris: Vec<[u32; 3]>,
}

/// The surface in pieces, keyed by the cell index of each brick's least
/// corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfacePieces {
    pub pieces: BTreeMap<[usize; 3], Arc<SurfacePiece>>,
}

/// A cube's twelve edges as pairs of corners, corners counted x fastest.
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

const CORNER: [[i32; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];

/// One closed mesh of the pieces of every brick, in the order of their
/// bricks. A cube two bricks both place a vertex in gets one vertex.
fn joined<'a>(pieces: impl Iterator<Item = &'a SurfacePiece>) -> Surface {
    let mut vert_of: HashMap<[i32; 3], u32> = HashMap::new();
    let mut out = Surface::default();
    for piece in pieces {
        let at: Vec<u32> = (0..piece.verts.len())
            .map(|n| {
                *vert_of.entry(piece.cubes[n]).or_insert_with(|| {
                    out.verts.push(piece.verts[n]);
                    out.normals.push(piece.normals[n]);
                    out.verts.len() as u32 - 1
                })
            })
            .collect();
        out.tris
            .extend(piece.tris.iter().map(|t| t.map(|v| at[v as usize])));
    }
    out
}

impl Stock {
    /// The surface of the material as one closed mesh.
    pub fn surface(&self) -> Surface {
        joined(self.surface_pieces(None).pieces.values().map(|p| &**p))
    }

    /// The surface of a solid, drawn as [`Stock::surface`] draws the
    /// stock's: from the solid's distance at this stock's cell centres,
    /// clamped to its band. What of the solid lies outside the cube the
    /// field is kept in is not drawn, and the surface closes on the cube's
    /// faces there.
    ///
    /// `solid` is the solid's signed distance, negative inside. It must
    /// not change by more than the distance moved and `unsteady_by` more,
    /// in millimetres: cubes whose distance at the centre puts all of
    /// them past the band are not measured. The surface is closed where
    /// `unsteady_by` is less than a cell.
    pub fn surface_of(&self, solid: &(dyn Fn(P3) -> f64 + Sync), unsteady_by: f64) -> Surface {
        let held = self.holding(solid, unsteady_by);
        // In the order of [`Stock::surface_pieces`], for the same numbering.
        let mut leaves = held.leaves();
        leaves.sort_unstable();
        let pieces = side_by_side(leaves.len(), |n| held.piece(leaves[n]));
        joined(pieces.iter())
    }

    /// The surface a brick at a time. With the pieces of another stock
    /// and where this one differs from it (`changed_from`), a brick out of
    /// reach of every difference keeps its piece, shared and not copied.
    pub fn surface_pieces(&self, earlier: Option<(&SurfacePieces, &Changed)>) -> SurfacePieces {
        let mut pieces = BTreeMap::new();
        for lmin in self.leaves() {
            if let Some((old, changed)) = earlier {
                // A piece reads its brick's cells, one cell past them for
                // the cubes, and one more for the normals: three cells a
                // side, under six along the diagonal.
                let lo = [0, 1, 2].map(|a| self.origin[a] + lmin[a] as f64 * self.cell);
                let hi = lo.map(|v| v + 8.0 * self.cell);
                let reach = self.tau + 6.0 * self.cell;
                if let (Some(piece), false) =
                    (old.pieces.get(&lmin), changed.touches(lo, hi, reach))
                {
                    pieces.insert(lmin, piece.clone());
                    continue;
                }
            }
            pieces.insert(lmin, Arc::new(self.piece(lmin)));
        }
        SurfacePieces { pieces }
    }

    /// The piece of the brick whose least corner is cell `lmin`: the quads
    /// of the sign-changing edges that start in it.
    fn piece(&self, lmin: [usize; 3]) -> SurfacePiece {
        // The brick's cells and one more on every side, read once.
        let mut block = [0f32; 1000];
        for dk in -1..9isize {
            for dj in -1..9isize {
                for di in -1..9isize {
                    block[(((dk + 1) * 10 + (dj + 1)) * 10 + (di + 1)) as usize] = self.sample(
                        lmin[0] as isize + di,
                        lmin[1] as isize + dj,
                        lmin[2] as isize + dk,
                    );
                }
            }
        }
        let at = |d: [i32; 3]| -> f32 {
            block[(((d[2] + 1) * 10 + (d[1] + 1)) * 10 + (d[0] + 1)) as usize]
        };

        let mut piece = SurfacePiece::default();
        // The vertex of each cube from one cell before the brick to its
        // last cell, placed when a quad first asks for it.
        let mut vert_of = [u32::MAX; 729];
        let mut vertex = |piece: &mut SurfacePiece, d: [i32; 3]| -> u32 {
            let slot = (((d[2] + 1) * 9 + (d[1] + 1)) * 9 + (d[0] + 1)) as usize;
            if vert_of[slot] != u32::MAX {
                return vert_of[slot];
            }
            let v = CORNER.map(|off| f64::from(at([d[0] + off[0], d[1] + off[1], d[2] + off[2]])));
            // The centroid of the cube's crossings, from its least corner.
            let mut sum = [0f64; 3];
            let mut crossings = 0f64;
            for (a, b) in EDGES {
                if (v[a] < 0.0) == (v[b] < 0.0) {
                    continue;
                }
                // The signs differ, so the values do.
                let t = v[a] / (v[a] - v[b]);
                for (axis, total) in sum.iter_mut().enumerate() {
                    let (ca, cb) = (f64::from(CORNER[a][axis]), f64::from(CORNER[b][axis]));
                    *total += ca + t * (cb - ca);
                }
                crossings += 1.0;
            }
            let cube = [0, 1, 2].map(|a| lmin[a] as i32 + d[a]);
            let p = to_point(
                self.lattice_point([0, 1, 2].map(|a| f64::from(cube[a]) + sum[a] / crossings)),
            );
            // The normal is the field's own slope at the vertex, by
            // central difference over one cell.
            let h = self.cell;
            let slope = |step: V3| f64::from(self.value(p + step) - self.value(p + (-step)));
            let g = V3::new(slope(V3::X * h), slope(V3::Y * h), slope(V3::Z * h));
            // A level patch of the clamped field has no slope to read.
            // Any unit vector serves there; it must only not be NaN.
            piece.normals.push(g.unit().unwrap_or(V3::Z));
            piece.cubes.push(cube);
            piece.verts.push(p);
            vert_of[slot] = piece.verts.len() as u32 - 1;
            vert_of[slot]
        };

        for a in 0..3usize {
            // An edge along `a` that starts one cell before the brick is
            // this brick's only where that cell is outside the cube.
            let first = if lmin[a] == 0 { -1 } else { 0 };
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            for da in first..8i32 {
                for db in 0..8i32 {
                    for dc in 0..8i32 {
                        let mut d = [0i32; 3];
                        d[a] = da;
                        d[b] = db;
                        d[c] = dc;
                        let mut d1 = d;
                        d1[a] += 1;
                        let (v0, v1) = (at(d), at(d1));
                        if (v0 < 0.0) == (v1 < 0.0) {
                            continue;
                        }
                        // One quad joining the four cubes around the edge.
                        // Taken in this order it faces out of the material
                        // when the material is at the edge's start, and
                        // reversed when it is at the end.
                        let q = [(-1, -1), (0, -1), (0, 0), (-1, 0)].map(|(ob, oc)| {
                            let mut cube = d;
                            cube[b] += ob;
                            cube[c] += oc;
                            vertex(&mut piece, cube)
                        });
                        let (x, y, z, w) = if v0 < 0.0 {
                            (q[0], q[1], q[2], q[3])
                        } else {
                            (q[0], q[3], q[2], q[1])
                        };
                        piece.tris.push([x, y, z]);
                        piece.tris.push([x, z, w]);
                    }
                }
            }
        }
        piece
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sweep::tests::{ball, pose};
    use crate::tests::{block, path, slot};

    /// Every edge of a closed mesh is used once in each direction.
    fn assert_closed(s: &Surface) {
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &s.tris {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                assert_ne!(a, b);
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        for (&(a, b), &n) in &edges {
            assert_eq!(n, 1, "edge {a}-{b} is used {n} times one way");
            assert_eq!(edges.get(&(b, a)), Some(&1), "edge {a}-{b} has no partner");
        }
    }

    /// Six times the volume the mesh encloses, positive when its
    /// triangles face outward.
    fn volume(s: &Surface) -> f64 {
        let at = |i: u32| s.verts[i as usize] - P3::ORIGIN;
        let six: f64 = s
            .tris
            .iter()
            .map(|t| at(t[0]).dot(at(t[1]).cross(at(t[2]))))
            .sum();
        six / 6.0
    }

    #[test]
    fn the_surface_of_a_blank_is_closed_and_holds_the_blank() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let s = stock.surface();
        assert_closed(&s);
        assert_eq!(s.verts.len(), s.normals.len());
        // Rounded edges and walls on the cube's faces cost a little.
        let v = volume(&s);
        assert!(
            (v - 16.0 * 12.0 * 8.0).abs() < 0.06 * 16.0 * 12.0 * 8.0,
            "{v}"
        );
        for (p, n) in s.verts.iter().zip(&s.normals) {
            assert!(stock.distance_at(*p).abs() <= stock.cell(), "{p:?}");
            assert!((n.length() - 1.0).abs() < 1e-9);
        }
        // On the top face, away from the edges, the surface faces up.
        let top: Vec<&V3> = (s.verts.iter().zip(&s.normals))
            .filter(|(p, _)| p.z > -0.3 && p.x > 2.0 && p.x < 14.0 && p.y > 2.0 && p.y < 10.0)
            .map(|(_, n)| n)
            .collect();
        assert!(top.len() > 100 && top.iter().all(|n| n.z > 0.99));
    }

    #[test]
    fn the_surface_of_a_cut_stock_is_closed_and_lies_on_the_field() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let cut = stock.cut(&ball(2.0), &slot()).unwrap();
        let s = cut.surface();
        assert_closed(&s);
        assert!(volume(&s) < volume(&stock.surface()) - 50.0);
        for p in &s.verts {
            assert!(cut.distance_at(*p).abs() <= cut.cell(), "{p:?}");
        }
    }

    #[test]
    fn the_surface_of_the_blank_as_a_solid_is_the_blanks() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let blank = stock.blank().clone();
        assert!(stock.surface_of(&|p| blank.distance(p), 0.0) == stock.surface());
    }

    #[test]
    fn the_surface_of_a_solid_is_closed_and_lies_on_it() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let blank = stock.blank().clone();
        // The block less a ball sunk into its top.
        let centre = P3::new(8.0, 6.0, 1.0);
        let solid = move |p: P3| blank.distance(p).max(4.0 - (p - centre).length());
        let s = stock.surface_of(&solid, 0.0);
        assert_closed(&s);
        // The cap of the ball under the top: three high, of radius four.
        let cap = 27.0 * std::f64::consts::PI;
        let taken = volume(&stock.surface()) - volume(&s);
        assert!((taken - cap).abs() < 0.1 * cap, "{taken} taken for {cap}");
        for p in &s.verts {
            assert!(solid(*p).abs() <= stock.cell(), "{p:?}");
        }
    }

    #[test]
    fn a_field_holds_an_unsteady_solid_at_every_cell_centre() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let (cell, band, cells) = (stock.cell(), stock.band(), stock.cells());
        let aslant = V3::new(1.0, 1.0, 1.0).unit().unwrap();
        for unsteady_by in [0.0, 0.6, 1.0] {
            for back in 0..10 {
                // All that lies to one side of a plane aslant through the
                // field, said half of that nearer about each cell centre
                // and half of it farther everywhere else, as at the
                // centre of every cube.
                let on = P3::new(8.0, 6.0, -4.0) + aslant * (0.25 * f64::from(back));
                let solid = |p: P3| {
                    let off = [p.x, p.y, p.z].map(|v| (v / cell - 0.5).round() - (v / cell - 0.5));
                    let about = off.iter().all(|o| o.abs() < 0.25);
                    (p - on).dot(aslant) + if about { -0.5 } else { 0.5 } * unsteady_by
                };
                let held = stock.holding(&solid, unsteady_by);
                for k in 0..cells {
                    for j in 0..cells {
                        for i in 0..cells {
                            let p = stock.cell_centre(i, j, k);
                            let said = solid(p).clamp(-band, band) as f32;
                            assert_eq!(held.value(p), said, "{unsteady_by} {back} at {i} {j} {k}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn pieces_out_of_reach_of_a_cut_are_kept_and_the_rest_match_a_fresh_reading() {
        let stock = Stock::new(block(), Some(0.5)).unwrap();
        let before = stock.surface_pieces(None);
        let corner = path(&[
            pose([15.0, 11.0, -1.0], V3::Z),
            pose([15.0, 9.0, -1.0], V3::Z),
        ]);
        let cut = stock.cut(&ball(1.0), &corner).unwrap();
        let after = cut.surface_pieces(Some((&before, &cut.changed_from(&stock))));
        assert!(after == cut.surface_pieces(None));
        let kept = after
            .pieces
            .iter()
            .filter(|(at, piece)| {
                before
                    .pieces
                    .get(*at)
                    .is_some_and(|old| Arc::ptr_eq(old, piece))
            })
            .count();
        assert!(
            kept > 0 && kept < after.pieces.len(),
            "{kept} of {}",
            after.pieces.len()
        );
    }
}
