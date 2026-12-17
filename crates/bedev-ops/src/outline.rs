//! Outlines that never turn inward, as points in a flat region's two
//! directions, running counter-clockwise.

use bedev_math::Portable;

/// Points closer than this are one point.
const SAME: f64 = 1e-9;

/// The part of an outline on the side of a line where `p . n >= d`.
fn keep(outline: &[[f64; 2]], n: [f64; 2], d: f64) -> Vec<[f64; 2]> {
    let side = |p: [f64; 2]| p[0] * n[0] + p[1] * n[1] - d;
    let mut out = Vec::with_capacity(outline.len() + 1);
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let (sa, sb) = (side(a), side(b));
        if sa >= 0.0 {
            out.push(a);
        }
        if (sa >= 0.0) != (sb >= 0.0) {
            let t = sa / (sa - sb);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

/// An outline without the points that repeat their neighbour.
fn tidy(mut outline: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let near =
        |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() <= SAME && (a[1] - b[1]).abs() <= SAME;
    outline.dedup_by(|b, a| near(*a, *b));
    while outline.len() > 1 && near(outline[0], outline[outline.len() - 1]) {
        outline.pop();
    }
    outline
}

/// Each edge of an outline as a point on it and the unit direction square
/// to it that points inward. Edges of no length are left out.
fn edges(outline: &[[f64; 2]]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    (0..outline.len()).filter_map(move |i| {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        (len > SAME).then(|| (a, [-dy / len, dx / len]))
    })
}

/// The outline every point of which is `by` inside the given one. Empty
/// when nothing is that far inside.
pub(crate) fn inset(outline: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    let mut inner = outline.to_vec();
    for (a, n) in edges(outline) {
        inner = keep(&inner, n, a[0] * n[0] + a[1] * n[1] + by);
        if inner.is_empty() {
            break;
        }
    }
    tidy(inner)
}

/// The same closed outline, begun from its corner nearest to `to`.
pub(crate) fn from_nearest(mut outline: Vec<[f64; 2]>, to: [f64; 2]) -> Vec<[f64; 2]> {
    let near = |p: &[f64; 2]| (p[0] - to[0]).powi(2) + (p[1] - to[1]).powi(2);
    let mut first = 0;
    for i in 1..outline.len() {
        if near(&outline[i]) < near(&outline[first]) {
            first = i;
        }
    }
    outline.rotate_left(first);
    outline
}

/// The closed path the centre of a round tool of radius `by` takes with
/// its side on the outside of the outline, counter-clockwise.
///
/// It begins `by` off the outline's first point, square to the edge that
/// leaves it, and runs `by` off each edge. Round a corner the true path is
/// an arc of radius `by` about the corner. It is written as straight
/// chords that touch that arc and lie outside it, so the centre is never
/// nearer the corner than `by`, and never farther than `by + chord`. The
/// first and last chords of a corner carry on the lines of the edges
/// either side.
pub(crate) fn outset(outline: &[[f64; 2]], by: f64, chord: f64) -> Vec<[f64; 2]> {
    let pts = tidy(outline.to_vec());
    let n = pts.len();
    // The unit direction square to the edge leaving a point, outward.
    let out = |i: usize| {
        let (a, b) = (pts[i % n], pts[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        [dy / len, -dx / len]
    };
    // Half the angle a chord may span and stay within the tolerance.
    let half = (by / (by + chord)).pacos();
    let first = out(0);
    let mut path = vec![[pts[0][0] + first[0] * by, pts[0][1] + first[1] * by]];
    for k in 1..=n {
        let (corner, a, b) = (pts[k % n], out(k - 1), out(k));
        let turn = (a[0] * b[1] - a[1] * b[0]).patan2(a[0] * b[0] + a[1] * b[1]);
        if turn <= SAME {
            continue;
        }
        let chords = (turn / (2.0 * half) - SAME).ceil().max(1.0);
        let span = turn / chords;
        let reach = by / (0.5 * span).pcos();
        for j in 0..chords as usize {
            let (s, c) = ((j as f64 + 0.5) * span).psin_cos();
            let d = [a[0] * c - a[1] * s, a[0] * s + a[1] * c];
            path.push([corner[0] + d[0] * reach, corner[1] + d[1] * reach]);
        }
    }
    path
}

/// How far outside the outline a point is: its distance to the nearest
/// point of the outline, negative inside.
pub(crate) fn distance_outside(outline: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let inside = depth_inside(outline, p);
    if inside >= 0.0 {
        return -inside;
    }
    let n = outline.len();
    (0..n)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let (e, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let len2 = e[0] * e[0] + e[1] * e[1];
            let along = if len2 > 0.0 {
                ((w[0] * e[0] + w[1] * e[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let off = [w[0] - e[0] * along, w[1] - e[1] * along];
            (off[0] * off[0] + off[1] * off[1]).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// How far inside the outline a point is: its distance to the nearest
/// edge's line, negative outside.
pub(crate) fn depth_inside(outline: &[[f64; 2]], p: [f64; 2]) -> f64 {
    edges(outline)
        .map(|(a, n)| (p[0] - a[0]) * n[0] + (p[1] - a[1]) * n[1])
        .fold(f64::INFINITY, f64::min)
}

/// The farthest inside the outline any point is.
pub(crate) fn deepest(outline: &[[f64; 2]]) -> f64 {
    let (lo, hi) = bounds(outline);
    let (mut inside, mut outside) = (0.0, (hi[0] - lo[0]).max(hi[1] - lo[1]));
    for _ in 0..64 {
        let mid = 0.5 * (inside + outside);
        if inset(outline, mid).is_empty() {
            outside = mid;
        } else {
            inside = mid;
        }
    }
    inside
}

/// The low and high corners of the box round an outline.
pub(crate) fn bounds(outline: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in outline {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// How far the outline reaches along the first direction, low then high,
/// within a band of the second. `None` when the band misses it.
pub(crate) fn reach_in_band(outline: &[[f64; 2]], low: f64, high: f64) -> Option<(f64, f64)> {
    let band = keep(&keep(outline, [0.0, 1.0], low), [0.0, -1.0], -high);
    if band.is_empty() {
        return None;
    }
    let (lo, hi) = bounds(&band);
    Some((lo[0], hi[0]))
}

/// Points over a box at most `gap` apart, both edges included.
pub(crate) fn grid(lo: [f64; 2], hi: [f64; 2], gap: f64) -> impl Iterator<Item = [f64; 2]> {
    let count = |k: usize| ((hi[k] - lo[k]) / gap).ceil().max(1.0) as usize;
    let (nu, nv) = (count(0), count(1));
    (0..=nu).flat_map(move |i| {
        (0..=nv).map(move |j| {
            [
                lo[0] + (hi[0] - lo[0]) * i as f64 / nu as f64,
                lo[1] + (hi[1] - lo[1]) * j as f64 / nv as f64,
            ]
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<[f64; 2]> {
        vec![[20.0, 20.0], [80.0, 20.0], [80.0, 80.0], [20.0, 80.0]]
    }

    fn close(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(p, q)| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9)
    }

    #[test]
    fn a_square_set_in_is_a_smaller_square_from_the_same_corner() {
        let inner = inset(&square(), 5.0);
        assert!(close(
            &inner,
            &[[25.0, 25.0], [75.0, 25.0], [75.0, 75.0], [25.0, 75.0]]
        ));
    }

    #[test]
    fn setting_in_past_the_middle_leaves_nothing() {
        assert!((deepest(&square()) - 30.0).abs() < 1e-9);
        assert!(inset(&square(), 30.5).is_empty());
        assert!(!inset(&square(), 29.5).is_empty());
    }

    #[test]
    fn a_corner_sharper_than_square_is_cut_back_by_its_neighbours() {
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        let inner = inset(&triangle, 1.0);
        assert_eq!(inner.len(), 3);
        for p in &inner {
            assert!((depth_inside(&triangle, *p) - 1.0).abs() < 1e-9);
        }
        // The largest circle inside a right triangle with legs of ten.
        assert!((deepest(&triangle) - (10.0 - 50.0_f64.sqrt())).abs() < 1e-9);
    }

    #[test]
    fn depth_inside_is_negative_outside() {
        assert!((depth_inside(&square(), [50.0, 23.0]) - 3.0).abs() < 1e-12);
        assert!((depth_inside(&square(), [50.0, 18.0]) + 2.0).abs() < 1e-12);
    }

    #[test]
    fn distance_outside_is_to_the_nearest_edge_or_corner_and_negative_inside() {
        assert!((distance_outside(&square(), [50.0, 18.0]) - 2.0).abs() < 1e-12);
        assert!((distance_outside(&square(), [83.0, 84.0]) - 5.0).abs() < 1e-12);
        assert!((distance_outside(&square(), [50.0, 23.0]) + 3.0).abs() < 1e-12);
    }

    #[test]
    fn an_outline_begun_from_its_nearest_corner_keeps_its_order() {
        let from = from_nearest(square(), [79.0, 82.0]);
        assert_eq!(
            from,
            [[80.0, 80.0], [20.0, 80.0], [20.0, 20.0], [80.0, 20.0]]
        );
    }

    #[test]
    fn a_path_set_out_touches_each_corners_arc_and_stays_within_the_tolerance() {
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        for outline in [&square()[..], &triangle[..]] {
            for (by, chord) in [(5.0, 0.01), (5.0, 0.5), (0.5, 0.001), (3.0, 100.0)] {
                let path = outset(outline, by, chord);
                let first = outline[0];
                assert!(
                    (path[0][0] - first[0]).abs() < 1e-12,
                    "square off the first edge"
                );
                assert!((path[0][1] - (first[1] - by)).abs() < 1e-12);
                let n = path.len();
                let mut touches = 0;
                for i in 0..n {
                    let (a, b) = (path[i], path[(i + 1) % n]);
                    assert!((b[0] - a[0]).phypot(b[1] - a[1]) > 1e-9, "no point repeats");
                    let mut nearest = f64::INFINITY;
                    for k in 0..=64 {
                        let t = k as f64 / 64.0;
                        let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                        let off = distance_outside(outline, p);
                        assert!(off >= by - 1e-9 && off <= by + chord + 1e-9, "{off}");
                        nearest = nearest.min(off);
                    }
                    if nearest < by + 1e-3 * chord.min(by) {
                        touches += 1;
                    }
                }
                assert_eq!(touches, n, "every chord comes down to the radius");
                // Counter-clockwise, as the outline runs.
                let area: f64 = (0..n)
                    .map(|i| {
                        let (a, b) = (path[i], path[(i + 1) % n]);
                        a[0] * b[1] - b[0] * a[1]
                    })
                    .sum();
                assert!(area > 0.0);
            }
        }
        // A square corner within a tolerance of 0.01 at radius 5: each
        // chord may span twice the angle whose cosine is 5 / 5.01.
        let chords = (std::f64::consts::FRAC_PI_2 / (2.0 * (5.0_f64 / 5.01).pacos())).ceil();
        assert_eq!(outset(&square(), 5.0, 0.01).len(), 1 + 4 * chords as usize);
        // A tolerance wide enough puts one point at each corner.
        assert_eq!(outset(&square(), 3.0, 100.0).len(), 5);
    }

    #[test]
    fn a_band_across_a_triangle_reaches_as_far_as_its_widest_part() {
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        let (lo, hi) = reach_in_band(&triangle, 4.0, 6.0).expect("crosses");
        assert!(lo.abs() < 1e-12 && (hi - 6.0).abs() < 1e-12);
        assert_eq!(reach_in_band(&triangle, 11.0, 12.0), None);
    }

    #[test]
    fn a_grid_includes_both_edges_and_keeps_its_gap() {
        let pts: Vec<[f64; 2]> = grid([0.0, 0.0], [1.0, 2.5], 1.0).collect();
        assert_eq!(pts.len(), 2 * 4);
        assert!(pts.contains(&[0.0, 0.0]) && pts.contains(&[1.0, 2.5]));
    }
}
