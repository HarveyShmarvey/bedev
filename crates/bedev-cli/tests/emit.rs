//! What `bedev emit` refuses, and what it leaves on the disk when it does.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A plate with two holes drilled through it and one that is not, each
/// with walls that say it, in two setups.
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
curve H2 Circle(frame=Deck, centre=50 30, dia=4)
curve Mid Circle(frame=Deck, centre=30 20, dia=6)
surface One Extrude(loop=H1, low=-12, high=0, side=inside)
surface Two Extrude(loop=H2, low=-12, high=0, side=inside)
surface Blind Extrude(loop=Mid, low=-7, high=0, side=inside, point=90)
run Drill(setup=Top, tool=T3, holes=H1 H2, depth=13, peck=4, back=0.5,
          feed=120, lift=5, spindle=4000, coolant=on)
run Drill(setup=Again, tool=T4, holes=Mid, depth=7, feed=150, lift=5,
          spindle=2500, coolant=off)
";

/// The walls of the first hole. Without them the drill cuts what the
/// part keeps.
const WALLS: &str = "surface One Extrude(loop=H1, low=-12, high=0, side=inside)\n";

/// The first drill. One this wide fits no hole, so no run is planned.
const DRILL: &str = "tool T3 Drill(dia=4.0,";

const MACHINE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../bedev-oracle/cases/mill.machine"
);

/// An empty folder of the test's own, with the machine in it and the
/// project's text as `plate.part`.
fn folder(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bedev-emit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    std::fs::copy(MACHINE, dir.join("mill.machine")).expect("the machine");
    std::fs::write(dir.join("plate.part"), text).expect("the project");
    dir
}

fn emit(dir: &Path, words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bedev"))
        .arg("emit")
        .arg(dir.join("plate.part"))
        .args(words)
        .output()
        .expect("bedev ran")
}

fn said(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The names of what a folder holds, in order.
fn held(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .into_string()
                    .expect("a name")
            })
            .collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names
}

