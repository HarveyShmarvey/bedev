//! What is refused of a text before anything of it is planned: what a
//! run's path would be refused for with no stock looked at, a run in a
//! setup that does not reach what it is pointed at, and the tools a run
//! may take.

use super::drilled::DRILLED;
use super::*;
use crate::{sound, Unfit, Unsound};

/// A case's text.
fn case(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    std::fs::read_to_string(format!("{dir}/{name}")).expect("the case")
}

/// The machine a case names, read.
fn machine_of(text: &str) -> Machine {
    let project = Project::read(text).expect("read");
    let file = project.machine.expect("every case names its machine");
    machine(&case(&file)).expect("a machine")
}

/// Every case's name and text.
fn cases() -> Vec<(String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("the cases")
        .map(|entry| {
            entry
                .expect("a case")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".part"))
        .collect();
    names.sort();
    assert!(names.len() >= 5);
    names
        .into_iter()
        .map(|name| {
            let text = case(&name);
            (name, text)
        })
        .collect()
}

/// What planning says of a text that reads.
fn planned(text: &str) -> Result<(), PlanError> {
    Project::read(text).expect("read").plan().map(drop)
}

/// What is refused of a text before it is planned, with no machine.
fn early(text: &str) -> Option<Unsound> {
    sound(text, None).err()
}

#[test]
fn a_value_that_reads_and_stops_planning_is_refused_before_it_is_planned() {
    // Each reads, and planning refuses it: asked first, the text is
    // refused for the same reason on the same line.
    let edits = [
        ("feed=120", "feed=-5"),
        ("feed=120", "feed=0"),
        ("lift=5, spindle=4000", "lift=0, spindle=4000"),
        ("depth=13", "depth=-3"),
        ("peck=4", "peck=0"),
        ("back=0.5", "back=0"),
        // A drill wider than its holes.
        ("tool=T3, holes=H1 H2", "tool=T4, holes=H1 H2"),
        ("centre=50 30, dia=4", "centre=50 30, dia=4.5"),
        // A drill that states no point.
        ("dia=6.0, point=90, flute_len=28", "dia=6.0"),
    ];
    for (from, to) in edits {
        assert!(DRILLED.contains(from), "{from}");
        let text = DRILLED.replacen(from, to, 1);
        let later = planned(&text).expect_err("planning refuses it");
        assert_eq!(early(&text), Some(Unsound::Plan(later)), "{to}");
    }
    // An end mill is no drill, which reading the run says.
    let milled = DRILLED.replace(
        "tool T4 Drill(dia=6.0, point=90, flute_len=28)",
        "tool T4 Endmill(dia=6.0)",
    );
    assert!(matches!(
        early(&milled),
        Some(Unsound::Read(ProjectError {
            fault: Fault::NotDrill { .. },
            ..
        }))
    ));
    // A text that does not read is refused as reading refuses it.
    let unread = DRILLED.replace("feed=120", "feed=fast");
    let fault = Project::read(&unread).expect_err("it does not read");
    assert_eq!(early(&unread), Some(Unsound::Read(fault)));
    // And what is not refused is the project the text says.
    assert_eq!(
        sound(DRILLED, None),
        Ok(Project::read(DRILLED).expect("read"))
    );
}

#[test]
fn a_pocket_a_side_and_an_edge_are_refused_early_as_planning_refuses_them() {
    let edits = [
        ("pocket_levels.part", "stepdown=", "stepdown=-"),
        ("pocket_levels.part", "stepover=", "stepover=-"),
        ("pocket_levels.part", "plunge=", "plunge=-"),
        (
            "pocket_levels_ramp.part",
            "entry=ramp, ramp=3",
            "entry=ramp, ramp=95",
        ),
        ("profile_pocket_lead.part", "lead=", "lead=-"),
        ("profile_pocket.part", "feed=", "feed=-"),
        // An edge's feed, and an edge given the wrong kind of tool.
        (
            "chamfer.part",
            "chord=0.001,\n         feed=800",
            "chord=0.001,\n         feed=-800",
        ),
        (
            "chamfer.part",
            "run Edge(setup=Top, tool=T3",
            "run Edge(setup=Top, tool=T5",
        ),
        // A cutter on a neck thicker than its stepdown.
        (
            "side_groove.part",
            "stepover=3, stepdown=4",
            "stepover=3, stepdown=3",
        ),
    ];
    for (name, from, to) in edits {
        let text = case(name);
        assert!(text.contains(from), "{name}: {from}");
        let text = text.replacen(from, to, 1);
        let later = planned(&text).expect_err("planning refuses it");
        assert_eq!(early(&text), Some(Unsound::Plan(later)), "{name}: {to}");
    }
}

