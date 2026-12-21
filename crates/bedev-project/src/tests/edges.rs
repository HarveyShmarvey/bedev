//! Edges broken by a chamfer mill and a corner rounder: read, planned
//! and checked.

use super::*;
use bedev_surface::{Break, ExtrudeError};
use bedev_tool::{Chamfer, Rounder, ToolError};

/// A boss 20 square and 5 high on a round blank 36 across that stands
/// along an axis leaning 30 degrees, with the top edge of its walls
/// chamfered 1 wide. An end mill goes round the walls and a chamfer mill
/// round the edge.
pub(super) const BOSS: &str = "\
units mm
stock Cylinder(dia=36, h=16, base=0 8 -13.8564064608, axis=0 -1 1.7320508076)
tool T1 Endmill(dia=10.0)
tool T3 ChamferMill(angle=90.0, gauge_dia=8.0, gauge_z=3.75, dia=12.0, tip_dia=0.5)
tool T6 CornerRounder(radius=1.0, effective_dia=4.0, gauge_z=2.0, dia=6.0, pilot=3.9)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 -1 1.7320508076, u=1 0 0)
curve Outer Loop(frame=Deck
    -10 -10
    10 -10
    10 10
    -10 10
)
surface Rim Extrude(loop=Outer, low=-5, high=0, side=outside, chamfer=1)
run Side(setup=Top, tool=T1, walls=Rim, stepdown=5, direction=climb,
         chord=0.01, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Edge(setup=Top, tool=T3, walls=Rim, direction=climb, chord=0.01,
         feed=400, plunge=150, lift=5, spindle=6000, coolant=on)
";

/// The same boss with its edge rounded to 1, and a corner rounder going
/// round it.
pub(super) fn rounded() -> String {
    BOSS.replace("chamfer=1", "round=1")
        .replace("run Edge(setup=Top, tool=T3", "run Edge(setup=Top, tool=T6")
}

/// What reading the text with one piece of it replaced says.
fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(BOSS.contains(from), "{from}");
    Project::read(&BOSS.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

/// Why the text with one piece of it replaced is not planned.
fn refused(text: &str, from: &str, to: &str) -> (usize, OpsError) {
    assert!(text.contains(from), "{from}");
    let project = Project::read(&text.replacen(from, to, 1)).expect("read");
    match project.plan().expect_err("refused") {
        PlanError {
            line,
            why: Why::Plan(e),
        } => (line, e),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_tools_the_broken_edge_and_the_run_are_read_into_what_they_say() {
    let project = Project::read(BOSS).expect("read");
    let mill = &project.tools[1].tool;
    assert_eq!((mill.kind, mill.dia), (Kind::ChamferMill, 12.0));
    assert_eq!(
        mill.chamfer,
        Some(Chamfer {
            angle: 90.0,
            angle_error: 0.0,
            gauge_dia: 8.0,
            gauge_z: 3.75,
            tip_dia: 0.5,
            measured: false,
        })
    );
    let rounder = &project.tools[2].tool;
    assert_eq!((rounder.kind, rounder.dia), (Kind::CornerRounder, 6.0));
    assert_eq!(
        rounder.rounder,
        Some(Rounder {
            radius: 1.0,
            effective_dia: 4.0,
            gauge_z: 2.0,
            pilot: 3.9,
            radius_error: 0.0,
            trail_wall: 0.0,
            trail_face: 0.0,
            measured: false,
        })
    );
    // What each measured is read when it is stated.
    let measured = BOSS
        .replace("tip_dia=0.5)", "tip_dia=0.5, angle_error=0.25)")
        .replace(
            "pilot=3.9)",
            "pilot=3.9, radius_error=-0.004, trail_wall=2, trail_face=1.5)",
        );
    let measured = Project::read(&measured).expect("read");
    let ch = measured.tools[1].tool.chamfer.expect("a chamfer mill");
    assert_eq!(ch.angle_error, 0.25);
    let rd = measured.tools[2].tool.rounder.expect("a rounder");
    assert_eq!(
        (rd.radius_error, rd.trail_wall, rd.trail_face),
        (-0.004, 2.0, 1.5)
    );

    let walls = project.surfaces[0].extrude().expect("walls");
    assert_eq!(walls.broken(), Some(Break::Chamfer(1.0)));
    let round = Project::read(&rounded()).expect("read");
    let walls = round.surfaces[0].extrude().expect("walls");
    assert_eq!(walls.broken(), Some(Break::Round(1.0)));

    let run = &project.runs[1];
    assert_eq!(
        run.cut,
        Cut::Edge {
            walls: 0,
            direction: Direction::Climb,
            chord: Some(0.01),
            lead: None,
        }
    );
    assert_eq!((run.cut.word(), run.cut.cuts()), ("Edge", &["Extrude"][..]));
    assert_eq!((run.tool, run.spindle, run.coolant), (1, 6000.0, true));
    // One pass at one height: no stepdown and no stock to leave.
    assert_eq!(
        (run.how.feed, run.how.plunge, run.how.lift),
        (400.0, 150.0, 5.0)
    );
    assert_eq!((run.how.stepdown, run.how.leave), (f64::INFINITY, None));
    let led = BOSS.replace("tool=T3, walls=Rim,", "tool=T3, walls=Rim, lead=2,");
    let led = Project::read(&led).expect("read");
    assert!(matches!(led.runs[1].cut, Cut::Edge { lead: Some(l), .. } if l == 2.0));
}

#[test]
fn lengths_of_a_broken_edge_and_its_tools_written_in_inches_are_millimetres() {
    let inch = "\
units inch
stock Box(w=4, l=3, h=1, x=0, y=0, z=0)
tool T3 ChamferMill(angle=90.0, gauge_dia=0.25, gauge_z=0.125, dia=0.5, tip_dia=0.02)
tool T6 CornerRounder(radius=0.0625, effective_dia=0.125, gauge_z=0.1, dia=0.25,
                      pilot=0.12, radius_error=-0.0001, trail_wall=2)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Outer Loop(frame=Deck
    1 1
    3 1
    3 2
    1 2
)
surface Rim Extrude(loop=Outer, low=-0.5, high=0, side=outside, chamfer=0.04)
surface Lip Extrude(loop=Outer, low=-0.5, high=0, side=inside, round=0.0625)
";
    let project = Project::read(inch).expect("read");
    let mm = |inches: f64| inches * 25.4;
    let ch = project.tools[0].tool.chamfer.expect("a chamfer mill");
    // An angle is degrees whatever the unit.
    assert_eq!(ch.angle, 90.0);
    assert_eq!(
        (ch.gauge_dia, ch.gauge_z, ch.tip_dia),
        (mm(0.25), mm(0.125), mm(0.02))
    );
    let rd = project.tools[1].tool.rounder.expect("a rounder");
    assert_eq!(
        (rd.radius, rd.effective_dia, rd.gauge_z, rd.pilot),
        (mm(0.0625), mm(0.125), mm(0.1), mm(0.12))
    );
    assert_eq!((rd.radius_error, rd.trail_wall), (mm(-0.0001), 2.0));
    let broken = |i: usize| project.surfaces[i].extrude().expect("walls").broken();
    assert_eq!(broken(0), Some(Break::Chamfer(mm(0.04))));
    assert_eq!(broken(1), Some(Break::Round(mm(0.0625))));
}

#[test]
fn the_finished_part_has_the_chamfer_and_the_round() {
    let half = 0.5f64.sqrt();
    let project = Project::read(BOSS).expect("read");
    let frame = &project.frames[0];
    let at = |uv: [f64; 2], h: f64| frame.at(uv) + frame.normal * h;
    let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-9, "{got} is not {want}");
    // On the chamfer's flat, along a side and where two sides meet.
    near(project.finished(at([9.5, 0.0], -0.5)), 0.0);
    near(project.finished(at([3.0, -9.25], -0.25)), 0.0);
    near(project.finished(at([9.5, 9.5], -0.5)), 0.0);
    // Under the flat, in the part, and over it, where the sharp edge
    // was.
    near(project.finished(at([9.0, 0.0], -1.0)), -half);
    near(project.finished(at([9.9, 0.0], -0.7)), 0.2 * half);
    // The walls under the chamfer and the top are what they were.
    near(project.finished(at([10.0, 0.0], -3.0)), 0.0);
    near(project.finished(at([9.0, 0.0], -3.0)), -1.0);
    near(project.finished(at([0.0, 0.0], 0.0)), 0.0);

    let project = Project::read(&rounded()).expect("read");
    near(project.finished(at([9.0 + half, 0.0], -1.0 + half)), 0.0);
    near(project.finished(at([9.0 + 0.6, 0.0], -1.0 + 0.8)), 0.0);
    near(project.finished(at([9.0, 0.0], -1.0)), -1.0);
    near(
        project.finished(at([9.0 + half, 9.0 + half], -1.0 + half)),
        0.0,
    );
}

#[test]
fn a_broken_edge_is_cut_to_the_finished_part_and_stands_until_it_is() {
    for text in [BOSS.to_string(), rounded()] {
        let project = Project::read(&text).expect("read");
        let planned = project.plan().expect("planned");
        // The pass stands along the frame's normal, which leans.
        let normal = project.frames[0].normal;
        assert!(normal.z < 0.9);
        assert!(planned[1].path.steps.iter().all(|s| s.pose.axis == normal));
        let checks = Checks {
            engagement: false,
            ..Checks::ALL
        };
        let report = project.report(&planned, checks, 0.01).expect("checked");
        for run in &report.runs {
            assert_eq!(run.findings.as_deref(), Some(&[][..]));
            assert!(run.body.as_ref().expect("the body").touches.is_empty());
        }
        assert_eq!(report.leftover.expect("the leftover").cells, 0);

        // Without the pass along it the sharp edge stands on the part.
        let mut sharp = project.clone();
        sharp.runs.pop();
        let report = sharp.report(&planned[..1], checks, 0.01).expect("checked");
        let left = report.leftover.expect("the leftover");
        assert!(left.cells > 0);
        let thickest = left.deepest.expect("a place");
        assert!(thickest.thickness > 0.25, "{thickest:?}");
        let under = -(thickest.at - project.frames[0].origin).dot(normal);
        assert!(under > -0.02 && under < 1.02, "{thickest:?}");
    }
}

#[test]
fn a_broken_edge_that_is_not_written_as_one_is_refused_where_it_stands() {
    assert_eq!(
        fault("chamfer=1", "chamfer=1, round=1"),
        Some((
            14,
            Fault::NotBoth {
                one: "chamfer",
                other: "round"
            }
        ))
    );
    assert_eq!(
        fault("chamfer=1", "chamfer=one"),
        Some((14, Fault::Value("chamfer")))
    );
    assert_eq!(
        fault("chamfer=1", "round=x"),
        Some((14, Fault::Value("round")))
    );
    // A break is a length, and no more than the walls are high.
    for no in ["chamfer=0", "round=-1", "chamfer=5.5"] {
        assert_eq!(
            fault("chamfer=1", no),
            Some((14, Fault::Extrude(ExtrudeError::Break))),
            "{no}"
        );
    }
    // Walls that end in a drill's point have no edge these runs break.
    let hole = "\
units mm
stock Box(w=40, l=40, h=20, x=0, y=0, z=0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Mouth Circle(frame=Deck, centre=20 20, dia=6)
surface Blind Extrude(loop=Mouth, low=-8, high=0, side=inside, point=118, chamfer=1)
";
    let refused = Project::read(hole).expect_err("refused");
    assert_eq!(
        (refused.line, refused.fault),
        (
            5,
            Fault::NotBoth {
                one: "point",
                other: "chamfer"
            }
        )
    );
    // An edge with neither is no edge to break.
    assert_eq!(
        fault(", chamfer=1", ""),
        Some((17, Fault::NoBreak("Rim".to_string())))
    );
    // The run has no stepdown and leaves no stock, and needs a chord
    // where a pass round the same walls does.
    assert_eq!(
        fault("tool=T3, walls=Rim,", "tool=T3, walls=Rim, stepdown=1,"),
        Some((17, Fault::Field("stepdown".to_string())))
    );
    assert_eq!(
        fault("tool=T3, walls=Rim,", "tool=T3, walls=Rim, leave=0.1,"),
        Some((17, Fault::Field("leave".to_string())))
    );
    assert_eq!(
        fault(
            "direction=climb, chord=0.01,\n         feed=400",
            "direction=climb,\n         feed=400"
        ),
        Some((17, Fault::Missing("chord")))
    );
    assert_eq!(fault("feed=400, ", ""), Some((17, Fault::Missing("feed"))));
    // The tools' own fields are needed, and belong to their kinds.
    assert_eq!(
        fault("angle=90.0, ", ""),
        Some((4, Fault::Missing("angle")))
    );
    assert_eq!(
        fault("pilot=3.9", "pilot=4.0"),
        Some((
            5,
            Fault::Tool(ToolError::PilotNotRelieved {
                pilot: 4.0,
                effective_dia: 4.0
            })
        ))
    );
    assert_eq!(
        fault("Endmill(dia=10.0)", "Endmill(dia=10.0, tip_dia=0.5)"),
        Some((3, Fault::Field("tip_dia".to_string())))
    );
    assert_eq!(
        fault("radius=1.0, ", "radius=1.0, angle=90, "),
        Some((5, Fault::Field("angle".to_string())))
    );
}

#[test]
fn a_tool_that_cannot_break_the_edge_is_refused_on_the_runs_line() {
    assert_eq!(
        refused(
            BOSS,
            "run Edge(setup=Top, tool=T3",
            "run Edge(setup=Top, tool=T1"
        ),
        (17, OpsError::Tool(Kind::Endmill))
    );
    assert_eq!(
        refused(
            BOSS,
            "run Edge(setup=Top, tool=T3",
            "run Edge(setup=Top, tool=T6"
        ),
        (
            17,
            OpsError::EdgeTool {
                tool: Kind::CornerRounder,
                cuts: "round",
                edge: "chamfer"
            }
        )
    );
    // The flank of a body of 8 reaches 3.75 across, and the chamfer is 4.
    let wide = BOSS
        .replace("dia=12.0, tip_dia", "dia=8.0, tip_dia")
        .replace("chamfer=1", "chamfer=4");
    match refused(&wide, "units mm", "units mm") {
        (17, OpsError::ChamferTooWide { width, reaches }) => {
            assert_eq!(width, 4.0);
            assert!((reaches - 3.75).abs() < 1e-12);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        refused(&rounded(), "round=1", "round=1.5"),
        (
            17,
            OpsError::RoundRadius {
                tool: 1.0,
                edge: 1.5
            }
        )
    );
    // A mill of 60 degrees included cuts no chamfer of 45.
    match refused(
        BOSS,
        "angle=90.0, gauge_dia=8.0, gauge_z=3.75",
        "angle=60.0, gauge_dia=8.0, gauge_z=6.5",
    ) {
        (17, OpsError::ChamferAngle { angle }) => assert!((angle - 60.0).abs() < 1e-9),
        other => panic!("{other:?}"),
    }
    // A floor 1.5 under the edge is nearer than the tip can be kept
    // above.
    assert!(matches!(
        refused(BOSS, "low=-5", "low=-1.5"),
        (17, OpsError::Touches { .. })
    ));
}

#[test]
fn a_run_along_an_edge_is_kept_only_while_every_surface_is_what_it_was() {
    let old = Project::read(BOSS).expect("read");
    assert_eq!(kept_runs(&old, &old), 2);
    // Another surface shapes the finished part the tool is kept out of.
    let more = format!("{BOSS}surface Lid Region(loop=Outer)\n");
    let new = Project::read(&more).expect("read");
    assert_eq!(kept_runs(&old, &new), 1);
    let slower = BOSS.replace("feed=400", "feed=300");
    assert_eq!(kept_runs(&old, &Project::read(&slower).expect("read")), 1);
    let led = BOSS.replace("tool=T3, walls=Rim,", "tool=T3, walls=Rim, lead=2,");
    assert_eq!(kept_runs(&old, &Project::read(&led).expect("read")), 1);
}
