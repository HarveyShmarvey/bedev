//! A project never names its library, and nothing that reads or plans a
//! project reads one. The library's file is named by the environment, so
//! this stands apart from the crate's other tests.

use bedev_project::{library_place, Library, Project, LIBRARY_PLACE};

const PROJECT: &str = "\
units mm
stock Box(w=100, l=100, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=10, flute_len=22)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep, 20 20, 80 20, 80 80, 20 80)
surface Floor Region(loop=Rim)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, stepdown=2.5,
           direction=climb, entry=plunge, feed=800, plunge=300, lift=5,
           spindle=3000, coolant=on)
";

/// A library whose every item, were it read, would change the run.
const LIBRARY: &str = "\
units mm
tool T5 Endmill(dia=6, flute_len=12)
preset Rough Pocket(tool=T5, stepover=1, stepdown=1, direction=conventional,
                    entry=plunge, feed=100, plunge=50, lift=9, spindle=9000, coolant=off)
";

#[test]
fn planning_a_project_is_the_same_whatever_library_the_environment_names() {
    let project = Project::read(PROJECT).expect("reads");
    let without: Vec<_> = project
        .plan()
        .expect("plans")
        .into_iter()
        .map(|p| p.path)
        .collect();

    let folder = std::env::temp_dir().join(format!("bedev-library-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let file = folder.join("library.txt");
    std::fs::write(&file, LIBRARY).expect("written");
    Library::read(LIBRARY).expect("the library reads");
    std::env::set_var(LIBRARY_PLACE, &file);
    assert_eq!(library_place(), Some(file.clone()));

    let read = Project::read(PROJECT).expect("reads");
    assert_eq!(read, project);
    let with: Vec<_> = read
        .plan()
        .expect("plans")
        .into_iter()
        .map(|p| p.path)
        .collect();
    assert_eq!(with, without);
    std::env::remove_var(LIBRARY_PLACE);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_project_cannot_name_a_library_or_hold_a_preset() {
    for line in ["library \"library.txt\"", "preset Rough Pocket(stepover=1)"] {
        let text = format!("{PROJECT}{line}\n");
        assert!(Project::read(&text).is_err(), "{line}");
    }
}
