//! The `bedev` binary. Run it as `cargo bedev <command>`.

mod check;
mod compare;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bedev_import::{Allowance, AllowanceError, Asking, OptionError, Options};
use bedev_machine::Machine;
use bedev_project::{Checks, Library, Line, Project, Scope};

use check::Checked;

const COMMANDS: &[(&str, &str)] = &[
    (
        "import",
        "a STEP file -> the statements that say its surfaces. `--up z-` and `--solid 2` say how the model sits, and `--allowance 2` how far the blank stands past it",
    ),
    (
        "check",
        "a project and its machine -> everything `emit` says of them, and no program: what was found, what is warned of, how much of the tool each run puts in the cut and how much of its cutting meets no material, how long each setup's program takes, and how finely it looked. `--json` gives it as one JSON document",
    ),
    (
        "emit",
        "a project and its machine -> a program for each setup, checked by reading it back. `--setup Top` prints that setup's, `--out DIR` writes each to DIR as <project>.<setup>.nc, `--sheet` gives each setup's sheet, what is read at the machine before its program is run, in the program's place or with `--out` beside it as <project>.<setup>.sheet.txt, `--report` says how much of the tool each run puts in the cut and how much of its cutting meets no material, and `--with-findings` writes the programs though a run cuts into the finished part, repositions through material, touches it above the flutes or touches a fixture",
    ),
    (
        "compare",
        "two programs of one setup and their machine -> how the new one differs from the old, run by run: which runs are the same, changed and how, added, removed or moved, and what differs outside the runs. `--machine FILE` names the machine both were written for, and `--json` gives it as one JSON document",
    ),
    (
        "propose",
        "a project and a library -> the tools and runs that cut what no run cuts yet, and what is left out and why. `--library PATH` names the library, `--setup Top` proposes for that setup alone, `--material NAME` uses presets for that material, `--machine NAME` the library's machine where the project names none, and `--write` puts it in the file",
    ),
    (
        "ui",
        "open the window, on a project when given its file. `--fresh` opens it as it first looked, whatever is remembered. `--no-vsync` draws frames without waiting for the display",
    ),
];

/// How `emit` ends when checking found what no program is written with,
/// and it was not asked to write one all the same, and how `check` ends
/// when it found any such thing.
const FOUND: u8 = 3;

/// What `emit` gives: the program of each setup asked for with the
/// setup's name, the sheet of each when sheets were asked for, how long
/// each takes, the files they are to be written to when a folder was
/// named, how finely the check looked, what
/// checking found that no program is written with unless it is asked
/// for, what it warns of besides, and how much of the tool each run put
/// in the cut.
struct Emitted {
    programs: Vec<(String, String)>,
    sheets: Option<Vec<String>>,
    times: Vec<String>,
    files: Option<Vec<PathBuf>>,
    checked: String,
    /// The lines that say the findings, and how many findings there
    /// are: a line may say several.
    findings: Vec<String>,
    found: usize,
    warnings: Vec<String>,
    engagement: Vec<String>,
}

const EMIT_USAGE: &str =
    "usage: cargo bedev emit <file.part> [--setup NAME] [--out DIR] [--sheet] [--report] [--with-findings]";

/// What follows `emit` on the command line.
#[derive(Debug, Default, PartialEq)]
struct EmitAsked {
    file: PathBuf,
    /// The one setup whose program is asked for.
    setup: Option<String>,
    /// The folder each program is written to, as a file of its own.
    out: Option<PathBuf>,
    /// Whether each setup's sheet is asked for: in its program's place,
    /// or beside its program where a folder is named.
    sheet: bool,
    report: bool,
    /// Whether the programs are written whatever checking found.
    with_findings: bool,
}

/// Reads what follows `emit` on the command line. `None` for what is not
/// written as `EMIT_USAGE` says.
fn emit_words(words: &[String]) -> Option<EmitAsked> {
    let mut asked = EmitAsked::default();
    let mut file = None;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--report" => asked.report = true,
            "--sheet" => asked.sheet = true,
            "--with-findings" => asked.with_findings = true,
            "--setup" if asked.setup.is_none() => asked.setup = Some(words.next()?.clone()),
            "--out" if asked.out.is_none() => asked.out = Some(PathBuf::from(words.next()?)),
            path if !path.starts_with('-') && file.is_none() => file = Some(PathBuf::from(path)),
            _ => return None,
        }
    }
    asked.file = file?;
    Some(asked)
}

/// The names of the setups that have runs, in the order their programs
/// are written in.
fn cut_in(project: &Project) -> Vec<String> {
    let mut setups: Vec<usize> = Vec::new();
    for run in &project.runs {
        if !setups.contains(&run.setup) {
            setups.push(run.setup);
        }
    }
    setups
        .into_iter()
        .map(|setup| project.setups[setup].name.clone())
        .collect()
}

