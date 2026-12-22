//! What `bedev compare` says of two programs `bedev emit` wrote.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");

/// An empty folder of the test's own, with the machine in it.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bedev-compare-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let machine = Path::new(CASES).join("mill.machine");
    std::fs::copy(machine, dir.join("mill.machine")).expect("the machine");
    dir
}

fn bedev(words: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bedev"))
        .args(words)
        .output()
        .expect("bedev ran")
}

/// Writes the plate's text as the project and its program to a folder
/// of this name beside it, and gives the program's file.
fn written(dir: &Path, into: &str, text: &str) -> PathBuf {
    let part = dir.join("plate.part");
    std::fs::write(&part, text).expect("the project");
    let out = dir.join(into);
    let emitted = bedev(&[
        "emit".as_ref(),
        part.as_ref(),
        "--out".as_ref(),
        out.as_ref(),
    ]);
    assert!(emitted.status.success(), "{emitted:?}");
    out.join("plate.Top.nc")
}

fn compared(dir: &Path, old: &Path, new: &Path, machine: &str) -> Output {
    let machine = dir.join(machine);
    bedev(&[
        "compare".as_ref(),
        old.as_ref(),
        new.as_ref(),
        "--machine".as_ref(),
        machine.as_ref(),
    ])
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("text")
}

#[test]
fn a_compare_says_which_run_changed_and_ends_well_whether_or_not_any_did() {
    let dir = folder("feeds");
    let plate = std::fs::read_to_string(Path::new(CASES).join("drilled_plate.part")).expect("it");
    let old = written(&dir, "old", &plate);
    let new = written(&dir, "new", &plate.replace("feed=150", "feed=125"));

    let same = compared(&dir, &old, &old, "mill.machine");
    assert_eq!(same.status.code(), Some(0), "{same:?}");
    let said = text(&same.stdout);
    let lines: Vec<&str> = said.lines().collect();
    assert!(
        lines[0].starts_with("compared: ")
            && lines[0].ends_with(": the programs are the same, byte for byte"),
        "{said}"
    );
    assert_eq!(lines[1], "run 1 DRILL H1 H2 H3 H4 T3: the same");
    assert_eq!(lines[2], "run 2 DRILL MIDDLE T4: the same");
    assert_eq!(lines.len(), 3);

    // A machine whose text is another and whose words read the program
    // all the same compares it, and says its text is another.
    let arcs = Path::new(CASES).join("arc_mill.machine");
    std::fs::copy(arcs, dir.join("arcs.machine")).expect("the machine");
    let said = text(&compared(&dir, &old, &old, "arcs.machine").stdout);
    assert_eq!(
        said.lines().nth(1),
        Some("header: the old program was written from another text of the machine than the one it is read with here")
    );

    let differs = compared(&dir, &old, &new, "mill.machine");
    assert_eq!(differs.status.code(), Some(0), "{differs:?}");
    let said = text(&differs.stdout);
    let lines: Vec<&str> = said.lines().collect();
    assert!(
        lines[0].ends_with(": the programs differ: 1 run changed"),
        "{said}"
    );
    assert!(lines[1].starts_with("header: only the old program says `PROJECT PLATE.PART "));
    assert!(lines[2].starts_with("header: only the new program says `PROJECT PLATE.PART "));
    assert_eq!(lines[3], "run 1 DRILL H1 H2 H3 H4 T3: the same");
    assert!(
        lines[4].starts_with("run 2 DRILL MIDDLE T4: changed: feeds only: ")
            && lines[4].contains(", 150.000 then 125.000; "),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_compare_refuses_a_program_of_another_machine_and_a_file_that_is_no_program() {
    let dir = folder("refused");
    let plate = std::fs::read_to_string(Path::new(CASES).join("drilled_plate.part")).expect("it");
    let old = written(&dir, "old", &plate);
    // Another machine begins its programs with another line.
    let mill = std::fs::read_to_string(dir.join("mill.machine")).expect("the machine");
    let other = mill.replace("start \"G21\"", "start \"G71\"");
    assert_ne!(other, mill);
    std::fs::write(dir.join("other.machine"), other).expect("the machine");
    let other = compared(&dir, &old, &old, "other.machine");
    assert_eq!(other.status.code(), Some(1), "{other:?}");
    assert!(other.stdout.is_empty());
    let why = text(&other.stderr);
    assert!(why.starts_with("bedev compare: "), "{why}");
    assert!(
        why.contains("the old program is not read with this machine's words: line "),
        "{why}"
    );

    let part = dir.join("plate.part");
    let none = compared(&dir, &old, &part, "mill.machine");
    assert_eq!(none.status.code(), Some(1), "{none:?}");
    assert!(text(&none.stderr).contains("the new program is not read with this machine's words"));

    let usage = bedev(&["compare".as_ref(), old.as_ref()]);
    assert_eq!(usage.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
