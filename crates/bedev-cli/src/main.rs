//! The `bedev` binary. Run it as `cargo bedev <command>`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bedev_import::{Allowance, AllowanceError};
use bedev_project::{Checks, Line, Project};
use bedev_verify::{BodyPart, Engagement, Leftover};

const COMMANDS: &[(&str, &str)] = &[
    (
        "import",
        "a STEP file -> the statements that say its surfaces. `--up z-` and `--solid 2` say how the model sits, and `--allowance 2` how far the blank stands past it",
    ),
    ("plan", "surfaces, tools and runs -> paths"),
    ("simulate", "paths -> material state"),
    ("verify", "check gouges, leftover, collisions, engagement"),
    (
        "emit",
        "a project and its machine -> a program for each setup, checked by reading it back. `--setup Top` prints that setup's, `--out DIR` writes each to DIR as <project>.<setup>.nc, and `--report` says how much of the tool each run puts in the cut",
    ),
    (
        "ui",
        "open the window, on a project when given its file. `--fresh` opens it as it first looked, whatever is remembered. `--no-vsync` draws frames without waiting for the display",
    ),
];

/// How deep a gouge or a reposition through material must be to be
/// warned of, in millimetres.
const TOLERANCE: f64 = 0.01;

/// What `emit` gives: the program of each setup with the setup's name,
/// what the check warns of, and how much of the tool each run put in the
/// cut.
struct Emitted {
    programs: Vec<(String, String)>,
    warnings: Vec<String>,
    engagement: Vec<String>,
}

const EMIT_USAGE: &str =
    "usage: cargo bedev emit <file.part> [--setup NAME] [--out DIR] [--report]";

/// What follows `emit` on the command line.
#[derive(Debug, Default, PartialEq)]
struct EmitAsked {
    file: PathBuf,
    /// The one setup whose program is asked for.
    setup: Option<String>,
    /// The folder each program is written to, as a file of its own.
    out: Option<PathBuf>,
    report: bool,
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
            "--setup" if asked.setup.is_none() => asked.setup = Some(words.next()?.clone()),
            "--out" if asked.out.is_none() => asked.out = Some(PathBuf::from(words.next()?)),
            path if !path.starts_with('-') && file.is_none() => file = Some(PathBuf::from(path)),
            _ => return None,
        }
    }
    asked.file = file?;
    Some(asked)
}

/// The programs asked for, of those written, with the setup's name of
/// each: all of them with a folder to write them to or when there is one,
/// the one named, or else none and why.
fn chosen<'a>(
    programs: &'a [(String, String)],
    asked: &EmitAsked,
) -> Result<Vec<&'a (String, String)>, String> {
    let names: Vec<String> = programs
        .iter()
        .map(|(name, _)| format!("`{name}`"))
        .collect();
    match &asked.setup {
        Some(setup) => match programs.iter().find(|(name, _)| name == setup) {
            Some(program) => Ok(vec![program]),
            None => Err(format!(
                "no runs are in a setup `{setup}`; runs are in {}",
                listed(&names)
            )),
        },
        None if programs.len() == 1 || asked.out.is_some() => Ok(programs.iter().collect()),
        None => Err(format!(
            "the project has a program for each of its setups, {}: name one with `--setup {}`, or write each to a file with `--out DIR`",
            listed(&names),
            programs[0].0
        )),
    }
}

/// The file a setup's program is written to in a folder: the project's
/// file's name less its extension, then the setup's name, then `.nc`.
fn program_file(dir: &Path, project: &Path, setup: &str) -> Result<PathBuf, String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if setup.is_empty() || !setup.chars().all(plain) {
        return Err(format!(
            "setup `{setup}` is not written with letters, digits, `_` and `-` alone, so it does not name a file"
        ));
    }
    let stem = project
        .file_stem()
        .map_or_else(|| "program".into(), |s| s.to_string_lossy());
    Ok(dir.join(format!("{stem}.{setup}.nc")))
}

/// Words joined as a list is said: `a`, `a and b`, `a, b and c`.
fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// One line that says how much of the tool a run put in the cut.
fn engaged(found: &Engagement) -> String {
    let (Some(axial), Some(radial)) = (found.axial, found.radial) else {
        return "no cut meets material".to_string();
    };
    let flutes = match found.flute_length {
        Some(length) => format!(", with flutes {length:.3} mm long"),
        None => String::new(),
    };
    format!(
        "the tool is at most {:.3} mm deep in the cut, at step {}, and {:.3} mm wide, at step {}{flutes}",
        axial.amount, axial.step, radial.amount, radial.step
    )
}

/// One line that says what is left standing, if anything is.
fn left_standing(left: &Leftover) -> Option<String> {
    if left.cells == 0 {
        return None;
    }
    let mut line = format!(
        "{:.1} cubic mm is left standing that the finished part does not keep",
        left.volume
    );
    if let Some(deepest) = left.deepest {
        line.push_str(&format!(
            ", the thickest {:.3} mm at ({:.3}, {:.3}, {:.3})",
            deepest.thickness, deepest.at.x, deepest.at.y, deepest.at.z
        ));
    }
    if left.unprobed > 0 {
        line.push_str(", and it may be thicker where it was not measured");
    }
    Some(line)
}

