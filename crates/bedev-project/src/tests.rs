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

/// The pocket's project with comments, odd spacing, two rows on a line
/// and no line end after its last line.
const ODD: &str = "\
# top
units   mm   # the units
machine \"mill.machine\"# glued on
stock Box( w = 100 ,l=100, h=20,   # sizes
    x=0, y=0,
    z=0 )   # closes
tool T5 Endmill(dia=10.0)
setup Top(offset=G54, sits=1  2   3)
frame Deep(origin=0 0 -5, normal=0 0 2, u=3 0 0)
curve Rim Loop(frame=Deep, 20 20, 80 20   # two on a line
    80 80
    # a comment between rows
    20 80)
surface Floor Region(loop=Rim)
  run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, direction=climb,
           feed=800, plunge=300, lift=5, spindle=3000, coolant=off)   # the last";

/// Every case's text, each also with the other line end, and the texts
/// above.
fn texts() -> Vec<String> {
    let cases = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let mut found: Vec<String> = std::fs::read_dir(cases)
        .expect("the cases")
        .map(|entry| entry.expect("a case").path())
        .filter(|path| path.extension().is_some_and(|e| e == "part"))
        .map(|path| std::fs::read_to_string(path).expect("a case's text"))
        .collect();
    assert!(found.len() >= 3);
    found.sort();
    found.extend([POCKET.to_string(), faced(), ODD.to_string()]);
    let unix: Vec<String> = found.iter().map(|t| t.replace("\r\n", "\n")).collect();
    let dos = unix.iter().map(|t| t.replace('\n', "\r\n")).collect();
    [unix, dos].concat()
}

/// Every value a statement has, with how to ask for it.
fn spots(placed: &Placed) -> Vec<(Spot<'_>, &Value)> {
    let kind = placed.kind.iter().map(|v| (Spot::Kind, v));
    let value = placed.value.iter().map(|v| (Spot::Value, v));
    let fields = placed
        .fields
        .iter()
        .map(|f| (Spot::Field(f.name.as_str()), &f.value));
    let rows = placed
        .rows
        .iter()
        .enumerate()
        .map(|(at, v)| (Spot::Row(at), v));
    kind.chain(value).chain(fields).chain(rows).collect()
}

/// A statement's kind word, its one value, its fields and its rows.
type Said<'a> = (
    Option<&'a str>,
    Option<&'a str>,
    Vec<(&'a str, &'a str)>,
    Vec<&'a str>,
);

#[test]
fn a_statement_says_its_kind_its_fields_and_its_rows_as_they_are_written() {
    let project = Project::read(ODD).expect("read");
    let said: Vec<Said<'_>> = project
        .statements
        .iter()
        .map(|s| {
            (
                s.kind.as_ref().map(|v| v.text.as_str()),
                s.value.as_ref().map(|v| v.text.as_str()),
                s.fields
                    .iter()
                    .map(|f| (f.name.as_str(), f.value.text.as_str()))
                    .collect(),
                s.rows.iter().map(|v| v.text.as_str()).collect(),
            )
        })
        .collect();
    let pairs = |p: &[(&'static str, &'static str)]| p.to_vec();
    assert_eq!(
        said,
        vec![
            (None, Some("mm"), vec![], vec![]),
            (None, Some("\"mill.machine\""), vec![], vec![]),
            (
                Some("Box"),
                None,
                pairs(&[
                    ("w", "100"),
                    ("l", "100"),
                    ("h", "20"),
                    ("x", "0"),
                    ("y", "0"),
                    ("z", "0")
                ]),
                vec![]
            ),
            (Some("Endmill"), None, pairs(&[("dia", "10.0")]), vec![]),
            (
                None,
                None,
                pairs(&[("offset", "G54"), ("sits", "1  2   3")]),
                vec![]
            ),
            (
                None,
                None,
                pairs(&[("origin", "0 0 -5"), ("normal", "0 0 2"), ("u", "3 0 0")]),
                vec![]
            ),
            (
                Some("Loop"),
                None,
                pairs(&[("frame", "Deep")]),
                vec!["20 20", "80 20", "80 80", "20 80"]
            ),
            (Some("Region"), None, pairs(&[("loop", "Rim")]), vec![]),
            (
                Some("Pocket"),
                None,
                pairs(&[
                    ("setup", "Top"),
                    ("tool", "T5"),
                    ("floor", "Floor"),
                    ("stepover", "4.0"),
                    ("direction", "climb"),
                    ("feed", "800"),
                    ("plunge", "300"),
                    ("lift", "5"),
                    ("spindle", "3000"),
                    ("coolant", "off")
                ]),
                vec![]
            ),
        ]
    );
}