#[test]
fn a_program_with_a_gouge_is_not_written_unless_asked_for() {
    let dir = folder("gouge", &DRILLED.replace(WALLS, ""));
    let out = emit(&dir, &["--setup", "Top"]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(out.stdout.is_empty());
    assert!(
        said(&out).contains("into the finished part"),
        "{}",
        said(&out)
    );
    assert!(
        said(&out).contains("4 findings, so no program is written; `--with-findings`"),
        "{}",
        said(&out)
    );
    // The setup that has no finding is refused with it.
    let out = emit(&dir, &["--setup", "Again"]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    // Nothing is written to a folder either.
    let nc = dir.join("nc");
    let out = emit(&dir, &["--out", nc.to_str().expect("a path")]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert_eq!(held(&nc), Vec::<String>::new());
    // Asked for, the program is written and the finding still said.
    let out = emit(&dir, &["--setup", "Top", "--with-findings"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    assert!(out.stdout.starts_with(b"%\n"));
    assert!(
        said(&out).contains("into the finished part"),
        "{}",
        said(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_program_with_nothing_found_is_written() {
    let dir = folder("clean", DRILLED);
    let out = emit(&dir, &["--setup", "Top"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    assert!(out.stdout.starts_with(b"%\n"));
    let with = emit(&dir, &["--setup", "Top", "--with-findings"]);
    assert!(with.stdout == out.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lines of what `emit` said that say how long a program takes.
fn times(out: &Output) -> Vec<String> {
    let said = said(out);
    let times = said.lines().filter(|line| line.starts_with("time: "));
    times.map(str::to_string).collect()
}

#[test]
fn each_program_written_is_said_how_long_it_takes_and_is_the_same_program() {
    let dir = folder("timed", DRILLED);
    // The machine states no rate: the time is the cutting alone, and
    // says so.
    let plain = emit(&dir, &["--setup", "Top"]);
    assert_eq!(plain.status.code(), Some(0), "{}", said(&plain));
    let [time] = &times(&plain)[..] else {
        panic!("{}", said(&plain));
    };
    assert!(time.contains("plate.part: setup `Top`: "), "{time}");
    assert!(time.contains(", cutting only: cutting "), "{time}");
    assert!(
        time.contains(", rapid not known, 1 tool change not known; "),
        "{time}"
    );
    // With its rates and a tool change's time, the whole is said, and
    // not one byte of the program is another, but for the fingerprint
    // of the machine's file, whose text is another.
    let machine = dir.join("mill.machine");
    let mut text = std::fs::read_to_string(&machine).expect("the machine");
    text.push_str(
        "rapid_rate X 30000\nrapid_rate Y 30000\nrapid_rate Z 20000\ntool_change_time 6\n",
    );
    std::fs::write(&machine, text).expect("written");
    let timed = emit(&dir, &["--setup", "Top"]);
    assert_eq!(timed.status.code(), Some(0), "{}", said(&timed));
    let but_machine = |out: &Output| -> Vec<String> {
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let kept = text.lines().filter(|l| !l.starts_with("(MACHINE "));
        kept.map(str::to_string).collect()
    };
    assert!(timed.stdout != plain.stdout);
    assert_eq!(but_machine(&timed), but_machine(&plain));
    assert_eq!(
        but_machine(&plain).len() + 1,
        String::from_utf8_lossy(&plain.stdout).lines().count()
    );
    let [whole] = &times(&timed)[..] else {
        panic!("{}", said(&timed));
    };
    assert!(!whole.contains("not known"), "{whole}");
    assert!(!whole.contains("only"), "{whole}");
    assert!(whole.contains(", 1 tool change 0:06.0; "), "{whole}");
    // The cutting is said the same either way.
    let cutting = |line: &str| {
        let from = line.find(": cutting ").expect("cutting");
        line[from..].split(',').next().map(str::to_string)
    };
    assert_eq!(cutting(whole), cutting(time));
    // Written to a folder, each setup's is said.
    let nc = dir.join("nc");
    let both = emit(&dir, &["--out", nc.to_str().expect("a path")]);
    assert_eq!(both.status.code(), Some(0), "{}", said(&both));
    let times = times(&both);
    assert_eq!(times.len(), 2, "{}", said(&both));
    assert!(times[0].contains("setup `Top`"), "{}", times[0]);
    assert!(times[1].contains("setup `Again`"), "{}", times[1]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A boss with a wall that bows out past the side of its blank: a pass
/// round it goes along the bow in air, little farther than the way
/// straight over it.
const BOWED: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=80, l=140, h=12, x=0, y=-20, z=0)
tool T1 Endmill(dia=8.0)
setup Top(offset=G54, sits=100 170 -220, skip=stretches)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck
    40 0
    40 100
    0 100
    -4.3 90
    -8.2 80
    -11.3 70
    -13.3 60
    -14 50
    -13.3 40
    -11.3 30
    -8.2 20
    -4.3 10
    0 0
)
surface Walls Extrude(loop=Rim, low=-6, high=0, side=outside)
run Side(setup=Top, tool=T1, walls=Walls, direction=climb, stepdown=3,
         chord=0.01, feed=800, plunge=300, lift=5, spindle=3000,
         coolant=on)
";

#[test]
fn a_setup_that_skips_stretches_is_planned_with_the_rates_its_machine_states() {
    const SAYS: &str = "(PATHS PLANNED WITH THE MACHINE'S RAPID RATES)";
    let rates = "rapid_rate X 60000\nrapid_rate Y 60000\nrapid_rate Z 60000\n";
    let gains = "rapid_acceleration X 19613.3\nrapid_acceleration Z 19613.3\n";
    let lines = |out: &Output| -> Vec<String> {
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let kept = text.lines().filter(|l| !l.starts_with("(MACHINE "));
        kept.map(str::to_string).collect()
    };
    let written = |name: &str, text: &str, more: &str| {
        let dir = folder(name, text);
        let machine = dir.join("mill.machine");
        let mut stated = std::fs::read_to_string(&machine).expect("the machine");
        stated.push_str(more);
        std::fs::write(&machine, stated).expect("written");
        let out = emit(&dir, &["--setup", "Top"]);
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        let _ = std::fs::remove_dir_all(&dir);
        lines(&out)
    };
    // No rates: the pass goes along the bow, and the program says
    // nothing of rates.
    let plain = written("bowed", BOWED, "");
    assert!(!plain.iter().any(|line| line == SAYS), "{plain:?}");
    // With them the tool lifts over the bow: fewer lines, and the
    // program says what its paths were planned with.
    let rated = written("bowed-rated", BOWED, rates);
    assert!(rated.iter().any(|line| line == SAYS), "{rated:?}");
    assert!(
        rated.len() + 4 < plain.len(),
        "{} {}",
        rated.len(),
        plain.len()
    );
    // An acceleration is counted too, and this one changes no path.
    let gained = written("bowed-gained", BOWED, &format!("{rates}{gains}"));
    assert_eq!(gained, rated);
    // A setup that does not skip stretches is the same program with the
    // rates or without.
    let whole = BOWED.replace(", skip=stretches", "");
    assert_ne!(whole, BOWED);
    assert_eq!(
        written("bowed-whole", &whole, ""),
        written("bowed-whole-rated", &whole, &format!("{rates}{gains}"))
    );
}

#[test]
fn no_time_is_said_of_a_program_that_is_not_written() {
    let dir = folder("untimed", &DRILLED.replace(WALLS, ""));
    let out = emit(&dir, &["--setup", "Top"]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert_eq!(times(&out), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_setup_with_no_runs_is_refused_before_any_run_is_planned() {
    // No run of this project can be planned, and what is asked for is
    // refused first.
    let dir = folder("named", &DRILLED.replace(DRILL, "tool T3 Drill(dia=5.0,"));
    let unplanned = emit(&dir, &["--setup", "Top"]);
    assert_eq!(unplanned.status.code(), Some(1));
    assert!(
        !said(&unplanned).contains("no runs are in"),
        "{}",
        said(&unplanned)
    );
    let out = emit(&dir, &["--setup", "Back"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        said(&out).contains("no runs are in a setup `Back`; runs are in `Top` and `Again`"),
        "{}",
        said(&out)
    );
    let out = emit(&dir, &[]);
    assert!(
        said(&out).contains("name one with `--setup Top`"),
        "{}",
        said(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_setup_whose_name_is_no_file_name_is_refused_before_any_run_is_planned() {
    let text = DRILLED
        .replace(DRILL, "tool T3 Drill(dia=5.0,")
        .replace("Again", "A:gain");
    let dir = folder("unnamed", &text);
    let nc = dir.join("nc");
    let out = emit(&dir, &["--out", nc.to_str().expect("a path")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        said(&out).contains("setup `A:gain` is not written with letters"),
        "{}",
        said(&out)
    );
    assert_eq!(held(&nc), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn programs_are_written_to_a_folder_all_or_none() {
    let dir = folder("whole", DRILLED);
    let nc = dir.join("nc");
    let to = nc.to_str().expect("a path");
    let out = emit(&dir, &["--out", to]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    assert_eq!(held(&nc), ["plate.Again.nc", "plate.Top.nc"]);
    let top = std::fs::read(nc.join("plate.Top.nc")).expect("written");
    assert!(top.starts_with(b"%\n"));

    // The second program's place is taken by a folder, so it cannot be
    // written: the first is not written either, and one that was there
    // is what it was.
    std::fs::remove_file(nc.join("plate.Again.nc")).expect("removed");
    std::fs::create_dir(nc.join("plate.Again.nc")).expect("a folder in its place");
    std::fs::write(nc.join("plate.Top.nc"), "as it was\n").expect("written");
    let out = emit(&dir, &["--out", to]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(said(&out).contains("plate.Again.nc"), "{}", said(&out));
    assert_eq!(held(&nc), ["plate.Again.nc", "plate.Top.nc"]);
    let kept = std::fs::read_to_string(nc.join("plate.Top.nc")).expect("kept");
    assert_eq!(kept, "as it was\n");
    std::fs::remove_file(nc.join("plate.Top.nc")).expect("removed");
    let out = emit(&dir, &["--out", to]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert_eq!(held(&nc), ["plate.Again.nc"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_program_says_what_it_was_written_from_or_emit_says_that_it_cannot() {
    let dir = folder("header", DRILLED);
    let out = emit(&dir, &["--setup", "Top"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let text = String::from_utf8(out.stdout.clone()).expect("a program");
    let comments: Vec<&str> = text.lines().filter(|l| l.starts_with('(')).collect();
    // The files are said by their names, without the folder they are
    // in, and the machine writes its comments in capitals.
    assert!(comments[1].starts_with("(PROJECT PLATE.PART "), "{text}");
    assert!(comments[2].starts_with("(MACHINE MILL.MACHINE "), "{text}");
    assert_eq!(
        comments[3..],
        [
            "(SETUP TOP, 1 RUN, MM)",
            "(OFFSETS G54)",
            "(T3 DRILL DIA=4)",
            "(RUN 1 DRILL H1 H2 T3)"
        ]
    );
    assert!(!said(&out).contains("`comment`"), "{}", said(&out));
    // The same project is the same bytes again.
    assert!(emit(&dir, &["--setup", "Top"]).stdout == out.stdout);
    // A machine that states no comment writes the program without one,
    // and it is said that the program does not say its source.
    let machine = std::fs::read_to_string(MACHINE).expect("the machine");
    let silent: String = machine
        .lines()
        .filter(|line| !line.starts_with("comment"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_ne!(silent, machine.replace("\r\n", "\n"));
    std::fs::write(dir.join("mill.machine"), silent).expect("the machine");
    let plain = emit(&dir, &["--setup", "Top"]);
    assert_eq!(plain.status.code(), Some(0), "{}", said(&plain));
    assert!(
        said(&plain).contains(
            "mill.machine: the machine does not state `comment`, so no program says what it was written from"
        ),
        "{}",
        said(&plain)
    );
    let bare: String = text
        .lines()
        .filter(|l| !l.starts_with('('))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(String::from_utf8_lossy(&plain.stdout), bare);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sheet_is_given_where_its_program_is_and_refused_where_it_is_not() {
    // With a finding neither is given: no sheet is of a program that
    // is not written.
    let dir = folder("sheet-gouge", &DRILLED.replace(WALLS, ""));
    let nc = dir.join("nc");
    let to = nc.to_str().expect("a path");
    let out = emit(&dir, &["--setup", "Top", "--sheet"]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(out.stdout.is_empty());
    let out = emit(&dir, &["--out", to, "--sheet"]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert_eq!(held(&nc), Vec::<String>::new());
    // Written all the same, the sheet says what was found.
    let out = emit(&dir, &["--setup", "Top", "--sheet", "--with-findings"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let sheet = String::from_utf8(out.stdout).expect("a sheet");
    assert!(sheet.contains("FINDINGS: 4 findings, in run 1."), "{sheet}");
    let _ = std::fs::remove_dir_all(&dir);

    // With none, the sheet is printed in the program's place, and in a
    // folder each stands beside its program.
    let dir = folder("sheet", DRILLED);
    let nc = dir.join("nc");
    let to = nc.to_str().expect("a path");
    let out = emit(&dir, &["--setup", "Top", "--sheet"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    let printed = String::from_utf8(out.stdout).expect("a sheet");
    assert!(printed.starts_with("SETUP SHEET\n"), "{printed}");
    assert!(printed.contains("findings: none"), "{printed}");
    let out = emit(&dir, &["--out", to, "--sheet"]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    assert_eq!(
        held(&nc),
        [
            "plate.Again.nc",
            "plate.Again.sheet.txt",
            "plate.Top.nc",
            "plate.Top.sheet.txt"
        ]
    );
    let names = String::from_utf8(out.stdout).expect("names");
    let names: Vec<&str> = names.lines().collect();
    assert_eq!(names.len(), 4);
    assert!(names[0].ends_with("plate.Top.nc") && names[1].ends_with("plate.Top.sheet.txt"));
    let read = |name: &str| std::fs::read_to_string(nc.join(name)).expect("written");
    assert_eq!(read("plate.Top.sheet.txt"), printed);
    // The sheet and the program name the same files by the same
    // fingerprints, and the sheet names no folder.
    let program = read("plate.Top.nc");
    for word in ["PROJECT PLATE.PART ", "MACHINE MILL.MACHINE "] {
        let comment = program.lines().find(|l| l[1..].starts_with(word));
        let print = comment.expect("said").trim_end_matches(')');
        let print = print.rsplit(' ').next().expect("a fingerprint");
        assert_eq!(print.len(), 16);
        assert!(printed.contains(print), "{print} in {printed}");
    }
    assert!(!printed.contains(dir.to_str().expect("a path")));
    // Without `--sheet` the folder is given programs alone, as before.
    let plain = dir.join("plain");
    let out = emit(&dir, &["--out", plain.to_str().expect("a path")]);
    assert_eq!(out.status.code(), Some(0), "{}", said(&out));
    assert_eq!(held(&plain), ["plate.Again.nc", "plate.Top.nc"]);
    assert_eq!(
        std::fs::read_to_string(plain.join("plate.Top.nc")).expect("written"),
        program
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A block held by a vice and a stop in each of two setups, which no
/// tool goes into.
const HELD: &str = include_str!("../../bedev-oracle/cases/side_slot_fixtures.part");

/// The fixed jaw of the first setup, its top 2 below the step's floor.
const JAW: &str = "fixture Fixed Box(setup=Top, w=81, l=20, h=25, x=-10, y=-21, z=-12)";

#[test]
fn a_jaw_in_the_tools_way_is_found_and_no_program_is_written_unless_asked_for() {
    // Held clear, the programs are written and nothing is found.
    let dir = folder("held", HELD);
    let clear = emit(&dir, &["--setup", "Top"]);
    assert_eq!(clear.status.code(), Some(0), "{}", said(&clear));
    assert!(!said(&clear).contains("finding: "), "{}", said(&clear));
    // The mill says where its slides stand between runs and both tools
    // say how long they are, so the moves there are followed. The one
    // that cannot be is warned of once, of the project's file: the move
    // that begins the program.
    let all = said(&clear);
    let begins = "plate.part: the move that begins the program is made from where the slides then stand, which the program does not know, so whether a tool touches a fixture of setup `Top` during it is not judged\n";
    assert_eq!(all.matches(begins).count(), 1, "{all}");
    assert!(!all.contains("does not state `gauge_len`"), "{all}");
    // A tool that states no `gauge_len` has its moves between runs
    // warned of as well, once.
    assert!(HELD.contains("dia=6.0, gauge_len=100)"));
    let unstated = folder(
        "unstated",
        &HELD.replace("dia=6.0, gauge_len=100)", "dia=6.0)"),
    );
    let short = emit(&unstated, &["--setup", "Top"]);
    assert_eq!(short.status.code(), Some(0), "{}", said(&short));
    let lacking = said(&short);
    for unjudged in [
        begins,
        "plate.part: `T6` does not state `gauge_len`, so whether a tool touches a fixture of setup `Top` while it moves between runs is not judged\n",
    ] {
        assert_eq!(lacking.matches(unjudged).count(), 1, "{lacking}");
    }
    assert!(!all.contains("does not state `orbit_at`"), "{all}");
    // A mill that does not say where is warned of that instead, once, of
    // the machine's file.
    let own = std::fs::read_to_string(MACHINE).expect("the machine");
    assert!(own.contains("\norbit_at Z 0\n"));
    let unsaid: String = own
        .lines()
        .filter(|line| !line.starts_with("orbit_at"))
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(dir.join("mill.machine"), unsaid).expect("the machine");
    let clear = emit(&dir, &["--setup", "Top"]);
    assert_eq!(clear.status.code(), Some(0), "{}", said(&clear));
    let unjudged = "mill.machine: the machine does not state `orbit_at`, so whether a tool touches a fixture of setup `Top` while it moves between runs is not judged\n";
    let all = said(&clear);
    assert_eq!(all.matches(unjudged).count(), 1, "{all}");
    assert!(!all.contains("finding: "), "{all}");
    // The jaw's top 3 above the step's floor, where the tool goes out
    // over the block's edge.
    assert!(HELD.contains(JAW));
    let raised = JAW.replace("h=25", "h=30").replace("z=-12", "z=-7");
    let dir = folder("jawed", &HELD.replace(JAW, &raised));
    let out = emit(&dir, &["--setup", "Top"]);
    assert_eq!(out.status.code(), Some(3), "{}", said(&out));
    assert!(out.stdout.is_empty());
    let all = said(&out);
    let findings: Vec<&str> = all.lines().filter(|l| l.starts_with("finding: ")).collect();
    assert!(!findings.is_empty(), "{all}");
    // Every finding is the first run's tool in that jaw, and steps that
    // follow one another are said in one line, which says how many
    // findings it is.
    let mut counted = 0;
    for line in &findings {
        assert!(line.contains("plate.part: line 47: "), "{line}");
        assert!(line.contains(" into fixture `Fixed`"), "{line}");
        counted += match line.split_once(" findings, the deepest ") {
            Some((before, _)) => {
                assert!(line.contains(": steps "), "{line}");
                let count = before.rsplit(' ').next().expect("a count");
                count.parse::<usize>().expect("a count")
            }
            None => {
                assert!(line.contains(": step "), "{line}");
                1
            }
        };
    }
    assert!(counted > findings.len(), "{all}");
    assert!(
        all.contains(&format!(
            "plate.part: {counted} findings, so no program is written"
        )),
        "{all}"
    );
    // The setup the jaw is not of is refused with it.
    let side = emit(&dir, &["--setup", "Side"]);
    assert_eq!(side.status.code(), Some(3), "{}", said(&side));
    // `check` says the same lines and the same count, and its document
    // holds every finding by itself.
    let run = |words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_bedev"))
            .arg("check")
            .arg(dir.join("plate.part"))
            .args(words)
            .output()
            .expect("bedev ran")
    };
    let checked = run(&[]);
    assert_eq!(checked.status.code(), Some(3), "{}", said(&checked));
    let printed = String::from_utf8_lossy(&checked.stdout).into_owned();
    let lines: Vec<&str> = printed
        .lines()
        .filter(|l| l.starts_with("finding: "))
        .collect();
    assert_eq!(lines, findings);
    assert!(
        said(&checked).ends_with(&format!("plate.part: {counted} findings\n")),
        "{}",
        said(&checked)
    );
    let doc = run(&["--json"]);
    assert_eq!(doc.status.code(), Some(3), "{}", said(&doc));
    let doc: serde_json::Value = serde_json::from_slice(&doc.stdout).expect("JSON");
    let found = doc["findings"].as_array().expect("findings");
    assert_eq!(found.len(), counted);
    for found in found {
        assert_eq!(found["kind"], "touch");
        assert_eq!(found["fixture"], "Fixed");
        assert!(found["said"].as_str().expect("said").starts_with("step "));
    }
    // Beside them it holds what each line says: the steps that follow
    // one another as one, with how many findings that is.
    let stretches = doc["touch_stretches"].as_array().expect("stretches");
    assert_eq!(stretches.len(), findings.len());
    let mut stood_for = 0;
    for (stretch, line) in stretches.iter().zip(&findings) {
        let said = stretch["said"].as_str().expect("said");
        assert!(
            line.ends_with(&format!("plate.part: line 47: {said}")),
            "{line}"
        );
        assert_eq!(stretch["line"], 47);
        assert_eq!(stretch["fixture"], "Fixed");
        let step = |name: &str| stretch[name].as_u64().expect("a step");
        let count = stretch["count"].as_u64().expect("a count");
        assert_eq!(count, step("last") - step("first") + 1);
        stood_for += count as usize;
        // The deepest of them is one of the findings, said with its
        // depth.
        let deepest = &stretch["deepest"];
        let at = deepest["step"].as_u64().expect("a step");
        assert!(step("first") <= at && at <= step("last"), "{stretch}");
        let same = |found: &&serde_json::Value| {
            found["step"] == deepest["step"]
                && found["part"] == stretch["part"]
                && found["depth"] == deepest["depth"]
                && found["at"] == deepest["at"]
        };
        assert!(found.iter().any(|found| same(&found)), "{stretch}");
        let depth = format!("{:.3} mm", deepest["depth"].as_f64().expect("a depth"));
        assert!(said.contains(&depth), "{said}");
    }
    assert_eq!(stood_for, counted);
    // Asked for, the program is written, the one that is written with
    // the jaw clear, and the findings are still said.
    let with = emit(&dir, &["--setup", "Top", "--with-findings"]);
    assert_eq!(with.status.code(), Some(0), "{}", said(&with));
    let moves = |out: &Output| -> Vec<String> {
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let lines = text.lines().filter(|line| !line.starts_with('('));
        lines.map(str::to_string).collect()
    };
    assert!(with.stdout.starts_with(b"%\n"));
    assert_eq!(moves(&with), moves(&clear));
    assert!(said(&with).contains(" into fixture `Fixed`"));
    let _ = std::fs::remove_dir_all(&dir);
}
