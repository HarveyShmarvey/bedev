//! Walls ruled between two loops: read, measured and refused.

use super::*;
use bedev_surface::{LoopError, RuledError};

/// The outer walls of a thin cup 30 high: a square 25 across at its foot
/// whose back is a round of 25, leaning in 2 degrees on every side, its
/// upright corners rounded to 4 at both ends. Each wall is ruled between
/// the loop at its foot and the loop at its top, the same loop drawn
/// smaller with corners of the same round. A face run takes the stock
/// down to the top.
pub(super) const CUP: &str = "\
units mm
stock Box(w=40, l=40, h=32, x=-20, y=-20, z=32)
tool T1 Endmill(dia=10, flute_len=25)
setup Top(offset=G54, sits=0 0 0)
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 30, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base
    -8.5 -12.5
    8.5 -12.5
    arc 8.5 -8.5 ccw
    12.5 -8.5
    12.5 10.052229
    arc 8.5 10.052229 ccw
    10.119048 13.709918
    arc 0 -9.150635 ccw
    -10.119048 13.709918
    arc -8.5 10.052229 ccw
    -12.5 10.052229
    -12.5 -8.5
    arc -8.5 -8.5 ccw
)
curve Lip Loop(frame=Rim
    -7.452377 -11.452377
    7.452377 -11.452377
    arc 7.452377 -7.452377 ccw
    11.452377 -7.452377
    11.452377 9.357726
    arc 7.452377 9.357726 ccw
    8.94641 13.068233
    arc 0 -9.150635 ccw
    -8.94641 13.068233
    arc -7.452377 9.357726 ccw
    -11.452377 9.357726
    -11.452377 -7.452377
    arc -7.452377 -7.452377 ccw
)
curve Square Loop(frame=Rim
    -20 -20
    20 -20
    20 20
    -20 20
)
surface Outer Ruled(low=Foot, high=Lip, side=outside)
surface Top Region(loop=Square)
run Face(setup=Top, tool=T1, on=Top, stepover=6, stepdown=2, feed=800, plunge=300, lift=5,
         spindle=3000, coolant=on)
";

