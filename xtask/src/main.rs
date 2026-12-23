//! Project tasks. Run as `cargo xtask <command>`. Same on Windows and Linux.
//!
//! This file is the single place that decides what a change needs to run.
//! CI calls the same commands, so local and CI can never disagree.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// Crates whose own source behaves differently per platform. A direct change
/// to one of these is what earns a Windows CI run.
const WINDOWS_SENSITIVE: &[&str] = &["bedev-view", "bedev-import"];

/// The crate that turns a project into a program. It and everything it is
/// built from decide the bytes of that program.
const WRITER: &str = "bedev-project";

/// Crates that decide a program without the writer depending on them: what
/// reads the project's files, the command that prints it, and the home of
/// the cases.
const BESIDE_THE_WRITER: &[&str] = &["bedev-session", "bedev-cli", "bedev-oracle"];

/// The projects whose programs both platforms must agree on.
const CASES: &str = "crates/bedev-oracle/cases";

/// Where `programs` has each case's programs written, a folder for each.
const WRITTEN: &str = "target/xtask-programs";

/// Crates nothing in the core may depend on, with who is allowed to.
const TOP_LAYERS: &[(&str, &[&str])] = &[
    (
        "bedev-session",
        &["bedev-session", "bedev-view", "bedev-cli"],
    ),
    ("bedev-view", &["bedev-view", "bedev-cli"]),
    ("bedev-cli", &["bedev-cli"]),
    ("bedev-oracle", &["bedev-oracle"]),
];

const USAGE: &str = "\
usage: cargo xtask <command>

  board                 print the board (the pinned issue). Read it first.
  affected [--base R]   list crates a change touches, with their dependents
  test [--base R]       run tests for affected crates only
       [--all]          ... for the whole workspace
       [--slow]         ... including tests marked #[ignore = \"slow\"]
  plan [--base R]       print what CI should run for this change
  programs              print every program of every case in
                        crates/bedev-oracle/cases, one for each setup. CI
                        compares what Windows and Linux print, byte for
                        byte.
  layers                fail if a core crate depends on the session, the
                        view, the CLI or the oracle
  oracle [name]         report what the previous engine did on every project
                        in oracle/, or on one, and how the new pipeline
                        compares. Differences are reported, never failed on.
  oracle name --gcode   print the program the new pipeline writes for one
                        project

R defaults to origin/main. Changes are measured from the merge base with R
and include uncommitted and untracked files.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let base = args
        .iter()
        .position(|a| a == "--base")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| "origin/main".to_string());

    let result = match args.first().map(String::as_str) {
        Some("board") => board(),
        Some("affected") => affected(&base),
        Some("test") => test(&base, flag("--all"), flag("--slow")),
        Some("plan") => plan(&base),
        Some("programs") => programs(),
        Some("layers") => layers(),
        Some("oracle") => oracle(&args[1..]),
        _ => {
            println!("{USAGE}");
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("xtask: {msg}");
            ExitCode::FAILURE
        }
    }
}

// ---------------------------------------------------------------- scope

/// What a set of changed files requires.
#[derive(Debug, PartialEq)]
enum Scope {
    /// Docs only, or nothing changed. Compile nothing.
    Nothing,
    /// These crates changed directly.
    Crates(BTreeSet<String>),
    /// Something global changed, or the change could not be measured.
    Everything,
}

/// What one path touches. `None` means docs: it needs nothing.
fn classify(path: &str) -> Option<Scope> {
    let p = path.replace('\\', "/");
    let is_doc = p.ends_with(".md")
        || p.starts_with("docs/")
        || p.starts_with("oracle/")
        || p.starts_with(".claude/")
        || p.starts_with("LICENSE")
        || p == ".gitignore";
    if is_doc {
        return None;
    }
    if let Some(rest) = p.strip_prefix("crates/") {
        if let Some((name, _)) = rest.split_once('/') {
            return Some(Scope::Crates(BTreeSet::from([name.to_string()])));
        }
    }
    if p.starts_with("sidecar/") {
        return Some(Scope::Crates(BTreeSet::from(["bedev-import".to_string()])));
    }
    // Root manifests, toolchain, CI, xtask, and anything unrecognised.
    Some(Scope::Everything)
}

