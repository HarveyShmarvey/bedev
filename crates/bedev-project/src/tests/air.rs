//! A setup that says `skip=air`: the passes of its runs that meet no
//! material are left out, and what stands is what stood.

use super::*;

/// A pit cut 6 deep, and then a floor round it that is 2 wider on every
/// side: of the floor's loops only those along the walls meet material.
const PITTED: &str = "\
units mm
stock Box(w=60, l=40, h=12, x=0, y=0, z=0)
tool T1 Endmill(dia=8.0)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -6, normal=0 0 1, u=1 0 0)
curve Inner Loop(frame=Deep
    8 8
    52 8
    52 32
    8 32
)
surface Pit Region(loop=Inner)
curve Outer Loop(frame=Deep
    6 6
    54 6
    54 34
    6 34
)
surface Floor Region(loop=Outer)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=3.0, direction=climb,
           stepdown=3, entry=plunge, feed=800, plunge=300, lift=5, spindle=3000,
           coolant=on)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=3.0, direction=climb,
           stepdown=3, entry=plunge, feed=800, plunge=300, lift=5, spindle=3000,
           coolant=on)
";

fn skipping() -> String {
    let with = PITTED.replace("sits=0 0 0)", "sits=0 0 0, skip=air)");
    assert_ne!(with, PITTED);
    with
}

fn planned(text: &str) -> (Project, Vec<Planned>) {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    (project, planned)
}

/// Whether every step of `less` is a step of `whole`, in the order they
/// have there.
fn kept_in_order(less: &Path, whole: &Path) -> bool {
    let mut rest = whole.steps.iter();
    less.steps
        .iter()
        .all(|step| rest.any(|other| other == step))
}

#[test]
fn a_setup_says_that_its_runs_skip_air_in_one_word() {
    let project = Project::read(PITTED).expect("read");
    assert!(!project.setups[0].skips_air);
    let project = Project::read(&skipping()).expect("read");
    assert!(project.setups[0].skips_air);
    for other in ["skip=chips", "skip=", "skip=air air"] {
        let text = PITTED.replace("sits=0 0 0)", &format!("sits=0 0 0, {other})"));
        let refused = Project::read(&text).expect_err("no such word");
        assert_eq!(refused.fault, Fault::Value("skip"), "{other}");
    }
}

#[test]
fn passes_in_air_are_left_out_and_what_stands_is_what_stood() {
    let (whole_project, whole) = planned(PITTED);
    let (project, less) = planned(&skipping());
    // The pit meets material with every loop, and is cut as it was.
    assert_eq!(less[0].path, whole[0].path);
    // Of the floor, loops are left out: no pose is new, and those kept
    // are in their order.
    let (short, long) = (&less[1].path, &whole[1].path);
    assert!(
        short.steps.len() < long.steps.len() / 2,
        "{}",
        short.steps.len()
    );
    assert!(kept_in_order(short, long));
    // What each run leaves is the same, to the tolerance, in every cell
    // that holds material either way.
    let blank = project.stock().expect("stock");
    for (with, without) in less.iter().zip(&whole) {
        let mut seen = 0;
        without.after.rebuilt_since(&blank, &mut |centre, _, held| {
            let other = with.after.value(centre);
            if held < 0.0 || other < 0.0 {
                seen += 1;
                assert!(
                    f64::from((held - other).abs()) <= TOLERANCE,
                    "{centre:?}: {held} and {other}"
                );
            }
        });
        assert!(seen > 0);
    }
    // Checking finds nothing in either, and the same left standing.
    let said = project
        .report(&less, Checks::ALL, TOLERANCE)
        .expect("report");
    let was = whole_project
        .report(&whole, Checks::ALL, TOLERANCE)
        .expect("report");
    for run in &said.runs {
        assert_eq!(run.findings, Some(Vec::new()));
        assert!(run.body.as_ref().expect("followed").touches.is_empty());
    }
    let (left, stood) = (said.leftover.expect("left"), was.leftover.expect("left"));
    assert_eq!((left.cells, left.volume), (stood.cells, stood.volume));
    let thick = |left: &bedev_verify::Leftover| left.deepest.map_or(0.0, |d| d.thickness);
    assert!((thick(&left) - thick(&stood)).abs() <= TOLERANCE);
    // The floor cuts less air than it did, and as much material.
    let (now, then) = (said.air.expect("air")[1], was.air.expect("air")[1]);
    assert!(now.air.length < 0.5 * then.air.length, "{now:?} {then:?}");
    let met = |air: &bedev_verify::Air| air.cuts.length - air.air.length;
    assert!(
        (met(&now) - met(&then)).abs() < 0.05 * met(&then),
        "{now:?} {then:?}"
    );
}

#[test]
fn a_run_with_nothing_in_air_is_the_same_path_with_the_word_or_without() {
    // The pit alone, and the floor alone through the whole blank.
    for run in ["floor=Pit", "floor=Floor"] {
        let at = PITTED.find("run Pocket").expect("runs");
        let from = PITTED
            .find(&format!("run Pocket(setup=Top, tool=T1, {run}"))
            .expect("run");
        let end = PITTED[from + 1..]
            .find("run Pocket")
            .map_or(PITTED.len(), |e| from + 1 + e);
        let alone = format!("{}{}", &PITTED[..at], &PITTED[from..end]);
        let (_, whole) = planned(&alone);
        let (_, less) = planned(&alone.replace("sits=0 0 0)", "sits=0 0 0, skip=air)"));
        assert_eq!(whole.len(), 1);
        assert_eq!(less[0].path, whole[0].path, "{run}");
    }
}

#[test]
fn a_sheet_says_that_its_setup_skips_air() {
    for (text, says) in [(PITTED.to_string(), false), (skipping(), true)] {
        let (project, planned) = planned(&text);
        let machine = mill();
        let programs = project.programs(&machine, &planned).expect("written");
        let report = project
            .report(&planned, Checks::ALL, TOLERANCE)
            .expect("report");
        let sheets = project
            .sheets(&machine, &programs, &report)
            .expect("sheets");
        assert_eq!(sheets[0].setup.skips_air, says);
        assert_eq!(
            sheets[0].text().contains("\nskips      air\n"),
            says,
            "{}",
            sheets[0].text()
        );
    }
}