#[test]
fn no_case_is_refused_early_and_each_tool_a_run_has_is_one_it_may_take() {
    for (name, text) in cases() {
        let machine = machine_of(&text);
        let project = sound(&text, Some(&machine)).unwrap_or_else(|e| panic!("{name}: {e}"));
        for run in &project.runs {
            let target = match run.cut.surface() {
                Some(at) => vec![at],
                None => run.cut.holes().to_vec(),
            };
            let may = project
                .tools_for(run.cut.word(), &target)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(may.contains(&run.tool), "{name}: line {}", run.line);
        }
    }
}

#[test]
fn a_run_is_offered_the_tools_planning_would_not_refuse_for_what_it_is_pointed_at() {
    let more = DRILLED.replace(
        "setup Top",
        "tool T5 Endmill(dia=4.0)\ntool T6 Drill(dia=4.0)\nsetup Top",
    );
    let project = Project::read(&more).expect("read");
    let curve = |name: &str| project.curves.iter().position(|c| c.name == name).unwrap();
    let (h1, h2, mid) = (curve("H1"), curve("H2"), curve("Mid"));
    // Holes 4 across take the 4 mm drill, and not the 6 mm one, the end
    // mill or the drill that states no point.
    assert_eq!(project.tools_for("Drill", &[h1, h2]), Ok(vec![0]));
    assert_eq!(project.tools_for("Drill", &[mid]), Ok(vec![1]));
    // No one drill makes holes of two diameters.
    assert_eq!(project.tools_for("Drill", &[h1, mid]), Ok(vec![]));
    // Why a tool is not offered is what planning would say of it.
    assert_eq!(
        project.tool_fits("Drill", &[h1], &project.tools[1]),
        Err(Unfit::Refused(Why::Diameter {
            hole: "H1".to_string(),
            dia: 4.0,
            tool: "T4".to_string(),
            drill: 6.0,
            within: 0.001,
        }))
    );
    assert_eq!(
        project.tool_fits("Drill", &[h1], &project.tools[2]),
        Err(Unfit::Refused(Why::Plan(OpsError::Tool(Kind::Endmill))))
    );
    assert_eq!(
        project.tool_fits("Drill", &[h1], &project.tools[3]),
        Err(Unfit::Refused(Why::Plan(OpsError::NoPoint)))
    );
    // Walls take the end mill, and no drill, with a point or none.
    assert_eq!(project.tools_for("Side", &[0]), Ok(vec![2]));
    // What is asked of nothing the project has says so.
    assert_eq!(
        project.tools_for("Thread", &[0]),
        Err(Unfit::NoRun("Thread".to_string()))
    );
    assert_eq!(project.tools_for("Side", &[]), Err(Unfit::NoTarget));
    assert_eq!(project.tools_for("Side", &[9]), Err(Unfit::NoSurface(9)));
    assert_eq!(project.tools_for("Drill", &[99]), Err(Unfit::NoCurve(99)));
    // A tool that is not the project's is asked the same way.
    let other =
        Project::read(&DRILLED.replace("dia=4.0, point=118", "dia=4.5, point=118")).expect("read");
    assert!(matches!(
        project.tool_fits("Drill", &[h1], &other.tools[0]),
        Err(Unfit::Refused(Why::Diameter { drill, .. })) if drill == 4.5
    ));
}

#[test]
fn an_edge_and_walls_under_the_part_are_offered_the_tools_that_cut_them() {
    for (name, text) in cases() {
        let project = Project::read(&text).expect("read");
        for run in &project.runs {
            let Some(at) = run.cut.surface() else {
                continue;
            };
            let may = project.tools_for(run.cut.word(), &[at]).expect("asked");
            for &tool in &may {
                let kind = project.tools[tool].tool.kind;
                match run.cut {
                    Cut::Edge { .. } => assert!(
                        matches!(kind, Kind::ChamferMill | Kind::CornerRounder),
                        "{name}: line {}",
                        run.line
                    ),
                    _ => assert!(
                        matches!(kind, Kind::Endmill | Kind::TSlotCutter),
                        "{name}: line {}",
                        run.line
                    ),
                }
            }
        }
    }
}