#[test]
fn every_value_stands_on_the_bytes_that_spell_it() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        let mut values = 0;
        for placed in &project.statements {
            for (_, value) in spots(placed) {
                assert_eq!(&text[value.at.clone()], value.text);
                values += 1;
            }
        }
        assert!(values > 30, "{values}");
    }
}

#[test]
fn a_value_set_to_what_it_is_gives_the_text_back() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        for (at, placed) in project.statements.iter().enumerate() {
            for (spot, value) in spots(placed) {
                assert_eq!(
                    set(&text, at, spot, &value.text).as_deref(),
                    Ok(text.as_str())
                );
            }
        }
    }
}

#[test]
fn a_number_set_anew_changes_only_its_own_bytes_and_reads_as_the_new_number() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        let mut changed = 0;
        for (at, placed) in project.statements.iter().enumerate() {
            for (spot, value) in spots(placed) {
                let Ok(old) = value.text.parse::<f64>() else {
                    continue;
                };
                let new = format!("{}", old + 1.25);
                let out = set(&text, at, spot, &new).expect("set");
                let (from, to) = (value.at.start, value.at.end);
                assert_eq!(out[..from], text[..from]);
                assert_eq!(out[from..from + new.len()], new);
                assert_eq!(out[from + new.len()..], text[to..]);
                let read = Project::read(&out).expect("read");
                let now = spots(&read.statements[at])
                    .into_iter()
                    .find(|(s, _)| *s == spot)
                    .expect("the value");
                assert_eq!(now.1.text, new);
                assert_eq!(read.statements.len(), project.statements.len());
                changed += 1;
            }
        }
        assert!(changed > 10, "{changed}");
        // A run's feed, a corner and a frame's origin, each where it
        // belongs and nothing else with it.
        let run = project.statement(Line::Run, 0).expect("a run");
        let out = set(&text, run, Spot::Field("feed"), "912.5").expect("set");
        let mut read = Project::read(&out).expect("read");
        assert_eq!(read.runs[0].how.feed, 912.5);
        read.runs[0].how.feed = project.runs[0].how.feed;
        assert_eq!(read.runs, project.runs);
        assert_eq!(read.surfaces, project.surfaces);
        let curve = project.statement(Line::Curve, 0).expect("a curve");
        let out = set(&text, curve, Spot::Row(1), "61 0.5").expect("set");
        let read = Project::read(&out).expect("read");
        assert_eq!(read.curves[0].corners[1], [61.0, 0.5]);
        assert_eq!(read.curves[0].corners[0], project.curves[0].corners[0]);
        assert_eq!(read.curves[0].corners[2..], project.curves[0].corners[2..]);
        assert_ne!(read.surfaces[0], project.surfaces[0]);
        assert_eq!(read.surfaces[1..], project.surfaces[1..]);
        assert_eq!(read.runs, project.runs);
        let frame = project.statement(Line::Frame, 0).expect("a frame");
        let out = set(&text, frame, Spot::Field("origin"), "0 0 -7").expect("set");
        let read = Project::read(&out).expect("read");
        assert_eq!(read.frames[0].origin, P3::new(0.0, 0.0, -7.0));
        assert_eq!(read.curves, project.curves);
    }
}