/// The setups whose programs are asked for, of those that have runs: all
/// of them with a folder to write them to or when there is one, the one
/// named, or else none and why. Nothing is refused of a project with no
/// runs, which has no program to ask for.
fn chosen<'a>(setups: &'a [String], asked: &EmitAsked) -> Result<Vec<&'a String>, String> {
    let names: Vec<String> = setups.iter().map(|name| format!("`{name}`")).collect();
    match &asked.setup {
        _ if setups.is_empty() => Ok(Vec::new()),
        Some(setup) => match setups.iter().find(|name| *name == setup) {
            Some(name) => Ok(vec![name]),
            None => Err(format!(
                "no runs are in a setup `{setup}`; runs are in {}",
                listed(&names)
            )),
        },
        None if setups.len() == 1 || asked.out.is_some() => Ok(setups.iter().collect()),
        None => Err(format!(
            "the project has a program for each of its setups, {}: name one with `--setup {}`, or write each to a file with `--out DIR`",
            listed(&names),
            setups[0]
        )),
    }
}

/// The file a setup's program is written to in a folder: the project's
/// file's name less its extension, then the setup's name, then `.nc`.
fn program_file(dir: &Path, project: &Path, setup: &str) -> Result<PathBuf, String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if setup.is_empty() || !setup.chars().all(plain) {
        return Err(format!(
            "setup `{setup}` is not written with letters, digits, `_` and `-` alone, so it does not name a file; `--setup {setup}` without `--out` prints its program"
        ));
    }
    let stem = project
        .file_stem()
        .map_or_else(|| "program".into(), |s| s.to_string_lossy());
    Ok(dir.join(format!("{stem}.{setup}.nc")))
}

/// The file a setup's sheet is written to, beside its program's: the
/// program's file's name with `.sheet.txt` in the place of `.nc`.
fn sheet_file(program: &Path) -> PathBuf {
    let mut name = program.file_stem().unwrap_or_default().to_os_string();
    name.push(".sheet.txt");
    program.with_file_name(name)
}

/// The files the programs of these setups are written to in a folder,
/// one for each. Two setups whose names differ only in their capitals are
/// refused: where a file's name is found whatever its capitals, they name
/// one file.
fn program_files(dir: &Path, project: &Path, setups: &[&String]) -> Result<Vec<PathBuf>, String> {
    for (i, setup) in setups.iter().enumerate() {
        if let Some(other) = setups[..i].iter().find(|o| o.eq_ignore_ascii_case(setup)) {
            return Err(format!(
                "setups `{other}` and `{setup}` differ only in their capitals, so their programs name one file; print each with `--setup`"
            ));
        }
    }
    setups
        .iter()
        .map(|setup| program_file(dir, project, setup))
        .collect()
}

/// Why files were not written.
#[derive(Debug)]
enum NotWritten {
    /// The file no longer holds the text the new one was made from.
    Changed(PathBuf),
    /// The file could not be read, written or put in its place.
    Io(PathBuf, std::io::Error),
}

impl std::fmt::Display for NotWritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotWritten::Changed(file) => write!(
                f,
                "{}: the file was changed after it was read, so nothing is written to it",
                file.display()
            ),
            NotWritten::Io(file, why) => write!(f, "{}: {why}", file.display()),
        }
    }
}

/// A file's name with an ending after it, in the file's folder.
fn beside(file: &Path, ending: &str) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    file.with_file_name(name)
}

/// Writes every file or none. Each text is first written beside its
/// file, and only when all are does each take its file's place, the file
/// that was there kept beside it until the last has. When one cannot,
/// those that did are taken away again and the files that were there put
/// back, so the folder holds what it held.
fn write_whole(files: &[(&Path, &str)]) -> Result<(), NotWritten> {
    let new = |file: &Path| beside(file, ".new");
    let old = |file: &Path| beside(file, ".old");
    for (i, (file, text)) in files.iter().enumerate() {
        if let Err(why) = std::fs::write(new(file), text) {
            for (file, _) in &files[..=i] {
                let _ = std::fs::remove_file(new(file));
            }
            return Err(NotWritten::Io(file.to_path_buf(), why));
        }
    }
    // Which files stood in their places before, for each put in place.
    let mut stood: Vec<bool> = Vec::new();
    for (i, (file, _)) in files.iter().enumerate() {
        // Only a file is moved aside: what else stands there refuses the
        // new file itself.
        let was = file.is_file();
        let aside = if was {
            std::fs::rename(file, old(file))
        } else {
            Ok(())
        };
        let put = aside.and_then(|()| std::fs::rename(new(file), file));
        let Err(why) = put else {
            stood.push(was);
            continue;
        };
        if was && !file.exists() {
            let _ = std::fs::rename(old(file), file);
        }
        for ((file, _), was) in files.iter().zip(&stood).rev() {
            let _ = std::fs::remove_file(file);
            if *was {
                let _ = std::fs::rename(old(file), file);
            }
        }
        for (file, _) in &files[i..] {
            let _ = std::fs::remove_file(new(file));
        }
        return Err(NotWritten::Io(file.to_path_buf(), why));
    }
    for ((file, _), was) in files.iter().zip(&stood) {
        if *was {
            let _ = std::fs::remove_file(old(file));
        }
    }
    Ok(())
}

