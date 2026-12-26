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
        "touch_stretches",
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
    assert_eq!(doc.as_object().expect("fields").len(), 11);
    assert_eq!(doc["touch_stretches"].as_array().map(Vec::len), Some(0));
    assert_eq!(doc["leftover"]["stands"].as_array().map(Vec::len), Some(0));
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
        if sentence.starts_with("no rest material") {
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

/// The number a field holds.
#[test]
fn a_document_is_the_same_bytes_on_every_platform() {
    // One with findings, times, air and places left standing, and one
    // that names files in a folder.
    let case = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bedev-oracle/cases/profile_pocket_rough.part"
    );
    let rough = std::fs::read_to_string(case).expect("the case");
    for (name, project) in [("bytes", DRILLED), ("bytes_rough", rough.as_str())] {
        let dir = folder(name, project);
        let out = bedev("check", &dir, &["--json"]);
        let written = text(&out.stdout);
        assert!(json(&out).is_object());
        // Lines end as they do everywhere, and nothing in it is a path
        // spelled the way one platform spells it: no backslash at all,
        // and so no escape either.
        assert!(!written.contains('\r'), "{written}");
        assert!(!written.contains('\\'), "{written}");
        assert!(written.ends_with('\n') && !written.ends_with("\n\n"));
        // The folder it was run in is not in it.
        let folder = dir.to_string_lossy().replace('\\', "/");
        assert!(!written.replace('\\', "/").contains(&folder), "{written}");
    }
}

fn number(value: &serde_json::Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("a number: {value}"))
}

