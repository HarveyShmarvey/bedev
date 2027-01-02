mod air;
mod approach;
mod arcs;
mod bounded;
mod compare;
mod drilled;
mod edges;
mod edits;
mod facts;
mod fixtures;
mod foot;
mod gouged;
mod header;
mod holes;
mod islands;
mod leaves;
mod orbit;
mod passes;
mod round;
mod ruled;
mod setups;
mod sheet;
mod sound;
mod standing;
mod timed;
mod under;
mod units;
mod versions;
mod warned;
mod wear;

use super::*;
use bedev_machine::{Carried, Joint, Words};
use bedev_math::V3;
use bedev_ops::{Entry, OpsError};
use bedev_surface::ToolSide;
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

run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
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
            speed_decimals: None,
            feed_decimals: None,
            writes: Vec::new(),
            rapid: "G00".to_string(),
            feed: "G01".to_string(),
            feed_rate: "F".to_string(),
            offsets: lines(&["G54", "G55"]),
            start: lines(&["%"]),
            ready: lines(&["T{tool} M06", "{offset}", "S{speed} M03"]),
            coolant: lines(&["M08"]),
            setup_change: Vec::new(),
            stop: lines(&["M05"]),
            end: lines(&["M30"]),
            end_at: Vec::new(),
            orbit_at: Vec::new(),
            brakes: Vec::new(),
            arcs: None,
            turning: None,
            rapid_rates: Vec::new(),
            rapid_accelerations: Vec::new(),
            tool_change_time: None,
            comment: None,
            dwell: None,
            cycles: None,
            wear: None,
        },
        fingerprint: None,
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
            sits: P3::new(1.0, 2.0, 3.0),
            turned: None,
            restate: Restate::default(),
            header: true,
            skips_air: false,
            trims_air: false,
            approach: None,
            fixtures: Vec::new(),
        }]
    );
    // Directions of any length are a frame of unit ones.
    let floor = &project.surfaces[0];
    assert_eq!(floor.name, "Floor");
    let region = floor.region().expect("a region");
    assert_eq!(floor.kind.word(), "Region");
    assert_eq!(region.axis(), V3::Z);
    assert_eq!(region.at([20.0, 80.0], 0.0), P3::new(20.0, 80.0, -5.0));
    assert_eq!(region.outline().len(), 4);
    assert_eq!(
        project.runs,
        vec![Run {
            line: 19,
            setup: 0,
            tool: 0,
            cut: Cut::Pocket {
                floor: 0,
                stepover: 4.0,
                direction: Direction::Climb,
                chord: None,
                entry: Entry::Plunge,
                leave_wall: None,
            },
            how: Pass {
                feed: 800.0,
                plunge: 300.0,
                lift: 5.0,
                stepdown: 5.0,
                leave: None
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
        .replace(" direction=climb, entry=plunge,", "");
    let project = Project::read(&text).expect("read");
    let axis = project.surfaces[0].axis();
    assert!((axis - V3::new(0.0, -0.5, 3.0_f64.sqrt() / 2.0)).length() < 1e-9);
    assert!((axis.length() - 1.0).abs() < 1e-12);
    assert_eq!(
        project.runs[0].cut,
        Cut::Face {
            on: 0,
            stepover: 4.0
        }
    );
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
    // A bare word names a holder the project declares, and it declares
    // none. A quote left open is no name of either sort.
    assert_eq!(
        fault("holder=\"slim nose\"", "holder=slim"),
        Some((
            6,
            Fault::NoSuch {
                what: "holder",
                name: "slim".to_string()
            }
        ))
    );
    assert_eq!(
        fault("holder=\"slim nose\"", "holder=\"slim"),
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
        Some((19, Fault::Kind { what: "run", .. }))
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
    not_read("stock Box", "stock Profile", 5, "Profile");
    not_read("T5 Endmill", "T5 FormTool", 6, "FormTool");
    not_read("Rim Loop", "Rim Spline", 11, "Spline");
    not_read("Floor Region", "Floor Revolve", 17, "Revolve");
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
    let again = faced + "run Face(setup=Top, tool=T5, on=Deck, stepover=6.0, stepdown=2, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)\n";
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
run Face(setup=Top, tool=T5, on=Deck, stepover=6.0, stepdown=2,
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
  run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)   # the last";

/// Every case's text, each also with the other line end, and the texts
/// above: each as a change writes it, its old words written as the
/// words that took their place.
pub(crate) fn texts() -> Vec<String> {
    let cases = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let mut found: Vec<String> = std::fs::read_dir(cases)
        .expect("the cases")
        .map(|entry| entry.expect("a case").path())
        .filter(|path| path.extension().is_some_and(|e| e == "part"))
        .map(|path| std::fs::read_to_string(path).expect("a case's text"))
        .collect();
    assert!(found.len() >= 5);
    found.sort();
    found.extend([
        POCKET.to_string(),
        faced(),
        ODD.to_string(),
        WALLS.to_string(),
        standing(LEANING, "outside"),
        setups::FLIPPED.to_string(),
        round::DISC.to_string(),
        round::leaning(),
        units::INCH.to_string(),
        units::DRESSED.to_string(),
        arcs::rounded(LEANING),
        drilled::DRILLED.to_string(),
        drilled::leaning(),
        holes::HOLES.to_string(),
        edges::BOSS.to_string(),
        edges::rounded(),
        bounded::BOSSED.to_string(),
        under::GROOVED.to_string(),
        foot::FOOTED.to_string(),
        ruled::CUP.to_string(),
        fixtures::jawed(),
    ]);
    let unix = found.iter().map(|t| t.replace("\r\n", "\n"));
    let unix: Vec<String> = unix.map(|t| crate::read::modern(&t).into_owned()).collect();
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
                    ("entry", "plunge"),
                    ("stepdown", "5"),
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
            // What is ground into a tool that cuts with its form is held
            // to the rest of it: one of its sizes alone may not change.
            let ground = |k: &Value| matches!(k.text.as_str(), "ChamferMill" | "CornerRounder");
            if placed.kind.as_ref().is_some_and(ground) {
                continue;
            }
            for (spot, value) in spots(placed) {
                let Ok(old) = value.text.parse::<f64>() else {
                    continue;
                };
                let new = format!("{}", old + 0.25);
                // Surfaces that share a round at the foot of walls have one
                // loop on one plane: either alone may not change.
                // A count is a whole number, and a quarter more is none.
                let count = |fault: &Fault| matches!(fault, Fault::Value("spring" | "flute_count"));
                let broken = |fault: &Fault| {
                    matches!(fault, Fault::Extrude(bedev_surface::ExtrudeError::Break))
                };
                let out = match set(&text, at, spot, &new) {
                    Err(EditError::Read(e)) if matches!(e.fault, Fault::Foot { .. }) => continue,
                    Err(EditError::Read(e)) if count(&e.fault) => continue,
                    // A round as high as its walls may not be larger.
                    Err(EditError::Read(e)) if broken(&e.fault) => continue,
                    out => out.expect("set"),
                };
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
        // What is written is in the text's unit, and what is read from
        // it is millimetres.
        let per = project.units.mm();
        let run = project.statement(Line::Run, 0).expect("a run");
        let out = set(&text, run, Spot::Field("feed"), "912.5").expect("set");
        let mut read = Project::read(&out).expect("read");
        assert_eq!(read.runs[0].how.feed, 912.5 * per);
        read.runs[0].how.feed = project.runs[0].how.feed;
        assert_eq!(read.runs, project.runs);
        assert_eq!(read.surfaces, project.surfaces);
        let frame = project.statement(Line::Frame, 0).expect("a frame");
        let out = set(&text, frame, Spot::Field("origin"), "0 0 -7").expect("set");
        let read = Project::read(&out).expect("read");
        assert_eq!(read.frames[0].origin, P3::new(0.0, 0.0, -7.0 * per));
        assert_eq!(read.curves, project.curves);
        // A corner an arc ends on stays as far from the arc's centre
        // as the arc's other end, and a circle has no row.
        if project.curves[0].edges.iter().any(|e| *e != Edge::Line) {
            continue;
        }
        let curve = project.statement(Line::Curve, 0).expect("a curve");
        // A corner moved a little, so that the loop turns as it did.
        let written = &project.statements[curve].rows[1].text;
        let mut written = written.split_whitespace().map(|n| n.parse::<f64>());
        let (Some(Ok(u)), Some(Ok(v))) = (written.next(), written.next()) else {
            panic!("a corner is two numbers");
        };
        let (u, v) = (u + 0.5 / per, v + 0.25 / per);
        let moved = format!("{u} {v}");
        let out = set(&text, curve, Spot::Row(1), &moved).expect("set");
        let read = Project::read(&out).expect("read");
        assert_eq!(read.curves[0].corners[1], [u * per, v * per]);
        assert_eq!(read.curves[0].corners[0], project.curves[0].corners[0]);
        assert_eq!(read.curves[0].corners[2..], project.curves[0].corners[2..]);
        assert_ne!(read.surfaces[0], project.surfaces[0]);
        assert_eq!(read.surfaces[1..], project.surfaces[1..]);
        assert_eq!(read.runs, project.runs);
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
        assert_eq!(feed("5 # slow"), read(19, Fault::Open { by: None }));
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
            set(&text, 0, Spot::Value, "yard"),
            read(2, Fault::Written("units mm or units inch"))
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
            edges: vec![Edge::Line; 4],
            thread: None,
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
            // A frame that leans is square to its two directions to the
            // last place, and so is the axis made from them.
            assert!(surface.axis().dot(frame.normal) > 1.0 - 1e-12);
            for corner in &curve.corners {
                let at = match &surface.kind {
                    SurfaceKind::Region(region) => region.at(*corner, 0.0),
                    SurfaceKind::Extrude(walls) => walls.at(*corner, 0.0),
                    SurfaceKind::Ruled(walls) => walls.at(*corner, 0.0),
                };
                assert_eq!(frame.at(*corner), at);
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
                Line::Holder => Some(&project.holders[placed.index].name),
                Line::Tool => Some(&project.tools[placed.index].name),
                Line::Setup => Some(&project.setups[placed.index].name),
                Line::Fixture => project.fixture(placed.index).map(|(_, f)| &f.name),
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

/// A pocket cleared to within half a millimetre of its walls, and the
/// walls then cut with the tool's flank.
const WALLS: &str = "\
units mm
machine \"tilting_mill.machine\"

stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)

setup Top(offset=G54, sits=100 170 -220)

frame Deep(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Rough Loop(frame=Deep
    10.5 10.5
    49.5 10.5
    49.5 49.5
    10.5 49.5
)
curve Rim Loop(frame=Deep
    10 10
    50 10
    50 50
    10 50
)
surface Floor Region(loop=Rough)
surface Wall Extrude(loop=Rim, low=0, high=5, side=inside)

run Pocket(setup=Top, tool=T1, floor=Floor, stepover=4.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Side(setup=Top, tool=T1, walls=Wall, direction=conventional,
         stepdown=5, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
";

/// A frame that lies flat, 12 below the top of a block.
const FLAT: &str = "frame Base(origin=0 0 -12, normal=0 0 1, u=1 0 0)";

/// A frame through the same point that leans 30 degrees toward the
/// block's side, so that a corner of the block stands over it.
const LEANING: &str = "frame Base(origin=0 0 -12, normal=0 -1 1.7320508076, u=1 0 0)";

/// One pass round the walls of a loop drawn in a frame, through a block
/// nothing has been cut from, with the tool on one side of them.
fn standing(frame: &str, side: &str) -> String {
    let chord = match side {
        "outside" => " chord=0.01,",
        _ => "",
    };
    format!(
        "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=100 170 -220)
{frame}
curve Rim Loop(frame=Base
    15 4
    45 4
    45 20
    15 20
)
surface Wall Extrude(loop=Rim, low=0, high=12, side={side})
run Side(setup=Top, tool=T1, walls=Wall, direction=climb,{chord}
         stepdown=20, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
"
    )
}

/// The mill with a table that turns, which the cases are written for.
fn tilting_mill() -> Machine {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bedev-oracle/cases/tilting_mill.machine"
    );
    machine(&std::fs::read_to_string(file).expect("the machine's file")).expect("a machine")
}

#[test]
fn walls_and_the_pass_round_them_are_read_into_what_they_say() {
    let project = Project::read(WALLS).expect("read");
    let wall = &project.surfaces[1];
    assert_eq!((wall.name.as_str(), wall.curve), ("Wall", 1));
    assert_eq!(wall.kind.word(), "Extrude");
    assert!(wall.region().is_none());
    let walls = wall.extrude().expect("walls");
    assert_eq!((walls.low(), walls.high()), (0.0, 5.0));
    assert_eq!(walls.tool_side(), ToolSide::Inside);
    assert_eq!(walls.axis(), V3::Z);
    assert_eq!(walls.at([10.0, 50.0], 5.0), P3::new(10.0, 50.0, 0.0));
    assert_eq!(
        project.runs[1],
        Run {
            line: 27,
            setup: 0,
            tool: 0,
            cut: Cut::Side {
                walls: 1,
                direction: Direction::Conventional,
                chord: None,
                lead: None,
                stepover: None,
                width: None,
                spring: None,
                entry: None,
                leave_floor: None,
                wear: false,
            },
            how: Pass {
                feed: 600.0,
                plunge: 300.0,
                lift: 5.0,
                stepdown: 5.0,
                leave: None
            },
            spindle: 3000.0,
            coolant: true,
        }
    );
    let cut = &project.runs[1].cut;
    assert_eq!(
        (cut.word(), cut.surface(), cut.cuts()),
        ("Side", Some(1), &["Extrude", "Ruled"][..])
    );
    let cut = &project.runs[0].cut;
    assert_eq!(
        (cut.word(), cut.surface(), cut.cuts()),
        ("Pocket", Some(0), &["Region"][..])
    );
    // The tool outside the walls, and the chords it goes round them on.
    let outside = Project::read(&standing(FLAT, "outside")).expect("read");
    let walls = outside.surfaces[0].extrude().expect("walls");
    assert_eq!(walls.tool_side(), ToolSide::Outside);
    assert_eq!(
        outside.runs[0].cut,
        Cut::Side {
            walls: 0,
            direction: Direction::Climb,
            chord: Some(0.01),
            lead: None,
            stepover: None,
            width: None,
            spring: None,
            entry: None,
            leave_floor: None,
            wear: false,
        }
    );
}

#[test]
fn walls_and_a_pass_that_are_not_written_right_are_refused_with_their_line() {
    let fault = |from: &str, to: &str| {
        assert!(WALLS.contains(from), "{from}");
        Project::read(&WALLS.replacen(from, to, 1))
            .err()
            .map(|e| (e.line, e.fault))
    };
    assert_eq!(fault("low=0, ", ""), Some((23, Fault::Missing("low"))));
    assert_eq!(fault("high=5, ", ""), Some((23, Fault::Missing("high"))));
    assert_eq!(
        fault(", side=inside", ""),
        Some((23, Fault::Missing("side")))
    );
    assert_eq!(
        fault("side=inside", "side=left"),
        Some((23, Fault::Value("side")))
    );
    assert_eq!(
        fault("high=5", "high=tall"),
        Some((23, Fault::Value("high")))
    );
    assert_eq!(
        fault("low=0", "low=5"),
        Some((23, Fault::Extrude(ExtrudeError::Heights)))
    );
    assert_eq!(
        fault(
            "    50 10\n    50 50\n    10 50\n)\nsurface Floor",
            ")\nsurface Floor"
        ),
        Some((20, Fault::Extrude(ExtrudeError::TooFewPoints)))
    );
    assert_eq!(
        fault(
            "surface Floor Region(loop=Rough)",
            "surface Floor Region(loop=Rough, low=0)"
        ),
        Some((22, Fault::Field("low".to_string())))
    );
    // A run cuts one kind of surface, and says which on the line that
    // names another.
    let wrong = |run, cuts: &'static [&'static str], surface: &str, kind| {
        Fault::WrongKind(WrongKind {
            run,
            cuts,
            surface: surface.to_string(),
            kind,
        })
    };
    assert_eq!(
        fault("floor=Floor", "floor=Wall"),
        Some((25, wrong("Pocket", &["Region"], "Wall", "Extrude")))
    );
    assert_eq!(
        fault("walls=Wall", "walls=Floor"),
        Some((27, wrong("Side", &["Extrude", "Ruled"], "Floor", "Region")))
    );
    assert_eq!(
        fault(
            "run Side(setup=Top, tool=T1, walls=Wall, direction=conventional,",
            "run Face(setup=Top, tool=T1, stepover=4.0,\n on=Wall,"
        ),
        Some((28, wrong("Face", &["Region"], "Wall", "Extrude")))
    );
    assert_eq!(
        ProjectError {
            line: 27,
            fault: wrong("Side", &["Extrude", "Ruled"], "Floor", "Region")
        }
        .to_string(),
        "line 27: a `Side` run cuts a surface that is `Extrude` or `Ruled`, and `Floor` is `Region`"
    );
    // A pass has its own fields and no others.
    assert_eq!(
        fault("walls=Wall", "on=Wall"),
        Some((27, Fault::Missing("walls")))
    );
    assert_eq!(
        fault("walls=Wall,", "walls=Wall, peck=4.0,"),
        Some((27, Fault::Field("peck".to_string())))
    );
    assert_eq!(
        fault(" direction=conventional,", ""),
        Some((27, Fault::Missing("direction")))
    );
    // A chord tolerance is stated when the tool goes round corners, and
    // only then.
    assert_eq!(
        fault("feed=600,", "feed=600, chord=0.01,"),
        Some((28, Fault::NoCorner))
    );
    assert_eq!(
        fault("side=inside", "side=outside"),
        Some((27, Fault::Missing("chord")))
    );
    assert_eq!(
        Project::read(&standing(FLAT, "outside").replace("chord=0.01", "chord=fine"))
            .err()
            .map(|e| (e.line, e.fault)),
        Some((14, Fault::Value("chord")))
    );
}

#[test]
fn a_pass_round_walls_is_planned_checked_and_written_as_a_program_that_reads_back() {
    let mill = tilting_mill();
    let mut texts = vec![WALLS.to_string()];
    for frame in [FLAT, LEANING] {
        for side in ["inside", "outside"] {
            texts.push(standing(frame, side));
        }
    }
    for text in texts {
        let project = Project::read(&text).expect("read");
        let planned = project.plan().expect("planned");
        assert_eq!(planned.len(), project.runs.len());
        let found = project.check(&planned, 0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}\n{text}");

        // The pass stands along the frame's normal, with its tip at the
        // walls' low end, and takes material.
        let last = project.runs.len() - 1;
        let surface = &project.surfaces[project.runs[last].cut.surface().expect("a surface")];
        let walls = surface.extrude().expect("walls");
        let path = &planned[last].path;
        assert!(path.steps.iter().all(|s| s.pose.axis == walls.axis()));
        let cuts: Vec<_> = path
            .steps
            .iter()
            .filter(|s| s.motion != bedev_path::Motion::Reposition)
            .collect();
        assert!(cuts.len() >= 5, "{}", cuts.len());
        for cut in &cuts {
            assert!((walls.locate(cut.pose.tip).1 - walls.low()).abs() < 1e-9);
        }
        let before = match last {
            0 => project.stock().expect("stock"),
            n => planned[n - 1].after.clone(),
        };
        // Just above the tool's end and just inside its edge, four ways
        // round each place it cuts to.
        let frame = &project.frames[project.curves[surface.curve].frame];
        let beside: Vec<P3> = cuts
            .iter()
            .flat_map(|cut| {
                let up = cut.pose.tip + walls.axis() * 0.5;
                let (u, v) = (frame.u * 4.9, frame.v() * 4.9);
                [up + u, up + u * -1.0, up + v, up + v * -1.0]
            })
            .collect();
        assert!(beside.iter().any(|p| before.material_at(*p)), "{text}");
        assert!(
            !beside.iter().any(|p| planned[last].after.material_at(*p)),
            "{text}"
        );

        // The program has a section for each run, and read back it puts
        // the tool where the paths do.
        let (program, wrote) = project.program_lines(&mill, &planned).expect("written");
        assert_eq!(wrote.len(), project.runs.len());
        let sections = bedev_machine::read(&mill, &program).expect("read back");
        assert_eq!(sections.len(), planned.len());
        for (section, cut) in sections.iter().zip(&planned) {
            assert_eq!(section.moves.len(), cut.path.steps.len());
            for (m, s) in section.moves.iter().zip(&cut.path.steps) {
                let pose = mill.pose(&m.values, project.setups[0].sits);
                assert!((pose.tip - s.pose.tip).length() < 2e-3, "{text}");
                assert!((pose.axis - s.pose.axis).length() < 1e-5, "{text}");
            }
        }
        // The same text gives the same program.
        let again = Project::read(&text).expect("read");
        let replanned = again.plan().expect("planned");
        assert_eq!(again.program(&mill, &replanned).as_ref(), Ok(&program));
    }
    // The leaning frame really leans, and the table turns to it.
    let leaning = Project::read(&standing(LEANING, "inside")).expect("read");
    let axis = leaning.surfaces[0].axis();
    assert!((axis - V3::new(0.0, -0.5, 3.0_f64.sqrt() / 2.0)).length() < 1e-9);
    let planned = leaning.plan().expect("planned");
    let program = leaning.program(&mill, &planned).expect("written");
    assert!(program.contains(" A-30.000"), "{program}");
}

#[test]
fn a_run_pointed_at_a_surface_it_does_not_cut_is_not_planned() {
    // A project put together by hand, which no text reads into.
    let mut project = Project::read(WALLS).expect("read");
    project.runs[1].cut = Cut::Side {
        walls: 0,
        direction: Direction::Climb,
        chord: None,
        lead: None,
        stepover: None,
        width: None,
        spring: None,
        entry: None,
        leave_floor: None,
        wear: false,
    };
    assert_eq!(
        project.plan().err(),
        Some(PlanError {
            line: 27,
            why: Why::WrongKind(WrongKind {
                run: "Side",
                cuts: &["Extrude", "Ruled"],
                surface: "Floor".to_string(),
                kind: "Region",
            })
        })
    );
    let mut project = Project::read(WALLS).expect("read");
    project.runs[0].cut = Cut::Face {
        on: 1,
        stepover: 4.0,
    };
    assert!(matches!(
        project.plan().err(),
        Some(PlanError {
            line: 25,
            why: Why::WrongKind(_)
        })
    ));
}

#[test]
fn the_finished_part_keeps_nothing_on_the_tools_side_of_a_region_or_of_walls() {
    let project = Project::read(WALLS).expect("read");
    let at = |x, y, z| project.finished(P3::new(x, y, z));
    // In the pocket, 2 above its floor and far from its walls.
    assert!((at(30.0, 30.0, -3.0) - 2.0).abs() < 1e-12);
    // Between the rough loop and the walls, 0.2 off the walls: the walls
    // take what the floor's region leaves.
    assert!((at(10.2, 30.0, -3.0) - 0.2).abs() < 1e-12);
    // Behind the walls, 3 under the block's top.
    assert!((at(5.0, 30.0, -3.0) + 3.0).abs() < 1e-12);
    // Under the floor.
    assert!((at(30.0, 30.0, -7.0) + 2.0).abs() < 1e-12);
    // Under the strip between the rough loop and the walls, where only
    // the walls' low end is above.
    assert!((at(10.2, 30.0, -5.5) + 0.5).abs() < 1e-12);
    // Over the pocket, 9 above its floor.
    assert!((at(30.0, 30.0, 4.0) - 9.0).abs() < 1e-12);
    // Over the block beside the pocket, 4 above its top.
    assert!((at(5.0, 30.0, 4.0) - 4.0).abs() < 1e-12);

    // A boss: everything outside the loop goes, between the two heights
    // and no lower.
    let boss = Project::read(&standing(FLAT, "outside")).expect("read");
    let at = |x, y, z| boss.finished(P3::new(x, y, z));
    // In the boss, 2 from its nearest wall and 5 under the block's top.
    assert!((at(30.0, 6.0, -5.0) + 2.0).abs() < 1e-12);
    // Outside the walls, 1 off them and well above their low end.
    assert!((at(30.0, 3.0, -5.0) - 1.0).abs() < 1e-12);
    // Outside the walls and 3 under their low end.
    assert!((at(30.0, 3.0, -15.0) + 3.0).abs() < 1e-12);
}

#[test]
fn checking_from_what_was_kept_finds_what_checking_from_nothing_finds() {
    // The walls' project with its floor 1 mm higher, so that both runs
    // cut into the part and have something to find.
    let project = Project::read(WALLS).expect("read");
    let planned = project.plan().expect("planned");
    let shallow = Project::read(&WALLS.replace("origin=0 0 -5", "origin=0 0 -4")).expect("read");
    for (project, finds) in [(&project, false), (&shallow, true)] {
        let whole = project.check(&planned, 0.01).expect("checked");
        assert_eq!(whole.len(), 2);
        assert_eq!(whole.iter().all(|f| !f.is_empty()), finds, "{whole:?}");
        for kept in 0..=2 {
            let from = project
                .check_from(&planned, whole[..kept].to_vec(), 0.01)
                .expect("checked");
            assert_eq!(from, whole, "{kept} kept");
        }
        // What is kept is kept as it is given, and no more of it than
        // there are runs.
        let marked = vec![
            vec![Finding::Grew {
                at: P3::new(1.0, 2.0, 3.0)
            }];
            3
        ];
        let from = project
            .check_from(&planned, marked.clone(), 0.01)
            .expect("checked");
        assert_eq!(from, marked[..2]);
        let from = project
            .check_from(&planned, marked[..1].to_vec(), 0.01)
            .expect("checked");
        assert_eq!((&from[0], &from[1]), (&marked[0], &whole[1]));
        // Fewer paths than runs are checked as far as they go.
        let from = project
            .check_from(&planned[..1], Vec::new(), 0.01)
            .expect("checked");
        assert_eq!(from, whole[..1]);
    }
}

#[test]
fn a_line_begins_with_its_kinds_word() {
    assert_eq!(Line::ALL.len(), Line::Run as usize + 1);
    for (at, line) in Line::ALL.into_iter().enumerate() {
        assert_eq!(line as usize, at);
        assert_eq!(Line::of(line.word()), Some(line));
    }
    assert_eq!(Line::of("feed"), None);
    for text in texts() {
        let project = Project::read(&text).expect("read");
        let lines: Vec<&str> = text.lines().collect();
        for placed in &project.statements {
            let first = lines[placed.first - 1].trim_start();
            assert!(first.starts_with(placed.line.word()), "{first}");
        }
    }
}

#[test]
fn a_stepdown_stock_to_leave_and_a_chord_are_read_where_they_belong_and_refused_elsewhere() {
    // Every run has a stepdown, and none has one unless it is written.
    assert_eq!(
        fault("stepdown=5, ", ""),
        Some((19, Fault::Missing("stepdown")))
    );
    assert_eq!(
        fault("stepdown=5", "stepdown=deep"),
        Some((20, Fault::Value("stepdown")))
    );
    for leave in ["leave_floor", "leave_wall"] {
        assert_eq!(
            fault("stepdown=5,", &format!("stepdown=5, {leave}=thin,")),
            Some((20, Fault::Value(leave)))
        );
    }
    // A pocket says what it leaves on its floor and on its walls apart,
    // and either without the other.
    let rough = POCKET.replace("stepdown=5,", "stepdown=2.5, leave_floor=0.5,");
    let run = &Project::read(&rough).expect("read").runs[0];
    assert_eq!((run.how.stepdown, run.how.leave), (2.5, Some(0.5)));
    assert!(matches!(
        run.cut,
        Cut::Pocket {
            leave_wall: None,
            ..
        }
    ));
    let rough = POCKET.replace("stepdown=5,", "stepdown=5, leave_wall=0.3,");
    let run = &Project::read(&rough).expect("read").runs[0];
    assert_eq!(run.how.leave, None);
    assert!(matches!(run.cut, Cut::Pocket { leave_wall: Some(w), .. } if w == 0.3));
    // Said under its old word and a new one, it is said twice.
    assert_eq!(
        fault("stepdown=5,", "stepdown=5, leave_floor=0.5, leave=0.5,"),
        Some((20, Fault::Twice("leave_floor".to_string())))
    );
    for kind in ["Face", "Side"] {
        let text = match kind {
            "Face" => WALLS.replace(
                "run Side(setup=Top, tool=T1, walls=Wall, direction=conventional,",
                "run Face(setup=Top, tool=T1, on=Floor, stepover=4.0,",
            ),
            _ => WALLS.to_string(),
        };
        let fault = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            Project::read(&text.replacen(from, to, 1))
                .err()
                .map(|e| (e.line, e.fault))
        };
        assert_eq!(fault("feed=600", "feed=600"), None, "{kind}");
        assert_eq!(
            fault("stepdown=5, feed=600", "feed=600"),
            Some((27, Fault::Missing("stepdown"))),
            "{kind}"
        );
        // A face leaves stock on its plane and has no walls, and a pass
        // round walls leaves it on them, and on the floor under them.
        let (leave, other) = match kind {
            "Face" => ("leave_floor", "leave_wall"),
            _ => ("leave_wall", "leave_floor"),
        };
        let with = |said: &str| format!("{said}, feed=600");
        assert_eq!(fault("feed=600", &with(&format!("{leave}=0.25"))), None);
        assert_eq!(
            fault("feed=600", &with(&format!("{leave}="))),
            Some((28, Fault::Value(leave))),
            "{kind}"
        );
        assert_eq!(
            fault("feed=600", &with(&format!("{other}=0.25"))),
            match kind {
                "Face" => Some((28, Fault::Field(other.to_string()))),
                _ => None,
            },
            "{kind}"
        );
    }

    // A pocket whose floor never turns inward goes round no corner.
    assert_eq!(
        fault("stepdown=5,", "stepdown=5, chord=0.01,"),
        Some((20, Fault::NoCorner))
    );
    // One whose floor does needs a chord tolerance.
    let turned = POCKET.replace(
        "    80 80\n    20 80\n",
        "    80 50\n    50 50\n    50 80\n    20 80\n",
    );
    assert_eq!(
        Project::read(&turned).err().map(|e| (e.line, e.fault)),
        Some((21, Fault::Missing("chord")))
    );
    let turned = turned.replace("stepdown=5,", "stepdown=5, chord=0.01,");
    let project = Project::read(&turned).expect("read");
    assert_eq!(
        project.runs[0].cut,
        Cut::Pocket {
            floor: 0,
            stepover: 4.0,
            direction: Direction::Climb,
            chord: Some(0.01),
            entry: Entry::Plunge,
            leave_wall: None,
        }
    );
    let planned = project.plan().expect("planned");
    let found = project.check(&planned, 0.01).expect("checked");
    assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
    assert_eq!(
        Project::read(&turned.replace("chord=0.01", "chord=fine"))
            .err()
            .map(|e| (e.line, e.fault)),
        Some((22, Fault::Value("chord")))
    );
    // A face goes round nothing and has no such field.
    let faced = faced().replace("stepdown=2,", "stepdown=2, chord=0.01,");
    assert_eq!(
        Project::read(&faced).err().map(|e| (e.line, e.fault)),
        Some((27, Fault::Field("chord".to_string())))
    );

    // A tool inside walls that turn inward goes round the corners where
    // they do.
    let turned = WALLS.replace(
        "    50 50\n    10 50\n)\nsurface Floor",
        "    50 30\n    30 30\n    30 50\n    10 50\n)\nsurface Floor",
    );
    assert_ne!(turned, WALLS);
    assert_eq!(
        Project::read(&turned).err().map(|e| (e.line, e.fault)),
        Some((29, Fault::Missing("chord")))
    );
    let turned = turned.replace("feed=600,", "chord=0.01, feed=600,");
    let project = Project::read(&turned).expect("read");
    assert_eq!(
        project.runs[1].cut,
        Cut::Side {
            walls: 1,
            direction: Direction::Conventional,
            chord: Some(0.01),
            lead: None,
            stepover: None,
            width: None,
            spring: None,
            entry: None,
            leave_floor: None,
            wear: false,
        }
    );
    assert_eq!(
        ProjectError {
            line: 28,
            fault: Fault::NoCorner
        }
        .to_string(),
        "line 28: `chord` is given, and nothing in the path is an arc: the tool is inside an outline with straight sides that never turns inward, and comes down no helix"
    );
}

#[test]
fn a_stepdown_or_stock_to_leave_that_is_no_length_is_refused_by_name_when_planned() {
    let refused = |from: &str, to: &str| {
        assert!(POCKET.contains(from), "{from}");
        Project::read(&POCKET.replacen(from, to, 1))
            .expect("read")
            .plan()
            .err()
    };
    let plan = |why| {
        Some(PlanError {
            line: 19,
            why: Why::Plan(why),
        })
    };
    assert_eq!(refused("stepdown=5", "stepdown=5"), None);
    assert_eq!(
        refused("stepdown=5", "stepdown=0"),
        plan(OpsError::Stepdown)
    );
    assert_eq!(
        refused("stepdown=5", "stepdown=-2"),
        plan(OpsError::Stepdown)
    );
    assert_eq!(
        refused("stepdown=5,", "stepdown=5, leave=-0.5,"),
        plan(OpsError::Leave)
    );
    assert_eq!(refused("stepdown=5,", "stepdown=5, leave=0,"), None);
    assert_eq!(
        PlanError {
            line: 19,
            why: Why::Plan(OpsError::Stepdown)
        }
        .to_string(),
        "line 19: the stepdown must be a positive length"
    );
    // Flutes shorter than a level are refused, and shorter than the
    // whole pocket are not.
    let short = POCKET.replace("flute_len=22", "flute_len=3");
    let with = |stepdown: &str| {
        Project::read(&short.replace("stepdown=5", stepdown))
            .expect("read")
            .plan()
    };
    assert!(matches!(
        with("stepdown=5").err(),
        Some(PlanError {
            line: 19,
            why: Why::Plan(OpsError::TooDeep { .. })
        })
    ));
    assert!(with("stepdown=2.5").is_ok());
}

/// A run that leaves half a millimetre in levels of 4 at most, and a
/// second on the same surface that leaves none, through a block nothing
/// has been cut from. The surface is drawn in the frame named `Base`:
/// the whole of its plane that lies in the block for a `Face`, and a
/// loop 30 by 16 for the others.
fn pair(frame: &str, kind: &str) -> String {
    let rim = match (kind, frame == FLAT) {
        ("Face", true) => "0 0\n    60 0\n    60 60\n    0 60",
        ("Face", false) => "0 0\n    60 0\n    60 24\n    0 24",
        _ => "15 4\n    45 4\n    45 20\n    15 20",
    };
    let (surface, run) = match kind {
        "Face" => (
            "Region(loop=Rim)",
            "run Face(setup=Top, tool=T1, on=Cut, stepover=6.0,",
        ),
        "Pocket" => (
            "Region(loop=Rim)",
            "run Pocket(setup=Top, tool=T1, floor=Cut, stepover=4.0, direction=climb, entry=plunge,",
        ),
        "Inside" => (
            "Extrude(loop=Rim, low=0, high=12, side=inside)",
            "run Side(setup=Top, tool=T1, walls=Cut, direction=climb,",
        ),
        _ => (
            "Extrude(loop=Rim, low=0, high=12, side=outside)",
            "run Side(setup=Top, tool=T1, walls=Cut, direction=climb, chord=0.01,",
        ),
    };
    let leave = rough_leaves(kind);
    format!(
        "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=100 170 -220)
{frame}
curve Rim Loop(frame=Base
    {rim}
)
surface Cut {surface}
{run}
    stepdown=4, {leave}=0.5, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
{run}
    stepdown=20, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
"
    )
}

/// The field the rough run of a pair says its stock to leave with: on
/// the floor for a run over one, where a pocket leaves as much on the
/// walls with the same number, and on the walls for a pass round them.
fn rough_leaves(kind: &str) -> &'static str {
    match kind {
        "Face" => "leave_floor",
        "Pocket" => "leave_wall=0.5, leave_floor",
        _ => "leave_wall",
    }
}

#[test]
fn a_rough_run_and_the_finish_after_it_are_planned_checked_and_written_and_read_back() {
    rough_and_finish(FLAT);
}

#[test]
fn a_rough_run_and_the_finish_after_it_go_through_every_stage_in_a_frame_that_leans() {
    rough_and_finish(LEANING);
    let leaning = Project::read(&pair(LEANING, "Pocket")).expect("read");
    assert!(leaning.surfaces[0].axis().z < 0.9, "the frame really leans");
}

/// Takes a rough run and its finish, of every kind of run, drawn in a
/// frame, through every stage.
fn rough_and_finish(frame: &str) {
    let mill = tilting_mill();
    {
        for kind in ["Face", "Pocket", "Inside", "Outside"] {
            let text = pair(frame, kind);
            let project = Project::read(&text).expect("read");
            let (rough, finish) = (&project.runs[0], &project.runs[1]);
            assert_eq!((rough.how.stepdown, rough.how.leave), (4.0, Some(0.5)));
            assert_eq!((finish.how.stepdown, finish.how.leave), (20.0, None));
            // But for what a pocket leaves on its walls, they cut alike.
            let mut cut = rough.cut.clone();
            if let Cut::Pocket { leave_wall, .. } = &mut cut {
                assert_eq!(leave_wall.take(), Some(0.5));
            }
            assert_eq!(cut, finish.cut);
            let planned = project.plan().expect("planned");
            assert_eq!(planned.len(), 2);
            let found = project.check(&planned, 0.01).expect("checked");
            assert!(found.iter().all(|f| f.is_empty()), "{found:?}\n{text}");

            // Where each cut of a path is: across the surface, how high
            // over its plane, and how far from its loop on the tool's
            // side.
            let surface = &project.surfaces[0];
            let axis = surface.axis();
            let cuts = |path: &Path| -> Vec<(f64, f64)> {
                path.steps
                    .iter()
                    .filter(|s| s.motion != bedev_path::Motion::Reposition)
                    .map(|s| {
                        assert_eq!(s.pose.axis, axis);
                        let (uv, h) = match &surface.kind {
                            SurfaceKind::Region(region) => region.locate(s.pose.tip),
                            SurfaceKind::Extrude(walls) => walls.locate(s.pose.tip),
                            SurfaceKind::Ruled(walls) => walls.locate(s.pose.tip),
                        };
                        let (du, dv) = (
                            (15.0 - uv[0]).max(uv[0] - 45.0),
                            (4.0 - uv[1]).max(uv[1] - 20.0),
                        );
                        let out = du.max(0.0).phypot(dv.max(0.0)) + du.max(dv).min(0.0);
                        (h, if kind == "Outside" { out } else { -out })
                    })
                    .collect()
            };
            let lowest = |at: &[(f64, f64)]| at.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
            let nearest = |at: &[(f64, f64)]| at.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
            let (first, second) = (cuts(&planned[0].path), cuts(&planned[1].path));
            // The rough run goes down in more levels than one.
            let mut heights: Vec<f64> = first.iter().map(|c| c.0).collect();
            heights.sort_by(f64::total_cmp);
            heights.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
            assert!(heights.len() > 1, "{kind}: {heights:?}");
            for w in heights.windows(2) {
                assert!(w[1] - w[0] <= 4.0 + 1e-9, "{kind}: {heights:?}");
            }
            // It stops half a millimetre short of the surface, and the
            // finish goes to it.
            match kind {
                "Face" => {
                    assert!((lowest(&first) - 0.5).abs() < 1e-9);
                    assert!(lowest(&second).abs() < 1e-9);
                }
                "Pocket" => {
                    assert!((lowest(&first) - 0.5).abs() < 1e-9);
                    assert!((nearest(&first) - 5.5).abs() < 1e-9);
                    assert!(lowest(&second).abs() < 1e-9);
                    assert!((nearest(&second) - 5.0).abs() < 1e-9);
                }
                _ => {
                    assert!(lowest(&first).abs() < 1e-9, "the tip at the low end");
                    assert!((nearest(&first) - 5.5).abs() < 1e-9);
                    assert!(lowest(&second).abs() < 1e-9);
                    assert!((nearest(&second) - 5.0).abs() < 1e-9);
                }
            }
            // A place in what the rough run left: over the middle of the
            // region, or beside the middle of a wall. It is material
            // until the finish.
            let frame = &project.frames[0];
            let place = match kind {
                "Face" => frame.at([30.0, 10.0]) + axis * 0.25,
                "Pocket" => frame.at([30.0, 12.0]) + axis * 0.25,
                "Inside" => frame.at([30.0, 4.25]) + axis * 3.0,
                _ => frame.at([30.0, 3.75]) + axis * 3.0,
            };
            let blank = project.stock().expect("stock");
            assert!(blank.distance_at(place) < -0.2, "{kind}");
            assert!(planned[0].after.distance_at(place) < -0.2, "{kind}");
            assert!(planned[1].after.distance_at(place) > 0.2, "{kind}");
            // And what the finished part keeps under it still stands.
            let under = match kind {
                "Face" => frame.at([30.0, 10.0]) + axis * -0.25,
                "Pocket" => frame.at([30.0, 12.0]) + axis * -0.25,
                "Inside" => frame.at([30.0, 3.75]) + axis * 3.0,
                _ => frame.at([30.0, 4.25]) + axis * 3.0,
            };
            assert!(planned[1].after.distance_at(under) < -0.2, "{kind}");

            // The program has a section for each run, and read back it
            // puts the tool where the paths do.
            let (program, wrote) = project.program_lines(&mill, &planned).expect("written");
            assert_eq!(wrote.len(), 2);
            let sections = bedev_machine::read(&mill, &program).expect("read back");
            assert_eq!(sections.len(), 2);
            for (section, cut) in sections.iter().zip(&planned) {
                assert_eq!(section.moves.len(), cut.path.steps.len());
                for (m, s) in section.moves.iter().zip(&cut.path.steps) {
                    let pose = mill.pose(&m.values, project.setups[0].sits);
                    assert!((pose.tip - s.pose.tip).length() < 2e-3, "{text}");
                    assert!((pose.axis - s.pose.axis).length() < 1e-5, "{text}");
                }
            }
            let again = Project::read(&text).expect("read");
            let replanned = again.plan().expect("planned");
            assert_eq!(again.program(&mill, &replanned).as_ref(), Ok(&program));
        }
    }
}

#[test]
fn a_stepdown_set_anew_changes_only_its_own_bytes_and_the_runs_from_that_one_on() {
    for kind in ["Face", "Pocket", "Inside", "Outside"] {
        let text = pair(LEANING, kind);
        let project = Project::read(&text).expect("read");
        let leave = rough_leaves(kind).rsplit(' ').next().expect("a field");
        for (run, field, new) in [
            (0, "stepdown", "2.5"),
            (1, "stepdown", "7"),
            (0, leave, "0.25"),
        ] {
            let at = project.statement(Line::Run, run).expect("a run");
            let value = &project.statements[at]
                .fields
                .iter()
                .find(|f| f.name == field)
                .expect("the field")
                .value;
            let out = set(&text, at, Spot::Field(field), new).expect("set");
            let (from, to) = (value.at.start, value.at.end);
            assert_eq!(out[..from], text[..from]);
            assert_eq!(out[from..from + new.len()], *new);
            assert_eq!(out[from + new.len()..], text[to..]);
            let read = Project::read(&out).expect("read");
            let number: f64 = new.parse().expect("a number");
            let mut how = project.runs[run].how;
            match field {
                "stepdown" => how.stepdown = number,
                _ => how.leave = Some(number),
            }
            assert_eq!(read.runs[run].how, how);
            assert_eq!(read.runs[1 - run], project.runs[1 - run]);
            assert_eq!(read.runs[run].cut, project.runs[run].cut);
            // The runs above the one changed are kept, and no other.
            assert_eq!(kept_runs(&project, &read), run);
            assert_eq!(kept_findings(&project, &read), run);
        }
        // The finish has no stock to leave to set.
        let finish = project.statement(Line::Run, 1).expect("a run");
        assert_eq!(
            set(&text, finish, Spot::Field(leave), "0.1"),
            Err(EditError::NoSpot)
        );
        // Either run may be moved, and the text still reads.
        let rough = project.statement(Line::Run, 0).expect("a run");
        let out = move_before(&text, finish, Some(rough)).expect("moved");
        let moved = Project::read(&out).expect("read");
        assert_eq!(moved.runs[0].how, project.runs[1].how);
        assert_eq!(moved.runs[1].how, project.runs[0].how);
        assert_eq!(kept_runs(&project, &moved), 0);
    }
}

#[test]
fn how_a_pocket_is_entered_is_read_with_the_fields_that_entry_has_and_no_others() {
    let entered = |to: &str| {
        Project::read(&POCKET.replace("entry=plunge", to))
            .map(|project| match &project.runs[0].cut {
                Cut::Pocket { entry, chord, .. } => (*entry, *chord),
                other => panic!("{other:?}"),
            })
            .map_err(|e| (e.line, e.fault))
    };
    assert_eq!(entered("entry=plunge"), Ok((Entry::Plunge, None)));
    assert_eq!(
        entered("entry=ramp, ramp=3"),
        Ok((Entry::Ramp { angle: 3.0 }, None))
    );
    let helix = Entry::Helix {
        angle: 2.5,
        diameter: 8.0,
    };
    assert_eq!(
        entered("entry=helix, ramp=2.5, helix=8, chord=0.01"),
        Ok((helix, Some(0.01)))
    );
    // Nothing has a default, and an entry is one of three words.
    assert_eq!(
        Project::read(&POCKET.replace(" entry=plunge,", ""))
            .err()
            .map(|e| (e.line, e.fault)),
        Some((19, Fault::Missing("entry")))
    );
    assert_eq!(entered("entry=spiral"), Err((19, Fault::Value("entry"))));
    // Each entry has its own fields.
    assert_eq!(entered("entry=ramp"), Err((19, Fault::Missing("ramp"))));
    assert_eq!(
        entered("entry=helix, helix=8, chord=0.01"),
        Err((19, Fault::Missing("ramp")))
    );
    assert_eq!(
        entered("entry=helix, ramp=3, chord=0.01"),
        Err((19, Fault::Missing("helix")))
    );
    assert_eq!(
        entered("entry=ramp, ramp=steep"),
        Err((19, Fault::Value("ramp")))
    );
    // And no other entry's.
    let not_with = |field, entry| Fault::NotWith { field, entry };
    assert_eq!(
        entered("entry=plunge, ramp=3"),
        Err((19, not_with("ramp", "plunge")))
    );
    assert_eq!(
        entered("entry=plunge, helix=8"),
        Err((19, not_with("helix", "plunge")))
    );
    assert_eq!(
        entered("entry=ramp, ramp=3, helix=8"),
        Err((19, not_with("helix", "ramp")))
    );
    assert_eq!(
        Project::read(&POCKET.replace("entry=plunge", "entry=plunge, ramp=3"))
            .expect_err("refused")
            .to_string(),
        "line 19: `ramp` is given, and a tool that comes down by `plunge` has none"
    );
    // A helix is written as chords, so it needs the tolerance that a
    // floor whose outline never turns inward otherwise has no use for.
    assert_eq!(
        entered("entry=helix, ramp=3, helix=8"),
        Err((19, Fault::Missing("chord")))
    );
    assert_eq!(
        entered("entry=ramp, ramp=3, chord=0.01"),
        Err((19, Fault::NoCorner))
    );
    // A run that is no pocket has no entry.
    let faced = faced().replace("stepdown=2,", "stepdown=2, entry=plunge,");
    assert_eq!(
        Project::read(&faced).err().map(|e| (e.line, e.fault)),
        Some((27, Fault::Field("entry".to_string())))
    );
    // A pass round walls may say how it comes down, and need not.
    let walled = |entry: &str| {
        let to = format!("stepdown=20,{entry}");
        let text = standing(FLAT, "inside").replace("stepdown=20,", &to);
        Project::read(&text)
            .map(|p| match p.runs[0].cut {
                Cut::Side { entry, .. } => entry,
                _ => panic!("a `Side` run"),
            })
            .map_err(|e| (e.line, e.fault))
    };
    assert_eq!(walled(""), Ok(None));
    assert_eq!(walled(" entry=plunge,"), Ok(Some(Entry::Plunge)));
    assert_eq!(
        walled(" entry=ramp, ramp=3,"),
        Ok(Some(Entry::Ramp { angle: 3.0 }))
    );
    assert_eq!(
        walled(" ramp=3,"),
        Err((
            15,
            Fault::NotWith {
                field: "ramp",
                entry: "plunge"
            }
        ))
    );
    assert_eq!(
        walled(" entry=helix, ramp=3, helix=2,"),
        Err((14, Fault::Missing("chord")))
    );
}

#[test]
fn a_ramp_and_a_helix_are_planned_from_the_text_and_one_that_does_not_fit_is_refused() {
    let planned = |to: &str| {
        let project = Project::read(&POCKET.replace("entry=plunge", to)).expect("read");
        project.plan().map(|planned| {
            let found = project.check(&planned, 0.01).expect("checked");
            assert_eq!(found, vec![vec![]], "{to}");
            planned[0].path.clone()
        })
    };
    let plunged = planned("entry=plunge").expect("planned");
    // Every cut of a plunge that goes down goes straight down.
    let down = |path: &Path| -> Vec<(f64, f64)> {
        path.steps
            .windows(2)
            .map(|w| w[1].pose.tip - w[0].pose.tip)
            .filter(|moved| moved.z < -1e-9)
            .map(|moved| (-moved.z, (moved.x * moved.x + moved.y * moved.y).sqrt()))
            .collect()
    };
    assert!(down(&plunged).iter().all(|&(_, across)| across < 1e-9));
    // A ramp or a helix of 3 degrees goes down 5 over 95.4 or more, and
    // straight down only as far as the block's top.
    for to in [
        "entry=ramp, ramp=3",
        "entry=helix, ramp=3, helix=8, chord=0.01",
    ] {
        let path = planned(to).expect("planned");
        let (mut sloped, mut across) = (0.0, 0.0);
        for (fell, went) in down(&path) {
            if went < 1e-9 {
                continue;
            }
            assert!(fell / went <= 3.0_f64.to_radians().ptan() + 1e-9, "{to}");
            sloped += fell;
            across += went;
        }
        assert!(
            (sloped - 5.0).abs() < 1e-9 && across >= 95.4,
            "{to}: {across}"
        );
        assert!(path.steps.iter().all(|s| s.pose.tip.z >= -5.0 - 1e-9));
    }
    for (to, why) in [
        ("entry=ramp, ramp=90", OpsError::Ramp),
        ("entry=helix, ramp=3, helix=0, chord=0.01", OpsError::Helix),
        (
            "entry=helix, ramp=3, helix=51, chord=0.01",
            OpsError::NoHelix,
        ),
    ] {
        let refused = planned(to).expect_err("refused");
        assert_eq!((refused.line, refused.why), (19, Why::Plan(why)), "{to}");
    }
}

#[test]
fn a_lead_is_read_on_a_pass_and_nowhere_else_and_the_pass_is_led_in_and_out() {
    let text = standing(FLAT, "inside");
    let led = text.replace("stepdown=20,", "stepdown=20, lead=4,");
    let lead = |text: &str| match &Project::read(text).expect("read").runs[0].cut {
        Cut::Side { lead, .. } => *lead,
        other => panic!("{other:?}"),
    };
    assert_eq!(lead(&text), None);
    assert_eq!(lead(&led), Some(4.0));
    assert_eq!(
        Project::read(&led.replace("lead=4", "lead=long"))
            .err()
            .map(|e| (e.line, e.fault)),
        Some((15, Fault::Value("lead")))
    );
    assert_eq!(
        Project::read(&POCKET.replace("entry=plunge", "entry=plunge, lead=4"))
            .err()
            .map(|e| (e.line, e.fault)),
        Some((19, Fault::Field("lead".to_string())))
    );
    // The led pass is the plain one, come down onto 4 from its start
    // and left the same way.
    let path = |text: &str| {
        let project = Project::read(text).expect("read");
        project.plan().expect("planned")[0].path.clone()
    };
    let (plain, with) = (path(&text), path(&led));
    assert_eq!(with.steps.len(), plain.steps.len() + 2);
    let (down, start) = (with.steps[1].pose.tip, with.steps[2].pose.tip);
    assert_eq!(start, plain.steps[1].pose.tip);
    assert!(((down - start).length() - 4.0).abs() < 1e-9);
    assert_eq!(with.steps[with.steps.len() - 2].pose.tip, down);
    // The loop is 30 by 16 and the tool 10 across: a lead of 9 from the
    // corner the pass starts in would cut the far wall.
    let far = Project::read(&led.replace("lead=4", "lead=9")).expect("read");
    let refused = far.plan().expect_err("refused");
    assert_eq!(
        (refused.line, refused.why.clone()),
        (14, Why::Plan(OpsError::NoLead))
    );
    assert_eq!(
        refused.to_string(),
        "line 14: the tool cannot come in from a lead off the pass's start without cutting the walls"
    );
}

#[test]
fn a_run_whose_entry_or_lead_changes_is_not_kept() {
    let old = Project::read(POCKET).expect("read");
    let ramped =
        Project::read(&POCKET.replace("entry=plunge", "entry=ramp, ramp=3")).expect("read");
    let steeper =
        Project::read(&POCKET.replace("entry=plunge", "entry=ramp, ramp=4")).expect("read");
    assert_eq!(kept_runs(&old, &old), 1);
    assert_eq!(kept_runs(&old, &ramped), 0);
    assert_eq!(kept_runs(&ramped, &steeper), 0);
    assert_eq!(kept_runs(&ramped, &ramped), 1);
    let text = standing(FLAT, "inside");
    let plain = Project::read(&text).expect("read");
    let led = |lead: &str| {
        let lead = format!("stepdown=20, lead={lead},");
        Project::read(&text.replace("stepdown=20,", &lead)).expect("read")
    };
    assert_eq!(kept_runs(&plain, &led("4")), 0);
    assert_eq!(kept_runs(&led("4"), &led("5")), 0);
    assert_eq!(kept_runs(&led("4"), &led("4")), 1);
}

#[test]
fn a_slip_in_the_text_is_named_where_it_is() {
    const TEXT: &str = "\
units mm
stock Box(w=36, l=36, h=12, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54,
          sits=0 0 0)
";
    let said = |from: &str, to: &str| {
        assert_eq!(TEXT.matches(from).count(), 1, "{from}");
        Project::read(&TEXT.replace(from, to))
            .unwrap_err()
            .to_string()
    };
    assert!(Project::read(TEXT).is_ok());
    for (from, to, says) in [
        (
            "Endmill",
            "Endmil",
            "line 3: there is no tool `Endmil`: the kinds are `Endmill`, `Ballmill`, `Drill`, `TSlotCutter`, `CornerRounder`, `ChamferMill`, `Tap`, `Reamer` and `BoringBar`",
        ),
        ("offset", "ofset", "line 4: there is no `ofset` here: is it `offset`?"),
        // The field's own line, where it is not the statement's.
        ("sits", "stis", "line 4: `sits` is not given"),
        ("sits", "sit", "line 5: there is no `sit` here: is it `sits`?"),
        ("dia=", "di=", "line 3: `dia` is not given"),
        ("dia=", "diam=", "line 3: there is no `diam` here: is it `dia`?"),
        (
            "z=0)",
            "z=0",
            "line 2: the bracket that opens here is not closed before line 3 opens another",
        ),
        ("0 0 0)", "0 0 0", "line 4: the bracket that opens here is never closed"),
        (
            "T1 Endmill(",
            "T1 Endmill((",
            "line 3: a bracket must open once, close once and end its statement",
        ),
    ] {
        assert_eq!(said(from, to), says);
    }

    // A byte order mark is no part of the first word, and an edit leaves
    // it where it is.
    let marked = format!("\u{feff}{TEXT}");
    let read = Project::read(&marked).expect("reads");
    assert_eq!(read.tools, Project::read(TEXT).unwrap().tools);
    let tool = &read.statements[2];
    let at = tool.fields[0].value.at.clone();
    assert_eq!(&marked[at], "10.0");
}

#[test]
fn the_smallest_project_reads_and_plans_nothing() {
    let read = Project::read(NEW).expect("the smallest project reads");
    assert_eq!(read.units, Unit::Mm);
    assert_eq!(read.machine, None);
    assert!(read.tools.is_empty() && read.setups.is_empty() && read.runs.is_empty());
    assert_eq!(read.statements.len(), 2);
    assert!(read.stock().is_ok());
    assert!(read.plan().expect("nothing to plan").is_empty());
    // Without either of its lines it is no project. Its version is no
    // statement of it, and it reads without.
    assert!(Project::read(&NEW.replace("version 1\n", "")).is_ok());
    for line in NEW.lines().skip(1) {
        let less = NEW.replace(&format!("{line}\n"), "");
        assert!(matches!(
            Project::read(&less).map_err(|e| e.fault),
            Err(Fault::Lacks(_))
        ));
    }
}

#[test]
fn a_fault_says_the_field_it_is_about() {
    let about = |from: &str, to: &str| {
        let (_, fault) = fault(from, to).expect("refused");
        (
            fault.field().map(str::to_string),
            fault.named().map(str::to_string),
        )
    };
    let field = |name: &str| (Some(name.to_string()), None);
    assert_eq!(about("stepover=4.0", "stepover=x"), field("stepover"));
    assert_eq!(about("stepover=4.0, ", ""), field("stepover"));
    assert_eq!(about("stepover=4.0", "stepovr=4.0"), field("stepovr"));
    assert_eq!(about("coolant=off", "coolant=off, peck=2"), field("peck"));
    assert_eq!(about("entry=plunge", "entry=plunge, ramp=3"), field("ramp"));
    assert_eq!(
        about("coolant=off", "coolant=off, chord=0.01"),
        field("chord")
    );
    assert_eq!(about("dia=10.0", "dia=-1"), field("dia"));
    assert_eq!(
        about("floor=Floor", "floor=Nothing"),
        (None, Some("Nothing".to_string()))
    );
    assert_eq!(
        about("floor=Floor", "floor=Rim"),
        (None, Some("Rim".to_string()))
    );
    // A run pointed at walls says the field it names them in, and what
    // it names.
    let walls = "surface Walls Extrude(loop=Rim, low=-5, high=0, side=inside)\n";
    let wrong = POCKET
        .replace("surface Floor", &format!("{walls}surface Floor"))
        .replace("floor=Floor", "floor=Walls");
    let wrong = Project::read(&wrong).expect_err("refused").fault;
    assert!(matches!(wrong, Fault::WrongKind(_)), "{wrong:?}");
    assert_eq!(wrong.field(), Some("floor"));
    assert_eq!(wrong.named(), Some("Walls"));
    // What is given twice is said by its word.
    let (_, twice) = fault("feed=800", "feed=800, feed=900").expect("refused");
    assert_eq!((twice.field(), twice.named()), (None, Some("feed")));
}

#[test]
fn the_machine_is_told_how_far_up_each_runs_tool_cuts() {
    let told = |text: &str| {
        let project = Project::read(text).expect("read");
        let path = Path {
            setup: bedev_path::SetupId(0),
            tool: ToolId(5),
            steps: Vec::new(),
        };
        project
            .told(&mill(), &project.runs[0], &path, &[], &[])
            .expect("told")
            .cutting
    };
    // To the top of its flutes; with none, as far as it sticks out of its
    // holder; and with neither, it is not known.
    assert_eq!(told(POCKET), Some(22.0));
    let no_flutes = POCKET.replace("flute_len=22", "stickout=40");
    assert_eq!(told(&no_flutes), Some(40.0));
    assert_eq!(told(&POCKET.replace("flute_len=22, ", "")), None);
}

/// What every drawing of the finished part holds to: a closed mesh, of
/// something, inside the blank and on the finished part's surface, and
/// the same each time it is drawn.
fn assert_draws_the_finished_part(project: &Project, stock: &Stock, text: &str) {
    let drawn = project.finished_surface(stock);
    let cell = stock.cell();
    assert!(!drawn.tris.is_empty(), "nothing drawn of\n{text}");
    assert_eq!(drawn.verts.len(), drawn.normals.len());
    for p in &drawn.verts {
        assert!(project.stock.distance(*p) <= cell, "{p:?} of\n{text}");
        assert!(project.finished(*p).abs() <= cell, "{p:?} of\n{text}");
    }
    // Every edge of a closed mesh is used once in each direction.
    let mut edges = std::collections::HashMap::new();
    for t in &drawn.tris {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry((a, b)).or_insert(0) += 1;
        }
    }
    for (&(a, b), &n) in &edges {
        assert!(
            n == 1 && edges.get(&(b, a)) == Some(&1),
            "{a}-{b} of\n{text}"
        );
    }
    assert!(project.finished_surface(stock) == drawn);
}

/// The stock before any path, in cells of a millimetre and a half.
fn coarse(project: &Project) -> Stock {
    Stock::new(project.stock.clone(), Some(1.5)).expect("a stock")
}

#[test]
fn the_finished_part_with_no_surfaces_is_drawn_as_the_blank() {
    let mut project = Project::read(POCKET).expect("read");
    project.surfaces.clear();
    let stock = coarse(&project);
    assert!(project.finished_surface(&stock) == stock.surface());
}

#[test]
fn the_finished_part_is_drawn_closed_inside_the_blank_and_on_its_surface() {
    let project = Project::read(POCKET).expect("read");
    let stock = coarse(&project);
    assert_draws_the_finished_part(&project, &stock, POCKET);
    // The pocket is drawn: the mesh encloses less than the blank's.
    let six = |s: &bedev_stock::Surface| -> f64 {
        let at = |i: u32| s.verts[i as usize] - P3::ORIGIN;
        s.tris
            .iter()
            .map(|t| at(t[0]).dot(at(t[1]).cross(at(t[2]))))
            .sum()
    };
    let pocket = 6.0 * 60.0 * 60.0 * 5.0;
    let taken = six(&stock.surface()) - six(&project.finished_surface(&stock));
    assert!(
        (taken - pocket).abs() < 0.05 * pocket,
        "{taken} for {pocket}"
    );
}

#[test]
#[ignore = "slow"]
fn every_case_draws_its_finished_part() {
    for text in texts() {
        let project = Project::read(&text).expect("reads");
        let stock = project.stock().expect("a stock");
        assert_draws_the_finished_part(&project, &stock, &text);
    }
}
