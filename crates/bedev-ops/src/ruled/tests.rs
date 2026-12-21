use super::*;
use crate::tests::{endmill, findings, leaning};
use bedev_path::{between, Motion};
use bedev_stock::Blank;
use bedev_surface::Drawing;

const PASS: Pass = Pass {
    feed: 800.0,
    plunge: 300.0,
    lift: 5.0,
    stepdown: 100.0,
    leave: None,
};

const CHORD: f64 = 0.01;

/// How far past the walls a tool's side may be found and still be on
/// them: what measuring ruled walls and sampling the tool may miss.
const ON: f64 = 1e-6;

/// A square of `2 a` about the origin, its corners rounded to `r`, moved
/// by `by`.
fn rounded(a: f64, r: f64, by: [f64; 2]) -> Outline {
    let p = |x: f64, y: f64| [x + by[0], y + by[1]];
    let arc = |x, y| Edge::Arc {
        centre: p(x, y),
        ccw: true,
    };
    let b = a - r;
    Outline::new(
        vec![
            p(-b, -a),
            p(b, -a),
            p(a, -b),
            p(a, b),
            p(b, a),
            p(-b, a),
            p(-a, b),
            p(-a, -b),
        ],
        vec![
            Edge::Line,
            arc(b, -b),
            Edge::Line,
            arc(b, b),
            Edge::Line,
            arc(-b, b),
            Edge::Line,
            arc(-b, -b),
        ],
    )
    .expect("a rounded square")
}

/// A square of `2 a` about `by`.
fn square(a: f64, by: [f64; 2]) -> Outline {
    Outline::polygon(vec![
        [by[0] - a, by[1] - a],
        [by[0] + a, by[1] - a],
        [by[0] + a, by[1] + a],
        [by[0] - a, by[1] + a],
    ])
}

/// A line and an arc of radius `r` about the origin that turns through
/// twice `half`: a D on its back.
fn d(r: f64, half: f64) -> Outline {
    let (s, c) = half.psin_cos();
    Outline::new(
        vec![[r * c, r * s], [r * c, -r * s]],
        vec![
            Edge::Line,
            Edge::Arc {
                centre: [0.0, 0.0],
                ccw: true,
            },
        ],
    )
    .expect("a D")
}

/// Walls ruled between two loops drawn in a frame that leans, the high
/// one `height` above the low.
fn ruled(low: Outline, high: Outline, height: f64, side: ToolSide) -> Ruled {
    let (origin, u, v) = leaning();
    let up = u.cross(v);
    Ruled::of(
        Drawing {
            origin,
            u,
            v,
            outline: low,
        },
        Drawing {
            origin: origin + up * height,
            u,
            v,
            outline: high,
        },
        side,
    )
    .expect("ruled walls")
}

/// A boss 20 across at its foot and 17 across 12 above it, set off to one
/// side there, its upright corners rounded to 3 at both ends: walls that
/// lean differently on each side.
fn boss() -> Ruled {
    ruled(
        rounded(10.0, 3.0, [0.0, 0.0]),
        rounded(8.5, 3.0, [0.4, -0.3]),
        12.0,
        ToolSide::Outside,
    )
}

/// A D on its back 8 round at its foot, and 6.5 round 10 above it with
/// an arc that turns through less: paired arcs that turn through
/// different angles, and two sharp corners.
fn d_boss() -> Ruled {
    ruled(d(8.0, 1.0), d(6.5, 0.8), 10.0, ToolSide::Outside)
}

/// A square boss 20 across at its foot and 16 across 10 above it, set off
/// to one side there: flat walls and sharp corners.
fn square_boss() -> Ruled {
    ruled(
        square(10.0, [0.0, 0.0]),
        square(8.0, [0.5, 0.5]),
        10.0,
        ToolSide::Outside,
    )
}

/// A pocket 22 across at its foot and 24 across 12 above it, set off to
/// one side there, its upright corners rounded to 4 at its foot and 5 at
/// its top: walls that lean out, so that none stands over another.
fn pocket() -> Ruled {
    ruled(
        rounded(11.0, 4.0, [0.0, 0.0]),
        rounded(12.0, 5.0, [0.3, 0.0]),
        12.0,
        ToolSide::Inside,
    )
}

