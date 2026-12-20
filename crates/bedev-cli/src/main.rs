//! The `bedev` binary. Run it as `cargo bedev <command>`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bedev_import::{Allowance, AllowanceError, Asking, OptionError, Options};
use bedev_project::{Checks, Line, Project};
use bedev_verify::BodyPart;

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
        "a project and its machine -> G-code, checked by reading it back. `--report` says how much of the tool each run puts in the cut",
    ),
    (
        "ui",
        "open the window, on a project when given its file. `--fresh` opens it as it first looked, whatever is remembered. `--no-vsync` draws frames without waiting for the display",
    ),
];

/// How deep a gouge or a reposition through material must be to be
/// warned of, in millimetres.
const TOLERANCE: f64 = 0.01;

/// What `emit` gives: the program, what the check warns of, and how much
/// of the tool each run put in the cut.
struct Emitted {
    program: String,
    warnings: Vec<String>,
    engagement: Vec<String>,
}

/// Words joined as a list is said: `a`, `a and b`, `a, b and c`.
fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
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
            engagement.push(format!("{at}: line {}: {found}", run.line));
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
    // Only what is left standing is warned of.
    if let Some(left) = report.leftover.as_ref().filter(|left| left.cells > 0) {
        warnings.push(format!("{at}: {left}"));
    }
    let program = project
        .program(&machine, &planned)
        .map_err(|e| format!("{at}: {e}"))?;
    Ok(Emitted {
        program,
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
            for (name, what) in COMMANDS {
                println!("  {name:<10} {what}");
            }
            ExitCode::SUCCESS
        }
        Some("emit") => {
            const USAGE: &str = "usage: cargo bedev emit <file.part> [--report]";
            let mut file = None;
            let mut report = false;
            for word in std::env::args().skip(2) {
                match word.as_str() {
                    "--report" => report = true,
                    path if !path.starts_with('-') && file.is_none() => {
                        file = Some(PathBuf::from(path));
                    }
                    _ => {
                        eprintln!("{USAGE}");
                        return ExitCode::from(2);
                    }
                }
            }
            let Some(path) = file else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            match emit(&path, report) {
                Ok(emitted) => {
                    for warning in emitted.warnings {
                        eprintln!("warning: {warning}");
                    }
                    for line in emitted.engagement {
                        eprintln!("report: {line}");
                    }
                    print!("{}", emitted.program);
                    ExitCode::SUCCESS
                }
                Err(why) => {
                    eprintln!("bedev emit: {why}");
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