/// Gives a file new text, whole, only while it holds the text the new
/// one was made from.
fn rewrite(file: &Path, was: &str, text: &str) -> Result<(), NotWritten> {
    let now = std::fs::read_to_string(file).map_err(|e| NotWritten::Io(file.to_path_buf(), e))?;
    if now != was {
        return Err(NotWritten::Changed(file.to_path_buf()));
    }
    write_whole(&[(file, text)])
}

/// Words joined as a list is said: `a`, `a and b`, `a, b and c`.
fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// A project and the machine it names, as their files say them.
struct Opened {
    project: Project,
    machine: Machine,
    /// The machine's file, which is looked for beside the project's.
    machine_file: PathBuf,
}

/// Reads a project's file and the file of the machine it names.
fn opened(path: &Path) -> Result<Opened, String> {
    let at = path.display();
    let read =
        |path: &Path| std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let project = Project::read(&read(path)?).map_err(|e| format!("{at}: {e}"))?;
    // A program says the name of the file it was written from.
    let project = match path.file_name().and_then(|name| name.to_str()) {
        Some(name) => project.from_file(name),
        None => project,
    };
    let Some(name) = &project.machine else {
        return Err(format!("{at}: the project has no `machine` line"));
    };
    let machine_file = path.with_file_name(name);
    let machine = bedev_project::machine(&read(&machine_file)?)
        .map_err(|e| format!("{}: {e}", machine_file.display()))?;
    Ok(Opened {
        project,
        machine,
        machine_file,
    })
}

/// Reads a project and the machine it names, plans and checks every run,
/// and gives the programs asked for with what the check found. What is
/// asked for that the project's text already refuses, a setup with no
/// runs or one whose name is no file's, is refused before any run is
/// planned.
fn emit(asked: &EmitAsked) -> Result<Emitted, String> {
    let path = asked.file.as_path();
    let at = path.display();
    let Opened {
        project,
        machine,
        machine_file,
    } = opened(path)?;
    let setups = cut_in(&project);
    let wanted = chosen(&setups, asked).map_err(|e| format!("{at}: {e}"))?;
    let files = match &asked.out {
        Some(dir) => Some(program_files(dir, path, &wanted).map_err(|e| format!("{at}: {e}"))?),
        None => None,
    };
    let planned = project.plan().map_err(|e| format!("{at}: {e}"))?;
    // A sheet says how much of each run cuts air, asked for or not, so
    // that a project has one sheet.
    let checks = Checks {
        engagement: asked.report,
        air: asked.report || asked.sheet,
        ..Checks::ALL
    };
    let report = project
        .report(&planned, checks, bedev_project::TOLERANCE)
        .map_err(|e| format!("{at}: {e}"))?;
    let written = project
        .programs(&machine, &planned)
        .map_err(|e| format!("{at}: {e}"))?;
    let checked = Checked::of(&project, &report, &written);
    let asked_for = |p: &&bedev_project::Program| wanted.contains(&&project.setups[p.setup].name);
    let sheets = match asked.sheet {
        true => {
            let sheets = project
                .sheets(&machine, &written, &report)
                .map_err(|e| format!("{at}: {e}"))?;
            let asked_for = written.iter().zip(&sheets).filter(|(p, _)| asked_for(p));
            Some(asked_for.map(|(_, sheet)| sheet.text()).collect())
        }
        false => None,
    };
    let times = checked.time_lines(&at, |setup| wanted.iter().any(|name| *name == setup));
    let engagement = match asked.report {
        true => checked.report_lines(&at),
        false => Vec::new(),
    };
    let programs = written
        .into_iter()
        .map(|p| (project.setups[p.setup].name.clone(), p.text))
        .filter(|(name, _)| wanted.contains(&name))
        .collect();
    Ok(Emitted {
        programs,
        sheets,
        times,
        files,
        checked: checked.checked_line(&at),
        findings: checked.finding_lines(&at),
        found: checked.found.len(),
        warnings: checked.warning_lines(&at, &machine_file.display()),
        engagement,
    })
}

const CHECK_USAGE: &str = "usage: cargo bedev check <file.part> [--json]";

/// What follows `check` on the command line.
#[derive(Debug, Default, PartialEq)]
struct CheckAsked {
    file: PathBuf,
    /// Whether what is said is one JSON document.
    json: bool,
}

