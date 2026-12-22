//! The round at the foot of walls: what the finished part has where walls
//! meet what lies at their low end, in place of a sharp corner between
//! the two.
//!
//! A round of radius `f` stands in the space the tool takes: at each
//! height `h` under `f` above the low end, the space is what lies farther
//! from the walls than the round of a ball of radius `f` that rolls along
//! both leaves, which is `f - √(f² - (f - h)²)`.
//!
//! The round belongs to the walls, and every space that stands on the
//! plane of the walls' low end and ends at the walls' loop keeps it: the
//! floor of the pocket whose walls have it, and the other walls of that
//! pocket. Such a space is told of the round by `told`.

use std::fmt;

use bedev_math::{Portable as _, P3, V3};

use crate::{Edge, Outline, ToolSide};

/// Two planes, or two loops, nearer each other than this everywhere are
/// one, in millimetres: well under what checking a path reports, and more
/// than what is left out of a number written with four decimals.
const SAME: f64 = 1e-3;

/// A space that reaches less than this into the round at the foot of
/// walls is not found to, in millimetres.
const INTO: f64 = 1e-2;

/// Two axes whose directions differ by less than this are along each
/// other.
const ALONG: f64 = 1e-6;

/// Why a space cannot stand on the plane of walls with a round at their
/// foot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FootError {
    /// It takes some of the round and has no loop of its own there: none
    /// of the loops that bound it is the walls' loop.
    Takes,
    /// One of its loops is the walls' loop, and it has another round
    /// there already. Holds the radius it has, in millimetres.
    Differs(f64),
}

impl fmt::Display for FootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FootError::Takes => write!(
                f,
                "it takes some of the round away, and none of its loops is the walls' loop"
            ),
            FootError::Differs(radius) => write!(
                f,
                "one loop has one round at its foot, and that one has a round of {radius:.3} mm already"
            ),
        }
    }
}

/// The signed distance, in the plane of across and height, from a point
/// `s` across from walls, positive into the material, and `h` above their
/// low end, to the space a round of radius `radius` at their foot leaves.
/// Nothing for a point that is beside no part of the round, where the
/// walls or their low end decide.
///
/// It is the true distance wherever the nearest point of the walls is the
/// nearest all the way there, and nowhere more than the true distance.
pub(crate) fn round(s: f64, h: f64, radius: f64) -> Option<f64> {
    (s > -radius && h < radius).then(|| (s + radius).phypot(radius - h) - radius)
}

/// A loop that bounds a space, with the side of it the space is on.
pub(crate) struct Bound<'a> {
    pub outline: &'a Outline,
    pub side: ToolSide,
    /// The radius of the round at its foot, nothing when it has none.
    pub foot: &'a mut f64,
}

/// Walls with a round at their foot, as a space is told of them.
pub(crate) struct Walls<'a> {
    pub radius: f64,
    pub axis: V3,
    pub side: ToolSide,
    pub outline: &'a Outline,
    /// Where a point of the walls' low end is.
    pub at: &'a dyn Fn([f64; 2]) -> P3,
    /// The signed distance, in the walls' plane, from a point of it to
    /// the loops that keep it out of the space on the tool's side.
    pub kept_out: &'a dyn Fn([f64; 2]) -> Option<f64>,
}

/// A space that stands on a plane.
pub(crate) struct Space<'a> {
    pub axis: V3,
    /// Where a point lies: in the space's plane, and how high over it.
    pub locate: &'a dyn Fn(P3) -> ([f64; 2], f64),
    pub bounds: Vec<Bound<'a>>,
}

/// How far a point of a plane is from a space that stands on it: negative
/// in the space.
fn across(bounds: &[Bound], uv: [f64; 2]) -> f64 {
    let out = |b: &Bound| match b.side {
        ToolSide::Inside => -b.outline.depth(uv),
        ToolSide::Outside => b.outline.depth(uv),
    };
    bounds.iter().map(out).fold(f64::NEG_INFINITY, f64::max)
}

