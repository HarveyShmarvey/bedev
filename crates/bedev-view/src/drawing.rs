//! The drawing: a project's frames, curves and surfaces as the 3D view
//! shows them with the stock, and which of them stands under the cursor.

use std::sync::Arc;

use bedev_math::{P3, V3};
use bedev_project::{Frame, Line, Project, Run, SurfaceKind};
use bedev_surface::ToolSide;

use crate::scene::{Eye, Matrix, Shape, FLOATS};

/// One frame, curve or surface as the 3D view draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Which statement of the outline declares it.
    pub statement: usize,
    /// Which of the part's shapes its lines are.
    pub lines: usize,
    /// Which of the part's shapes its faces are, for a surface: the flat
    /// inside a region's loop less its islands, or the walls of an
    /// extrude.
    pub faces: Option<usize>,
    /// True for what a run may be pointed at, a surface or a hole, which
    /// is drawn whatever is chosen. A frame, or a curve that is no hole, is
    /// drawn only while the geometry is open or while it is brought.
    pub always: bool,
    /// True when a run is pointed at it.
    pub cut: bool,
    /// For the walls of a hole, the statement of the hole: a press on
    /// them picks the hole, which is what is meant by one.
    pub hole: Option<usize>,
}

/// Every frame, curve and surface of a project, as the 3D view draws them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawing {
    /// The frames, then the curves, then the surfaces, each in the order
    /// the project holds them.
    pub items: Vec<Item>,
    /// For each statement of the outline, the items that are lit when the
    /// statement is chosen: its own, or for a run what it cuts.
    pub lit: Vec<Vec<usize>>,
    /// For each statement of the outline, the frames and curves that are
    /// drawn while it is chosen though the geometry is closed: its own,
    /// and those it is drawn in or made of.
    pub brings: Vec<Vec<usize>>,
    /// How far from the part's centre the farthest point of any item is.
    pub reach: f32,
}

/// The shapes of one frame, curve or surface before they are among a
/// part's: its lines, and its faces if it has any.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub line: Line,
    /// Which of the project's things of that kind.
    pub index: usize,
    pub lines: Shape,
    pub faces: Option<Shape>,
    /// As [`Item::always`] and [`Item::cut`] say.
    pub always: bool,
    pub cut: bool,
    /// For the walls of a hole, which of the project's curves the hole is.
    pub walls_of: Option<usize>,
}

/// The length of a frame's arrow, as a share of the stock's reach.
const ARROW: f64 = 0.2;

fn spot(p: P3) -> [f32; FLOATS] {
    [p.x as f32, p.y as f32, p.z as f32, 0.0, 0.0, 0.0]
}

fn empty(lines: bool) -> Shape {
    Shape {
        lines,
        vertices: Vec::new(),
        indices: Vec::new(),
    }
}

/// Adds the line segment from `a` to `b`.
fn stroke(shape: &mut Shape, a: P3, b: P3) {
    for p in [a, b] {
        shape.indices.push(shape.vertices.len() as u32);
        shape.vertices.push(spot(p));
    }
}

/// How near the lines an arc is drawn as lie to it, in millimetres.
const ROUND: f64 = 0.02;

/// Adds a loop's sides, the loop standing `height` above its frame's plane.
fn ring(shape: &mut Shape, frame: &Frame, corners: &[[f64; 2]], height: f64) {
    let lifted = |corner: [f64; 2]| frame.at(corner) + frame.normal * height;
    for (i, corner) in corners.iter().enumerate() {
        let next = corners[(i + 1) % corners.len()];
        stroke(shape, lifted(*corner), lifted(next));
    }
}

/// A frame: a square in its plane about its origin, its normal as an arrow
/// `size` long and its `u` direction as a mark half as long.
fn frame(frame: &Frame, size: f64) -> Shape {
    let mut shape = empty(true);
    let (o, n, u, v) = (frame.origin, frame.normal, frame.u, frame.v());
    let tip = o + n * size;
    stroke(&mut shape, o, tip);
    for across in [u, v, -u, -v] {
        stroke(
            &mut shape,
            tip,
            tip + n * (-0.22 * size) + across * (0.07 * size),
        );
    }
    stroke(&mut shape, o, o + u * (0.5 * size));
    let half = 0.1 * size;
    let square = [[-half, -half], [half, -half], [half, half], [-half, half]];
    ring(&mut shape, frame, &square, 0.0);
    shape
}

/// Twice the area inside a loop, negative when it runs clockwise.
fn twice_area(corners: &[[f64; 2]]) -> f64 {
    (0..corners.len())
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum()
}

/// Twice the area of the triangle `a`, `b`, `c`, negative when clockwise.
fn turn(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// True when the two points are one place.
fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    a[0] == b[0] && a[1] == b[1]
}

