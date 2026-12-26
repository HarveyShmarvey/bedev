//! What is proposed for the plate of holes kept beside this, from the
//! library kept with it: the files `cargo bedev propose` is shown with.

use std::path::Path;

use bedev_project::{machine, propose, Asked, Library, Scope};
use bedev_verify::Finding;

fn kept(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/holes")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn the_plate_s_holes_are_spotted_drilled_tapped_and_reamed_and_the_rest_is_said() {
    let text = kept("plate.part");
    let mill = machine(&kept("mill.machine")).unwrap();
    let library = Library::read(&kept("library.txt")).unwrap();
    let asked = Asked {
        scope: Scope::Project,
        material: None,
    };
    let proposal = propose(&text, &mill, &library, &asked).unwrap();
    let said = proposal.text();
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        lines,
        [
            "tool T1 Drill(dia=10, point=90, flute_len=12)",
            "tool T2 Drill(dia=5, point=118, flute_len=30)",
            "tool T3 Drill(dia=5.8, point=118, flute_len=30)",
            "tool T4 Tap(dia=6, pitch=1, hole_dia=5, flute_len=15)",
            "tool T5 Reamer(dia=6, flute_len=20)",
            "tool T6 Drill(dia=14, point=118, flute_len=40)",
            "run Spot(setup=Top, tool=T1, holes=Plain, feed=100, lift=5, spindle=2000, coolant=on, mouth=5)",
            "run Spot(setup=Top, tool=T1, holes=Broken, feed=100, lift=5, spindle=2000, coolant=on, chamfer=0.5)",
            "run Spot(setup=Top, tool=T1, holes=Tapped, feed=100, lift=5, spindle=2000, coolant=on, mouth=5)",
            "run Spot(setup=Top, tool=T1, holes=Pilot, feed=100, lift=5, spindle=2000, coolant=on, mouth=5.8)",
            "run Drill(setup=Top, tool=T2, holes=Plain Broken, depth=12, feed=120, lift=5, spindle=3000, coolant=on)",
            "run Drill(setup=Top, tool=T2, holes=Tapped, depth=12, feed=120, lift=5, spindle=3000, coolant=on)",
            "run Tap(setup=Top, tool=T4, holes=Tapped, depth=12, lift=5, spindle=400, coolant=on)",
            "run Drill(setup=Top, tool=T3, holes=Pilot, depth=12, feed=120, lift=5, spindle=3000, coolant=on)",
            "run Ream(setup=Top, tool=T5, holes=Fit, depth=12, feed=80, lift=5, spindle=600, coolant=on)",
            "run Drill(setup=Top, tool=T6, holes=Wide, depth=12, feed=120, lift=5, spindle=3000, coolant=on)",
            "# Not proposed: Plain: nothing says it has a thread, which the library's T4 would cut",
            "# Not proposed: Broken: nothing says it has a thread, which the library's T4 would cut",
            "# Not proposed: Wide: no tool with a `Spot` preset has a cone 14 across at its mouth that stays inside it, and the library's T1 came nearest",
        ]
    );
    // It reads and plans with the project, and gouges nothing.
    let written = proposal.applied(&text).unwrap();
    let project = bedev_project::sound(&written, Some(&mill)).unwrap();
    let planned = project.plan().unwrap();
    let found = project.check(&planned, 0.01).unwrap();
    for (run, found) in found.iter().enumerate() {
        let gouges = found.iter().any(|f| matches!(f, Finding::Gouge { .. }));
        assert!(!gouges, "run {run} gouges: {found:?}");
    }
}