fn cases() -> [Ruled; 4] {
    [boss(), d_boss(), square_boss(), pocket()]
}

/// A round blank about the walls' axis, from their low loop to their high
/// loop, wide enough to hold them. Where a ruling leans along the walls
/// as well as across them, the tool's end, square to it, goes below the
/// low loop's plane on one side, and nothing stands there.
fn blank(walls: &Ruled) -> Stock {
    let blank = Blank::Cylinder {
        base: walls.at([0.0, 0.0], 0.0),
        axis: walls.axis(),
        radius: 22.0,
        height: walls.height(),
    };
    Stock::new(blank, Some(0.5)).expect("stock")
}

fn plan(walls: &Ruled, tool: &Tool, how: &Pass, direction: Direction) -> Result<Path, OpsError> {
    let stock = blank(walls);
    side_ruled(
        walls,
        tool,
        &stock,
        how,
        Some(CHORD),
        None,
        direction,
        SetupId(0),
        ToolId(1),
    )
}

fn cut(walls: &Ruled, direction: Direction) -> Path {
    plan(walls, &endmill(6.0), &PASS, direction).expect("planned")
}

/// The moves of a path that go round the walls: every cut at a feed
/// along the walls, each from the step before it.
fn round(path: &Path) -> Vec<(Pose, Pose)> {
    path.steps
        .windows(2)
        .filter(|w| {
            matches!(
                w[1].motion,
                Motion::Cut {
                    contact: Contact::Flank,
                    ..
                }
            )
        })
        .map(|w| (w[0].pose, w[1].pose))
        .collect()
}

/// How far into the walls the side of a tool of radius `r` standing at
/// `pose` goes at its deepest, measured as the walls measure it, over its
/// length between the two loops: less than nothing where it stands off
/// them.
fn into(walls: &Ruled, pose: &Pose, r: f64) -> f64 {
    let step = 1e-5;
    let mut most = f64::NEG_INFINITY;
    let reach = walls.height() / pose.axis.dot(walls.axis()) + 2.0 * r;
    for k in 0..=(reach / 0.25) as usize {
        let on = pose.tip + pose.axis * (k as f64 * 0.25);
        // Toward the walls is where their distance grows fastest, square
        // to the tool's axis.
        let grows = |w: V3| {
            walls.distance_tool_side(on + w * step) - walls.distance_tool_side(on + w * -step)
        };
        let g = V3::new(grows(V3::X), grows(V3::Y), grows(V3::Z));
        let Some(toward) = (g - pose.axis * g.dot(pose.axis)).unit() else {
            continue;
        };
        let aside = pose.axis.cross(toward);
        for j in -8..=8 {
            let (s, c) = (f64::from(j) * 2.5f64.to_radians()).psin_cos();
            let q = on + (toward * c + aside * s) * r;
            let height = walls.locate(q).1;
            if height > ON && height < walls.height() - ON {
                most = most.max(walls.distance_tool_side(q));
            }
        }
    }
    most
}

/// How far a tool laid along walls that twist goes into them at most: a
/// tool that stands off a ruling square to neither end of it, where the
/// walls turn about the ruling between its ends, is nearer them at the
/// end it turns farther from by its radius less the cosine of that.
/// Nothing for walls that do not twist.
fn twist(walls: &Ruled, pass: &[Station]) -> f64 {
    pass.iter()
        .map(|s| {
            let high = walls
                .normal(s.piece, s.along, walls.height())
                .expect("a normal");
            let low = walls.normal(s.piece, s.along, 0.0).expect("a normal");
            s.off * (1.0 - s.normal.dot(low).min(s.normal.dot(high)))
        })
        .fold(0.0, f64::max)
}

