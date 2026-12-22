//! What `bedev check` says, and that it says what `bedev emit` says.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A plate with a hole drilled through it and one that is not, each with
/// walls that say it, in two setups.
const DRILLED: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=60, l=40, h=12, x=0, y=0, z=0)
tool T3 Drill(dia=4.0, point=118, flute_len=30)
tool T4 Drill(dia=6.0, point=90, flute_len=28)
setup Top(offset=G54, sits=100 170 -220)
setup Again(offset=G55, sits=100 170 -220)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve H1 Circle(frame=Deck, centre=10 10, dia=4)
curve Mid Circle(frame=Deck, centre=30 20, dia=6)
surface One Extrude(loop=H1, low=-12, high=0, side=inside)
surface Blind Extrude(loop=Mid, low=-7, high=0, side=inside, point=90)
run Drill(setup=Top, tool=T3, holes=H1, depth=13, peck=4, back=0.5,
          feed=120, lift=5, spindle=4000, coolant=on)
run Drill(setup=Again, tool=T4, holes=Mid, depth=7, feed=150, lift=5,
          spindle=2500, coolant=off)
";

/// The walls of the first hole. Without them the drill cuts what the
/// part keeps.
const WALLS: &str = "surface One Extrude(loop=H1, low=-12, high=0, side=inside)\n";

const MACHINE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../bedev-oracle/cases/mill.machine"
);

/// An empty folder of the test's own, with the machine in it and the
/// project's text as `plate.part`.
fn folder(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bedev-check-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    std::fs::copy(MACHINE, dir.join("mill.machine")).expect("the machine");
    std::fs::write(dir.join("plate.part"), text).expect("the project");
    dir
}

fn bedev(command: &str, dir: &Path, words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bedev"))
        .arg(command)
        .arg(dir.join("plate.part"))
        .args(words)
        .output()
        .expect("bedev ran")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("text")
}

/// The names of what a folder holds, in order.
fn held(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).expect("a folder");
    let name = |e: std::io::Result<std::fs::DirEntry>| {
        e.expect("an entry")
            .file_name()
            .into_string()
            .expect("a name")
    };
    let mut names: Vec<String> = entries.map(name).collect();
    names.sort();
    names
}

/// The document `check --json` printed.
fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).expect("JSON")
}

