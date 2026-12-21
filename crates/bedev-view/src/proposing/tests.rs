use std::path::Path;
use std::sync::Arc;

use bedev_project::{Library, Project, Scope, Skip};

use super::*;
use crate::edit::{self, Done};
use crate::library::Kept;
use crate::remembered::Remembered;
use crate::tests::{named, plate};
use crate::{Message, Show, Window};

/// A library of two drills, one for the plate's corner holes and one for
/// its middle hole, and a preset that drills with either.
const LIBRARY: &str = "units mm
tool T7 Drill(dia=3.4, point=118, flute_len=40)
tool T8 Drill(dia=6, point=118, flute_len=40)
preset Holes Drill(tool=Drill, peck=3, back=0.5, feed=150, lift=5, spindle=2500, coolant=on)
";

/// The plate's text with no drill of its own and no run: each of its
/// holes is to be drilled with a drill of the library.
fn bare(text: String) -> String {
    let text = text
        .replace("tool T3 Drill(dia=3.4, point=118, flute_len=39)\n", "")
        .replace("tool T4 Drill(dia=6.0, point=118, flute_len=28)\n", "");
    let run = text.find("run Drill(setup=Top, tool=T4").unwrap();
    text[..run].to_string()
}

/// A window on the bare plate, with `library` as the user's.
fn window(library: Option<&str>) -> Window {
    let mut window = Window::new(Show::Part(plate(bare)), Remembered::default());
    let read = library.map(|text| Library::read(text).unwrap());
    window.update(Message::Kept(Arc::new(Kept {
        place: "library.txt".into(),
        read: Ok(read),
    })));
    window
}

/// The plate's own file, beside which its machine's file is.
fn plate_file() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases/drilled_plate.part")
}

/// Asks for runs for the whole project, and proposes them as the thread
/// that proposes would.
fn proposed(window: &mut Window) -> u64 {
    window.update(Message::Propose(Act::Ask(Scope::Project)));
    let mut job = window.take_proposal().expect("a proposal is asked for");
    job.file = plate_file();
    let came = draft(&job);
    window.update(Message::Proposed(job.serial, came));
    job.serial
}

fn review(window: &Window) -> &Review {
    match &window.proposing.as_ref().expect("a proposal").state {
        State::Came(review) => review,
        state => panic!("nothing came: {state:?}"),
    }
}

#[test]
fn nothing_is_proposed_without_a_machine_or_a_library_and_what_to_do_is_said() {
    let cannot = |window: &mut Window| {
        window.update(Message::Propose(Act::Ask(Scope::Project)));
        assert!(
            window.take_proposal().is_none(),
            "nothing is asked of a thread"
        );
        match &window.proposing.as_ref().unwrap().state {
            State::Cannot => window.cannot().unwrap(),
            state => panic!("it was asked: {state:?}"),
        }
    };
    // No library read yet, none there, and one with no tools.
    let mut reading = Window::new(Show::Part(plate(bare)), Remembered::default());
    assert!(matches!(
        cannot(&mut reading),
        Cannot::Reading | Cannot::NoPlace
    ));
    assert_eq!(
        cannot(&mut window(None)),
        Cannot::NoLibrary("library.txt".into())
    );
    assert_eq!(cannot(&mut window(Some("units mm\n"))), Cannot::NoTools);

    // A project that names no machine is told to put one in.
    let mut unnamed = window(Some(LIBRARY));
    let text = unnamed
        .held()
        .unwrap()
        .replace("machine \"mill.machine\"\n", "");
    let read = crate::watch::Unplanned::of(&text).unwrap();
    unnamed.update(Message::Unplanned(Arc::new(read)));
    assert_eq!(cannot(&mut unnamed), Cannot::NoMachine);
    assert!(Cannot::NoMachine.to_string().contains("add"));
    // Once one is put in, nothing is missing, and it may be asked again.
    unnamed.update(Message::Reloaded(plate(bare)));
    assert_eq!(unnamed.cannot(), None);
    assert!(matches!(
        unnamed.proposing.as_ref().unwrap().state,
        State::Cannot
    ));
    unnamed.update(Message::Propose(Act::Again));
    assert!(unnamed.take_proposal().is_some());
    assert!(Cannot::NoTools.to_string().contains("save to library"));
}

#[test]
fn runs_are_proposed_off_the_thread_that_draws_and_only_the_last_asked_for_is_taken() {
    let mut window = window(Some(LIBRARY));
    window.update(Message::Propose(Act::Ask(Scope::Project)));
    let first = window.take_proposal().expect("a proposal is asked for");
    assert!(window.take_proposal().is_none(), "it is handed over once");
    assert!(matches!(
        window.proposing.as_ref().unwrap().state,
        State::Asked { .. }
    ));
    assert_eq!(first.asked.scope, Scope::Project);
    assert_eq!(first.text, window.held().unwrap());

    // Dropped, what comes of it is nothing.
    window.update(Message::Propose(Act::Cancel));
    assert!(window.proposing.is_none());
    let mut job = first.clone();
    job.file = plate_file();
    window.update(Message::Proposed(job.serial, draft(&job)));
    assert!(window.proposing.is_none());

    // Asked again, what was asked before is not taken.
    window.update(Message::Propose(Act::Ask(Scope::Setup("Top".to_string()))));
    let second = window.take_proposal().unwrap();
    assert_ne!(second.serial, first.serial);
    window.update(Message::Proposed(first.serial, draft(&job)));
    assert!(matches!(
        window.proposing.as_ref().unwrap().state,
        State::Asked { .. }
    ));
    // Nothing is written while it is asked for or looked over.
    assert!(window.take_job().is_none());
}

