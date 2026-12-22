//! Reports what the previous engine did and how the new pipeline compares.
//! Run it as `cargo xtask oracle [name]`.

use std::path::Path;
use std::process::ExitCode;

use bedev_math::snap;
use bedev_oracle::{
    cases, compare, legs, projects, tally, Leg, Program, Project, Stray, ARC_CHORD, SPACING,
    TOLERANCE, TURN_TOLERANCE,
};

/// Where the projects are kept, from the workspace's root.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../oracle");

/// What became of one project.
enum Outcome {
    /// The previous engine wrote no program for it.
    NoProgram,
    Unreadable(String),
    Read {
        program: Program,
        /// The new pipeline's legs, or why it planned none. `None` when
        /// there is no case for the project.
        new: Option<Result<Vec<Leg>, String>>,
    },
}

/// What became of a project, with the new pipeline's case of this name
/// set beside its old program.
fn outcome(project: &Project, case: &str) -> Outcome {
    match project.old() {
        Ok(None) => Outcome::NoProgram,
        Err(e) => Outcome::Unreadable(e.to_string()),
        Ok(Some(program)) => Outcome::Read {
            program,
            new: cases::case(case).map(|planned| {
                planned
                    .map(|case| case.paths().flat_map(legs).collect())
                    .map_err(|e| e.to_string())
            }),
        },
    }
}

fn mm(v: f64) -> String {
    format!("{:.3}", snap(v))
}

fn metres(v: f64) -> String {
    format!("{:.3}", snap(v / 1000.0))
}

/// One side of a comparison, in words.
fn stray(which: &str, other: &str, s: Option<Stray>) -> String {
    match s {
        None => format!("{which} cuts nothing"),
        Some(s) if s.distance.is_infinite() => format!("{which} cuts and {other} cuts nothing"),
        Some(s) => format!(
            "{which} cuts lie up to {} mm from {other}, worst at ({}, {}, {}), and the tool axis differs by up to {} degrees",
            mm(s.distance),
            mm(s.at.x),
            mm(s.at.y),
            mm(s.at.z),
            mm(s.turn),
        ),
    }
}

/// The verdict on one project, as one short phrase.
fn verdict(program: &Program, new: &Option<Result<Vec<Leg>, String>>) -> (String, bool) {
    let new = match new {
        None => return ("no new path".to_string(), false),
        Some(Err(why)) => return (format!("refused: {why}"), false),
        Some(Ok(new)) => new,
    };
    let old: Vec<Leg> = program.legs().copied().collect();
    let d = compare(&old, new);
    if d.agrees() {
        ("agrees".to_string(), true)
    } else {
        let far = [d.old, d.new]
            .iter()
            .flatten()
            .map(|s| s.distance)
            .fold(0.0, f64::max);
        (format!("differs by up to {} mm", mm(far)), true)
    }
}

fn all(found: &[Project]) -> bool {
    let wide = found.iter().map(|p| p.name.len()).max().unwrap_or(0);
    println!(
        "{:<wide$}  {:>8}  {:>7}  {:>9}  new pipeline",
        "project", "sections", "cuts", "cut m"
    );
    let (mut read, mut none, mut bad, mut compared, mut agreed) = (0, 0, 0, 0, 0);
    for project in found {
        match outcome(project, &project.name) {
            Outcome::NoProgram => {
                none += 1;
                println!(
                    "{:<wide$}  the previous engine wrote no program",
                    project.name
                );
            }
            Outcome::Unreadable(why) => {
                bad += 1;
                println!("{:<wide$}  {why}", project.name);
            }
            Outcome::Read { program, new } => {
                read += 1;
                let t = tally(program.legs());
                let (phrase, was_compared) = verdict(&program, &new);
                if was_compared {
                    compared += 1;
                    if phrase == "agrees" {
                        agreed += 1;
                    }
                }
                println!(
                    "{:<wide$}  {:>8}  {:>7}  {:>9}  {phrase}",
                    project.name,
                    program.sections.len(),
                    t.cuts,
                    metres(t.cut),
                );
            }
        }
    }
    println!();
    println!(
        "{} projects: {read} old programs read, {none} with no old program, {bad} unreadable.",
        found.len()
    );
    println!(
        "{compared} compared with the new pipeline, {agreed} agreeing within {TOLERANCE} mm and {TURN_TOLERANCE} degrees."
    );
    println!(
        "Cases of the new pipeline's own, with no old program: {}.",
        cases::OWN.join(", ")
    );
    let held: Vec<&str> = cases::SETUPS.iter().map(|(case, _)| *case).collect();
    println!(
        "Cases that hold a part more than one way, each setup compared with the old program that cut it held so when named: {}.",
        held.join(", ")
    );
    let other: Vec<&str> = cases::OTHER_WAYS.iter().map(|(case, _)| *case).collect();
    println!(
        "Cases that cut a project another way, each compared with that project's old program when named: {}.",
        other.join(", ")
    );
    bad == 0
}

