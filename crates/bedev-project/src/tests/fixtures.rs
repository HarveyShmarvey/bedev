//! What holds the part: fixtures are read into their setups, a tool that
//! touches one is found, and nothing else of a project changes for them.

use super::*;
use crate::sound;
use bedev_path::Motion;
use bedev_stock::Blank;
use bedev_verify::{BodyPart, Touched};

/// The pocket with this written after its setup.
fn held(fixtures: &str) -> String {
    let setup = "setup Top(offset=G54, sits=1 2 3)\n";
    assert!(POCKET.contains(setup));
    POCKET.replacen(setup, &format!("{setup}{fixtures}\n"), 1)
}

/// The pocket held between a jaw and a pin.
pub(super) fn jawed() -> String {
    held(
        "fixture Jaw Box(setup=Top, w=30, l=100, h=40, x=100, y=0, z=5)\n\
         fixture Pin Cylinder(setup=Top, dia=8, h=12, base=-10 50 0, axis=0 0 3)",
    )
}

/// A clamp that lies on the block's top beside the pocket, 10 high, its
/// side toward the pocket at `x`.
fn clamp(x: f64) -> String {
    format!(
        "fixture Clamp Box(setup=Top, w={}, l=20, h=10, x={x}, y=40, z=10)",
        100.0 - x
    )
}

/// What checking says of the first run's tool, and the project.
fn touches(text: &str) -> (Project, Vec<bedev_verify::Touch>) {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    let checks = Checks {
        body: true,
        ..Checks::NONE
    };
    let report = project
        .report(&planned, checks, TOLERANCE)
        .expect("checked");
    let body = report.runs[0].body.clone().expect("asked for");
    (project, body.touches)
}

/// The farthest along x the pocket's tool goes with its side: its tip's
/// greatest x and its radius.
fn reach() -> f64 {
    let project = Project::read(POCKET).expect("read");
    let planned = project.plan().expect("planned");
    let tips = planned[0].path.steps.iter().map(|step| step.pose.tip.x);
    tips.fold(f64::NEG_INFINITY, f64::max) + 5.0
}

#[test]
fn a_fixture_is_read_into_its_setup_in_the_setups_frame() {
    let text = jawed();
    let project = Project::read(&text).expect("read");
    let fixtures = &project.setups[0].fixtures;
    assert_eq!(fixtures.len(), 2);
    assert_eq!((fixtures[0].name.as_str(), fixtures[0].line), ("Jaw", 9));
    assert_eq!(
        fixtures[0].shape,
        Blank::Box {
            min: P3::new(100.0, 0.0, -35.0),
            max: P3::new(130.0, 100.0, 5.0),
        }
    );
    assert_eq!(
        fixtures[1].shape,
        Blank::Cylinder {
            base: P3::new(-10.0, 50.0, 0.0),
            axis: V3::Z,
            radius: 4.0,
            height: 12.0,
        }
    );
    // Each is a statement of its own, named and of a kind.
    let jaw = project.statement(Line::Fixture, 0).expect("placed");
    let placed = &project.statements[jaw];
    assert_eq!(placed.name.as_deref(), Some("Jaw"));
    assert_eq!(placed.kind.as_ref().map(|k| k.text.as_str()), Some("Box"));
    assert_eq!(
        project.fixture(1).map(|(at, f)| (at, f.name.as_str())),
        Some((0, "Pin"))
    );
    assert_eq!(project.fixture(2), None);
    // It may stand above the setup it names, as any statement may.
    let above = text.replacen("setup Top(offset=G54, sits=1 2 3)\n", "", 1)
        + "setup Top(offset=G54, sits=1 2 3)\n";
    assert_eq!(
        Project::read(&above).expect("read").setups[0]
            .fixtures
            .len(),
        2
    );
}

#[test]
fn a_fixture_written_in_inches_is_millimetres_once_it_is_read() {
    let text = held("fixture Pin Cylinder(setup=Top, dia=0.5, h=2, base=-1 1 0, axis=0 0 1)")
        .replace("units mm", "units inch");
    let project = Project::read(&text).expect("read");
    assert_eq!(
        project.setups[0].fixtures[0].shape,
        Blank::Cylinder {
            base: P3::new(-25.4, 25.4, 0.0),
            axis: V3::Z,
            radius: 6.35,
            height: 50.8,
        }
    );
}

