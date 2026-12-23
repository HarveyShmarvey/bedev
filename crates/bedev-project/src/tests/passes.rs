//! A `Side` run with more than a pass at the walls: read, refused before
//! anything is planned for the reason planning gives, and checked.

use super::ruled::CUP;
use super::under::GROOVED;
use super::*;
use crate::sound;

/// A case's text.
fn case(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    std::fs::read_to_string(format!("{dir}/{name}.part")).expect("the case")
}

/// The boss of `profile_boss_passes` with its run's own choices
/// replaced.
fn boss(more: &str) -> String {
    let text = case("profile_boss_passes");
    assert!(text.contains("stepover=4, spring=1,"));
    text.replace("stepover=4, spring=1,", more)
}

#[test]
fn what_more_a_pass_round_walls_states_is_read_in_the_texts_unit() {
    let more = "stepover=4, width=12, spring=2, entry=helix, ramp=3, helix=6, leave_floor=0.2,";
    let read = |text: &str| Project::read(text).expect("read").runs[0].cut.clone();
    assert_eq!(
        read(&boss(more)),
        Cut::Side {
            walls: 0,
            direction: Direction::Climb,
            chord: Some(0.001),
            lead: None,
            stepover: Some(4.0),
            width: Some(12.0),
            spring: Some(2),
            entry: Some(Entry::Helix {
                angle: 3.0,
                diameter: 6.0
            }),
            leave_floor: Some(0.2),
            wear: false,
        }
    );
    // Lengths are in the text's unit, and a count and an angle are not.
    let Cut::Side {
        stepover,
        width,
        spring,
        entry,
        leave_floor,
        ..
    } = read(&boss(more).replace("units mm", "units inch"))
    else {
        panic!("a `Side` run");
    };
    assert_eq!((stepover, width), (Some(4.0 * 25.4), Some(12.0 * 25.4)));
    assert_eq!((spring, leave_floor), (Some(2), Some(0.2 * 25.4)));
    let diameter = 6.0 * 25.4;
    assert_eq!(
        entry,
        Some(Entry::Helix {
            angle: 3.0,
            diameter
        })
    );
    // With none of it the run states none of it.
    let Cut::Side {
        stepover: None,
        width: None,
        spring: None,
        entry: None,
        leave_floor: None,
        ..
    } = read(&boss(""))
    else {
        panic!("nothing more is stated");
    };
    let fault = |more: &str| Project::read(&boss(more)).err().map(|e| e.fault);
    assert_eq!(fault("spring=1.5,"), Some(Fault::Value("spring")));
    assert_eq!(fault("spring=-1,"), Some(Fault::Value("spring")));
    assert_eq!(fault("width=wide,"), Some(Fault::Value("width")));
    assert_eq!(fault("leave_floor=x,"), Some(Fault::Value("leave_floor")));
}

#[test]
fn more_that_makes_no_sense_is_refused_before_planning_for_the_reason_planning_gives() {
    let refused = |text: &str| {
        let planned = Project::read(text)
            .expect("read")
            .plan()
            .expect_err("refused");
        let asked = match sound(text, None) {
            Err(Unsound::Plan(e)) => e,
            other => panic!("{other:?}"),
        };
        assert_eq!(asked, planned);
        planned.why
    };
    let plan = |e: OpsError| Why::Plan(e);
    assert_eq!(refused(&boss("stepover=0,")), plan(OpsError::Stepover));
    assert_eq!(refused(&boss("stepover=10.5,")), plan(OpsError::Stepover));
    assert_eq!(refused(&boss("width=5,")), plan(OpsError::Width));
    assert_eq!(
        refused(&boss("stepover=4, width=0,")),
        plan(OpsError::Width)
    );
    assert_eq!(refused(&boss("spring=0,")), plan(OpsError::Spring));
    assert_eq!(refused(&boss("leave_floor=-1,")), plan(OpsError::Leave));
    assert_eq!(refused(&boss("entry=ramp, ramp=90,")), plan(OpsError::Ramp));
    assert_eq!(
        refused(&boss("entry=helix, ramp=3, helix=0,")),
        plan(OpsError::Helix)
    );
}