#[test]
fn a_run_in_a_setup_that_does_not_reach_what_it_cuts_is_refused_by_name() {
    let text = case("side_slot_setups.part");
    let mill = machine_of(&text);
    let project = Project::read(&text).expect("read");
    assert_eq!(project.reached(&mill), Ok(()));
    // The slot is cut into the face at x=0, which only the setup that
    // stands the part on its side holds up to the tool.
    let moved = text.replace("run Pocket(setup=Side", "run Pocket(setup=Top");
    assert_ne!(moved, text);
    let project = Project::read(&moved).expect("read");
    let line = project.runs[1].line;
    let refused = PlanError {
        line,
        why: Why::NotReached {
            setup: "Top".to_string(),
            target: "Slot".to_string(),
        },
    };
    assert_eq!(project.reached(&mill), Err(refused.clone()));
    assert_eq!(
        refused.to_string(),
        format!("line {line}: setup `Top` does not reach `Slot`: the machine cannot hold the tool along its axis there")
    );
    // Planning, which knows no machine, plans it, and what it would cut
    // is taken from the stock; a program for it is refused.
    let planned = project.plan().expect("planned");
    assert!(project.programs(&mill, &planned).is_err());
    // Asked with the machine before it is planned, the text is refused,
    // and without one it is not.
    assert_eq!(sound(&moved, Some(&mill)), Err(Unsound::Plan(refused)));
    assert!(sound(&moved, None).is_ok());
    // Holes are reached as surfaces are.
    let tilted = case("tilted_drill.part");
    let tilting = machine_of(&tilted);
    let drilled = Project::read(&tilted).expect("read");
    assert_eq!(drilled.reached(&tilting), Ok(()));
    let three = machine(&case("mill.machine")).expect("a machine");
    let e = drilled
        .reached(&three)
        .expect_err("a mill that holds the tool one way");
    assert_eq!(e.line, drilled.runs[0].line);
    assert!(matches!(e.why, Why::NotReached { .. }));
}

#[test]
fn asking_early_takes_no_longer_than_a_frame() {
    // The largest case, asked as the window would on every edit: read,
    // every run asked, and every run's reach.
    let text = case("cad_demo_three.part");
    let machine = machine_of(&text);
    let _ = sound(&text, Some(&machine)).expect("sound");
    let began = std::time::Instant::now();
    let times = 20;
    for _ in 0..times {
        sound(&text, Some(&machine)).expect("sound");
    }
    let each = began.elapsed() / times;
    println!("cad_demo_three, read and asked early: {each:?}");
    assert!(each.as_millis() < 16, "{each:?}");
}