#[test]
fn a_fixture_that_does_not_read_is_refused_with_its_line() {
    let said = |fixture: &str| {
        let read = Project::read(&held(fixture));
        read.err().map(|e| (e.line, e.fault))
    };
    let jaw = "fixture Jaw Box(setup=Top, w=30, l=100, h=40, x=100, y=0, z=5)";
    assert_eq!(said(jaw), None);
    assert_eq!(
        said(&jaw.replace("setup=Top", "setup=Side")),
        Some((
            9,
            Fault::NoSuch {
                what: "setup",
                name: "Side".to_string()
            }
        ))
    );
    assert_eq!(
        said(&jaw.replace("Box", "Wedge")),
        Some((
            9,
            Fault::Kind {
                what: "fixture",
                name: "Wedge".to_string(),
                kinds: "`Box` and `Cylinder`",
            }
        ))
    );
    assert_eq!(
        said(&jaw.replace("w=30", "w=0")),
        Some((9, Fault::NoSolid("Jaw".to_string())))
    );
    assert_eq!(
        said(&jaw.replace(", z=5", "")),
        Some((9, Fault::Missing("z")))
    );
    assert_eq!(
        said(&jaw.replace("z=5", "z=5, dia=3")),
        Some((9, Fault::Field("dia".to_string())))
    );
    assert_eq!(
        said(&format!("{jaw}\n{jaw}")),
        Some((10, Fault::Named("Jaw".to_string())))
    );
    assert!(matches!(
        said("fixture Jaw(setup=Top)"),
        Some((9, Fault::Written(_)))
    ));
    assert_eq!(
        said("fixture Pin Cylinder(setup=Top, dia=8, h=12, base=0 0 0, axis=0 0 0)"),
        Some((9, Fault::Direction("axis")))
    );
}

#[test]
fn a_tool_that_passes_a_fixture_is_clean_and_one_that_goes_into_it_is_found() {
    let side = reach();
    let (_, clear) = touches(&held(&clamp(side + 0.02)));
    assert_eq!(clear, vec![]);
    let (project, found) = touches(&held(&clamp(side - 0.02)));
    assert!(!found.is_empty());
    for touch in &found {
        assert_eq!(touch.part, BodyPart::Flutes, "{touch}");
        assert_eq!(touch.into, Touched::Fixture(0));
        assert!((touch.depth - 0.02).abs() < 1e-4, "{touch}");
        // It is said by the fixture's name, the tool's part and how
        // deep.
        let said = project.touch_said(0, touch);
        assert!(
            said.contains("takes the tool's flutes 0.020 mm into fixture `Clamp` at ("),
            "{said}"
        );
    }
    // Shallower than the tolerance it is not said.
    let (_, grazed) = touches(&held(&clamp(side - 0.005)));
    assert_eq!(grazed, vec![]);
}

#[test]
fn a_move_that_does_not_cut_is_judged_as_a_cut_is() {
    // A bar across the pocket, from 1 above the block's top to 4 above
    // it: the tool travels 5 above the top and comes down through it.
    let bar = "fixture Bar Box(setup=Top, w=100, l=10, h=3, x=0, y=45, z=4)";
    let project = Project::read(&held(bar)).expect("read");
    let planned = project.plan().expect("planned");
    let (_, found) = touches(&held(bar));
    let reposition = |step: usize| matches!(planned[0].path.steps[step].motion, Motion::Reposition);
    assert!(found.iter().any(|touch| reposition(touch.step)));
    assert!(found.iter().any(|touch| !reposition(touch.step)));
    // A fixture is 3 high, so nothing is deeper in it than 1.5.
    assert!(found.iter().all(|t| t.depth <= 1.5 + 1e-6), "{found:?}");
    // Steps that follow one another are said together, by the
    // fixture's name, and the stretches stand for every touch.
    let stretches = bedev_verify::touch_stretches(&found);
    assert!(stretches.len() < found.len(), "{stretches:?}");
    let counted: usize = stretches.iter().map(|s| s.count()).sum();
    assert_eq!(counted, found.len());
    let long = stretches.iter().find(|s| s.count() > 1).expect("a stretch");
    let said = project.touches_said(0, long);
    let begins = format!(
        "steps {} to {} each take the tool's {} into fixture `Bar`, {} findings, the deepest {:.3} mm at step {} at (",
        long.first,
        long.last,
        long.deepest.part,
        long.count(),
        long.deepest.depth,
        long.deepest.step
    );
    assert!(said.starts_with(&begins), "{said}");
    for one in stretches.iter().filter(|s| s.count() == 1) {
        assert_eq!(
            project.touches_said(0, one),
            project.touch_said(0, &one.deepest)
        );
    }
}