fn cup_fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(CUP.contains(from), "{from}");
    Project::read(&CUP.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

#[test]
fn the_cups_outer_walls_are_ruled_between_the_loops_at_their_foot_and_their_top() {
    let project = Project::read(CUP).expect("the cup reads");
    let outer = &project.surfaces[0];
    assert_eq!(outer.kind.word(), "Ruled");
    assert_eq!((outer.curve, outer.high), (0, Some(1)));
    assert!(outer.region().is_none() && outer.extrude().is_none());
    let walls = outer.ruled().expect("ruled walls");
    assert_eq!(walls.tool_side(), ToolSide::Outside);
    assert_eq!(walls.pieces(), 8);
    assert_eq!(walls.axis(), V3::Z);
    assert!((walls.height() - 30.0).abs() < 1e-12);
    let lean = 2f64.to_radians();
    for piece in 0..walls.pieces() {
        for along in [0.0, 0.25, 0.5, 0.75, 1.0] {
            // A ruling leans in by at least the walls' 2 degrees, and
            // every point of it is on the finished part.
            let (low, high) = walls.ruling(piece, along);
            assert!(((high.z - low.z) - 30.0).abs() < 1e-12);
            let way = high - low;
            assert!(way.z / way.length() <= lean.pcos() + 1e-9);
            for height in [0.5, 10.0, 20.0, 29.5] {
                let p = walls.point(piece, along, height);
                assert!(project.finished(p).abs() < 1e-6, "{piece} {along} {height}");
                // Out from the walls, square to the ruling, is the tool's
                // side, and in from them is the part.
                let n = walls.normal(piece, along, height).expect("a normal");
                assert!(n.dot(way).abs() < 1e-9);
                assert!(project.finished(p + n * 0.1) > 0.09);
                assert!(project.finished(p + n * -0.1) < -0.09);
            }
        }
    }
    // The front is flat, and leans back 2 degrees.
    let n = walls.normal(0, 0.5, 15.0).expect("a normal");
    let want = V3::new(0.0, -lean.pcos(), lean.psin());
    assert!((n - want).length() < 1e-7, "{n:?}");
    // Out in front of it, its distance is the true one but for the lean.
    let front = walls.point(0, 0.5, 15.0);
    let d = outer.distance_tool_side(front + want * 2.0);
    assert!((-2.0..-2.0 * 0.995).contains(&d), "{d}");
}

#[test]
#[ignore = "slow"]
fn the_cup_is_planned_and_checked() {
    let project = Project::read(CUP).expect("the cup reads");
    let planned = project.plan().expect("planned");
    let found = project.check(&planned, 0.01).expect("checked");
    assert_eq!(found, vec![vec![]]);
}

#[test]
fn the_cup_is_drawn_from_walls_unsteady_by_no_less_than_they_are_found_to_be() {
    let project = Project::read(CUP).expect("the cup reads");
    let outer = &project.surfaces[0];
    let walls = outer.ruled().expect("ruled walls");
    // The round at its back turns through less at the top than at the
    // foot.
    assert!(!outer.steady());
    let by = outer.unsteady_by();
    assert!(by > 0.0 && by < 0.05, "{by}");
    assert_eq!(project.surfaces[1].unsteady_by(), 0.0);
    let mut state = 17_u64;
    let mut some = move |low: f64, high: f64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        low + (high - low) * ((state >> 11) as f64 / (1u64 << 53) as f64)
    };
    // Pairs of points near and far, all through the blank and beside the
    // walls: the distance from the part never changes by more than the
    // way between two of them and what the walls are unsteady by.
    for n in 0..60_000 {
        let mut p = P3::new(some(-22.0, 22.0), some(-22.0, 22.0), some(-2.0, 34.0));
        if n % 2 == 0 {
            let piece = some(0.0, walls.pieces() as f64) as usize;
            p = walls.point(piece, some(0.0, 1.0), some(0.0, 30.0));
            p = p + V3::new(some(-0.5, 0.5), some(-0.5, 0.5), some(-0.5, 0.5)) * 0.02;
        }
        let way = V3::new(some(-0.5, 0.5), some(-0.5, 0.5), some(-0.5, 0.5));
        let Some(way) = way.unit() else { continue };
        let q = p + way * 10f64.ppowf(some(-4.0, 1.0));
        let past = (project.finished(q) - project.finished(p)).abs() - (q - p).length();
        assert!(
            past <= by,
            "{p:?} {q:?}: {past:e} past the way, over {by:e}"
        );
    }
    assert_draws_the_finished_part(&project, &coarse(&project), CUP);
}

/// The outer walls of cad-demo-three, the tube the cup's walls are drawn
/// from: 30 long, its ends open. Here it stands on one end in a blank 2
/// wider all round than its foot, whose ends are the tube's, and the
/// owner holds it on its side and cuts it from each end. A pass round
/// the loop at the walls' foot, square to it, leaves a little on them at
/// the foot and as much as their lean more at the far end, and a pass
/// with the tool's side along the rulings takes it off.
///
/// It is planned and checked and not written: the machine does not yet
/// write a path whose tool turns as it goes.
pub(super) const TUBE: &str = "\
units mm
stock Box(w=29, l=32.349, h=30, x=-14.5, y=-14.5, z=30)
tool T1 Endmill(dia=10, flute_len=35, shank_dia=10, stickout=45, gauge_len=63.5,
     holder_nose_dia=32, holder_nose_len=20, holder_body_dia=50)
