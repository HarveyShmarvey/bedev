//! What `bedev catalogue` finds in a maker's tables, and what it puts
//! into a library.

use std::path::PathBuf;
use std::process::{Command, Output};

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/catalogue");

fn catalogue(words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bedev"))
        .arg("catalogue")
        .arg(format!("{FOLDER}/tools.catalogue"))
        .args(words)
        .output()
        .expect("bedev ran")
}

fn printed(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A library of one tool, in a folder of its own that is gone again when
/// this is dropped.
struct Kept(PathBuf);

impl Kept {
    fn new(name: &str, units: &str) -> Kept {
        let folder = std::env::temp_dir().join(format!("bedev-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let text = format!("version 1\nunits {units}\n\ntool T1 Endmill(dia=12)\n");
        std::fs::write(folder.join("library.txt"), text).expect("written");
        Kept(folder)
    }

    fn file(&self) -> String {
        self.0.join("library.txt").display().to_string()
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.0.join("library.txt")).expect("read")
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_tools_asked_for_are_listed_in_the_unit_asked_with_the_shortest_flutes_first() {
    let said = printed(&catalogue(&[
        "--kind", "Endmill", "--dia", "0.25", "--corner", "0", "--units", "inch",
    ]));
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 3, "{said}");
    assert!(lines[0].starts_with(
        "M_2  Endmill(dia=0.25, flute_len=0.375, shank_dia=0.25, neck_dia=0.237, neck_len=1.125)"
    ));
    assert!(lines[1].starts_with("M_1  Endmill(dia=0.25, flute_len=0.75, shank_dia=0.25)"));
    assert_eq!(lines[2], "2 tools are what is asked");

    // A drill is found in millimetres, and the row with no size is said
    // to be left out.
    let said = printed(&catalogue(&[
        "--kind", "Drill", "--dia", "3.4", "--flutes", "30",
    ]));
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        lines,
        [
            "# drills.csv: 1 row states no diameter in the column named and is left out",
            "D2  Drill(dia=3.4, point=140, flute_len=31, shank_dia=4)  # LONG, 5D",
            "1 tool is what is asked",
        ]
    );
    let said = printed(&catalogue(&["--dia", "99"]));
    assert!(said.ends_with("no tool of the catalogue is what is asked\n"));
}

#[test]
fn a_tool_taken_is_written_into_the_library_in_its_unit_and_nothing_else_changes() {
    for (units, line) in [
        (
            "mm",
            "tool T2 Endmill(dia=6.35, corner_radius=0.762, flute_len=12.7, shank_dia=6.35, note=\"M_3: CORNER RADIUS END MILL FOR STEEL\")\n",
        ),
        (
            "inch",
            "tool T2 Endmill(dia=0.25, corner_radius=0.03, flute_len=0.5, shank_dia=0.25, note=\"M_3: CORNER RADIUS END MILL FOR STEEL\")\n",
        ),
    ] {
        let kept = Kept::new(&format!("catalogue-{units}"), units);
        let before = kept.text();
        printed(&catalogue(&["--take", "M_3", "--library", &kept.file()]));
        assert_eq!(kept.text(), format!("{before}{line}"));
    }
}

#[test]
fn a_tool_that_is_not_what_is_asked_is_not_taken_and_the_library_is_left_as_it_was() {
    let kept = Kept::new("catalogue-none", "mm");
    let before = kept.text();
    let out = catalogue(&["--dia", "3.4", "--take", "M_3", "--library", &kept.file()]);
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("no tool `M_3` is what is asked"), "{said}");
    assert_eq!(kept.text(), before);
    // What is not written as the usage says is answered with the usage.
    let out = catalogue(&["--kind", "Tap"]);
    assert_eq!(out.status.code(), Some(2));
}
