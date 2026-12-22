//! Holes spotted, chamfered, tapped and reamed: read, planned, checked
//! and written.

use super::*;
use bedev_machine::EmitError;
use bedev_ops::SpotTo;
use bedev_path::{Dwell, Motion};

/// A block 60 by 40 and 12 thick with two holes through it: one drilled
/// 5 across, chamfered at its mouth and tapped M6, and one drilled 5.8
/// across in a circle of its own and reamed to 6. Both are spotted
/// first.
pub(super) const HOLES: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=60, l=40, h=12, x=0, y=0, z=0)
tool T1 Drill(dia=10, point=90, flute_len=12)
tool T2 Drill(dia=5, point=118, flute_len=30)
tool T3 Drill(dia=5.8, point=118, flute_len=30)
tool T4 Tap(dia=6, pitch=1, hole_dia=5, flute_len=15)
tool T5 Reamer(dia=6, flute_len=20)
setup Top(offset=G54, sits=100 170 -220)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Thread Circle(frame=Deck, centre=15 20, dia=5)
curve Pilot Circle(frame=Deck, centre=45 20, dia=5.8)
curve Fit Circle(frame=Deck, centre=45 20, dia=6)
surface Threaded Extrude(loop=Thread, low=-12, high=0, side=inside, chamfer=0.5)
surface Fitted Extrude(loop=Fit, low=-12, high=0, side=inside)
run Spot(setup=Top, tool=T1, holes=Thread Fit, depth=1.5, feed=100, lift=5,
         spindle=2000, coolant=on)
run Drill(setup=Top, tool=T2, holes=Thread, depth=14, feed=120, lift=5,
          spindle=3000, coolant=on)
run Drill(setup=Top, tool=T3, holes=Pilot, depth=14, feed=120, lift=5,
          spindle=3000, coolant=on)
run Spot(setup=Top, tool=T1, holes=Thread, chamfer=0.5, feed=100, lift=5,
         spindle=2000, coolant=on)
run Ream(setup=Top, tool=T5, holes=Fit, depth=12.5, feed=80, lift=5,
         spindle=600, coolant=on)
run Tap(setup=Top, tool=T4, holes=Thread, depth=11, lift=5, spindle=400,
        coolant=on)
";

/// The same block and holes on a plane that leans 30 degrees, the block
/// a round one about the plane's normal.
fn leaning() -> String {
    HOLES
        .replace(
            "stock Box(w=60, l=40, h=12, x=0, y=0, z=0)",
            "stock Cylinder(dia=90, h=12, base=30 23.3205080757 -0.3923048454, axis=0 -1 1.7320508076)",
        )
        .replace("normal=0 0 1", "normal=0 -1 1.7320508076")
        .replace("mill.machine", "tilting_mill.machine")
}

fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(HOLES.contains(from), "{from}");
    Project::read(&HOLES.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

fn refused(from: &str, to: &str) -> PlanError {
    assert!(HOLES.contains(from), "{from}");
    let project = Project::read(&HOLES.replacen(from, to, 1)).expect("read");
    project.plan().expect_err("refused")
}

#[test]
fn runs_down_holes_are_read_into_what_they_say() {
    let project = Project::read(HOLES).expect("read");
    let tap = &project.tools[3].tool;
    assert_eq!((tap.pitch, tap.hole_dia), (Some(1.0), Some(5.0)));
    let cuts: Vec<&Cut> = project.runs.iter().map(|run| &run.cut).collect();
    assert_eq!(
        cuts[0],
        &Cut::Spot {
            holes: vec![0, 2],
            to: SpotTo::Depth(1.5),
            dwell: None
        }
    );
    assert_eq!(
        cuts[3],
        &Cut::Spot {
            holes: vec![0],
            to: SpotTo::Chamfer(0.5),
            dwell: None
        }
    );
    assert_eq!(
        cuts[4],
        &Cut::Ream {
            holes: vec![2],
            depth: 12.5,
            out: None,
            dwell: None
        }
    );
    assert_eq!(
        cuts[5],
        &Cut::Tap {
            holes: vec![0],
            depth: 11.0
        }
    );
    let words: Vec<&str> = cuts.iter().map(|cut| cut.word()).collect();
    assert_eq!(words, ["Spot", "Drill", "Drill", "Spot", "Ream", "Tap"]);
    assert!(cuts.iter().all(|cut| cut.surface().is_none()));
    // A tap states no feed: it is its pitch for each turn, 1 mm for
    // each of 400 a minute.
    assert_eq!(project.runs[5].how.feed, 400.0);
    // What is stated beside them.
    let said = HOLES
        .replace("depth=1.5", "mouth=3, dwell=0.5")
        .replace("depth=12.5", "depth=12.5, out=200, dwell=0.25");
    let project = Project::read(&said).expect("read");
    assert_eq!(
        project.runs[0].cut,
        Cut::Spot {
            holes: vec![0, 2],
            to: SpotTo::Mouth(3.0),
            dwell: Some(0.5)
        }
    );
    assert_eq!(
        project.runs[4].cut,
        Cut::Ream {
            holes: vec![2],
            depth: 12.5,
            out: Some(200.0),
            dwell: Some(0.25)
        }
    );
}

#[test]
fn a_run_down_holes_that_is_not_written_right_is_refused_with_its_line() {
    // A spot says how deep it is once.
    assert_eq!(
        fault("depth=1.5, ", ""),
        Some((16, Fault::Missing("depth")))
    );
    assert_eq!(
        fault("depth=1.5", "depth=1.5, mouth=3"),
        Some((
            16,
            Fault::SpotTwice {
                one: "depth",
                other: "mouth"
            }
        ))
    );
    assert_eq!(
        fault("chamfer=0.5, feed", "mouth=6, chamfer=0.5, feed"),
        Some((
            22,
            Fault::SpotTwice {
                one: "mouth",
                other: "chamfer"
            }
        ))
    );
    // A tap has no feed of its own to state.
    assert_eq!(
        fault("depth=11, lift=5", "depth=11, feed=400, lift=5"),
        Some((26, Fault::Field("feed".to_string())))
    );
    // Each is cut with its own kind of tool.
    for (from, to, run, takes, kind) in [
        (
            "tool=T1, holes=Thread Fit",
            "tool=T5, holes=Thread Fit",
            "Spot",
            "a `Drill` or a `ChamferMill`",
            Kind::Reamer,
        ),
        (
            "tool=T4, holes=Thread",
            "tool=T2, holes=Thread",
            "Tap",
            "a `Tap`",
            Kind::Drill,
        ),
        (
            "tool=T5, holes=Fit",
            "tool=T4, holes=Fit",
            "Ream",
            "a `Reamer`",
            Kind::Tap,
        ),
    ] {
        let Some((_, found)) = fault(from, to) else {
            panic!("{to} reads");
        };
        let tool = to[5..7].to_string();
        assert_eq!(
            found,
            Fault::NotTool {
                run,
                takes,
                tool,
                kind
            }
        );
        assert_eq!(found.field(), Some("tool"));
    }
    assert_eq!(
        fault("run Ream(setup=Top, tool=T5", "run Bore(setup=Top, tool=T5")
            .map(|(_, fault)| fault.to_string()),
        Some("a `Bore` run is cut with a `BoringBar`, and `T5` is `Reamer`".to_string())
    );
    // A thread is a tap's, with the hole it goes into.
    assert!(matches!(
        fault(", pitch=1, hole_dia=5", ", pitch=1"),
        Some((7, Fault::Tool(_)))
    ));
    assert!(matches!(
        fault("tool T5 Reamer(dia=6,", "tool T5 Reamer(dia=6, pitch=1,"),
        Some((8, Fault::Tool(_)))
    ));
}

#[test]
fn a_hole_is_as_wide_as_the_tool_that_goes_into_it_says_and_is_opened_first() {
    // The circle a tap is pointed at is the hole it goes into, not the
    // thread's own diameter: nothing is let pass by a tolerance.
    let wide = refused(
        "curve Thread Circle(frame=Deck, centre=15 20, dia=5)",
        "curve Thread Circle(frame=Deck, centre=15 20, dia=6)",
    );
    assert!(
        matches!(wide.why, Why::Diameter { .. }),
        "the drill first: {wide}"
    );
    let project = Project::read(HOLES).expect("read");
    let thread = [0];
    let (fit, pilot) = ([2], [1]);
    assert_eq!(project.tools_for("Tap", &thread), Ok(vec![3]));
    assert_eq!(project.tools_for("Tap", &fit), Ok(vec![]));
    assert_eq!(
        project.tool_fits("Tap", &fit, &project.tools[3]),
        Err(Unfit::Refused(Why::Fits {
            hole: "Fit".to_string(),
            dia: 6.0,
            tool: "T4".to_string(),
            needs: 5.0,
            within: 0.001
        }))
    );
    // A reamer leaves the hole its own diameter, so it is pointed at
    // the circle of that diameter and not at the one it was drilled at.
    assert_eq!(project.tools_for("Ream", &fit), Ok(vec![4]));
    assert_eq!(project.tools_for("Ream", &pilot), Ok(vec![]));
    assert_eq!(project.tools_for("Bore", &fit), Ok(vec![]));
    // A spot takes any drill that states its point, whatever the hole.
    assert_eq!(project.tools_for("Spot", &thread), Ok(vec![0, 1, 2]));
    assert_eq!(project.tools_for("Drill", &pilot), Ok(vec![2]));
    // What planning refuses before the stock is refused before
    // anything is written.
    let unsound = HOLES.replace("holes=Fit, depth=12.5", "holes=Pilot, depth=12.5");
    assert!(matches!(
        sound(&unsound, None),
        Err(Unsound::Plan(PlanError {
            line: 24,
            why: Why::Fits { .. }
        }))
    ));
    // A hole not drilled yet is not reamed or tapped.
    let early = refused(
        "run Drill(setup=Top, tool=T3, holes=Pilot, depth=14, feed=120, lift=5,\n          spindle=3000, coolant=on)\n",
        "",
    );
    assert_eq!(early.line, 22);
    assert!(
        matches!(&early.why, Why::NotOpened { hole, stands } if hole == "Fit" && *stands > 10.0),
        "{early}"
    );
    // A tap deeper than its hole is drilled meets the bottom.
    let blind = HOLES
        .replace("holes=Thread, depth=14", "holes=Thread, depth=8")
        .replace(
            "low=-12, high=0, side=inside, chamfer=0.5",
            "low=-8, high=0, side=inside",
        );
    let project = Project::read(&blind).expect("read");
    let stopped = project.plan().expect_err("refused");
    assert!(matches!(stopped.why, Why::NotOpened { .. }), "{stopped}");
}

#[test]
fn holes_spotted_chamfered_tapped_and_reamed_are_checked_whichever_way_they_stand() {
    for text in [HOLES.to_string(), leaning()] {
        let project = Project::read(&text).expect("read");
        let deck = &project.frames[0];
        let planned = project.plan().expect("planned");
        assert_eq!(planned.len(), 6);
        // Where a point is from a hole: off its axis, and above its
        // mouth, along the frame's normal whichever way that points.
        let within = |curve: usize, p: P3| {
            let (centre, _) = project.curves[curve].circle().expect("a circle");
            let d = p - deck.at(centre);
            let up = d.dot(deck.normal);
            ((d - deck.normal * up).length(), up)
        };
        for cut in &planned {
            assert!(cut.path.steps.iter().all(|s| s.pose.axis == deck.normal));
            assert!(cut.dwells.is_empty());
        }
        // How deep a run's tip goes below the mouth of its first hole.
        let deepest = |run: usize| {
            let hole = project.runs[run].cut.holes()[0];
            planned[run]
                .path
                .steps
                .iter()
                .filter(|s| within(hole, s.pose.tip).0 < 1e-9)
                .map(|s| -within(hole, s.pose.tip).1)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        // A spot never goes deeper than it says: 1.5, and for a chamfer
        // 0.5 wide on a hole 5 across, the 3 at which a cone of 90
        // degrees is 6 across.
        assert!((deepest(0) - 1.5).abs() < 1e-9, "{text}");
        assert!((deepest(3) - 3.0).abs() < 1e-9, "{text}");
        assert!((deepest(4) - 12.5).abs() < 1e-9);
        assert!((deepest(5) - 11.0).abs() < 1e-9);
        // The tap is fed both ways at its pitch for each turn, and the
        // reamer comes out at the feed it went in at.
        for (run, feed) in [(5, 400.0), (4, 80.0)] {
            let steps = &planned[run].path.steps;
            assert_eq!(steps.len(), 3);
            assert_eq!(steps[0].motion, Motion::Reposition);
            for step in &steps[1..] {
                assert!(matches!(step.motion, Motion::Cut { feed: f, .. } if f == feed));
            }
            assert!(
                (within(project.runs[run].cut.holes()[0], steps[2].pose.tip).1 - 5.0).abs() < 1e-6
            );
        }
        // The tap takes nothing: the stock after it is the stock before.
        let at = |curve: usize, off: f64, down: f64| {
            let (centre, _) = project.curves[curve].circle().expect("a circle");
            deck.at([centre[0] + off, centre[1]]) + deck.normal * -down
        };
        for (off, down) in [(2.4, 5.0), (2.6, 5.0), (2.9, 10.0)] {
            let p = at(0, off, down);
            let (before, after) = (
                planned[4].after.distance_at(p),
                planned[5].after.distance_at(p),
            );
            assert!((before - after).abs() < 1e-9, "{text}");
        }
        // The reamed hole is 6 across where it was 5.8.
        assert!(planned[3].after.distance_at(at(2, 2.96, 6.0)) < 0.0);
        assert!(planned[4].after.distance_at(at(2, 2.96, 6.0)) > 0.0);
        assert!(planned[4].after.distance_at(at(2, 3.1, 6.0)) < 0.0);
        // Nothing the part keeps was cut, by the spot's cone, the
        // chamfer, the tap at the diameter of its hole or the reamer,
        // and nothing is left standing: the chamfer is cut and the
        // reamed hole is its full width.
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
    }
}

#[test]
fn until_the_chamfer_is_spotted_and_the_hole_reamed_what_stands_is_said() {
    let short = HOLES
        .replace(
            "run Spot(setup=Top, tool=T1, holes=Thread, chamfer=0.5, feed=100, lift=5,\n         spindle=2000, coolant=on)\n",
            "",
        )
        .replace(
            "run Ream(setup=Top, tool=T5, holes=Fit, depth=12.5, feed=80, lift=5,\n         spindle=600, coolant=on)\n",
            "",
        );
    let project = Project::read(&short).expect("read");
    assert_eq!(project.runs.len(), 4);
    let planned = project.plan().expect("planned");
    let report = project
        .report(&planned, Checks::ALL, 0.01)
        .expect("reported");
    let left = report.leftover.expect("measured");
    assert!(
        left.deepest.is_some(),
        "the chamfer and the ring to ream stand"
    );
    // A spot wider than its hole where no walls state a chamfer is a
    // gouge, as a hole no walls say is.
    let wide = HOLES.replace("chamfer=0.5, feed", "chamfer=1.5, feed");
    let project = Project::read(&wide).expect("read");
    let planned = project.plan().expect("planned");
    let found = project.check(&planned, 0.01).expect("checked");
    assert!(
        found[3].iter().any(|f| matches!(f, Finding::Gouge { .. })),
        "{found:?}"
    );
}

#[test]
fn a_tap_and_a_wait_are_not_written_as_plain_moves_and_the_rest_is() {
    let mill = tilting_mill();
    let project = Project::read(HOLES).expect("read");
    let planned = project.plan().expect("planned");
    // The tap is the sixth run, and no machine states a cycle that taps.
    assert_eq!(
        project.program(&mill, &planned),
        Err(ProgramError::Emit(EmitError::NoTapping { path: 5 }))
    );
    assert!(matches!(
        project.programs(&mill, &planned),
        Err(ProgramError::Emit(EmitError::NoTapping { path: 5 }))
    ));
    // Without the tap the program is written and reads back to the poses.
    let untapped = HOLES.replace(
        "run Tap(setup=Top, tool=T4, holes=Thread, depth=11, lift=5, spindle=400,\n        coolant=on)\n",
        "",
    );
    let project = Project::read(&untapped).expect("read");
    let planned = project.plan().expect("planned");
    let program = project.program(&mill, &planned).expect("written");
    let sections = bedev_machine::read(&mill, &program).expect("read");
    assert_eq!(sections.len(), 5);
    for (section, cut) in sections.iter().zip(&planned) {
        assert_eq!(section.moves.len(), cut.path.steps.len());
        for (m, s) in section.moves.iter().zip(&cut.path.steps) {
            let pose = mill.pose(&m.values, project.setups[0].sits);
            assert!((pose.tip - s.pose.tip).length() < 2e-3);
        }
    }
    // A wait is where the tool is deepest, and no machine has a word
    // for one yet.
    let waited = untapped.replace("depth=12.5", "depth=12.5, dwell=0.25");
    let project = Project::read(&waited).expect("read");
    let planned = project.plan().expect("planned");
    assert_eq!(
        planned[4].dwells,
        vec![Dwell {
            step: 1,
            seconds: 0.25
        }]
    );
    assert_eq!(
        project.program(&mill, &planned),
        Err(ProgramError::Emit(EmitError::NoDwell { path: 4 }))
    );
}

#[test]
fn runs_down_holes_are_kept_until_they_or_their_holes_change() {
    let old = Project::read(HOLES).expect("read");
    assert_eq!(kept_runs(&old, &old), 6);
    let deeper = Project::read(&HOLES.replace("depth=11", "depth=10")).expect("read");
    assert_eq!(kept_runs(&old, &deeper), 5);
    let waited = Project::read(&HOLES.replace("depth=12.5", "depth=12.5, dwell=1")).expect("read");
    assert_eq!(kept_runs(&old, &waited), 4);
    let wider = Project::read(&HOLES.replace("chamfer=0.5, feed", "mouth=6, feed")).expect("read");
    assert_eq!(kept_runs(&old, &wider), 3);
}