#[test]
fn a_value_that_is_not_there_or_does_not_read_is_refused() {
    let read = |line: usize, fault: Fault| Err(EditError::Read(ProjectError { line, fault }));
    for (text, end) in [
        (POCKET.to_string(), "\n"),
        (POCKET.replace('\n', "\r\n"), "\r\n"),
    ] {
        let feed = |value: &str| set(&text, 8, Spot::Field("feed"), value);
        assert_eq!(feed("fast"), read(20, Fault::Value("feed")));
        assert_eq!(feed(""), read(20, Fault::Value("feed")));
        assert_eq!(feed("5)"), read(20, Fault::Bracket));
        assert_eq!(feed("5, rapid=2"), Err(EditError::NotOneValue));
        // A comment would hide the rest of the line, bracket and all.
        assert_eq!(feed("5 # slow"), read(19, Fault::Bracket));
        assert_eq!(
            set(&text, 8, Spot::Field("direction"), "climb # up"),
            Err(EditError::NotOneValue)
        );
        assert_eq!(feed(" 5"), Err(EditError::NotOneValue));
        assert_eq!(feed("5 "), Err(EditError::NotOneValue));
        assert_eq!(feed(&format!("5{end}")), Err(EditError::NotOneValue));
        assert_eq!(feed(&format!("5{end}40 40")), Err(EditError::NotOneValue));
        assert_eq!(set(&text, 6, Spot::Row(0), ""), Err(EditError::NotOneValue));
        assert_eq!(
            set(&text, 6, Spot::Row(0), "20 20, 30 20"),
            Err(EditError::NotOneValue)
        );
        assert_eq!(set(&text, 6, Spot::Row(4), "1 1"), Err(EditError::NoSpot));
        assert_eq!(
            set(&text, 8, Spot::Field("on"), "1"),
            Err(EditError::NoSpot)
        );
        assert_eq!(set(&text, 8, Spot::Value, "1"), Err(EditError::NoSpot));
        assert_eq!(set(&text, 5, Spot::Kind, "Loop"), Err(EditError::NoSpot));
        assert_eq!(
            set(&text, 9, Spot::Kind, "Face"),
            Err(EditError::NoStatement(9))
        );
        assert_eq!(
            set(&text, 7, Spot::Field("loop"), "Brim"),
            read(
                17,
                Fault::NoSuch {
                    what: "curve",
                    name: "Brim".to_string()
                }
            )
        );
        assert_eq!(
            set(&text, 0, Spot::Value, "inch"),
            read(2, Fault::NotRead("inch".to_string()))
        );
        // A kind word and a value with no bracket are set like any other.
        let ball = set(&text, 3, Spot::Kind, "Ballmill").expect("set");
        assert_eq!(ball, text.replace("Endmill", "Ballmill"));
        let other = set(&text, 1, Spot::Value, "\"other.machine\"").expect("set");
        assert_eq!(other, text.replace("mill.machine", "other.machine"));
    }
    // A text that does not read may be mended.
    let broken = POCKET.replace("feed=800", "feed=fast");
    assert_eq!(
        set(&broken, 8, Spot::Field("feed"), "800").as_deref(),
        Ok(POCKET)
    );
    assert!(matches!(
        set("units mm\nrun Face(", 0, Spot::Value, "mm"),
        Err(EditError::Read(_))
    ));
}

/// A text's lines, each with its line end, in order.
fn sorted_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    lines.sort_unstable();
    lines
}

#[test]
fn a_statement_moved_before_itself_gives_the_text_back() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        for at in 0..project.statements.len() {
            assert_eq!(
                move_before(&text, at, Some(at)).as_deref(),
                Ok(text.as_str())
            );
        }
        // The last statement, with nothing under it, is at the end.
        let last = project.statements.len() - 1;
        assert_eq!(move_before(&text, last, None).as_deref(), Ok(text.as_str()));
    }
}

#[test]
fn a_run_moved_before_another_is_cut_before_it() {
    for text in [faced(), faced().replace('\n', "\r\n")] {
        let project = Project::read(&text).expect("read");
        let face = project.statement(Line::Run, 0).expect("a run");
        let pocket = project.statement(Line::Run, 1).expect("a run");
        let out = move_before(&text, pocket, Some(face)).expect("moved");
        let moved = Project::read(&out).expect("read");
        assert_eq!(moved.runs[0].cut, project.runs[1].cut);
        assert_eq!(moved.runs[1].cut, project.runs[0].cut);
        assert_eq!(moved.surfaces, project.surfaces);
        assert_eq!(sorted_lines(&out), sorted_lines(&text));
        // The runs stand on neighbouring lines, so moving the face back
        // above the pocket is the text there was.
        assert_eq!(move_before(&out, pocket, Some(face)), Ok(text.clone()));
        // So is moving the pocket to the end.
        let ended = move_before(&out, face, None).expect("moved");
        assert_eq!(ended, text);
    }
}

