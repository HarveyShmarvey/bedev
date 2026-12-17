//! The `bedev` binary. Run it as `cargo bedev <command>`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bedev_project::Project;

const COMMANDS: &[(&str, &str)] = &[
    (
        "import",
        "a STEP file -> the statements that say its surfaces. `--up z-` and `--solid 2` say how the model sits",
    ),
    ("plan", "surfaces, tools and runs -> paths"),
    ("simulate", "paths -> material state"),
    ("verify", "check gouges, leftover, collisions, engagement"),
    (
        "emit",
        "a project and its machine -> G-code, checked by reading it back",
    ),
    (
        "ui",
        "open the window, on a project when given its file. `--fresh` opens it as it first looked, whatever is remembered. `--no-vsync` draws frames without waiting for the display",
    ),
];

/// How deep a gouge or a reposition through material must be to be
/// warned of, in millimetres.
const TOLERANCE: f64 = 0.01;

/// Reads a project and the machine it names, plans and checks every run,
/// and gives the program with what the check found.
fn emit(path: &Path) -> Result<(String, Vec<String>), String> {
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
    let found = project
        .check(&planned, TOLERANCE)
        .map_err(|e| format!("{at}: {e}"))?;
    let mut warnings = Vec::new();
    for (run, findings) in project.runs.iter().zip(&found) {
        for finding in findings {
            warnings.push(format!("{at}: line {}: {finding}", run.line));
        }
    }
    let program = project
        .program(&machine, &planned)
        .map_err(|e| format!("{at}: {e}"))?;
    Ok((program, warnings))
}

/// Where the sidecar is: in the workspace this binary was built from.
const SIDECAR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../sidecar");

const IMPORT_USAGE: &str =
    "usage: cargo bedev import <file.step> [--up x+|x-|y+|y-|z+|z-] [--solid N]";

/// What follows `import` on the command line: the STEP file and how the
/// model sits. `None` when it is not written that way.
fn import_words(words: &[String]) -> Option<(PathBuf, bedev_import::Setup)> {
    let mut setup = bedev_import::Setup::default();
    let mut file = None;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--up" => setup.up = bedev_import::Up::from_word(words.next()?)?,
            "--solid" => setup.solid = Some(words.next()?.parse().ok()?),
            path if !path.starts_with('-') && file.is_none() => file = Some(PathBuf::from(path)),
            _ => return None,
        }
    }
    Some((file?, setup))
}

/// Runs the sidecar on a STEP file and gives the text that says the
/// model's surfaces, with a line for each thing the text cannot say.
fn import(path: &Path, setup: &bedev_import::Setup) -> Result<(String, Vec<String>), String> {
    let at = path.display();
    let sidecar = bedev_import::Sidecar::at(SIDECAR).map_err(|e| e.to_string())?;
    // The sidecar's files go to a folder of this run's own, removed after.
    let out = std::env::temp_dir().join(format!("bedev_import_{}", std::process::id()));
    let imported = sidecar.import_step(path, &out, setup);
    // A folder left behind is not worth failing the import for.
    let _ = std::fs::remove_dir_all(&out);
    let imported = imported.map_err(|e| format!("{at}: {e}"))?;
    let proposals = bedev_import::propose(&imported.faces);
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
            let Some(path) = std::env::args().nth(2) else {
                eprintln!("usage: cargo bedev emit <file.part>");
                return ExitCode::from(2);
            };
            match emit(Path::new(&path)) {
                Ok((program, warnings)) => {
                    for warning in warnings {
                        eprintln!("warning: {warning}");
                    }
                    print!("{program}");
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
            let Some((path, setup)) = import_words(&words) else {
                eprintln!("{IMPORT_USAGE}");
                return ExitCode::from(2);
            };
            match import(&path, &setup) {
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
            match bedev_view::run(pace, project.as_deref(), fresh) {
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
