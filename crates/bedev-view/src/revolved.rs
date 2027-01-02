//! A tool as the 3D view draws it: its outline turned about its axis into
//! triangles, in the tool's own frame, and the matrix that stands it at a
//! pose.

use bedev_math::Portable as _;
use bedev_tool::{Pt, Silhouette, Tool};

use crate::scene::{Matrix, Shape};

/// What part of a tool a stretch of its outline is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    /// What cuts.
    Flutes,
    /// The neck and the shank above the flutes.
    Body,
    /// What holds the tool.
    Holder,
}

impl Of {
    pub const ALL: [Of; 3] = [Of::Flutes, Of::Body, Of::Holder];
}

/// How many flat sides the round of a tool is drawn with.
const SIDES: usize = 48;

/// How many straight stretches the quarter round of a ball or of a round
/// corner is drawn with.
const ROUND: usize = 12;

/// How many of its greatest diameters a tool is drawn standing above the
/// highest height it states, when it does not state how long it is.
const ABOVE: f64 = 3.0;

/// The least an outline's radius changes at one height to be drawn as a
/// step, in millimetres.
const STEP: f64 = 0.01;

/// One straight stretch of a tool's outline, from the tip up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub from: Pt,
    pub to: Pt,
    pub of: Of,
}

/// The outline of a tool from its tip on the axis, up its side and back
/// to the axis at its top: every stretch begins where the one before it
/// ends.
///
/// A tool is drawn as high as its gauge length. One that states none is
/// drawn three of its greatest diameters above the highest height it does
/// state, since something must be drawn of a tool that only says how wide
/// it is.
pub fn outline(tool: &Tool) -> Vec<Stretch> {
    let solid = Silhouette::of(tool);
    let cut_top = solid.cutting_top();
    // The radius of what round the tool's end has.
    let (round, holder) = match &solid {
        Silhouette::Flat { body, .. } | Silhouette::Pointed { body, .. } => {
            (None, body.as_ref().and_then(|b| b.holder.as_ref()))
        }
        Silhouette::Cornered { corner, body, .. } => {
            (Some(*corner), body.as_ref().and_then(|b| b.holder.as_ref()))
        }
        Silhouette::Ball { r, body } => (Some(*r), body.as_ref().and_then(|b| b.holder.as_ref())),
        // A ground form's outline is its own points; only its holder is
        // read here.
        Silhouette::Rounder { holder, .. } | Silhouette::Chamfer { holder, .. } => {
            (None, holder.as_ref())
        }
        Silhouette::Profile { .. } => (None, None),
    };
    let held_from = holder.map(|h| h.nose_face);

    // Every height the outline may turn at.
    let mut turns = vec![0.0];
    turns.extend(solid.rung_heights());
    turns.extend(cut_top);
    if let Some(r) = round {
        let quarter = std::f64::consts::FRAC_PI_2;
        turns.extend((1..=ROUND).map(|n| r * (1.0 - (quarter * n as f64 / ROUND as f64).pcos())));
    }
    let stated = turns.iter().copied().fold(0.0, f64::max);
    let top = match tool.gauge_len {
        Some(gauge) if gauge > stated => gauge,
        _ => stated + ABOVE * 2.0 * solid.max_radius(),
    };
    turns.push(top);
    turns.retain(|h| (0.0..=top).contains(h));
    turns.sort_by(f64::total_cmp);
    turns.dedup_by(|a, b| (*a - *b).abs() < 1e-9);

    let of = |h: f64| match (held_from, cut_top) {
        (Some(face), _) if h >= face => Of::Holder,
        (_, Some(cut)) if h >= cut => Of::Body,
        _ => Of::Flutes,
    };
    let mut stretches: Vec<Stretch> = Vec::new();
    let mut at = Pt { r: 0.0, h: 0.0 };
    let mut last = Of::Flutes;
    for pair in turns.windows(2) {
        let (low, high) = (pair[0], pair[1]);
        // Just inside the stretch, so a step at either end is not read.
        // Where the outline has no step, the end itself is read, which is
        // exact where a ball's round meets the axis.
        let inside = ((high - low) / 4.0).min(1e-7);
        let part = of((low + high) / 2.0);
        let read = |end: f64, inside: f64| {
            let (exact, near) = (solid.radius_at(end), solid.radius_at(inside));
            if (exact - near).abs() < STEP {
                exact
            } else {
                near
            }
        };
        let from = Pt {
            r: read(low, low + inside),
            h: low,
        };
        let to = Pt {
            r: read(high, high - inside),
            h: high,
        };
        // A step out or in belongs to the wider part of the two it joins.
        let step = if from.r > at.r { part } else { last };
        stretches.push(Stretch {
            from: at,
            to: from,
            of: step,
        });
        stretches.push(Stretch { from, to, of: part });
        (at, last) = (to, part);
    }
    stretches.push(Stretch {
        from: at,
        to: Pt { r: 0.0, h: at.h },
        of: last,
    });
    stretches.retain(|s| s.from != s.to);
    stretches
}

