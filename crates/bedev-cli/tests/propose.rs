//! What `bedev propose` says of a library with lines that do not read,
//! and of a project of a version this build does not read.

use std::process::{Command, Output};

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/unread");

fn propose(part: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bedev"))
        .arg("propose")
        .arg(format!("{FOLDER}/{part}"))
        .arg("--library")
        .arg(format!("{FOLDER}/library.txt"))
        .output()
        .expect("bedev ran")
}

#[test]
fn a_library_line_that_does_not_read_is_said_and_the_rest_is_proposed_from() {
    let out = propose("plate.part");
    let (printed, said) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{said}");
    // Each line left out is said with the library's file and its line.
    let left_out: Vec<&str> = said
        .lines()
        .filter(|line| line.ends_with(": this is left out of the library"))
        .collect();
    assert_eq!(left_out.len(), 2, "{said}");
    assert!(left_out[0].contains("library.txt: line 6: there is no `dai` here"));
    assert!(left_out[1].contains("library.txt: line 10: the value of `feed` is not what it holds"));
    // The tool and the preset that read are proposed with.
    assert!(
        printed.contains("tool T5 Endmill(dia=10, flute_len=22)"),
        "{printed}"
    );
    assert!(
        printed.contains("run Pocket(setup=Top, tool=T5, floor=Floor"),
        "{printed}"
    );
}

#[test]
fn a_project_of_a_later_version_is_refused_for_its_version() {
    let out = propose("newer.part");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        said.contains(
            "newer.part: line 1: this is written as version 2, and this build reads no later than version 1"
        ),
        "{said}"
    );
}