setup End(offset=G54, sits=0 0 0)
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 30, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base
    -8.5 -12.5
    8.5 -12.5
    arc 8.5 -8.5 ccw
    12.5 -8.5
    12.5 10.052229
    arc 8.5 10.052229 ccw
    10.119048 13.709918
    arc 0 -9.150635 ccw
    -10.119048 13.709918
    arc -8.5 10.052229 ccw
    -12.5 10.052229
    -12.5 -8.5
    arc -8.5 -8.5 ccw
)
curve Lip Loop(frame=Rim
    -7.452377 -11.452377
    7.452377 -11.452377
    arc 7.452377 -7.452377 ccw
    11.452377 -7.452377
    11.452377 9.357726
    arc 7.452377 9.357726 ccw
    8.94641 13.068233
    arc 0 -9.150635 ccw
    -8.94641 13.068233
    arc -7.452377 9.357726 ccw
    -11.452377 9.357726
    -11.452377 -7.452377
    arc -7.452377 -7.452377 ccw
)
surface Rough Extrude(loop=Foot, low=0, high=30, side=outside)
surface Outer Ruled(low=Foot, high=Lip, side=outside)
run Side(setup=End, tool=T1, walls=Rough, stepdown=30, direction=climb, chord=0.01, leave=0.2,
         feed=800, plunge=300, lift=5, spindle=4000, coolant=on)
run Side(setup=End, tool=T1, walls=Outer, stepdown=35, direction=climb, chord=0.01, lead=2,
         feed=600, plunge=200, lift=5, spindle=4000, coolant=on)
";

#[test]
#[ignore = "slow"]
fn the_tubes_walls_are_cut_with_the_tools_side_and_check_clean() {
    let project = Project::read(TUBE).expect("the tube reads");
    let planned = project.plan().expect("planned");
    let swarf = &planned[1].path;
    let walls = project.surfaces[1].ruled().expect("ruled walls");
    // Every pose round the walls leans along a ruling, from the low loop
    // to the high, by no more than the walls lean.
    assert!(!swarf.has_fixed_axis());
    for step in &swarf.steps {
        let lean = step.pose.axis.dot(walls.axis()).pacos().to_degrees();
        assert!(lean < 3.0, "{lean}");
    }
    // Nothing cut that the tube keeps, nothing above the flutes in
    // material, and nothing left standing on the walls.
    let report = project
        .report(&planned, Checks::ALL, 0.01)
        .expect("checked");
    for run in &report.runs {
        assert_eq!(run.findings, Some(vec![]));
        let body = run.body.as_ref().expect("judged");
        assert!(
            body.touches.is_empty() && body.unjudged.is_empty(),
            "{body:?}"
        );
        // The tool's side is in the cut all the way up the walls.
        let along = run.engagement.and_then(|e| e.axial).expect("in the cut");
        assert!(along.amount > 29.0 && along.amount < 35.0, "{along:?}");
    }
    let left = report.leftover.expect("measured");
    assert_eq!((left.cells, left.unprobed), (0, 0), "{left}");
}

#[test]
fn ruled_walls_are_turned_round_with_the_side_the_tool_is_on() {
    let inside = CUP.replace("side=outside", "side=inside");
    let edit = project_statement(CUP, Line::Surface, 0);
    let out = set(CUP, edit, Spot::Field("side"), "inside").expect("set");
    assert_eq!(out, inside);
    let read = Project::read(&out).expect("read");
    let walls = read.surfaces[0].ruled().expect("ruled walls");
    assert_eq!(walls.tool_side(), ToolSide::Inside);
    let outside = Project::read(CUP).expect("read");
    let p = walls.point(3, 0.5, 12.0);
    let n = walls.normal(3, 0.5, 12.0).expect("a normal");
    let was = outside.surfaces[0].ruled().expect("ruled walls");
    assert!((n + was.normal(3, 0.5, 12.0).expect("a normal")).length() < 1e-12);
    let q = p + n * 0.5;
    assert!(read.surfaces[0].distance_tool_side(q) < 0.0);
    assert!(outside.surfaces[0].distance_tool_side(q) > 0.0);
    // And back again, to the text there was.
    let back = set(&out, edit, Spot::Field("side"), "outside").expect("set");
    assert_eq!(back, CUP);
    assert_eq!(Project::read(&back).expect("read"), outside);
}

