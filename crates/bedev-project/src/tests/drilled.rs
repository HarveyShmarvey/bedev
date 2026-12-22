//! Holes drilled: read, planned, checked and written.

use super::*;
use bedev_ops::Peck;
use bedev_path::Motion;

/// A block 60 by 40 and 12 thick with two holes 4 across drilled through
/// it in pecks and one 6 across drilled 7 deep in one go.
pub(super) const DRILLED: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=60, l=40, h=12, x=0, y=0, z=0)
tool T3 Drill(dia=4.0, point=118, flute_len=30)
tool T4 Drill(dia=6.0, point=90, flute_len=28)
setup Top(offset=G54, sits=100 170 -220)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve H1 Circle(frame=Deck, centre=10 10, dia=4)
curve H2 Circle(frame=Deck, centre=50 30, dia=4)
curve Mid Circle(frame=Deck, centre=30 20, dia=6)
surface One Extrude(loop=H1, low=-12, high=0, side=inside)
surface Two Extrude(loop=H2, low=-12, high=0, side=inside)
surface Blind Extrude(loop=Mid, low=-7, high=0, side=inside, point=90)
run Drill(setup=Top, tool=T3, holes=H1 H2, depth=13, peck=4, back=0.5,
          feed=120, lift=5, spindle=4000, coolant=on)
run Drill(setup=Top, tool=T4, holes=Mid, depth=7, feed=150, lift=5,
          spindle=2500, coolant=off)
";

/// The same block and holes on a plane that leans 30 degrees, the block
/// a round one about the plane's normal.
pub(super) fn leaning() -> String {
    DRILLED
        .replace(
            "stock Box(w=60, l=40, h=12, x=0, y=0, z=0)",
            "stock Cylinder(dia=90, h=12, base=30 23.3205080757 -0.3923048454, axis=0 -1 1.7320508076)",
        )
        .replace("normal=0 0 1", "normal=0 -1 1.7320508076")
        .replace("mill.machine", "tilting_mill.machine")
}

fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(DRILLED.contains(from), "{from}");
    Project::read(&DRILLED.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

fn refused(from: &str, to: &str) -> PlanError {
    assert!(DRILLED.contains(from), "{from}");
    let project = Project::read(&DRILLED.replacen(from, to, 1)).expect("read");
    project.plan().expect_err("refused")
}

#[test]
fn a_run_that_drills_is_read_into_what_it_says() {
    let project = Project::read(DRILLED).expect("read");
    assert_eq!(project.tools[0].tool.point, Some(118.0));
    assert_eq!(
        project.runs[0],
        Run {
            line: 14,
            setup: 0,
            tool: 0,
            cut: Cut::Drill {
                holes: vec![0, 1],
                depth: 13.0,
                peck: Some(Peck {
                    takes: 4.0,
                    back: 0.5
                }),
            },
            how: Pass {
                feed: 120.0,
                plunge: 0.0,
                lift: 5.0,
                stepdown: 0.0,
                leave: None
            },
            spindle: 4000.0,
            coolant: true,
        }
    );
    let plain = &project.runs[1];
    assert_eq!(
        plain.cut,
        Cut::Drill {
            holes: vec![2],
            depth: 7.0,
            peck: None
        }
    );
    assert_eq!((plain.how.feed, plain.how.lift), (150.0, 5.0));
    let cut = &project.runs[0].cut;
    assert_eq!(
        (cut.word(), cut.surface(), cut.cuts(), cut.holes()),
        ("Drill", None, &["Circle"][..], &[0, 1][..])
    );
    assert_eq!(project.cut_names(cut), "H1 H2");
    assert_eq!(project.cut_names(&plain.cut), "Mid");
    assert_eq!(project.curves[2].circle(), Some(([30.0, 20.0], 6.0)));
    // The walls of the hole that does not go through say its cone.
    assert_eq!(project.surfaces[0].point, None);
    let point = project.surfaces[2].point.expect("a point");
    assert_eq!(
        (point.angle, point.centre, point.radius),
        (90.0, [30.0, 20.0], 3.0)
    );
    assert!((point.length() - 3.0).abs() < 1e-12);
}

#[test]
fn a_run_that_drills_and_is_not_written_right_is_refused_with_its_line() {
    assert_eq!(
        fault("tool=T3, holes", "tool=T9, holes"),
        Some((
            14,
            Fault::NoSuch {
                what: "tool",
                name: "T9".to_string()
            }
        ))
    );
    // The tool is a drill.
    assert_eq!(
        fault(
            "tool T3 Drill(dia=4.0, point=118, flute_len=30)",
            "tool T3 Endmill(dia=4.0)"
        ),
        Some((
            14,
            Fault::NotDrill {
                tool: "T3".to_string(),
                kind: "Endmill"
            }
        ))
    );
    // Every hole is a circle the project declares, named once.
    assert_eq!(
        fault("holes=H1 H2", "holes=H1 H7"),
        Some((
            14,
            Fault::NoSuch {
                what: "curve",
                name: "H7".to_string()
            }
        ))
    );
    assert_eq!(
        fault("holes=H1 H2", "holes=H1 H1"),
        Some((14, Fault::Twice("H1".to_string())))
    );
    assert_eq!(
        fault("holes=H1 H2", "holes="),
        Some((14, Fault::Value("holes")))
    );
    assert_eq!(
        fault("holes=H1 H2, ", ""),
        Some((14, Fault::Missing("holes")))
    );
    assert_eq!(
        fault(
            "curve H2 Circle(frame=Deck, centre=50 30, dia=4)",
            "curve H2 Loop(frame=Deck, 48 28, 52 28, 52 32, 48 32)"
        ),
        Some((14, Fault::NotCircle("H2".to_string())))
    );
    // What a run that drills has, and nothing of another run's.
    assert_eq!(fault("depth=13, ", ""), Some((14, Fault::Missing("depth"))));
    assert_eq!(fault("back=0.5,", ""), Some((14, Fault::Missing("back"))));
    assert_eq!(fault("peck=4, ", ""), Some((14, Fault::Missing("peck"))));
    assert_eq!(fault("feed=120, ", ""), Some((14, Fault::Missing("feed"))));
    assert_eq!(
        fault("lift=5, spindle=4000", "spindle=4000"),
        Some((14, Fault::Missing("lift")))
    );
    assert_eq!(
        fault("feed=120,", "feed=120, plunge=60,"),
        Some((15, Fault::Field("plunge".to_string())))
    );
    assert_eq!(
        fault("feed=120,", "feed=120, stepdown=2,"),
        Some((15, Fault::Field("stepdown".to_string())))
    );
    assert_eq!(
        fault("depth=13", "depth=deep"),
        Some((14, Fault::Value("depth")))
    );
    // A point is an angle, on a drill and on a hole's walls.
    assert!(matches!(
        fault("point=118", "point=180"),
        Some((4, Fault::Tool(_)))
    ));
    assert!(matches!(
        fault("point=118, flute_len=30", "point=118"),
        Some((4, Fault::Tool(_)))
    ));
    assert_eq!(
        fault("side=inside, point=90", "side=inside, point=0"),
        Some((13, Fault::Value("point")))
    );
    assert_eq!(
        fault("side=inside, point=90", "side=outside, point=90"),
        Some((13, Fault::Pointed))
    );
    let boxed = DRILLED.replace(
        "curve Mid Circle(frame=Deck, centre=30 20, dia=6)",
        "curve Mid Loop(frame=Deck, 27 17, 33 17, 33 23, 27 23)",
    );
    let e = Project::read(&boxed.replace("holes=Mid", "holes=H1")).expect_err("refused");
    assert_eq!((e.line, e.fault), (13, Fault::Pointed));
}

#[test]
fn a_hole_a_drill_cannot_make_is_refused_by_name_when_it_is_planned() {
    // The drill is as wide as its holes.
    let e = refused("centre=50 30, dia=4", "centre=50 30, dia=4.5");
    assert_eq!(
        (e.line, e.why.clone()),
        (
            14,
            Why::Diameter {
                hole: "H2".to_string(),
                dia: 4.5,
                tool: "T3".to_string(),
                drill: 4.0,
                within: 0.001
            }
        )
    );
    assert_eq!(
        e.to_string(),
        "line 14: `H2` is 4.5 mm across and `T3` is 4 mm: a drill makes a hole of its own diameter, to within 0.001 mm"
    );
    // A diameter is said as a project writes it, whatever its last bits.
    let odd = Why::Diameter {
        hole: "H1".to_string(),
        dia: 3.3999999999999986,
        tool: "T3".to_string(),
        drill: 4.000000000000001,
        within: 0.001,
    };
    assert_eq!(
        odd.to_string(),
        "`H1` is 3.4 mm across and `T3` is 4 mm: a drill makes a hole of its own diameter, to within 0.001 mm"
    );
    // The holes of one run stand along one direction.
    let other = DRILLED
        .replace(
            "frame Deck(",
            "frame Side(origin=0 0 -6, normal=0 -1 0, u=1 0 0)\nframe Deck(",
        )
        .replace(
            "curve H2 Circle(frame=Deck, centre=50 30",
            "curve H2 Circle(frame=Side, centre=50 0",
        );
    let project =
        Project::read(&other.replace("low=-12, high=0", "low=-13, high=-1")).expect("read");
    let e = project.plan().expect_err("refused");
    assert_eq!(
        (e.line, e.why),
        (
            15,
            Why::Normals {
                hole: "H2".to_string(),
                first: "H1".to_string()
            }
        )
    );
    // Holes on two frames whose normals are one are drilled in one run.
    let level = DRILLED
        .replace(
            "frame Deck(",
            "frame Same(origin=0 0 0, normal=0 0 2, u=0 1 0)\nframe Deck(",
        )
        .replace(
            "curve H2 Circle(frame=Deck, centre=50 30",
            "curve H2 Circle(frame=Same, centre=30 -50",
        );
    let project = Project::read(&level).expect("read");
    assert_eq!(project.plan().expect("planned").len(), 2);
    // Choices that make no sense.
    assert_eq!(
        refused("depth=13", "depth=0").why,
        Why::Plan(OpsError::Depth)
    );
    assert_eq!(
        refused("depth=13", "depth=-3").why,
        Why::Plan(OpsError::Depth)
    );
    assert_eq!(refused("peck=4", "peck=0").why, Why::Plan(OpsError::Peck));
    assert_eq!(refused("back=0.5", "back=0").why, Why::Plan(OpsError::Back));
    assert_eq!(refused("feed=120", "feed=0").why, Why::Plan(OpsError::Feed));
    assert_eq!(
        refused("lift=5, spindle=4000", "lift=0, spindle=4000").why,
        Why::Plan(OpsError::Lift)
    );
    // A drill that states no point drills nothing.
    let e = refused("dia=6.0, point=90, flute_len=28", "dia=6.0");
    assert_eq!((e.line, e.why), (16, Why::Plan(OpsError::NoPoint)));
    // Flutes shorter than the hole is deep.
    assert!(matches!(
        refused("flute_len=30", "flute_len=10").why,
        Why::Plan(OpsError::TooDeep { .. })
    ));
}

#[test]
fn drilled_holes_are_planned_checked_and_written_whichever_way_they_stand() {
    let mill = tilting_mill();
    for text in [DRILLED.to_string(), leaning()] {
        let project = Project::read(&text).expect("read");
        let deck = &project.frames[0];
        let planned = project.plan().expect("planned");
        assert_eq!(planned.len(), 2);
        // Where a point of a hole is: off its axis, and above its mouth.
        let within = |curve: usize, p: P3| {
            let (centre, _) = project.curves[curve].circle().expect("a circle");
            let d = p - deck.at(centre);
            let up = d.dot(deck.normal);
            ((d - deck.normal * up).length(), up)
        };
        // The tip is on a hole's axis at every pose, in the order the
        // holes are named, and the tool stands along the frame's normal.
        let pecked = &planned[0].path;
        assert!(pecked.steps.iter().all(|s| s.pose.axis == deck.normal));
        let first = pecked
            .steps
            .iter()
            .position(|s| within(1, s.pose.tip).0 < 1e-9)
            .expect("the second hole");
        let point = project.tools[0].tool.point_len().expect("a point");
        for (hole, steps) in [(0, &pecked.steps[..first]), (1, &pecked.steps[first..])] {
            let mut reached = 0.0;
            for (i, s) in steps.iter().enumerate() {
                let (off, up) = within(hole, s.pose.tip);
                assert!(off < 1e-9, "{text}");
                match s.motion {
                    Motion::Reposition => assert!(up <= 5.0 + 1e-6),
                    Motion::Cut { feed, .. } => {
                        assert_eq!(feed, 120.0);
                        assert!(-up > reached && -up - reached <= 4.0 + 1e-9);
                        // Right out, and back to half a millimetre above
                        // where it left off.
                        if reached > 0.0 {
                            let back = within(hole, steps[i - 1].pose.tip).1;
                            let out = within(hole, steps[i - 2].pose.tip).1;
                            assert!((back + reached - 0.5).abs() < 1e-9);
                            assert!((out - 5.0).abs() < 1e-6);
                        }
                        reached = -up;
                    }
                }
            }
            assert!((reached - 13.0 - point).abs() < 1e-9, "{text}");
        }
        // The holes are open through the block, across their whole
        // width, and the block stands beside them.
        let after = &planned[1].after;
        let at = |curve: usize, off: f64, down: f64| {
            let (centre, _) = project.curves[curve].circle().expect("a circle");
            deck.at([centre[0] + off, centre[1]]) + deck.normal * -down
        };
        for hole in [0, 1] {
            for down in [0.3, 6.0, 11.7] {
                assert!(after.distance_at(at(hole, 0.0, down)) > 0.0);
                assert!(after.distance_at(at(hole, 1.8, down)) > 0.0);
                assert!(after.distance_at(at(hole, 2.3, down)) < 0.0);
            }
        }
        // The hole that does not go through is open to its depth, and
        // under that as its point's cone is: the point is 90 degrees, so
        // 3 long.
        assert!(after.distance_at(at(2, 2.8, 6.8)) > 0.0);
        assert!(after.distance_at(at(2, 0.0, 9.8)) > 0.0);
        assert!(after.distance_at(at(2, 0.0, 10.2)) < 0.0);
        assert!(after.distance_at(at(2, 2.5, 8.5)) < 0.0);
        // The finished part has the same holes, and the same cone.
        assert!(project.finished(at(0, 0.0, 6.0)) > 0.0);
        assert!(project.finished(at(2, 0.0, 9.8)) > 0.0);
        assert!(project.finished(at(2, 0.0, 10.2)) < 0.0);
        assert!(project.finished(at(2, 2.5, 8.5)) < 0.0);
        assert!((project.finished(at(2, 0.0, 3.0)) - 3.0).abs() < 1e-9);
        // Nothing the part keeps was cut, no move that is not a cut met
        // material, and nothing is left standing in a hole.
        let found = project.check(&planned, 0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}\n{text}");
        let report = project
            .report(&planned, Checks::ALL, 0.01)
            .expect("reported");
        let left = report.leftover.expect("measured");
        assert!(left.deepest.is_none(), "{:?}\n{text}", left.deepest);
        for run in &report.runs {
            let body = run.body.as_ref().expect("judged");
            assert!(body.touches.is_empty(), "{:?}\n{text}", body.touches);
        }
        // The program reads back to the poses.
        let program = project.program(&mill, &planned).expect("written");
        let sections = bedev_machine::read(&mill, &program).expect("read");
        assert_eq!(sections.len(), 2);
        for (section, cut) in sections.iter().zip(&planned) {
            assert_eq!(section.moves.len(), cut.path.steps.len());
            for (m, s) in section.moves.iter().zip(&cut.path.steps) {
                let pose = mill.pose(&m.values, project.setups[0].sits);
                assert!((pose.tip - s.pose.tip).length() < 2e-3, "{text}");
                assert!((pose.axis - s.pose.axis).length() < 1e-5);
            }
        }
    }
}

#[test]
fn a_hole_the_part_does_not_say_is_a_gouge_and_one_it_says_shallower_is_too() {
    // With no walls for the first hole, the drill cuts what the part
    // keeps.
    let unsaid = DRILLED.replace(
        "surface One Extrude(loop=H1, low=-12, high=0, side=inside)\n",
        "",
    );
    let project = Project::read(&unsaid).expect("read");
    let planned = project.plan().expect("planned");
    let found = project.check(&planned, 0.01).expect("checked");
    assert!(found[0].iter().any(|f| matches!(f, Finding::Gouge { .. })));
    assert!(found[1].is_empty());
    // Walls with no point under them keep what the drill's point takes.
    let flat = DRILLED.replace("side=inside, point=90", "side=inside");
    let project = Project::read(&flat).expect("read");
    let planned = project.plan().expect("planned");
    let found = project.check(&planned, 0.01).expect("checked");
    assert!(found[0].is_empty(), "{found:?}");
    assert!(found[1]
        .iter()
        .any(|f| matches!(f, Finding::Gouge { depth, .. } if *depth > 1.0 && *depth < 3.0 + 1e-6)));
}

#[test]
fn a_drilled_run_is_kept_until_it_or_its_holes_change() {
    let kept = |from: &str, to: &str| {
        assert!(DRILLED.contains(from), "{from}");
        let old = Project::read(DRILLED).expect("read");
        let new = Project::read(&DRILLED.replacen(from, to, 1)).expect("read");
        (kept_runs(&old, &new), kept_findings(&old, &new))
    };
    assert_eq!(kept("units mm", "# note\nunits mm"), (2, 2));
    assert_eq!(kept("feed=150", "feed=140"), (1, 1));
    assert_eq!(kept("depth=7", "depth=6.5"), (1, 1));
    assert_eq!(kept("peck=4", "peck=3"), (0, 0));
    assert_eq!(kept("back=0.5", "back=0.75"), (0, 0));
    assert_eq!(kept("depth=13", "depth=14"), (0, 0));
    assert_eq!(kept("holes=H1 H2", "holes=H2 H1"), (0, 0));
    // A hole moved is another hole, and another part.
    assert_eq!(kept("centre=50 30", "centre=50 31"), (0, 0));
    assert_eq!(kept("centre=30 20", "centre=30 21"), (1, 0));
    // What a hole's walls say changes the part and no path.
    assert_eq!(kept("point=90)", "point=100)"), (2, 0));
    // The frame the holes are drawn in.
    assert_eq!(kept("origin=0 0 0", "origin=0 0 0.5"), (0, 0));
}

#[test]
fn a_drilled_project_written_in_inches_is_the_one_written_in_millimetres() {
    let inch = "\
units inch
stock Box(w=3, l=2, h=0.5, x=0, y=0, z=0)
tool T3 Drill(dia=0.25, point=118, flute_len=1.5)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve H1 Circle(frame=Deck, centre=1 1, dia=0.25)
surface One Extrude(loop=H1, low=-0.5, high=0, side=inside)
run Drill(setup=Top, tool=T3, holes=H1, depth=0.55, peck=0.2, back=0.02,
          feed=5, lift=0.2, spindle=4000, coolant=on)
";
    let project = Project::read(inch).expect("read");
    assert_eq!(project.tools[0].tool.point, Some(118.0));
    assert_eq!(
        project.runs[0].cut,
        Cut::Drill {
            holes: vec![0],
            depth: 0.55 * 25.4,
            peck: Some(Peck {
                takes: 0.2 * 25.4,
                back: 0.02 * 25.4
            }),
        }
    );
    assert_eq!(project.runs[0].how.feed, 5.0 * 25.4);
    assert_eq!(project.runs[0].how.lift, 0.2 * 25.4);
    let planned = project.plan().expect("planned");
    let found = project.check(&planned, 0.01).expect("checked");
    assert!(found[0].is_empty(), "{found:?}");
}
