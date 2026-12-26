use std::path::Path;
use std::sync::Arc;

use bedev_project::{Library, Project, Scope, Skip};

use super::*;
use crate::edit::{self, Done};
use crate::jobs::Answer;
use crate::library::Kept;
use crate::remembered::Remembered;
use crate::tests::{named, plate};
use crate::{Message, Show, Window};

/// A library of two drills, one for the plate's corner holes and one for
/// its middle hole, and a preset that drills with either.
pub(crate) const LIBRARY: &str = "units mm
tool T7 Drill(dia=3.4, point=118, flute_len=40)
tool T8 Drill(dia=6, point=118, flute_len=40)
preset Holes Drill(tool=Drill, peck=3, back=0.5, feed=150, lift=5, spindle=2500, coolant=on)
";

/// The plate's text with no drill of its own and no run: each of its
/// holes is to be drilled with a drill of the library.
pub(crate) fn bare(text: String) -> String {
    let text = text
        .replace("tool T3 Drill(dia=3.4, point=118, flute_len=39)\n", "")
        .replace("tool T4 Drill(dia=6.0, point=118, flute_len=28)\n", "");
    let run = text.find("run Drill(setup=Top, tool=T4").unwrap();
    text[..run].to_string()
}

/// A window on the bare plate, with `library` as the user's.
pub(crate) fn window(library: Option<&str>) -> Window {
    let mut window = Window::new(Show::Part(plate(bare)), Remembered::default());
    let read = library.map(|text| Library::read(text).unwrap());
    window.update(Message::Kept(Arc::new(Kept {
        place: "library.txt".into(),
        read: Ok(read),
    })));
    window
}

/// The plate's own file, beside which its machine's file is.
pub(crate) fn plate_file() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases/drilled_plate.part")
}

/// Asks for runs for the whole project, and proposes them as the thread
/// that proposes would.
pub(crate) fn proposed(window: &mut Window) -> u64 {
    window.update(Message::Propose(Act::Ask(Scope::Project)));
    let (serial, mut job) = window
        .project
        .jobs
        .taken::<Proposes>()
        .expect("a proposal is asked for");
    job.file = plate_file();
    let came = draft(&job);
    window.answer(Answer::of::<Proposes>(serial, Ok(came)));
    serial
}

fn review(window: &Window) -> &Review {
    match &window.mode.proposing().expect("a proposal").state {
        State::Came(review) => review,
        state => panic!("nothing came: {state:?}"),
    }
}

#[test]
fn nothing_is_proposed_without_a_machine_or_a_library_and_what_to_do_is_said() {
    let cannot = |window: &mut Window| {
        window.update(Message::Propose(Act::Ask(Scope::Project)));
        assert!(
            window.project.jobs.taken::<Proposes>().is_none(),
            "nothing is asked of a thread"
        );
        match &window.mode.proposing().unwrap().state {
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
        unnamed.mode.proposing().unwrap().state,
        State::Cannot
    ));
    unnamed.update(Message::Propose(Act::Again));
    assert!(unnamed.project.jobs.taken::<Proposes>().is_some());
    assert!(Cannot::NoTools.to_string().contains("save to library"));
}