#[test]
fn a_fixture_changes_no_path_no_stock_and_no_program() {
    let bare = Project::read(POCKET).expect("read");
    let with = Project::read(&held(&clamp(reach() - 1.0))).expect("read");
    let (was, is) = (bare.plan().expect("planned"), with.plan().expect("planned"));
    assert_eq!(was[0].path, is[0].path);
    // The stock is cut alike: nothing of it differs.
    let mut differs = false;
    is[0]
        .after
        .rebuilt_since(&was[0].after, &mut |_, old, new| differs |= old != new);
    assert!(!differs);
    let left = |project: &Project, planned: &[Planned]| {
        let checks = Checks {
            leftover: true,
            findings: true,
            engagement: true,
            ..Checks::NONE
        };
        let report = project.report(planned, checks, TOLERANCE).expect("checked");
        (report.leftover, report.runs)
    };
    assert_eq!(left(&bare, &was), left(&with, &is));
    // The program differs only where it says the fingerprint of its
    // text, and a mill that writes no comment says none.
    let mill = mill();
    assert_eq!(
        bare.program(&mill, &was).expect("written"),
        with.program(&mill, &is).expect("written")
    );
    // A fixture no tool comes near leaves what checking says as it was.
    let far = Project::read(&held(
        "fixture Jaw Box(setup=Top, w=30, l=100, h=40, x=100, y=0, z=0)",
    ))
    .expect("read");
    let planned = far.plan().expect("planned");
    let all = |project: &Project, planned: &[Planned]| {
        let report = project.report(planned, Checks::ALL, TOLERANCE);
        report.expect("checked")
    };
    assert_eq!(all(&bare, &was), all(&far, &planned));
}

#[test]
fn a_fixture_stands_in_its_setups_frame_however_the_setup_is_turned() {
    let side = reach() - 0.5;
    let (_, straight) = touches(&held(&clamp(side)));
    assert!(!straight.is_empty());
    // The part's x along the machine's y: a point of the part at
    // (x, y, z) is at (-y, x, z) in the setup's frame.
    let turned = POCKET.replacen(
        "setup Top(offset=G54, sits=1 2 3)\n",
        &format!(
            "setup Top(offset=G54, sits=1 2 3, x=0 1 0, z=0 0 1)\n\
             fixture Clamp Box(setup=Top, w=20, l={}, h=10, x=-60, y={side}, z=10)\n",
            100.0 - side
        ),
        1,
    );
    let (_, quarter) = touches(&turned);
    assert_eq!(straight.len(), quarter.len());
    for (was, is) in straight.iter().zip(&quarter) {
        assert_eq!((was.step, was.part, was.into), (is.step, is.part, is.into));
        assert!((was.depth - is.depth).abs() < 1e-4, "{was} {is}");
        // The tool's side lies along the clamp's: the deepest point is
        // anywhere along it.
        assert!((was.at.x - is.at.x).abs() < 1e-3, "{was} {is}");
    }
    // A pin that stands in the pocket's way, said in the part's frame
    // and in the frame of a setup turned any way about z.
    let pin = |setup: &str, base: P3| {
        POCKET.replacen(
            "setup Top(offset=G54, sits=1 2 3)\n",
            &format!(
                "setup Top(offset=G54, sits=1 2 3{setup})\n\
                 fixture Pin Cylinder(setup=Top, dia=6, h=30, base={:.12} {:.12} {:.12}, axis=0 0 1)\n",
                base.x, base.y, base.z
            ),
            1,
        )
    };
    let at = P3::new(52.0, 47.0, 1.0);
    let (_, straight) = touches(&pin("", at));
    assert!(!straight.is_empty());
    let (x, y) = (V3::new(0.8, 0.6, 0.0), V3::new(-0.6, 0.8, 0.0));
    let seen = P3::ORIGIN + x * at.x + y * at.y + V3::Z * at.z;
    let (_, leaning) = touches(&pin(", x=0.8 0.6 0, z=0 0 1", seen));
    assert_eq!(straight.len(), leaning.len());
    for (was, is) in straight.iter().zip(&leaning) {
        assert_eq!((was.step, was.part, was.into), (is.step, is.part, is.into));
        assert!((was.depth - is.depth).abs() < 1e-4, "{was} {is}");
    }
}

