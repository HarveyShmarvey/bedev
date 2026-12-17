//! The `bedev` binary. Run it as `cargo bedev <command>`.

use std::path::Path;
use std::process::ExitCode;

use bedev_project::Project;

const COMMANDS: &[(&str, &str)] = &[
    ("import", "STEP file -> geometry"),
    ("plan", "surfaces, tools and runs -> paths"),
    ("simulate", "paths -> material state"),
    ("verify", "check gouges, leftover, collisions, engagement"),
    (
        "emit",
        "a project and its machine -> G-code, checked by reading it back",
    ),
    (
        "ui",
        "open the window, on a project when given its file. `--no-vsync` draws frames without waiting for the display, `--own-loop` runs the window on bedev's event loop in place of Iced's",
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
        Some("ui") => {
            let mut pace = bedev_view::Pace::Display;
            let mut by = bedev_view::Loop::Iced;
            let mut project = None;
            for word in std::env::args().skip(2) {
                match word.as_str() {
                    "--no-vsync" => pace = bedev_view::Pace::Free,
                    "--own-loop" => by = bedev_view::Loop::Own,
                    file if !file.starts_with('-') && project.is_none() => {
                        project = Some(std::path::PathBuf::from(file));
                    }
                    _ => {
                        eprintln!("usage: cargo bedev ui [file.part] [--no-vsync] [--own-loop]");
                        return ExitCode::from(2);
                    }
                }
            }
            match bedev_view::run(pace, by, project.as_deref()) {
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