fn project_statement(text: &str, line: Line, index: usize) -> usize {
    let project = Project::read(text).expect("read");
    project.statement(line, index).expect("a statement")
}

#[test]
fn loops_that_make_no_ruled_walls_are_refused_on_the_surfaces_line() {
    let line = CUP
        .lines()
        .position(|l| l.starts_with("surface Outer"))
        .expect("the walls")
        + 1;
    let ruled = |e| Some((line, Fault::Ruled(e)));
    assert_eq!(
        cup_fault("low=Foot, high=Lip", "low=Lip, high=Foot"),
        ruled(RuledError::Above)
    );
    assert_eq!(
        cup_fault("high=Lip", "high=Square"),
        ruled(RuledError::Pieces { low: 8, high: 4 })
    );
    assert_eq!(
        cup_fault(
            "frame Rim(origin=0 0 30, normal=0 0 1",
            "frame Rim(origin=0 0 30, normal=0 1 10"
        ),
        ruled(RuledError::Parallel)
    );
    // The top's first round corner made sharp, which takes a line out
    // of the text above the walls.
    assert_eq!(
        cup_fault("    arc 7.452377 -7.452377 ccw\n", ""),
        Some((line - 1, Fault::Ruled(RuledError::Piece(1))))
    );
    assert_eq!(
        cup_fault("high=Lip", "high=Nothing"),
        Some((
            line,
            Fault::NoSuch {
                what: "curve",
                name: "Nothing".to_string()
            }
        ))
    );
    assert_eq!(
        cup_fault("side=outside", "side=over"),
        Some((line, Fault::Value("side")))
    );
    assert_eq!(
        cup_fault("high=Lip, ", ""),
        Some((line, Fault::Missing("high")))
    );
    assert_eq!(
        cup_fault("side=outside", "side=outside, chamfer=1"),
        Some((line, Fault::Field("chamfer".to_string())))
    );
    // A loop that is no loop is said to be the low one or the high one.
    let one = "curve Dot Loop(frame=Rim\n    0 0\n    1 0\n)\n";
    let text = CUP.replacen("surface Outer", &format!("{one}surface Outer"), 1);
    let dotted = text.replacen("high=Lip", "high=Dot", 1);
    let read = Project::read(&dotted).map_err(|e| e.fault);
    assert_eq!(
        read.err(),
        Some(Fault::Ruled(RuledError::High(LoopError::TooFewPoints)))
    );
    let said = RuledError::Above.to_string();
    assert!(said.contains("not above"), "{said}");
}

#[test]
fn a_side_run_cuts_ruled_walls_and_a_face_or_an_edge_run_does_not() {
    let wrong = |run: &'static str, cuts: &'static [&'static str]| {
        Fault::WrongKind(WrongKind {
            run,
            cuts,
            surface: "Outer".to_string(),
            kind: "Ruled",
        })
    };
    let faced = cup_fault("on=Top", "on=Outer").map(|(_, fault)| fault);
    assert_eq!(faced, Some(wrong("Face", &["Region"])));
    let edged = CUP.replacen(
        "run Face(setup=Top, tool=T1, on=Top, stepover=6,",
        "run Edge(setup=Top, tool=T1, walls=Outer, chord=0.01, direction=climb,",
        1,
    );
    let read = Project::read(&edged.replacen("stepdown=2, ", "", 1)).map_err(|e| e.fault);
    assert_eq!(read.err(), Some(wrong("Edge", &["Extrude"])));
    let project = Project::read(&swarf(CUP)).expect("a side run round the cup reads");
    let run = &project.runs[1];
    assert_eq!((run.cut.word(), run.cut.surface()), ("Side", Some(0)));
    assert_eq!(project.cut_names(&run.cut), "Outer");
}