#[test]
fn a_fixture_that_stands_where_the_part_is_is_refused_by_its_line() {
    let refused = |fixtures: &str| {
        let text = held(fixtures);
        let project = Project::read(&text).expect("it reads");
        let planning = project.plan().err();
        // What planning refuses, asking first refuses for the same
        // reason.
        let asked = match sound(&text, None) {
            Err(crate::Unsound::Plan(e)) => Some(e),
            Err(crate::Unsound::Read(e)) => panic!("{e}"),
            Ok(_) => None,
        };
        assert_eq!(planning, asked, "{fixtures}");
        planning
    };
    // A jaw against the block's side and a plate under it touch the
    // blank and go into nothing.
    assert_eq!(
        refused(
            "fixture Jaw Box(setup=Top, w=30, l=100, h=40, x=100, y=0, z=0)\n\
             fixture Plate Box(setup=Top, w=200, l=200, h=10, x=-50, y=-50, z=-20)"
        ),
        None
    );
    // A jaw set 0.5 into the block's side.
    let into = refused("fixture Jaw Box(setup=Top, w=30, l=100, h=40, x=99.5, y=0, z=0)");
    let Some(PlanError {
        line: 9,
        why:
            Why::FixtureInBlank {
                fixture,
                setup,
                depth,
                at,
            },
    }) = &into
    else {
        panic!("{into:?}");
    };
    assert_eq!((fixture.as_str(), setup.as_str()), ("Jaw", "Top"));
    assert!((depth - 0.5).abs() < 1e-4 && (at.x - 99.5).abs() < 1e-3);
    assert_eq!(
        into.expect("refused").to_string().split(" at ").next(),
        Some("line 9: fixture `Jaw` is 0.500 mm inside the blank")
    );
    // In a setup that does not begin with the blank, a fixture may
    // stand where the blank was cut away, as in the pocket, and not
    // where the finished part is.
    let later = |fixture: &str| {
        refused(&format!(
            "setup Back(offset=G55, sits=0 0 0)\n{}",
            fixture.replace("setup=Top", "setup=Back")
        ))
    };
    assert_eq!(
        later("fixture Plug Box(setup=Top, w=40, l=40, h=4, x=30, y=30, z=0)"),
        None
    );
    let buried = later("fixture Plug Box(setup=Top, w=40, l=40, h=4, x=30, y=30, z=-8)");
    let Some(PlanError {
        line: 10,
        why: Why::FixtureInPart { fixture, depth, .. },
    }) = &buried
    else {
        panic!("{buried:?}");
    };
    assert_eq!(fixture, "Plug");
    // The plug is 4 thick, wholly in the part: no place is deeper in it
    // than 2, and the cells find one nearly so.
    assert!(*depth > 1.5 && *depth <= 2.0 + 1e-9, "{depth}");
}

#[test]
fn a_setups_sheet_lists_its_fixtures() {
    let sheet = |text: &str| {
        let project = Project::read(text).expect("read").from_file("plate.part");
        let planned = project.plan().expect("planned");
        let mill = mill();
        let programs = project.programs(&mill, &planned).expect("written");
        let checks = Checks {
            engagement: false,
            ..Checks::ALL
        };
        let report = project
            .report(&planned, checks, TOLERANCE)
            .expect("checked");
        let mut sheets = project.sheets(&mill, &programs, &report).expect("sheets");
        sheets.remove(0)
    };
    let with = sheet(&held(
        "fixture Jaw Box(setup=Top, w=30, l=100, h=40, x=100, y=0, z=0)\n\
         fixture Pin Cylinder(setup=Top, dia=8, h=12, base=-10 50 0, axis=0 0 3)",
    ));
    assert_eq!(with.fixtures.len(), 2);
    let text = with.text();
    let listed = "\
FIXTURES, in the setup's frame, mm
Jaw  Box       30 100 40       from 100 0 -40  to 130 100 0
Pin  Cylinder  dia 8, 12 long  base -10 50 0   axis 0 0 1
";
    assert!(text.contains(listed), "{text}");
    // With none, the sheet says that nothing of it is judged.
    let bare = sheet(POCKET).text();
    assert!(
        bare.contains(
            "FIXTURES, in the setup's frame, mm\nnone stated, so whether a tool touches what holds the part is not judged\n"
        ),
        "{bare}"
    );
}