/// Reads what follows `check` on the command line. `None` for what is
/// not written as `CHECK_USAGE` says.
fn check_words(words: &[String]) -> Option<CheckAsked> {
    let mut asked = CheckAsked::default();
    let mut file = None;
    for word in words {
        match word.as_str() {
            "--json" => asked.json = true,
            path if !path.starts_with('-') && file.is_none() => file = Some(PathBuf::from(path)),
            _ => return None,
        }
    }
    asked.file = file?;
    Some(asked)
}

/// What `check` gives: everything checking says, and what it is said
/// with, as lines or as one document.
struct CheckSaid {
    text: String,
    /// How many findings there are.
    findings: usize,
}

/// Reads a project and the machine it names, plans and checks every
/// run, writes each setup's program to nowhere, and says all that
/// `emit` would of them.
fn check(asked: &CheckAsked) -> Result<CheckSaid, String> {
    let path = asked.file.as_path();
    let at = path.display();
    let Opened {
        project,
        machine,
        machine_file,
    } = opened(path)?;
    let planned = project.plan().map_err(|e| format!("{at}: {e}"))?;
    // The document holds every stretch of cutting that meets no material,
    // and what gathers them says how much there is too: it is not made
    // twice.
    let checks = Checks {
        air: !asked.json,
        ..Checks::ALL
    };
    let mut report = project
        .report(&planned, checks, bedev_project::TOLERANCE)
        .map_err(|e| format!("{at}: {e}"))?;
    let air = match asked.json {
        true => {
            let air = project
                .air_from(&planned, Vec::new(), bedev_project::TOLERANCE)
                .map_err(|e| format!("{at}: {e}"))?;
            report.air = Some(air.iter().map(|found| found.air).collect());
            air
        }
        false => Vec::new(),
    };
    let written = project
        .programs(&machine, &planned)
        .map_err(|e| format!("{at}: {e}"))?;
    let checked = Checked::of(&project, &report, &written).with_air(&air);
    let name = |file: &Path| {
        file.file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    };
    let text = match asked.json {
        true => checked.json(&name(path), &name(&machine_file)).text(),
        false => {
            let mut text = format!("checked: {}\n", checked.checked_line(&at));
            let mut say = |word: &str, lines: Vec<String>| {
                for line in lines {
                    text.push_str(&format!("{word}: {line}\n"));
                }
            };
            say("finding", checked.finding_lines(&at));
            say(
                "warning",
                checked.warning_lines(&at, &machine_file.display()),
            );
            say("report", checked.report_lines(&at));
            say("time", checked.time_lines(&at, |_| true));
            text
        }
    };
    Ok(CheckSaid {
        text,
        findings: checked.found.len(),
    })
}

/// How many findings there are, as it is said.
fn findings_said(findings: usize) -> String {
    match findings {
        1 => "1 finding".to_string(),
        many => format!("{many} findings"),
    }
}

const PROPOSE_USAGE: &str = "usage: cargo bedev propose <file.part> [--library PATH] [--setup NAME] [--material NAME] [--machine NAME] [--write]";

/// What follows `propose` on the command line.
#[derive(Debug, Default, PartialEq)]
struct ProposeAsked {
    file: PathBuf,
    /// The library's file, where it is not the one among the user's
    /// settings.
    library: Option<PathBuf>,
    /// The one setup runs are proposed for.
    setup: Option<String>,
    /// The material the presets are for.
    material: Option<String>,
    /// The library's machine, by its name, for a project that names
    /// none.
    machine: Option<String>,
    /// Whether what is proposed is put into the file.
    write: bool,
}

/// Reads what follows `propose` on the command line. `None` for what is
/// not written as `PROPOSE_USAGE` says.
fn propose_words(words: &[String]) -> Option<ProposeAsked> {
    let mut asked = ProposeAsked::default();
    let mut file = None;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let slot = match word.as_str() {
            "--write" => {
                asked.write = true;
                continue;
            }
            "--library" if asked.library.is_none() => {
                asked.library = Some(PathBuf::from(words.next()?));
                continue;
            }
            "--setup" => &mut asked.setup,
            "--material" => &mut asked.material,
            "--machine" => &mut asked.machine,
            path if !path.starts_with('-') && file.is_none() => {
                file = Some(PathBuf::from(path));
                continue;
            }
            _ => return None,
        };
        if slot.is_some() {
            return None;
        }
        *slot = Some(words.next()?.clone());
    }
    asked.file = file?;
    Some(asked)
}

/// What `propose` gives.
struct Proposed {
    /// The text the proposal puts in, with what it leaves out.
    shown: String,
    /// The project's text as its file held it when it was read.
    read: String,
    /// The project's text with the proposal put in.
    written: String,
}