/// What checking the new pipeline's paths for a project finds.
fn checks(name: &str) {
    let Some(Ok(case)) = cases::case(name) else {
        return;
    };
    match case.fineness() {
        Err(why) => println!("  the new paths: no stock to cut them through: {why}"),
        Ok(fine) => println!(
            "  the new paths, cut through the stock and checked against the finished part, {fine}:"
        ),
    }
    match case.findings(bedev_project::TOLERANCE) {
        Err(why) => println!("     not checked: {why}"),
        Ok(found) => {
            for (n, path) in found.iter().enumerate() {
                for finding in path {
                    println!("     path {}: {finding}", n + 1);
                }
            }
            if found.iter().all(|path| path.is_empty()) {
                println!(
                    "     no gouge, no reposition through material, and the stock gained nothing"
                );
            }
        }
    }
    match case.program() {
        Err(why) => println!("  the new program: not written: {why}"),
        Ok(text) => println!(
            "  the new program: {} lines, read back to the poses it was written from. `cargo xtask oracle {name} --gcode` prints it",
            text.lines().count()
        ),
    }
}

/// Says what an old program holds, section by section.
fn said(program: &Program) {
    println!("  the old program, arcs read as chords within {ARC_CHORD} mm:");
    for (n, s) in program.sections.iter().enumerate() {
        let t = tally(&s.legs);
        let title = if s.title.is_empty() {
            "(untitled)"
        } else {
            &s.title
        };
        println!("  {}. {title}", n + 1);
        println!(
            "     tool T{}, offset {}, {} cuts over {} m, {} m of travel",
            s.tool,
            s.offset,
            t.cuts,
            metres(t.cut),
            metres(t.travel)
        );
        if let Some((lo, hi)) = t.reach {
            println!(
                "     cutting tips from ({}, {}, {}) to ({}, {}, {})",
                mm(lo[0]),
                mm(lo[1]),
                mm(lo[2]),
                mm(hi[0]),
                mm(hi[1]),
                mm(hi[2])
            );
        }
        if s.compensated > 0 {
            println!(
                "     {} cuts are written for the control to offset by the tool's radius: their poses are the programmed edge, not the tool's centre",
                s.compensated
            );
        }
    }
}

/// Says how an old program's cuts and the new pipeline's compare.
fn compared(program: &Program, new: &[Leg]) {
    let old: Vec<Leg> = program.legs().copied().collect();
    let d = compare(&old, new);
    println!(
        "  the new pipeline, cuts sampled every {SPACING} mm and held to {TOLERANCE} mm and {TURN_TOLERANCE} degrees:"
    );
    println!(
        "     {}",
        stray("the old program's", "the new path's", d.old)
    );
    println!(
        "     {}",
        stray("the new path's", "the old program's", d.new)
    );
    println!(
        "     {}",
        if d.agrees() {
            "they agree"
        } else {
            "they differ: a question to look into, not a fault"
        }
    );
}

/// Reports on a project, with the new pipeline's case of this name set
/// beside its old program.
fn one(project: &Project, case: &str) -> bool {
    if case == project.name {
        println!("{} (oracle/{}.cam)", project.name, project.name);
    } else {
        println!(
            "{case} (compared with the old program of oracle/{}.cam)",
            project.name
        );
    }
    let (program, new) = match outcome(project, case) {
        Outcome::NoProgram => {
            println!("  the previous engine wrote no program for it");
            return true;
        }
        Outcome::Unreadable(why) => {
            println!("  {why}");
            return false;
        }
        Outcome::Read { program, new } => (program, new),
    };
    said(&program);
    match new {
        None => println!("  the new pipeline: nothing plans a path for this project yet"),
        Some(Err(why)) => println!("  the new pipeline refused it: {why}"),
        Some(Ok(new)) => {
            compared(&program, &new);
            checks(case);
        }
    }
    true
}