/// Minutes as the lines say them.
fn clock(minutes: f64) -> String {
    let tenths = (minutes.max(0.0) * 600.0).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

#[test]
fn a_document_says_each_runs_time_and_every_stretch_of_air_as_the_lines_count_them() {
    // A pocket and then its walls, which the pocket's tool already cut.
    let case = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bedev-oracle/cases/profile_pocket_rough.part"
    );
    let dir = folder("times", &std::fs::read_to_string(case).expect("the case"));
    let out = bedev("check", &dir, &["--json"]);
    assert!(out.stderr.is_empty(), "{}", text(&out.stderr));
    let doc = json(&out);
    assert_eq!(doc["version"], 1);
    let lines = text(&bedev("check", &dir, &[]).stdout);
    let runs = doc["runs"].as_array().expect("runs");
    assert!(!runs.is_empty());
    let mut in_air = 0;
    for run in runs {
        // The stretches are in the path's order, none over another, and
        // together they are all that meets no material.
        let air = &run["air"];
        let stretches = air["stretches"].as_array().expect("stretches");
        in_air += stretches.len();
        let (mut length, mut minutes, mut longest) = (0.0, 0.0, 0.0_f64);
        let mut from = 0;
        for stretch in stretches {
            let (first, last) = (stretch["first"].as_u64(), stretch["last"].as_u64());
            let (first, last) = (first.expect("a step"), last.expect("a step"));
            assert!(from <= first && first <= last, "{stretch}");
            from = last;
            length += number(&stretch["length"]);
            minutes += number(&stretch["minutes"]);
            longest = longest.max(number(&stretch["length"]));
        }
        assert!(
            (length - number(&air["air"]["length"])).abs() < 1e-6,
            "{air}"
        );
        assert!(
            (minutes - number(&air["air"]["minutes"])).abs() < 1e-6,
            "{air}"
        );
        match air["longest"].as_object() {
            Some(_) => {
                assert!(stretches.contains(&air["longest"]), "{air}");
                assert_eq!(number(&air["longest"]["length"]), longest);
                // The line says the same lengths.
                let said = format!(
                    "{:.3} of {:.3} mm of its cuts meet no material",
                    length,
                    number(&air["cuts"]["length"])
                );
                let line = format!("line {}: {said}", run["line"]);
                assert!(lines.contains(&line), "{line}\n{lines}");
            }
            None => assert!(stretches.is_empty(), "{air}"),
        }
    }
    assert!(in_air > 0, "{lines}");
    // The runs of a setup's program take together what the program is
    // said to take.
    for setup in doc["setups"].as_array().expect("setups") {
        let of = |run: &&serde_json::Value| run["setup"] == setup["setup"];
        let times: Vec<&serde_json::Value> = runs.iter().filter(of).map(|r| &r["time"]).collect();
        assert!(!times.is_empty());
        let whole = &setup["time"];
        let sum = |field: &str| times.iter().map(|time| number(&time[field])).sum::<f64>();
        for field in ["known", "cutting"] {
            assert!((sum(field) - number(&whole[field])).abs() < 1e-6, "{field}");
        }
        let untimed: u64 = times
            .iter()
            .map(|t| t["untimed"].as_u64().expect("it"))
            .sum();
        assert_eq!(Some(untimed), whole["untimed"].as_u64());
        let changed = times.iter().filter(|time| time["tool_change"] == "changed");
        assert_eq!(Some(changed.count() as u64), whole["tool_changes"].as_u64());
        for time in &times {
            let kept = time["tool_change"] == "kept";
            assert!(kept || time["tool_change"] == "changed", "{time}");
            // A tool that is kept takes no time to change.
            assert!(!kept || time["tool_changing"] == 0, "{time}");
            // Where no rate is stated nothing of a reposition is known.
            let rapid = time["rapid"].is_null();
            assert_eq!(rapid, whole["rapid"].is_null(), "{time}");
            // The turns are part of the repositioning that counts them.
            let turns = ["turn_before", "turn_after"].map(|turn| time[turn].as_f64());
            if let (Some(rapid), [before, after]) = (time["rapid"].as_f64(), turns) {
                assert!(before.unwrap_or(0.0) + after.unwrap_or(0.0) <= rapid + 1e-9);
            }
            assert_eq!(time.as_object().map(|fields| fields.len()), Some(8));
        }
        // The line says the cutting the runs add up to.
        let said = format!(
            "setup `{}`: {}",
            setup["setup"].as_str().expect("a name"),
            whole["said"].as_str().expect("said")
        );
        assert!(lines.contains(&said), "{said}\n{lines}");
        assert!(
            said.contains(&format!("cutting {}", clock(sum("cutting")))),
            "{said}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_document_says_each_place_left_standing_with_its_surface_and_why_as_the_lines_do() {
    for (case, kind) in [
        ("pocket_post", "corner"),
        ("profile_pocket_rough", "beyond"),
    ] {
        let file = format!(
            "{}/../bedev-oracle/cases/{case}.part",
            env!("CARGO_MANIFEST_DIR")
        );
        let dir = folder(case, &std::fs::read_to_string(file).expect("the case"));
        let doc = json(&bedev("check", &dir, &["--json"]));
        let lines = text(&bedev("check", &dir, &[]).stdout);
        let left = &doc["leftover"];
        let stands = left["stands"].as_array().expect("stands");
        let places = left["places"].as_array().expect("places");
        assert!(!stands.is_empty() && stands.len() == places.len(), "{left}");
        for (stands, place) in stands.iter().zip(places) {
            assert_eq!(stands["at"], place["at"]);
            assert_eq!(stands["least"], place["thickness"]);
            assert!(number(&stands["least"]) <= number(&stands["thickness"]) + 1e-9);
            // The line says the same numbers, the same surface and the
            // same run.
            let said = stands["said"].as_str().expect("said");
            assert!(
                lines.contains(&format!(
                    "warning: {}: {said}\n",
                    dir.join("plate.part").display()
                )),
                "{said}\n{lines}"
            );
            let at: Vec<f64> = stands["at"]
                .as_array()
                .expect("a place")
                .iter()
                .map(number)
                .collect();
            let begins = format!(
                "{:.3} mm of rest material on `{}` at ({:.3}, {:.3}, {:.3}): ",
                number(&stands["thickness"]),
                stands["surface"].as_str().expect("a surface"),
                at[0],
                at[1],
                at[2]
            );
            assert!(said.starts_with(&begins), "{said}\n{begins}");
            let why = &stands["why"];
            assert_eq!(why["kind"], kind, "{said}");
            assert_eq!(why.as_object().map(|fields| fields.len()), Some(5));
            let run = format!("the run at line {} ", why["line"]);
            assert!(said.contains(&run), "{said}");
            let (field, words) = match kind {
                "corner" => ("dia", "is {} mm across"),
                _ => ("reach", "farther than {} mm from them"),
            };
            let amount = format!("{:.3}", number(&why[field]));
            assert!(said.contains(&words.replace("{}", &amount)), "{said}");
            for other in ["leave", "dia", "reach"] {
                assert_eq!(why[other].is_null(), other != field, "{why}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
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

/// A block faced from above and then bevelled with the table turned 30
/// degrees, with a block held half way through the turn between the two
/// runs where the tool's tip is if the slides stand as `LOW` says.
const TURNED: &str = "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0, gauge_len=120)
setup Top(offset=G54, sits=100 170 -220)
fixture Arm Box(setup=Top, w=20, l=20, h=20, x=290, y=5.3, z=81.4)
frame Skim(origin=0 0 -1, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Skim
    0 0
    60 0
    60 60
    0 60
)
surface Deck Region(loop=Rim)
frame Bevel(origin=0 0 -3.4641016151, normal=0 -1 1.7320508076, u=1 0 0)
curve Edge Loop(frame=Bevel
    0 0
    60 0
    60 6.9282032303
    0 6.9282032303
)
surface Chamfer Region(loop=Edge)
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=1,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Face(setup=Top, tool=T1, on=Chamfer, stepover=6.0, stepdown=3,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

/// The table turns with the spindle well along the first slide from
/// where the runs cut and 30 under the top of the third.
const LOW: &str = "orbit_at X 400\norbit_at Z -30\n";

/// The same with the spindle at the top of the third slide.
const HIGH: &str = "orbit_at X 400\norbit_at Z 0\n";

/// A folder with `TURNED` in it and the tilting mill, which says of
/// where its slides stand while its table turns only these lines.
fn turned(name: &str, orbit_at: &str) -> PathBuf {
    let dir = folder(name, TURNED);
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bedev-oracle/cases/tilting_mill.machine"
    );
    let own = std::fs::read_to_string(file).expect("the machine's file");
    let own: String = own
        .lines()
        .filter(|line| !line.starts_with("orbit_at"))
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(dir.join("tilting_mill.machine"), own + orbit_at).expect("the machine");
    dir
}

#[test]
fn a_fixture_in_the_way_of_a_turn_between_two_runs_is_a_finding() {
    let dir = turned("turn-low", LOW);
    let checked = bedev("check", &dir, &[]);
    assert_eq!(checked.status.code(), Some(3), "{}", text(&checked.stderr));
    let said = text(&checked.stdout);
    let findings: Vec<&str> = said
        .lines()
        .filter(|line| line.starts_with("finding: "))
        .collect();
    let [finding] = findings[..] else {
        panic!("{said}");
    };
    assert!(
        finding.contains("plate.part: line 25: the turn before the run takes the tool's flutes ")
            && finding.contains(" mm into fixture `Arm` at ("),
        "{finding}"
    );
    assert!(
        text(&checked.stderr).ends_with("plate.part: 1 finding\n"),
        "{}",
        text(&checked.stderr)
    );
    let doc = json(&bedev("check", &dir, &["--json"]));
    let found = doc["findings"].as_array().expect("findings");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["kind"], "turn_touch");
    assert_eq!(found[0]["line"], 25);
    assert!(found[0]["step"].is_null());
    assert_eq!(found[0]["part"], "flutes");
    assert_eq!(found[0]["into"], "fixture");
    assert_eq!(found[0]["fixture"], "Arm");
    assert!((found[0]["depth"].as_f64().expect("a depth") - 10.0).abs() < 0.1);
    let sentence = found[0]["said"].as_str().expect("a sentence");
    assert!(
        finding.ends_with(&format!("line 25: {sentence}")),
        "{finding}"
    );
    // No program is written with it unless it is asked for.
    let emitted = bedev("emit", &dir, &[]);
    assert_eq!(emitted.status.code(), Some(3), "{}", text(&emitted.stderr));
    assert!(emitted.stdout.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    // With the spindle 30 higher the tool passes over it.
    let dir = turned("turn-high", HIGH);
    let checked = bedev("check", &dir, &[]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));
    assert!(!text(&checked.stdout).contains("finding: "));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn turns_a_machine_does_not_say_enough_to_follow_are_warned_of_once() {
    let dir = turned("turn-unsaid", "end_at A 0\n");
    let checked = bedev("check", &dir, &[]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));
    let said = text(&checked.stdout);
    let warned: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("a fixture") && line.contains("orbit_at"))
        .collect();
    let [warning] = warned[..] else {
        panic!("{said}");
    };
    // It is said of the machine's file, which is what does not say.
    assert!(warning.starts_with("warning: "), "{warning}");
    assert!(
        warning.ends_with("tilting_mill.machine: the machine does not state `orbit_at`, so whether a tool touches a fixture of setup `Top` while the part turns or the tool moves between runs is not judged"),
        "{warning}"
    );
    let doc = json(&bedev("check", &dir, &["--json"]));
    let warnings = doc["warnings"].as_array().expect("warnings");
    let turns: Vec<_> = warnings
        .iter()
        .filter(|warning| warning["kind"] == "turns_not_judged")
        .collect();
    assert_eq!(turns.len(), 1, "{warnings:?}");
    assert_eq!(turns[0]["setup"], "Top");
    assert!(turns[0]["line"].is_null());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The warnings of a check that are of the machine's own lines: what
/// the lines say, and the document's.
fn own_lines_warnings(dir: &Path) -> (Vec<String>, Vec<serde_json::Value>) {
    let checked = bedev("check", dir, &[]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));
    let said = text(&checked.stdout);
    let own = said
        .lines()
        .filter(|line| line.contains("the machine's own lines move"));
    let doc = json(&bedev("check", dir, &["--json"]));
    let warnings = doc["warnings"].as_array().expect("warnings").iter();
    let of_kind = warnings.filter(|warning| warning["kind"] == "own_lines_not_judged");
    (
        own.map(str::to_string).collect(),
        of_kind.cloned().collect(),
    )
}

#[test]
fn a_machine_whose_own_lines_move_a_slide_to_no_stated_place_is_warned_of_once() {
    // Its lines send the third slide up, and nothing says where to.
    let dir = turned("own-lines-unsaid", "end_at A 0\n");
    let (lines, document) = own_lines_warnings(&dir);
    let [line] = &lines[..] else {
        panic!("{lines:?}");
    };
    // It is said of the machine's file, which is what does not say.
    assert!(line.starts_with("warning: "), "{line}");
    let said = "the machine's own lines move Z and it states no `orbit_at` for it, so whether they keep it within its limits is not judged";
    assert!(
        line.ends_with(&format!("tilting_mill.machine: {said}")),
        "{line}"
    );
    let [warning] = &document[..] else {
        panic!("{document:?}");
    };
    assert_eq!(warning["said"], said);
    assert!(warning["setup"].is_null() && warning["line"].is_null());
    let _ = std::fs::remove_dir_all(&dir);
    // Said where, there is nothing to warn of.
    let dir = turned("own-lines-said", "orbit_at Z 0\nend_at A 0\n");
    assert_eq!(own_lines_warnings(&dir), (Vec::new(), Vec::new()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_fixture_in_the_way_of_a_move_clear_of_a_run_is_a_finding_of_its_own_kind() {
    // An arm over where the first run ends, higher than the run goes.
    let dir = turned("move-clear", "orbit_at Z 0\n");
    let text_of = TURNED
        .lines()
        .map(|line| match line.starts_with("fixture Arm") {
            true => {
                "fixture Arm Box(setup=Top, w=300, l=300, h=8, x=-120, y=-120, z=60)\n".to_string()
            }
            false => format!("{line}\n"),
        });
    std::fs::write(dir.join("plate.part"), text_of.collect::<String>()).expect("the project");
    let doc = json(&bedev("check", &dir, &["--json"]));
    let found = doc["findings"].as_array().expect("findings");
    let clear: Vec<_> = found
        .iter()
        .filter(|found| found["kind"] == "move_touch")
        .filter(|found| {
            found["said"]
                .as_str()
                .is_some_and(|said| said.starts_with("the move clear of the run takes the tool's "))
        })
        .collect();
    assert!(!clear.is_empty(), "{found:?}");
    assert_eq!(clear[0]["fixture"], "Arm");
    assert_eq!(clear[0]["into"], "fixture");
    assert!(clear[0]["step"].is_null());
    assert!(clear[0]["depth"].as_f64().expect("a depth") > 3.0);
    let emitted = bedev("emit", &dir, &[]);
    assert_eq!(emitted.status.code(), Some(3), "{}", text(&emitted.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What `check` warns of the turn that begins a program.
fn first_turn_warnings(dir: &Path) -> Vec<String> {
    let checked = bedev("check", dir, &[]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));
    let said = text(&checked.stdout);
    let first = |line: &&str| line.contains("the turn that begins the program");
    said.lines().filter(first).map(str::to_string).collect()
}

#[test]
fn the_turn_that_begins_a_program_is_warned_of_as_not_judged_and_stops_nothing() {
    // The bevel alone: the only turn of the program is its first.
    let (first, rest) = TURNED
        .split_once("run Face(setup=Top, tool=T1, on=Deck")
        .expect("two runs");
    let (face, bevel) = rest.split_once("run Face").expect("the second");
    let dir = turned("turn-first", LOW);
    std::fs::write(dir.join("plate.part"), format!("{first}run Face{bevel}")).expect("the project");
    let warned = first_turn_warnings(&dir);
    let [warning] = &warned[..] else {
        panic!("{warned:?}");
    };
    assert!(
        warning.starts_with("warning: ")
            && warning.ends_with("plate.part: the turn that begins the program and the move to its first run are made from where the joints then stand, which the program does not know, so whether a tool touches a fixture of setup `Top` during them is not judged"),
        "{warning}"
    );
    let doc = json(&bedev("check", &dir, &["--json"]));
    let warnings = doc["warnings"].as_array().expect("warnings");
    let first_turn: Vec<_> = warnings
        .iter()
        .filter(|warning| warning["kind"] == "first_turn_not_judged")
        .collect();
    assert_eq!(first_turn.len(), 1, "{warnings:?}");
    assert_eq!(first_turn[0]["setup"], "Top");
    assert_eq!(doc["findings"].as_array().expect("findings").len(), 0);
    let _ = std::fs::remove_dir_all(&dir);
    // A machine with no joint that turns has no such turn.
    let flat = format!("{first}run Face(setup=Top, tool=T1, on=Deck{face}")
        .replace("tilting_mill.machine", "mill.machine");
    let dir = folder("turn-none", &flat);
    assert_eq!(first_turn_warnings(&dir), [] as [String; 0]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Walls round a half disc whose round turns through half a turn at
/// their foot and through less at their top, an arc about `centre`, in a
/// blank whose cells are 24 / 256, with the stock faced down to their
/// top.
fn half_disc(centre: f64) -> String {
    format!(
        "\
units mm
machine \"mill.machine\"
stock Box(w=24, l=24, h=12, x=-12, y=-12, z=12)
tool T1 Endmill(dia=10, flute_len=25)
setup Top(offset=G54, sits=100 170 -220)
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base
    -10 0
    10 0
    arc 0 0 ccw
)
curve Lip Loop(frame=Rim
    -10 0
    10 0
    arc 0 {centre} ccw
)
curve Square Loop(frame=Rim
    -12 -12
    12 -12
    12 12
    -12 12
)
surface Outer Ruled(low=Foot, high=Lip, side=outside)
surface Deck Region(loop=Square)
run Face(setup=Top, tool=T1, on=Deck, stepover=6, stepdown=2, feed=800, plunge=300, lift=5,
         spindle=3000, coolant=on)
"
    )
}

#[test]
fn walls_unsteady_by_a_cell_or_more_are_warned_of_and_stop_nothing() {
    let unsteady = |name: &str, centre: f64| -> (Vec<String>, Vec<serde_json::Value>) {
        let dir = folder(name, &half_disc(centre));
        let checked = bedev("check", &dir, &[]);
        assert_eq!(checked.status.code(), Some(0), "{}", text(&checked.stderr));
        let said = text(&checked.stdout);
        let lines = said.lines().filter(|line| line.contains("is unsteady by"));
        let lines: Vec<String> = lines.map(str::to_string).collect();
        let doc = json(&bedev("check", &dir, &["--json"]));
        let warnings = doc["warnings"].as_array().expect("warnings").iter();
        let of_kind = warnings.filter(|warning| warning["kind"] == "unsteady_walls");
        let of_kind = of_kind.cloned().collect();
        let _ = std::fs::remove_dir_all(&dir);
        (lines, of_kind)
    };
    let (lines, document) = unsteady("unsteady", -20.0);
    let ([line], [warning]) = (&lines[..], &document[..]) else {
        panic!("{lines:?} {document:?}");
    };
    // It is said of the project's file, by the line of the walls.
    assert!(line.starts_with("warning: "), "{line}");
    let said = "the arcs of `Outer` turn through different angles at its two loops, so how far a point is from it is unsteady by 0.126 mm, no less than the stock's cells of 0.094 mm, and the finished part may be drawn with gaps there";
    assert!(
        line.ends_with(&format!("plate.part: line 24: {said}")),
        "{line}"
    );
    assert_eq!(warning["said"], said);
    assert_eq!(warning["line"], 24);
    assert!(warning["setup"].is_null());
    // Walls unsteady by less than a cell are surely drawn closed.
    assert_eq!(unsteady("steadier", -5.0), (Vec::new(), Vec::new()));
}