fn scope_of<'a>(paths: impl IntoIterator<Item = &'a str>) -> Scope {
    let mut crates = BTreeSet::new();
    for path in paths {
        match classify(path) {
            None | Some(Scope::Nothing) => {}
            Some(Scope::Everything) => return Scope::Everything,
            Some(Scope::Crates(c)) => crates.extend(c),
        }
    }
    if crates.is_empty() {
        Scope::Nothing
    } else {
        Scope::Crates(crates)
    }
}

/// Changed files since the merge base with `base`, plus uncommitted and
/// untracked files. `None` when git cannot answer; callers then run everything.
fn changed_files(base: &str) -> Option<Vec<String>> {
    let merge_base = capture("git", &["merge-base", "HEAD", base])?;
    let diff = capture("git", &["diff", "--name-only", merge_base.trim()])?;
    let untracked = capture("git", &["ls-files", "--others", "--exclude-standard"])?;
    Some(
        diff.lines()
            .chain(untracked.lines())
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

fn scope(base: &str) -> Scope {
    match changed_files(base) {
        Some(files) => scope_of(files.iter().map(String::as_str)),
        None => {
            eprintln!("xtask: cannot compare against `{base}`; treating everything as changed");
            Scope::Everything
        }
    }
}

/// A crate and every workspace crate that depends on it.
fn with_dependents(krate: &str) -> Result<BTreeSet<String>, String> {
    let out = capture(
        "cargo",
        &["tree", "--workspace", "--invert", krate, "--prefix", "none"],
    )
    .ok_or_else(|| format!("`cargo tree` failed for {krate}"))?;
    Ok(out
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_string)
        .collect())
}

fn expand(direct: &BTreeSet<String>) -> Result<BTreeSet<String>, String> {
    let mut all = BTreeSet::new();
    for krate in direct {
        all.extend(with_dependents(krate)?);
    }
    Ok(all)
}

// ---------------------------------------------------------------- commands

fn affected(base: &str) -> Result<(), String> {
    match scope(base) {
        Scope::Nothing => println!("(nothing: docs only or no changes)"),
        Scope::Everything => println!("(everything)"),
        Scope::Crates(direct) => {
            for krate in expand(&direct)? {
                let mark = if direct.contains(&krate) {
                    "changed"
                } else {
                    "depends on a change"
                };
                println!("{krate:<16} {mark}");
            }
        }
    }
    Ok(())
}

fn test(base: &str, all: bool, slow: bool) -> Result<(), String> {
    let mut cmd = Command::new("cargo");
    cmd.arg("test");
    let what = if all { Scope::Everything } else { scope(base) };
    match what {
        Scope::Nothing => {
            println!("xtask: docs only or no changes. Nothing to test.");
            return Ok(());
        }
        Scope::Everything => {
            cmd.arg("--workspace");
        }
        Scope::Crates(direct) => {
            for krate in expand(&direct)? {
                cmd.args(["-p", &krate]);
            }
        }
    }
    if slow {
        cmd.args(["--", "--include-ignored"]);
    }
    run(cmd)
}

/// The workspace crates a change to which can change a program's bytes.
fn deciding() -> Result<BTreeSet<String>, String> {
    let out = capture(
        "cargo",
        &[
            "tree", "-p", WRITER, "--edges", "normal", "--prefix", "none",
        ],
    )
    .ok_or_else(|| format!("`cargo tree` failed for {WRITER}"))?;
    Ok(out
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| name.starts_with("bedev-"))
        .chain(BESIDE_THE_WRITER.iter().copied())
        .map(str::to_string)
        .collect())
}