#[test]
fn the_tools_side_lies_along_the_walls_and_never_goes_past_them() {
    for walls in cases() {
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = cut(&walls, direction);
            let moves = round(&path);
            assert!(moves.len() > 8);
            let pass = pass_along(&walls, 3.0, Some(CHORD), direction).expect("pass");
            let twist = twist(&walls, &pass);
            for (from, to) in &moves {
                for k in 0..=4 {
                    let pose = between(from, to, f64::from(k) / 4.0);
                    let into = into(&walls, &pose, 3.0);
                    assert!(into <= twist + ON, "{into} at {pose:?}");
                }
            }
            // At each place it stands, the side of the tool is on the
            // walls along the ruling between the loops, or off them by no
            // more than the chords lie off the arcs.
            for station in pass {
                assert!(station.off - 3.0 <= CHORD + 1e-12);
                for k in 1..10 {
                    let height = walls.height() * f64::from(k) / 10.0;
                    let pose = station.pose(height);
                    let side = pose.tip + station.normal * -3.0;
                    let off = walls.distance_tool_side(side);
                    assert!(off <= twist + ON, "{off}");
                    assert!(off >= -(station.off - 3.0) - ON, "{off}");
                }
            }
        }
    }
}

#[test]
fn every_pose_round_the_walls_stands_along_the_ruling_it_lies_on() {
    for walls in cases() {
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = cut(&walls, direction);
            let pass = pass_along(&walls, 3.0, Some(CHORD), direction).expect("pass");
            for station in &pass {
                let (low, high) = walls.ruling(station.piece, station.along);
                let way = (high - low).unit().expect("a ruling");
                assert!((station.axis - way).length() < 1e-12);
                assert!((station.low - low).length() < 1e-12);
                // Square to the ruling, and halfway between the way the
                // walls face at its two ends.
                let normal = facing(&walls, station.piece, station.along).expect("a normal");
                assert!(station.normal.dot(way).abs() < 1e-12);
                // The same as the walls', but where the tool turns about
                // a corner.
                let turning = station.along == 1.0 && (station.normal - normal).length() > 1e-9;
                assert!(turning || station.normal.dot(normal) > 1.0 - 1e-12);
            }
            // The pass goes from its start round every station and back,
            // each pose the station's own.
            let moves = round(&path);
            assert_eq!(moves.len(), pass.len());
            for ((_, to), station) in moves.iter().zip(pass[1..].iter().chain(&pass[..1])) {
                assert_eq!(*to, station.pose(0.0));
            }
            assert!(!path.has_fixed_axis());
            for step in &path.steps {
                assert!((step.pose.axis.length() - 1.0).abs() < 1e-12);
                assert!(step.pose.axis.dot(walls.axis()) > 0.9);
            }
        }
    }
}

#[test]
fn round_a_sharp_corner_the_tool_turns_about_the_ruling_there() {
    for walls in [square_boss(), d_boss()] {
        let pass = pass_along(&walls, 3.0, Some(CHORD), Direction::Conventional).expect("pass");
        let mut turned = 0;
        for i in 0..walls.pieces() {
            let (low, high) = walls.ruling((i + 1) % walls.pieces(), 0.0);
            let way = (high - low).unit().expect("a ruling");
            // In the order they turn through, from the first wall's end.
            let first = facing(&walls, i, 1.0).expect("a normal");
            let mut about: Vec<&Station> = pass
                .iter()
                .filter(|s| (s.low - low).length() < 1e-9)
                .collect();
            about.sort_by(|a, b| {
                a.normal
                    .dot(first)
                    .total_cmp(&b.normal.dot(first))
                    .reverse()
            });
            // Both walls' ends, and the turn between them.
            assert!(about.len() > 3, "{}", about.len());
            for (a, b) in about.iter().zip(about.iter().skip(1)) {
                assert!((a.axis - way).length() < 1e-9);
                assert!((b.axis - way).length() < 1e-9);
                // A chord of the turn spans no more than its share.
                let (p, q) = (a.pose(0.0).tip, b.pose(0.0).tip);
                let angle = a
                    .normal
                    .cross(b.normal)
                    .length()
                    .patan2(a.normal.dot(b.normal));
                assert!(
                    (q - p).length() <= 2.0 * (3.0 + CHORD) * (angle / 2.0).psin() + 1e-9,
                    "{}",
                    (q - p).length()
                );
                assert!(angle < 0.2);
            }
            turned += 1;
        }
        assert_eq!(turned, walls.pieces());
    }
}

