use super::*;
use bedev_machine::{Carried, Joint, Words};
use bedev_math::V3;
use bedev_ops::OpsError;
use bedev_tool::Kind;
use bedev_verify::Finding;

const POCKET: &str = "\
# A pocket 5 deep in a block.
units mm
machine \"mill.machine\"

stock Box(w=100, l=100, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=10.0, flute_len=22, holder=\"slim nose\")

setup Top(offset=G54, sits=1 2 3)

frame Deep(origin=0 0 -5, normal=0 0 2, u=3 0 0)
curve Rim Loop(frame=Deep
    20 20
    80 20
    80 80
    20 80
)
surface Floor Region(loop=Rim)

run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, direction=climb,
           feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
";

/// The text with one piece of it replaced, and what reading it says.
fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(POCKET.contains(from), "{from}");
    Project::read(&POCKET.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

fn mill() -> Machine {
    let slide = |word: &str, direction: V3| Joint::Linear {
        word: word.to_string(),
        carries: Carried::Tool,
        direction,
        min: -500.0,
        max: 500.0,
    };
    let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    Machine {
        joints: vec![slide("X", V3::X), slide("Y", V3::Y), slide("Z", V3::Z)],
        spindle: V3::Z,
        words: Words {
            decimals: 3,
            rapid: "G00".to_string(),
            feed: "G01".to_string(),
            feed_rate: "F".to_string(),
            offsets: lines(&["G54", "G55"]),
            start: lines(&["%"]),
            ready: lines(&["T{tool} M06", "{offset}", "S{speed} M03"]),
            coolant: lines(&["M08"]),
            stop: lines(&["M05"]),
            end: lines(&["M30"]),
        },
    }
}

#[test]
fn a_project_is_read_into_what_it_says() {
    let project = Project::read(POCKET).expect("read");
    assert_eq!(project.machine.as_deref(), Some("mill.machine"));
    assert_eq!(
        project.stock,
        Blank::Box {
            min: P3::new(0.0, 0.0, -20.0),
            max: P3::new(100.0, 100.0, 0.0)
        }
    );
    let tool = &project.tools[0];
    assert_eq!((tool.name.as_str(), tool.id), ("T5", ToolId(5)));
    assert_eq!((tool.tool.kind, tool.tool.dia), (Kind::Endmill, 10.0));
    assert_eq!(tool.tool.flute_len, Some(22.0));
    assert_eq!(tool.tool.holder.as_deref(), Some("slim nose"));
    assert_eq!(
        project.setups,
        vec![Setup {
            name: "Top".to_string(),
            offset: "G54".to_string(),
            sits: P3::new(1.0, 2.0, 3.0)
        }]
    );
    // Directions of any length are a frame of unit ones.
    let floor = &project.surfaces[0];
    assert_eq!(floor.name, "Floor");
    assert_eq!(floor.region.axis(), V3::Z);
    assert_eq!(
        floor.region.at([20.0, 80.0], 0.0),
        P3::new(20.0, 80.0, -5.0)
    );
    assert_eq!(floor.region.outline().len(), 4);
    assert_eq!(
        project.runs,
        vec![Run {
            line: 19,
            setup: 0,
            tool: 0,
            cut: Cut::Pocket {
                floor: 0,
                direction: Direction::Climb
            },
            how: Cutting {
                stepover: 4.0,
                feed: 800.0,
                plunge: 300.0,
                lift: 5.0
            },
            spindle: 3000.0,
            coolant: false,
        }]
    );
}

#[test]
fn a_frame_that_leans_is_square_and_of_unit_length() {
    let text = POCKET
        .replace("normal=0 0 2, u=3 0 0", "normal=0 -1 1.7320508076, u=1 0 0")
        .replace("run Pocket", "run Face")
        .replace("floor=Floor", "on=Floor")
        .replace(" direction=climb,", "");
    let project = Project::read(&text).expect("read");
    let axis = project.surfaces[0].region.axis();
    assert!((axis - V3::new(0.0, -0.5, 3.0_f64.sqrt() / 2.0)).length() < 1e-9);
    assert!((axis.length() - 1.0).abs() < 1e-12);
    assert_eq!(project.runs[0].cut, Cut::Face { on: 0 });
}

#[test]
fn what_is_not_a_project_is_refused_with_its_line() {
    assert_eq!(fault("units mm", "units mm"), None);
    assert_eq!(
        fault("units mm", "feed 800"),
        Some((2, Fault::Line("feed".to_string())))
    );
    assert_eq!(fault("units mm\n", ""), Some((19, Fault::Lacks("units"))));
    assert_eq!(
        fault("units mm", "units mm\nunits mm"),
        Some((3, Fault::Twice("units".to_string())))
    );
    assert_eq!(
        fault("stock Box(w=100, l=100, h=20, x=0, y=0, z=0)\n", ""),
        Some((19, Fault::Lacks("stock")))
    );
    assert_eq!(fault("w=100, ", ""), Some((5, Fault::Missing("w"))));
    assert_eq!(fault("w=100", "w=wide"), Some((5, Fault::Value("w"))));
    assert_eq!(
        fault("z=0)", "z=0, material=6061)"),
        Some((5, Fault::Field("material".to_string())))
    );
    assert!(matches!(fault("h=20", "h=0"), Some((5, Fault::Stock(_)))));
    assert_eq!(
        fault("tool T5", "tool Five"),
        Some((6, Fault::ToolName("Five".to_string())))
    );
    assert!(matches!(
        fault("dia=10.0", "dia=-10.0"),
        Some((6, Fault::Tool(_)))
    ));
    assert_eq!(
        fault("holder=\"slim nose\"", "holder=slim"),
        Some((6, Fault::Value("holder")))
    );
    assert_eq!(fault("u=3 0 0", "u=0 0 1"), Some((10, Fault::Frame)));
    assert_eq!(fault("u=3 0 0", "u=3 0 0.01"), Some((10, Fault::Frame)));
    assert_eq!(
        fault("normal=0 0 2", "normal=0 0 0"),
        Some((10, Fault::Frame))
    );
    assert_eq!(fault("u=3 0 0", "u=3 0"), Some((10, Fault::Value("u"))));
    assert_eq!(
        fault("    80 20\n", "    80 twenty\n"),
        Some((13, Fault::Row("80 twenty".to_string())))
    );
    assert_eq!(
        fault("frame=Deep", "frame=Shallow"),
        Some((
            11,
            Fault::NoSuch {
                what: "frame",
                name: "Shallow".to_string()
            }
        ))
    );
    assert!(matches!(
        fault("    80 20\n    80 80\n", ""),
        Some((15, Fault::Region(_)))
    ));
    assert_eq!(
        fault(
            "surface Floor Region(loop=Rim)",
            "surface Floor Region(loop=Rim, 1 2)"
        ),
        Some((17, Fault::Row("1 2".to_string())))
    );
    assert_eq!(
        fault(
            "surface Floor",
            "surface Floor Region(loop=Rim)\nsurface Floor"
        ),
        Some((18, Fault::Named("Floor".to_string())))
    );
    assert_eq!(
        fault("tool=T5, floor", "tool=T6, floor"),
        Some((
            19,
            Fault::NoSuch {
                what: "tool",
                name: "T6".to_string()
            }
        ))
    );
    assert_eq!(
        fault("direction=climb", "direction=up"),
        Some((19, Fault::Value("direction")))
    );
    assert_eq!(fault(" lift=5,", ""), Some((19, Fault::Missing("lift"))));
    assert_eq!(
        fault("coolant=off", "coolant=mist"),
        Some((20, Fault::Value("coolant")))
    );
    assert!(matches!(
        fault("run Pocket", "run Clear"),
        Some((19, Fault::Written(_)))
    ));
    assert!(matches!(
        fault("machine \"mill.machine\"", "machine mill.machine"),
        Some((3, Fault::Written(_)))
    ));
}

#[test]
fn a_word_nothing_reads_yet_is_refused_by_name() {
    let not_read = |from: &str, to: &str, line: usize, word: &str| {
        assert_eq!(
            fault(from, to),
            Some((line, Fault::NotRead(word.to_string()))),
            "{to}"
        );
    };
    not_read("units mm", "units inch", 2, "inch");
    not_read("stock Box", "stock Cylinder", 5, "Cylinder");
    not_read("T5 Endmill", "T5 ChamferMill", 6, "ChamferMill");
    not_read("Rim Loop", "Rim Spline", 11, "Spline");
    not_read("Floor Region", "Floor Extrude", 17, "Extrude");
    not_read(
        "setup Top(offset=G54, sits=1 2 3)",
        "setup Top(offset=G54, sits=1 2 3)\nsetup Side(offset=G55, sits=0 0 0)",
        9,
        "a second setup",
    );
}

#[test]
fn each_run_is_planned_against_the_stock_the_runs_before_it_left() {
    let project = Project::read(POCKET).expect("read");
    let paths = project.plan().expect("planned");
    assert_eq!(paths.len(), 1);
    assert_eq!(
        (paths[0].path.tool, paths[0].path.setup),
        (ToolId(5), SetupId(0))
    );
    assert_eq!(paths[0].path.steps[0].pose.tip.z, 5.0);
    // With 2 mm faced off the block first, the pocket's tool travels 2 mm
    // lower: its lift is measured from what is left.
    let faced = faced();
    let paths = Project::read(&faced)
        .expect("read")
        .plan()
        .expect("planned");
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[1].path.steps[0].pose.tip.z, 3.0);
    // A run that cannot be planned is refused with its line.
    let again = faced + "run Face(setup=Top, tool=T5, on=Deck, stepover=6.0, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)\n";
    assert_eq!(
        Project::read(&again).expect("read").plan().err(),
        Some(PlanError {
            line: 31,
            why: Why::Plan(OpsError::NothingStands)
        })
    );
}

/// The pocket's project with 2 mm faced off the block before it.
fn faced() -> String {
    POCKET.replace(
        "run Pocket",
        "frame Skim(origin=0 0 -2, normal=0 0 1, u=1 0 0)
curve Edge Loop(frame=Skim
    0 0
    100 0
    100 100
    0 100
)
surface Deck Region(loop=Edge)
run Face(setup=Top, tool=T5, on=Deck, stepover=6.0,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
run Pocket",
    )
}

#[test]
fn runs_planned_from_what_was_kept_are_the_runs_planned_from_nothing() {
    let project = Project::read(&faced()).expect("read");
    let whole = project.plan().expect("planned");
    let kept = vec![whole[0].clone()];
    let resumed = project.plan_from(kept).expect("planned");
    assert_eq!(resumed.len(), 2);
    assert_eq!(resumed[1].path, whole[1].path);
    // The stock after each run is kept: the face took the top 2 mm, and
    // the pocket is open only after its own run.
    let in_pocket = P3::new(50.0, 50.0, -3.5);
    assert!(!whole[0].after.material_at(P3::new(50.0, 50.0, -1.0)));
    assert!(whole[0].after.material_at(in_pocket));
    assert!(!whole[1].after.material_at(in_pocket));
}

#[test]
fn checking_the_planned_runs_finds_nothing_and_finds_a_part_that_is_cut_into() {
    let project = Project::read(&faced()).expect("read");
    let planned = project.plan().expect("planned");
    let found = project.check(&planned, 0.01).expect("checked");
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
    // The same cuts against a part whose pocket is 1 mm shallower.
    let shallow = Project::read(&faced().replace("origin=0 0 -5", "origin=0 0 -4")).expect("read");
    let found = shallow.check(&planned, 0.01).expect("checked");
    assert!(found[0].is_empty());
    assert!(
        found[1]
            .iter()
            .any(|f| matches!(f, Finding::Gouge { depth, .. } if (depth - 1.0).abs() < 0.05)),
        "{found:?}"
    );
}

#[test]
fn a_name_may_be_used_above_the_statement_that_declares_it() {
    // The run first, then everything it names, last of all the units.
    let mut lines: Vec<&str> = POCKET.lines().collect();
    let run: Vec<&str> = lines.drain(18..20).collect();
    let units = lines.remove(1);
    let turned = [run, lines, vec![units]].concat().join("\n");
    let project = Project::read(&turned).expect("read");
    let straight = Project::read(POCKET).expect("read");
    assert_eq!(project.surfaces, straight.surfaces);
    assert_eq!(project.runs[0].cut, straight.runs[0].cut);
    assert_eq!(project.runs[0].line, 1);
}

#[test]
fn every_statement_is_placed_on_the_lines_it_stands_on() {
    let project = Project::read(POCKET).expect("read");
    let placed: Vec<(Line, Option<&str>, usize, usize)> = project
        .statements
        .iter()
        .map(|s| (s.line, s.name.as_deref(), s.first, s.last))
        .collect();
    assert_eq!(
        placed,
        vec![
            (Line::Units, None, 2, 2),
            (Line::Machine, None, 3, 3),
            (Line::Stock, None, 5, 5),
            (Line::Tool, Some("T5"), 6, 6),
            (Line::Setup, Some("Top"), 8, 8),
            (Line::Frame, Some("Deep"), 10, 10),
            (Line::Curve, Some("Rim"), 11, 16),
            (Line::Surface, Some("Floor"), 17, 17),
            (Line::Run, None, 19, 20),
        ]
    );
}

#[test]
fn the_finished_part_is_the_blank_less_what_is_over_its_surfaces() {
    let project = Project::read(POCKET).expect("read");
    // In the block under the pocket, in the pocket, and outside the block.
    assert!(project.finished(P3::new(50.0, 50.0, -10.0)) < 0.0);
    assert!((project.finished(P3::new(50.0, 50.0, -3.0)) - 2.0).abs() < 1e-12);
    assert!((project.finished(P3::new(50.0, 50.0, 4.0)) - 9.0).abs() < 1e-12);
    assert!(project.finished(P3::new(10.0, 50.0, -3.0)) < 0.0);
}

#[test]
fn a_program_is_written_at_the_setups_offset_if_the_machine_lists_it() {
    let project = Project::read(POCKET).expect("read");
    let paths = project.plan().expect("planned");
    let text = project.program(&mill(), &paths).expect("written");
    assert!(
        text.starts_with("%\nT5 M06\nG54\nS3000.000 M03\nG00 "),
        "{text}"
    );
    assert!(!text.contains("M08"));
    // The one run wrote every line but the machine's own first and last.
    let (same, wrote) = project.program_lines(&mill(), &paths).expect("written");
    assert_eq!(same, text);
    assert_eq!(wrote.len(), 1);
    assert_eq!(text.lines().nth(wrote[0].first - 1), Some("T5 M06"));
    assert!(wrote[0].last < text.lines().count());
    let elsewhere = Project::read(&POCKET.replace("offset=G54", "offset=G59")).expect("read");
    assert_eq!(
        elsewhere.program(&mill(), &paths),
        Err(ProgramError::Offset {
            line: 19,
            word: "G59".to_string()
        })
    );
    assert_eq!(
        project.program(&mill(), &[]),
        Err(ProgramError::Paths { runs: 1, paths: 0 })
    );
}