/// The triangles a tool's outline makes turned about the tool's axis, one
/// shape for each part of the tool in the order of [`Of::ALL`], and
/// nothing for a part the tool has none of. The tip is at the origin and
/// the axis is the shape's own third direction; [`standing`] takes it to
/// a pose. Together the shapes are closed.
pub fn shapes(tool: &Tool) -> [Option<Shape>; 3] {
    let outline = outline(tool);
    Of::ALL.map(|of| {
        let mut shape = Shape {
            lines: false,
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        for stretch in outline.iter().filter(|s| s.of == of) {
            turned(&mut shape, stretch);
        }
        (!shape.indices.is_empty()).then_some(shape)
    })
}

/// Where the corner of a ring at `p` stands, `side` sides round.
fn corner(p: Pt, side: usize) -> ([f32; 3], [f32; 2]) {
    let turn = std::f64::consts::TAU * (side % SIDES) as f64 / SIDES as f64;
    let (sin, cos) = turn.psin_cos();
    (
        [(p.r * cos) as f32, (p.r * sin) as f32, p.h as f32],
        [cos as f32, sin as f32],
    )
}

/// Adds the band one stretch of the outline sweeps: a ring at each end,
/// and between them two triangles a side, or one where an end is on the
/// axis.
fn turned(shape: &mut Shape, stretch: &Stretch) {
    let (from, to) = (stretch.from, stretch.to);
    // The band looks square to the stretch, away from the axis' side of it.
    let (along, out) = (to.h - from.h, to.r - from.r);
    let length = (along * along + out * out).sqrt();
    let (level, up) = ((along / length) as f32, (-out / length) as f32);
    let first = shape.vertices.len() as u32;
    for side in 0..SIDES {
        for end in [from, to] {
            let (at, [cos, sin]) = corner(end, side);
            shape
                .vertices
                .push([at[0], at[1], at[2], level * cos, level * sin, up]);
        }
    }
    for side in 0..SIDES as u32 {
        let next = (side + 1) % SIDES as u32;
        let (a, b) = (first + 2 * side, first + 2 * side + 1);
        let (a_next, b_next) = (first + 2 * next, first + 2 * next + 1);
        if from.r > 0.0 {
            shape.indices.extend([a, a_next, b_next]);
        }
        if to.r > 0.0 {
            shape.indices.extend([a, b_next, b]);
        }
    }
}

/// The matrix that stands a tool's shapes at a pose: their origin at the
/// tip and their third direction along the tool's axis, which is of
/// length one and may point any way.
pub fn standing(tip: [f32; 3], axis: [f32; 3]) -> Matrix {
    // Any direction square to the axis serves: the tool is round. The
    // frame's direction the axis leans least along is never along it.
    let least = (0..3)
        .min_by(|a, b| axis[*a].abs().total_cmp(&axis[*b].abs()))
        .unwrap_or(0);
    let mut other = [0.0; 3];
    other[least] = 1.0;
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let across = cross(other, axis);
    let length = across.iter().map(|c| c * c).sum::<f32>().sqrt();
    let across = across.map(|c| c / length);
    let third = cross(axis, across);
    [
        [across[0], across[1], across[2], 0.0],
        [third[0], third[1], third[2], 0.0],
        [axis[0], axis[1], axis[2], 0.0],
        [tip[0], tip[1], tip[2], 1.0],
    ]
}

/// The matrix that takes the segment from the origin one along the first
/// direction to the segment between two points.
pub fn between(from: [f32; 3], to: [f32; 3]) -> Matrix {
    [
        [to[0] - from[0], to[1] - from[1], to[2] - from[2], 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [from[0], from[1], from[2], 1.0],
    ]
}

/// The segment [`between`] places.
pub fn segment() -> Shape {
    Shape {
        lines: true,
        vertices: vec![[0.0; 6], [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]],
        indices: vec![0, 1],
    }
}

/// What marks a place: three lines through the origin, one along each
/// direction, and round them the edges of the solid whose six corners are
/// their ends. Each end is one from the origin.
pub fn marker() -> Shape {
    let ends = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let mut indices = vec![0, 1, 2, 3, 4, 5];
    for a in 0..6_u32 {
        // Every end is joined to the four that are not across from it.
        for b in a + 1..6 {
            if a / 2 != b / 2 {
                indices.extend([a, b]);
            }
        }
    }
    Shape {
        lines: true,
        vertices: ends
            .iter()
            .map(|[x, y, z]| [*x, *y, *z, 0.0, 0.0, 0.0])
            .collect(),
        indices,
    }
}

/// The matrix that stands the marker at a point, its ends `size` from it.
pub fn marking(at: [f32; 3], size: f32) -> Matrix {
    [
        [size, 0.0, 0.0, 0.0],
        [0.0, size, 0.0, 0.0],
        [0.0, 0.0, size, 0.0],
        [at[0], at[1], at[2], 1.0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_tool::Kind;
    use std::collections::HashMap;

    fn rod() -> Tool {
        Tool::new(Kind::Endmill, 10.0)
    }

    fn held() -> Tool {
        Tool {
            flute_len: Some(22.0),
            shank_dia: Some(12.0),
            neck_dia: Some(8.0),
            neck_len: Some(6.0),
            stickout: Some(40.0),
            holder_nose_dia: Some(26.0),
            holder_nose_len: Some(15.0),
            holder_body_dia: Some(40.0),
            gauge_len: Some(90.0),
            ..rod()
        }
    }

    fn ball() -> Tool {
        Tool {
            flute_len: Some(12.0),
            ..Tool::new(Kind::Ballmill, 8.0)
        }
    }

    fn drill() -> Tool {
        Tool {
            flute_len: Some(40.0),
            holder_nose_dia: Some(20.0),
            holder_nose_len: Some(12.0),
            stickout: Some(60.0),
            gauge_len: Some(90.0),
            ..Tool::new(Kind::Drill, 6.0)
        }
    }

    #[test]
    fn every_tool_with_a_holder_has_it_as_a_shape_of_its_own() {
        for (tool, holder) in [
            (rod(), false),
            (held(), true),
            (ball(), false),
            (drill(), true),
        ] {
            let shapes = shapes(&tool);
            let at = Of::ALL.iter().position(|of| *of == Of::Holder).unwrap();
            assert_eq!(shapes[at].is_some(), holder, "{tool:?}");
        }
    }

    /// A chamfer mill of 90 degrees whose shank and holder are stated.
    fn held_chamfer() -> Tool {
        Tool {
            chamfer: Some(bedev_tool::Chamfer {
                angle: 90.0,
                angle_error: 0.0,
                gauge_dia: 8.0,
                gauge_z: 3.75,
                tip_dia: 0.5,
                measured: false,
            }),
            ..held_ground(Kind::ChamferMill)
        }
    }

    /// A corner rounder of radius 3 whose shank and holder are stated.
    fn held_rounder() -> Tool {
        Tool {
            rounder: Some(bedev_tool::Rounder {
                radius: 3.0,
                effective_dia: 6.0,
                gauge_z: 6.0,
                pilot: 5.94,
                radius_error: 0.0,
                trail_wall: 0.0,
                trail_face: 0.0,
                measured: false,
            }),
            ..held_ground(Kind::CornerRounder)
        }
    }

    fn held_ground(kind: Kind) -> Tool {
        Tool {
            shank_dia: Some(12.0),
            stickout: Some(30.0),
            holder_nose_dia: Some(35.0),
            holder_nose_len: Some(44.0),
            holder_body_dia: Some(63.5),
            ..Tool::new(kind, 12.0)
        }
    }

    #[test]
    fn a_ground_tool_has_its_holder_drawn_as_a_holder() {
        for tool in [held_chamfer(), held_rounder()] {
            let cut = Silhouette::of(&tool).cutting_top().unwrap();
            let whole = outline(&tool);
            let spans = |of: Of| {
                let of = whole.iter().filter(move |s| s.of == of);
                let low = of.clone().map(|s| s.from.h).fold(f64::INFINITY, f64::min);
                (low, of.map(|s| s.to.h).fold(0.0, f64::max))
            };
            // What cuts is flutes, the shank above it body, and from the
            // stickout up the holder, as on any other tool.
            assert_eq!(spans(Of::Flutes), (0.0, cut), "{tool:?}");
            assert_eq!(spans(Of::Body), (cut, 30.0), "{tool:?}");
            assert_eq!(spans(Of::Holder).0, 30.0, "{tool:?}");
            for stretch in &whole {
                let r = stretch.from.r.max(stretch.to.r);
                if r > 6.0 + 1e-9 {
                    assert_eq!(stretch.of, Of::Holder, "{stretch:?}");
                }
            }
            let widths: Vec<f64> = whole.iter().map(|s| s.to.r).collect();
            for r in [6.0, 17.5, 31.75] {
                assert!(widths.contains(&r), "{r} {widths:?}");
            }
            assert!(shapes(&tool).iter().all(Option::is_some), "{tool:?}");
        }
    }

    fn tools() -> Vec<Tool> {
        vec![
            rod(),
            held(),
            ball(),
            drill(),
            held_chamfer(),
            held_rounder(),
        ]
    }

    type V = [f32; 3];

    fn sub(a: V, b: V) -> V {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    fn cross(a: V, b: V) -> V {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn dot(a: V, b: V) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    fn apply(m: Matrix, p: V, w: f32) -> V {
        std::array::from_fn(|row| (0..3).map(|k| m[k][row] * p[k]).sum::<f32>() + m[3][row] * w)
    }

    /// Every triangle of a tool's shapes: its corners, and the way the
    /// surface is said to look at each.
    fn triangles(tool: &Tool) -> Vec<[(V, V); 3]> {
        let mut all = Vec::new();
        for shape in shapes(tool).into_iter().flatten() {
            assert!(!shape.lines);
            for corners in shape.indices.as_chunks::<3>().0 {
                all.push(corners.map(|i| {
                    let v = shape.vertices[i as usize];
                    ([v[0], v[1], v[2]], [v[3], v[4], v[5]])
                }));
            }
        }
        all
    }

    #[test]
    fn an_outline_runs_from_the_tip_up_the_side_and_back_to_the_axis() {
        for tool in tools() {
            let outline = outline(&tool);
            let (first, last) = (outline[0], outline[outline.len() - 1]);
            assert_eq!((first.from.r, first.from.h), (0.0, 0.0));
            assert_eq!(last.to.r, 0.0);
            for pair in outline.windows(2) {
                assert_eq!(pair[0].to, pair[1].from);
                assert!(pair[1].to.h >= pair[1].from.h);
            }
        }
        // A rod that states no length is drawn three diameters high, all
        // of it flutes.
        let plain = outline(&rod());
        assert!(plain.iter().all(|s| s.of == Of::Flutes));
        assert_eq!(plain[plain.len() - 1].to.h, 30.0);

        // One that states everything has its parts at the heights it
        // states, and stops at its gauge length.
        let whole = outline(&held());
        let spans = |of: Of| {
            let of = whole.iter().filter(move |s| s.of == of);
            let low = of.clone().map(|s| s.from.h).fold(f64::INFINITY, f64::min);
            (low, of.map(|s| s.to.h).fold(0.0, f64::max))
        };
        assert_eq!(spans(Of::Flutes), (0.0, 22.0));
        assert_eq!(spans(Of::Body), (22.0, 40.0));
        assert_eq!(spans(Of::Holder), (40.0, 90.0));
        let widths: Vec<f64> = whole.iter().map(|s| s.to.r).collect();
        for r in [5.0, 4.0, 6.0, 13.0, 20.0] {
            assert!(widths.contains(&r), "{r} {widths:?}");
        }
    }

    #[test]
    fn a_tool_is_closed_and_every_triangle_is_seen_from_outside() {
        for tool in tools() {
            let triangles = triangles(&tool);
            assert!(!triangles.is_empty());
            // Every edge is one triangle's one way and one other's the
            // other way, which is what closed is.
            // Nought is one place, whichever sign it was worked out with.
            let key = |p: V| p.map(|c| (c + 0.0).to_bits());
            let mut edges: HashMap<([u32; 3], [u32; 3]), i32> = HashMap::new();
            let mut volume = 0.0;
            for [a, b, c] in &triangles {
                for (from, to) in [(a, b), (b, c), (c, a)] {
                    *edges.entry((key(from.0), key(to.0))).or_default() += 1;
                }
                let face = cross(sub(b.0, a.0), sub(c.0, a.0));
                assert!(dot(face, face) > 0.0, "a triangle with no area");
                volume += dot(a.0, face) / 6.0;
                // Each corner's normal is of length one and looks the way
                // the triangle faces.
                for (_, normal) in [a, b, c] {
                    assert!((dot(*normal, *normal) - 1.0).abs() < 1e-4);
                    assert!(dot(*normal, face) > 0.0, "{normal:?} {face:?}");
                }
            }
            for ((from, to), count) in &edges {
                assert_eq!(*count, 1, "an edge is walked twice one way");
                assert_eq!(edges.get(&(*to, *from)), Some(&1), "an open edge");
            }
            // Counter-clockwise from outside, the triangles hold a volume
            // that is more than nothing.
            assert!(volume > 0.0, "{volume}");
        }
    }

    #[test]
    fn the_tip_is_at_the_origin_and_the_tool_stands_up_its_own_axis() {
        for tool in tools() {
            let corners: Vec<V> = triangles(&tool)
                .into_iter()
                .flatten()
                .map(|c| c.0)
                .collect();
            let low = corners.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
            assert_eq!(low, 0.0);
            assert!(corners.contains(&[0.0; 3]));
            // It is as round as its sides allow: no corner is farther from
            // the axis than the tool is wide.
            let widest = Silhouette::of(&tool).max_radius() as f32;
            let far = corners.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f32::max);
            assert!((far - widest).abs() < 1e-4, "{far} {widest}");
        }
    }

    #[test]
    fn a_tool_stands_at_a_pose_along_an_axis_that_leans() {
        let lean = 0.5_f32;
        let axes = [
            [0.0, 0.0, 1.0],
            [0.0, -lean.sin(), lean.cos()],
            [1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.6, 0.0, -0.8],
        ];
        let tip = [30.0, -4.0, 7.5];
        for axis in axes {
            let placed = standing(tip, axis);
            // The tip is the tip, and a height up the tool is that far
            // along the axis.
            assert_eq!(apply(placed, [0.0; 3], 1.0), tip);
            let up = sub(apply(placed, [0.0, 0.0, 12.0], 1.0), tip);
            for a in 0..3 {
                assert!((up[a] - 12.0 * axis[a]).abs() < 1e-4, "{axis:?} {up:?}");
            }
            // Nothing is stretched or turned inside out: the three
            // directions are square to each other and of length one.
            let columns: [V; 3] =
                std::array::from_fn(|k| [placed[k][0], placed[k][1], placed[k][2]]);
            for a in 0..3 {
                for b in 0..3 {
                    let want = if a == b { 1.0 } else { 0.0 };
                    assert!((dot(columns[a], columns[b]) - want).abs() < 1e-5);
                }
            }
            assert!(dot(cross(columns[0], columns[1]), columns[2]) > 0.99);
            // Every corner of the tool is as far along the axis as it is
            // high, and as far from the axis as it is from its own.
            for [a, _, _] in triangles(&held()).into_iter().step_by(37) {
                let stood = sub(apply(placed, a.0, 1.0), tip);
                let along = dot(stood, axis);
                assert!((along - a.0[2]).abs() < 1e-3);
                let off = sub(stood, axis.map(|c| c * along));
                assert!((dot(off, off).sqrt() - a.0[0].hypot(a.0[1])).abs() < 1e-3);
                // And looks the way it did, turned with the tool.
                let normal = apply(placed, a.1, 0.0);
                assert!((dot(normal, axis) - a.1[2]).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn a_segment_is_placed_between_two_points() {
        let (from, to) = ([1.0, 2.0, 3.0], [-4.0, 2.5, 9.0]);
        let placed = between(from, to);
        let shape = segment();
        let ends: Vec<V> = shape
            .vertices
            .iter()
            .map(|v| apply(placed, [v[0], v[1], v[2]], 1.0))
            .collect();
        assert_eq!(ends, [from, to]);
    }
}