/// Proposes runs for a project from a library. A project that names no
/// machine is given the library's.
fn propose(asked: &ProposeAsked) -> Result<Proposed, String> {
    let at = asked.file.display();
    let read =
        |path: &Path| std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let place = match &asked.library {
        Some(place) => place.clone(),
        None => bedev_project::library_place()
            .ok_or("no library: the system names no place for the user's settings; give one with `--library PATH`")?,
    };
    let library = Library::read(&read(&place)?).map_err(|e| format!("{}: {e}", place.display()))?;
    // What of the library does not read is left out of it, and said.
    for unread in &library.unread {
        eprintln!(
            "{}: {unread}: this is left out of the library",
            place.display()
        );
    }
    let was = read(&asked.file)?;
    let mut text = was.clone();
    let project = Project::read(&text).map_err(|e| format!("{at}: {e}"))?;
    let mut given = String::new();
    let machine_file = match &project.machine {
        Some(name) => asked.file.with_file_name(name),
        None => {
            let names: Vec<String> = library
                .machines
                .iter()
                .map(|m| format!("`{}`", m.name))
                .collect();
            let kept = match &asked.machine {
                Some(name) => library.machines.iter().find(|m| &m.name == name).ok_or_else(|| {
                    format!("{}: no machine `{name}`; it keeps {}", place.display(), listed(&names))
                })?,
                None => match library.machines.as_slice() {
                    [one] => one,
                    [] => return Err(format!("{at}: the project names no machine, and the library keeps none")),
                    _ => {
                        return Err(format!(
                            "{at}: the project names no machine: name one of the library's with `--machine`, of {}",
                            listed(&names)
                        ))
                    }
                },
            };
            let line = Library::machine_text(kept, &place, &asked.file);
            let units = project
                .statements
                .iter()
                .position(|s| s.line == Line::Units)
                .unwrap_or(0);
            text = bedev_project::insert_after(&text, units, &line)
                .map_err(|e| format!("{at}: {e}"))?;
            given = format!("{line}\n");
            kept.path(&place)
        }
    };
    let machine = bedev_project::machine(&read(&machine_file)?)
        .map_err(|e| format!("{}: {e}", machine_file.display()))?;
    let scope = match &asked.setup {
        Some(setup) => Scope::Setup(setup.clone()),
        None => Scope::Project,
    };
    let noted = bedev_project::propose_noted(
        &text,
        &machine,
        &library,
        &bedev_project::Asked {
            scope,
            material: asked.material.clone(),
        },
    )
    .map_err(|e| format!("{at}: {e}"))?;
    let written = noted
        .proposal
        .applied(&text)
        .map_err(|e| format!("{at}: {e}"))?;
    Ok(Proposed {
        shown: format!("{given}{}", noted.text()),
        read: was,
        written,
    })
}

/// Where the sidecar is: in the workspace this binary was built from.
const SIDECAR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sidecar");

const IMPORT_USAGE: &str =
    "usage: cargo bedev import <file.step> [--up x+|x-|y+|y-|z+|z-] [--solid N] [--allowance MM[,SIDE=MM...]]";

/// What follows `import` on the command line.
#[derive(Debug, PartialEq)]
struct Asked {
    /// The STEP file.
    file: PathBuf,
    /// How the model sits.
    setup: bedev_import::Setup,
    /// How far the blank stands past the model.
    allowance: Allowance,
}

/// Why what follows `import` is not read.
#[derive(Debug, PartialEq)]
enum Unread {
    /// It is not written as `IMPORT_USAGE` says.
    Usage,
    Allowance(AllowanceError),
}

/// Reads what follows `import` on the command line.
fn import_words(words: &[String]) -> Result<Asked, Unread> {
    let mut options = Options::default();
    let mut file = None;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let asking = match word.as_str() {
            "--up" => Asking::Up,
            "--solid" => Asking::Solid,
            "--allowance" => Asking::Allowance,
            path if !path.starts_with('-') && file.is_none() => {
                file = Some(PathBuf::from(path));
                continue;
            }
            _ => return Err(Unread::Usage),
        };
        let value = words.next().ok_or(Unread::Usage)?;
        // Only an allowance is said to be wrong; the rest is the usage.
        options.read(asking, value).map_err(|e| match e {
            OptionError::Allowance(e) => Unread::Allowance(e),
            OptionError::Up(_) | OptionError::Solid(_) => Unread::Usage,
        })?;
    }
    Ok(Asked {
        file: file.ok_or(Unread::Usage)?,
        setup: options.setup,
        allowance: options.allowance,
    })
}