#[test]
fn where_the_walls_twist_the_tool_turns_from_them_by_half_the_twist_at_either_end() {
    // The D's arcs turn through different angles, so its walls twist
    // about their rulings there.
    let walls = d_boss();
    let pass = pass_along(&walls, 3.0, Some(CHORD), Direction::Climb).expect("pass");
    let (mut half, mut whole): (f64, f64) = (0.0, 0.0);
    for s in &pass {
        let low = walls.normal(s.piece, s.along, 0.0).expect("a normal");
        let high = walls
            .normal(s.piece, s.along, walls.height())
            .expect("a normal");
        if (s.normal - facing(&walls, s.piece, s.along).expect("a normal")).length() > 1e-12 {
            // The tool turning about a corner.
            continue;
        }
        assert!((s.normal.dot(low) - s.normal.dot(high)).abs() < 1e-12);
        half = half.max(s.off * (1.0 - s.normal.dot(low)));
        whole = whole.max(s.off * (1.0 - low.dot(high)));
    }
    // Square to them at one end, it would go a quarter as far again into
    // them at the other.
    assert!(whole > 1e-3, "{whole}");
    assert!(half < 0.3 * whole, "{half} {whole}");
}

/// A square boss 20 across at its foot and 16 across 10 above it, the
/// middle of its front pushed in by `dent` at its foot and by as much
/// less at its top as it is smaller there, so that each side is flat: a
/// corner there that points away from a tool outside.
fn dented_boss(dent: f64) -> Ruled {
    let dented = |a: f64| {
        Outline::polygon(vec![
            [-a, -a],
            [0.0, -a + dent * a / 10.0],
            [a, -a],
            [a, a],
            [-a, a],
        ])
    };
    ruled(dented(10.0), dented(8.0), 10.0, ToolSide::Outside)
}

#[test]
fn a_corner_that_points_away_and_hardly_turns_is_gone_past_standing_off_both_sides() {
    // Pushed in by 2 microns: the front turns through 0.02 degrees in its
    // middle, as loops whose arcs are fitted to a model do.
    let walls = dented_boss(0.002);
    let path = cut(&walls, Direction::Climb);
    let pass = pass_along(&walls, 3.0, Some(CHORD), Direction::Climb).expect("pass");
    for (from, to) in round(&path) {
        for k in 0..=4 {
            let pose = between(&from, &to, f64::from(k) / 4.0);
            let into = into(&walls, &pose, 3.0);
            assert!(into <= ON, "{into} at {pose:?}");
        }
    }
    // At the corner it stands once, halfway between square to either
    // side, off both by as much more as that takes.
    let (dent, _) = walls.ruling(1, 0.0);
    let at: Vec<&Station> = pass
        .iter()
        .filter(|s| (s.low - dent).length() < 1e-9)
        .collect();
    assert_eq!(at.len(), 1);
    let (from, to) = (
        facing(&walls, 0, 1.0).expect("a normal"),
        facing(&walls, 1, 0.0).expect("a normal"),
    );
    assert!(from.dot(to) < 1.0 - 1e-9);
    let s = at[0];
    assert!((s.normal - (from + to).unit().expect("a way")).length() < 1e-12);
    assert!((s.off * s.normal.dot(from) - 3.0).abs() < 1e-9, "{}", s.off);
    assert!(s.off - 3.0 < 1e-6, "{}", s.off);
    // Pushed in farther, the corner turns through more than standing off
    // by the chord tolerance makes up for, and the tool cannot reach in.
    let refused = plan(&dented_boss(1.0), &endmill(6.0), &PASS, Direction::Climb).err();
    assert!(
        matches!(refused, Some(OpsError::InsideCorner { radius, needs, .. }) if radius == 0.0 && needs == 3.0),
        "{refused:?}"
    );
    // So does one with no chord tolerance to stand off by.
    let stock = blank(&walls);
    let unsaid = side_ruled(
        &walls,
        &endmill(6.0),
        &stock,
        &PASS,
        None,
        None,
        Direction::Climb,
        SetupId(0),
        ToolId(1),
    )
    .err();
    assert!(
        matches!(
            unsaid,
            Some(OpsError::InsideCorner { .. }) | Some(OpsError::Chord)
        ),
        "{unsaid:?}"
    );
}