#[test]
fn any_statement_moved_anywhere_is_the_same_lines_in_another_order() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        let count = project.statements.len();
        let ends = text.ends_with('\n');
        for at in 0..count {
            for before in (0..count).map(Some).chain([None]) {
                let out = move_before(&text, at, before).expect("moved");
                let moved = Project::read(&out).expect("read");
                assert_eq!(out.len(), text.len());
                assert_eq!(out.ends_with('\n'), ends);
                assert_eq!(out.matches("\r\n").count(), text.matches("\r\n").count());
                let mut was: Vec<&str> = text.lines().collect();
                let mut is: Vec<&str> = out.lines().collect();
                was.sort_unstable();
                is.sort_unstable();
                assert_eq!(is, was);
                // What is declared is the same, whatever the order.
                assert_eq!(moved.stock, project.stock);
                assert_eq!(moved.runs.len(), project.runs.len());
                // The statement stands just above the one it was moved
                // before, with the lines it had.
                let now = match before {
                    Some(b) if b > at => b - 1,
                    Some(b) => b,
                    None => count - 1,
                };
                let (old, new) = (&project.statements[at], &moved.statements[now]);
                assert_eq!((new.line, &new.name), (old.line, &old.name));
                assert_eq!(new.last - new.first, old.last - old.first);
            }
        }
    }
    assert_eq!(move_before(POCKET, 9, None), Err(EditError::NoStatement(9)));
    assert_eq!(
        move_before(POCKET, 0, Some(9)),
        Err(EditError::NoStatement(9))
    );
}

#[test]
fn frames_and_curves_are_what_the_surfaces_were_made_from() {
    let project = Project::read(POCKET).expect("read");
    assert_eq!(
        project.frames,
        vec![Frame {
            name: "Deep".to_string(),
            origin: P3::new(0.0, 0.0, -5.0),
            normal: V3::Z,
            u: V3::X,
        }]
    );
    assert_eq!(project.frames[0].v(), V3::Y);
    assert_eq!(
        project.curves,
        vec![Curve {
            name: "Rim".to_string(),
            frame: 0,
            corners: vec![[20.0, 20.0], [80.0, 20.0], [80.0, 80.0], [20.0, 80.0]],
        }]
    );
    for text in texts() {
        let project = Project::read(&text).expect("read");
        assert!(!project.surfaces.is_empty());
        for surface in &project.surfaces {
            let curve = &project.curves[surface.curve];
            let frame = &project.frames[curve.frame];
            assert!((frame.normal.length() - 1.0).abs() < 1e-12);
            assert!((frame.u.length() - 1.0).abs() < 1e-12);
            assert!(frame.normal.dot(frame.u).abs() < 1e-12);
            assert_eq!(surface.region.axis(), frame.normal);
            for corner in &curve.corners {
                assert_eq!(frame.at(*corner), surface.region.at(*corner, 0.0));
            }
        }
    }
}

#[test]
fn a_statement_knows_which_of_its_kind_it_declares() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        for (at, placed) in project.statements.iter().enumerate() {
            assert_eq!(project.statement(placed.line, placed.index), Some(at));
            let name = match placed.line {
                Line::Tool => Some(&project.tools[placed.index].name),
                Line::Setup => Some(&project.setups[placed.index].name),
                Line::Frame => Some(&project.frames[placed.index].name),
                Line::Curve => Some(&project.curves[placed.index].name),
                Line::Surface => Some(&project.surfaces[placed.index].name),
                Line::Units | Line::Machine | Line::Stock => {
                    assert_eq!(placed.index, 0);
                    None
                }
                Line::Run => {
                    assert_eq!(project.runs[placed.index].line, placed.first);
                    None
                }
            };
            assert_eq!(name, placed.name.as_ref());
        }
        for run in 0..project.runs.len() {
            assert!(project.statement(Line::Run, run).is_some());
        }
        assert_eq!(project.statement(Line::Run, project.runs.len()), None);
    }
}
