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