#[test]
fn where_an_arc_meets_a_line_the_pass_has_one_station_on_the_walls() {
    let walls = boss();
    let pass = pass_along(&walls, 3.0, Some(CHORD), Direction::Conventional).expect("pass");
    for i in 0..walls.pieces() {
        let (low, _) = walls.ruling(i, 0.0);
        let at: Vec<&Station> = pass
            .iter()
            .filter(|s| (s.low - low).length() < 1e-9)
            .collect();
        assert_eq!(at.len(), 1, "{i}");
        assert_eq!(at[0].off, 3.0);
    }
    for (a, b) in pass.iter().zip(pass.iter().skip(1).chain(&pass[..1])) {
        assert!(!a.same(b));
    }
}

#[test]
#[ignore = "slow"]
fn the_path_gouges_nothing_and_travels_through_no_material() {
    for walls in [boss(), square_boss(), pocket()] {
        let stock = blank(&walls);
        let part = |p: P3| stock.blank().distance(p).max(-walls.distance_tool_side(p));
        for lead in [None, Some(2.0)] {
            let path = side_ruled(
                &walls,
                &endmill(6.0),
                &stock,
                &PASS,
                Some(CHORD),
                lead,
                Direction::Climb,
                SetupId(0),
                ToolId(1),
            )
            .expect("planned");
            assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
        }
    }
    // Walls that twist along their rulings are gone into by no more
    // than half the twist takes at either end: here less than checking
    // finds, where a tool square to them at one end went into them at
    // the other by more.
    let walls = d_boss();
    let stock = blank(&walls);
    let path = cut(&walls, Direction::Climb);
    let part = |p: P3| stock.blank().distance(p).max(-walls.distance_tool_side(p));
    assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
}

#[test]
fn more_standing_along_a_ruling_than_the_flutes_are_long_is_cut_in_levels_from_the_top() {
    let walls = boss();
    let mut short = endmill(6.0);
    short.flute_len = Some(8.0);
    let deep = plan(&walls, &short, &PASS, Direction::Climb).err();
    assert!(
        matches!(deep, Some(OpsError::TooDeep { level, cuts }) if level > 12.0 && cuts == 8.0),
        "{deep:?}"
    );
    let stepped = Pass {
        stepdown: 7.0,
        ..PASS
    };
    let path = plan(&walls, &short, &stepped, Direction::Climb).expect("in levels");
    // Each level's plunge ends where its pass starts: the first halfway
    // up and the last at the low loop.
    let plunges: Vec<f64> = path
        .steps
        .iter()
        .filter(|s| {
            matches!(
                s.motion,
                Motion::Cut {
                    contact: Contact::Face,
                    ..
                }
            )
        })
        .map(|s| {
            let pass = pass_along(&walls, 3.0, Some(CHORD), Direction::Climb).expect("pass");
            let along = (s.pose.tip - pass[0].pose(0.0).tip).dot(pass[0].axis);
            along * pass[0].rise
        })
        .collect();
    assert_eq!(plunges.len(), 2);
    assert!((plunges[0] - 6.0).abs() < 1e-9, "{plunges:?}");
    assert!(plunges[1].abs() < 1e-9, "{plunges:?}");
    // No ruling is cut more than the stepdown along it at once.
    let rise = round(&path)
        .iter()
        .map(|(_, to)| to.axis.dot(walls.axis()))
        .fold(1.0, f64::min);
    assert!(6.0 / rise <= 7.0);
}