/// Runs the sidecar on a STEP file and gives the text that says the
/// model's surfaces, with a line for each thing the text cannot say.
fn import(asked: &Asked) -> Result<(String, Vec<String>), String> {
    let at = asked.file.display();
    let sidecar = bedev_import::Sidecar::at(SIDECAR).map_err(|e| e.to_string())?;
    let proposals = sidecar
        .propose(&asked.file, &asked.setup, &asked.allowance)
        .map_err(|e| format!("{at}: {e}"))?;
    let unsaid = proposals
        .unsaid
        .iter()
        .map(|unsaid| format!("{at}: {unsaid}"))
        .collect();
    Ok((proposals.text(), unsaid))
}

fn main() -> ExitCode {
    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        None | Some("help") | Some("--help") | Some("-h") => {
            println!("usage: cargo bedev <command>\n");
            // A build with no window does not offer one.
            let built = |name: &str| cfg!(feature = "window") || name != "ui";
            for (name, what) in COMMANDS.iter().filter(|(name, _)| built(name)) {
                println!("  {name:<10} {what}");
            }
            ExitCode::SUCCESS
        }
        Some("emit") => {
            let words: Vec<String> = std::env::args().skip(2).collect();
            let Some(asked) = emit_words(&words) else {
                eprintln!("{EMIT_USAGE}");
                return ExitCode::from(2);
            };
            let emitted = match emit(&asked) {
                Ok(emitted) => emitted,
                Err(why) => {
                    eprintln!("bedev emit: {why}");
                    return ExitCode::FAILURE;
                }
            };
            eprintln!("checked: {}", emitted.checked);
            for finding in &emitted.findings {
                eprintln!("finding: {finding}");
            }
            for warning in &emitted.warnings {
                eprintln!("warning: {warning}");
            }
            for line in &emitted.engagement {
                eprintln!("report: {line}");
            }
            let at = asked.file.display();
            if emitted.found > 0 && !asked.with_findings {
                let found = findings_said(emitted.found);
                eprintln!(
                    "bedev emit: {at}: {found}, so no program is written; `--with-findings` writes it all the same"
                );
                return ExitCode::from(FOUND);
            }
            for time in &emitted.times {
                eprintln!("time: {time}");
            }
            let Some(files) = &emitted.files else {
                // Sheets asked for are printed in the programs' place.
                match &emitted.sheets {
                    Some(sheets) => sheets.iter().for_each(|text| print!("{text}")),
                    None => emitted
                        .programs
                        .iter()
                        .for_each(|(_, text)| print!("{text}")),
                }
                return ExitCode::SUCCESS;
            };
            let dir = files.first().and_then(|file| file.parent());
            let made = match dir {
                Some(dir) => {
                    std::fs::create_dir_all(dir).map_err(|e| NotWritten::Io(dir.to_path_buf(), e))
                }
                None => Ok(()),
            };
            // Each sheet is written beside its program, and with the
            // programs all are written or none.
            let sheet_files: Vec<PathBuf> = match &emitted.sheets {
                Some(_) => files.iter().map(|file| sheet_file(file)).collect(),
                None => Vec::new(),
            };
            let sheets = emitted.sheets.iter().flatten();
            let mut texts: Vec<(&Path, &str)> = Vec::new();
            let mut sheets = sheet_files.iter().zip(sheets);
            for (file, (_, text)) in files.iter().zip(&emitted.programs) {
                texts.push((file.as_path(), text.as_str()));
                if let Some((file, text)) = sheets.next() {
                    texts.push((file.as_path(), text.as_str()));
                }
            }
            match made.and_then(|()| write_whole(&texts)) {
                Ok(()) => {
                    for (file, _) in &texts {
                        println!("{}", file.display());
                    }
                    ExitCode::SUCCESS
                }
                Err(why) => {
                    eprintln!("bedev emit: {why}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("check") => {
            let words: Vec<String> = std::env::args().skip(2).collect();
            let Some(asked) = check_words(&words) else {
                eprintln!("{CHECK_USAGE}");
                return ExitCode::from(2);
            };
            let said = match check(&asked) {
                Ok(said) => said,
                Err(why) => {
                    eprintln!("bedev check: {why}");
                    return ExitCode::FAILURE;
                }
            };
            print!("{}", said.text);
            if said.findings > 0 {
                let at = asked.file.display();
                eprintln!("bedev check: {at}: {}", findings_said(said.findings));
                return ExitCode::from(FOUND);
            }
            ExitCode::SUCCESS
        }
        Some("compare") => {
            let words: Vec<String> = std::env::args().skip(2).collect();
            let Some(asked) = compare::words(&words) else {
                eprintln!("{}", compare::USAGE);
                return ExitCode::from(2);
            };
            match compare::compare(&asked) {
                Ok(text) => {
                    print!("{text}");
                    ExitCode::SUCCESS
                }
                Err(why) => {
                    eprintln!("bedev compare: {why}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("import") => {
            let words: Vec<String> = std::env::args().skip(2).collect();
            let asked = match import_words(&words) {
                Ok(asked) => asked,
                Err(why) => {
                    if let Unread::Allowance(why) = why {
                        eprintln!("bedev import: {why}");
                    }
                    eprintln!("{IMPORT_USAGE}");
                    return ExitCode::from(2);
                }
            };
            match import(&asked) {
                Ok((text, unsaid)) => {
                    for line in unsaid {
                        eprintln!("not said: {line}");
                    }
                    print!("{text}");
                    ExitCode::SUCCESS
                }
                Err(why) => {
                    eprintln!("bedev import: {why}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("propose") => {
            let words: Vec<String> = std::env::args().skip(2).collect();
            let Some(asked) = propose_words(&words) else {
                eprintln!("{PROPOSE_USAGE}");
                return ExitCode::from(2);
            };
            let proposed = match propose(&asked) {
                Ok(proposed) => proposed,
                Err(why) => {
                    eprintln!("bedev propose: {why}");
                    return ExitCode::FAILURE;
                }
            };
            print!("{}", proposed.shown);
            if asked.write {
                if let Err(why) = rewrite(&asked.file, &proposed.read, &proposed.written) {
                    eprintln!("bedev propose: {why}");
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        #[cfg(feature = "window")]
        Some("ui") => {
            let mut pace = bedev_view::Pace::Display;
            let mut project = None;
            let mut fresh = false;
            for word in std::env::args().skip(2) {
                match word.as_str() {
                    "--no-vsync" => pace = bedev_view::Pace::Free,
                    "--fresh" => fresh = true,
                    file if !file.starts_with('-') && project.is_none() => {
                        project = Some(std::path::PathBuf::from(file));
                    }
                    _ => {
                        eprintln!("usage: cargo bedev ui [file.part] [--fresh] [--no-vsync]");
                        return ExitCode::from(2);
                    }
                }
            }
            match bedev_view::run(pace, project.as_deref(), fresh, Path::new(SIDECAR)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(why) => {
                    eprintln!("bedev ui: {why}");
                    ExitCode::FAILURE
                }
            }
        }
        #[cfg(not(feature = "window"))]
        Some("ui") => {
            eprintln!("bedev ui: this build has no window; build with the `window` feature");
            ExitCode::from(2)
        }
        Some(cmd) => {
            eprintln!("bedev: unknown command `{cmd}`. Try `cargo bedev help`.");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_emit_is_asked_for_with_the_setup_and_the_folder() {
        let read = |line: &str| {
            let words: Vec<String> = line.split(' ').map(str::to_string).collect();
            emit_words(&words)
        };
        assert_eq!(
            read("a.part"),
            Some(EmitAsked {
                file: PathBuf::from("a.part"),
                ..EmitAsked::default()
            })
        );
        let asked = read("--setup Top a.part --out nc --report").unwrap();
        assert_eq!(asked.setup.as_deref(), Some("Top"));
        assert_eq!(asked.out, Some(PathBuf::from("nc")));
        assert!(asked.report && !asked.with_findings && !asked.sheet);
        assert!(read("a.part --sheet").unwrap().sheet);
        assert!(read("a.part --with-findings").unwrap().with_findings);
        for line in [
            "--setup Top",
            "a.part --setup",
            "a.part --out",
            "a.part b.part",
            "a.part --on",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
        assert_eq!(read("a.part --setup A --setup B"), None);
    }

    #[test]
    fn a_check_is_asked_for_with_its_file_and_as_json_or_not() {
        let read = |line: &str| {
            let words: Vec<String> = line.split(' ').map(str::to_string).collect();
            check_words(&words)
        };
        assert_eq!(
            read("a.part"),
            Some(CheckAsked {
                file: PathBuf::from("a.part"),
                json: false
            })
        );
        assert!(read("--json a.part").unwrap().json);
        for line in ["--json", "a.part b.part", "a.part --setup Top"] {
            assert_eq!(read(line), None, "{line}");
        }
    }

    #[test]
    fn a_proposal_is_asked_for_with_its_library_setup_material_and_machine() {
        let read = |line: &str| {
            let words: Vec<String> = line.split(' ').map(str::to_string).collect();
            propose_words(&words)
        };
        assert_eq!(
            read("a.part"),
            Some(ProposeAsked {
                file: PathBuf::from("a.part"),
                ..ProposeAsked::default()
            })
        );
        let asked =
            read("--library l.txt a.part --setup Top --material 6061 --machine Mill --write")
                .unwrap();
        assert_eq!(asked.library, Some(PathBuf::from("l.txt")));
        assert_eq!(asked.setup.as_deref(), Some("Top"));
        assert_eq!(asked.material.as_deref(), Some("6061"));
        assert_eq!(asked.machine.as_deref(), Some("Mill"));
        assert!(asked.write);
        for line in [
            "--setup Top",
            "a.part --library",
            "a.part --setup A --setup B",
            "a.part b.part",
            "a.part --on",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }

    #[test]
    fn the_programs_asked_for_are_one_named_or_all_to_a_folder() {
        let one = vec!["Top".to_string()];
        let two = vec!["Top".to_string(), "Side".to_string()];
        let asked = |setup: Option<&str>, out: bool| EmitAsked {
            setup: setup.map(str::to_string),
            out: out.then(|| PathBuf::from("nc")),
            ..EmitAsked::default()
        };
        assert_eq!(chosen(&one, &asked(None, false)), Ok(vec![&one[0]]));
        assert_eq!(chosen(&two, &asked(Some("Side"), false)), Ok(vec![&two[1]]));
        assert_eq!(chosen(&two, &asked(None, true)), Ok(vec![&two[0], &two[1]]));
        assert_eq!(chosen(&two, &asked(Some("Top"), true)), Ok(vec![&two[0]]));
        let refused = chosen(&two, &asked(None, false)).unwrap_err();
        assert!(refused.contains("`Top` and `Side`") && refused.contains("--setup Top"));
        let refused = chosen(&two, &asked(Some("Back"), false)).unwrap_err();
        assert!(refused.contains("`Back`"), "{refused}");
        assert_eq!(chosen(&[], &asked(Some("Back"), false)), Ok(Vec::new()));
        assert_eq!(
            program_file(Path::new("nc"), Path::new("parts/disc.part"), "Top"),
            Ok(Path::new("nc").join("disc.Top.nc"))
        );
        assert_eq!(
            sheet_file(&Path::new("nc").join("disc.Top.nc")),
            Path::new("nc").join("disc.Top.sheet.txt")
        );
        assert!(program_file(Path::new("nc"), Path::new("disc.part"), "../Top").is_err());
        let files = |setups: &[&str]| {
            let setups: Vec<String> = setups.iter().map(|s| s.to_string()).collect();
            let setups: Vec<&String> = setups.iter().collect();
            program_files(Path::new("nc"), Path::new("disc.part"), &setups)
        };
        assert_eq!(files(&["Top", "Side"]).map(|f| f.len()), Ok(2));
        let refused = files(&["Top", "Side", "top"]).unwrap_err();
        assert!(refused.contains("`Top` and `top`"), "{refused}");
    }

    #[test]
    fn a_file_is_given_new_text_only_while_it_holds_what_was_read() {
        let dir = std::env::temp_dir().join(format!("bedev-cli-rewrite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.part");
        std::fs::write(&file, "read\n").unwrap();
        rewrite(&file, "read\n", "proposed\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "proposed\n");
        // Changed since it was read, it keeps what it holds.
        std::fs::write(&file, "typed since\n").unwrap();
        let refused = rewrite(&file, "read\n", "proposed\n").unwrap_err();
        assert!(matches!(&refused, NotWritten::Changed(f) if f == &file));
        assert!(refused
            .to_string()
            .contains("was changed after it was read"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "typed since\n");
        // Nothing else is left in its folder.
        let held: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(held.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_import_is_asked_for_with_how_the_model_sits_and_its_blank() {
        let read = |line: &str| {
            let words: Vec<String> = line.split(' ').map(str::to_string).collect();
            import_words(&words)
        };
        let asked = read("a.step").unwrap();
        assert_eq!(
            (asked.setup, asked.allowance),
            (Default::default(), Default::default())
        );
        let asked = read("--up z- a.step --solid 2 --allowance 2,bottom=5").unwrap();
        assert_eq!(asked.file, PathBuf::from("a.step"));
        assert_eq!(asked.setup.up, bedev_import::Up::ZMinus);
        assert_eq!(asked.setup.solid, Some(2));
        assert_eq!(asked.setup.allowance, Allowance::default());
        assert_eq!(asked.allowance, Allowance::parse("2,bottom=5").unwrap());
        assert_eq!(
            read("a.step --allowance -2"),
            Err(Unread::Allowance(AllowanceError::Word("-2".to_string())))
        );
        for line in [
            "--up z-",
            "a.step --allowance",
            "a.step b.step",
            "a.step --on",
        ] {
            assert_eq!(read(line), Err(Unread::Usage), "{line}");
        }
    }

    #[test]
    fn an_emit_says_how_finely_its_check_looked() {
        // A blank 100 long, so 256 cells of 0.390625.
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../bedev-oracle/cases/step.part"
        );
        let asked = EmitAsked {
            file: PathBuf::from(file),
            ..EmitAsked::default()
        };
        let emitted = emit(&asked).expect("emitted");
        assert_eq!(
            emitted.checked,
            format!("{file}: cells of 0.391 mm, tolerance 0.01 mm")
        );
    }
}