/// The project with a run after its others that cuts the outer walls
/// with the tool's side along their rulings.
fn swarf(project: &str) -> String {
    format!(
        "{project}run Side(setup=Top, tool=T1, walls=Outer, stepdown=35, direction=climb, chord=0.01,
         feed=600, plunge=200, lift=5, spindle=4000, coolant=on)
"
    )
}

#[test]
fn ruled_walls_with_the_tool_outside_need_a_chord_and_square_ones_inside_do_not() {
    let text = swarf(CUP);
    let line = text.lines().count() - 1;
    let missing =
        Project::read(&text.replacen(" chord=0.01,", "", 1)).map_err(|e| (e.line, e.fault));
    assert_eq!(missing.err(), Some((line, Fault::Missing("chord"))));
    // Square loops with the tool inside them: no corner points at it.
    let square = "\
units mm
stock Box(w=40, l=40, h=10, x=-20, y=-20, z=10)
tool T1 Endmill(dia=4)
setup Top(offset=G54, sits=0 0 0)
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base, -8 -8, 8 -8, 8 8, -8 8)
curve Lip Loop(frame=Rim, -9 -9, 9 -9, 9 9, -9 9)
surface Pocket Ruled(low=Foot, high=Lip, side=inside)
run Side(setup=Top, tool=T1, walls=Pocket, stepdown=10, direction=climb, chord=0.01,
         feed=600, plunge=200, lift=5, spindle=4000, coolant=on)
";
    let at = square.lines().count() - 1;
    let refused = Project::read(square).map_err(|e| (e.line, e.fault));
    assert_eq!(refused.err(), Some((at, Fault::NoCorner)));
    // And its corners are sharp and point away from the tool, which no
    // tool fits.
    let project = Project::read(&square.replacen(" chord=0.01,", "", 1)).expect("reads");
    let why = project.plan().map_err(|e| e.why);
    assert!(
        matches!(why, Err(Why::Plan(OpsError::InsideCorner { radius, .. })) if radius == 0.0),
        "{why:?}"
    );
}

#[test]
fn a_cutter_on_a_neck_does_not_cut_ruled_walls() {
    let text = swarf(CUP).replacen(
        "tool T1 Endmill(dia=10, flute_len=25)",
        "tool T1 Endmill(dia=10, flute_len=25)\ntool T2 TSlotCutter(dia=20, flute_len=3, neck_dia=8, neck_len=40)",
        1,
    );
    let text = text.replacen(
        "run Side(setup=Top, tool=T1, walls=Outer,",
        "run Side(setup=Top, tool=T2, walls=Outer,",
        1,
    );
    let project = Project::read(&text).expect("reads");
    let why = project.plan().map_err(|e| e.why);
    assert_eq!(
        why.err(),
        Some(Why::Plan(OpsError::Tool(Kind::TSlotCutter)))
    );
}

/// A boss 20 across at its foot and 16 across 10 above it, its upright
/// corners rounded to 3 at both ends.
const BOSS: &str = "\
units mm
stock Box(w=30, l=30, h=10, x=-15, y=-15, z=10)
setup Top(offset=G54, sits=0 0 0)
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base
    -7 -10
    7 -10
    arc 7 -7 ccw
    10 -7
    10 7
    arc 7 7 ccw
    7 10
    -7 10
    arc -7 7 ccw
    -10 7
    -10 -7
    arc -7 -7 ccw
)
curve Top Loop(frame=Rim
    -5 -8
    5 -8
    arc 5 -5 ccw
    8 -5
    8 5
    arc 5 5 ccw
    5 8
    -5 8
    arc -5 5 ccw
    -8 5
    -8 -5
    arc -5 -5 ccw
)
surface Boss Ruled(low=Foot, high=Top, side=outside)
";