#[test]
fn a_tool_wider_than_an_inside_corner_is_refused_where_the_corner_is_tightest() {
    // Rounded to 4 at the foot and 5 at the top: a tool of radius 3 fits
    // and one of 4.5 does not, nor one of 3 with 1.5 to leave.
    let walls = pocket();
    assert!(plan(&walls, &endmill(6.0), &PASS, Direction::Climb).is_ok());
    let wide = plan(&walls, &endmill(9.0), &PASS, Direction::Climb).err();
    let Some(OpsError::InsideCorner { radius, needs, at }) = wide else {
        panic!("{wide:?}");
    };
    assert!(
        (radius - 4.0).abs() < 1e-9 && needs == 4.5,
        "{radius} {needs}"
    );
    assert!(walls.locate(at).1.abs() < 1e-9);
    let leaving = Pass {
        leave: Some(1.5),
        ..PASS
    };
    let left = plan(&walls, &endmill(6.0), &leaving, Direction::Climb).err();
    assert!(
        matches!(left, Some(OpsError::InsideCorner { needs, .. }) if needs == 4.5),
        "{left:?}"
    );
    // A sharp corner inside walls fits no tool.
    let sharp = ruled(
        square(10.0, [0.0, 0.0]),
        square(9.0, [0.0, 0.0]),
        10.0,
        ToolSide::Inside,
    );
    let refused = plan(&sharp, &endmill(2.0), &PASS, Direction::Climb).err();
    assert!(
        matches!(refused, Some(OpsError::InsideCorner { radius, needs, .. }) if radius == 0.0 && needs == 1.0),
        "{refused:?}"
    );
    let said = refused.expect("refused").to_string();
    assert!(said.contains("inside corner"), "{said}");
}

#[test]
fn the_tightest_place_of_paired_arcs_is_where_the_line_between_their_spokes_comes_nearest() {
    // An arc of 5 at the foot whose spoke turns a quarter and shrinks to
    // 4 at the top.
    let low = Piece {
        from: [0.0, -5.0],
        to: [5.0, 0.0],
        edge: Edge::Arc {
            centre: [0.0, 0.0],
            ccw: true,
        },
    };
    let high = Piece {
        from: [4.0, 0.0],
        to: [0.0, 4.0],
        edge: Edge::Arc {
            centre: [0.0, 0.0],
            ccw: true,
        },
    };
    let walls = pocket();
    let (r, height) = tightest(&walls, 1, &low, &high);
    // The line from (0, -5) to (4, 0) comes within 20 / 41^0.5 of the
    // centre, 25/41 of the way along it.
    assert!((r - 20.0 / 41f64.sqrt()).abs() < 1e-12, "{r}");
    assert!((height - walls.height() * 25.0 / 41.0).abs() < 1e-12);
}

#[test]
fn choices_that_make_no_sense_are_refused() {
    let walls = boss();
    let tool = endmill(6.0);
    let stock = blank(&walls);
    let with = |tool: &Tool, chord: Option<f64>, lead: Option<f64>, how: &Pass| {
        side_ruled(
            &walls,
            tool,
            &stock,
            how,
            chord,
            lead,
            Direction::Climb,
            SetupId(0),
            ToolId(1),
        )
        .err()
    };
    assert_eq!(with(&tool, None, None, &PASS), Some(OpsError::Chord));
    assert_eq!(with(&tool, Some(0.0), None, &PASS), Some(OpsError::Chord));
    assert_eq!(
        with(&tool, Some(CHORD), Some(0.0), &PASS),
        Some(OpsError::Lead)
    );
    let bad = Pass {
        stepdown: 0.0,
        ..PASS
    };
    assert_eq!(
        with(&tool, Some(CHORD), None, &bad),
        Some(OpsError::Stepdown)
    );
    let ball = Tool::new(Kind::Ballmill, 6.0);
    assert_eq!(
        with(&ball, Some(CHORD), None, &PASS),
        Some(OpsError::Tool(Kind::Ballmill))
    );
    let mut slot = Tool::new(Kind::TSlotCutter, 20.0);
    slot.flute_len = Some(3.0);
    slot.neck_dia = Some(8.0);
    slot.neck_len = Some(20.0);
    assert_eq!(
        with(&slot, Some(CHORD), None, &PASS),
        Some(OpsError::Tool(Kind::TSlotCutter))
    );
    // Square walls with the tool inside go round no corner and need no
    // chord tolerance.
    let inside = ruled(
        Outline::polygon(vec![[-10.0, -8.0], [10.0, -8.0], [10.0, 8.0], [-10.0, 8.0]]),
        Outline::polygon(vec![[-11.0, -9.0], [11.0, -9.0], [11.0, 9.0], [-11.0, 9.0]]),
        10.0,
        ToolSide::Inside,
    );
    let sharp = plan(&inside, &tool, &PASS, Direction::Climb).err();
    assert!(
        matches!(sharp, Some(OpsError::InsideCorner { .. })),
        "{sharp:?}"
    );
    // Nothing stands over walls the blank is below.
    let under = Stock::new(
        Blank::Box {
            min: P3::new(-50.0, -50.0, -100.0),
            max: P3::new(50.0, 50.0, -90.0),
        },
        Some(1.0),
    )
    .expect("stock");
    let nothing = side_ruled(
        &walls,
        &tool,
        &under,
        &PASS,
        Some(CHORD),
        None,
        Direction::Climb,
        SetupId(0),
        ToolId(1),
    )
    .err();
    assert_eq!(nothing, Some(OpsError::NothingStands));
}