#[test]
fn a_tool_too_wide_for_an_arc_or_a_gap_or_too_short_for_a_hole_is_not_offered() {
    // A pocket whose corners are rounded to 5, with a boss on its floor 7
    // from its walls, and a hole 12 deep.
    let text = "\
units mm
stock Box(w=60, l=40, h=12, x=0, y=0, z=12)
tool T1 Endmill(dia=12, flute_len=30)
tool T2 Endmill(dia=10, flute_len=30)
tool T3 Endmill(dia=6, flute_len=30)
tool T4 Drill(dia=4, point=118, flute_len=30)
tool T5 Drill(dia=4, point=118, flute_len=13)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 6, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep
    15 10
    40 10
    arc 40 15 ccw
    45 15
    45 25
    arc 40 25 ccw
    40 30
    15 30
    arc 15 25 ccw
    10 25
    10 15
    arc 15 15 ccw
)
curve Boss Circle(frame=Deep, centre=27.5 20, dia=6)
surface Floor Region(loop=Rim, less=Boss)
surface Open Region(loop=Rim)
surface Walls Extrude(loop=Rim, low=0, high=4, side=inside)
frame Mouth(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve H1 Circle(frame=Mouth, centre=5 5, dia=4)
surface H1Walls Extrude(loop=H1, low=-12, high=0, side=inside)
";
    let project = Project::read(text).expect("read");
    let surface = |name: &str| {
        let at = project.surfaces.iter().position(|s| s.name == name);
        at.expect("a surface")
    };
    let (floor, open, walls) = (surface("Floor"), surface("Open"), surface("Walls"));
    let h1 = project.curves.iter().position(|c| c.name == "H1").unwrap();
    // The arcs take a radius of 5 and no more, in a pocket and round
    // its walls.
    assert_eq!(project.tools_for("Pocket", &[open]), Ok(vec![1, 2]));
    assert_eq!(project.tools_for("Side", &[walls]), Ok(vec![1, 2]));
    assert_eq!(
        project.tool_fits("Pocket", &[open], &project.tools[0]),
        Err(Unfit::Corner { radius: 5.0 })
    );
    // The boss stands 7 from the walls, which the tool 10 across does
    // not go through.
    assert_eq!(project.tools_for("Pocket", &[floor]), Ok(vec![2]));
    let unfit = project.tool_fits("Pocket", &[floor], &project.tools[1]);
    assert!(
        matches!(unfit, Err(Unfit::Gap { gap }) if (gap - 7.0).abs() < 1e-9),
        "{unfit:?}"
    );
    // A face runs past its region's edges and takes any of them.
    assert_eq!(project.tools_for("Face", &[open]), Ok(vec![0, 1, 2]));
    // The hole's low end is 14 below the blank's top and the point 1.2
    // more, which flutes 13 long do not reach.
    assert_eq!(project.tools_for("Drill", &[h1]), Ok(vec![3]));
    let unfit = project.tool_fits("Drill", &[h1], &project.tools[4]);
    assert!(
        matches!(unfit, Err(Unfit::TooDeep { depth }) if depth > 15.2 && depth < 15.21),
        "{unfit:?}"
    );
    assert_eq!(
        Unfit::Corner { radius: 5.0 }.to_string(),
        "the tool is wider than the inside arc of radius 5 mm"
    );
    assert_eq!(
        Unfit::Gap { gap: 7.0 }.to_string(),
        "the tool is wider than the gap of 7 mm between the loops"
    );
    assert_eq!(
        Unfit::TooDeep { depth: 15.2 }.to_string(),
        "the tool has no flutes 15.2 mm long, as deep as the hole and its point go"
    );
}

#[test]
fn a_spindle_speed_that_is_not_positive_is_refused_before_anything_is_planned_or_written() {
    let edits = [
        ("pocket_levels.part", "spindle=", "spindle=-"),
        ("chamfer.part", "spindle=3000", "spindle=0"),
        ("drilled_plate.part", "spindle=", "spindle=-"),
    ];
    for (name, from, to) in edits {
        let text = case(name);
        assert!(text.contains(from), "{name}: {from}");
        let text = text.replacen(from, to, 1);
        let Some(Unsound::Plan(early)) = early(&text) else {
            panic!("{name}: a speed that is not positive is sound");
        };
        assert_eq!(early.why, Why::Plan(OpsError::Speed), "{name}");
        assert_eq!(
            early.to_string(),
            format!("line {}: the spindle's speed must be positive", early.line)
        );
        assert_eq!(planned(&text), Err(early), "{name}");
    }
}

#[test]
fn a_drill_that_states_no_point_mills_nothing_as_one_that_states_it() {
    // A drill cuts with its point and nothing across, whether or not its
    // text says the point's angle.
    let cases = [
        ("profile_pocket.part", "tool T5 Endmill(dia=10.0)", "Side"),
        ("pocket_levels.part", "tool T5 Endmill(dia=10.0)", "Pocket"),
    ];
    for (name, from, kind) in cases {
        let text = case(name);
        assert!(text.contains(from), "{name}: {from}");
        let drills = [
            "tool T5 Drill(dia=10.0)",
            "tool T5 Drill(dia=10.0, point=118, flute_len=30)",
        ];
        for drill in drills {
            let text = text.replacen(from, drill, 1);
            let Some(Unsound::Plan(early)) = early(&text) else {
                panic!("{name}: `{drill}` is sound");
            };
            assert_eq!(early.why, Why::Plan(OpsError::Tool(Kind::Drill)), "{drill}");
            assert_eq!(planned(&text), Err(early), "{name}: {drill}");
            let project = Project::read(&text).expect("read");
            assert_eq!(
                project.tools_for(kind, &[0]),
                Ok(Vec::new()),
                "{name}: {drill}"
            );
        }
    }
}
