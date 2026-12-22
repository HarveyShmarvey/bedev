//! Walls the part stands over, cut by a cutter wider than its neck: read,
//! planned and checked.

use super::*;
use bedev_stock::Stock;

/// A round blank 60 across and 20 high that stands along an axis leaning
/// 30 degrees, with a groove 5 high and 6 deep round it, 7 under its top.
/// A cutter 24 across and 3 thick goes round it twice at each of two
/// levels.
pub(super) const GROOVED: &str = "\
units mm
stock Cylinder(dia=60, h=20, base=0 10 -17.3205080757, axis=0 -1 1.7320508076)
tool T8 TSlotCutter(dia=24, flute_len=3, neck_dia=8, neck_len=20, shank_dia=10)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 6 -10.3923048454, normal=0 -1 1.7320508076, u=1 0 0)
curve Core Circle(frame=Deck, centre=0 0, dia=48)
surface Groove Extrude(loop=Core, low=0, high=5, side=outside)
run Side(setup=Top, tool=T8, walls=Groove, stepover=3, stepdown=3, direction=climb,
         chord=0.01, feed=300, plunge=200, lift=4, spindle=1200, coolant=on)
";

/// What planning the text with one piece of it replaced says.
fn refused(from: &str, to: &str) -> (usize, Why, String) {
    assert!(GROOVED.contains(from), "{from}");
    let project = Project::read(&GROOVED.replacen(from, to, 1)).expect("read");
    let e = project.plan().expect_err("refused");
    (e.line, e.why.clone(), e.to_string())
}

#[test]
fn a_pass_round_walls_may_state_a_stepover_with_any_tool() {
    let project = Project::read(GROOVED).expect("read");
    assert_eq!(
        project.runs[0].cut,
        Cut::Side {
            walls: 0,
            direction: Direction::Climb,
            chord: Some(0.01),
            lead: None,
            stepover: Some(3.0),
            width: None,
            spring: None,
            entry: None,
            leave_floor: None,
            wear: false,
        }
    );
    let none = Project::read(&GROOVED.replace(" stepover=3,", "")).expect("read");
    let Cut::Side { stepover: None, .. } = none.runs[0].cut else {
        panic!("{:?}", none.runs[0].cut);
    };
    // A length in the text's unit.
    let inches = GROOVED.replace("units mm", "units inch");
    let inches = Project::read(&inches).expect("read");
    let Cut::Side {
        stepover: Some(stepover),
        ..
    } = inches.runs[0].cut
    else {
        panic!("{:?}", inches.runs[0].cut);
    };
    assert_eq!(stepover, 3.0 * 25.4);
    let mill = GROOVED.replace("TSlotCutter", "Endmill");
    let mill = Project::read(&mill).expect("read");
    assert_eq!(mill.runs[0].cut, project.runs[0].cut);
}

#[test]
fn the_groove_is_cut_whole_and_what_stands_over_it_is_kept() {
    let project = Project::read(GROOVED).expect("read");
    assert!(project.frames[0].normal.z < 0.9, "the frame leans");
    let planned = project.plan().expect("planned");
    let report = project
        .report(&planned, Checks::ALL, 0.01)
        .expect("checked");
    assert_eq!(report.runs[0].findings.as_deref(), Some(&[][..]));
    let body = report.runs[0].body.as_ref().expect("the body");
    assert!(body.touches.is_empty(), "{:?}", body.touches);
    assert_eq!(report.leftover.expect("the leftover").cells, 0);
    let frame = &project.frames[0];
    let stands =
        |stock: &Stock, u: f64, h: f64| stock.material_at(frame.at([u, 0.0]) + frame.normal * h);
    let after = &planned[0].after;
    for h in [0.3, 2.5, 4.7] {
        assert!(!stands(after, 24.3, h) && !stands(after, 29.7, h));
        assert!(stands(after, 23.7, h));
    }
    for h in [-0.3, 5.3] {
        assert!(stands(after, 24.3, h) && stands(after, 29.5, h));
    }
}

#[test]
fn a_cutter_that_does_not_fit_is_refused_on_the_runs_line_with_both_lengths() {
    let (line, why, said) = refused("flute_len=3", "flute_len=5.5");
    assert_eq!(line, 8);
    let cutter = 5.5;
    assert_eq!(why, Why::Plan(OpsError::Thick { cutter, walls: 5.0 }));
    assert!(
        said.contains("5.500 mm") && said.contains("5.000 mm"),
        "{said}"
    );
    let (_, why, _) = refused("stepdown=3", "stepdown=2");
    let cutter = 3.0;
    let stepdown = 2.0;
    assert_eq!(why, Why::Plan(OpsError::Bite { cutter, stepdown }));
    // A neck 14 across is 5 from the walls, and the part stands out 6.
    let (line, why, said) = refused("neck_dia=8", "neck_dia=14");
    assert_eq!(line, 8);
    let Why::Plan(OpsError::Overhang { depth, clears, .. }) = why else {
        panic!("{said}");
    };
    assert!((depth - 6.0).abs() < 0.02 && (clears - 5.0).abs() < 1e-9);
    let (_, why, _) = refused("lift=4", "lift=4, lead=2");
    let lead = Some(2.0);
    assert_eq!(why, Why::Plan(OpsError::NoWayDown { lead }));
}

#[test]
fn a_run_under_the_part_is_kept_while_every_surface_is_what_it_was() {
    let old = Project::read(GROOVED).expect("read");
    let kept = |from: &str, to: &str| {
        assert!(GROOVED.contains(from), "{from}");
        kept_runs(
            &old,
            &Project::read(&GROOVED.replace(from, to)).expect("read"),
        )
    };
    assert_eq!(kept("spindle=1200", "spindle=1200"), 1);
    assert_eq!(kept("stepover=3", "stepover=2"), 0);
    // Another surface may take what stands over the walls.
    let other = "low=0, high=5, side=outside)\n\
                 surface Over Extrude(loop=Core, low=8, high=9, side=outside)";
    assert_eq!(kept("low=0, high=5, side=outside)", other), 0);
}