#[test]
fn a_lead_comes_down_its_own_axis_and_feeds_in_square_to_the_walls() {
    for walls in [boss(), pocket()] {
        let stock = blank(&walls);
        let path = side_ruled(
            &walls,
            &endmill(6.0),
            &stock,
            &PASS,
            Some(CHORD),
            Some(2.0),
            Direction::Climb,
            SetupId(0),
            ToolId(1),
        )
        .expect("led");
        let start = pass_along(&walls, 3.0, Some(CHORD), Direction::Climb).expect("pass")[0];
        let steps = &path.steps;
        // Over the lead, down it, in to the start, round, out and up.
        let led = start.farther(2.0).pose(0.0);
        assert_eq!(steps[1].pose, led);
        assert_eq!(steps[2].pose, start.pose(0.0));
        assert_eq!(steps[steps.len() - 2].pose, led);
        let down = steps[1].pose.tip - steps[0].pose.tip;
        assert!(down.cross(led.axis).length() < 1e-9 && down.dot(led.axis) < 0.0);
        let inward = steps[2].pose.tip - steps[1].pose.tip;
        assert!((inward + start.normal * 2.0).length() < 1e-9);
    }
    // In a pocket 22 across at most, a lead of 20 crosses to the far
    // walls.
    let walls = pocket();
    let stock = blank(&walls);
    let far = side_ruled(
        &walls,
        &endmill(6.0),
        &stock,
        &PASS,
        Some(CHORD),
        Some(20.0),
        Direction::Climb,
        SetupId(0),
        ToolId(1),
    )
    .err();
    assert_eq!(far, Some(OpsError::NoLead));
}

#[test]
fn the_pass_climbs_one_way_round_and_goes_the_other_way_conventionally() {
    for walls in [boss(), pocket()] {
        let climb = pass_along(&walls, 3.0, Some(CHORD), Direction::Climb).expect("pass");
        let conventional =
            pass_along(&walls, 3.0, Some(CHORD), Direction::Conventional).expect("pass");
        assert_eq!(climb[0], conventional[0]);
        let mut back = conventional[1..].to_vec();
        back.reverse();
        assert_eq!(climb[1..], back[..]);
        // Seen along the axis, the tool goes round with the walls on its
        // right when it climbs.
        let turn: f64 = climb
            .iter()
            .zip(climb.iter().skip(1).chain(&climb[..1]))
            .map(|(a, b)| {
                let (p, q) = (
                    a.low - walls.at([0.0, 0.0], 0.0),
                    b.low - walls.at([0.0, 0.0], 0.0),
                );
                p.cross(q).dot(walls.axis())
            })
            .sum();
        let inside = walls.tool_side() == ToolSide::Inside;
        assert_eq!(turn > 0.0, inside);
    }
}