#[test]
fn ruled_walls_and_a_cutter_on_a_neck_refuse_what_they_have_no_place_for_and_say_so() {
    let refused = |text: &str| {
        let planned = Project::read(text)
            .expect("read")
            .plan()
            .expect_err("refused");
        assert_eq!(
            sound(text, None).err(),
            Some(Unsound::Plan(planned.clone()))
        );
        planned.to_string()
    };
    // The cup, with a run that lays the tool along its ruled walls.
    let cup = |more: &str| {
        format!(
            "{CUP}run Side(setup=Top, tool=T1, walls=Outer, stepdown=35, direction=climb, \
             chord=0.01, {more}, feed=600, plunge=200, lift=5, spindle=4000, coolant=on)\n"
        )
    };
    for (more, what) in [
        ("stepover=2", "a stepover"),
        ("spring=1", "a spring pass"),
        ("entry=plunge", "an entry"),
        ("lead=2, wear=on", "wear compensation"),
    ] {
        let said = refused(&cup(more));
        let ends = format!("{what} is stated, and a pass along ruled walls has no place for it");
        assert!(said.ends_with(&ends), "{said}");
    }
    // Ruled walls are no walls a floor ends at and stand on none: what
    // is left on them is `leave`, and the other two are no fields of
    // such a run.
    assert!(Project::read(&cup("leave=0.5")).is_ok());
    for field in ["leave_floor", "leave_wall"] {
        assert_eq!(
            Project::read(&cup(&format!("{field}=0.5")))
                .err()
                .map(|e| e.fault),
            Some(Fault::Field(field.to_string()))
        );
    }
    let groove = |more: &str| GROOVED.replace(" stepover=3,", &format!(" stepover=3, {more},"));
    for (more, what) in [
        ("width=6", "a width"),
        ("spring=1", "a spring pass"),
        ("entry=plunge", "an entry"),
        ("leave_floor=0.5", "stock to leave on the floor"),
        ("lead=2, wear=on", "wear compensation"),
    ] {
        let said = refused(&groove(more));
        let ends =
            format!("{what} is stated, and a pass with a cutter on a neck has no place for it");
        assert!(said.ends_with(&ends), "{said}");
    }
    // A stepover is the cutter's own.
    assert!(Project::read(GROOVED).expect("read").plan().is_ok());
}

#[test]
fn a_run_that_states_something_more_is_planned_again() {
    let old = Project::read(&boss("stepover=4, spring=1,")).expect("read");
    assert_eq!(kept_runs(&old, &old), 1);
    for more in [
        "stepover=4,",
        "stepover=4, spring=2,",
        "stepover=4, spring=1, width=12,",
        "stepover=4, spring=1, entry=plunge,",
        "stepover=4, spring=1, leave_floor=0.1,",
    ] {
        let new = Project::read(&boss(more)).expect("read");
        assert_eq!(kept_runs(&old, &new), 0, "{more}");
    }
}

/// What checking says of a text's one run: how wide the tool is in the
/// cut at most, and what is left standing in cells.
fn checked(text: &str) -> (f64, usize) {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    let report = project
        .report(&planned, Checks::ALL, 0.01)
        .expect("checked");
    assert_eq!(report.runs[0].findings, Some(vec![]));
    let wide = report.runs[0].engagement.and_then(|e| e.radial);
    let left = report.leftover.expect("measured");
    (wide.expect("in the cut").amount, left.cells)
}

#[test]
fn walked_in_to_the_tool_is_never_much_wider_in_the_cut_than_the_stepover() {
    // Once round, the tool takes the 10 mm that stands beside the boss
    // at its full width and leaves the block's corners.
    let (wide, left) = checked(&boss(""));
    assert!(wide > 9.9 && left > 0, "{wide} wide, {left} cells left");
    // By 4 at a time it is in the cut by that, a cell, and what stepping
    // across on a slant adds, and takes the corners too.
    let (wide, left) = checked(&boss("stepover=4,"));
    assert!(wide < 4.0 + 1.5, "{wide}");
    assert_eq!(left, 0);
    // A spring pass cuts nothing more and nothing less.
    assert_eq!(checked(&boss("stepover=4, spring=1,")), (wide, left));
}

#[test]
fn a_slot_ramped_down_into_is_checked_clean_and_stops_short_of_its_floor() {
    let text = case("profile_pocket_ramp");
    let project = Project::read(&text).expect("read");
    let planned = project.plan().expect("planned");
    let findings = project.check(&planned, 0.01).expect("checked");
    assert_eq!(findings, vec![vec![]]);
    // The tip goes no lower than 0.2 above the floor at -4, and comes
    // down no steeper than 3 degrees while it moves across.
    let steps = &planned[0].path.steps;
    let lowest = steps
        .iter()
        .map(|s| s.pose.tip.z)
        .fold(f64::INFINITY, f64::min);
    assert!((lowest + 3.8).abs() < 1e-9, "{lowest}");
    let most = 3f64.to_radians().ptan() * (1.0 + 1e-9);
    let mut ramped = 0;
    for pair in steps.windows(2) {
        let (a, b) = (pair[0].pose.tip, pair[1].pose.tip);
        let across = (b.x - a.x).phypot(b.y - a.y);
        if a.z - b.z > 1e-9 && across > 1e-9 {
            assert!(a.z - b.z <= across * most, "{a:?} to {b:?}");
            ramped += 1;
        }
    }
    assert!(ramped >= 8, "{ramped} moves go down a ramp");
    // Coming straight down instead, the text plans as well: the entry is
    // what keeps the tool's end out of the block.
    let plunged = text.replace("entry=ramp, ramp=3, ", "");
    assert!(Project::read(&plunged).expect("read").plan().is_ok());
}
