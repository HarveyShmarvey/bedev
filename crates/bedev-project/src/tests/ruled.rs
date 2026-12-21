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
            assert!(way.z / way.length() <= lean.cos() + 1e-9);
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
    let want = V3::new(0.0, -lean.cos(), lean.sin());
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
fn no_run_cuts_ruled_walls_yet_and_one_pointed_at_them_is_refused() {
    let wrong = |run: &'static str, cuts: &'static str| {
        Fault::WrongKind(WrongKind {
            run,
            cuts,
            surface: "Outer".to_string(),
            kind: "Ruled",
        })
    };
    let faced = cup_fault("on=Top", "on=Outer").map(|(_, fault)| fault);
    assert_eq!(faced, Some(wrong("Face", "Region")));
    let sided = CUP.replacen(
        "run Face(setup=Top, tool=T1, on=Top, stepover=6,",
        "run Side(setup=Top, tool=T1, walls=Outer, chord=0.01, direction=climb,",
        1,
    );
    let read = Project::read(&sided).map_err(|e| e.fault);
    assert_eq!(read.err(), Some(wrong("Side", "Extrude")));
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
    assert!((n - V3::new(lean.cos(), 0.0, lean.sin())).length() < 1e-12);
    for along in [0.0, 0.3, 0.6, 1.0] {
        let p = walls.point(1, along, 5.0);
        let off = (p.x - 6.0).hypot(p.y + 6.0);
        assert!((off - 3.0).abs() < 1e-12, "{off}");
        assert!(project.surfaces[0].distance_tool_side(p).abs() < 1e-12);
    }
}