/// True when `p`, in line with `a` and `b`, lies between them.
fn between(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> bool {
    let within = |k: usize| p[k] >= a[k].min(b[k]) && p[k] <= a[k].max(b[k]);
    within(0) && within(1)
}

/// True when the stretch from `p` to `q` and the side from `a` to `b` have
/// a point in common.
fn meet(p: [f64; 2], q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    let (da, db) = (turn(p, q, a), turn(p, q, b));
    let (dp, dq) = (turn(a, b, p), turn(a, b, q));
    let apart = |x: f64, y: f64| (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0);
    (apart(da, db) && apart(dp, dq))
        || (da == 0.0 && between(p, q, a))
        || (db == 0.0 && between(p, q, b))
        || (dp == 0.0 && between(a, b, p))
        || (dq == 0.0 && between(a, b, q))
}

/// True when the stretch from `p` to `q` meets a side of the loop, the
/// sides that begin or end at `p` or at `q` aside.
fn barred(p: [f64; 2], q: [f64; 2], corners: &[[f64; 2]]) -> bool {
    (0..corners.len()).any(|i| {
        let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
        let ends = [a, b];
        !ends.iter().any(|end| same(*end, p) || same(*end, q)) && meet(p, q, a, b)
    })
}

/// True when `q` is seen from the corner at `at` of a loop that runs
/// anticlockwise through what the loop holds: on the inner side of both
/// sides of a corner that turns outward, and of either side of one that
/// turns inward.
fn within(corners: &[[f64; 2]], at: usize, q: [f64; 2]) -> bool {
    let count = corners.len();
    let (a, p, c) = (
        corners[(at + count - 1) % count],
        corners[at],
        corners[(at + 1) % count],
    );
    let (first, second) = (turn(a, p, q) > 0.0, turn(p, c, q) > 0.0);
    if turn(a, p, c) > 0.0 {
        first && second
    } else {
        first || second
    }
}

/// A loop and its islands as one loop that holds what the loop does less
/// the islands: each island is joined to it along the shortest stretch
/// from one of its corners to one of the loop's that meets nothing, which
/// the one loop runs both ways. An island that cannot be joined so is not
/// left out.
fn joined(outer: &[[f64; 2]], islands: &[&[[f64; 2]]]) -> Vec<[f64; 2]> {
    let mut all = outer.to_vec();
    if twice_area(&all) < 0.0 {
        all.reverse();
    }
    // The islands run the other way to the loop.
    let mut left: Vec<Vec<[f64; 2]>> = islands
        .iter()
        .map(|island| {
            let mut island = island.to_vec();
            if twice_area(&island) > 0.0 {
                island.reverse();
            }
            island
        })
        .collect();
    while !left.is_empty() {
        let mut best: Option<(f64, usize, usize, usize)> = None;
        for (which, island) in left.iter().enumerate() {
            for (from, p) in island.iter().enumerate() {
                for (to, q) in all.iter().enumerate() {
                    let far = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
                    if best.is_some_and(|(nearest, ..)| far >= nearest) {
                        continue;
                    }
                    let free = within(&all, to, *p)
                        && !barred(*p, *q, &all)
                        && !left.iter().any(|other| barred(*p, *q, other));
                    if free {
                        best = Some((far, which, from, to));
                    }
                }
            }
        }
        let Some((_, which, from, to)) = best else {
            break;
        };
        let island = left.remove(which);
        // Out along the stretch, round the island, and back.
        let mut round: Vec<[f64; 2]> = island[from..].to_vec();
        round.extend_from_slice(&island[..=from]);
        round.push(all[to]);
        all.splice(to + 1..to + 1, round);
    }
    all
}

/// The inside of a loop as triangles, each naming three of its corners.
/// Corners are cut off one at a time, a corner being cut when it turns
/// the way the loop runs and no other corner lies in its triangle. A
/// corner at the place of one of the triangle's own is not another.
fn triangles(corners: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let way = if twice_area(corners) < 0.0 { -1.0 } else { 1.0 };
    let mut left: Vec<usize> = (0..corners.len()).collect();
    let mut made = Vec::new();
    while left.len() >= 3 {
        let count = left.len();
        let around = |at: usize| {
            (
                left[(at + count - 1) % count],
                left[at],
                left[(at + 1) % count],
            )
        };
        let ear = (0..count).find(|at| {
            let (a, b, c) = around(*at);
            let (pa, pb, pc) = (corners[a], corners[b], corners[c]);
            turn(pa, pb, pc) * way > 0.0
                && !left.iter().any(|other| {
                    let p = corners[*other];
                    ![a, b, c].contains(other)
                        && ![pa, pb, pc].iter().any(|own| same(*own, p))
                        && turn(pa, pb, p) * way >= 0.0
                        && turn(pb, pc, p) * way >= 0.0
                        && turn(pc, pa, p) * way >= 0.0
                })
        });
        // A loop with no corner to cut has corners in a line or sides that
        // cross. A corner that does not turn is dropped with no triangle.
        let at = ear.unwrap_or(0);
        let (a, b, c) = around(at);
        if turn(corners[a], corners[b], corners[c]) * way > 0.0 {
            made.push([a, b, c]);
        }
        left.remove(at);
    }
    made
}

/// The flat inside a loop drawn in a frame, less the islands drawn in it.
fn flat(frame: &Frame, corners: &[[f64; 2]], islands: &[&[[f64; 2]]]) -> Shape {
    let joined = joined(corners, islands);
    let corners = &joined[..];
    Shape {
        lines: false,
        vertices: corners.iter().map(|c| spot(frame.at(*c))).collect(),
        indices: triangles(corners)
            .into_iter()
            .flatten()
            .map(|corner| corner as u32)
            .collect(),
    }
}

/// The walls a loop makes between two heights above its frame's plane.
fn walls(frame: &Frame, corners: &[[f64; 2]], low: f64, high: f64) -> Shape {
    let mut shape = empty(false);
    for height in [low, high] {
        for corner in corners {
            shape
                .vertices
                .push(spot(frame.at(*corner) + frame.normal * height));
        }
    }
    let count = corners.len() as u32;
    for a in 0..count {
        let b = (a + 1) % count;
        shape
            .indices
            .extend([a, b, b + count, a, b + count, a + count]);
    }
    shape
}

/// The faces between two rings of points, each point of one joined to the
/// point of the other with the same place.
fn band(low: &[P3], high: &[P3]) -> Shape {
    let mut shape = empty(false);
    shape
        .vertices
        .extend(low.iter().chain(high).map(|p| spot(*p)));
    let count = low.len() as u32;
    for a in 0..count {
        let b = (a + 1) % count;
        shape
            .indices
            .extend([a, b, b + count, a, b + count, a + count]);
    }
    shape
}

/// The shapes of every frame, curve and surface of a project: the frames,
/// then the curves, then the surfaces. `reach` is how far the stock reaches
/// from its middle, which a frame's arrow is sized by.
pub fn made(project: &Project, reach: f32) -> Vec<Made> {
    let size = f64::from(reach) * ARROW;
    // What the runs are pointed at: surfaces, and the curves of holes.
    let runs = || project.runs.iter().map(|run| &run.cut);
    let drilled = |curve: usize| runs().any(|cut| cut.holes().contains(&curve));
    // A hole is a circle a run drills, or one whose walls have the tool
    // inside them.
    let inside = |surface: &bedev_project::Surface| {
        matches!(&surface.kind, SurfaceKind::Extrude(walls)
            if walls.tool_side() == ToolSide::Inside)
    };
    let bored = |curve: usize| {
        project
            .surfaces
            .iter()
            .any(|surface| surface.curve == curve && inside(surface))
    };
    let hole = |curve: usize| {
        let circle = project.curves.get(curve).and_then(|c| c.circle());
        circle.is_some() && (drilled(curve) || bored(curve))
    };
    let mut all = Vec::new();
    for (index, shown) in project.frames.iter().enumerate() {
        all.push(Made {
            line: Line::Frame,
            index,
            lines: frame(shown, size),
            faces: None,
            always: false,
            cut: false,
            walls_of: None,
        });
    }
    // A curve is drawn as its corners with each arc as lines that lie
    // within this of it, in millimetres.
    let round: Vec<Vec<[f64; 2]>> = project.curves.iter().map(|c| c.chords(ROUND)).collect();
    for (index, curve) in project.curves.iter().enumerate() {
        let mut lines = empty(true);
        ring(&mut lines, &project.frames[curve.frame], &round[index], 0.0);
        all.push(Made {
            line: Line::Curve,
            index,
            lines,
            faces: None,
            always: hole(index),
            cut: drilled(index),
            walls_of: None,
        });
    }
    for (index, surface) in project.surfaces.iter().enumerate() {
        let curve = &project.curves[surface.curve];
        let (plane, corners) = (&project.frames[curve.frame], &round[surface.curve]);
        let mut lines = empty(true);
        let faces = match &surface.kind {
            SurfaceKind::Region(_) => {
                // An island is drawn in the region's own frame.
                let islands: Vec<&[[f64; 2]]> = surface
                    .less
                    .iter()
                    .map(|island| &round[*island][..])
                    .collect();
                ring(&mut lines, plane, corners, 0.0);
                for island in &islands {
                    ring(&mut lines, plane, island, 0.0);
                }
                flat(plane, corners, &islands)
            }
            SurfaceKind::Extrude(extrude) => {
                let (low, high) = (extrude.low(), extrude.high());
                ring(&mut lines, plane, corners, low);
                ring(&mut lines, plane, corners, high);
                for corner in corners {
                    let foot = plane.at(*corner);
                    stroke(
                        &mut lines,
                        foot + plane.normal * low,
                        foot + plane.normal * high,
                    );
                }
                walls(plane, corners, low, high)
            }
            SurfaceKind::Ruled(ruled) => {
                let (low, high) = ruled.rings(ROUND);
                for (i, (a, b)) in low.iter().zip(&high).enumerate() {
                    let next = (i + 1) % low.len();
                    stroke(&mut lines, *a, low[next]);
                    stroke(&mut lines, *b, high[next]);
                    stroke(&mut lines, *a, *b);
                }
                band(&low, &high)
            }
        };
        all.push(Made {
            line: Line::Surface,
            index,
            lines,
            faces: Some(faces),
            always: true,
            cut: runs().any(|cut| cut.surface() == Some(index)) || drilled(surface.curve),
            walls_of: (inside(surface) && hole(surface.curve)).then_some(surface.curve),
        });
    }
    all
}

/// For each statement of a project, which of `items` are lit when it is
/// chosen: a frame's, a curve's or a surface's own, a hole's with its
/// walls, and for a run the surface it cuts, or the holes it drills with
/// the walls drawn round them.
pub fn lit(project: &Project, items: &[Item]) -> Vec<Vec<usize>> {
    let of = |statement: Option<usize>| {
        items
            .iter()
            .position(|item| Some(item.statement) == statement)
    };
    let cut = |run: &Run| -> Vec<usize> {
        let holes = run.cut.holes().iter();
        let curves = holes.map(|hole| project.statement(Line::Curve, *hole));
        let surfaces = (0..project.surfaces.len()).filter(|surface| {
            let curve = project.surfaces[*surface].curve;
            run.cut.surface() == Some(*surface) || run.cut.holes().contains(&curve)
        });
        curves
            .chain(surfaces.map(|surface| project.statement(Line::Surface, surface)))
            .filter_map(of)
            .collect()
    };
    project
        .statements
        .iter()
        .enumerate()
        .map(|(at, placed)| match placed.line {
            Line::Frame | Line::Surface => of(Some(at)).into_iter().collect(),
            Line::Curve => {
                let walls = (0..items.len()).filter(|item| items[*item].hole == Some(at));
                of(Some(at)).into_iter().chain(walls).collect()
            }
            Line::Run => project.runs.get(placed.index).map_or_else(Vec::new, cut),
            _ => Vec::new(),
        })
        .collect()
}

/// For each statement of a project, which of `items` are brought into
/// sight when it is chosen: a frame's own; a curve's own and its frame's;
/// and for a surface the curves it is made of, those `Surface::less`,
/// `Surface::within` and `Surface::high` name too, and their frames.
pub fn brings(project: &Project, items: &[Item]) -> Vec<Vec<usize>> {
    let of = |line: Line, index: usize| {
        let statement = project.statement(line, index);
        items
            .iter()
            .position(|item| Some(item.statement) == statement)
    };
    let curve = |index: usize| {
        let frame = project.curves.get(index).map(|curve| curve.frame);
        [
            of(Line::Curve, index),
            frame.and_then(|frame| of(Line::Frame, frame)),
        ]
    };
    project
        .statements
        .iter()
        .map(|placed| {
            let mut brought: Vec<usize> = match placed.line {
                Line::Frame => of(Line::Frame, placed.index).into_iter().collect(),
                Line::Curve => curve(placed.index).into_iter().flatten().collect(),
                Line::Surface => project
                    .surfaces
                    .get(placed.index)
                    .map_or_else(Vec::new, |s| {
                        let made = [Some(s.curve), s.within, s.high].into_iter().flatten();
                        made.chain(s.less.iter().copied())
                            .flat_map(curve)
                            .flatten()
                            .collect()
                    }),
                _ => Vec::new(),
            };
            brought.sort_unstable();
            brought.dedup();
            brought
        })
        .collect()
}

/// How near a line the cursor must be to be on it, in the pixels the 3D
/// view is measured in.
pub const NEAR: f32 = 5.0;

/// Where a point is in the eye's own frame.
fn seen(matrix: &Matrix, vertex: &[f32; FLOATS]) -> [f32; 3] {
    std::array::from_fn(|row| {
        (0..3).map(|k| matrix[k][row] * vertex[k]).sum::<f32>() + matrix[3][row]
    })
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A picture of the 3D view as the cursor points into it.
struct Picture {
    /// The middle of the picture, in pixels.
    middle: [f32; 2],
    /// Pixels to each unit across, one unit in front of the eye.
    scale: f32,
    /// Nothing nearer the eye than this is drawn.
    near: f32,
    /// Where the cursor is, in pixels from the picture's top left.
    at: [f32; 2],
}

impl Picture {
    /// How far in front of the eye a line segment is where it passes the
    /// cursor, if it passes within [`NEAR`] of it. The ends are in the
    /// eye's frame.
    fn line(&self, a: [f32; 3], b: [f32; 3]) -> Option<f32> {
        // What is nearer than the nearest thing drawn is cut off.
        let (mut a, mut b) = (a, b);
        let (deep_a, deep_b) = (-a[2], -b[2]);
        if deep_a < self.near && deep_b < self.near {
            return None;
        }
        let cut = |from: [f32; 3], to: [f32; 3]| {
            let along = (self.near + from[2]) / (from[2] - to[2]);
            std::array::from_fn(|k| from[k] + (to[k] - from[k]) * along)
        };
        if deep_a < self.near {
            a = cut(a, b);
        } else if deep_b < self.near {
            b = cut(b, a);
        }
        let pixel = |p: [f32; 3]| {
            [
                self.middle[0] + p[0] / -p[2] * self.scale,
                self.middle[1] - p[1] / -p[2] * self.scale,
            ]
        };
        let (from, to) = (pixel(a), pixel(b));
        let side = [to[0] - from[0], to[1] - from[1]];
        let length = side[0] * side[0] + side[1] * side[1];
        let along = if length > 0.0 {
            let to_cursor = [self.at[0] - from[0], self.at[1] - from[1]];
            ((to_cursor[0] * side[0] + to_cursor[1] * side[1]) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let off = [
            from[0] + side[0] * along - self.at[0],
            from[1] + side[1] * along - self.at[1],
        ];
        if off[0] * off[0] + off[1] * off[1] > NEAR * NEAR {
            return None;
        }
        // Along a line in the picture it is one over the depth that
        // changes evenly.
        Some(1.0 / ((1.0 - along) / -a[2] + along / -b[2]))
    }

    /// How far in front of the eye a triangle is under the cursor, if it
    /// is under it, and where on it: how far from `a` towards `b` and
    /// towards `c`. The corners are in the eye's frame.
    fn triangle(&self, a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Option<(f32, [f32; 2])> {
        let ray = self.ray();
        let (ab, ac) = (sub(b, a), sub(c, a));
        let p = cross(ray, ac);
        let det = dot(ab, p);
        if det.abs() < f32::MIN_POSITIVE {
            return None;
        }
        let from = [-a[0], -a[1], -a[2]];
        let u = dot(from, p) / det;
        let q = cross(from, ab);
        let v = dot(ray, q) / det;
        if u < 0.0 || v < 0.0 || u + v > 1.0 {
            return None;
        }
        // The ray goes one unit deeper for each unit along it.
        let deep = dot(ac, q) / det;
        (deep >= self.near).then_some((deep, [u, v]))
    }

    /// The way the cursor points from the eye, in the eye's frame: one
    /// unit deeper for each unit along it.
    fn ray(&self) -> [f32; 3] {
        [
            (self.at[0] - self.middle[0]) / self.scale,
            (self.middle[1] - self.at[1]) / self.scale,
            -1.0,
        ]
    }

    /// How long one pixel of the picture is at `deep` in front of the eye.
    fn pixel(&self, deep: f32) -> f32 {
        deep / self.scale
    }

    /// Where the cursor's way first comes inside the part, going from the
    /// eye at `from` along `way`, one long, which is `long` for each unit
    /// deeper, as far as `far` in front of the eye. `finished` is the
    /// signed distance to the part, negative inside it.
    ///
    /// The way is gone along by as far as the part is known to be off,
    /// and by a quarter of a pixel where it is nearer than that, so the
    /// part is met no more than that far inside it. A way that has run
    /// beside the part for [`STRIDES`] strides without coming inside it
    /// meets it where it has got to.
    fn meets(&self, from: P3, way: V3, long: f64, far: f32, finished: &impl Fn(P3) -> f64) -> Met {
        let mut deep = f64::from(self.near);
        if finished(from + way * (deep * long)) < 0.0 {
            return Met::Within;
        }
        for _ in 0..STRIDES {
            if deep > f64::from(far) {
                return Met::Never;
            }
            let off = finished(from + way * (deep * long));
            if off < 0.0 {
                return Met::At(deep);
            }
            deep += off.max(f64::from(self.pixel(deep as f32)) / 4.0) / long;
        }
        Met::At(deep)
    }
}

/// How the cursor's way meets the part.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Met {
    /// The eye is inside the part.
    Within,
    /// It first comes inside the part this far in front of the eye.
    At(f64),
    /// It does not come inside the part.
    Never,
}

/// The most strides the cursor's way is gone along to find where it meets
/// the part.
const STRIDES: usize = 256;

/// Which triangle of a shape drawn `placed` stands nearest the eye under
/// the cursor, by its place among the shape's triangles, in a picture
/// `size` pixels wide and high seen from `eye`, the cursor `at` pixels
/// from its top left.
pub fn triangle_at(
    shape: &Shape,
    placed: Matrix,
    eye: &Eye,
    size: [f32; 2],
    at: [f32; 2],
) -> Option<usize> {
    if !(size[0] > 0.0 && size[1] > 0.0) {
        return None;
    }
    let picture = Picture {
        middle: [size[0] / 2.0, size[1] / 2.0],
        scale: size[1] / 2.0 / (eye.fov / 2.0).tan(),
        near: eye.near,
        at,
    };
    let seen_by = crate::viewport::multiply(eye.seen, placed);
    let corner = |index: &u32| {
        let vertex = shape.vertices.get(*index as usize)?;
        Some(seen(&seen_by, vertex))
    };
    let mut found = None;
    for (index, [a, b, c]) in shape.indices.as_chunks::<3>().0.iter().enumerate() {
        let (Some(a), Some(b), Some(c)) = (corner(a), corner(b), corner(c)) else {
            continue;
        };
        if let Some((deep, _)) = picture.triangle(a, b, c) {
            nearer(&mut found, deep, index);
        }
    }
    found.map(|(_, index)| index)
}

/// True when something found at `deep` is nearer than what was found so
/// far. Of two as near as each other the first found is kept.
fn closer(best: &Option<(f32, usize)>, deep: f32) -> bool {
    match best {
        Some((least, _)) => deep < *least * (1.0 - 1e-4),
        None => true,
    }
}

/// Keeps the nearer of what was found so far and something found at
/// `deep`.
fn nearer(best: &mut Option<(f32, usize)>, deep: f32, item: usize) {
    if closer(best, deep) {
        *best = Some((deep, item));
    }
}

/// Where on a triangle of a shape a point is, `along` it from its first
/// corner towards the second and the third.
fn on(a: &[f32; FLOATS], b: &[f32; FLOATS], c: &[f32; FLOATS], along: [f32; 2]) -> P3 {
    let [u, v] = along.map(f64::from);
    let place = |k: usize| {
        let a = f64::from(a[k]);
        a + (f64::from(b[k]) - a) * u + (f64::from(c[k]) - a) * v
    };
    P3::new(place(0), place(1), place(2))
}

/// How far either side of a face under the cursor, beyond the pixel it is
/// pressed in, the part is looked for: as far again as an arc is drawn
/// from its lines.
const AIR: f64 = 2.0 * ROUND;

/// How much nearer the eye than the face under the cursor a line must be
/// to be picked before it, as a share of the face's depth.
const CLEAR: f32 = 0.01;

impl Drawing {
    /// True when the item is drawn: what a run may be pointed at always,
    /// and a frame or a loop that is no hole while the geometry is open or
    /// while one of `chosen`, statements of the outline, brings it.
    pub fn shown(&self, item: usize, chosen: &[usize], geometry: bool) -> bool {
        let Some(it) = self.items.get(item) else {
            return false;
        };
        let brought = || {
            chosen.iter().any(|chosen| {
                self.brings
                    .get(*chosen)
                    .is_some_and(|brought| brought.contains(&item))
            })
        };
        it.always || geometry || brought()
    }

    /// Which item stands under the cursor, in a picture `size` pixels
    /// wide and high seen from `eye`, the cursor `at` pixels from its top
    /// left. `shapes` are the part's, and only the items `shown` says are
    /// drawn are picked.
    ///
    /// A face is under the cursor only where the cursor's way first meets
    /// the part: a face is drawn over the whole of its loop, and where it
    /// is in the air, such as over the opening of a pocket, the cursor
    /// looks through it to what is behind, while a face the part stands
    /// in front of, such as a floor seen from under the part, is hidden
    /// by it. `finished` is the signed distance to the finished part,
    /// negative inside it, at a point of the frame the shapes are made in,
    /// as [`Project::finished`] gives it. A face is where the way meets
    /// the part when that is within a pixel there and [`AIR`] of it. An
    /// eye that is itself inside the part has nothing hidden from it: a
    /// face is then under the cursor where the part is just in front of
    /// it or just behind it.
    ///
    /// The face nearest the eye under the cursor is picked, unless a line
    /// the cursor is within [`NEAR`] of stands clearly in front of it. With
    /// no face there, the line nearest the eye is. Of two lines that lie
    /// along each other the item made first is picked: a curve before the
    /// surface made of it. What is found on the walls of a hole that is
    /// drawn is the hole.
    pub fn pick(
        &self,
        shapes: &[Arc<Shape>],
        eye: &Eye,
        size: [f32; 2],
        at: [f32; 2],
        shown: impl Fn(usize) -> bool,
        finished: impl Fn(P3) -> f64,
    ) -> Option<usize> {
        if !(size[0] > 0.0 && size[1] > 0.0) {
            return None;
        }
        let picture = Picture {
            middle: [size[0] / 2.0, size[1] / 2.0],
            scale: size[1] / 2.0 / (eye.fov / 2.0).tan(),
            near: eye.near,
            at,
        };
        let corner = |shape: &Shape, index: u32| {
            shape
                .vertices
                .get(index as usize)
                .map(|vertex| seen(&eye.seen, vertex))
        };
        // The cursor's way in the frame the shapes are made in, one long.
        let ray = picture.ray().map(f64::from);
        let way: [f64; 3] = std::array::from_fn(|k| {
            (0..3)
                .map(|row| f64::from(eye.seen[k][row]) * ray[row])
                .sum()
        });
        let way = V3::new(way[0], way[1], way[2]);
        // How far the cursor's way goes for each unit deeper.
        let long = way.length();
        let way = way * long.recip();
        // Where the eye is, in the frame the shapes are made in.
        let from: [f64; 3] = std::array::from_fn(|k| {
            (0..3)
                .map(|row| -f64::from(eye.seen[k][row]) * f64::from(eye.seen[3][row]))
                .sum()
        });
        let from = P3::new(from[0], from[1], from[2]);
        let reach = |deep: f32| f64::from(picture.pixel(deep)) + AIR;
        let met = picture.meets(from, way, long, eye.far, &finished);
        let part = |place: P3, deep: f32| match met {
            Met::At(met) => ((f64::from(deep) - met) * long).abs() <= reach(deep),
            Met::Never => false,
            Met::Within => {
                let off = way * reach(deep);
                finished(place + off) < 0.0 || finished(place + -off) < 0.0
            }
        };
        let (mut line, mut face) = (None, None);
        for (index, item) in self.items.iter().enumerate() {
            if !shown(index) {
                continue;
            }
            if let Some(shape) = shapes.get(item.lines) {
                for [a, b] in shape.indices.as_chunks::<2>().0 {
                    let (Some(a), Some(b)) = (corner(shape, *a), corner(shape, *b)) else {
                        continue;
                    };
                    if let Some(deep) = picture.line(a, b) {
                        nearer(&mut line, deep, index);
                    }
                }
            }
            if let Some(shape) = item.faces.and_then(|faces| shapes.get(faces)) {
                let vertex = |index: u32| shape.vertices.get(index as usize);
                for [a, b, c] in shape.indices.as_chunks::<3>().0 {
                    let (Some(a), Some(b), Some(c)) = (vertex(*a), vertex(*b), vertex(*c)) else {
                        continue;
                    };
                    let seen = |vertex| seen(&eye.seen, vertex);
                    let Some((deep, along)) = picture.triangle(seen(a), seen(b), seen(c)) else {
                        continue;
                    };
                    // Only a face that would be picked before what was
                    // found is asked where it is, so a press asks the part
                    // a few times at most.
                    if closer(&face, deep) && part(on(a, b, c, along), deep) {
                        face = Some((deep, index));
                    }
                }
            }
        }
        let found = match (line, face) {
            (Some((near, line)), Some((far, _))) if near < far * (1.0 - CLEAR) => line,
            (_, Some((_, item))) | (Some((_, item)), None) => item,
            (None, None) => return None,
        };
        let hole = self.items[found].hole.and_then(|hole| {
            let item = self.items.iter().position(|item| item.statement == hole)?;
            shown(item).then_some(item)
        });
        Some(hole.unwrap_or(found))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_math::V3;

    /// A project with a frame that leans, a loop with a corner that turns
    /// inward drawn in it, the region inside the loop and the walls it
    /// makes, and a run on the region.
    const LEANING: &str = "units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Bevel(origin=5 0 -3, normal=0 -1 2, u=1 0 0)
curve Ell Loop(frame=Bevel
    0 0
    40 0
    40 3
    20 3
    20 6
    0 6
)
surface Chamfer Region(loop=Ell)
surface Sides Extrude(loop=Ell, low=-4, high=1.5, side=outside)
run Face(setup=Top, tool=T1, on=Chamfer, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    fn project() -> Project {
        Project::read(LEANING).unwrap()
    }

    fn point(vertex: &[f32; FLOATS]) -> P3 {
        P3::new(
            f64::from(vertex[0]),
            f64::from(vertex[1]),
            f64::from(vertex[2]),
        )
    }

    /// How far above a frame's plane a vertex is.
    fn above(frame: &Frame, vertex: &[f32; FLOATS]) -> f64 {
        (point(vertex) - frame.origin).dot(frame.normal)
    }

    fn well_formed(shape: &Shape) {
        let corners = if shape.lines { 2 } else { 3 };
        assert_eq!(shape.indices.len() % corners, 0);
        assert!(!shape.indices.is_empty());
        for index in &shape.indices {
            assert!((*index as usize) < shape.vertices.len());
        }
        // Nothing of the drawing has a normal, so all of it is drawn in one
        // flat colour.
        for vertex in &shape.vertices {
            assert!(vertex[..3].iter().all(|f| f.is_finite()));
            assert_eq!(vertex[3..], [0.0; 3]);
        }
    }

    #[test]
    fn there_is_one_item_for_each_frame_curve_and_surface_in_that_order() {
        let project = project();
        let made = made(&project, 50.0);
        let kinds: Vec<_> = made
            .iter()
            .map(|m| (m.line, m.index, m.faces.is_some()))
            .collect();
        assert_eq!(
            kinds,
            [
                (Line::Frame, 0, false),
                (Line::Curve, 0, false),
                (Line::Surface, 0, true),
                (Line::Surface, 1, true),
            ]
        );
        for one in &made {
            well_formed(&one.lines);
            assert!(one.lines.lines);
            if let Some(faces) = &one.faces {
                well_formed(faces);
                assert!(!faces.lines);
            }
        }
    }

    #[test]
    fn a_curve_and_a_region_lie_in_their_frames_plane_though_it_leans() {
        let project = project();
        let plane = &project.frames[0];
        assert!(plane.normal.y < -0.1, "the frame leans");
        let made = made(&project, 50.0);
        let region = made[2].faces.as_ref().unwrap();
        for shape in [&made[1].lines, &made[2].lines, region] {
            for vertex in &shape.vertices {
                assert!(above(plane, vertex).abs() < 1e-4, "{vertex:?}");
            }
        }
        // The loop's corners are where the frame puts them.
        let corners = &project.curves[0].corners;
        assert_eq!(made[1].lines.vertices.len(), corners.len() * 2);
        for (i, corner) in corners.iter().enumerate() {
            assert_eq!(made[1].lines.vertices[i * 2], spot(plane.at(*corner)));
        }
    }

    #[test]
    fn a_region_is_filled_inside_its_loop_and_nowhere_else() {
        let project = project();
        let corners = &project.curves[0].corners;
        let cut = triangles(corners);
        // Every triangle runs the way the loop does, and together they
        // cover what the loop holds: 40 by 3 and 20 by 3.
        let mut covered = 0.0;
        for [a, b, c] in &cut {
            let area = turn(corners[*a], corners[*b], corners[*c]);
            assert!(area > 0.0);
            covered += area / 2.0;
        }
        assert!((covered - 180.0).abs() < 1e-9, "{covered}");
        assert_eq!(cut.len(), corners.len() - 2);

        // The same loop written the other way round is filled the same.
        let mut back = corners.clone();
        back.reverse();
        let covered: f64 = triangles(&back)
            .iter()
            .map(|[a, b, c]| turn(back[*a], back[*b], back[*c]) / 2.0)
            .sum();
        assert!((covered + 180.0).abs() < 1e-9, "{covered}");
    }

    /// A plate with a floor that has two posts standing in it, one of
    /// them written the other way round.
    const POSTS: &str = "units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
frame Deep(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep
    5 5
    55 5
    55 55
    5 55
)
curve Post Loop(frame=Deep
    10 10
    20 10
    20 20
    10 20
)
curve Pin Loop(frame=Deep
    30 30
    30 40
    45 40
    45 30
)
surface Floor Region(loop=Rim, less=Post Pin)
";

    /// The triangles of a shape of faces, in the two directions of a
    /// frame that lies along x and y.
    fn faces(shape: &Shape) -> Vec<[[f64; 2]; 3]> {
        let at = |index: u32| {
            let vertex = shape.vertices[index as usize];
            [f64::from(vertex[0]), f64::from(vertex[1])]
        };
        let corners = shape.indices.chunks(3);
        corners.map(|c| [at(c[0]), at(c[1]), at(c[2])]).collect()
    }

    #[test]
    fn a_region_is_filled_between_its_loop_and_its_islands_and_each_is_drawn() {
        let project = Project::read(POSTS).unwrap();
        let made = made(&project, 50.0);
        let floor = made.last().unwrap();
        assert_eq!((floor.line, floor.index), (Line::Surface, 0));
        let filled = floor.faces.as_ref().unwrap();
        well_formed(filled);
        well_formed(&floor.lines);

        // The triangles all run one way and cover the loop less the
        // islands: 50 by 50, less 10 by 10 and 15 by 10.
        let faces = faces(filled);
        let mut covered = 0.0;
        for [a, b, c] in &faces {
            let area = turn(*a, *b, *c);
            assert!(area > 0.0);
            covered += area / 2.0;
        }
        assert!((covered - 2250.0).abs() < 1e-9, "{covered}");

        // No triangle holds a point inside an island, and one holds each
        // point between them.
        let holds = |p: [f64; 2]| {
            faces.iter().any(|[a, b, c]| {
                turn(*a, *b, p) >= 0.0 && turn(*b, *c, p) >= 0.0 && turn(*c, *a, p) >= 0.0
            })
        };
        for inside in [[15.0, 15.0], [11.0, 19.0], [37.0, 35.0], [44.0, 31.0]] {
            assert!(!holds(inside), "{inside:?}");
        }
        for between in [
            [7.0, 7.0],
            [25.0, 25.0],
            [15.0, 25.0],
            [50.0, 35.0],
            [25.0, 12.0],
        ] {
            assert!(holds(between), "{between:?}");
        }

        // The region's lines are its loop's sides and every island's.
        assert_eq!(floor.lines.indices.len(), (4 + 4 + 4) * 2);
        let drawn = |curve: usize| {
            let corners = &project.curves[curve].corners;
            corners.iter().all(|corner| {
                let spot = spot(project.frames[0].at(*corner));
                floor.lines.vertices.contains(&spot)
            })
        };
        assert!(drawn(0) && drawn(1) && drawn(2));
    }

    /// The drawing of a project, and its shapes, as a part holds them.
    fn drawing(project: &Project) -> (Drawing, Vec<Arc<Shape>>) {
        let mut shapes = Vec::new();
        let mut items = Vec::new();
        for made in made(project, 50.0) {
            shapes.push(Arc::new(made.lines));
            let lines = shapes.len() - 1;
            let faces = made.faces.map(|faces| {
                shapes.push(Arc::new(faces));
                shapes.len() - 1
            });
            items.push(Item {
                statement: project.statement(made.line, made.index).unwrap(),
                lines,
                faces,
                always: made.always,
                cut: made.cut,
                hole: made
                    .walls_of
                    .and_then(|c| project.statement(Line::Curve, c)),
            });
        }
        let drawing = Drawing {
            lit: lit(project, &items),
            brings: brings(project, &items),
            items,
            reach: 50.0,
        };
        (drawing, shapes)
    }

    #[test]
    fn an_islands_side_is_picked_as_what_is_drawn_there_and_its_inside_is_not() {
        let project = Project::read(POSTS).unwrap();
        let (drawing, shapes) = drawing(&project);
        // The eye is 100 over the middle of the floor and looks straight
        // down, so one unit of the floor is three pixels of the picture.
        let eye = Eye {
            seen: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [-30.0, -30.0, -95.0, 1.0],
            ],
            fov: std::f32::consts::FRAC_PI_2,
            near: 1.0,
            far: 1000.0,
        };
        let press = |x: f32, y: f32, chosen: Option<usize>, geometry: bool| {
            let at = [300.0 + (x - 30.0) * 3.0, 300.0 - (y - 30.0) * 3.0];
            let shown = |item| drawing.shown(item, chosen.as_slice(), geometry);
            drawing.pick(&shapes, &eye, [600.0, 600.0], at, shown, anywhere)
        };
        // made: the frame, the three curves, the surface.
        let floor = project.statement(Line::Surface, 0);
        assert_eq!(drawing.brings[floor.unwrap()], [0, 1, 2, 3]);
        for (chosen, geometry) in [(None, false), (None, true), (floor, false)] {
            let press = |x, y| press(x, y, chosen, geometry);
            assert_eq!(press(25.0, 25.0), Some(4));
            assert_eq!(press(15.0, 15.0), None);
            assert_eq!(press(37.0, 35.0), None);
            // Beside an island's side, on the region, the region is
            // picked; inside the island its curve, when it is drawn, and
            // the region's own lines when it is not.
            assert_eq!(press(20.5, 15.0), Some(4));
            let curve = |at: usize| Some(if geometry || chosen.is_some() { at } else { 4 });
            assert_eq!(press(19.5, 15.0), curve(2));
            assert_eq!(press(37.0, 39.5), curve(3));
        }
    }

    #[test]
    fn surfaces_and_holes_are_drawn_always_and_other_frames_and_curves_when_brought() {
        let text = "units mm
stock Box(w=60, l=60, h=12, x=0, y=0, z=0)
tool T1 Drill(dia=4.0, point=118, flute_len=30)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Low(origin=0 0 -3, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Low
    5 5
    55 5
    55 55
    5 55
)
curve Post Circle(frame=Low, centre=30 30, dia=6)
curve One Circle(frame=Deck, centre=10 10, dia=4)
curve Other Circle(frame=Deck, centre=50 10, dia=4)
surface Floor Region(loop=Rim, less=Post)
surface Round Extrude(loop=One, low=-12, high=0, side=inside)
surface Apart Extrude(loop=Other, low=-12, high=0, side=inside)
run Drill(setup=Top, tool=T1, holes=One, depth=13, peck=4, back=0.5,
          feed=150, lift=5, spindle=3000, coolant=on)
";
        let project = Project::read(text).unwrap();
        let (drawing, _) = drawing(&project);
        let named = |item: usize| {
            let statement = &project.statements[drawing.items[item].statement];
            statement.name.as_deref().unwrap()
        };
        let all: Vec<_> = (0..drawing.items.len())
            .map(|item| {
                let it = &drawing.items[item];
                (named(item), it.always, it.cut)
            })
            .collect();
        assert_eq!(
            all,
            [
                ("Deck", false, false),
                ("Low", false, false),
                ("Rim", false, false),
                ("Post", false, false),
                ("One", true, true),
                ("Other", true, false),
                ("Floor", true, false),
                ("Round", true, true),
                ("Apart", true, false),
            ]
        );
        let shown = |chosen: Option<usize>, geometry: bool| -> Vec<&str> {
            let shown = (0..drawing.items.len())
                .filter(|item| drawing.shown(*item, chosen.as_slice(), geometry));
            shown.map(named).collect()
        };
        let targets = ["One", "Other", "Floor", "Round", "Apart"];
        assert_eq!(shown(None, false), targets);
        assert_eq!(shown(None, true).len(), drawing.items.len());
        // A surface brings the loops it is made of and their frames, a
        // curve its frame, and a frame itself. A run brings nothing. A
        // circle that is an island and no hole is not always drawn.
        let statement = |line, index| project.statement(line, index);
        let floor = shown(statement(Line::Surface, 0), false);
        assert_eq!(
            floor,
            ["Low", "Rim", "Post", "One", "Other", "Floor", "Round", "Apart"]
        );
        let one = shown(statement(Line::Curve, 2), false);
        assert_eq!(one, ["Deck", "One", "Other", "Floor", "Round", "Apart"]);
        let deck = shown(statement(Line::Frame, 0), false);
        assert_eq!(deck, ["Deck", "One", "Other", "Floor", "Round", "Apart"]);
        assert_eq!(shown(statement(Line::Run, 0), false), targets);
        // Several chosen at once bring what each of them brings.
        let both = [statement(Line::Frame, 0), statement(Line::Surface, 0)];
        let both: Vec<usize> = both.into_iter().flatten().collect();
        let shown: Vec<&str> = (0..drawing.items.len())
            .filter(|item| drawing.shown(*item, &both, false))
            .map(named)
            .collect();
        assert_eq!(
            shown,
            ["Deck", "Low", "Rim", "Post", "One", "Other", "Floor", "Round", "Apart"]
        );
        // Nothing past the items is drawn.
        assert!(!drawing.shown(drawing.items.len(), &[], true));
    }

    #[test]
    fn an_extrudes_ends_stand_at_its_low_and_high_along_the_normal() {
        let project = project();
        let plane = &project.frames[0];
        let made = made(&project, 50.0);
        let faces = made[3].faces.as_ref().unwrap();
        for shape in [&made[3].lines, faces] {
            let heights: Vec<f64> = shape.vertices.iter().map(|v| above(plane, v)).collect();
            for height in &heights {
                assert!(
                    (height + 4.0).abs() < 1e-4 || (height - 1.5).abs() < 1e-4,
                    "{height}"
                );
            }
            assert!(heights.iter().any(|h| *h < 0.0) && heights.iter().any(|h| *h > 0.0));
        }
        // Two loops of six sides and six uprights, and two triangles to
        // each of six walls.
        assert_eq!(made[3].lines.indices.len(), (6 + 6 + 6) * 2);
        assert_eq!(faces.indices.len(), 6 * 2 * 3);
        // Each end of a wall is over a corner of the loop.
        for (i, vertex) in faces.vertices.iter().enumerate() {
            let corner = project.curves[0].corners[i % 6];
            let over = point(vertex) - plane.at(corner);
            let aside = over - plane.normal * over.dot(plane.normal);
            assert!(aside.length() < 1e-4, "{aside:?}");
        }
    }

    #[test]
    fn a_frames_arrow_is_along_its_normal_and_sized_by_the_stock() {
        let project = project();
        let plane = &project.frames[0];
        for reach in [10.0_f32, 500.0] {
            let shape = &made(&project, reach)[0].lines;
            let size = f64::from(reach) * ARROW;
            // The arrow runs from the origin to its tip.
            assert_eq!(shape.vertices[0], spot(plane.origin));
            let shaft = point(&shape.vertices[1]) - plane.origin;
            assert!((shaft.dot(plane.normal) - size).abs() < size * 1e-4);
            assert!((shaft.length() - size).abs() < size * 1e-4);
            // Nothing is higher than the tip, and the mark along `u` is
            // the farthest thing across.
            let far = |way: V3| {
                shape
                    .vertices
                    .iter()
                    .map(|v| (point(v) - plane.origin).dot(way))
                    .fold(f64::NEG_INFINITY, f64::max)
            };
            assert!((far(plane.normal) - size).abs() < size * 1e-4);
            assert!((far(plane.u) - size / 2.0).abs() < size * 1e-4);
            assert!(far(plane.v()) < size / 4.0);
        }
    }

    #[test]
    fn a_statement_lights_its_own_item_and_a_run_the_surface_it_cuts() {
        let project = project();
        let items: Vec<Item> = made(&project, 50.0)
            .iter()
            .enumerate()
            .map(|(at, made)| Item {
                statement: project.statement(made.line, made.index).unwrap(),
                lines: at,
                faces: None,
                always: true,
                cut: false,
                hole: None,
            })
            .collect();
        let lit = lit(&project, &items);
        let by_line: Vec<_> = project
            .statements
            .iter()
            .zip(&lit)
            .map(|(placed, lit)| (placed.line, lit.first().copied()))
            .collect();
        assert_eq!(
            by_line,
            [
                (Line::Units, None),
                (Line::Stock, None),
                (Line::Tool, None),
                (Line::Setup, None),
                (Line::Frame, Some(0)),
                (Line::Curve, Some(1)),
                (Line::Surface, Some(2)),
                (Line::Surface, Some(3)),
                (Line::Run, Some(2)),
            ]
        );
    }

    #[test]
    fn a_run_for_a_drill_lights_each_hole_it_drills_and_the_walls_round_it() {
        let text = "units mm
stock Box(w=60, l=60, h=12, x=0, y=0, z=0)
tool T1 Drill(dia=4.0, point=118, flute_len=30)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve One Circle(frame=Deck, centre=10 10, dia=4)
curve Two Circle(frame=Deck, centre=30 10, dia=4)
curve Other Circle(frame=Deck, centre=50 10, dia=4)
surface Round Extrude(loop=Two, low=-12, high=0, side=inside)
surface Apart Extrude(loop=Other, low=-12, high=0, side=inside)
run Drill(setup=Top, tool=T1, holes=One Two, depth=13, peck=4, back=0.5,
          feed=150, lift=5, spindle=3000, coolant=on)
";
        let project = Project::read(text).unwrap();
        let items: Vec<Item> = made(&project, 50.0)
            .iter()
            .enumerate()
            .map(|(at, made)| Item {
                statement: project.statement(made.line, made.index).unwrap(),
                lines: at,
                faces: None,
                always: true,
                cut: false,
                hole: None,
            })
            .collect();
        let lit = lit(&project, &items);
        let run = project.statement(Line::Run, 0).unwrap();
        let mut names: Vec<&str> = lit[run]
            .iter()
            .filter_map(|item| project.statements[items[*item].statement].name.as_deref())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["One", "Round", "Two"]);
    }

    #[test]
    fn the_walls_of_a_hole_are_the_holes_and_are_lit_with_it() {
        let text = "units mm
stock Box(w=60, l=60, h=12, x=0, y=0, z=0)
tool T1 Drill(dia=4.0, point=118, flute_len=30)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Hole Circle(frame=Deck, centre=10 10, dia=4)
curve Boss Circle(frame=Deck, centre=30 10, dia=8)
curve Ring Circle(frame=Deck, centre=50 10, dia=8)
surface Bore Extrude(loop=Hole, low=-12, high=0, side=inside)
surface Post Extrude(loop=Boss, low=-12, high=0, side=outside)
surface Disc Region(loop=Ring)
";
        let project = Project::read(text).unwrap();
        let (drawing, _) = drawing(&project);
        let named = |name: &str| {
            let at = |placed: &bedev_project::Placed| placed.name.as_deref() == Some(name);
            project.statements.iter().position(at).unwrap()
        };
        let item = |name: &str| {
            let at = |item: &Item| item.statement == named(name);
            drawing.items.iter().position(at).unwrap()
        };
        // Walls with the tool inside on a hole are the hole's; walls with
        // the tool outside, and a region, are no hole's.
        let holes: Vec<_> = ["Bore", "Post", "Disc", "Hole"]
            .map(|name| drawing.items[item(name)].hole)
            .into();
        assert_eq!(holes, [Some(named("Hole")), None, None, None]);
        assert_eq!(drawing.lit[named("Hole")], [item("Hole"), item("Bore")]);
        assert_eq!(drawing.lit[named("Bore")], [item("Bore")]);
    }

    /// An eye at the origin looking down -Z, in a picture 200 by 100.
    const EYE: Eye = Eye {
        seen: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        fov: std::f32::consts::FRAC_PI_2,
        near: 1.0,
        far: 100.0,
    };
    const SIZE: [f32; 2] = [200.0, 100.0];

    /// Every item is drawn.
    fn all(_: usize) -> bool {
        true
    }

    /// The part is everywhere: no face is looked through.
    fn anywhere(_: P3) -> f64 {
        -1.0
    }

    /// A block with a pocket in its top, the top's region drawn over the
    /// whole of the block as an import says it, and a hole bored through.
    const POCKET: &str = "units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
frame Top(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Outline Loop(frame=Top
    0 0
    60 0
    60 60
    0 60
)
surface Outer Region(loop=Outline)
frame Deep(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Pocket Loop(frame=Deep
    20 20
    40 20
    40 40
    20 40
)
surface Floor Region(loop=Pocket)
surface Sides Extrude(loop=Pocket, low=0, high=5, side=inside)
curve Hole Circle(frame=Top, centre=10 10, dia=4)
surface Bore Extrude(loop=Hole, low=-20, high=0, side=inside)
";

    /// What a press over a place of the pocketed block's top picks, the eye
    /// 95 over the middle of the top looking straight down, with the part
    /// where `finished` says it is.
    fn pressed(x: f64, y: f64, finished: impl Fn(P3) -> f64) -> Option<String> {
        let project = Project::read(POCKET).unwrap();
        let (drawing, shapes) = drawing(&project);
        let eye = Eye {
            seen: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [-30.0, -30.0, -95.0, 1.0],
            ],
            fov: std::f32::consts::FRAC_PI_2,
            near: 1.0,
            far: 1000.0,
        };
        // A unit of the top, 95 away, is 300 / 95 pixels of the picture.
        let pixels = 300.0 / 95.0;
        let at = [
            300.0 + (x as f32 - 30.0) * pixels,
            300.0 - (y as f32 - 30.0) * pixels,
        ];
        let item = drawing.pick(&shapes, &eye, [600.0, 600.0], at, all, finished)?;
        let statement = &project.statements[drawing.items[item].statement];
        statement.name.clone()
    }

    #[test]
    fn a_region_is_looked_through_where_the_part_is_not_to_the_face_below() {
        let project = Project::read(POCKET).unwrap();
        let part = |p: P3| project.finished(p);
        // Over the pocket's opening the top is in the air, and the floor
        // below is picked.
        assert_eq!(pressed(30.0, 30.0, part).as_deref(), Some("Floor"));
        assert_eq!(pressed(23.0, 36.0, part).as_deref(), Some("Floor"));
        // Where the top is the part's, it is picked.
        assert_eq!(pressed(50.0, 50.0, part).as_deref(), Some("Outer"));
        assert_eq!(pressed(10.0, 40.0, part).as_deref(), Some("Outer"));
        // With the part everywhere, the top is picked over the pocket too.
        assert_eq!(pressed(30.0, 30.0, anywhere).as_deref(), Some("Outer"));
    }

    #[test]
    fn a_press_into_a_hole_through_the_top_picks_the_hole_on_its_walls() {
        let project = Project::read(POCKET).unwrap();
        let part = |p: P3| project.finished(p);
        // The eye looks into the hole aslant: past the top, which is in
        // the air there, the ray meets the hole's far wall, and the walls
        // are the hole's.
        assert_eq!(pressed(10.0, 10.0, part).as_deref(), Some("Hole"));
        assert_eq!(pressed(10.0, 10.0, anywhere).as_deref(), Some("Outer"));
    }

    /// A square of `half` about the eye's line of sight, `deep` in front
    /// of the eye: its sides as lines, and its inside as faces if asked.
    fn square(half: f32, deep: f32, faces: bool) -> Shape {
        let corner = |x: f32, y: f32| [x * half, y * half, -deep, 0.0, 0.0, 0.0];
        Shape {
            lines: !faces,
            vertices: vec![
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ],
            indices: if faces {
                vec![0, 1, 2, 0, 2, 3]
            } else {
                vec![0, 1, 1, 2, 2, 3, 3, 0]
            },
        }
    }

    /// A drawing of surfaces, each a square with its sides and its inside.
    fn squares(all: &[(f32, f32)]) -> (Drawing, Vec<Arc<Shape>>) {
        let mut drawing = Drawing::default();
        let mut shapes = Vec::new();
        for (at, (half, deep)) in all.iter().enumerate() {
            shapes.push(Arc::new(square(*half, *deep, false)));
            shapes.push(Arc::new(square(*half, *deep, true)));
            drawing.items.push(Item {
                statement: at,
                lines: at * 2,
                faces: Some(at * 2 + 1),
                always: true,
                cut: false,
                hole: None,
            });
        }
        (drawing, shapes)
    }

    #[test]
    fn a_press_on_a_face_or_near_a_line_picks_and_a_press_on_nothing_does_not() {
        // A square of 10 seen 10 away, in a picture whose half height of 50
        // pixels is one unit across at one unit away: its sides are 50
        // pixels from the middle.
        let (drawing, shapes) = squares(&[(10.0, 10.0)]);
        let pick = |x: f32, y: f32| drawing.pick(&shapes, &EYE, SIZE, [x, y], all, anywhere);
        assert_eq!(pick(100.0, 50.0), Some(0));
        assert_eq!(pick(60.0, 20.0), Some(0));
        // Outside the square but within reach of its side, and then not.
        assert_eq!(pick(150.0 + NEAR - 0.5, 50.0), Some(0));
        assert_eq!(pick(150.0 + NEAR + 0.5, 50.0), None);
        assert_eq!(pick(100.0, 99.0), Some(0));
        assert_eq!(pick(190.0, 50.0), None);
        // A picture of no size shows nothing to press.
        assert_eq!(
            drawing.pick(&shapes, &EYE, [200.0, 0.0], [100.0, 0.0], all, anywhere),
            None
        );
    }

    #[test]
    fn the_face_nearest_the_eye_is_picked_whichever_was_made_first() {
        // A small square in front of a large one, and the other way about.
        let (drawing, shapes) = squares(&[(10.0, 20.0), (2.0, 10.0)]);
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], all, anywhere),
            Some(1)
        );
        // Beside the small square only the large one is under the cursor.
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 30.0], all, anywhere),
            Some(0)
        );

        let (drawing, shapes) = squares(&[(2.0, 10.0), (10.0, 20.0)]);
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], all, anywhere),
            Some(0)
        );
    }

    #[test]
    fn a_face_hides_the_lines_behind_it_and_a_line_clearly_in_front_is_picked() {
        // The far square's side lies behind the near square's face.
        let (drawing, shapes) = squares(&[(10.0, 10.0), (10.0, 20.0)]);
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [125.0, 50.0], all, anywhere),
            Some(0)
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [112.0, 50.0], all, anywhere),
            Some(0)
        );

        // A square of lines only stands half way to a large square's face:
        // its side is picked, and the face beside it.
        let (mut drawing, shapes) = squares(&[(10.0, 20.0), (2.0, 10.0)]);
        drawing.items[1].faces = None;
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [110.0, 50.0], all, anywhere),
            Some(1)
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], all, anywhere),
            Some(0)
        );

        // A line hardly nearer the eye than the face is not clearly in front
        // of it: its side is 10.05 pixels from the middle.
        let (mut drawing, shapes) = squares(&[(10.0, 20.0), (4.0, 19.9)]);
        drawing.items[1].faces = None;
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [110.0, 50.0], all, anywhere),
            Some(0)
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [160.0, 50.0], all, anywhere),
            None
        );
    }

    #[test]
    fn of_two_lines_the_nearer_is_picked_and_of_two_that_coincide_the_first() {
        // Two squares that look the same size from the eye.
        let (drawing, shapes) = squares(&[(20.0, 20.0), (10.0, 10.0)]);
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [150.0, 50.0], all, anywhere),
            Some(1)
        );

        // A curve and the region made of it share every line. Just outside
        // the region the curve is picked, being made first; on the region,
        // the region.
        let (mut drawing, shapes) = squares(&[(10.0, 10.0)]);
        drawing.items.insert(
            0,
            Item {
                statement: 7,
                lines: 0,
                faces: None,
                always: false,
                cut: false,
                hole: None,
            },
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [152.0, 50.0], all, anywhere),
            Some(0)
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [148.0, 50.0], all, anywhere),
            Some(1)
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], all, anywhere),
            Some(1)
        );
        // While the curve is not drawn, its lines are the region's.
        let region = |item: usize| item == 1;
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [152.0, 50.0], region, anywhere),
            Some(1)
        );
    }

    #[test]
    fn a_press_on_a_holes_walls_picks_the_hole_while_it_is_drawn() {
        // The square's inside stands for walls, and a line-only item made
        // of its sides for the hole they are.
        let (mut drawing, shapes) = squares(&[(10.0, 10.0)]);
        drawing.items[0].hole = Some(7);
        drawing.items.push(Item {
            statement: 7,
            lines: 0,
            faces: None,
            always: true,
            cut: false,
            hole: None,
        });
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], all, anywhere),
            Some(1)
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [150.0, 50.0], all, anywhere),
            Some(1)
        );
        // With the hole not drawn the walls are picked as they are.
        let walls = |item: usize| item == 0;
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], walls, anywhere),
            Some(0)
        );
    }

    #[test]
    fn only_what_is_drawn_is_picked() {
        let (drawing, shapes) = squares(&[(10.0, 10.0), (10.0, 20.0)]);
        let far = |item: usize| item == 1;
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], far, anywhere),
            Some(1)
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [150.0, 50.0], far, anywhere),
            None
        );
        let none = |_: usize| false;
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], none, anywhere),
            None
        );
    }

    #[test]
    fn nothing_behind_the_eye_or_nearer_than_is_drawn_is_picked() {
        let (drawing, shapes) = squares(&[(10.0, -10.0)]);
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], all, anywhere),
            None
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [150.0, 50.0], all, anywhere),
            None
        );
        let (drawing, shapes) = squares(&[(0.5, 0.5)]);
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 50.0], all, anywhere),
            None
        );

        // A line that comes from behind the eye is picked where it is in
        // front of it.
        let through = Shape {
            lines: true,
            vertices: vec![
                [0.0, -2.0, 5.0, 0.0, 0.0, 0.0],
                [0.0, -2.0, -20.0, 0.0, 0.0, 0.0],
            ],
            indices: vec![0, 1],
        };
        let drawing = Drawing {
            items: vec![Item {
                statement: 0,
                lines: 0,
                faces: None,
                always: true,
                cut: false,
                hole: None,
            }],
            ..Drawing::default()
        };
        let shapes = [Arc::new(through)];
        // Four away the line is half a unit under the line of sight, which
        // is 25 pixels.
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [100.0, 75.0], all, anywhere),
            Some(0)
        );
        assert_eq!(
            drawing.pick(&shapes, &EYE, SIZE, [130.0, 75.0], all, anywhere),
            None
        );
    }
}