fn plan(base: &str) -> Result<(), String> {
    let (code, windows, agree) = match scope(base) {
        Scope::Nothing => (false, false, false),
        Scope::Everything => (true, true, true),
        Scope::Crates(direct) => (
            true,
            direct
                .iter()
                .any(|c| WINDOWS_SENSITIVE.contains(&c.as_str())),
            !direct.is_disjoint(&deciding()?),
        ),
    };
    let lines = format!("code={code}\nwindows={windows}\nagree={agree}\n");
    print!("{lines}");
    if let Ok(path) = std::env::var("GITHUB_OUTPUT") {
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .and_then(|mut f| f.write_all(lines.as_bytes()))
            .map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    Ok(())
}

/// Print every program of every case, in name order, each under a line
/// naming the case: its file's name, and the setup's name after it where
/// the case has a program for more than one setup. The names and the
/// programs are the same bytes on every platform, so two platforms'
/// output can be compared whole.
///
/// The cases are written side by side, as many at once as the computer
/// has cores, and printed in name order when all are written.
fn programs() -> Result<(), String> {
    let mut names: Vec<String> = std::fs::read_dir(CASES)
        .map_err(|e| format!("cannot list {CASES}: {e}"))?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".part"))
        .collect();
    names.sort();
    if names.is_empty() {
        return Err(format!("no .part file in {CASES}"));
    }
    let writer = writer()?;
    let next = AtomicUsize::new(0);
    let written: Vec<OnceLock<Result<Written, String>>> =
        names.iter().map(|_| OnceLock::new()).collect();
    let at_once = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..at_once.min(names.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(name) = names.get(i) else { break };
                // Each index is taken once, so each cell is set once.
                let _ = written[i].set(write_case(&writer, name));
            });
        }
    });
    let mut stdout = std::io::stdout().lock();
    for (name, cell) in names.iter().zip(written) {
        let case = cell
            .into_inner()
            .ok_or_else(|| format!("{name} was not written"))??;
        eprint!("{}", case.said);
        stdout
            .write_all(&case.printed)
            .map_err(|e| format!("cannot print the programs of {name}: {e}"))?;
    }
    Ok(())
}

/// What writing one case gave.
struct Written {
    /// Its programs, each under the line that names it.
    printed: Vec<u8>,
    /// What the command that wrote them warned of.
    said: String,
}

/// Write the programs of the case in the file `name`, with the command at
/// `writer`. A command that fails is named with how it ended and all it
/// said.
fn write_case(writer: &Path, name: &str) -> Result<Written, String> {
    let file = format!("{CASES}/{name}");
    let stem = name.strip_suffix(".part").unwrap_or(name);
    let dir = format!("{WRITTEN}/{stem}");
    match std::fs::remove_dir_all(&dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("cannot empty {dir}: {e}"));
        }
        _ => {}
    }
    // Each program is written to a file of its own, and the files'
    // names are printed in the order of the setups.
    let out = Command::new(writer)
        .args(["emit", &file, "--out", &dir])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot start {}: {e}", writer.display()))?;
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    if !out.status.success() {
        return Err(format!(
            "no program for {file}: {} ended with {}, and said:\n{}",
            writer.display(),
            ended(out.status),
            if said.trim().is_empty() {
                "(nothing)"
            } else {
                said.trim_end()
            }
        ));
    }
    let listed = String::from_utf8(out.stdout)
        .map_err(|e| format!("the programs of {file} are not named in UTF-8: {e}"))?;
    let files: Vec<&str> = listed.lines().collect();
    if files.is_empty() {
        return Err(format!(
            "no program for {file}: {} named none",
            writer.display()
        ));
    }
    let mut printed = Vec::new();
    for written in &files {
        let text = std::fs::read(written).map_err(|e| format!("cannot read {written}: {e}"))?;
        let head = if files.len() == 1 {
            format!("== {name}\n")
        } else {
            // `<stem>.<setup>.nc`, in the folder.
            let setup = Path::new(written)
                .file_name()
                .and_then(|f| f.to_str())
                .and_then(|f| f.strip_prefix(&format!("{stem}.")))
                .and_then(|f| f.strip_suffix(".nc"))
                .ok_or_else(|| format!("{written} is not named for a setup of {file}"))?;
            format!("== {name} {setup}\n")
        };
        printed.extend_from_slice(head.as_bytes());
        printed.extend_from_slice(&text);
    }
    Ok(Written { printed, said })
}