/// Whether no point of one outline is farther than `SAME` from the other.
fn lies_on(one: &Outline, other: &Outline) -> bool {
    const PARTS: usize = 16;
    one.pieces().all(|piece| {
        let of = |t: f64| match piece.edge {
            Edge::Line => [0, 1].map(|k| piece.from[k] + (piece.to[k] - piece.from[k]) * t),
            Edge::Arc { centre, ccw } => {
                let turn = if ccw { piece.sweep() } else { -piece.sweep() } * t;
                let (sin, cos) = turn.psin_cos();
                let d = [piece.from[0] - centre[0], piece.from[1] - centre[1]];
                [
                    centre[0] + d[0] * cos - d[1] * sin,
                    centre[1] + d[0] * sin + d[1] * cos,
                ]
            }
        };
        (0..=PARTS).all(|k| other.off(of(k as f64 / PARTS as f64)) <= SAME)
    })
}

/// Tells a space of the round at the foot of walls. A space that stands
/// on the plane of the walls' low end and has the walls' loop among its
/// own, on the same side, keeps the round there from now on. One that
/// has not, and would take some of the round, is refused. Any other space
/// has nothing to do with it.
pub(crate) fn told(space: Space, walls: &Walls) -> Result<(), FootError> {
    if (space.axis - walls.axis).length() > ALONG {
        return Ok(());
    }
    // The walls' loop, drawn in the space's plane.
    let mut level = true;
    let mut there = |uv: [f64; 2]| {
        let (uv, height) = (space.locate)((walls.at)(uv));
        level &= height.abs() <= SAME;
        uv
    };
    let corners = walls.outline.corners().iter().map(|&c| there(c)).collect();
    let edges = walls.outline.edges().iter().map(|&edge| match edge {
        Edge::Line => Edge::Line,
        Edge::Arc { centre, ccw } => Edge::Arc {
            centre: there(centre),
            ccw,
        },
    });
    let edges = edges.collect();
    // Turned and moved, a sound outline stays one.
    let Ok(drawn) = Outline::new(corners, edges) else {
        return Ok(());
    };
    if !level {
        return Ok(());
    }
    let mut space = space;
    for bound in &mut space.bounds {
        if bound.side == walls.side
            && lies_on(&drawn, bound.outline)
            && lies_on(bound.outline, &drawn)
        {
            if *bound.foot > 0.0 && (*bound.foot - walls.radius).abs() > SAME {
                return Err(FootError::Differs(*bound.foot));
            }
            *bound.foot = walls.radius;
            return Ok(());
        }
    }
    // How far a point of the space's plane is from the walls' loop, less
    // than nothing on the tool's side, and from the space: both change no
    // faster than the point moves, so a square whose middle is far enough
    // from either holds no point of both.
    let origin = (walls.at)([0.0, 0.0]);
    let along = [
        (walls.at)([1.0, 0.0]) - origin,
        (walls.at)([0.0, 1.0]) - origin,
    ];
    let zero = (space.locate)(origin).0;
    let turned = along.map(|d| {
        let q = (space.locate)(origin + d).0;
        [q[0] - zero[0], q[1] - zero[1]]
    });
    let beside = |uv: [f64; 2]| {
        let d = match walls.side {
            ToolSide::Inside => -drawn.depth(uv),
            ToolSide::Outside => drawn.depth(uv),
        };
        let q = [uv[0] - zero[0], uv[1] - zero[1]];
        let own = turned.map(|t| t[0] * q[0] + t[1] * q[1]);
        (d, (walls.kept_out)(own).map_or(d, |out| d.max(out)))
    };
    let (lo, hi) = drawn.bounds();
    let half = 0.5 * (hi[0] - lo[0]).max(hi[1] - lo[1]) + walls.radius;
    let mut squares = vec![([0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])], half)];
    while let Some((mid, half)) = squares.pop() {
        let reach = half * std::f64::consts::SQRT_2;
        let (d, in_walls) = beside(mid);
        let in_space = across(&space.bounds, mid);
        if d <= -walls.radius - reach || in_walls >= reach || in_space >= reach {
            continue;
        }
        let deep = -(in_walls.max(in_space).max(-walls.radius - d));
        if deep > INTO {
            return Err(FootError::Takes);
        }
        if half > INTO {
            let quarter = 0.5 * half;
            for (x, y) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                squares.push(([mid[0] + x * quarter, mid[1] + y * quarter], quarter));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Break, Extrude, ExtrudeError, Region};

    /// A pocket 20 by 14 whose outline turns inward once and has two round
    /// corners, one of them tighter than the rounds at its foot.
    fn pocket() -> Outline {
        let ccw = |centre| Edge::Arc { centre, ccw: true };
        let corners = vec![
            [0.0, 0.0],
            [17.0, 0.0],
            [20.0, 3.0],
            [20.0, 8.0],
            [12.0, 8.0],
            [12.0, 14.0],
            [1.0, 14.0],
            [0.0, 13.0],
        ];
        let mut edges = vec![Edge::Line; corners.len()];
        edges[1] = ccw([17.0, 3.0]);
        edges[6] = ccw([1.0, 13.0]);
        Outline::new(corners, edges).expect("an outline")
    }

    fn boss() -> Outline {
        Outline::circle([6.0, 6.0], 2.0)
    }

    fn post() -> Outline {
        Outline::polygon(vec![[14.0, 3.0], [16.0, 3.0], [16.0, 5.0], [14.0, 5.0]])
    }

    const ORIGIN: P3 = P3 {
        x: 3.0,
        y: -4.0,
        z: 5.0,
    };

    /// Two directions of a plane that leans every way.
    fn leaning() -> (V3, V3) {
        let u = V3::new(0.6, 0.64, 0.48);
        (u, V3::new(-0.8, 0.48, 0.36))
    }

    fn walls(outline: Outline, side: ToolSide) -> Extrude {
        let (u, v) = leaning();
        Extrude::of(ORIGIN, u, v, outline, 1.0, 7.0, side).expect("walls")
    }

    /// The floor between the pocket, the boss and the post, drawn in the
    /// plane of the walls' low end from another origin along other
    /// directions, and the pocket's, the boss's and the post's walls.
    fn part() -> (Region, [Extrude; 3]) {
        let pit = walls(pocket(), ToolSide::Inside)
            .bounded(None, vec![boss(), post()])
            .expect("bounded");
        let boss_walls = walls(boss(), ToolSide::Outside)
            .bounded(Some(pocket()), vec![post()])
            .expect("bounded");
        let post_walls = walls(post(), ToolSide::Outside)
            .bounded(Some(pocket()), vec![boss()])
            .expect("bounded");
        let (u, v) = leaning();
        // A quarter turn on, about a point of the plane.
        let turned = |o: &Outline| {
            let to = |p: [f64; 2]| [p[1] - 2.0, 5.0 - p[0]];
            let edges = o.edges().iter().map(|&edge| match edge {
                Edge::Line => Edge::Line,
                Edge::Arc { centre, ccw } => Edge::Arc {
                    centre: to(centre),
                    ccw,
                },
            });
            let corners = o.corners().iter().map(|&p| to(p)).collect();
            Outline::new(corners, edges.collect()).expect("turned")
        };
        let floor = Region::of(pit.at([5.0, 2.0], 1.0), v, -u, turned(&pocket()))
            .expect("a floor")
            .without(vec![turned(&boss()), turned(&post())])
            .expect("islands");
        (floor, [pit, boss_walls, post_walls])
    }

    /// The part with rounds of these radii at the foot of the pocket's
    /// walls, the boss's and the post's, and every surface told.
    fn footed(radii: [f64; 3]) -> (Region, [Extrude; 3]) {
        let (mut floor, walls) = part();
        let stated: Vec<Extrude> = walls
            .iter()
            .zip(radii)
            .map(|(w, r)| {
                if r > 0.0 {
                    w.clone().with_foot(r).unwrap()
                } else {
                    w.clone()
                }
            })
            .collect();
        let mut all = [stated[0].clone(), stated[1].clone(), stated[2].clone()];
        for (i, from) in stated.iter().enumerate() {
            floor.keep_foot(from).expect("the floor keeps it");
            for (j, other) in all.iter_mut().enumerate() {
                if i != j {
                    other.keep_foot(from).expect("the walls keep it");
                }
            }
        }
        (floor, all)
    }

    /// Whether a round of radius `f` along a line or a circle `s` off
    /// holds a point `h` up: nearer both than `f`, and farther than `f`
    /// from the line the round's middle runs along.
    fn under(s: f64, h: f64, f: f64) -> bool {
        s < f && h < f && (f - s) * (f - s) + (f - h) * (f - h) > f * f
    }

    /// Whether the tool takes a point: said with the pocket's walls one by
    /// one, with nothing of the distances under test.
    fn taken(uv: [f64; 2], h: f64, radii: [f64; 3]) -> bool {
        let [x, y] = uv;
        let seg = |a: [f64; 2], b: [f64; 2]| {
            let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
            let t = ((x - a[0]) * ex + (y - a[1]) * ey) / (ex * ex + ey * ey);
            let t = t.clamp(0.0, 1.0);
            (x - a[0] - t * ex).phypot(y - a[1] - t * ey)
        };
        let round_corner = |c: [f64; 2], r: f64, sx: f64, sy: f64| {
            let (dx, dy) = (x - c[0], y - c[1]);
            (dx * sx > 0.0 && dy * sy > 0.0).then(|| r - dx.phypot(dy))
        };
        let in_box = x > 0.0 && x < 20.0 && y > 0.0 && y < 14.0 && !(x > 12.0 && y > 8.0);
        let corners = [
            round_corner([17.0, 3.0], 3.0, 1.0, -1.0),
            round_corner([1.0, 13.0], 1.0, -1.0, 1.0),
        ];
        if !in_box || corners.iter().flatten().any(|&d| d <= 0.0) || h <= 0.0 {
            return false;
        }
        let pit = [
            seg([0.0, 0.0], [17.0, 0.0]),
            seg([20.0, 3.0], [20.0, 8.0]),
            seg([20.0, 8.0], [12.0, 8.0]),
            seg([12.0, 8.0], [12.0, 14.0]),
            seg([12.0, 14.0], [1.0, 14.0]),
            seg([0.0, 13.0], [0.0, 0.0]),
        ];
        let mut off = pit.into_iter().chain(corners.into_iter().flatten());
        let boss = (x - 6.0).phypot(y - 6.0) - 2.0;
        let (dx, dy) = ((x - 15.0).abs() - 1.0, (y - 4.0).abs() - 1.0);
        let post = if dx <= 0.0 && dy <= 0.0 {
            -1.0
        } else {
            dx.max(0.0).phypot(dy.max(0.0))
        };
        boss > 0.0
            && post > 0.0
            && !off.any(|s| under(s, h, radii[0]))
            && !under(boss, h, radii[1])
            && !under(post, h, radii[2])
    }

    #[test]
    fn every_surface_on_the_walls_low_end_keeps_the_rounds_and_measures_no_farther_than_points_lie()
    {
        let radii = [1.5, 0.75, 1.0];
        let (floor, [pit, boss_walls, post_walls]) = footed(radii);
        assert_eq!(floor.foot(), 1.5);
        assert_eq!(floor.island_feet(), [0.75, 1.0]);
        assert_eq!(
            pit.bounding_feet().map(|(_, f)| f).collect::<Vec<_>>(),
            [0.75, 1.0]
        );
        assert_eq!(
            boss_walls
                .bounding_feet()
                .map(|(_, f)| f)
                .collect::<Vec<_>>(),
            [1.0, 1.5]
        );
        let spaces: [&dyn Fn(P3) -> f64; 4] = [
            &|p| floor.distance_above(p),
            &|p| pit.distance_tool_side(p),
            &|p| boss_walls.distance_tool_side(p),
            &|p| post_walls.distance_tool_side(p),
        ];
        let (mut inside, mut outside) = (Vec::new(), Vec::new());
        for i in 0..84 {
            for j in 0..60 {
                for k in 0..11 {
                    let uv = [-0.4 + 0.2503 * i as f64, -0.4 + 0.2503 * j as f64];
                    let h = -0.2 + 0.2307 * k as f64;
                    let p = pit.at(uv, 1.0 + h);
                    let is = taken(uv, h, radii);
                    let d = floor.distance_above(p);
                    for (n, of) in spaces.iter().enumerate() {
                        let d = of(p);
                        assert!((d < 0.0) == is || d.abs() < 1e-9, "{n}: {uv:?} {h}: {d}");
                    }
                    // The four say one space below the walls' high end.
                    for of in &spaces[1..] {
                        assert!((of(p) - d).abs() < 1e-9, "{uv:?} {h}");
                    }
                    if h < 1.6 {
                        if is { &mut inside } else { &mut outside }.push((p, d));
                    }
                }
            }
        }
        // No point of the other kind is nearer than the distance says.
        for (n, &(p, d)) in inside.iter().enumerate().step_by(37) {
            for &(q, e) in outside.iter().skip(n % 5).step_by(5) {
                assert!((p - q).length() >= (-d).max(e) - 1e-9);
                assert!((p - q).length() >= e - d - 1e-9, "{d} {e}");
            }
        }
    }

    #[test]
    fn a_round_is_a_quarter_circle_the_walls_and_the_floor_touch() {
        let (floor, [pit, ..]) = footed([1.5, 0.0, 0.0]);
        let half = 0.5f64.sqrt();
        for of in [&(|p| floor.distance_above(p)) as &dyn Fn(P3) -> f64, &|p| {
            pit.distance_tool_side(p)
        }] {
            // Beside the wall along y = 0, where nothing else is near.
            let d = |s: f64, h: f64| of(pit.at([10.0, s], 1.0 + h));
            let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-12, "{got} {want}");
            near(d(1.5, 0.0), 0.0);
            near(d(0.0, 1.5), 0.0);
            near(d(1.5 * (1.0 - half), 1.5 * (1.0 - half)), 0.0);
            // In the middle of the round's circle, and on the way in.
            near(d(1.5, 1.5), -1.5);
            near(d(1.5 - half, 1.5 - half), -0.5);
            // In the metal of the round, and through it.
            near(d(0.0, 0.0), 1.5 * (2.0 * half.recip() / 2.0 - 1.0));
            near(d(-1.5, -1.5), 1.5 * (2.0 * 2f64.sqrt() - 1.0));
        }
    }

    #[test]
    fn the_rounds_of_one_space_do_not_depend_on_the_order_they_are_told_in() {
        let (floor, walls) = part();
        let with: Vec<Extrude> = walls
            .iter()
            .map(|w| w.clone().with_foot(0.5).expect("a foot"))
            .collect();
        let tell = |order: [usize; 3]| {
            let mut floor = floor.clone();
            for i in order {
                floor.keep_foot(&with[i]).expect("kept");
            }
            floor
        };
        assert_eq!(tell([0, 1, 2]), tell([2, 1, 0]));
        assert_ne!(tell([0, 1, 2]), floor);
        // Told again nothing changes, and of another round it is refused.
        let mut again = tell([0, 1, 2]);
        assert_eq!(again.keep_foot(&with[1]), Ok(()));
        assert_eq!(again, tell([0, 1, 2]));
        let other = walls[1].clone().with_foot(0.7).expect("a foot");
        assert_eq!(again.keep_foot(&other), Err(FootError::Differs(0.5)));
    }

    #[test]
    fn a_space_that_takes_some_of_the_round_is_refused_and_one_elsewhere_is_left_alone() {
        let (_, [pit, boss_walls, _]) = part();
        let pit = pit.with_foot(1.0).expect("a foot");
        let boss_walls = boss_walls.with_foot(1.0).expect("a foot");
        let (u, v) = leaning();
        let region = |lo: [f64; 2], hi: [f64; 2], h: f64| {
            let corners = vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
            Region::new(ORIGIN + u.cross(v) * h, u, v, corners).expect("a region")
        };
        let told = |mut r: Region, w: &Extrude| {
            let before = r.clone();
            let told = r.keep_foot(w);
            assert_eq!(r, before, "its loops are not the walls'");
            told
        };
        // Across the pocket's wall, over the boss, and a hair into a round.
        let takes = Err(FootError::Takes);
        assert_eq!(told(region([-3.0, 2.0], [3.0, 5.0], 1.0), &pit), takes);
        assert_eq!(
            told(region([1.0, 1.0], [11.0, 11.0], 1.0), &boss_walls),
            takes
        );
        assert_eq!(told(region([4.0, 0.95], [8.0, 2.0], 1.0), &pit), takes);
        // Clear of the round, inside the pocket, and up to its walls from
        // outside.
        assert_eq!(told(region([4.0, 1.0], [8.0, 2.0], 1.0), &pit), Ok(()));
        assert_eq!(told(region([-5.0, 0.0], [0.0, 5.0], 1.0), &pit), Ok(()));
        // Round the boss in the pocket, and beyond the pocket's walls.
        assert_eq!(
            told(region([4.1, 9.1], [8.0, 11.0], 1.0), &boss_walls),
            Ok(())
        );
        assert_eq!(
            told(region([-9.0, 0.0], [-1.0, 9.0], 1.0), &boss_walls),
            Ok(())
        );
        // On another plane, and the same plane seen from under it.
        assert_eq!(told(region([-3.0, 2.0], [3.0, 5.0], 0.9), &pit), Ok(()));
        let under = Region::new(
            pit.at([0.0, 0.0], 1.0),
            v,
            u,
            vec![[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 9.0]],
        );
        assert_eq!(told(under.expect("a region"), &pit), Ok(()));
    }

    #[test]
    fn a_round_with_a_break_over_it_leaves_room_for_both() {
        let plain = || walls(pocket(), ToolSide::Inside);
        let bad = Err(ExtrudeError::Foot);
        for radius in [0.0, -1.0, f64::NAN, 6.1] {
            assert_eq!(plain().with_foot(radius), bad);
        }
        let chamfered = || plain().with_break(Break::Chamfer(2.0)).expect("broken");
        assert_eq!(chamfered().with_foot(4.5), bad);
        let both = chamfered().with_foot(4.0).expect("room for both");
        let first = plain().with_foot(4.0).expect("a foot");
        assert_eq!(
            first.clone().with_break(Break::Chamfer(2.0)),
            Ok(both.clone())
        );
        assert_eq!(first.clone().with_break(Break::Round(2.1)), bad);
        // Each is where it is without the other, and no distance is more
        // than points lie apart.
        let mut points: Vec<(P3, f64)> = Vec::new();
        for k in 0..60 {
            for i in 0..80 {
                let p = plain().at([9.0, -3.0 + 0.1 * i as f64], 0.5 + 0.12 * k as f64);
                let d = both.distance_tool_side(p);
                let apart = first.distance_tool_side(p).min(1e9);
                for &(q, e) in points.iter().step_by(7) {
                    assert!((d - e).abs() <= (p - q).length() + 1e-12);
                }
                points.push((p, d));
                let broken = chamfered().distance_tool_side(p);
                assert_eq!(d < 0.0, if k < 38 { apart < 0.0 } else { broken < 0.0 });
            }
        }
    }
}
