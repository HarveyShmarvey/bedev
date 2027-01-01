//! What `bedev tools check` says of a text of tools from makers.

use std::process::Command;

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tools");

#[test]
fn each_row_that_is_unfit_is_said_with_its_line_and_why_and_the_count_of_both() {
    let file = format!("{FOLDER}/makers.tools");
    let out = Command::new(env!("CARGO_BIN_EXE_bedev"))
        .args(["tools", "check", &file])
        .output()
        .expect("bedev ran");
    // A text with a row that is unfit is not a success.
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<String> = said.lines().map(|l| l.replace(&file, "F")).collect();
    assert_eq!(
        lines,
        [
            "unfit: F: line 10: `B-34L` `shank_dia` is not between a quarter of `dia` and eight times it",
            "unfit: F: line 11: `A-T` no kind of tool is `TaperMill`",
            "look: F: line 9: `B-34` its source was read from a page and the row is not `checked`",
            "F: 2 rows are fit and 2 rows are not",
        ]
    );
    let out = Command::new(env!("CARGO_BIN_EXE_bedev"))
        .args(["tools", "list", &file])
        .output()
        .expect("bedev ran");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn a_fit_tool_is_put_into_a_library_and_an_unfit_one_is_not() {
    let file = format!("{FOLDER}/makers.tools");
    let library = std::env::temp_dir().join(format!("bedev-tools-take-{}.txt", std::process::id()));
    std::fs::write(&library, "units mm\n\ntool T1 Drill(dia=5, point=118, flute_len=30)\ntool T2 Drill(dia=5, point=1)\n").expect("written");
    let take = |more: &[&str]| {
        let place = library.to_str().expect("a path");
        let mut args = vec!["tools", "take", file.as_str()];
        args.extend(more);
        args.extend(["--library", place]);
        let out = Command::new(env!("CARGO_BIN_EXE_bedev"))
            .args(args)
            .output()
            .expect("bedev ran");
        let said = [out.stdout, out.stderr].concat();
        (
            out.status.code(),
            String::from_utf8_lossy(&said).to_string(),
        )
    };
    // `T2` is written there, though it is no tool the library reads.
    let (code, said) = take(&["A-6"]);
    assert_eq!(code, Some(0), "{said}");
    let tool = "tool T3 Endmill(dia=6, overall_len=63, shank_dia=6, flute_len=12, flute_count=3, note=\"Acme A-6; aluminum\")";
    assert!(said.starts_with(tool), "{said}");
    let (code, said) = take(&["B-34", "--name", "T9"]);
    assert_eq!(code, Some(0), "{said}");
    let held = std::fs::read_to_string(&library).expect("read");
    assert!(held.contains(tool), "{held}");
    assert!(held.contains("tool T9 Drill(") && held.contains("note=\"Bolt B-34; not checked\""));
    // What is refused leaves the library as it was.
    for (more, why) in [
        (&["B-34L"][..], "is unfit"),
        (&["A-6", "--name", "T9"], "has a tool `T9` already"),
        (&["A-6", "--maker", "Bolt"], "of that maker"),
        (&["Z"], "no tool is `Z`"),
    ] {
        let (code, said) = take(more);
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains(why), "{said}");
    }
    assert_eq!(std::fs::read_to_string(&library).expect("read"), held);
    std::fs::remove_file(&library).expect("removed");
}

#[test]
fn a_seated_tool_is_checked_with_its_holder_as_drawn_and_what_is_worked_out() {
    let file = format!("{FOLDER}/held.part");
    let check = |file: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_bedev"))
            .args(["check", file])
            .output()
            .expect("bedev ran");
        let said = [out.stdout, out.stderr].concat();
        (
            out.status.success(),
            String::from_utf8_lossy(&said).to_string(),
        )
    };
    // Its holder and its gauge length are known, so nothing is left
    // unjudged for want of them, and Z is within the machine's travel.
    let (ok, said) = check(&file);
    assert!(ok, "{said}");
    assert!(!said.contains("does not state"), "{said}");
    assert!(!said.contains("past its limit"), "{said}");

    // Seated so deep that it stands out less than the cut is deep, the
    // holder's nose goes into what the tool left standing beside it.
    let text = std::fs::read_to_string(&file).expect("read");
    let deep = format!("{FOLDER}/held-deep-{}.part", std::process::id());
    std::fs::write(&deep, text.replace("seated=28", "seated=52")).expect("written");
    let (ok, said) = check(&deep);
    std::fs::remove_file(&deep).expect("removed");
    assert!(!ok, "{said}");
    assert!(said.contains("the tool's holder"), "{said}");
    assert!(said.contains("into the stock"), "{said}");
}