/// Build the command that writes programs, once, and say where it is.
/// It is built beside this one: both are in the folder cargo builds into.
fn writer() -> Result<PathBuf, String> {
    let mut build = Command::new("cargo");
    build.args(["build", "--quiet", "--release", "-p", "bedev-cli"]);
    // Nothing the build says may reach what is printed.
    build.stdout(Stdio::null());
    run(build)?;
    let name = format!("bedev{}", std::env::consts::EXE_SUFFIX);
    let built = std::env::current_exe()
        .ok()
        .and_then(|me| Some(me.parent()?.parent()?.join("release").join(&name)))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("target/release").join(&name));
    if built.is_file() {
        Ok(built)
    } else {
        Err(format!(
            "built bedev-cli, and {} is not there",
            built.display()
        ))
    }
}

/// How a command ended, as the platform numbers it: Windows names what
/// stopped a command with a number that only reads in hex.
fn ended(status: ExitStatus) -> String {
    match status.code() {
        Some(code) if cfg!(windows) => format!("exit status {:#010x}", code as u32),
        _ => status.to_string(),
    }
}

fn layers() -> Result<(), String> {
    let mut bad = Vec::new();
    for (top, allowed) in TOP_LAYERS {
        for dependent in with_dependents(top)? {
            if !allowed.contains(&dependent.as_str()) {
                bad.push(format!("{dependent} depends on {top}"));
            }
        }
    }
    if bad.is_empty() {
        println!("xtask: layers ok");
        Ok(())
    } else {
        Err(format!("layering broken: {}", bad.join("; ")))
    }
}

/// Run the oracle's own binary, so this crate stays free of dependencies.
fn oracle(args: &[String]) -> Result<(), String> {
    let mut cmd = Command::new("cargo");
    cmd.args(["run", "--quiet", "--release", "-p", "bedev-oracle", "--"]);
    cmd.args(args);
    run(cmd)
}

/// Print the board. Never fails the session: if the board cannot be read,
/// say so loudly and let the agent stop on its own.
fn board() -> Result<(), String> {
    let body = capture(
        "gh",
        &[
            "issue",
            "list",
            "--label",
            "board",
            "--state",
            "open",
            "--limit",
            "1",
            "--json",
            "number,body",
            "--jq",
            r#".[0] | select(.) | "BOARD (issue #\(.number))\n\n\(.body)""#,
        ],
    );
    match body.as_deref().map(str::trim) {
        Some(text) if !text.is_empty() => println!("{text}"),
        Some(_) => println!(
            "BOARD NOT FOUND: no open issue labelled `board`. Do not start work. Tell the owner."
        ),
        None => println!(
            "BOARD UNREADABLE: `gh` is missing or not signed in. Do not start work until you have read the board."
        ),
    }
    Ok(())
}

// ---------------------------------------------------------------- helpers

fn capture(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run(mut cmd: Command) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("cannot start {cmd:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?} failed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crates(names: &[&str]) -> Scope {
        Scope::Crates(names.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn docs_need_nothing() {
        assert_eq!(
            scope_of(["README.md", "docs/ARCHITECTURE.md", "AGENTS.md"]),
            Scope::Nothing
        );
    }

    #[test]
    fn a_readme_inside_a_crate_is_still_docs() {
        assert_eq!(scope_of(["crates/bedev-path/README.md"]), Scope::Nothing);
    }

    #[test]
    fn crate_source_names_the_crate() {
        assert_eq!(
            scope_of(["crates/bedev-path/src/lib.rs", "docs/x.md"]),
            crates(&["bedev-path"])
        );
    }

    #[test]
    fn windows_paths_are_understood() {
        assert_eq!(
            scope_of([r"crates\bedev-stock\src\lib.rs"]),
            crates(&["bedev-stock"])
        );
    }

    #[test]
    fn the_sidecar_belongs_to_import() {
        assert_eq!(
            scope_of(["sidecar/import_step.py"]),
            crates(&["bedev-import"])
        );
    }

    #[test]
    fn global_files_mean_everything() {
        for path in [
            "Cargo.lock",
            "rust-toolchain.toml",
            ".github/workflows/ci.yml",
            "xtask/src/main.rs",
        ] {
            assert_eq!(scope_of([path]), Scope::Everything, "{path}");
        }
    }

    #[test]
    fn unknown_files_mean_everything() {
        assert_eq!(scope_of(["something/new.bin"]), Scope::Everything);
    }
}