/// Reports on a case that holds its part more than one way: each setup's
/// paths, as the machine sees them, beside the old program of the project
/// that cut the part held that way.
fn several(name: &str, setups: &[cases::Held], found: &[Project]) -> bool {
    println!(
        "{name} (a part held {} ways, each compared with the old program that cut it held so)",
        setups.len()
    );
    let case = match cases::case(name) {
        None => return true,
        Some(Err(why)) => {
            println!("  the new pipeline refused it: {why}");
            return true;
        }
        Some(Ok(case)) => case,
    };
    let mut sound = true;
    for (setup, of, zero) in setups {
        println!(
            "  setup {setup}, compared with the old program of oracle/{of}.cam, whose zero is at ({}, {}, {}) in the setup's frame",
            mm(zero[0]),
            mm(zero[1]),
            mm(zero[2])
        );
        let old = found.iter().find(|p| p.name == *of).map(Project::old);
        match old {
            None | Some(Ok(None)) => println!("  the previous engine wrote no program for it"),
            Some(Err(why)) => {
                println!("  {why}");
                sound = false;
            }
            Some(Ok(Some(program))) => {
                said(&program);
                let new: Vec<Leg> = case.seen(setup, *zero).iter().flat_map(legs).collect();
                compared(&program, &new);
            }
        }
    }
    checks(name);
    sound
}

/// Reports on a case that is no project of the previous engine's.
fn own(name: &str) {
    println!("{name} (a case of the new pipeline's own, with no old program to compare with)");
    match cases::case(name) {
        None => {}
        Some(Err(why)) => println!("  the new pipeline refused it: {why}"),
        Some(Ok(case)) => {
            for (n, path) in case.paths().enumerate() {
                let cuts = path
                    .steps
                    .iter()
                    .filter(|s| s.motion != bedev_path::Motion::Reposition)
                    .count();
                match path.steps.first().filter(|_| path.has_fixed_axis()) {
                    Some(first) => {
                        let a = first.pose.axis;
                        println!(
                            "  path {}: {} steps, {cuts} cuts, the tool standing along ({}, {}, {})",
                            n + 1,
                            path.steps.len(),
                            mm(a.x),
                            mm(a.y),
                            mm(a.z)
                        );
                    }
                    None => println!(
                        "  path {}: {} steps, {cuts} cuts, the tool turning as it goes",
                        n + 1,
                        path.steps.len()
                    ),
                }
            }
            checks(name);
        }
    }
}

/// Prints the program the new pipeline writes for a project, and nothing
/// else.
fn gcode(name: &str) -> ExitCode {
    let name = name.strip_suffix(".cam").unwrap_or(name);
    let written = match cases::case(name) {
        None => Err(format!("nothing plans a path for `{name}` yet")),
        Some(Err(why)) => Err(format!("the new pipeline refused `{name}`: {why}")),
        Some(Ok(case)) => case.program().map_err(|why| why.to_string()),
    };
    match written {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("oracle: {why}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let found = match projects(Path::new(ROOT)) {
        Ok(found) => found,
        Err(e) => {
            eprintln!("oracle: cannot list {ROOT}: {e}");
            return ExitCode::from(2);
        }
    };
    let sound = match args.as_slice() {
        [] => all(&found),
        [name] if !name.starts_with('-') => {
            let name = name.strip_suffix(".cam").unwrap_or(name);
            let of = cases::against(name).unwrap_or(name);
            match found.iter().find(|p| p.name == of) {
                Some(project) => one(project, name),
                None if cases::held(name).is_some() => {
                    several(name, cases::held(name).unwrap_or_default(), &found)
                }
                None if cases::OWN.contains(&name) => {
                    own(name);
                    true
                }
                None => {
                    eprintln!(
                        "oracle: no project named `{name}`. Run `cargo xtask oracle` to list them."
                    );
                    return ExitCode::from(2);
                }
            }
        }
        [name, flag] if flag == "--gcode" => return gcode(name),
        _ => {
            eprintln!("usage: cargo xtask oracle [name [--gcode]]");
            return ExitCode::from(2);
        }
    };
    // A difference never fails this command. An old program that cannot be
    // read does, because that is this reader's fault and not a difference.
    if sound {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