#[test]
fn a_check_says_what_emit_says_and_writes_nothing() {
    let dir = folder("same", DRILLED);
    let checked = bedev("check", &dir, &[]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));
    assert!(checked.stderr.is_empty(), "{}", text(&checked.stderr));
    // Every line `emit --report` says of both setups, in its order.
    let nc = dir.join("nc");
    let emitted = bedev(
        "emit",
        &dir,
        &["--report", "--out", nc.to_str().expect("a path")],
    );
    assert_eq!(emitted.status.code(), Some(0), "{}", text(&emitted.stderr));
    let said = text(&checked.stdout);
    assert_eq!(said, text(&emitted.stderr));
    for word in ["checked: ", "warning: ", "report: ", "time: "] {
        assert!(said.lines().any(|line| line.starts_with(word)), "{said}");
    }
    let times = said.lines().filter(|line| line.starts_with("time: "));
    assert_eq!(times.count(), 2, "{said}");
    // Nothing but the programs `emit` wrote is in the folder.
    std::fs::remove_dir_all(&nc).expect("removed");
    assert_eq!(held(&dir), ["mill.machine", "plate.part"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_check_with_a_finding_says_it_and_ends_as_emit_does() {
    let dir = folder("found", &DRILLED.replace(WALLS, ""));
    let checked = bedev("check", &dir, &[]);
    assert_eq!(checked.status.code(), Some(3), "{}", text(&checked.stderr));
    let said = text(&checked.stdout);
    let findings: Vec<&str> = said
        .lines()
        .filter(|line| line.starts_with("finding: "))
        .collect();
    assert!(!findings.is_empty(), "{said}");
    assert!(findings[0].contains("into the finished part"), "{said}");
    // The rest is still said: a check stops at nothing it finds.
    assert_eq!(
        said.lines().filter(|l| l.starts_with("time: ")).count(),
        2,
        "{said}"
    );
    let counted = format!("plate.part: {} findings\n", findings.len());
    assert!(
        text(&checked.stderr).ends_with(&counted),
        "{}",
        text(&checked.stderr)
    );
    // As JSON it ends the same, with each finding typed.
    let out = bedev("check", &dir, &["--json"]);
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    let doc = json(&out);
    let found = doc["findings"].as_array().expect("findings");
    assert_eq!(found.len(), findings.len());
    for (found, line) in found.iter().zip(&findings) {
        assert_eq!(found["kind"], "gouge");
        // The run is a line higher with the walls gone.
        assert_eq!(found["line"], 12);
        assert!(found["depth"].as_f64().expect("a depth") > 0.01);
        assert_eq!(found["at"].as_array().expect("a place").len(), 3);
        let said = found["said"].as_str().expect("a sentence");
        assert!(line.ends_with(&format!("line 12: {said}")), "{line}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every sentence a document holds: the value of each `said`.
fn sentences(value: &serde_json::Value, into: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(fields) => {
            for (name, value) in fields {
                match value.as_str() {
                    Some(said) if name == "said" => into.push(said.to_string()),
                    _ => sentences(value, into),
                }
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|item| sentences(item, into)),
        _ => {}
    }
}

#[test]
fn a_check_as_json_is_one_document_that_says_what_the_lines_say() {
    let dir = folder("json", DRILLED);
    let out = bedev("check", &dir, &["--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(out.stderr.is_empty(), "{}", text(&out.stderr));
    let doc = json(&out);
    // Its fields are in the order they are documented in.
    let written = text(&out.stdout);
    let mut from = 0;
    for name in [
        "version",
        "project",
        "machine",
        "checked",
        "findings",
        "warnings",
        "leftover",
        "air_held_to",
        "runs",
        "setups",
    ] {
        let field = format!("\n  \"{name}\": ");
        let at = written[from..].find(&field);
        from += at.unwrap_or_else(|| panic!("{name} in its place: {written}"));
    }
    assert_eq!(doc.as_object().expect("fields").len(), 10);
    assert_eq!(doc["version"], 1);
    // It names its files without their folders, so it is the same
    // wherever the project is.
    assert_eq!(doc["project"], "plate.part");
    assert_eq!(doc["machine"], "mill.machine");
    assert!(!written.contains(dir.to_str().expect("a path")));
    assert_eq!(doc["checked"]["tolerance"], 0.01);
    assert_eq!(doc["checked"]["cell"], 60.0 / 256.0);
    assert_eq!(doc["findings"].as_array().map(Vec::len), Some(0));
    assert_eq!(doc["leftover"]["cells"], 0);
    let runs = doc["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0]["line"], 13);
    assert_eq!(runs[0]["kind"], "Drill");
    assert_eq!(runs[0]["cuts"], "H1");
    assert_eq!(runs[0]["setup"], "Top");
    assert_eq!(runs[1]["tool"], "T4");
    for run in runs {
        // What meets no material is part of what is cut.
        let air = &run["air"];
        let length = |of: &str| air[of]["length"].as_f64().expect("a length");
        assert!(length("air") <= length("cuts"), "{air}");
        assert!(run["engagement"]["axial"]["amount"].as_f64().expect("deep") > 0.0);
    }
    let setups = doc["setups"].as_array().expect("setups");
    assert_eq!(setups.len(), 2);
    assert_eq!(setups[1]["setup"], "Again");
    // The machine states no rate, and what is not known is no number.
    let time = &setups[0]["time"];
    assert!(time["rapid"].is_null() && time["tool_changing"].is_null());
    assert_eq!(time["known"], time["cutting"]);
    assert_eq!(time["tool_changes"], 1);
    // Every sentence of it is one the lines say, and it says them all.
    let lines = text(&bedev("check", &dir, &[]).stdout);
    let mut said = Vec::new();
    sentences(&doc, &mut said);
    for sentence in &said {
        // That nothing is left standing is no warning, so no line.
        if sentence.starts_with("nothing is left standing") {
            continue;
        }
        assert!(lines.contains(sentence.as_str()), "{sentence}\n{lines}");
    }
    let held_to = doc["air_held_to"].as_str().expect("a sentence");
    assert!(lines.contains(held_to), "{lines}");
    assert!(said.len() + 1 >= lines.lines().count(), "{lines}");
    // The same project gives the same bytes.
    assert!(bedev("check", &dir, &["--json"]).stdout == out.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_check_that_cannot_be_made_says_why_and_no_document() {
    let dir = folder("refused", &DRILLED.replace("dia=4.0,", "dia=40.0,"));
    for words in [&[][..], &["--json"][..]] {
        let out = bedev("check", &dir, words);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
        assert!(out.stdout.is_empty());
        assert!(
            text(&out.stderr).starts_with("bedev check: "),
            "{}",
            text(&out.stderr)
        );
    }
    let out = bedev("check", &dir, &["--setup", "Top"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).starts_with("usage: cargo bedev check "));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_command_listed_is_built() {
    let run = |word: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_bedev")).arg(word).output();
        out.expect("bedev ran")
    };
    let help = text(&run("help").stdout);
    assert!(help.contains("\n  check "), "{help}");
    for gone in ["plan", "simulate", "verify"] {
        assert!(!help.contains(&format!("\n  {gone} ")), "{help}");
        let out = run(gone);
        assert_eq!(out.status.code(), Some(2));
        assert!(
            text(&out.stderr).contains(&format!("unknown command `{gone}`")),
            "{}",
            text(&out.stderr)
        );
    }
}