#[test]
fn apply_puts_in_the_runs_kept_and_only_the_tools_they_use_as_one_change() {
    let mut window = window(Some(LIBRARY));
    proposed(&mut window);
    let review = review(&window);
    let proposal = &review.drafted.proposal;
    assert_eq!(proposal.tools.len(), 2, "{proposal:#?}");
    assert_eq!(proposal.runs.len(), 2, "{proposal:#?}");
    // Each run is cut with a tool of its own.
    assert_eq!(review.drafted.uses, vec![vec![0], vec![1]]);
    assert!(window.take_job().is_none());

    // The first run dropped, its tool goes with it.
    window.update(Message::Propose(Act::Keep(0)));
    let review = review_of(&window);
    assert!(!review.used(0) && review.used(1));
    let applied = review.applied();
    assert_eq!(applied.tools, vec![proposal_of(&window).tools[1].clone()]);
    assert_eq!(applied.runs, vec![proposal_of(&window).runs[1].clone()]);

    window.update(Message::Propose(Act::Apply));
    let job = window.take_job().expect("it is written");
    assert_eq!(job.change, edit::Change::Propose(applied));
    let before = Project::read(&job.base).unwrap();
    let text = job.text().expect("it goes in");
    let after = Project::read(&text).unwrap();
    assert_eq!(after.runs.len(), before.runs.len() + 1);
    assert_eq!(after.tools.len(), before.tools.len() + 1);

    // Done, the proposal is the project's, and undone as any change.
    let done = Done {
        job,
        wrote: Ok(text),
    };
    window.update(Message::Edit(edit::Act::Done(Arc::new(done))));
    assert!(window.proposing.is_none());
    assert!(window.edits.can_undo());
}

fn review_of(window: &Window) -> &Review {
    review(window)
}

fn proposal_of(window: &Window) -> &Proposal {
    &review(window).drafted.proposal
}

#[test]
fn a_proposed_run_lights_its_targets_and_what_was_left_out_is_chosen() {
    let mut window = window(Some(LIBRARY));
    proposed(&mut window);
    let corners = proposal_of(&window)
        .runs
        .iter()
        .position(|run| run.surfaces.len() == 4)
        .expect("the corner holes are drilled together");
    window.update(Message::Propose(Act::Look(corners)));
    let walls: Vec<usize> = ["Through1", "Through2", "Through3", "Through4"]
        .iter()
        .map(|name| named(&window, name))
        .collect();
    assert_eq!(window.every_chosen(), walls);
    assert_eq!(review(&window).lit, Some(corners));
    // The proposal is still what the properties show.
    assert!(window.proposing.is_some());
}

#[test]
fn a_proposal_for_a_text_the_file_no_longer_holds_is_not_applied() {
    let mut window = window(Some(LIBRARY));
    proposed(&mut window);
    let changed = plate(|text| bare(text).replace("dia=6)", "dia=6.5)"));
    window.update(Message::Reloaded(changed));
    window.update(Message::Propose(Act::Apply));
    assert!(window.take_job().is_none());
    // Asked again, it is for the text as it now is.
    window.update(Message::Propose(Act::Again));
    let job = window.take_proposal().unwrap();
    assert_eq!(job.text, window.held().unwrap());
}

#[test]
fn every_reason_something_is_left_out_is_said_in_plain_words() {
    use bedev_project::Break;
    let reasons = [
        Skip::Cut,
        Skip::NoSetup,
        Skip::NoTool("Endmill"),
        Skip::Corner { radius: 1.5 },
        Skip::Corner { radius: 0.0 },
        Skip::TooDeep { depth: 32.25 },
        Skip::NoDrill { dia: 3.4 },
        Skip::NoWalls,
        Skip::Overhung,
        Skip::FootRound { radius: 1.0 },
        Skip::NoBreakTool(Break::Round(1.0)),
        Skip::NoPreset {
            run: "Pocket",
            tool: "T5".to_string(),
            materials: vec!["6061".to_string()],
        },
        Skip::PresetLacks {
            run: "Face",
            preset: "Facing".to_string(),
            fields: vec!["stepover", "feed"],
        },
        Skip::NothingStands,
        Skip::Gap { gap: 11.0 },
    ];
    for skip in &reasons {
        let said = why(skip);
        assert!(!said.is_empty() && !said.contains('`'), "{said}");
    }
    assert_eq!(
        why(&Skip::TooDeep { depth: 32.25 }),
        "no tool that fits it has flutes 32.25 long, as deep as it goes"
    );
    assert!(why(&reasons[11]).ends_with("there are for 6061"));
    assert!(why(&reasons[12]).ends_with("no stepover and feed"));
    assert_eq!(
        why(&reasons[14]),
        "every tool that would cut it is wider than the gap of 11 between its loops"
    );
}

#[test]
fn the_scope_of_what_is_chosen_is_its_surfaces_and_holes_by_their_names() {
    let window = window(Some(LIBRARY));
    let (h1, through2) = (named(&window, "H1"), named(&window, "Through2"));
    assert_eq!(
        named_scope(&[h1, through2], window.entries()),
        Some(Scope::Named(vec!["H1".to_string(), "Through2".to_string()]))
    );
    let deck = named(&window, "Deck");
    assert_eq!(named_scope(&[h1, deck], window.entries()), None);
    assert_eq!(named_scope(&[], window.entries()), None);
}

#[test]
fn a_tool_to_add_is_said_by_its_kind_and_fields_beside_its_name() {
    let statement = "tool T14 Drill(dia=10, point=118, flute_len=45)";
    assert_eq!(library::given_name(statement), "T14");
    assert_eq!(
        tool_said(statement),
        "Drill(dia=10, point=118, flute_len=45)"
    );
}
