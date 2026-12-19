//! A round blank, read, planned, checked and written.

use super::*;

/// A disc 40 across and 10 high whose top is skimmed by 2.
pub(super) const DISC: &str = "\
units mm
machine \"mill.machine\"
stock Cylinder(dia=40, h=10, base=0 0 -10, axis=0 0 3)
tool T1 Endmill(dia=10.0, flute_len=20, shank_dia=10)
setup Top(offset=G54, sits=100 170 -220)
frame Skim(origin=0 0 -2, normal=0 0 1, u=1 0 0)
curve Edge Loop(frame=Skim
    -21 -21
    21 -21
    21 21
    -21 21
)
surface Deck Region(loop=Edge)
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=2,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

/// The same disc and skim, standing along an axis that leans 30 degrees.
pub(super) fn leaning() -> String {
    DISC.replace(
        "base=0 0 -10, axis=0 0 3",
        "base=0 5 -8.6602540378, axis=0 -1 1.7320508076",
    )
    .replace(
        "origin=0 0 -2, normal=0 0 1",
        "origin=0 1 -1.7320508076, normal=0 -1 1.7320508076",
    )
}

fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(DISC.contains(from), "{from}");
    Project::read(&DISC.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

#[test]
fn a_round_blank_is_read_into_what_it_says() {
    let project = Project::read(DISC).expect("read");
    // An axis of any length is a unit one.
    assert_eq!(
        project.stock,
        Blank::Cylinder {
            base: P3::new(0.0, 0.0, -10.0),
            axis: V3::Z,
            radius: 20.0,
            height: 10.0
        }
    );
    let placed = &project.statements[project.statement(Line::Stock, 0).expect("placed")];
    assert_eq!(
        placed.kind.as_ref().map(|k| k.text.as_str()),
        Some("Cylinder")
    );
    let names: Vec<&str> = placed.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["dia", "h", "base", "axis"]);
}

#[test]
fn a_round_blank_that_is_not_written_right_is_refused_with_its_line() {
    assert_eq!(fault("dia=40, ", ""), Some((3, Fault::Missing("dia"))));
    assert_eq!(fault(", axis=0 0 3", ""), Some((3, Fault::Missing("axis"))));
    assert_eq!(
        fault("base=0 0 -10, ", ""),
        Some((3, Fault::Missing("base")))
    );
    assert_eq!(fault("h=10, ", ""), Some((3, Fault::Missing("h"))));
    assert_eq!(
        fault("axis=0 0 3", "axis=0 0 0"),
        Some((3, Fault::Direction("axis")))
    );
    assert_eq!(
        fault("axis=0 0 3", "axis=up"),
        Some((3, Fault::Value("axis")))
    );
    assert_eq!(
        fault("base=0 0 -10", "base=0 0"),
        Some((3, Fault::Value("base")))
    );
    assert_eq!(
        fault("dia=40", "dia=0"),
        Some((3, Fault::Stock(StockError::NoVolume)))
    );
    assert_eq!(
        fault("h=10", "h=-10"),
        Some((3, Fault::Stock(StockError::NoVolume)))
    );
    // A box's fields are not a cylinder's, nor a cylinder's a box's.
    assert_eq!(
        fault("h=10,", "h=10, w=40,"),
        Some((3, Fault::Field("w".to_string())))
    );
    assert_eq!(
        fault(
            "stock Cylinder(dia=40, h=10,",
            "stock Box(w=40, l=40, h=10, x=0, y=0, z=0,"
        ),
        Some((3, Fault::Field("base".to_string())))
    );
    assert!(matches!(
        fault("stock Cylinder", "stock Sphere"),
        Some((3, Fault::Kind { what: "stock", .. }))
    ));
    assert_eq!(
        fault("stock Cylinder", "stock Profile"),
        Some((3, Fault::NotRead("Profile".to_string())))
    );
}

#[test]
fn a_round_blank_is_planned_checked_and_written_whichever_way_it_stands() {
    let mill = tilting_mill();
    for text in [DISC.to_string(), leaning()] {
        let project = Project::read(&text).expect("read");
        let Blank::Cylinder { base, axis, .. } = project.stock.clone() else {
            panic!("{:?}", project.stock);
        };
        let deck = project.surfaces[0].region().expect("a region");
        assert!((deck.axis() - axis).length() < 1e-9, "{text}");
        // A point by its place across the disc and its height above the
        // base.
        let (u, v) = (V3::X, axis.cross(V3::X));
        let at = |x: f64, y: f64, h: f64| base + u * x + v * y + axis * h;
        // The blank is round: its box's corners are air, and so the
        // finished part has nothing there.
        let blank = project.stock().expect("stock");
        assert!(blank.material_at(at(0.0, 0.0, 9.0)));
        assert!(blank.material_at(at(19.0, 0.0, 9.0)));
        assert!(!blank.material_at(at(17.0, 17.0, 5.0)));
        assert!(project.finished(at(17.0, 17.0, 5.0)) > 0.0);
        assert!((project.finished(at(0.0, 0.0, 9.0)) - 1.0).abs() < 1e-9);
        assert!(project.finished(at(0.0, 0.0, 7.0)) < 0.0);

        let planned = project.plan().expect("planned");
        let path = &planned[0].path;
        assert!(path
            .steps
            .iter()
            .all(|s| (s.pose.axis - axis).length() < 1e-9));
        // The skim takes the top 2 and no more.
        assert!(!planned[0].after.material_at(at(0.0, 0.0, 9.0)));
        assert!(planned[0].after.material_at(at(0.0, 0.0, 7.0)));
        let found = project.check(&planned, 0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}\n{text}");
        let report = project.report(&planned, Checks::ALL, 0.01).expect("report");
        let left = report.leftover.expect("measured");
        assert_eq!(left.cells, 0, "{left:?}\n{text}");

        let program = project.program(&mill, &planned).expect("written");
        let sections = bedev_machine::read(&mill, &program).expect("read back");
        assert_eq!(sections[0].moves.len(), path.steps.len());
        for (m, s) in sections[0].moves.iter().zip(&path.steps) {
            let pose = mill.pose(&m.values, project.setups[0].sits);
            assert!((pose.tip - s.pose.tip).length() < 2e-3, "{text}");
            assert!((pose.axis - s.pose.axis).length() < 1e-5, "{text}");
        }
    }
    let program = |text: &str| {
        let project = Project::read(text).expect("read");
        let planned = project.plan().expect("planned");
        project.program(&mill, &planned).expect("written")
    };
    assert!(program(&leaning()).contains(" A-30.000"));
    assert!(!program(DISC).contains(" A-30.000"));
}

#[test]
fn a_blank_of_another_shape_keeps_no_run() {
    let old = Project::read(DISC).expect("read");
    let same = |text: &str| kept_runs(&old, &Project::read(text).expect("read"));
    assert_eq!(same(DISC), 1);
    assert_eq!(same(&DISC.replace("axis=0 0 3", "axis=0 0 1")), 1);
    assert_eq!(same(&DISC.replace("dia=40", "dia=41")), 0);
    let boxed = DISC.replace(
        "stock Cylinder(dia=40, h=10, base=0 0 -10, axis=0 0 3)",
        "stock Box(w=40, l=40, h=10, x=-20, y=-20, z=0)",
    );
    assert_eq!(same(&boxed), 0);
}
