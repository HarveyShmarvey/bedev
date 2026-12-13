//! The `bedev` binary. Run it as `cargo bedev <command>`.

use std::process::ExitCode;

const COMMANDS: &[(&str, &str)] = &[
    ("import", "STEP file -> geometry and feature proposals"),
    ("plan", "features, tools and operations -> paths"),
    ("simulate", "paths -> material state"),
    ("verify", "check gouges, leftover, collisions, engagement"),
    (
        "emit",
        "paths + machine -> G-code, checked by reading it back",
    ),
    ("ui", "open the window"),
];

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