#[test]
fn walls_whose_corners_keep_their_round_as_they_lean_are_ruled() {
    let project = Project::read(BOSS).expect("the boss reads");
    let walls = project.surfaces[0].ruled().expect("ruled walls");
    // Each flat side leans in by 2 in 10, and each corner keeps its
    // round: half way up, a point of a corner is 3 from the corner's
    // centre, which has come in by 1 each way.
    let n = walls.normal(2, 0.5, 5.0).expect("a normal");
    let lean = 0.2f64.patan();
    assert!((n - V3::new(lean.pcos(), 0.0, lean.psin())).length() < 1e-12);
    for along in [0.0, 0.3, 0.6, 1.0] {
        let p = walls.point(1, along, 5.0);
        let off = (p.x - 6.0).phypot(p.y + 6.0);
        assert!((off - 3.0).abs() < 1e-12, "{off}");
        assert!(project.surfaces[0].distance_tool_side(p).abs() < 1e-12);
    }
}

/// Walls 10 high round a half disc 20 across: the round turns through
/// half a turn at their foot, and at their top is an arc about `centre`
/// on the other side of the straight edge, which turns through less.
fn half_disc(centre: f64) -> String {
    format!(
        "\
units mm
stock Box(w=24, l=24, h=10, x=-12, y=-12, z=10)
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base
    -10 0
    10 0
    arc 0 0 ccw
)
curve Lip Loop(frame=Rim
    -10 0
    10 0
    arc 0 {centre} ccw
)
surface Outer Ruled(low=Foot, high=Lip, side=outside)
"
    )
}

#[test]
fn walls_unsteady_by_a_cell_or_more_are_warned_of_where_the_part_is_drawn() {
    // The blank's longest edge is 24, so its cells are 24 / 256.
    let cell = 0.09375;
    let project = Project::read(&half_disc(-20.0)).expect("the half disc reads");
    assert_eq!(project.fineness(TOLERANCE).map(|f| f.cell), Ok(cell));
    assert_eq!(project.stock().map(|stock| stock.cell()), Ok(cell));
    let by = project.surfaces[0].unsteady_by();
    assert!(by >= cell, "{by}");
    let warned = project.unsteady(cell);
    assert_eq!(
        warned,
        [Unsteady {
            line: 15,
            surface: "Outer".to_string(),
            by,
            cell,
        }]
    );
    assert_eq!(
        warned[0].to_string(),
        format!(
            "line 15: the arcs of `Outer` turn through different angles at its two loops, so how far a point is from it is unsteady by {by:.3} mm, no less than the stock's cells of 0.094 mm, and the finished part may be drawn with gaps there"
        )
    );
    // It is said from a cell of exactly what the walls are unsteady by
    // down, and of no cell larger.
    assert_eq!(project.unsteady(by).len(), 1);
    assert_eq!(project.unsteady(by / 4.0).len(), 1);
    assert_eq!(project.unsteady(by * 1.000001), []);

    // Walls whose arcs differ less are unsteady by less than a cell of
    // the same blank, and nothing is said of them there.
    let near = Project::read(&half_disc(-5.0)).expect("the half disc reads");
    let less = near.surfaces[0].unsteady_by();
    assert!(less > 0.0 && less < cell, "{less}");
    assert_eq!(near.unsteady(cell), []);
    assert_eq!(near.unsteady(less).len(), 1);

    // Steady walls are never said, however small the cells.
    let steady = Project::read(BOSS).expect("the boss reads");
    assert!(steady.surfaces.iter().all(Surface::steady));
    assert_eq!(steady.unsteady(0.0), []);
    // The cup's unsteady walls are surely drawn closed over its blank.
    let cup = Project::read(CUP).expect("the cup reads");
    let cells = cup.fineness(TOLERANCE).expect("a blank").cell;
    assert!(!cup.surfaces[0].steady());
    assert_eq!(cup.unsteady(cells), []);
}
