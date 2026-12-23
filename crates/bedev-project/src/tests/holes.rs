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

/// The tilting mill without its cycles and its line for a wait.
fn by_moves() -> Machine {
    let mut mill = tilting_mill();
    (mill.words.cycles, mill.words.dwell) = (None, None);
    mill
}

/// The text with the reamer waiting at its depth.
fn waited() -> String {
    HOLES.replace("depth=12.5", "depth=12.5, dwell=0.25")
}

#[test]
fn a_tap_and_a_wait_are_refused_by_a_machine_that_states_no_words_for_them() {
    let mill = by_moves();
    let project = Project::read(HOLES).expect("read");
    let planned = project.plan().expect("planned");
    // The tap is the sixth run.
    assert_eq!(
        project.program(&mill, &planned),
        Err(ProgramError::Emit(EmitError::NoTapping { path: 5 }))
    );
    assert!(matches!(
        project.programs(&mill, &planned),
        Err(ProgramError::Emit(EmitError::NoTapping { path: 5 }))
    ));
    // A wait is where the tool is deepest.
    let project = Project::read(&waited()).expect("read");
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
fn holes_are_written_as_the_machines_cycles_and_read_back_to_their_poses() {
    let mill = tilting_mill();
    let long_hand = by_moves();
    for text in [
        waited(),
        leaning().replace("depth=12.5", "depth=12.5, dwell=0.25"),
    ] {
        let project = Project::read(&text).expect("read").from_file("holes.part");
        let planned = project.plan().expect("planned");
        let (program, lines) = project.program_lines(&mill, &planned).expect("written");
        let count = |word: &str| program.lines().filter(|l| l.starts_with(word)).count();
        // Two spots of two holes and one, two holes drilled and one
        // tapped: each hole a line. The reamer is fed out, which is no
        // cycle of this machine, and waits on a line of its own.
        assert_eq!(count("G98 G81 "), 5, "{program}");
        assert_eq!(count("G98 G84 "), 1);
        assert_eq!(count("G80"), 5);
        assert_eq!(count("G04 P0.250"), 1);
        assert_eq!(count("G01 "), 2);
        // The tap is fed its pitch for each turn: 1 mm for each of 400.
        let tap = program.lines().find(|l| l.starts_with("G98 G84 "));
        assert!(tap.is_some_and(|l| l.ends_with(" F400.000")), "{tap:?}");
        // A program's first comments say a tap's thread with its width.
        assert!(
            program.contains("(T4 TAP DIA=6 PITCH=1 HOLE_DIA=5)"),
            "{program}"
        );
        // Every step has a line, a hole's steps its cycle's.
        for (cut, lines) in planned.iter().zip(&lines) {
            assert_eq!(lines.steps.len(), cut.path.steps.len());
            assert!(lines.steps.windows(2).all(|pair| pair[0] <= pair[1]));
        }
        let tapped = &lines[5].steps;
        assert_eq!(tapped[1], tapped[2]);
        assert!(program
            .lines()
            .nth(tapped[1] - 1)
            .is_some_and(|l| l.starts_with("G98 G84 ")));
        // Read, the program is the paths' poses, their feeds and the
        // wait, whichever way the holes stand.
        let sections = bedev_machine::read(&mill, &program).expect("read");
        assert_eq!(sections.len(), 6);
        for (section, cut) in sections.iter().zip(&planned) {
            assert_eq!(section.moves.len(), cut.path.steps.len());
            for (at, (m, s)) in section.moves.iter().zip(&cut.path.steps).enumerate() {
                let pose = mill.pose(&m.values, project.setups[0].sits);
                assert!((pose.tip - s.pose.tip).length() < 2e-3, "{text}");
                assert!((pose.axis - s.pose.axis).length() < 1e-5);
                let feed = match s.motion {
                    Motion::Cut { feed, .. } => Some(feed),
                    Motion::Reposition => None,
                };
                assert_eq!(m.feed, feed);
                let wait = cut.dwells.iter().find(|d| d.step == at).map(|d| d.seconds);
                assert_eq!(m.dwell, wait);
            }
        }
        // The runs take as long whichever way they are written: the
        // times are the paths'.
        let tap = "run Tap(setup=Top, tool=T4, holes=Thread, depth=11, lift=5, spindle=400,\n        coolant=on)\n";
        assert!(text.contains(tap));
        let untapped = Project::read(&text.replace(tap, "")).expect("read");
        let runs = untapped.plan().expect("planned");
        let cycles = untapped.programs(&mill, &runs).expect("written");
        let moves = untapped
            .programs(&long_hand_with_wait(&long_hand), &runs)
            .expect("written");
        assert_eq!(cycles[0].time(), moves[0].time());
        assert!(moves[0].text.lines().all(|l| !l.starts_with("G98")));
        // A setup's sheet says a tap's thread beside its width.
        let all = project.programs(&mill, &planned).expect("written");
        let report = project
            .report(&planned, Checks::ALL, 0.01)
            .expect("reported");
        let sheets = project.sheets(&mill, &all, &report).expect("sheets");
        let sheet = sheets[0].text();
        let row = |tool: &str| {
            let line = sheet.lines().find(|l| l.starts_with(tool)).expect("a tool");
            line.split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            row("tool  kind")[..5],
            ["tool", "kind", "dia", "pitch", "hole_dia"]
        );
        assert_eq!(row("T4 ")[..5], ["T4", "Tap", "6", "1", "5"]);
    }
}

/// A machine with no cycle and a line for a wait.
fn long_hand_with_wait(mill: &Machine) -> Machine {
    let mut mill = mill.clone();
    mill.words.dwell = Some("G04 P{seconds}".to_string());
    mill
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

#[test]
fn a_run_whose_speed_or_coolant_changes_is_kept_and_written_with_the_new_one() {
    let old = Project::read(HOLES).expect("read");
    let planned = old.plan().expect("planned");
    let machine = tilting_mill();
    let written = |project: &Project, planned: &[Planned]| {
        let programs = project.programs(&machine, planned).expect("written");
        programs[0].text.clone()
    };
    assert!(!written(&old, &planned).contains("S3500.000"));
    // The second run's speed and the third's coolant: no pose, feed or
    // cut of theirs is another, so every run is kept, and the program
    // says the new speed and leaves the coolant off.
    let edits = [
        (
            "lift=5,\n          spindle=3000, coolant=on",
            "lift=5,\n          spindle=3500, coolant=on",
        ),
        (
            "lift=5,\n          spindle=3000, coolant=on",
            "lift=5,\n          spindle=3000, coolant=off",
        ),
    ];
    for (from, to) in edits {
        assert!(HOLES.contains(from), "{from}");
        let new = Project::read(&HOLES.replacen(from, to, 1)).expect("read");
        assert_eq!((kept_runs(&old, &new), kept_findings(&old, &new)), (6, 6));
        let kept = new.plan_from(planned.clone()).expect("planned");
        let whole = new.plan().expect("planned");
        let text = written(&new, &kept);
        assert_eq!(text, written(&new, &whole), "{to}");
        assert_ne!(text, written(&old, &planned), "{to}");
        assert_eq!(text.contains("S3500.000"), to.contains("3500"), "{to}");
    }
    // A feed is said at every pose that cuts, so its run is planned again.
    let slower = Project::read(&HOLES.replacen("feed=120", "feed=110", 1)).expect("read");
    assert_eq!(kept_runs(&old, &slower), 1);
    // A tap is fed its pitch for each turn, so its speed is its feed.
    let faster = Project::read(&HOLES.replace("spindle=400", "spindle=500")).expect("read");
    assert_eq!(kept_runs(&old, &faster), 5);
    let (was, is) = (&planned[5].path, &faster.plan().expect("planned")[5].path);
    assert_ne!(was, is);
}

const THREADED: &str = "curve Thread Circle(frame=Deck, centre=15 20, dia=5, thread=6 1)";

#[test]
fn a_circle_may_state_the_thread_of_its_hole() {
    let plain = "curve Thread Circle(frame=Deck, centre=15 20, dia=5)";
    let said = Project::read(HOLES).expect("read");
    assert_eq!(said.curves[0].thread, None);
    assert_eq!(said.hole_facts(0, None).unwrap().thread, None);
    let project = Project::read(&HOLES.replacen(plain, THREADED, 1)).expect("read");
    assert_eq!(
        project.curves[0].thread,
        Some(Thread {
            dia: 6.0,
            pitch: 1.0
        })
    );
    // A thread says nothing of the path: the same poses with it as
    // without.
    let paths = |p: &Project| -> Vec<Path> {
        let planned = p.plan().expect("plan");
        planned.into_iter().map(|planned| planned.path).collect()
    };
    assert_eq!(paths(&project), paths(&said));
    // Two numbers more than nothing, the first wider than the hole.
    for bad in ["6", "6 1 2", "6 0", "6 -1", "5 1", "4 1", "M6 1"] {
        let to = THREADED.replace("6 1", bad);
        assert_eq!(
            fault(plain, &to),
            Some((11, Fault::Value("thread"))),
            "{bad}"
        );
    }
    // A loop that is no circle is no hole.
    let looped = "frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)\ncurve Square Loop(frame=Deck, thread=6 1\n  0 0\n  5 0\n  5 5\n)";
    assert!(matches!(
        fault("frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)", looped),
        Some((11, Fault::Field(_)))
    ));
    // The thread is a fact of the hole: holes are alike that state one
    // thread, or none.
    let two = format!(
        "{}curve Other Circle(frame=Deck, centre=15 30, dia=5)\n\
         surface Others Extrude(loop=Other, low=-12, high=0, side=inside)\n",
        HOLES
    );
    let project = Project::read(&two).expect("read");
    let other = project.curves.len() - 1;
    assert_eq!(project.hole_facts(0, None).unwrap().alike, [other]);
    let one = two.replacen(plain, THREADED, 1);
    let project = Project::read(&one).expect("read");
    assert!(project.hole_facts(0, None).unwrap().alike.is_empty());
    let both = one.replace("centre=15 30, dia=5)", "centre=15 30, dia=5, thread=6 1)");
    let project = Project::read(&both).expect("read");
    assert_eq!(project.hole_facts(0, None).unwrap().alike, [other]);
    let one_thread = Some(Thread {
        dia: 6.0,
        pitch: 1.0,
    });
    for hole in [0, other] {
        assert_eq!(project.hole_facts(hole, None).unwrap().thread, one_thread);
    }
    let finer = one.replace(
        "centre=15 30, dia=5)",
        "centre=15 30, dia=5, thread=6 0.75)",
    );
    let project = Project::read(&finer).expect("read");
    assert!(project.hole_facts(0, None).unwrap().alike.is_empty());
}

#[test]
fn a_thread_in_inches_is_a_diameter_and_a_pitch_in_inches() {
    // A quarter inch with twenty threads to the inch, in a hole drilled
    // 0.201 across.
    let text = "\
units inch
stock Box(w=2, l=2, h=0.5, x=0, y=0, z=0)
tool T1 Tap(dia=0.25, pitch=0.05, hole_dia=0.201, flute_len=0.75)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Quarter Circle(frame=Deck, centre=1 1, dia=0.201, thread=0.25 0.05)
run Tap(setup=Top, tool=T1, holes=Quarter, depth=0.4, lift=0.2, spindle=400,
        coolant=on)
";
    let project = Project::read(text).expect("read");
    let thread = project.curves[0].thread.expect("a thread");
    assert!((thread.dia - 6.35).abs() < 1e-12 && (thread.pitch - 1.27).abs() < 1e-12);
    assert!(thread.cut_by(&project.tools[0].tool));
    assert_eq!(project.sound(None), Ok(()));
}

#[test]
fn a_tap_run_cuts_the_thread_its_hole_states() {
    let plain = "curve Thread Circle(frame=Deck, centre=15 20, dia=5)";
    let stated = HOLES.replacen(plain, THREADED, 1);
    // The tap of the hole's thread is taken, and offered.
    let project = sound(&stated, None).expect("sound");
    assert_eq!(project.tools_for("Tap", &[0]), Ok(vec![3]));
    // A tap of another pitch or another diameter that goes into the
    // same hole is refused on the run's line, before anything is planned
    // and when it is planned.
    for (to, tap) in [("thread=6 0.75", (6.0, 1.0)), ("thread=5.5 1", (6.0, 1.0))] {
        let text = stated.replacen("thread=6 1", to, 1);
        let why = match sound(&text, None) {
            Err(Unsound::Plan(PlanError { line: 26, why })) => why,
            other => panic!("{to}: {other:?}"),
        };
        let Why::Thread(differs) = &why else {
            panic!("{to}: {why}");
        };
        let named = (differs.hole.as_str(), differs.tool.as_str());
        assert_eq!(named, ("Thread", "T4"));
        let cut = (differs.tap.dia, differs.tap.pitch);
        assert_eq!((cut, differs.within), (tap, 0.001));
        let planned = Project::read(&text).expect("read").plan();
        assert_eq!(planned.expect_err("refused").why, why);
        let project = Project::read(&text).expect("read");
        assert_eq!(project.tools_for("Tap", &[0]), Ok(vec![]));
        assert_eq!(
            project.tool_fits("Tap", &[0], &project.tools[3]),
            Err(Unfit::Refused(why))
        );
    }
    let finer = stated.replacen("thread=6 1", "thread=6 0.75", 1);
    assert_eq!(
        sound(&finer, None).expect_err("refused").to_string(),
        "line 26: `Thread` states a thread 6 mm across with a pitch of 0.75 mm, and `T4` cuts one 6 mm across with a pitch of 1 mm: a tap cuts the thread its hole states, to within 0.001 mm"
    );
    // The hole a thread is stated of is still the hole its tap goes
    // into.
    let wide = stated
        .replacen("dia=5, thread=6 1", "dia=5.2, thread=6 1", 1)
        .replacen("tool T2 Drill(dia=5,", "tool T2 Drill(dia=5.2,", 1);
    assert!(matches!(
        sound(&wide, None),
        Err(Unsound::Plan(PlanError {
            line: 26,
            why: Why::Fits { .. }
        }))
    ));
}