#[test]
fn runs_are_proposed_off_the_thread_that_draws_and_only_the_last_asked_for_is_taken() {
    let mut window = window(Some(LIBRARY));
    window.update(Message::Propose(Act::Ask(Scope::Project)));
    let (first, asked) = window
        .project
        .jobs
        .taken::<Proposes>()
        .expect("a proposal is asked for");
    assert!(
        window.project.jobs.taken::<Proposes>().is_none(),
        "it is handed over once"
    );
    assert!(matches!(
        window.mode.proposing().unwrap().state,
        State::Asked { .. }
    ));
    assert_eq!(asked.asked.scope, Scope::Project);
    assert_eq!(asked.text, window.held().unwrap());

    // Dropped, what comes of it is nothing.
    window.update(Message::Propose(Act::Cancel));
    assert!(window.mode.proposing().is_none());
    let mut job = asked;
    job.file = plate_file();
    window.answer(Answer::of::<Proposes>(first, Ok(draft(&job))));
    assert!(window.mode.proposing().is_none());

    // Asked again, what was asked before is not taken.
    window.update(Message::Propose(Act::Ask(Scope::Setup("Top".to_string()))));
    let (second, _) = window.project.jobs.taken::<Proposes>().unwrap();
    assert_ne!(second, first);
    window.answer(Answer::of::<Proposes>(first, Ok(draft(&job))));
    assert!(matches!(
        window.mode.proposing().unwrap().state,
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
    let written = done.wrote.as_ref().ok().cloned().unwrap();
    window.done(&done);
    assert!(window.mode.proposing().is_none());
    assert!(window.project.edits.can_undo());

    // Planned, the run put in is chosen and its stage shown, and what was
    // put in is said in one line, until it is dismissed.
    assert!(window.project.landed.is_none());
    let text = written.clone();
    window.update(Message::Reloaded(plate(move |_| text.clone())));
    let run = window.entry().expect("a statement is chosen");
    assert_eq!(run.placed.line, bedev_project::Line::Run);
    assert_eq!(run.placed.index, after.runs.len() - 1);
    assert_eq!(Some(window.looking.stage), run.stage);
    let (of, said) = window.project.landed.clone().expect("it is said");
    assert_eq!(of, written);
    assert_eq!(
        said,
        "added 1 run and 1 tool; 1 run proposed dropped; nothing left out"
    );
    assert!(window.landed_view().is_some());
    // Read again as it is, it is still said; another text, no longer.
    let text = written.clone();
    window.update(Message::Reloaded(plate(move |_| text.clone())));
    assert!(window.project.landed.is_some());
    window.update(Message::Propose(Act::Dismiss));
    assert!(window.project.landed.is_none() && window.landed_view().is_none());
}

#[test]
fn what_was_put_in_is_said_with_its_time_and_what_was_left_out_and_why() {
    use bedev_project::{PathTime, Time, ToolChange};
    let landing = |left: usize| Landing {
        text: String::new(),
        runs: vec!["run".to_string(); 3],
        tools: 0,
        dropped: 0,
        left: (0..left)
            .map(|at| (format!("H{at}"), why(&Skip::NoWalls)))
            .collect(),
        leaves: Vec::new(),
    };
    let time = Time::of(&[PathTime {
        tool_change: ToolChange::Changed(None),
        cutting: 1.5,
        repositioning: None,
        untimed: 2,
    }]);
    assert_eq!(
        landed_said(&landing(1), 3, Some(&time)),
        "added 3 runs: 1:30.0, cutting only: cutting 1:30.0, rapid not known, 1 tool change \
         not known; left out: H0: no walls say how deep the hole goes"
    );
    // Past a few, the rest are counted.
    let many = landed_said(&landing(5), 3, None);
    assert!(many.starts_with("added 3 runs; left out: H0: "), "{many}");
    assert!(many.contains("H2: ") && !many.contains("H3: "), "{many}");
    assert!(many.ends_with("; and 2 more"), "{many}");

    // A proposal put into a text that is not the one planned is not
    // looked at.
    let mut window = window(Some(LIBRARY));
    let before = (window.looking.stage, window.looking.chosen);
    let part = plate(bare);
    window.land(&part, &landing(0));
    assert!(window.project.landed.is_none());
    assert_eq!((window.looking.stage, window.looking.chosen), before);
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
    assert!(window.mode.proposing().is_some());
}

/// A window on the bare plate whose middle hole states a thread, with a
/// tap for that thread in the library that goes into a narrower hole.
fn threaded() -> Window {
    let text = |text| bare(text).replace("dia=6)\n", "dia=6, thread=7 1)\n");
    let mut window = window(Some(&format!(
        "{LIBRARY}tool T9 Tap(dia=7, pitch=1, hole_dia=5.5, flute_len=15)\n"
    )));
    let mut part = Arc::into_inner(plate(text)).unwrap();
    part.centre = [40.0, 30.0, -6.0];
    part.reach = 50.4;
    part.hold = 60.0;
    window.project.show = Show::Part(Arc::new(part));
    window
}

/// The row of what was left out for this reason.
fn left_out(window: &Window, why: impl Fn(&Skip) -> bool) -> usize {
    let skipped = &proposal_of(window).skipped;
    let at = skipped.iter().position(|skipped| why(&skipped.why));
    at.unwrap_or_else(|| panic!("none is among {skipped:?}"))
}

/// Lets a frame come to the window.
fn frame(window: &mut Window) {
    window.update(Message::Frame(std::time::Instant::now()));
}

#[test]
fn a_hole_left_out_is_glided_to_and_the_tap_that_does_not_fit_stands_at_its_mouth() {
    let mut window = threaded();
    proposed(&mut window);
    let tap = left_out(&window, |why| matches!(why, Skip::TapHole { .. }));
    let below = crate::views::Aim::along([0.0, 0.0, -1.0]).unwrap();
    window.update(Message::View(crate::views::Act::Moved(below)));
    let mouth = bedev_math::P3::new(40.0, 30.0, 0.0);

    window.update(Message::Propose(Act::Skipped(tap)));
    window.work();
    assert_eq!(window.looking.chosen, Some(named(&window, "Middle")));
    assert_eq!(
        (window.looking.marked, window.looked()),
        (Some(mouth), Some(tap))
    );
    assert!(window.target_aim().above > 0.0, "it is seen from over it");
    // The tap is among the shapes from the next frame on, where the hole
    // begins and along its axis.
    let whole = window.part().unwrap().shapes.0.len();
    frame(&mut window);
    let (tool, placed) = window.project.stood.clone().expect("the tap stands");
    assert_eq!(placed[3], [40.0, 30.0, 0.0, 1.0]);
    assert_eq!(placed[2], [0.0, 0.0, 1.0, 0.0]);
    let shapes = window
        .project
        .shapes
        .clone()
        .expect("there is more than the part's");
    assert_eq!(shapes.0.len(), whole + tool.0.len());
    assert!(Arc::ptr_eq(&shapes.0[whole], &tool.0[0].0));
    let wide = |shape: &crate::scene::Shape| {
        let vertices = shape.vertices.iter();
        vertices.map(|v| v[0].hypot(v[1])).fold(0.0, f32::max)
    };
    let widest = tool.0.iter().map(|(shape, _)| wide(shape));
    // A tap is drawn as wide as the hole it goes into.
    assert!((widest.fold(0.0, f32::max) - 2.75).abs() < 1e-4);
    assert_eq!(window.handed(), 0, "none of it is a ladder's block");

    // Pressed again it is as it was.
    window.update(Message::Propose(Act::Skipped(tap)));
    frame(&mut window);
    assert_eq!((window.looking.marked, window.looked()), (None, None));
    assert!(window.project.stood.is_none() && window.project.shapes.is_none());
    assert_eq!(window.target_aim(), below);

    // The tool goes with the proposal.
    window.update(Message::Propose(Act::Skipped(tap)));
    frame(&mut window);
    assert!(window.project.stood.is_some());
    window.update(Message::Propose(Act::Cancel));
    frame(&mut window);
    assert!(window.project.stood.is_none());
}

#[test]
fn a_reason_that_names_no_tool_that_does_not_fit_draws_none() {
    let mut window = window(Some(
        &LIBRARY.replace("tool T8 Drill(dia=6", "tool T8 Drill(dia=7"),
    ));
    proposed(&mut window);
    let hole = left_out(&window, |why| matches!(why, Skip::NoDrill { .. }));
    window.update(Message::Propose(Act::Skipped(hole)));
    frame(&mut window);
    assert_eq!(window.looked(), Some(hole));
    assert!(window.looking.marked.is_some() && window.project.stood.is_none());
}

/// A window on the threaded plate whose 3D view draws the walls of the
/// middle hole, `Blind`, as a box of lines round them, with a proposal
/// that left the middle hole out. Returns it with that row, to be said
/// again of a surface for another reason.
fn drawn() -> (Window, usize) {
    let mut window = threaded();
    let Show::Part(part) = &mut window.project.show else {
        panic!("a part is shown");
    };
    let part = Arc::get_mut(part).expect("the part is the window's alone");
    let corner = |x: f32, y: f32, z: f32| [x, y, z, 0.0, 0.0, 0.0];
    let lines = crate::scene::Shape {
        lines: true,
        vertices: vec![corner(37.0, 27.0, -8.0), corner(43.0, 33.0, 0.0)],
        indices: vec![0, 1],
    };
    let blind = part
        .outline
        .iter()
        .position(|entry| entry.placed.name.as_deref() == Some("Blind"))
        .unwrap();
    part.shapes = Arc::new(crate::scene::Shapes(vec![Arc::new(lines)]));
    part.drawing.items = vec![crate::drawing::Item {
        statement: blind,
        lines: 0,
        faces: None,
        always: true,
        cut: false,
        hole: None,
    }];
    part.drawing.lit = vec![Vec::new(); part.outline.len()];
    part.drawing.lit[blind] = vec![0];
    proposed(&mut window);
    let tap = left_out(&window, |why| matches!(why, Skip::TapHole { .. }));
    (window, tap)
}

/// What was left out in a row, said of the surface `Blind` for another
/// reason, at a place.
fn said_of_blind(window: &Window, row: usize, why: Skip, place: bedev_math::P3) -> Skipped {
    Skipped {
        name: "Blind".to_string(),
        why,
        place,
        ..proposal_of(window).skipped[row].clone()
    }
}

#[test]
fn a_surface_left_out_for_a_reason_at_no_place_is_seen_whole_from_along_its_axis() {
    let (mut window, row) = drawn();
    let below = crate::views::Aim::along([0.0, 0.0, -1.0]).unwrap();
    window.update(Message::View(crate::views::Act::Moved(below)));
    let blind = named(&window, "Blind");
    let anywhere = bedev_math::P3::new(43.0, 30.0, -4.0);
    let cut = said_of_blind(&window, row, Skip::Cut, anywhere);

    window.choose(blind);
    window.look_why(row + 1, Some(blind), &cut, None);
    // No place is marked: the eye looks down the axis at the middle of
    // what is drawn of the surface, from where little else is in view.
    assert_eq!(
        (window.looking.marked, window.looked()),
        (None, Some(row + 1))
    );
    let aim = window.target_aim();
    assert!((aim.above - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    let middle = window
        .off_centre(bedev_math::P3::new(40.0, 30.0, -4.0))
        .unwrap();
    for (pan, middle) in aim.pan.iter().zip(middle) {
        assert!((pan - middle).abs() < 1e-5, "{aim:?}");
    }
    let radius = (9.0f32 + 9.0 + 16.0).sqrt() / 50.4;
    assert!(aim.back > radius && aim.back < 2.0 * radius, "{aim:?}");
    assert!(window.project.stood.is_none());

    // Pressed again, the eye is back where it was.
    window.look_why(row + 1, Some(blind), &cut, None);
    assert_eq!((window.looked(), window.target_aim()), (None, below));

    // A row whose surface the view draws nothing of is chosen, and no
    // more.
    let through = named(&window, "Through1");
    window.choose(through);
    window.look_why(row + 1, Some(through), &cut, None);
    assert_eq!((window.looked(), window.target_aim()), (None, below));

    // Another statement chosen, the row is looked at no longer.
    window.choose(blind);
    window.look_why(row + 1, Some(blind), &cut, None);
    assert_eq!(window.looked(), Some(row + 1));
    window.choose(through);
    assert_eq!(window.looked(), None);
}

#[test]
fn a_surface_left_out_for_a_reason_at_a_place_of_its_own_is_marked_there() {
    let (mut window, row) = drawn();
    let before = window.target_aim();
    let blind = named(&window, "Blind");
    let corner = bedev_math::P3::new(43.0, 30.0, -8.0);
    let reasons = [
        Skip::Corner { radius: 1.0 },
        Skip::Gap { gap: 2.0 },
        Skip::Overhung,
        Skip::FootRound { radius: 0.5 },
    ];
    for why in reasons {
        let said = said_of_blind(&window, row, why, corner);
        window.choose(blind);
        window.look_why(row + 1, Some(blind), &said, None);
        assert_eq!(
            (window.looking.marked, window.looked()),
            (Some(corner), Some(row + 1)),
            "{:?}",
            said.why
        );
        window.look_why(row + 1, Some(blind), &said, None);
        assert_eq!((window.looking.marked, window.looked()), (None, None));
    }

    // A tool that was tried and went into material is seen where it did.
    let at = bedev_math::P3::new(40.0, 33.0, -2.0);
    let stood = bedev_path::Pose {
        tip: bedev_math::P3::new(40.0, 31.0, -8.0),
        axis: bedev_math::V3::new(0.0, 0.0, 1.0),
    };
    let touches = bedev_project::Touches {
        part: bedev_verify::BodyPart::Shank,
        into: bedev_verify::Touched::Stock,
        depth: 0.4,
        flutes_reach: false,
        at,
        stood,
    };
    let tried = bedev_project::Tried {
        run: "Side",
        tool: "T1".to_string(),
        library: true,
        preset: "Walls".to_string(),
        why: touches,
    };
    let why = Skip::Refused(bedev_project::Refusal::Touches(tried));
    let touched = said_of_blind(&window, row, why, corner);
    window.look_why(row + 1, Some(blind), &touched, None);
    assert_eq!(
        (window.looking.marked, window.looked()),
        (Some(at), Some(row + 1))
    );

    // From a place to the whole of a surface and back again to how it
    // was: the place is marked no longer, and the eye goes home.
    let cut = said_of_blind(&window, row, Skip::Cut, corner);
    window.look_why(row + 2, Some(blind), &cut, None);
    assert_eq!(
        (window.looking.marked, window.looked()),
        (None, Some(row + 2))
    );
    window.look_why(row + 2, Some(blind), &cut, None);
    assert_eq!((window.looked(), window.target_aim()), (None, before));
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
    let (_, job) = window.project.jobs.taken::<Proposes>().unwrap();
    assert_eq!(job.text, window.held().unwrap());
}

/// What the core notes a run leaves standing over a surface, 2 thick at
/// one place.
fn leaves(run: usize, surface: &str) -> Left {
    let deepest = bedev_verify::Standing {
        at: bedev_math::P3::new(50.0, 20.0, -4.0),
        thickness: 2.0,
    };
    Left {
        run,
        surface: surface.to_string(),
        standing: bedev_verify::Leftover {
            cells: 12,
            volume: 96.5,
            deepest: Some(deepest),
            places: vec![deepest],
            unprobed: 0,
        },
    }
}

#[test]
fn what_a_proposed_run_leaves_standing_is_kept_under_it_and_said_once_it_is_put_in() {
    let run = |kind: &'static str, surface: &str| ProposedRun {
        setup: "Top".to_string(),
        kind,
        tool: "T3".to_string(),
        preset: "Clearing".to_string(),
        surfaces: vec![surface.to_string()],
        text: format!("run {kind}(setup=Top, tool=T3)"),
    };
    let proposal = Proposal {
        tools: Vec::new(),
        runs: vec![run("Pocket", "Floor"), run("Side", "Rim")],
        skipped: Vec::new(),
    };
    let (floor, rim) = (leaves(0, "Floor"), leaves(1, "Rim"));
    let drafted = Arc::new(Drafted {
        uses: uses(&proposal),
        proposal,
        left: vec![floor.clone(), rim.clone()],
        misfits: Vec::new(),
        took: Duration::ZERO,
    });
    let mut window = window(Some(LIBRARY));
    window.update(Message::Propose(Act::Ask(Scope::Project)));
    let (serial, _) = window
        .project
        .jobs
        .taken::<Proposes>()
        .expect("a proposal is asked for");
    window.answer(Answer::of::<Proposes>(serial, Ok(Ok(drafted))));
    // Each note stands under its own run.
    let under =
        |window: &Window, at: usize| -> Vec<Left> { review(window).left_by(at).cloned().collect() };
    assert_eq!(under(&window, 0), std::slice::from_ref(&floor));
    assert_eq!(under(&window, 1), std::slice::from_ref(&rim));
    // The pane is drawn with them, and a note pressed marks its thickest
    // place.
    let _ = window.properties();
    let at = floor.standing.deepest.unwrap().at;
    window.update(Message::Mark(report::Mark::place(at)));
    assert_eq!(window.looking.marked, Some(at));
    // What is put in says what the runs kept leave, in the core's
    // sentence, and nothing of a run dropped.
    window.update(Message::Propose(Act::Keep(0)));
    let applied = review(&window).applied();
    let landing = window.landing_of(&applied, "text");
    assert_eq!(landing.leaves, [rim.to_string()]);
    let said = landed_said(&landing, 1, None);
    assert!(
        said.ends_with(&format!("; nothing left out; {rim}")),
        "{said}"
    );
    assert!(
        said.contains("96.5 cubic mm of rest material over `Rim`"),
        "{said}"
    );
}

#[test]
fn what_is_drafted_is_what_the_core_proposes_with_its_notes() {
    let mut window = window(Some(LIBRARY));
    window.update(Message::Propose(Act::Ask(Scope::Project)));
    let (_, mut job) = window
        .project
        .jobs
        .taken::<Proposes>()
        .expect("a proposal is asked for");
    job.file = plate_file();
    let drafted = draft(&job).unwrap();
    let project = Project::read(&job.text).unwrap();
    let machine = program::load_machine(&job.file, &project).unwrap();
    let noted = bedev_project::propose_noted(&job.text, &machine, &job.library, &job.asked);
    let noted = noted.unwrap();
    assert_eq!(drafted.proposal, noted.proposal);
    assert_eq!(drafted.left, noted.left);
}

#[test]
fn why_something_is_left_out_is_said_as_the_core_says_it() {
    use bedev_project::{Refusal, Tried, Why};
    // A hole no drill is long enough for is said of drills.
    assert_eq!(
        why(&Skip::TooDeep { depth: 32.25 }),
        "no drill that fits it has flutes 32.25 long, as deep as it and its point go"
    );
    // A run that was tried is said as what was tried, in one sentence.
    let stock = bedev_stock::StockError::NoVolume;
    let tried = Tried {
        run: "Face",
        tool: "T9".to_string(),
        library: true,
        preset: "Facing".to_string(),
        why: Why::Stock(stock.clone()),
    };
    assert_eq!(
        why(&Skip::Refused(Refusal::Plan(tried))),
        format!(
            "it cannot be planned as a `Face` run with the library's T9 and preset Facing: {stock}"
        )
    );
    let gap = Skip::Gap { gap: 11.0 };
    assert_eq!(why(&gap), gap.to_string());
}

#[test]
fn a_proposed_run_needs_the_tool_to_add_that_is_given_the_name_it_is_cut_with() {
    let run = |tool: &str| ProposedRun {
        setup: "Top".to_string(),
        kind: "Drill",
        tool: tool.to_string(),
        preset: "Drilling".to_string(),
        surfaces: Vec::new(),
        text: format!("run Drill(setup=Top, tool={tool})"),
    };
    let proposal = Proposal {
        tools: vec![
            "tool T1 Drill(dia=5, point=118, flute_len=30)".to_string(),
            "tool T14 Drill(dia=10, point=118, flute_len=45)".to_string(),
        ],
        // The second is cut with a tool of the project's own, whose name
        // one to add begins.
        runs: vec![run("T14"), run("T140"), run("T1")],
        skipped: Vec::new(),
    };
    assert_eq!(uses(&proposal), vec![vec![1], vec![], vec![0]]);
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