/// Reads a project and the machine it names, plans and checks every run,
/// and gives the program with what the check found. `engagement` says
/// whether how much of the tool is in the cut is measured too.
fn emit(path: &Path, engagement: bool) -> Result<Emitted, String> {
    let at = path.display();
    let read =
        |path: &Path| std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let project = Project::read(&read(path)?).map_err(|e| format!("{at}: {e}"))?;
    let Some(name) = &project.machine else {
        return Err(format!("{at}: the project has no `machine` line"));
    };
    // The machine's file is looked for beside the project's.
    let beside = path.with_file_name(name);
    let machine = bedev_project::machine(&read(&beside)?)
        .map_err(|e| format!("{}: {e}", beside.display()))?;
    let planned = project.plan().map_err(|e| format!("{at}: {e}"))?;
    let checks = Checks {
        engagement,
        ..Checks::ALL
    };
    let report = project
        .report(&planned, checks, TOLERANCE)
        .map_err(|e| format!("{at}: {e}"))?;
    let mut warnings = Vec::new();
    let mut engagement = Vec::new();
    // The parts of each tool that no run could judge, by the tool's
    // place among the project's.
    let mut unjudged: BTreeMap<usize, BTreeSet<BodyPart>> = BTreeMap::new();
    for (run, found) in project.runs.iter().zip(&report.runs) {
        for finding in found.findings.iter().flatten() {
            warnings.push(format!("{at}: line {}: {finding}", run.line));
        }
        if let Some(body) = &found.body {
            for touch in &body.touches {
                warnings.push(format!("{at}: line {}: {touch}", run.line));
            }
            if !body.unjudged.is_empty() {
                unjudged
                    .entry(run.tool)
                    .or_default()
                    .extend(body.unjudged.iter().copied());
            }
        }
        if let Some(found) = &found.engagement {
            engagement.push(format!("{at}: line {}: {}", run.line, engaged(found)));
        }
    }
    for (tool, parts) in unjudged {
        let line = project
            .statement(Line::Tool, tool)
            .map_or(0, |s| project.statements[s].first);
        let parts: Vec<String> = parts.iter().map(BodyPart::to_string).collect();
        warnings.push(format!(
            "{at}: line {line}: `{}` does not state its {}, so whether that touches anything is not judged",
            project.tools[tool].name,
            listed(&parts)
        ));
    }
    if let Some(line) = report.leftover.as_ref().and_then(left_standing) {
        warnings.push(format!("{at}: {line}"));
    }
    let programs = project
        .programs(&machine, &planned)
        .map_err(|e| format!("{at}: {e}"))?
        .into_iter()
        .map(|p| (project.setups[p.setup].name.clone(), p.text))
        .collect();
    Ok(Emitted {
        programs,
        warnings,
        engagement,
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
    let mut setup = bedev_import::Setup::default();
    let mut allowance = Allowance::default();
    let mut file = None;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(Unread::Usage);
        match word.as_str() {
            "--up" => {
                setup.up = bedev_import::Up::from_word(value()?).ok_or(Unread::Usage)?;
            }
            "--solid" => setup.solid = Some(value()?.parse().map_err(|_| Unread::Usage)?),
            "--allowance" => {
                allowance = Allowance::parse(value()?).map_err(Unread::Allowance)?;
            }
            path if !path.starts_with('-') && file.is_none() => file = Some(PathBuf::from(path)),
            _ => return Err(Unread::Usage),
        }
    }
    Ok(Asked {
        file: file.ok_or(Unread::Usage)?,
        setup,
        allowance,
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
            for (name, what) in COMMANDS {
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
            let emitted = match emit(&asked.file, asked.report) {
                Ok(emitted) => emitted,
                Err(why) => {
                    eprintln!("bedev emit: {why}");
                    return ExitCode::FAILURE;
                }
            };
            for warning in &emitted.warnings {
                eprintln!("warning: {warning}");
            }
            for line in &emitted.engagement {
                eprintln!("report: {line}");
            }
            let at = asked.file.display();
            let programs = match chosen(&emitted.programs, &asked) {
                Ok(programs) => programs,
                Err(why) => {
                    eprintln!("bedev emit: {at}: {why}");
                    return ExitCode::FAILURE;
                }
            };
            let Some(dir) = &asked.out else {
                for (_, text) in programs {
                    print!("{text}");
                }
                return ExitCode::SUCCESS;
            };
            let files: Result<Vec<PathBuf>, String> = programs
                .iter()
                .map(|(setup, _)| program_file(dir, &asked.file, setup))
                .collect();
            let written = files.and_then(|files| {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                for (file, (_, text)) in files.iter().zip(&programs) {
                    std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
                }
                Ok(files)
            });
            match written {
                Ok(files) => {
                    for file in files {
                        println!("{}", file.display());
                    }
                    ExitCode::SUCCESS
                }
                Err(why) => {
                    eprintln!("bedev emit: {at}: {why}");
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
        Some(cmd) if COMMANDS.iter().any(|(n, _)| *n == cmd) => {
            eprintln!("bedev {cmd}: not built yet");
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
        assert!(asked.report);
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
    fn the_programs_asked_for_are_one_named_or_all_to_a_folder() {
        let one = vec![("Top".to_string(), "%\n".to_string())];
        let two = vec![
            ("Top".to_string(), "%\nT1\n".to_string()),
            ("Side".to_string(), "%\nT2\n".to_string()),
        ];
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
        assert_eq!(
            program_file(Path::new("nc"), Path::new("parts/disc.part"), "Top"),
            Ok(Path::new("nc").join("disc.Top.nc"))
        );
        assert!(program_file(Path::new("nc"), Path::new("disc.part"), "../Top").is_err());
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
        assert_eq!(asked.setup.allowance, None);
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
}
