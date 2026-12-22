//! Runs proposed from a library for the surfaces every carried model is
//! imported as: what is proposed reads, plans, gouges nothing and takes
//! no tool with flutes too short into anything above them, every
//! surface is cut by a run or left out with why, and the same model gives
//! the same text.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use bedev_import::{propose_from, Allowance, Model};
use bedev_project::{
    machine, propose, Asked, Checks, Library, Project, Proposal, Scope, TOLERANCE,
};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecar/fixtures")
}

fn here() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/propose")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Every carried model's name and the project text it is imported as,
/// with the blank 2 past it all round.
fn carried() -> Vec<(String, String)> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter_map(|n| n.strip_suffix(".faces.golden.json").map(str::to_string))
        .collect();
    names.sort();
    let allowance = Allowance::parse("2").unwrap();
    names
        .into_iter()
        .map(|name| {
            let faces = read(&fixtures().join(format!("{name}.faces.golden.json")));
            let model = Model::parse(&faces).unwrap_or_else(|e| panic!("{name}: {e}"));
            let text = propose_from(&model, &allowance).text();
            (name, text)
        })
        .collect()
}

/// The test library, and where it is.
fn kept() -> (PathBuf, Library) {
    let path = here().join("library.txt");
    let library = Library::read(&read(&path)).unwrap();
    (path, library)
}

/// What the test library proposes for a project's text, on the machine
/// it keeps.
fn proposed(name: &str, text: &str, scope: Scope) -> Proposal {
    let (path, library) = kept();
    let mill = machine(&read(&library.machines[0].path(&path))).unwrap();
    let asked = Asked {
        scope,
        material: None,
    };
    propose(text, &mill, &library, &asked).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The proposal for one carried model, put into its text, and checked:
/// it reads, plans and gouges nothing, no tool whose flutes do not reach
/// goes into anything above them, and every surface is cut by a run or
/// left out.
fn holds(name: &str, text: &str) {
    let proposal = proposed(name, text, Scope::Project);
    let written = proposal
        .applied(text)
        .unwrap_or_else(|e| panic!("{name}: {e}\n{}", proposal.text()));
    let project = Project::read(&written).unwrap_or_else(|e| panic!("{name}: {e}"));
    for s in &project.surfaces {
        let cut = proposal.runs.iter().any(|r| r.surfaces.contains(&s.name));
        let left = proposal
            .skipped
            .iter()
            .any(|k| k.surfaces.contains(&s.name));
        assert!(
            cut || left,
            "{name}: `{}` is neither cut nor left out",
            s.name
        );
    }
    let planned = project
        .plan()
        .unwrap_or_else(|e| panic!("{name}: {e}\n{}", proposal.text()));
    let checks = Checks {
        findings: true,
        engagement: false,
        body: true,
        leftover: false,
    };
    let report = project.report(&planned, checks, TOLERANCE).unwrap();
    for (run, said) in proposal.runs.iter().zip(&report.runs) {
        let found = said.findings.as_ref().unwrap();
        assert!(found.is_empty(), "{name}: {}: {found:?}", run.text);
    }
    // A pocket or walls cut with flutes that do not reach as far below
    // the blank's top as they go is proposed only where the tool above
    // its flutes goes into nothing.
    let (path, library) = kept();
    let mill = machine(&read(&library.machines[0].path(&path))).unwrap();
    for (run, said) in project.runs.iter().zip(&report.runs) {
        let tool = &project.tools[run.tool];
        let short = ["Pocket", "Side"].contains(&run.cut.word())
            && run.cut.surface().is_some_and(|surface| {
                let facts = project.surface_facts(surface, Some(&mill)).unwrap();
                let reach = tool.tool.flute_len.unwrap_or(0.0) + tool.tool.neck_len.unwrap_or(0.0);
                reach < facts.heights.below_top - 0.001
            });
        let body = said.body.as_ref().unwrap();
        assert!(
            !short || body.touches.is_empty(),
            "{name}: the `{}` run on line {}: {body:?}",
            run.cut.word(),
            run.line
        );
    }
}

/// Does something with each of these models, on threads of their own, as
/// many at once as there are processors.
fn each(models: &[(String, String)], what: impl Fn(&str, &str) + Sync) {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads.min(models.len()) {
            scope.spawn(|| {
                while let Some((name, text)) = models.get(next.fetch_add(1, Ordering::Relaxed)) {
                    what(name, text);
                }
            });
        }
    });
}

#[test]
#[ignore = "slow"]
fn what_is_proposed_for_every_carried_model_plans_and_gouges_nothing() {
    each(&carried(), holds);
}

#[test]
#[ignore = "slow"]
fn the_same_model_and_library_propose_the_same_text() {
    // Models with holes, islands, more than one setup and slopes.
    let some = ["drilled_plate", "mushroom", "pocket_post", "sloped_block"];
    let models: Vec<(String, String)> = carried()
        .into_iter()
        .filter(|(name, _)| some.contains(&name.as_str()))
        .collect();
    assert_eq!(models.len(), some.len());
    each(&models, |name, text| {
        let one = proposed(name, text, Scope::Project);
        let two = proposed(name, text, Scope::Project);
        assert_eq!(one, two, "{name}");
        assert_eq!(one.applied(text), two.applied(text), "{name}");
        assert_eq!(one.text(), two.text(), "{name}");
    });
}

#[test]
#[ignore = "slow"]
fn a_setup_is_proposed_for_alone() {
    let (name, text) = carried()
        .into_iter()
        .find(|(name, _)| name == "mushroom")
        .unwrap();
    let whole = proposed(&name, &text, Scope::Project);
    let back = proposed(&name, &text, Scope::Setup("Back".to_string()));
    assert!(!back.runs.is_empty());
    assert!(back.runs.iter().all(|r| r.setup == "Back"));
    let theirs: Vec<_> = whole.runs.iter().filter(|r| r.setup == "Back").collect();
    assert_eq!(back.runs.iter().collect::<Vec<_>>(), theirs);
}
