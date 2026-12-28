use super::*;
use crate::camera::{TOAST_FADE, TOAST_HOLD};
use crate::topbar::{recent_labels, TopbarFit};
use crate::words;
use bedev_math::P3;
use bedev_project::{Fault, Placed, Project, ProjectError};
use bedev_verify::Finding;
use lines::Numbered;
use outline::Entry;
use part::Stage;
use program::{NoProgram, Program, SetupProgram};

/// The least a project's text says.
const NOTHING: &str = "units mm\nstock Box(w=10, l=10, h=10, x=0, y=0, z=0)\n";

fn entry(line: Line, name: Option<&str>, stage: Option<usize>) -> Entry {
    Entry {
        placed: Placed {
            line,
            name: name.map(str::to_string),
            first: 1,
            last: 1,
            index: 0,
            kind: None,
            value: None,
            fields: Vec::new(),
            rows: Vec::new(),
        },
        label: name.map(str::to_string),
        stage,
        told: facts::Told::default(),
    }
}

/// A part with a stock, a tool, then `runs` runs, and a stage for the
/// blank and for each run. The stock stands on line 1 of its text and
/// the tool on line 2; each run stands on two lines with a line that is
/// no statement's before it, the first run on lines 4 and 5.
fn fake_part(name: &str, runs: usize) -> Arc<Part> {
    let mut outline = vec![
        entry(Line::Stock, None, Some(0)),
        entry(Line::Tool, Some("T1"), None),
    ];
    outline[1].placed.first = 2;
    outline[1].placed.last = 2;
    outline.extend((0..runs).map(|run| {
        let mut entry = entry(Line::Run, None, Some(run + 1));
        entry.placed.index = run;
        entry.placed.first = 4 + 3 * run;
        entry.placed.last = 5 + 3 * run;
        entry
    }));
    Arc::new(Part {
        name: name.to_string(),
        text: Numbered::default(),
        project: Arc::new(Project::read(NOTHING).expect("it reads")),
        program: Err(NoProgram::Machine),
        machine: None,
        shapes: Arc::new(Shapes(Vec::new())),
        stages: (0..=runs)
            .map(|i| Stage {
                label: format!("stage {i}"),
                ..Stage::default()
            })
            .collect(),
        drawing: drawing::Drawing::default(),
        normals: vec![None; outline.len()],
        outline,
        centre: [0.0; 3],
        reach: 1.0,
        hold: 1.0,
        tools: Vec::new(),
        segment: 0,
        marker: 0,
        grid: None,
        fixtures: Vec::new(),
        bare: false,
        runs,
        finished: None,
        reading: crate::part::reading(),
    })
}

pub(crate) fn opened(show: Show) -> Window {
    Window::new(show, Remembered::default())
}

fn shown(window: &Window) -> &Arc<Part> {
    match &window.project.show {
        Show::Part(part) => part,
        Show::Solids(_) => panic!("the window shows no part"),
    }
}

#[test]
fn a_window_moves_only_while_what_it_shows_changes_by_itself() {
    // The solids of a window on no project turn.
    let none = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    assert!(none.moving());

    // A project that is looked at, and nothing more, stands still.
    let mut window = opened(Show::Part(playable("a.part", 2)));
    assert!(!window.moving());

    // A run that plays moves, until it is stopped.
    window.update(Message::Choose(1));
    window.update(Message::Play(play::Act::Jump { end: false }));
    window.update(Message::Play(play::Act::Toggle));
    assert!(window.moving());
    window.update(Message::Play(play::Act::Toggle));
    assert!(!window.moving());

    // What is flashed over the 3D view fades, and is gone.
    window.show_toast("said");
    assert!(window.moving());
    let mut now = Instant::now();
    for _ in 0..400 {
        now += std::time::Duration::from_millis(50);
        window.update(Message::Frame(now));
    }
    assert!(!window.moving());

    // Clouds drift only where they are seen and are let drift.
    window.looking.look.backdrop = look::Backdrop::Glass;
    window.looking.look.clouds = crate::clouds::Clouds::None;
    window.looking.look.drifting = true;
    assert!(!window.moving());
}

#[test]
fn a_frame_asked_for_after_none_is_waited_for_from_when_it_was_asked() {
    let mut window = opened(Show::Part(fake_part("a.part", 1)));
    let began = Instant::now();
    window.count_from(began);
    let ms = std::time::Duration::from_millis;
    window.update(Message::Frame(began + ms(10)));
    assert!((window.frame.counting.longest - 10.0).abs() < 0.01);

    // Nothing is waited for while no frame is on its way: the frame
    // asked for half a second later is waited for from then, and what it
    // takes to be shown is part of the wait.
    window.woke(began + ms(500));
    window.update(Message::Frame(began + ms(504)));
    assert!((window.frame.counting.longest - 10.0).abs() < 0.01);
    window.rested(began + ms(530));
    assert!((window.frame.counting.longest - 30.0).abs() < 0.01);
    assert_eq!(window.frame.counting.frames, 2);

    // A second long over is said before the next is counted.
    window.woke(began + ms(5000));
    assert_eq!(window.frame.counted.map(|second| second.frames), Some(2));
    assert_eq!(window.frame.counting, Second::default());
}

#[test]
fn a_window_at_rest_is_shown_asleep_a_step_at_a_time_until_it_wakes() {
    let mut window = opened(Show::Part(fake_part("a.part", 1)));
    let began = Instant::now();
    window.count_from(began);
    let ms = std::time::Duration::from_millis;
    // While a frame is on its way the window is not drawn asleep.
    window.update(Message::Frame(began + ms(10)));
    assert_eq!(window.dozes_at(), None);
    window.dozed(began + ms(5000));
    assert_eq!(window.frame.asleep, None);

    // At rest it is, after a moment, and then a step at a time.
    window.rested(began + ms(20));
    let counted = window.frame.counting;
    assert_eq!(window.dozes_at(), Some(began + ms(20) + DOZES));
    window.dozed(began + ms(20) + DOZES);
    assert_eq!(window.frame.asleep, Some(0));
    assert_eq!(window.dozes_at(), Some(began + ms(20) + DOZES + SNORE));
    // A frame that comes late shows the step its time is in, and the
    // next is asked for when that one is over.
    window.dozed(began + ms(30) + DOZES + SNORE * 4);
    assert_eq!(window.frame.asleep, Some(4));
    assert_eq!(window.dozes_at(), Some(began + ms(20) + DOZES + SNORE * 5));
    // None of them is a frame that is counted, or waited for.
    assert_eq!(window.frame.counting, counted);
    assert!(window.frame.counted.is_none());
    // The steps go round.
    let shown: Vec<&str> = (0..4).map(words::window::snoring).collect();
    assert_eq!(shown, ["z", "zz", "zzz", "z"]);

    // Whatever wakes it has it say how its frames come again.
    window.woke(began + ms(9000));
    assert_eq!((window.frame.asleep, window.dozes_at()), (None, None));

    // A strip that does not say how the frames come has nothing to show
    // asleep, so the window is not drawn for it.
    window.rested(began + ms(9010));
    assert!(window.dozes_at().is_some());
    window.looking.frames_hidden = true;
    assert_eq!(window.dozes_at(), None);
}

#[test]
fn a_project_opens_on_its_last_run() {
    let window = opened(Show::Part(fake_part("a.part", 2)));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));

    let none = opened(Show::Part(fake_part("a.part", 0)));
    assert_eq!((none.looking.stage, none.looking.chosen), (0, None));
}

#[test]
fn choosing_a_run_shows_its_stage_and_the_stock_shows_the_blank() {
    let mut window = opened(Show::Part(fake_part("a.part", 2)));

    window.update(Message::Choose(2));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));

    window.update(Message::Choose(0));
    assert_eq!((window.looking.stage, window.looking.chosen), (0, Some(0)));

    window.update(Message::Choose(3));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));
}

#[test]
fn choosing_anything_else_leaves_the_stage() {
    let mut window = opened(Show::Part(fake_part("a.part", 2)));
    window.update(Message::Choose(2));

    window.update(Message::Choose(1));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(1)));

    // A statement the outline does not hold is not chosen.
    window.update(Message::Choose(9));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(1)));
}

#[test]
fn with_no_project_nothing_is_chosen() {
    let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    window.update(Message::Choose(0));
    assert_eq!((window.looking.stage, window.looking.chosen), (0, None));
}

#[test]
fn the_finished_part_comes_in_the_place_of_the_part_and_nothing_else_changes() {
    let part = fake_part("a.part", 2);
    let mut window = opened(Show::Part(part.clone()));
    window.update(Message::Choose(2));
    let looked = (
        window.looking.stage,
        window.looking.chosen,
        window.looking.head.is_some(),
    );
    // One that is not the part shown, with its finished part put in, is
    // nothing.
    let other = fake_part("a.part", 2);
    let stray = Arc::new(other.with_finished(Arc::new(crate::solid::shape())));
    window.update(Message::Finished(stray));
    assert!(Arc::ptr_eq(shown(&window), &part));
    let finished = Arc::new(part.with_finished(Arc::new(crate::solid::shape())));
    window.update(Message::Finished(finished.clone()));
    assert!(Arc::ptr_eq(shown(&window), &finished));
    assert_eq!(
        (
            window.looking.stage,
            window.looking.chosen,
            window.looking.head.is_some()
        ),
        looked
    );
    window.update(Message::Finished(finished.clone()));
    assert!(Arc::ptr_eq(shown(&window), &finished));
}

#[test]
fn the_finished_layer_is_switched_from_how_the_project_shows_it() {
    let mut window = opened(Show::Part(fake_part("a.part", 0)));
    assert!(window.shown_layers().get(views::Layer::Finished));
    window.update(Message::View(views::Act::Layer(views::Layer::Finished)));
    assert_eq!(window.looking.layers.finished, Some(false));
    assert!(window.remembered().layers.finished == Some(false));

    let mut ran = opened(Show::Part(fake_part("a.part", 2)));
    assert!(!ran.shown_layers().get(views::Layer::Finished));
    ran.update(Message::View(views::Act::Layer(views::Layer::Finished)));
    assert!(ran.shown_layers().get(views::Layer::Finished));
}

#[test]
fn the_drawing_is_shown_until_it_is_hidden_and_hiding_it_chooses_nothing() {
    let mut window = opened(Show::Part(fake_part("a.part", 2)));
    assert!(window.looking.layers.drawing);
    window.update(Message::View(views::Act::Layer(views::Layer::Drawing)));
    assert!(!window.looking.layers.drawing);
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));
    window.update(Message::View(views::Act::Layer(views::Layer::Drawing)));
    assert!(window.looking.layers.drawing);
}

/// Fails unless two aims are the same to within what one angle worked
/// out two ways may differ by.
#[track_caller]
fn assert_aims_agree(left: views::Aim, right: views::Aim) {
    let pairs = [
        (left.around, right.around),
        (left.above, right.above),
        (left.back, right.back),
        (left.pan[0], right.pan[0]),
        (left.pan[1], right.pan[1]),
        (left.pan[2], right.pan[2]),
    ];
    let agree = pairs.iter().all(|(a, b)| (a - b).abs() < 1e-5);
    assert!(agree, "{left:?} is not {right:?}");
}

#[test]
fn views_presets_normal_layers_and_saved_views_update_the_window() {
    let mut part = unshared(fake_part("a.part", 1));
    part.normals[2] = Some([0.0, -0.5, 0.8660254]);
    let mut window = opened(Show::Part(Arc::new(part)));

    // Presets start a smooth glide and arrive at the target once ticked.
    let epoch0 = window.looking.aim_epoch;
    window.update(Message::View(views::Act::Preset(views::Preset::Top)));
    assert!(window.looking.glide.is_some());
    window.glided(0.05);
    assert_ne!(window.looking.aim_epoch, epoch0);
    assert_ne!(window.looking.aim, views::Preset::Top.aim());
    window.glided(1.0);
    assert!(window.looking.glide.is_none());
    assert_aims_agree(window.looking.aim, views::Preset::Top.aim());

    // Normal glides straight down the chosen statement's normal.
    window.update(Message::View(views::Act::Normal));
    let expected = views::Aim::along([0.0, -0.5, 0.8660254]).unwrap();
    assert_aims_agree(window.target_aim(), expected);
    window.glided(1.0);
    assert_aims_agree(window.looking.aim, expected);

    // Chained nudges step from the glide target, and mouse movement cancels glide.
    window.update(Message::View(views::Act::NudgeTyped("10".to_string())));
    assert_eq!(window.looking.nudge, 10.0);
    window.update(Message::View(views::Act::Nudge(views::Nudge::Left)));
    window.update(Message::View(views::Act::Nudge(views::Nudge::Left)));
    let nudged_target = expected.nudged(views::Nudge::Left, 20.0);
    assert_aims_agree(window.target_aim(), nudged_target);
    window.update(Message::View(views::Act::Moved(expected)));
    assert!(window.looking.glide.is_none());
    assert_aims_agree(window.looking.aim, expected);

    // Saving, modifying, re-applying, and removing a custom view.
    window.update(Message::View(views::Act::Typed("Bevel".to_string())));
    window.update(Message::View(views::Act::Save));
    assert_eq!(window.looking.saved_views.len(), 1);
    assert_eq!(window.looking.saved_views[0].name, "Bevel");
    assert!(window.looking.view_draft.is_empty());

    window.update(Message::View(views::Act::Preset(views::Preset::Front)));
    window.glided(1.0);
    assert_aims_agree(window.looking.aim, views::Preset::Front.aim());
    window.update(Message::View(views::Act::Apply(0)));
    window.glided(1.0);
    assert_aims_agree(window.looking.aim, expected);

    window.update(Message::View(views::Act::Remove(0)));
    assert!(window.looking.saved_views.is_empty());

    // Independent layer toggles mark remembered state dirty.
    let _ = window.take_remembered();
    window.update(Message::View(views::Act::Layer(views::Layer::Stock)));
    assert!(!window.looking.layers.stock);
    assert!(
        window.looking.layers.path && window.looking.layers.tool && window.looking.layers.drawing
    );
    assert!(window.take_remembered().is_some());
}

#[test]
fn reload_keeps_stage_clamps_when_fewer_and_clears_fault() {
    let initial = fake_part("a.part", 2);
    let mut window = opened(Show::Part(initial.clone()));
    window.update(Message::Choose(2));

    // A fault records the message and leaves the shown part untouched.
    let err = Arc::new(LoadError::Project(ProjectError {
        line: 7,
        fault: Fault::Missing("lift"),
    }));
    window.update(Message::Fault(err));
    assert!(window.project.fault.is_some());
    assert!(Arc::ptr_eq(shown(&window), &initial));
    assert_eq!(window.looking.stage, 1);

    // Reloading with the same stage count keeps stage 1 and clears the fault.
    let same = fake_part("a.part", 2);
    window.update(Message::Reloaded(same.clone()));
    assert!(window.project.fault.is_none());
    assert!(Arc::ptr_eq(shown(&window), &same));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));

    // Moving to stage 2 then reloading with only 2 stages clamps to
    // stage 1, and the second run, which is gone, is no longer chosen.
    window.update(Message::Choose(3));
    let shorter = fake_part("a.part", 1);
    window.update(Message::Reloaded(shorter.clone()));
    assert!(Arc::ptr_eq(shown(&window), &shorter));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, None));
}

#[test]
fn reload_keeps_the_chosen_statement_where_it_now_stands() {
    let mut window = opened(Show::Part(fake_part("a.part", 2)));
    window.update(Message::Choose(1));

    // A statement written above the tool moves it down the outline.
    let mut moved = fake_part("a.part", 2).outline.clone();
    moved.insert(0, entry(Line::Units, None, None));
    let part = Arc::new(Part {
        outline: moved,
        ..unshared(fake_part("a.part", 2))
    });
    window.update(Message::Reloaded(part));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(2)));

    // The tool renamed is a statement the outline no longer holds.
    let mut renamed = fake_part("a.part", 2).outline.clone();
    renamed[1] = entry(Line::Tool, Some("T2"), None);
    let part = Arc::new(Part {
        outline: renamed,
        ..unshared(fake_part("a.part", 2))
    });
    window.update(Message::Reloaded(part));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, None));
}

fn unshared(part: Arc<Part>) -> Part {
    Arc::try_unwrap(part).expect("the part is held once")
}

/// What a fake program says a run takes: a tool change of six seconds
/// before the first and every other run after, a minute of cutting and
/// one more for each run before it, and half a minute of moves that do
/// not cut.
fn took(run: usize) -> bedev_project::PathTime {
    bedev_project::PathTime {
        tool_change: if run.is_multiple_of(2) {
            bedev_project::ToolChange::Changed(Some(0.1))
        } else {
            bedev_project::ToolChange::Kept
        },
        cutting: 1.0 + run as f64,
        repositioning: Some(0.5),
        untimed: 2,
    }
}

/// A part like [`fake_part`]'s with a program: two lines of the
/// machine's own, then ten lines for each run, then two more of the
/// machine's.
fn programmed(name: &str, runs: usize) -> Arc<Part> {
    let wrote = (0..runs).map(|run| bedev_project::Lines {
        first: 3 + 10 * run,
        last: 12 + 10 * run,
        steps: Vec::new(),
    });
    Arc::new(Part {
        program: Ok(Program {
            written: Arc::default(),
            turns: Vec::new(),
            setups: vec![SetupProgram {
                setup: 0,
                name: "Top".to_string(),
                held: 0..runs,
                text: Numbered::default(),
                runs: wrote.collect(),
                warnings: Vec::new(),
                versions: true,
                times: (0..runs).map(took).collect(),
                step_times: Vec::new(),
                joints: Vec::new(),
                turned_room: Vec::new(),
                travels: Vec::new(),
                tools: vec![0; runs],
            }],
        }),
        ..unshared(fake_part(name, runs))
    })
}

#[test]
fn pressing_a_line_of_the_text_chooses_the_statement_standing_on_it() {
    let mut window = opened(Show::Part(fake_part("a.part", 2)));
    assert_eq!(window.lit_text(), Some((7, 8)));

    // Either line of the first run chooses it and shows its stage.
    for line in [4, 5] {
        window.update(Message::Choose(0));
        window.update(Message::Line(line));
        assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));
        assert_eq!(window.lit_text(), Some((4, 5)));
    }

    // The tool's line chooses the tool and leaves the stage.
    window.update(Message::Line(2));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(1)));
    assert_eq!(window.lit_text(), Some((2, 2)));

    // A line that is no statement's, between statements or past the
    // end of the text, chooses nothing and changes nothing.
    for line in [0, 3, 6, 9, 100] {
        window.update(Message::Line(line));
        assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(1)));
    }

    window.update(Message::Line(1));
    assert_eq!((window.looking.stage, window.looking.chosen), (0, Some(0)));
}

#[test]
fn pressing_a_line_of_the_program_chooses_the_run_that_wrote_it() {
    let mut window = opened(Show::Part(programmed("a.part", 2)));
    assert_eq!(window.lit_program(), Some((13, 22)));

    // The first and last lines a run wrote choose it.
    for (line, stage, chosen) in [(3, 1, 2), (12, 1, 2), (13, 2, 3), (22, 2, 3)] {
        window.update(Message::Choose(1));
        window.update(Message::ProgramLine(line));
        assert_eq!(
            (window.looking.stage, window.looking.chosen),
            (stage, Some(chosen))
        );
    }
    assert_eq!(window.lit_text(), Some((7, 8)));
    assert_eq!(window.lit_program(), Some((13, 22)));

    // The machine's own lines, and lines the program does not have,
    // choose nothing and change nothing.
    window.update(Message::ProgramLine(4));
    for line in [0, 1, 2, 23, 24, 100] {
        window.update(Message::ProgramLine(line));
        assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));
    }

    // Only a run lights lines of the program.
    window.update(Message::Choose(1));
    assert_eq!(window.lit_program(), None);
    window.update(Message::Choose(0));
    assert_eq!(window.lit_program(), None);
}

#[test]
fn a_part_with_no_program_lights_and_chooses_nothing_by_it() {
    let mut window = opened(Show::Part(fake_part("a.part", 2)));
    assert_eq!(window.lit_program(), None);
    window.update(Message::ProgramLine(5));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));

    let mut none = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    none.update(Message::Line(1));
    none.update(Message::ProgramLine(1));
    assert_eq!((none.looking.stage, none.looking.chosen), (0, None));
    assert_eq!((none.lit_text(), none.lit_program()), (None, None));
}

#[test]
fn the_chosen_lines_are_brought_into_sight_once_after_each_choice() {
    let mut window = opened(Show::Part(programmed("a.part", 2)));
    // A window opens with its last run to show in the outline and in
    // both texts.
    assert_eq!(window.operations().len(), 3);
    assert!(window.operations().is_empty());

    // The tool stands in the text and wrote nothing of the program.
    window.update(Message::Line(2));
    assert_eq!(window.operations().len(), 2);
    assert!(window.operations().is_empty());

    // A press that chooses nothing brings nothing into sight.
    window.update(Message::Line(3));
    assert!(window.operations().is_empty());

    window.update(Message::ProgramLine(3));
    assert_eq!(window.operations().len(), 3);

    // A pane that is put down elsewhere has lost where it was scrolled,
    // and what is in front of each pane is scrolled back to it.
    let panes: Vec<_> = window.looking.panes.iter().map(|(pane, _)| *pane).collect();
    window.update(Message::Dragged(pane_grid::DragEvent::Dropped {
        pane: panes[0],
        target: pane_grid::Target::Pane(panes[1], pane_grid::Region::Edge(pane_grid::Edge::Top)),
    }));
    assert_eq!(window.operations().len(), window.looking.panes.len());
    assert!(window.operations().is_empty());

    // The lines may stand elsewhere once the file is read again.
    window.update(Message::Reloaded(programmed("a.part", 2)));
    assert_eq!(window.operations().len(), 3);
    assert!(window.operations().is_empty());
}

#[test]
fn reload_keeps_the_chosen_run_and_lights_where_it_now_stands() {
    let mut window = opened(Show::Part(programmed("a.part", 2)));
    window.update(Message::ProgramLine(5));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));

    // A line written at the top of the text moves every statement down
    // it, and a longer first line of the program every run down that.
    let mut part = unshared(programmed("a.part", 2));
    for entry in &mut part.outline {
        entry.placed.first += 1;
        entry.placed.last += 1;
    }
    if let Ok(program) = &mut part.program {
        for run in &mut program.setups[0].runs {
            run.first += 4;
            run.last += 4;
        }
    }
    window.update(Message::Reloaded(Arc::new(part)));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));
    assert_eq!(window.lit_text(), Some((5, 6)));
    assert_eq!(window.lit_program(), Some((7, 16)));
}

/// Every kind of pane a window holds, in the order of their words.
fn kinds(window: &Window) -> Vec<Kind> {
    let tabs = window
        .looking
        .panes
        .iter()
        .flat_map(|(_, tabs)| tabs.kinds.clone());
    let mut kinds: Vec<Kind> = tabs.collect();
    kinds.sort_by_key(|kind| kind.word());
    kinds
}

#[test]
fn a_window_opens_the_panes_that_have_something_to_show() {
    let project = opened(Show::Part(fake_part("a.part", 1)));
    assert_eq!(
        kinds(&project),
        [
            Kind::View,
            Kind::Look,
            Kind::Outline,
            Kind::Program,
            Kind::Properties,
            Kind::Report,
            Kind::Sheet,
            Kind::Text
        ]
    );
    let none = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    assert_eq!(kinds(&none), [Kind::View, Kind::Look, Kind::Outline]);
}

/// The pane of a window that holds a kind.
fn holding(window: &Window, kind: Kind) -> pane_grid::Pane {
    let found = window
        .looking
        .panes
        .iter()
        .find(|(_, tabs)| tabs.kinds.contains(&kind));
    *found.expect("the kind is in the window").0
}

fn dropped(pane: pane_grid::Pane, onto: pane_grid::Pane, region: pane_grid::Region) -> Message {
    Message::Dragged(pane_grid::DragEvent::Dropped {
        pane,
        target: pane_grid::Target::Pane(onto, region),
    })
}

#[test]
fn panes_are_merged_shown_and_split_out_and_what_is_chosen_stays() {
    let mut window = opened(Show::Part(programmed("a.part", 2)));
    window.operations();
    let (text, program) = (
        holding(&window, Kind::Text),
        holding(&window, Kind::Program),
    );

    // Dropped on the middle of the text, the program is a tab of its
    // pane and in front.
    window.update(dropped(program, text, pane_grid::Region::Center));
    assert_eq!(window.looking.panes.len(), 4);
    assert_eq!(
        window.looking.panes.get(text).map(Tabs::shown),
        Some(Kind::Program)
    );
    assert_eq!(window.operations().len(), 4);

    // The text's tab pressed brings it to the front, and each pane is
    // scrolled to where it was.
    window.update(Message::Tab(text, 0));
    assert_eq!(
        window.looking.panes.get(text).map(Tabs::shown),
        Some(Kind::Text)
    );
    assert_eq!(window.operations().len(), 4);

    // Lines chosen while the program is behind are brought into sight
    // in it when it comes to the front.
    window.update(Message::Choose(2));
    assert_eq!(window.operations().len(), 2);
    assert_eq!(window.looking.unrevealed, [Kind::Program]);
    window.update(Message::Tab(text, 1));
    assert_eq!(window.operations().len(), 4 + 1);
    assert!(window.looking.unrevealed.is_empty());
    window.update(Message::Tab(text, 0));
    window.update(Message::Choose(3));
    window.operations();
    window.update(Message::Tab(text, 0));
    assert!(window.operations().is_empty());

    // Split out, the text is a pane of its own again.
    window.update(Message::SplitOut(text));
    assert_eq!(window.looking.panes.len(), 5);
    assert_eq!(kinds(&window).len(), Kind::ALL.len());
    assert_ne!(
        holding(&window, Kind::Text),
        holding(&window, Kind::Program)
    );
    // A pane with one tab stays as it is.
    window.update(Message::SplitOut(holding(&window, Kind::Text)));
    assert_eq!(window.looking.panes.len(), 5);

    // Dropped on an edge, a pane stands beside the other.
    let (text, program) = (
        holding(&window, Kind::Text),
        holding(&window, Kind::Program),
    );
    let edge = pane_grid::Region::Edge(pane_grid::Edge::Left);
    window.update(dropped(program, text, edge));
    assert_eq!(window.looking.panes.len(), 5);
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));
}

#[test]
fn a_window_opens_as_it_is_remembered_and_remembers_what_changes() {
    let mut first = opened(Show::Part(fake_part("a.part", 2)));
    // Nothing has changed, so there is nothing to write.
    assert_eq!(first.take_remembered(), None);
    first.update(Message::Choose(1));
    assert_eq!(first.take_remembered(), None);

    let (text, look) = (holding(&first, Kind::Text), holding(&first, Kind::Look));
    first.update(dropped(look, text, pane_grid::Region::Center));
    first.update(Message::Look(look::Act::Theme(6)));
    first.update(Message::Look(look::Act::Clouds(Clouds::Glows)));
    first.update(Message::Look(look::Act::Typed(
        palette::Role::Fault,
        "#00ff00".to_string(),
    )));
    first.update(Message::View(views::Act::Layer(views::Layer::Drawing)));
    first.update(Message::View(views::Act::Typed("Top close".to_string())));
    first.update(Message::View(views::Act::Save));
    let written = first.take_remembered().expect("the window has changed");
    assert_eq!(first.take_remembered(), None);
    // A colour typed again as it stands changes nothing.
    first.update(Message::Look(look::Act::Typed(
        palette::Role::Fault,
        "#00ff00".to_string(),
    )));
    assert_eq!(first.take_remembered(), None);

    let (remembered, faults) = remembered::read(&written);
    assert_eq!(faults, []);
    let again = Window::new(Show::Part(fake_part("b.part", 1)), remembered.clone());
    assert_eq!(
        Arrangement::of(&again.looking.panes),
        Arrangement::of(&first.looking.panes)
    );
    assert_eq!(again.looking.look, first.looking.look);
    assert_eq!(again.looking.palette, first.looking.palette);
    assert_eq!(
        again.looking.palette.fault,
        iced::Color::from_rgb8(0, 255, 0)
    );
    assert!(!again.looking.layers.drawing);
    assert_eq!(again.looking.saved_views.len(), 1);
    assert_eq!(again.looking.saved_views[0].name, "Top close");
    assert_eq!(again.remembered(), remembered);

    // A window on no project looks as remembered, opens its panes as
    // it first does, and keeps the arrangement it does not show.
    let mut none = Window::new(
        Show::Solids(Arc::new(Shapes(Vec::new()))),
        remembered.clone(),
    );
    assert_eq!(kinds(&none), [Kind::View, Kind::Look, Kind::Outline]);
    assert_eq!(none.looking.palette, first.looking.palette);
    none.update(Message::Look(look::Act::Drift(false)));
    let (kept, faults) = remembered::read(&none.take_remembered().expect("the look has changed"));
    assert_eq!(faults, []);
    assert_eq!(kept.arrangement, remembered.arrangement);
    assert!(!kept.look.drifting);
}

#[test]
fn how_the_window_stands_is_remembered_and_another_builds_lines_are_kept() {
    let (remembered, _) = remembered::read("version 3\ntimeline on\nsize 900 600\n");
    let mut window = Window::new(Show::Part(fake_part("a.part", 1)), remembered);
    assert_eq!(window.take_remembered(), None);
    // Standing as it did, it has nothing new to remember.
    let mut bounds = window.looking.bounds;
    assert_eq!(bounds.size, Some([900, 600]));
    window.stands(bounds);
    assert_eq!(window.take_remembered(), None);

    bounds.place = Some([40, -20]);
    bounds.size = Some([1280, 800]);
    window.stands(bounds);
    let written = window.take_remembered().expect("it stands elsewhere");
    assert!(
        written.starts_with("version 3\nsize 1280 800\nplace 40 -20\ntheme "),
        "{written}"
    );
    assert!(written.contains("\ntimeline on\n"), "{written}");
}

/// A part like [`fake_part`]'s whose runs can be played, each the
/// run [`play::tests::run`] gives, with one shape of its own.
pub(crate) fn playable(name: &str, runs: usize) -> Arc<Part> {
    let mut part = unshared(fake_part(name, runs));
    for stage in part.stages.iter_mut().skip(1) {
        stage.played = Some(play::tests::run());
    }
    part.shapes = Arc::new(Shapes(vec![Arc::new(solid::shape())]));
    Arc::new(part)
}

fn head(window: &Window) -> (f64, bool) {
    let head = window.looking.head.as_ref().expect("the stage is a run's");
    (head.at, head.playing)
}

/// Gives a window a rung of the ladder of the run its playhead is on,
/// with one block of its own.
fn rung(window: &mut Window, at: f64, block: u32, left: usize) {
    let head = window.looking.head.as_ref().expect("the stage is a run's");
    let made = ladder::Made {
        of: head.of.clone(),
        rung: Ok(ladder::Rung {
            at,
            new: vec![Arc::new(solid::shape())],
            blocks: vec![block],
            left,
        }),
    };
    <ladder::Makes as jobs::Job>::take(window, Ok(made));
}

#[test]
fn a_run_is_looked_at_from_its_end_until_it_is_played() {
    let mut window = opened(Show::Part(playable("a.part", 2)));
    // As it opens, the last run is as it was left, and nothing is
    // asked for.
    assert_eq!(head(&window), (5.0, false));
    assert!(window.project.jobs.taken::<ladder::Makes>().is_none());

    // Played, it begins again, and its ladder is asked for once.
    window.update(Message::Play(play::Act::Toggle));
    assert_eq!(head(&window), (0.0, true));
    assert!(window.project.jobs.taken::<ladder::Makes>().is_some());
    window.played(0.25);
    let (at, playing) = head(&window);
    assert!(at > 0.0 && at < 5.0 && playing);
    window.update(Message::Play(play::Act::Toggle));
    window.update(Message::Play(play::Act::Toggle));
    assert!(window.project.jobs.taken::<ladder::Makes>().is_none());

    // The speed it plays at is the next of a few, round and round.
    let first = window.looking.speed;
    window.update(Message::Faster);
    assert_eq!(window.looking.speed, first + 1);
    for _ in 1..play::SPEEDS.len() {
        window.update(Message::Faster);
    }
    assert_eq!(window.looking.speed, first);
    let before = head(&window).0;
    window.played(0.01);
    let slow = head(&window).0 - before;
    window.update(Message::Faster);
    window.played(0.01);
    assert!(head(&window).0 - before - slow > slow * 1.5);

    // A frame that was long in coming moves it no more than a short
    // wait would.
    window.update(Message::Play(play::Act::Jump { end: false }));
    window.update(Message::Play(play::Act::Toggle));
    window.played(30.0);
    assert!(head(&window).0 < 5.0 && head(&window).1);

    // Past the end it stops at the end, and stays on its run.
    for _ in 0..200 {
        window.played(0.1);
    }
    assert_eq!(head(&window), (5.0, false));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));

    // Another run chosen is looked at from its end, stopped. Choosing
    // what has no stage leaves the playhead, and the blank has none.
    window.update(Message::Play(play::Act::Seek(3.0)));
    window.update(Message::Play(play::Act::Toggle));
    window.update(Message::Choose(1));
    assert!(head(&window).0 < 5.0 && head(&window).1);
    window.update(Message::Choose(3));
    assert!(head(&window).1);
    window.update(Message::Choose(2));
    assert_eq!(head(&window), (5.0, false));
    assert!(shown(&window).stages[1].plays(window.looking.head.as_ref().unwrap()));
    window.update(Message::Choose(0));
    assert!(window.looking.head.is_none());
    window.update(Message::Play(play::Act::Toggle));
    assert!(
        window.looking.head.is_none() && window.project.jobs.taken::<ladder::Makes>().is_none()
    );

    let mut none = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    none.update(Message::Play(play::Act::Toggle));
    none.played(1.0);
    assert!(none.looking.head.is_none());
}

#[test]
fn a_ladder_is_handed_to_the_graphics_card_as_it_is_made() {
    let mut window = opened(Show::Part(playable("a.part", 1)));
    let part = shown(&window).clone();
    // A rung of a ladder that was not asked for is nobody's.
    rung(&mut window, 1.0, 0, 3);
    assert!(window.project.ladders.is_empty() && window.project.shapes.is_none());

    window.update(Message::Play(play::Act::Seek(5.0)));
    assert!(window
        .ladder()
        .is_some_and(|ladder| ladder.rungs.is_empty()));
    rung(&mut window, 1.0, 0, 3);
    rung(&mut window, 2.0, 1, 2);
    // Its blocks stand after the part's shapes once a frame has come.
    assert_eq!(window.handed(), 0);
    window.played(0.0);
    assert_eq!(window.handed(), 2);
    let shapes = window
        .project
        .shapes
        .clone()
        .expect("the ladder's blocks are held");
    assert_eq!(shapes.0.len(), part.shapes.0.len() + 2);
    assert!(Arc::ptr_eq(&shapes.0[0], &part.shapes.0[0]));
    // With nothing new, the shapes are the ones they were.
    window.played(0.0);
    assert!(Arc::ptr_eq(
        &shapes,
        window.project.shapes.as_ref().unwrap()
    ));

    // The blank has no ladder to show, and the run's is there again
    // when the run is.
    window.update(Message::Choose(0));
    assert!(window.project.shapes.is_none());
    window.update(Message::Choose(2));
    window.update(Message::Play(play::Act::Seek(5.0)));
    assert!(
        window.project.jobs.taken::<ladder::Makes>().is_some()
            && window.project.jobs.taken::<ladder::Makes>().is_none()
    );
    window.played(0.0);
    assert_eq!((window.handed(), window.project.ladders.len()), (2, 1));
}

#[test]
fn a_surface_of_the_report_pressed_is_chosen_looked_down_on_and_marked() {
    let mut part = unshared(fake_part("a.part", 2));
    part.normals[1] = Some([0.0, -0.5, 0.8660254]);
    let mut window = opened(Show::Part(Arc::new(part)));
    let (stage, at) = (window.looking.stage, P3::new(0.1, 0.2, 0.3));
    window.update(Message::Surface(1, Some(at)));
    // It is chosen, the stock stays the one that was shown, the place
    // found on it is marked, and the eye turns to look down on it.
    assert_eq!(
        (window.looking.chosen, window.looking.stage),
        (Some(1), stage)
    );
    assert_eq!(window.looking.marked, Some(at));
    let expected = views::Aim::along([0.0, -0.5, 0.8660254]).unwrap();
    assert_aims_agree(window.target_aim(), expected);
    // One with no place found on it marks none, and one that looks no
    // way leaves the eye where it is.
    window.glided(1.0);
    window.update(Message::Surface(0, None));
    assert_eq!(
        (window.looking.chosen, window.looking.marked),
        (Some(0), None)
    );
    assert_aims_agree(window.target_aim(), expected);
    // A run being pointed anew is not pointed at it by this.
    assert!(window.mode.retarget().is_none() && window.take_job().is_none());
}

/// Lets a frame come to a window that has the stock of the stage it shows
/// coloured, and another once it is, to stand among its shapes.
fn coloured(window: &mut Window) {
    window.colour();
    assert!(
        window.project.tinted.is_none(),
        "it is coloured off this thread"
    );
    window.work();
    window.colour();
    assert!(
        window.project.tinted.is_some(),
        "the stock was not coloured"
    );
}

#[test]
fn the_stock_is_coloured_while_the_leftover_is_shown_and_stands_before_the_ladder() {
    let mut part = unshared(playable("a.part", 2));
    for stage in part.stages.iter_mut().skip(1) {
        stage.drawn = vec![(0, part::Paint::Stock)];
    }
    let part = Arc::new(part);
    let mut window = opened(Show::Part(part.clone()));
    // Until it is switched on nothing is coloured.
    window.colour();
    assert!(window.project.leftover.is_none() && window.project.shapes.is_none());
    assert!(window.legend().is_none());

    // Switched on, the stock of the stage shown is coloured off this
    // thread and stands after the part's shapes. It is not remembered.
    window.update(Message::View(views::Act::Seen(views::Seen::Leftover)));
    assert!(window.shown_layers().seen == views::Seen::Leftover && !window.looking.changed);
    assert!(!remembered::write(&window.remembered()).contains("leftover"));
    coloured(&mut window);
    assert!(window.legend().is_some());
    let shapes = window
        .project
        .shapes
        .clone()
        .expect("the stock coloured is held");
    assert_eq!(shapes.0.len(), part.shapes.0.len() + 1);
    let made = window.coloured().expect("it is the stage's").clone();
    assert!(Arc::ptr_eq(&shapes.0[1], &made.shape));
    assert_eq!(made.shape.vertices, part.shapes.0[0].vertices);
    // With nothing new, the shapes are the ones they were.
    window.colour();
    assert!(Arc::ptr_eq(
        &shapes,
        window.project.shapes.as_ref().unwrap()
    ));

    // The blocks of the run's ladder stand after it.
    window.update(Message::Play(play::Act::Seek(5.0)));
    rung(&mut window, 1.0, 0, 3);
    window.played(0.0);
    assert_eq!(window.handed(), 1);
    let shapes = window.project.shapes.clone().unwrap();
    assert_eq!(shapes.0.len(), part.shapes.0.len() + 2);
    assert!(Arc::ptr_eq(&shapes.0[1], &made.shape));

    // Another stage's stock is not this one's: it is coloured anew.
    window.update(Message::Choose(2));
    assert!(window.coloured().is_none() && window.project.tinted.is_none());
    coloured(&mut window);
    assert!(!Arc::ptr_eq(window.coloured().unwrap(), &made));

    // Switched off, it goes.
    window.update(Message::View(views::Act::Seen(views::Seen::Plain)));
    window.colour();
    assert!(window.project.leftover.is_none() && window.project.tinted.is_none());
    assert!(window.project.shapes.is_none() && window.legend().is_none());
}

#[test]
fn the_part_is_its_to_do_list_only_while_it_is_switched_to_and_one_switch_from_the_others() {
    let mut part = unshared(playable("a.part", 1));
    let mut top = entry(Line::Surface, Some("Top"), None);
    top.told.runs = Some(1);
    let mut side = entry(Line::Surface, Some("Side"), None);
    side.told.runs = Some(0);
    part.outline.extend([top, side]);
    part.normals = vec![None; part.outline.len()];
    let (top, side) = (part.outline.len() - 2, part.outline.len() - 1);
    let part = Arc::new(part);
    let mut window = opened(Show::Part(part.clone()));
    // Until it is switched to there is no list, and a frame makes none.
    window.list();
    assert!(window.project.listed.is_none() && window.todo().is_none());
    assert!(window.todo_card().is_none());
    assert_eq!(window.finished_wanted(), None);

    // Switched to, the list is of the part, the finished part is asked
    // for to stand its colours on, and it is not remembered.
    window.update(Message::View(views::Act::Seen(views::Seen::ToDo)));
    assert!(!window.looking.changed);
    assert!(!remembered::write(&window.remembered()).contains("to do"));
    window.list();
    let todo = window.todo().expect("the part is listed").clone();
    assert_eq!(todo.done(top), Some(todo::Done::Cut));
    assert_eq!(todo.done(side), Some(todo::Done::NotCut));
    assert_eq!(todo.said(), "1 of 2 cut");
    assert!(!todo.measured);
    assert!(window.todo_card().is_some());
    assert_eq!(window.finished_wanted(), Some(true));
    // Why a surface is not cut is the report's sentence for it.
    assert_eq!(todo.why(side), Some("not cut: no run is pointed at it"));
    // With nothing new the list is the one it was.
    window.list();
    assert!(Arc::ptr_eq(&todo, window.todo().unwrap()));

    // What checking comes to say makes it anew.
    let Message::Checked(said) = checked(&part, Vec::new()) else {
        unreachable!()
    };
    let leftover = bedev_verify::Leftover {
        volume: 0.0,
        cells: 0,
        deepest: None,
        places: Vec::new(),
        unprobed: 0,
    };
    window.update(Message::Checked(Arc::new(Checked {
        leftover: Some(leftover),
        of: said.of.clone(),
        runs: Vec::new(),
        failed: None,
        fineness: None,
        air: None,
        stands: None,
        sheets: None,
    })));
    window.list();
    let measured = window.todo().expect("still listed").clone();
    assert!(!Arc::ptr_eq(&todo, &measured) && measured.measured);

    // It is one switch from the leftover and from the plain part, and
    // never shown with either: switched away from, it goes.
    window.update(Message::View(views::Act::Seen(views::Seen::Leftover)));
    window.list();
    assert!(window.project.listed.is_none() && window.todo_card().is_none());
    assert_eq!(window.shown_layers().seen, views::Seen::Leftover);
    window.update(Message::View(views::Act::Seen(views::Seen::ToDo)));
    window.colour();
    window.list();
    assert!(window.project.leftover.is_none() && window.legend().is_none());
    assert!(window.todo().is_some());
    window.update(Message::View(views::Act::Seen(views::Seen::Plain)));
    window.list();
    assert!(window.project.listed.is_none() && window.finished_wanted().is_none());
}

#[test]
fn reload_keeps_the_playhead_and_the_ladder_of_a_run_that_is_what_it_was() {
    let first = playable("a.part", 2);
    let mut window = opened(Show::Part(first.clone()));
    window.update(Message::Play(play::Act::Seek(5.0)));
    window.update(Message::Play(play::Act::Toggle));
    let (_, job) = window
        .project
        .jobs
        .taken::<ladder::Makes>()
        .expect("the run's ladder is asked for");
    rung(&mut window, 1.0, 0, 3);
    window.played(0.0);
    let was = head(&window);
    assert_eq!(window.handed(), 1);

    // The second run is the run it was: the playhead stays, playing,
    // and so does what is made of the ladder.
    let mut same = unshared(playable("a.part", 2));
    same.stages[2].played = first.stages[2].played.clone();
    window.update(Message::Reloaded(Arc::new(same)));
    assert_eq!(head(&window), was);
    assert_eq!((window.project.ladders.len(), window.handed()), (1, 1));
    assert!(window.project.jobs.taken::<ladder::Makes>().is_none());
    assert!(!job.dropped.load(std::sync::atomic::Ordering::Relaxed));

    // A run of the same path over another stock keeps the playhead
    // where it is, and its ladder is made anew.
    window.update(Message::Reloaded(playable("a.part", 2)));
    assert_eq!(head(&window), was);
    assert!(job.dropped.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!((window.project.ladders.len(), window.handed()), (1, 0));
    assert!(window.project.jobs.taken::<ladder::Makes>().is_some());

    // A run whose path changed is looked at from its end, stopped.
    let mut other = unshared(playable("a.part", 2));
    let mut steps = play::tests::run().path.steps.clone();
    steps.truncate(4);
    other.stages[2].played = Some(play::tests::played(steps));
    window.update(Message::Reloaded(Arc::new(other)));
    assert_eq!(head(&window), (3.0, false));
    assert!(window.project.ladders.is_empty() && window.project.shapes.is_none());

    // With the run gone, the stage shown is the run before's, looked
    // at from its end.
    window.update(Message::Play(play::Act::Jump { end: false }));
    window.update(Message::Reloaded(playable("a.part", 1)));
    assert_eq!(window.looking.stage, 1);
    assert_eq!(head(&window), (5.0, false));
}

#[test]
fn the_keys_that_play_are_heard_when_the_3d_view_was_last_pressed() {
    use iced::keyboard::{key::Named, Key, Modifiers};
    let mut window = opened(Show::Part(playable("a.part", 2)));
    let plays = |window: &Window, named: Named| match window.key(
        &Key::Named(named),
        Modifiers::empty(),
        false,
    ) {
        Some(Message::Play(act)) => Some(act),
        _ => None,
    };
    let all = [
        (Named::Space, play::Act::Toggle),
        (Named::ArrowLeft, play::Act::Step { on: false }),
        (Named::ArrowRight, play::Act::Step { on: true }),
        (Named::Home, play::Act::Jump { end: false }),
        (Named::End, play::Act::Jump { end: true }),
    ];
    // Before any pane is pressed, and once the 3D view is.
    for pressed in [None, Some(holding(&window, Kind::View))] {
        window.looking.pressed = pressed;
        for (named, act) in all {
            assert_eq!(plays(&window, named), Some(act));
        }
    }
    // The keys that choose are still the keys that choose.
    let up = window.key(&Key::Named(Named::ArrowUp), Modifiers::empty(), false);
    assert!(matches!(up, Some(Message::Choose(2))));
    // With a modifier held they are not the keys that play.
    for held in [Modifiers::ALT, Modifiers::CTRL, Modifiers::SHIFT] {
        let key = window.key(&Key::Named(Named::Space), held, false);
        assert!(key.is_none(), "{held:?}");
    }
    // A key a widget took is the widget's.
    assert!(window
        .key(&Key::Named(Named::Space), Modifiers::empty(), true)
        .is_none());

    // Another pane pressed, they say nothing, until the view is
    // pressed again.
    window.update(Message::Pressed(holding(&window, Kind::Text)));
    for (named, _) in all {
        assert_eq!(plays(&window, named), None);
    }
    window.update(Message::Pressed(holding(&window, Kind::View)));
    assert_eq!(plays(&window, Named::Space), Some(play::Act::Toggle));

    // A stage that is no run's has nothing to play.
    window.update(Message::Choose(0));
    for (named, _) in all {
        assert_eq!(plays(&window, named), None);
    }
}

fn checked(of: &Arc<Part>, runs: Vec<bedev_project::RunReport>) -> Message {
    Message::Checked(Arc::new(Checked {
        of: of.clone(),
        runs,
        leftover: None,
        failed: None,
        fineness: None,
        air: None,
        stands: None,
        sheets: None,
    }))
}

#[test]
fn what_checking_says_is_shown_of_the_part_it_is_said_of() {
    use bedev_project::RunReport;
    let part = playable("a.part", 2);
    let mut window = opened(Show::Part(part.clone()));
    // Until anything is known, nothing is said of a run, and of what
    // is no run there is nothing to say.
    let unknown = RunReport::default();
    assert!(window.checked().is_none() && window.reports().is_empty());
    assert_eq!(window.said_of(), Some(&unknown));
    window.update(Message::Choose(1));
    assert_eq!(window.said_of(), None);

    let found = RunReport {
        findings: Some(vec![Finding::Grew {
            at: P3::new(1.0, 2.0, 3.0),
        }]),
        ..RunReport::default()
    };
    window.update(checked(&part, vec![unknown.clone(), found.clone()]));
    assert_eq!(window.reports().len(), 2);
    window.update(Message::Choose(3));
    assert_eq!(window.said_of(), Some(&found));
    window.update(Message::Choose(2));
    assert_eq!(window.said_of(), Some(&unknown));

    // What is said of another part is not said of this one: not of a
    // part that is not shown, and not once the file is read again.
    let other = playable("b.part", 2);
    window.update(checked(&other, vec![found.clone(), found.clone()]));
    assert!(window.checked().is_none());
    window.update(checked(&part, vec![found.clone(), found.clone()]));
    assert_eq!(window.said_of(), Some(&found));
    window.update(Message::Reloaded(playable("a.part", 2)));
    assert!(window.checked().is_none());
    assert_eq!(window.said_of(), Some(&unknown));

    // Nor of a text that could not be planned, whose runs have no
    // stage.
    let part = shown(&window).clone();
    window.update(checked(&part, vec![found.clone(), found.clone()]));
    assert!(window.checked().is_some());
    let text = "units mm\nstock Box(w=60, l=60, h=20, x=0, y=0, z=0)\n";
    window.update(Message::Unplanned(Arc::new(
        Unplanned::of(text).expect("the text reads"),
    )));
    assert!(window.checked().is_none());
}

#[test]
fn pressing_what_was_found_shows_its_run_its_step_and_its_place() {
    let mut window = opened(Show::Part(playable("a.part", 2)));
    let place = P3::new(1.0, 2.0, 3.0);
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));

    // Found on the first run at its third step: the run is chosen and
    // looked at from that step, stopped, and the place is marked.
    window.update(Message::Mark(Mark {
        statement: Some(2),
        step: Some(2),
        at: Some(place),
    }));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));
    assert_eq!(head(&window), (2.0, false));
    assert_eq!(window.looking.marked, Some(place));
    // Its ladder is asked for, since the stock there is not the one
    // the run left.
    assert!(window.project.jobs.taken::<ladder::Makes>().is_some());

    // A step alone moves the playhead and leaves what is marked, and
    // a step past the path's end is its end.
    window.update(Message::Mark(Mark {
        statement: Some(2),
        step: Some(99),
        at: None,
    }));
    assert_eq!(head(&window), (5.0, false));
    assert_eq!(window.looking.marked, Some(place));

    // A place on no run is marked where the window is looking, and
    // pressed again it is marked no longer.
    let other = P3::new(7.0, 8.0, 9.0);
    window.update(Message::Mark(Mark::place(other)));
    assert_eq!(window.looking.marked, Some(other));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));
    window.update(Message::Mark(Mark::place(other)));
    assert_eq!(window.looking.marked, None);

    // What is marked was found on the part that was read, so it goes
    // when the file is read again.
    window.update(Message::Mark(Mark::place(other)));
    window.update(Message::Reloaded(playable("a.part", 2)));
    assert_eq!(window.looking.marked, None);

    // A run whose stage is not the one shown is shown.
    window.update(Message::Choose(3));
    window.update(Message::Choose(1));
    window.looking.stage = 1;
    window.looking.chosen = Some(3);
    window.update(Message::Mark(Mark {
        statement: Some(3),
        step: Some(1),
        at: None,
    }));
    assert_eq!((window.looking.stage, head(&window)), (2, (1.0, false)));
}

#[test]
fn a_project_opened_is_shown_in_the_place_of_the_one_that_was() {
    let mut window = opened(Show::Part(fake_part("a.part", 2)));
    window.operations();
    let look = window.looking.look.clone();
    window.update(Message::Choose(1));
    window.update(Message::Edit(edit::Act::Open(edit::Spot::NewField)));
    window.update(Message::Mark(Mark::place(P3::new(1.0, 2.0, 3.0))));
    window.update(Message::SplitOut(holding(&window, Kind::Text)));
    let panes = Arrangement::of(&window.looking.panes);
    assert!(window.project.edits.editing.is_some() && window.looking.marked.is_some());
    let _ = window.take_remembered();

    let path = PathBuf::from("/work/b.part");
    let said: Arc<[String]> = Arc::new([]);
    let part = fake_part("/work/b.part", 1);
    window.update(Message::Opened(part.clone(), path.clone(), said));
    assert!(Arc::ptr_eq(shown(&window), &part));
    // Its last run is chosen, as when a window opens on it.
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));
    assert!(window.project.edits.editing.is_none() && window.looking.marked.is_none());
    assert!(window.project.checked.is_none() && window.looking.head.is_none());
    assert_eq!(window.title(), "b.part \u{2014} bedev");
    // How the window is looked at stays, and the project is the
    // first of the ones last opened.
    assert_eq!(window.looking.look, look);
    assert_eq!(Arrangement::of(&window.looking.panes), panes);
    assert_eq!(window.looking.recent, std::slice::from_ref(&path));
    let text = window.take_remembered().unwrap();
    assert!(text.contains("recent /work/b.part\n"), "{text}");

    // What an import could not say is kept for the report, and leaves
    // the panes in front as they were.
    let pane = holding(&window, Kind::Report);
    let front = window.looking.panes.get(pane).map(Tabs::shown);
    let said: Arc<[String]> = Arc::new(["a face is not flat".to_string()]);
    let other = PathBuf::from("/work/c.part");
    let part = fake_part("/work/c.part", 0);
    window.update(Message::Opened(part, other.clone(), said));
    let pane = holding(&window, Kind::Report);
    assert_eq!(window.looking.panes.get(pane).map(Tabs::shown), front);
    assert_eq!(window.project.unsaid, ["a face is not flat"]);
    assert_eq!(window.looking.recent, [other, path]);
}

#[test]
fn a_window_on_no_project_takes_a_projects_panes_when_one_is_opened() {
    let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    assert_eq!(window.title(), "bedev");
    let said: Arc<[String]> = Arc::new([]);
    let path = PathBuf::from("/work/b.part");
    window.update(Message::Opened(fake_part("/work/b.part", 1), path, said));
    assert_eq!(
        Arrangement::of(&window.looking.panes),
        Arrangement::first(true).whole()
    );
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));
}

#[test]
fn one_thing_is_asked_for_of_a_file_at_a_time_and_what_went_wrong_is_kept() {
    let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    window.update(Message::File(file::Want::Open));
    assert_eq!(window.take_want(), Some(file::Want::Open));
    // While the person is asked, nothing more is.
    window.update(Message::File(file::Want::New));
    assert_eq!(window.take_want(), None);
    let doing = file::Told::Doing("opening a.part\u{2026}".to_string());
    <file::Files as jobs::Job>::take(&mut window, Ok(doing));
    assert_eq!(
        window.project.filing.as_deref(),
        Some("opening a.part\u{2026}")
    );

    let gone = std::io::Error::from(std::io::ErrorKind::NotFound);
    let why = file::FileError::Write(PathBuf::from("a.part"), gone);
    window.filed(Err(why));
    assert!(window.project.filing.is_none() && window.project.unopened.is_some());
    // What is asked for next takes what went wrong away, and a dialog
    // closed without a file leaves the window free to ask again.
    window.update(Message::File(file::Want::Model));
    assert!(window.project.unopened.is_none());
    assert_eq!(window.take_want(), Some(file::Want::Model));
    window.filed(Ok(None));
    window.update(Message::File(file::Want::New));
    assert_eq!(window.take_want(), Some(file::Want::New));
}

/// Asks for a file job as the host does, and takes it with its serial.
fn file_job(window: &mut Window, want: file::Want) -> (u64, file::Files) {
    let dialogs = file::Dialogs {
        over: None,
        folder: None,
    };
    window.project.jobs.ask(file::Files { want, dialogs });
    window.project.jobs.taken().expect("it is asked for")
}

/// The save of a program that fails, for its setup's name names no file.
fn failing_save() -> file::Want {
    file::Want::Program {
        project: PathBuf::from("/work/a.part"),
        programs: vec![("a b".to_string(), String::new())],
    }
}

/// All that a file job gives.
fn done(serial: u64, job: file::Files) -> Vec<jobs::Answer> {
    jobs::tests::given_as::<file::Files>(serial, |to| jobs::Job::work(job, to))
}

#[test]
fn a_save_that_fails_is_said_though_another_project_is_shown_and_more_is_asked_for() {
    let mut window = opened(Show::Part(programmed("/work/a.part", 1)));
    let (serial, save) = file_job(&mut window, failing_save());
    let said: Arc<[String]> = Arc::new([]);
    let path = PathBuf::from("/work/b.part");
    window.update(Message::Opened(fake_part("/work/b.part", 1), path, said));
    let nowhere = file::Want::Machines(PathBuf::from("/work"));
    let _newer = file_job(&mut window, nowhere);
    for answer in done(serial, save) {
        window.answer(answer);
    }
    assert!(matches!(
        window.project.unopened.as_deref(),
        Some(file::FileError::Unnamed(setup)) if setup == "a b"
    ));
}

#[test]
fn a_save_that_fails_takes_what_was_written_before_it_away() {
    let mut window = opened(Show::Part(programmed("/work/a.part", 1)));
    let mut asked = |want: file::Want, came: Result<Option<file::Came>, file::FileError>| {
        window.update(Message::File(want));
        assert!(window.take_want().is_some());
        window.filed(came);
        window.project.wrote.len()
    };
    let wrote = || Ok(Some(file::Came::Wrote(vec![PathBuf::from("a.Top.nc")])));
    let failed = || {
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        Err(file::FileError::Write(PathBuf::from("a.Top.nc"), denied))
    };
    assert_eq!(asked(failing_save(), wrote()), 1);
    // A dialog closed without a file wrote nothing over, and what is not a
    // save says nothing of what was.
    assert_eq!(asked(failing_save(), Ok(None)), 1);
    assert_eq!(asked(file::Want::New, failed()), 1);
    assert_eq!(asked(failing_save(), failed()), 0);
}

/// The change asked for of the project shown, begun as the host does, with
/// its serial.
fn change_begun(window: &mut Window, path: &Path, base: &str) -> (u64, write::Writes) {
    let job = edit::Job {
        base: base.to_string(),
        change: edit::Change::Undo(edit::Step {
            text: "units inch\n".to_string(),
            chosen: None,
        }),
    };
    window.write(path, job);
    window.project.jobs.taken().expect("it is asked for")
}

#[test]
fn a_change_of_a_project_no_longer_shown_is_said_only_when_it_failed() {
    let dir = std::env::temp_dir().join(format!("bedev-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.part");
    std::fs::write(&path, "units mm\n").unwrap();
    let mut window = opened(Show::Part(programmed("a.part", 1)));
    // One is made to a text the file does not hold, and one is written.
    for (base, fails) in [("units cm\n", true), ("units mm\n", false)] {
        let (serial, writes) = change_begun(&mut window, &path, base);
        let said: Arc<[String]> = Arc::new([]);
        let other = PathBuf::from("/work/b.part");
        window.update(Message::Opened(fake_part("/work/b.part", 1), other, said));
        // The project now shown has a change of its own being made.
        window.update(Message::Edit(edit::Act::Open(edit::Spot::NewField)));
        let editing = format!("{:?}", window.project.edits);
        for answer in jobs::tests::given_as::<write::Writes>(serial, |to| {
            jobs::Job::work(writes, to);
        }) {
            window.answer(answer);
        }
        assert_eq!(format!("{:?}", window.project.edits), editing);
        let said = window.project.unopened.as_ref().map(ToString::to_string);
        let why = format!("{}: the file has changed since it was read", path.display());
        assert_eq!(said, fails.then_some(why));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nothing_but_what_came_of_a_file_job_lets_another_be_asked_for() {
    let mut window = opened(Show::Part(programmed("/work/a.part", 1)));
    window.update(Message::File(failing_save()));
    let want = window.take_want().expect("it is asked for");
    let (serial, save) = file_job(&mut window, want);
    let refused = |window: &mut Window| {
        window.update(Message::File(file::Want::New));
        window.take_want().is_none()
    };
    // The watch says a finished part was not made.
    let gone = std::io::Error::from(std::io::ErrorKind::NotFound);
    let why = file::FileError::Read(PathBuf::from("a"), gone);
    window.update(Message::Unopened(Arc::new(why)));
    assert!(refused(&mut window));
    let said: Arc<[String]> = Arc::new([]);
    let path = PathBuf::from("/work/b.part");
    window.update(Message::Opened(fake_part("/work/b.part", 1), path, said));
    assert!(refused(&mut window));
    for answer in done(serial, save) {
        window.answer(answer);
    }
    assert!(window.project.unopened.is_some());
    assert!(!refused(&mut window));
}

#[test]
fn a_project_whose_file_is_gone_is_offered_no_longer() {
    let (gone, kept) = (PathBuf::from("/work/a.part"), PathBuf::from("/work/b.part"));
    let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    window.looking.recent = vec![gone.clone(), kept.clone()];
    let failed = |path: &PathBuf, kind: std::io::ErrorKind| {
        let why = ViewError::File(path.clone(), std::io::Error::from(kind));
        Message::Unopened(Arc::new(file::FileError::Open(why)))
    };
    // One that is there and could not be read may be read yet.
    window.update(failed(&kept, std::io::ErrorKind::PermissionDenied));
    assert_eq!(window.looking.recent, [gone.clone(), kept.clone()]);
    window.update(failed(&gone, std::io::ErrorKind::NotFound));
    assert_eq!(window.looking.recent, [kept]);
    assert!(window.take_remembered().is_some());
}

#[test]
fn while_runs_are_planned_the_window_says_so_and_saves_no_program() {
    let mut window = opened(Show::Part(programmed("a.part", 2)));
    // While checks have not completed, SaveProgram asks for confirmation first.
    window.update(Message::SaveProgram);
    assert!(window.project.save_guard.is_some());
    assert_eq!(window.take_want(), None);
    window.update(Message::ConfirmSaveProgram);
    assert!(window.project.save_guard.is_none());
    assert!(matches!(
        window.take_want(),
        Some(file::Want::Program { .. })
    ));
    window.filed(Ok(Some(crate::file::Came::Wrote(vec![PathBuf::from(
        "a.Top.nc",
    )]))));
    assert!(window.project.filing.is_none() && !window.project.wrote.is_empty());

    let text = "units mm\nstock Box(w=10, l=10, h=10, x=0, y=0, z=0)\n";
    let read = Arc::new(watch::Unplanned::of(text).unwrap());
    window.update(Message::Planning(watch::Planning {
        read,
        done: 1,
        of: 3,
    }));
    // The statements are the new text's already.
    assert_eq!(window.entries().len(), 2);
    assert!(window.project.wrote.is_empty());
    for kind in Kind::ALL {
        let said = matches!(
            kind,
            Kind::View | Kind::Program | Kind::Report | Kind::Sheet
        );
        assert_eq!(window.stale(kind).is_some(), said, "{}", kind.word());
    }
    window.update(Message::SaveProgram);
    assert_eq!(window.take_want(), None);

    window.update(Message::Reloaded(programmed("a.part", 2)));
    assert!(Kind::ALL.iter().all(|kind| window.stale(*kind).is_none()));
}

#[test]
fn the_report_is_brought_to_the_front_of_the_pane_it_is_a_tab_of() {
    let mut window = opened(Show::Part(fake_part("a.part", 1)));
    window.operations();
    let pane = holding(&window, Kind::Report);
    assert_eq!(
        window.looking.panes.get(pane).map(Tabs::shown),
        Some(Kind::Program)
    );
    window.update(Message::Front(Kind::Report));
    assert_eq!(
        window.looking.panes.get(pane).map(Tabs::shown),
        Some(Kind::Report)
    );
    assert!(window.take_remembered().is_some());
    // In front already, nothing changes.
    window.update(Message::Front(Kind::Report));
    assert!(window.take_remembered().is_none());
}

const TEXT: &str = "units mm
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=5,
     feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Skim(origin=0 0 -2, normal=0 0 1, u=1 0 0)
curve Outer Loop(frame=Skim
0 0
60 0
60 60
0 60
)
surface Deck Region(loop=Outer)
frame Floor(origin=0 0 -5, normal=0 0 1, u=1 0 0)
surface Pit Region(loop=Outer)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb, entry=plunge, stepdown=5,
       feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
tool T2 Endmill(dia=70.0)
";

/// A window on [`TEXT`], its statements as the outline lists them.
fn on_text() -> Window {
    let project = bedev_project::Project::read(TEXT).unwrap();
    let outline = outline::unplanned(&project);
    let part = Arc::new(Part {
        text: Numbered::of(TEXT.to_string()),
        normals: vec![None; outline.len()],
        outline,
        ..unshared(fake_part("a.part", 2))
    });
    opened(Show::Part(part))
}

/// The fault of a text that reads and whose runs cannot all be planned,
/// as the watcher hands it over.
fn unplanned_fault(text: &str) -> watch::Faulted {
    let why = Project::read(text).unwrap().plan().expect_err("a fault");
    watch::Faulted {
        why: Arc::new(LoadError::Plan(why)),
        unread: None,
        read: Some(Arc::new(Unplanned::of(text).expect("it reads"))),
        bare: None,
    }
}

#[test]
fn a_value_only_planning_refuses_is_refused_under_it_and_put_back() {
    let mut window = on_text();
    let runs = |window: &Window| {
        let entries = window.entries().iter().enumerate();
        let runs = entries.filter(|(_, e)| e.placed.line == Line::Run);
        runs.map(|(at, _)| at).collect::<Vec<usize>>()
    };
    let pocket = runs(&window)[1];
    window.update(Message::Choose(pocket));
    let typed = |window: &mut Window, value: &str| {
        let spot = edit::Spot::Field("tool".to_string());
        window.update(Message::Edit(edit::Act::Open(spot)));
        window.update(Message::Edit(edit::Act::Typed(value.to_string())));
        window.update(Message::Edit(edit::Act::Commit));
        let job = window.take_job().expect("a change is asked for");
        let text = job.text().expect("the text reads");
        let done = edit::Done {
            job,
            wrote: Ok(text.clone()),
        };
        window.done(&done);
        text
    };
    // A tool too wide to go round inside the pocket is one the core
    // passes before planning, so the text is written.
    let wrote = typed(&mut window, "T2");
    assert!(wrote.contains("tool=T2, floor=Pit"));
    assert!(bedev_project::sound(&wrote, None).is_ok());
    assert!(window.project.edits.editing.is_none());
    assert!(window.project.edits.can_undo());

    // The run cannot be planned: why is said under the value, by the
    // run's name, and the text before is asked to be put back.
    window.faulted(unplanned_fault(&wrote));
    let editing = window
        .project
        .edits
        .editing
        .as_ref()
        .expect("typed over again");
    assert_eq!(editing.spot, edit::Spot::Field("tool".to_string()));
    assert_eq!(editing.typed, "T2");
    let why = editing.refused.as_deref().expect("why");
    assert!(why.starts_with("run Pocket Pit: "), "{why}");
    assert!(!why.contains("line "), "{why}");
    assert!(!window.under_outline().contains(&Under::Fault));
    let job = window.take_job().expect("the text before is put back");
    assert_eq!(job.base, wrote);
    let edit::Change::PutBack(step) = &job.change else {
        panic!("{:?}", job.change);
    };
    assert_eq!(step.text, TEXT);
    let done = edit::Done {
        wrote: job.text(),
        job,
    };
    window.done(&done);
    // The change that was refused is not one to go back from.
    assert!(!window.project.edits.can_undo());
    assert_eq!(window.looking.chosen, Some(pocket));

    // What the text itself refuses is said the same way, and nothing is
    // written.
    let spot = edit::Spot::Field("feed".to_string());
    window.update(Message::Edit(edit::Act::Open(spot)));
    window.update(Message::Edit(edit::Act::Typed(String::new())));
    window.update(Message::Edit(edit::Act::Commit));
    let job = window.take_job().expect("a change is asked for");
    let wrote = job.text();
    assert!(wrote.is_err());
    let done = edit::Done { job, wrote };
    window.done(&done);
    let editing = window
        .project
        .edits
        .editing
        .as_ref()
        .expect("still typed over");
    let why = editing.refused.as_deref().expect("why");
    assert!(why.starts_with("run Pocket Pit: "), "{why}");
    assert!(!why.contains("line "), "{why}");

    // A text that cannot be put back leaves the fault the file's.
    let mut window = on_text();
    window.update(Message::Choose(pocket));
    let wrote = typed(&mut window, "T2");
    window.faulted(unplanned_fault(&wrote));
    let job = window.take_job().expect("the text before is put back");
    let done = edit::Done {
        job,
        wrote: Err(edit::Refused::Changed),
    };
    window.done(&done);
    assert!(window.under_outline().contains(&Under::Fault));

    // A fault in a run the change was not typed in is the file's: the
    // tool every run uses is changed, and nothing is put back.
    let mut window = on_text();
    let tool = window
        .entries()
        .iter()
        .position(|e| e.placed.line == Line::Tool)
        .unwrap();
    window.update(Message::Choose(tool));
    let spot = edit::Spot::Field("dia".to_string());
    window.update(Message::Edit(edit::Act::Open(spot)));
    window.update(Message::Edit(edit::Act::Typed("-10".to_string())));
    window.update(Message::Edit(edit::Act::Commit));
    if let Some(job) = window.take_job() {
        if let Ok(text) = job.text() {
            let done = edit::Done {
                job,
                wrote: Ok(text.clone()),
            };
            window.done(&done);
            if let Err(why) = Project::read(&text).unwrap().plan() {
                window.faulted(watch::Faulted {
                    why: Arc::new(LoadError::Plan(why)),
                    unread: None,
                    read: Some(Arc::new(Unplanned::of(&text).unwrap())),
                    bare: None,
                });
                assert!(window.take_job().is_none());
                assert!(window.under_outline().contains(&Under::Fault));
            }
        }
    }
}

#[test]
fn a_run_is_listed_with_its_stage_and_what_its_stage_is_called() {
    let project = bedev_project::Project::read(TEXT).unwrap();
    let stage = |label: &str| Stage {
        label: label.to_string(),
        ..Stage::default()
    };
    let stages = [stage("blank"), stage("Face Deck"), stage("Pocket Pit")];
    let outline = outline::entries(&project, &stages);

    assert_eq!(outline.len(), project.statements.len());
    let runs: Vec<_> = outline
        .iter()
        .filter(|e| e.placed.line == Line::Run)
        .map(|e| (e.placed.first, e.label.as_deref(), e.stage, e.run()))
        .collect();
    assert_eq!(
        runs,
        [
            (2, Some("Face Deck"), Some(1), Some(0)),
            (17, Some("Pocket Pit"), Some(2), Some(1)),
        ]
    );
    // Only the stock shows a stage besides, and nothing else is a run.
    for entry in outline.iter().filter(|e| e.placed.line != Line::Run) {
        assert_eq!(entry.run(), None);
        assert_eq!(entry.stage.is_some(), entry.placed.line == Line::Stock);
    }
    // The runs of a text that is not planned have no stage, and
    // nothing is said of them.
    for entry in outline::unplanned(&project) {
        assert_eq!((entry.stage, entry.run()), (None, None));
    }
}

#[test]
fn choosing_geometry_auto_expands_the_collapsed_section() {
    let project = bedev_project::Project::read(TEXT).unwrap();
    let outline = outline::unplanned(&project);
    let curve = outline
        .iter()
        .position(|e| e.placed.line == Line::Curve)
        .unwrap();
    let part = Arc::new(Part {
        text: Numbered::of(TEXT.to_string()),
        normals: vec![None; outline.len()],
        outline,
        ..unshared(fake_part("a.part", 2))
    });
    let mut window = opened(Show::Part(part));
    assert!(window.looking.collapsed.is(outline::Group::Geometry));

    // Toggling a group collapses/expands it directly.
    window.update(Message::ToggleGroup(outline::Group::Surfaces));
    assert!(window.looking.collapsed.is(outline::Group::Surfaces));
    window.update(Message::ToggleGroup(outline::Group::Surfaces));
    assert!(!window.looking.collapsed.is(outline::Group::Surfaces));

    // Picking or choosing a curve auto-expands Geometry.
    window.update(Message::Pick(Some(curve)));
    assert!(!window.looking.collapsed.is(outline::Group::Geometry));
    assert_eq!(window.looking.chosen, Some(curve));
}

#[test]
fn retargeting_a_run_rewrites_its_target_field_and_escape_cancels() {
    let project = bedev_project::Project::read(TEXT).unwrap();
    let outline = outline::unplanned(&project);
    let face = outline
        .iter()
        .position(|e| e.placed.kind.as_ref().is_some_and(|k| k.text == "Face"))
        .unwrap();
    let pit = outline
        .iter()
        .position(|e| e.placed.name.as_deref() == Some("Pit"))
        .unwrap();
    let tool = outline
        .iter()
        .position(|e| e.placed.line == Line::Tool)
        .unwrap();
    let part = Arc::new(Part {
        text: Numbered::of(TEXT.to_string()),
        normals: vec![None; outline.len()],
        outline,
        ..unshared(fake_part("a.part", 2))
    });
    let mut window = opened(Show::Part(part));
    window.update(Message::Choose(face));

    let target = properties::run_target(&window.entries()[face]).expect("a run");
    let retarget = properties::Retarget {
        run: face,
        field: target.field,
        names: target.may,
    };
    // Starting retarget auto-expands Surfaces and Escape cancels it.
    window.update(Message::ToggleGroup(outline::Group::Surfaces));
    window.update(Message::Retarget(Some(retarget)));
    assert!(!window.looking.collapsed.is(outline::Group::Surfaces));
    let esc = window.key(
        &iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::empty(),
        false,
    );
    assert!(matches!(esc, Some(Message::Retarget(None))));
    window.update(Message::Retarget(None));
    assert!(window.mode.retarget().is_none());

    // Clicking a compatible surface emits Change::Set on the run and keeps the run chosen.
    window.update(Message::Retarget(Some(retarget)));
    window.update(Message::Pick(Some(pit)));
    assert!(window.mode.retarget().is_none());
    assert_eq!(window.looking.chosen, Some(face));
    let job = window.take_job().expect("retarget asked for a Set edit");
    assert_eq!(
        job.change,
        edit::Change::Set {
            statement: face,
            spot: edit::Spot::Field("on".to_string()),
            value: "Pit".to_string(),
        }
    );

    // Clicking an incompatible statement cancels retarget and selects that statement.
    window.update(Message::Retarget(Some(retarget)));
    window.update(Message::Choose(tool));
    assert!(window.mode.retarget().is_none());
    assert_eq!(window.looking.chosen, Some(tool));
    assert!(window.take_job().is_none());
}

#[test]
fn add_run_for_surface_or_circle_seeds_target_field() {
    let project = bedev_project::Project::read(TEXT).unwrap();
    let outline = outline::unplanned(&project);
    let part = Arc::new(Part {
        text: Numbered::of(TEXT.to_string()),
        normals: vec![None; outline.len()],
        outline,
        ..unshared(fake_part("a.part", 2))
    });
    let mut window = opened(Show::Part(part));

    // Region opens a narrowed chooser (Face / Pocket) and seeds `on`/`floor` when picked.
    window.update(Message::Add(adding::Act::RunFor {
        target: "Deck".to_string(),
        line: Line::Surface,
        kind: "Region".to_string(),
        given: Vec::new(),
        run: None,
    }));
    assert!(window.mode.adding().is_some());
    window.update(Message::Add(adding::Act::Abandon));
    assert!(window.mode.adding().is_none());

    // Circle begins a run on its hole, of a kind that may cut in one.
    window.update(Message::Add(adding::Act::RunFor {
        target: "H1".to_string(),
        line: Line::Curve,
        kind: "Circle".to_string(),
        given: Vec::new(),
        run: None,
    }));
    assert!(window.mode.adding().is_some());

    // Picking an optional field chip keeps Spot::NewField open and fills `name=`.
    window.update(Message::Add(adding::Act::Abandon));
    let tool = window
        .entries()
        .iter()
        .position(|e| e.placed.line == Line::Tool)
        .unwrap();
    window.update(Message::Choose(tool));
    window.update(Message::Edit(edit::Act::Open(edit::Spot::NewField)));
    window.update(Message::Edit(edit::Act::PickField("flute_len")));
    assert_eq!(
        window
            .project
            .edits
            .editing
            .as_ref()
            .map(|e| e.typed.as_str()),
        Some("flute_len=")
    );
}

#[test]
fn outline_expand_collapse_all_and_viewport_toast_fade_cleanly() {
    let project = bedev_project::Project::read(TEXT).unwrap();
    let outline = outline::unplanned(&project);
    let part = Arc::new(Part {
        text: Numbered::of(TEXT.to_string()),
        normals: vec![None; outline.len()],
        outline,
        ..unshared(fake_part("a.part", 2))
    });
    let mut window = opened(Show::Part(part));

    window.update(Message::SetAllGroups(true));
    assert!(outline::visible(window.entries(), window.looking.collapsed).is_empty());
    window.update(Message::SetAllGroups(false));
    assert_eq!(
        outline::visible(window.entries(), window.looking.collapsed).len(),
        window.entries().len()
    );

    // Undo when empty flashes a toast that holds then fades out cleanly.
    assert!(!window.project.edits.can_undo());
    window.update(Message::Edit(edit::Act::Undo));
    let toast = window.looking.toast.as_ref().expect("toast created");
    assert_eq!(toast.text, "nothing to undo");
    assert_eq!(toast.alpha(), 1.0);

    window.glided(TOAST_HOLD * 0.5);
    assert_eq!(window.looking.toast.as_ref().unwrap().alpha(), 1.0);
    window.glided(TOAST_HOLD * 0.5 + TOAST_FADE * 0.5);
    let mid_alpha = window.looking.toast.as_ref().unwrap().alpha();
    assert!(mid_alpha > 0.0 && mid_alpha < 1.0);
    window.glided(TOAST_FADE);
    assert!(window.looking.toast.is_none());
}

#[test]
fn recent_labels_disambiguate_matching_filenames_by_parent_folder() {
    let p1 = PathBuf::from("/work/alpha/new.part");
    let p2 = PathBuf::from("/work/beta/new.part");
    let p3 = PathBuf::from("/work/gamma/plate.part");
    assert_eq!(
        recent_labels(&[p1.as_path(), p2.as_path(), p3.as_path()]),
        ["alpha/new.part", "beta/new.part", "plate.part"]
    );
}

#[test]
fn top_bar_pane_toggles_and_auto_collapsing_properties_work_cleanly() {
    let mut window = opened(Show::Part(fake_part("a.part", 2)));
    assert!(panes::is_shown(&window.looking.panes, Kind::Text));
    assert!(!window.looking.hidden.is(Kind::Text));

    // Clicking a visible front pane hides it cleanly.
    window.update(Message::TogglePane(Kind::Text));
    assert!(window.looking.hidden.is(Kind::Text));
    assert!(!panes::is_shown(&window.looking.panes, Kind::Text));

    // Clicking a hidden pane restores it and brings it to front.
    window.update(Message::TogglePane(Kind::Text));
    assert!(!window.looking.hidden.is(Kind::Text));
    assert!(panes::is_shown(&window.looking.panes, Kind::Text));

    // Clicking a pane tucked behind a sibling tab brings it to front first,
    // then hides it on the next click.
    assert!(!panes::is_shown(&window.looking.panes, Kind::Report));
    window.update(Message::TogglePane(Kind::Report));
    assert!(panes::is_shown(&window.looking.panes, Kind::Report));
    window.update(Message::TogglePane(Kind::Report));
    assert!(window.looking.hidden.is(Kind::Report));

    // Empty-3D click clears selection and auto-collapses Properties without
    // marking Properties permanently hidden in remembered settings.
    assert!(window.looking.auto_properties);
    assert!(panes::is_shown(&window.looking.panes, Kind::Properties));
    window.update(Message::Pick(None));
    assert_eq!(window.looking.chosen, None);
    assert!(window.looking.properties_auto_hidden);
    assert!(!window.looking.hidden.is(Kind::Properties));
    assert!(!panes::is_shown(&window.looking.panes, Kind::Properties));

    // Choosing a statement restores Properties automatically.
    window.update(Message::Choose(2));
    assert!(!window.looking.properties_auto_hidden);
    assert!(panes::is_shown(&window.looking.panes, Kind::Properties));

    // Turning auto_properties off keeps Properties open when clearing choice.
    window.update(Message::ToggleAutoProperties);
    assert!(!window.looking.auto_properties);
    window.update(Message::ClearChoice);
    assert_eq!(window.looking.chosen, None);
    assert!(!window.looking.properties_auto_hidden);
    assert!(panes::is_shown(&window.looking.panes, Kind::Properties));
}

#[test]
fn verify_badge_reports_checking_clean_and_findings() {
    let mut window = opened(Show::Part(fake_part("a.part", 1)));
    assert_eq!(
        window.verify_badge(),
        Some(("checking\u{2026}".to_string(), false, false))
    );

    let part = shown(&window).clone();
    let clean = Arc::new(Checked {
        of: part.clone(),
        runs: vec![bedev_project::RunReport {
            findings: Some(Vec::new()),
            engagement: None,
            body: Some(bedev_verify::BodyChecked {
                touches: Vec::new(),
                unjudged: Vec::new(),
            }),
        }],
        leftover: Some(bedev_verify::Leftover {
            cells: 0,
            volume: 0.0,
            deepest: None,
            places: Vec::new(),
            unprobed: 0,
        }),
        failed: None,
        fineness: None,
        air: None,
        stands: None,
        sheets: None,
    });
    window.update(Message::Checked(clean));
    assert_eq!(
        window.verify_badge(),
        Some(("clean".to_string(), false, true))
    );

    let dirty = Arc::new(Checked {
        of: part,
        runs: vec![bedev_project::RunReport {
            findings: Some(vec![Finding::Grew { at: P3::ORIGIN }]),
            engagement: None,
            body: Some(bedev_verify::BodyChecked {
                touches: Vec::new(),
                unjudged: Vec::new(),
            }),
        }],
        leftover: Some(bedev_verify::Leftover {
            cells: 4,
            volume: 1.5,
            deepest: None,
            places: Vec::new(),
            unprobed: 0,
        }),
        failed: None,
        fineness: None,
        air: None,
        stands: None,
        sheets: None,
    });
    window.update(Message::Checked(dirty));
    assert_eq!(
        window.verify_badge(),
        Some(("1 finding \u{b7} rest material".to_string(), true, false))
    );
}

#[test]
fn how_finely_a_check_looked_is_said_wherever_what_it_found_is() {
    let mut window = opened(Show::Part(fake_part("a.part", 1)));
    let part = shown(&window).clone();
    let fineness = bedev_project::Fineness {
        cell: 0.390625,
        tolerance: bedev_project::TOLERANCE,
    };
    let said = "checked: cells of 0.391 mm, tolerance 0.01 mm";
    assert!(said.ends_with(&fineness.to_string()));
    let checked = |findings: Option<Vec<Finding>>, fineness| {
        Arc::new(Checked {
            of: part.clone(),
            runs: vec![bedev_project::RunReport {
                findings,
                engagement: None,
                body: Some(bedev_verify::BodyChecked {
                    touches: Vec::new(),
                    unjudged: Vec::new(),
                }),
            }],
            leftover: Some(bedev_verify::Leftover {
                cells: 0,
                volume: 0.0,
                deepest: None,
                places: Vec::new(),
                unprobed: 0,
            }),
            failed: None,
            fineness,
            air: None,
            stands: None,
            sheets: None,
        })
    };
    // While it is still checking the badge says nothing found, and so
    // not how finely; the report pane says it of what is known so far.
    let running = checked(None, Some(fineness));
    assert_eq!(running.how_fine().as_deref(), Some(said));
    window.update(Message::Checked(running));
    assert_eq!(window.how_fine(), None);
    // Clean or not, the badge says how finely the check looked.
    window.update(Message::Checked(checked(Some(Vec::new()), Some(fineness))));
    assert_eq!(window.verify_badge().map(|badge| badge.2), Some(true));
    assert_eq!(window.how_fine().as_deref(), Some(said));
    let grew = vec![Finding::Grew { at: P3::ORIGIN }];
    window.update(Message::Checked(checked(Some(grew), Some(fineness))));
    assert_eq!(window.verify_badge().map(|badge| badge.1), Some(true));
    assert_eq!(window.how_fine().as_deref(), Some(said));
    // Nothing is said of a check that did not say.
    window.update(Message::Checked(checked(Some(Vec::new()), None)));
    assert_eq!(window.how_fine(), None);
}

#[test]
fn the_badge_does_not_say_clean_of_a_program_warned_of_aloud_or_with_turns_not_judged() {
    use bedev_project::Warning;
    let found_nothing = |part: Arc<Part>| {
        let mut window = opened(Show::Part(part.clone()));
        let runs = part.project.runs.len();
        window.update(Message::Checked(Arc::new(Checked {
            of: part,
            runs: (0..runs)
                .map(|_| bedev_project::RunReport {
                    findings: Some(Vec::new()),
                    engagement: None,
                    body: Some(bedev_verify::BodyChecked {
                        touches: Vec::new(),
                        unjudged: Vec::new(),
                    }),
                })
                .collect(),
            leftover: Some(bedev_verify::Leftover {
                cells: 0,
                volume: 0.0,
                deepest: None,
                places: Vec::new(),
                unprobed: 0,
            }),
            failed: None,
            fineness: Some(bedev_project::Fineness {
                cell: 0.5,
                tolerance: bedev_project::TOLERANCE,
            }),
            air: None,
            stands: None,
            sheets: None,
        })));
        (window.verify_badge(), window.how_fine().is_some())
    };
    let said = |word: &str, faulted, clean| Some((word.to_string(), faulted, clean));
    let top = || "Top".to_string();
    // What was not judged of a slide is said small, and is no stain.
    let unjudged = Warning::Unjudged {
        setup: top(),
        word: "Z".to_string(),
        tools: vec!["T1".to_string()],
    };
    assert_eq!(
        found_nothing(warned(2, vec![unjudged.clone()])),
        (said("clean", false, true), true)
    );
    // Turns that are not judged are, said as quietly as the warning.
    let turns = Warning::Turns {
        setup: top(),
        tools: Vec::new(),
    };
    assert_eq!(
        found_nothing(warned(2, vec![turns, unjudged.clone()])),
        (said("dirty", false, false), true)
    );
    // A warning said as a fault is, and the badge is said as one.
    let sits = Warning::Sits {
        line: 8,
        setup: top(),
        joints: vec!["A".to_string()],
    };
    assert_eq!(
        found_nothing(warned(2, vec![sits, unjudged])),
        (said("dirty", true, false), true)
    );
    // So is a joint taken past a limit.
    let past = Warning::Past {
        line: 8,
        setup: top(),
        word: "Z".to_string(),
        turns: false,
        to: 5.0,
        limit: 0.0,
    };
    assert_eq!(
        found_nothing(warned(2, vec![past])),
        (said("dirty", true, false), true)
    );
    // So is a program that does not say what it was written from.
    let mut unsaid = unshared(programmed("a.part", 2));
    if let Ok(program) = &mut unsaid.program {
        program.setups[0].versions = false;
    }
    assert_eq!(
        found_nothing(Arc::new(unsaid)),
        (said("dirty", true, false), true)
    );
}

/// A part like [`programmed`]'s whose program is warned of these.
fn warned(runs: usize, warnings: Vec<bedev_project::Warning>) -> Arc<Part> {
    let mut part = unshared(programmed("a.part", runs));
    if let Ok(program) = &mut part.program {
        program.setups[0].warnings = warnings;
    }
    Arc::new(part)
}

#[test]
fn a_warning_that_names_a_run_is_pressed_to_choose_it() {
    use bedev_project::Warning;
    // The second run of the part stands on lines 7 and 8 of its text.
    let sits = Warning::Sits {
        line: 8,
        setup: "Top".to_string(),
        joints: vec!["A".to_string()],
    };
    let unjudged = Warning::Unjudged {
        setup: "Top".to_string(),
        word: "Z".to_string(),
        tools: vec!["T1".to_string()],
    };
    let mut window = opened(Show::Part(warned(2, vec![sits.clone(), unjudged.clone()])));
    let run = outline::nth(window.entries(), Line::Run, 1).unwrap();
    let placed = &window.entries()[run].placed;
    assert!(placed.first <= 8 && 8 <= placed.last, "{placed:?}");
    assert_eq!(window.shown_program().unwrap().warnings.len(), 2);
    assert_eq!(program::run_line(&sits), Some(8));
    assert_eq!(program::run_line(&unjudged), None);
    window.update(Message::ClearChoice);
    window.update(Message::Line(8));
    assert_eq!(window.looking.chosen, Some(run));
}

#[test]
fn topbar_progressively_trims_optional_controls_as_window_narrows() {
    let wide = TopbarFit::for_width(1100.0, true, true, false);
    assert_eq!(
        wide,
        TopbarFit {
            history: true,
            panes: true,
            badge: true,
        }
    );

    // Inline menu bar reserves horizontal room so history trims earlier.
    let bar_mid = TopbarFit::for_width(940.0, true, true, true);
    assert!(!bar_mid.history && bar_mid.panes && bar_mid.badge);

    let compact = TopbarFit::for_width(700.0, true, true, false);
    assert!(!compact.history && !compact.panes && compact.badge);

    let tiny = TopbarFit::for_width(360.0, true, true, false);
    assert_eq!(
        tiny,
        TopbarFit {
            history: false,
            panes: false,
            badge: false,
        }
    );
}

#[test]
fn ide_menu_button_and_menu_bar_toggle_and_reset_layout() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    let mut window = opened(Show::Part(programmed("a.part", 1)));
    // Starts with logo menu button (menu bar collapsed) and no menu open.
    assert!(!window.looking.look.menu_bar);
    assert_eq!(window.looking.menu, None);

    // Clicking the logo menu button opens the unified flyout on File.
    window.update(Message::Menu(menu::Act::ToggleMain));
    assert_eq!(
        window.looking.menu,
        Some(menu::Open::Main(menu::Section::File))
    );

    // Switching category keeps the flyout open on the new section.
    window.update(Message::Menu(menu::Act::Select(menu::Section::View)));
    assert_eq!(
        window.looking.menu,
        Some(menu::Open::Main(menu::Section::View))
    );

    // Escape closes the open menu without clearing the selected statement.
    let before = window.looking.chosen;
    let esc = window.key(&Key::Named(Named::Escape), Modifiers::empty(), false);
    assert!(matches!(esc, Some(Message::Menu(menu::Act::Close))));
    window.update(esc.unwrap());
    assert_eq!(window.looking.menu, None);
    assert_eq!(window.looking.chosen, before);

    // MenuRun closes the menu and dispatches the inner toggle for menu bar.
    window.update(Message::Menu(menu::Act::ToggleMain));
    window.update(Message::MenuRun(Box::new(Message::Look(
        look::Act::MenuBar(true),
    ))));
    assert_eq!(window.looking.menu, None);
    assert!(window.looking.look.menu_bar);

    // Inline menu bar opens single-section dropdowns and toggles off on second click.
    window.update(Message::Menu(menu::Act::ToggleBar(menu::Section::Edit)));
    assert_eq!(
        window.looking.menu,
        Some(menu::Open::Bar(menu::Section::Edit))
    );
    window.update(Message::Menu(menu::Act::ToggleBar(menu::Section::Edit)));
    assert_eq!(window.looking.menu, None);

    // Hiding panes then running ResetLayout restores the full default grid.
    window.update(Message::TogglePane(Kind::Text));
    assert!(window.looking.hidden.is(Kind::Text));
    window.update(Message::Menu(menu::Act::ResetLayout));
    assert!(!window.looking.hidden.is(Kind::Text));
    assert!(!window.looking.timeline_closed);
}

#[test]
fn desktop_shortcuts_and_pane_copy_work() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    // Ctrl+O and Ctrl+N work even with no project open.
    let empty = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    assert!(matches!(
        empty.key(&Key::Character("o".into()), Modifiers::COMMAND, false),
        Some(Message::File(file::Want::Open))
    ));
    assert!(matches!(
        empty.key(&Key::Character("n".into()), Modifiers::COMMAND, false),
        Some(Message::File(file::Want::New))
    ));

    // Ctrl+S, Ctrl+D, and Delete work on an active project.
    let mut part = unshared(programmed("a.part", 1));
    part.text = Numbered::of("units mm\nstock 100 100 20\n".to_string());
    if let Ok(program) = &mut part.program {
        program.setups[0].text = Numbered::of("G90 G21\nM30\n".to_string());
    }
    let mut window = opened(Show::Part(Arc::new(part)));
    assert!(matches!(
        window.key(&Key::Character("s".into()), Modifiers::COMMAND, false),
        Some(Message::SaveProgram)
    ));
    assert!(matches!(
        window.key(&Key::Character("d".into()), Modifiers::COMMAND, false),
        Some(Message::Edit(edit::Act::Duplicate))
    ));
    assert!(matches!(
        window.key(&Key::Named(Named::Delete), Modifiers::empty(), false),
        Some(Message::Edit(edit::Act::Remove))
    ));

    // Copy queues the pane's text for the host clipboard and flashes a toast.
    window.update(Message::Copy(Kind::Text));
    assert_eq!(
        window.take_copy().as_deref(),
        Some("units mm\nstock 100 100 20\n")
    );
    assert!(window.take_copy().is_none());
    assert!(window.looking.toast.is_some());

    window.update(Message::Copy(Kind::Program));
    assert_eq!(window.take_copy().as_deref(), Some("G90 G21\nM30\n"));
}

#[test]
fn outline_quick_filter_shortcuts_overlay_hover_menu_and_grid_layer_work() {
    use iced::keyboard::{key::Named, Key, Modifiers};

    let mut window = opened(Show::Part(fake_part("a.part", 2)));

    // Reference grid defaults off, toggles cleanly, and persists via remembered.
    assert!(!window.looking.layers.grid);
    window.update(Message::View(views::Act::Layer(views::Layer::Grid)));
    assert!(window.looking.layers.grid);
    let saved = remembered::write(&window.remembered());
    assert!(saved.contains("grid on\n"));
    let (loaded, faults) = remembered::read(&saved);
    assert!(faults.is_empty() && loaded.layers.grid);

    // Ctrl+F unhides Outline if hidden and schedules focus on its filter box.
    window.update(Message::TogglePane(Kind::Outline));
    assert!(window.looking.hidden.is(Kind::Outline));
    let focus_msg = window.key(&Key::Character("f".into()), Modifiers::COMMAND, false);
    assert!(matches!(focus_msg, Some(Message::FocusOutlineFilter)));
    window.update(focus_msg.unwrap());
    assert!(!window.looking.hidden.is(Kind::Outline));
    assert!(window.looking.focus_outline_filter);
    let ops = window.operations();
    assert!(!ops.is_empty());
    assert!(!window.looking.focus_outline_filter);

    // Filtering narrows visible outline statements even across collapsed sections,
    // and Escape clears the filter before clearing selection.
    window.update(Message::SetAllGroups(true));
    assert!(outline::visible(window.entries(), window.looking.collapsed).is_empty());
    window.update(Message::OutlineFilter("t1".to_string()));
    let filtered = outline::visible_filtered(
        window.entries(),
        window.looking.collapsed,
        &window.looking.outline_filter,
    );
    assert_eq!(filtered, vec![1]);
    let esc = window.key(&Key::Named(Named::Escape), Modifiers::empty(), true);
    assert!(matches!(esc, Some(Message::OutlineFilter(ref q)) if q.is_empty()));
    window.update(esc.unwrap());
    assert!(window.looking.outline_filter.is_empty());

    // `?` and `F1` toggle the shortcuts overlay; Escape dismisses it.
    assert!(!window.looking.shortcuts_open);
    let open_q = window.key(&Key::Character("?".into()), Modifiers::SHIFT, false);
    assert!(matches!(open_q, Some(Message::Shortcuts(true))));
    window.update(open_q.unwrap());
    assert!(window.looking.shortcuts_open);
    let esc_shortcuts = window.key(&Key::Named(Named::Escape), Modifiers::empty(), false);
    assert!(matches!(esc_shortcuts, Some(Message::Shortcuts(false))));
    window.update(esc_shortcuts.unwrap());
    assert!(!window.looking.shortcuts_open);
    let open_f1 = window.key(&Key::Named(Named::F1), Modifiers::empty(), false);
    assert!(matches!(open_f1, Some(Message::Shortcuts(true))));

    // Inline menu bar HoverBar switches only while an inline dropdown is already open.
    window.update(Message::Menu(menu::Act::HoverBar(menu::Section::Edit)));
    assert_eq!(window.looking.menu, None);
    window.update(Message::Menu(menu::Act::ToggleBar(menu::Section::File)));
    assert_eq!(
        window.looking.menu,
        Some(menu::Open::Bar(menu::Section::File))
    );
    window.update(Message::Menu(menu::Act::HoverBar(menu::Section::View)));
    assert_eq!(
        window.looking.menu,
        Some(menu::Open::Bar(menu::Section::View))
    );
}

#[test]
fn clicking_a_gcode_move_snaps_the_playhead_and_active_line_follows_playback() {
    let run = play::tests::run();
    let mut part = unshared(programmed("a.part", 1));
    part.stages[1].played = Some(run.clone());
    if let Ok(program) = &mut part.program {
        // Map each of the 6 steps onto G-code lines 6..=11.
        program.setups[0].runs[0].steps = vec![6, 7, 8, 9, 10, 11];
    }
    let mut window = opened(Show::Part(Arc::new(part)));
    // Opened at end of run -> step 5 -> line 11.
    assert_eq!(window.active_program_line(), Some(11));

    // Clicking line 8 snaps the playhead directly to step 2.
    window.update(Message::ProgramLine(8));
    assert_eq!(window.looking.head.as_ref().map(|h| h.at), Some(2.0));
    assert_eq!(window.active_program_line(), Some(8));

    // Stepping forward moves the active G-code line along with the playhead.
    window.update(Message::Play(play::Act::Step { on: true }));
    assert_eq!(window.active_program_line(), Some(9));
}

#[test]
fn save_program_saves_immediately_when_clean_and_guards_when_findings_exist() {
    let mut window = opened(Show::Part(programmed("a.part", 1)));
    let part = shown(&window).clone();

    // Clean check -> SaveProgram proceeds immediately without a guard.
    let clean = Arc::new(Checked {
        of: part.clone(),
        runs: vec![bedev_project::RunReport {
            findings: Some(Vec::new()),
            engagement: None,
            body: Some(bedev_verify::BodyChecked {
                touches: Vec::new(),
                unjudged: Vec::new(),
            }),
        }],
        leftover: Some(bedev_verify::Leftover {
            cells: 0,
            volume: 0.0,
            deepest: None,
            places: Vec::new(),
            unprobed: 0,
        }),
        failed: None,
        fineness: None,
        air: None,
        stands: None,
        sheets: None,
    });
    window.update(Message::Checked(clean));
    window.update(Message::SaveProgram);
    assert!(window.project.save_guard.is_none());
    assert!(matches!(
        window.take_want(),
        Some(file::Want::Program { .. })
    ));
    window.filed(Ok(Some(crate::file::Came::Wrote(vec![PathBuf::from(
        "a.Top.nc",
    )]))));

    // Check with findings -> SaveProgram raises guard; Cancel dismisses it.
    let dirty = Arc::new(Checked {
        of: part,
        runs: vec![bedev_project::RunReport {
            findings: Some(vec![Finding::Grew { at: P3::ORIGIN }]),
            engagement: None,
            body: Some(bedev_verify::BodyChecked {
                touches: Vec::new(),
                unjudged: Vec::new(),
            }),
        }],
        leftover: Some(bedev_verify::Leftover {
            cells: 0,
            volume: 0.0,
            deepest: None,
            places: Vec::new(),
            unprobed: 0,
        }),
        failed: None,
        fineness: None,
        air: None,
        stands: None,
        sheets: None,
    });
    window.update(Message::Checked(dirty));
    window.update(Message::SaveProgram);
    assert_eq!(window.project.save_guard.as_deref(), Some("1 finding"));
    assert_eq!(window.take_want(), None);
    window.update(Message::CancelSaveProgram);
    assert!(window.project.save_guard.is_none());
}

#[test]
fn a_turn_that_takes_a_tool_into_a_fixture_is_a_touch_of_its_run_and_guards_saving() {
    let mut part = unshared(programmed("a.part", 2));
    let touch = bedev_project::TurnTouch {
        run: 1,
        ends: false,
        during: bedev_project::During::Turn,
        part: bedev_verify::BodyPart::Flutes,
        fixture: 0,
        depth: 1.0,
        at: P3::ORIGIN,
    };
    part.program.as_mut().unwrap().turns = vec![touch];
    let part = Arc::new(part);
    let mut window = opened(Show::Part(part.clone()));
    assert_eq!(window.turns(), [touch]);
    // Checking finds nothing along either run's path.
    let clean = bedev_project::RunReport {
        findings: Some(Vec::new()),
        engagement: None,
        body: Some(bedev_verify::BodyChecked {
            touches: Vec::new(),
            unjudged: Vec::new(),
        }),
    };
    window.update(Message::Checked(Arc::new(Checked {
        of: part,
        runs: vec![clean.clone(), clean],
        leftover: Some(bedev_verify::Leftover {
            cells: 0,
            volume: 0.0,
            deepest: None,
            places: Vec::new(),
            unprobed: 0,
        }),
        failed: None,
        fineness: None,
        air: None,
        stands: None,
        sheets: None,
    })));
    // The touch is counted all the same, where the badge counts and
    // where saving the program asks first.
    let badge = window.verify_badge().map(|(said, fault, _)| (said, fault));
    assert_eq!(badge, Some(("1 touch".to_string(), true)));
    window.update(Message::SaveProgram);
    assert_eq!(window.project.save_guard.as_deref(), Some("1 touch"));
    assert_eq!(window.take_want(), None);
    // It is said on the card of the run the turn is written before,
    // and on no other's.
    window.choose(2);
    assert_eq!(window.turns_of(), []);
    window.choose(3);
    assert_eq!(window.turns_of(), [touch]);
}

/// A part like [`fake_part`]'s with three runs, the first two in a setup
/// `Top` and the third in `Side`, and a program for each setup: `Top`'s
/// with two lines of the machine's own, then ten lines for each run,
/// `Side`'s with four of the machine's own before its run's ten. Each
/// run's six steps are written on the six lines from the fourth of its.
fn two_setups() -> Arc<Part> {
    let program = |setup: usize, name: &str, held: std::ops::Range<usize>, before: usize| {
        let runs = (0..held.len()).map(|at| {
            let first = before + 1 + 10 * at;
            bedev_project::Lines {
                first,
                last: first + 9,
                steps: (first + 3..first + 9).collect(),
            }
        });
        SetupProgram {
            setup,
            name: name.to_string(),
            text: Numbered::default(),
            runs: runs.collect(),
            warnings: Vec::new(),
            versions: true,
            times: held.clone().map(took).collect(),
            step_times: Vec::new(),
            joints: Vec::new(),
            turned_room: Vec::new(),
            travels: Vec::new(),
            tools: held.clone().map(|run| run % 2).collect(),
            held,
        }
    };
    let mut part = unshared(fake_part("a.part", 3));
    part.program = Ok(Program {
        written: Arc::default(),
        turns: Vec::new(),
        setups: vec![program(0, "Top", 0..2, 2), program(1, "Side", 2..3, 4)],
    });
    for stage in &mut part.stages[1..] {
        stage.played = Some(play::tests::run());
    }
    Arc::new(part)
}

#[test]
fn the_program_pane_shows_the_program_of_the_chosen_runs_setup() {
    let mut window = opened(Show::Part(two_setups()));
    let shown = |window: &Window| window.shown_program().map(|p| p.name.clone());
    // Opened on the last run, it shows Side's, played to its end.
    assert_eq!((window.looking.stage, window.looking.chosen), (3, Some(4)));
    assert_eq!(shown(&window).as_deref(), Some("Side"));
    assert_eq!(window.lit_program(), Some((5, 14)));
    assert_eq!(window.active_program_line(), Some(13));

    // The second run is Top's, and so is the program shown.
    window.update(Message::Choose(3));
    assert_eq!(shown(&window).as_deref(), Some("Top"));
    assert_eq!(window.lit_program(), Some((13, 22)));
    assert_eq!(window.active_program_line(), Some(21));

    // A line of Top's chooses the run that wrote it, and plays it to its
    // step.
    window.update(Message::ProgramLine(8));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));
    assert_eq!(window.looking.head.as_ref().map(|h| h.at), Some(2.0));
    assert_eq!(window.active_program_line(), Some(8));
    window.update(Message::Play(play::Act::Step { on: true }));
    assert_eq!(window.active_program_line(), Some(9));
    // A line of the machine's own chooses nothing.
    window.update(Message::ProgramLine(2));
    assert_eq!((window.looking.stage, window.looking.chosen), (1, Some(2)));

    // What is not a run keeps the program of the run whose stage is shown.
    window.update(Message::Choose(1));
    assert_eq!(shown(&window).as_deref(), Some("Top"));
    assert_eq!(window.lit_program(), None);

    // In Side's, the same line is of its run.
    window.update(Message::Choose(4));
    window.update(Message::ProgramLine(8));
    assert_eq!((window.looking.stage, window.looking.chosen), (3, Some(4)));
    assert_eq!(window.looking.head.as_ref().map(|h| h.at), Some(0.0));
    assert_eq!(window.active_program_line(), Some(8));
}

#[test]
fn the_bar_of_the_timeline_chooses_the_run_under_it_and_the_step_within_it() {
    let mut window = opened(Show::Part(two_setups()));
    let to = |run, share| Message::Timeline(timeline::Act::To { run, share });
    // Opened on the last run, at its end: the bar is at the end of it.
    assert_eq!(window.stage_run(), Some(2));
    assert!(window.timeline().is_some());

    // Put on another setup's run, that run is chosen and its program is
    // the one shown; the playhead is where that share of the run's
    // counted time is gone.
    window.update(to(1, 0.5));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));
    assert_eq!(window.shown_program().map(|p| p.setup), Some(0));
    let head = window.looking.head.as_ref().unwrap();
    assert!(!head.playing);
    assert_eq!(head.at, head.of.at_share(0.5));
    assert!((head.of.share(head.at) - 0.5).abs() < 1e-9);
    // The stock of a run the bar passes over is asked for when the bar
    // is let go of, and of the run it is already on at once.
    assert!(window.project.jobs.taken::<ladder::Makes>().is_none());
    window.update(Message::Timeline(timeline::Act::Released));
    assert!(window.project.jobs.taken::<ladder::Makes>().is_some());
    window.update(to(1, 0.25));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));
    assert_eq!(
        window.looking.head.as_ref().map(|h| h.of.share(h.at)),
        Some(0.25)
    );

    // With something else chosen, a press on the run shown chooses it.
    window.update(Message::Choose(1));
    window.update(to(1, 1.0));
    assert_eq!(window.looking.chosen, Some(3));
    assert!(window.looking.head.as_ref().unwrap().ended());
    // A run there is not moves nothing.
    window.update(to(9, 0.5));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));

    // What the cursor is over is kept, and closing it is remembered as a
    // hidden pane is.
    window.update(Message::Timeline(timeline::Act::Over(Some(0))));
    assert_eq!(window.looking.timeline_over, Some(0));
    let _ = window.take_remembered();
    window.update(Message::Timeline(timeline::Act::Toggle));
    assert!(window.timeline().is_none());
    let remembered = window.take_remembered().expect("it is remembered");
    assert!(remembered.contains("hidden timeline\n"), "{remembered}");
    window.update(Message::Timeline(timeline::Act::Toggle));
    assert!(window.timeline().is_some());
    assert!(!window.take_remembered().unwrap().contains("timeline"));
    // On no project there is none.
    let solids = Arc::new(Shapes(Vec::new()));
    assert!(opened(Show::Solids(solids)).timeline().is_none());
}

#[test]
fn the_sheet_pane_waits_for_checking_and_then_shows_and_saves_the_sheet_of_the_setup_shown() {
    let mut window = opened(Show::Part(two_setups()));
    let part = shown(&window).clone();
    let said = |sheets| {
        Arc::new(Checked {
            of: part.clone(),
            runs: vec![bedev_project::RunReport::default(); 3],
            leftover: None,
            failed: None,
            fineness: None,
            air: None,
            stands: None,
            sheets,
        })
    };
    // Until checking has said all a sheet says there is none to show or
    // to write.
    window.update(Message::Checked(said(None)));
    assert!(window.shown_sheet().is_none() && window.sheets_to_write().is_none());
    let _ = window.sheet();
    window.update(Message::SaveSheet);
    assert_eq!(window.take_want(), None);

    let sheet = |setup: usize, name: &str| report::SetupSheet {
        setup,
        name: name.to_string(),
        text: Numbered::of(format!("SETUP SHEET\n\nname  {name}\n")),
    };
    let sheets = vec![sheet(0, "Top"), sheet(1, "Side")];
    window.update(Message::Checked(said(Some(Arc::new(Ok(sheets.clone()))))));
    // The sheet shown is that of the setup whose program is shown.
    let mut seen = Vec::new();
    for run in [0, 2] {
        let statement = outline::nth(&part.outline, Line::Run, run).unwrap();
        window.update(Message::Choose(statement));
        let setup = window.shown_program().unwrap().setup;
        assert_eq!(window.shown_sheet().map(|sheet| sheet.setup), Some(setup));
        let _ = window.sheet();
        seen.push(setup);
    }
    assert_eq!(seen, [0, 1]);
    // Every setup's is written, each by its setup's name.
    window.update(Message::SaveSheet);
    let Some(file::Want::Sheets { project, sheets }) = window.take_want() else {
        panic!("the sheets are to be written");
    };
    assert_eq!(project, PathBuf::from(&part.name));
    let names: Vec<&str> = sheets.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Top", "Side"]);
    assert!(sheets[1].1.contains("name  Side"));
    window.filed(Ok(None));

    // Why the core makes none is said in the sheets' place, and nothing
    // is written.
    let unchecked = bedev_project::SheetError::Unchecked { line: 7 };
    window.update(Message::Checked(said(Some(Arc::new(Err(unchecked))))));
    assert!(window.shown_sheet().is_none() && window.sheets_to_write().is_none());
    let _ = window.sheet();
    window.update(Message::SaveSheet);
    assert_eq!(window.take_want(), None);
}

/// Answers where to write a file with one place, once.
struct Somewhere(Option<PathBuf>);

impl file::Ask for Somewhere {
    fn pick(&mut self, _: &str, _: &[&str]) -> Option<PathBuf> {
        None
    }

    fn place(&mut self, _: &str, _: &str, _: Option<&Path>, _: &str) -> Option<PathBuf> {
        self.0.take()
    }

    fn folder(&mut self, _: &str, _: Option<&Path>) -> Option<PathBuf> {
        self.0.take()
    }
}

#[test]
fn saving_writes_each_setups_program_as_the_project_writes_it_on_a_machine_with_no_setup_change() {
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
    let dir = std::env::temp_dir().join(format!("bedev-save-setups-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let text = std::fs::read_to_string(cases.join("side_slot_setups.part")).unwrap();
    let path = dir.join("side_slot_setups.part");
    std::fs::write(&path, &text).unwrap();
    // The machine says nothing of how the part is moved between setups.
    let machine = std::fs::read_to_string(cases.join("mill.machine")).unwrap();
    let machine: String = machine
        .lines()
        .filter(|line| !line.starts_with("setup_change"))
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(dir.join("mill.machine"), machine).unwrap();

    let project = bedev_project::Project::read(&text).unwrap();
    let planned = project.plan().unwrap();
    let machine = program::load_machine(&path, &project).unwrap();
    // One program for the two setups is not written.
    assert!(project.program(&machine, &planned).is_err());
    let program = Program::emit(&machine, &project, &planned).unwrap();
    let mut part = unshared(fake_part(&path.display().to_string(), 2));
    part.program = Ok(program);
    let mut window = opened(Show::Part(Arc::new(part)));
    window.update(Message::SaveProgram);
    window.update(Message::ConfirmSaveProgram);
    let want = window.take_want().expect("the programs are to be written");

    let mut ask = Somewhere(Some(dir.clone()));
    let came = file::carry_out(want, &mut ask, &dir, &mut |_| {}).unwrap();
    let Some(file::Came::Wrote(files)) = came else {
        panic!("{came:?}");
    };
    let programs = project.programs(&machine, &planned).unwrap();
    assert_eq!(files.len(), 2);
    for (file, program) in files.iter().zip(&programs) {
        let setup = &project.setups[program.setup].name;
        assert_eq!(*file, dir.join(format!("side_slot_setups.{setup}.nc")));
        assert_eq!(std::fs::read(file).unwrap(), program.text.as_bytes());
    }
    window.filed(Ok(Some(crate::file::Came::Wrote(files))));
    assert_eq!(window.project.wrote.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A window on the drilled plate with its corner holes not yet drilled,
/// and what its machine tells of each statement.
pub(crate) fn undrilled_plate() -> Window {
    Window::new(Show::Part(plate(|text| text)), Remembered::default())
}

/// The drilled plate's part with its corner holes not yet drilled, its
/// text as `changed` makes it, and what its machine tells of each
/// statement.
pub(crate) fn plate(changed: impl Fn(String) -> String) -> Arc<Part> {
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
    let file = cases.join("drilled_plate.part");
    let text = std::fs::read_to_string(&file)
        .unwrap()
        .replace("\r\n", "\n");
    let first = text.find("run Drill(setup=Top, tool=T3").unwrap();
    let second = text.find("run Drill(setup=Top, tool=T4").unwrap();
    let text = changed(format!("{}{}", &text[..first], &text[second..]));
    let project = Project::read(&text).unwrap();
    let machine = program::load_machine(&file, &project).unwrap();
    let stages: Vec<Stage> = (0..=project.runs.len())
        .map(|at| Stage {
            label: format!("stage {at}"),
            ..Stage::default()
        })
        .collect();
    let mut outline = outline::entries(&project, &stages);
    facts::tell(&mut outline, &project, Some(&machine));
    Arc::new(Part {
        name: "drilled_plate.part".to_string(),
        text: Numbered::of(text),
        program: Err(NoProgram::Machine),
        machine: None,
        shapes: Arc::new(Shapes(Vec::new())),
        normals: vec![None; outline.len()],
        outline,
        stages,
        centre: [0.0; 3],
        reach: 1.0,
        hold: 1.0,
        tools: Vec::new(),
        segment: 0,
        marker: 0,
        grid: None,
        fixtures: Vec::new(),
        bare: false,
        runs: project.runs.len(),
        finished: None,
        reading: crate::part::reading(),
        drawing: drawing::Drawing::default(),
        project: Arc::new(project),
    })
}

/// The statement of the outline with this name.
pub(crate) fn named(window: &Window, name: &str) -> usize {
    let entries = window.entries();
    let found = entries
        .iter()
        .position(|e| e.placed.name.as_deref() == Some(name));
    found.unwrap()
}

#[test]
fn shift_chooses_alongside_and_a_plain_press_or_escape_chooses_one_or_none() {
    let mut window = undrilled_plate();
    let [h1, h2, h3, h4] = ["H1", "H2", "H3", "H4"].map(|name| named(&window, name));
    window.update(Message::Row(h1));
    assert_eq!(window.every_chosen(), [h1]);
    // With Shift held a row pressed is put among those chosen alongside,
    // and pressed again taken from them; a press in the 3D view does the
    // same.
    window.looking.shift = true;
    window.update(Message::Row(h2));
    window.update(Message::Row(h3));
    assert_eq!(window.every_chosen(), [h1, h2, h3]);
    window.update(Message::Row(h2));
    window.update(Message::Also(h4));
    assert_eq!(window.every_chosen(), [h1, h3, h4]);
    assert_eq!(window.also_drawn(), [h3, h4]);
    // The chosen one taken out gives its place to the next, and a press on
    // nothing with Shift held changes nothing.
    window.update(Message::Also(h1));
    assert_eq!(window.every_chosen(), [h3, h4]);
    assert_eq!(window.looking.chosen, Some(h3));
    window.update(Message::Pick(None));
    assert!(window.looking.chosen.is_none() && window.looking.also.is_empty());
    window.update(Message::Also(h2));
    assert_eq!(window.every_chosen(), [h2]);
    window.update(Message::Also(h2));
    assert!(window.looking.chosen.is_none());
    // A plain press chooses one again.
    window.update(Message::Row(h1));
    window.update(Message::Row(h2));
    window.looking.shift = false;
    window.update(Message::Row(h3));
    assert_eq!(window.every_chosen(), [h3]);
    // Up and Down go from the chosen one, and choose one.
    window.looking.shift = true;
    window.update(Message::Row(h4));
    window.looking.shift = false;
    let down = window.key(
        &iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown),
        iced::keyboard::Modifiers::empty(),
        false,
    );
    let Some(Message::Choose(next)) = down else {
        panic!("Down chooses the next row");
    };
    window.update(Message::Choose(next));
    assert_eq!(window.every_chosen(), [next]);
    // Escape chooses none.
    window.update(Message::ChooseAll(vec![h1, h2]));
    assert_eq!(window.every_chosen(), [h1, h2]);
    let escape = window.key(
        &iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::empty(),
        false,
    );
    window.update(escape.unwrap());
    assert!(window.looking.chosen.is_none() && window.looking.also.is_empty());
}

#[test]
fn a_hole_chooses_the_holes_like_it_and_several_holes_say_what_they_share() {
    let mut window = undrilled_plate();
    let [h1, h2, h3, h4, middle] =
        ["H1", "H2", "H3", "H4", "Middle"].map(|name| named(&window, name));
    let entries = window.entries();
    let like = properties::alike(&entries[h1], entries);
    assert_eq!(like, [h2, h3, h4]);
    assert!(properties::alike(&entries[middle], entries).is_empty());
    assert_eq!(properties::choose_alike(like.len()), "select the 3 like it");
    window.update(Message::Choose(h1));
    window.update(Message::ChooseAll([vec![h1], like].concat()));
    assert_eq!(window.every_chosen(), [h1, h2, h3, h4]);
    let told = |at: &[usize]| -> Vec<facts::Told> {
        at.iter()
            .map(|at| window.entries()[*at].told.clone())
            .collect()
    };
    let corners = told(&[h1, h2, h3, h4]);
    let corners: Vec<&facts::Told> = corners.iter().collect();
    assert_eq!(
        facts::said_of_all(&corners, &["Top"]),
        [("dia", "3.4 mm".to_string()), ("setups", "Top".to_string())]
    );
    assert_eq!(facts::shared_setup(&corners), Some(0));
    let mixed = told(&[middle, h1]);
    let mixed: Vec<&facts::Told> = mixed.iter().collect();
    assert_eq!(facts::said_of_all(&mixed, &["Top"])[0].1, "3.4, 6 mm");
    // A hole and a surface say nothing together.
    let walls = told(&[h1, named(&window, "Through1")]);
    let walls: Vec<&facts::Told> = walls.iter().collect();
    assert!(facts::said_of_all(&walls, &["Top"]).is_empty());
    let surfaces = told(&[named(&window, "Through1"), named(&window, "Blind")]);
    let surfaces: Vec<&facts::Told> = surfaces.iter().collect();
    assert_eq!(
        facts::said_of_all(&surfaces, &["Top"]),
        [("setups", "Top".to_string())]
    );
    // Holes are drilled together in the setup they stand by; anything but
    // holes is not.
    let every = window.every_chosen();
    let Some(adding::Act::RunFor {
        target,
        line,
        kind,
        given,
        run: Some(run),
    }) = properties::drill_these(&every, window.entries())
    else {
        panic!("holes are drilled together");
    };
    assert_eq!(run.kind, Some("Drill"));
    assert_eq!(target, "H1 H2 H3 H4");
    assert_eq!((line, kind.as_str()), (Line::Curve, "Circle"));
    assert_eq!(given, [("setup", "Top".to_string())]);
    let through = named(&window, "Through1");
    assert!(properties::drill_these(&[h1, through], window.entries()).is_none());
}

#[test]
fn what_is_chosen_alongside_is_found_again_where_it_now_stands() {
    let mut window = undrilled_plate();
    let [h1, h3] = ["H1", "H3"].map(|name| named(&window, name));
    window.update(Message::ChooseAll(vec![h1, h3]));
    // A tool put in before them moves them all one down.
    let more = |text: String| {
        let tool = "tool T5 Drill(dia=8.0, point=118, flute_len=30)\n";
        text.replace("\nsetup Top", &format!("\n{tool}setup Top"))
    };
    window.update(Message::Reloaded(plate(more)));
    let [h1, h3] = ["H1", "H3"].map(|name| named(&window, name));
    assert_eq!(window.every_chosen(), [h1, h3]);
    // What is no longer there is no longer chosen.
    let fewer = |text: String| {
        let text = more(text).replace("curve H3 Circle(frame=Deck, centre=72 52, dia=3.4)\n", "");
        text.replace(
            "surface Through3 Extrude(loop=H3, low=-12, high=0, side=inside)\n",
            "",
        )
    };
    window.update(Message::Reloaded(plate(fewer)));
    assert_eq!(window.every_chosen(), [named(&window, "H1")]);
}

/// The plate with a region over its whole top besides its holes.
fn topped_plate() -> Window {
    let top = "curve Rim Loop(frame=Deck\n    0 0\n    80 0\n    80 60\n    0 60\n)\n\
               surface Lid Region(loop=Rim)\n\n";
    let part = plate(|text| text.replace("run Drill", &format!("{top}run Drill")));
    Window::new(Show::Part(part), Remembered::default())
}

/// What the strip over the 3D view says, and what each of its runs is.
fn offered(window: &Window) -> Option<(String, Vec<String>)> {
    let (said, runs) =
        actions::offered(&window.every_chosen(), window.entries(), window.project())?;
    Some((said, runs.into_iter().map(|(said, _)| said).collect()))
}

#[test]
fn the_strip_over_the_3d_view_offers_the_runs_the_project_says_may_cut_what_is_chosen() {
    let mut window = topped_plate();
    assert!(offered(&window).is_none());
    assert!(window.actions().is_none());

    // A region is offered each kind of run that may cut in it, as the
    // project says, begun on it in the one setup that reaches it.
    let lid = named(&window, "Lid");
    window.update(Message::Choose(lid));
    let kinds: Vec<String> = adding::runs_for(Line::Surface, "Region")
        .iter()
        .filter_map(|takes| takes.kind.map(actions::begin))
        .collect();
    assert!(kinds.contains(&"+ Pocket".to_string()));
    assert_eq!(offered(&window), Some(("Lid".to_string(), kinds)));
    assert!(window.actions().is_some());
    let (_, runs) =
        actions::offered(&window.every_chosen(), window.entries(), window.project()).unwrap();
    let pocket = runs.iter().find(|(said, _)| said == "+ Pocket").unwrap();
    let adding::Act::RunFor {
        target,
        line,
        kind,
        given,
        run: Some(run),
    } = &pocket.1
    else {
        panic!("a run of one kind is begun");
    };
    assert_eq!(
        (target.as_str(), *line, kind.as_str()),
        ("Lid", Line::Surface, "Region")
    );
    assert_eq!(given, &[("setup", "Top".to_string())]);
    assert_eq!(run.kind, Some("Pocket"));

    // Pressed, it is put in in the properties, and the strip goes while
    // it is.
    window.update(Message::Add(pocket.1.clone()));
    assert!(window.mode.adding().is_some());
    assert!(window.actions().is_none());
    window.update(Message::Add(adding::Act::Abandon));

    // A hole is offered each kind of run that may cut in a circle, a drill
    // among them; walls the runs that cut walls.
    let h1 = named(&window, "H1");
    window.update(Message::Choose(h1));
    let kinds: Vec<String> = adding::runs_for(Line::Curve, "Circle")
        .iter()
        .filter_map(|takes| takes.kind.map(actions::begin))
        .collect();
    assert!(kinds.contains(&"+ Drill".to_string()));
    assert_eq!(offered(&window), Some(("H1".to_string(), kinds)));
    window.update(Message::Choose(named(&window, "Through1")));
    let (_, walls) = offered(&window).unwrap();
    assert!(!walls.is_empty() && !walls.contains(&"+ Drill".to_string()));

    // Several holes are drilled together; a hole and a surface are not.
    let h2 = named(&window, "H2");
    window.update(Message::ChooseAll(vec![h1, h2]));
    let (said, runs) = offered(&window).unwrap();
    assert_eq!(said, "2 holes");
    assert_eq!(runs[0], words::properties::DRILL_THESE);
    window.update(Message::ChooseAll(vec![h1, lid]));
    assert!(offered(&window).is_none());

    // Nothing is offered for what no run cuts in.
    window.update(Message::Choose(named(&window, "T3")));
    assert!(offered(&window).is_none());
}

#[test]
fn several_holes_are_offered_each_kind_of_run_one_tool_of_the_projects_fits_them_all_for() {
    // The plate with a reamer as wide as its corner holes.
    let reamer = "tool T5 Reamer(dia=3.4, flute_len=20)\n";
    let part = plate(|text| text.replace("\nsetup Top", &format!("{reamer}\nsetup Top")));
    let mut window = Window::new(Show::Part(part), Remembered::default());
    let (h1, h2) = (named(&window, "H1"), named(&window, "H2"));
    let middle = named(&window, "Middle");
    window.update(Message::ChooseAll(vec![h1, h2]));
    let project = window.project().unwrap();
    let curve = |name: &str| project.curves.iter().position(|c| c.name == name).unwrap();
    let fits = |kind: &str, holes: &[&str]| {
        let holes: Vec<usize> = holes.iter().map(|name| curve(name)).collect();
        project.tools_for(kind, &holes).is_ok_and(|t| !t.is_empty())
    };
    // The core says a tool fits both to ream them, and none to tap them.
    assert!(fits("Ream", &["H1", "H2"]) && !fits("Tap", &["H1", "H2"]));
    let (said, runs) = offered(&window).unwrap();
    assert_eq!(said, "2 holes");
    assert_eq!(runs[0], words::properties::DRILL_THESE);
    assert!(runs.contains(&"+ ream these".to_string()), "{runs:?}");
    assert!(!runs.contains(&"+ tap these".to_string()), "{runs:?}");
    // What is offered besides a drill is what the core says, kind by kind.
    for takes in adding::runs_for(Line::Curve, "Circle") {
        let kind = takes.kind.unwrap();
        if kind != "Drill" {
            let word = properties::these_word(kind);
            assert_eq!(runs.contains(&word), fits(kind, &["H1", "H2"]), "{kind}");
        }
    }
    // No one reamer fits a hole 3.4 across and one 6 across.
    assert!(!fits("Ream", &["H1", "Middle"]));
    window.update(Message::ChooseAll(vec![h1, middle]));
    let (_, runs) = offered(&window).unwrap();
    assert!(!runs.contains(&"+ ream these".to_string()), "{runs:?}");
}

#[test]
fn holes_that_state_a_thread_are_offered_a_tap_only_where_one_cuts_that_thread() {
    // The plate with its corner holes threaded 4 across at a pitch of
    // 0.7, and these taps.
    let threaded = |taps: &str| {
        let part = plate(|text| {
            let text = text.replace("dia=3.4)", "dia=3.4, thread=4 0.7)");
            text.replace("\nsetup Top", &format!("{taps}\nsetup Top"))
        });
        let mut window = Window::new(Show::Part(part), Remembered::default());
        let (h1, h2) = (named(&window, "H1"), named(&window, "H2"));
        window.update(Message::ChooseAll(vec![h1, h2]));
        window
    };
    let fine = "tool T8 Tap(dia=4, pitch=0.5, hole_dia=3.4, flute_len=15)\n";
    let coarse = "tool T9 Tap(dia=4, pitch=0.7, hole_dia=3.4, flute_len=15)\n";
    let taps = |window: &Window| {
        let project = window.project().unwrap();
        let hole = |name: &str| project.curves.iter().position(|c| c.name == name).unwrap();
        // The thread a hole states is on its card as it is written.
        let h1 = &window.entries()[named(window, "H1")];
        let thread = h1.placed.fields.iter().find(|f| f.name == "thread");
        assert_eq!(thread.map(|f| f.value.text.as_str()), Some("4 0.7"));
        let fit = project.tools_for("Tap", &[hole("H1"), hole("H2")]).unwrap();
        let names = fit.iter().map(|&tool| project.tools[tool].name.clone());
        names.collect::<Vec<String>>()
    };
    let tap_these = |window: &Window| {
        let (_, runs) = offered(window).unwrap();
        runs.contains(&"+ tap these".to_string())
    };
    // A tap of another pitch alone: the core says none fits, and no
    // `Tap` is offered.
    let window = threaded(fine);
    assert_eq!(taps(&window), [] as [&str; 0]);
    assert!(!tap_these(&window));
    // With one of the holes' thread among them, it alone fits.
    let window = threaded(&format!("{fine}{coarse}"));
    assert_eq!(taps(&window), ["T9"]);
    assert!(tap_these(&window));
}

#[test]
fn a_hole_names_its_walls_and_a_run_pointed_anew_at_walls_takes_them_from_a_press_on_the_hole() {
    let mut window = undrilled_plate();
    let (h2, through2) = (named(&window, "H2"), named(&window, "Through2"));
    let h2_entry = &window.entries()[h2];
    assert_eq!(
        properties::walls(h2_entry, window.entries()),
        Some(through2)
    );

    // A press on the hole while a run is pointed at walls anew is one on
    // its walls.
    let run = window
        .entries()
        .iter()
        .position(|e| e.placed.line == Line::Run)
        .unwrap();
    window.update(Message::Choose(run));
    let walls = bedev_project::Names {
        line: Line::Surface,
        only: &["Extrude"],
        several: false,
    };
    window.update(Message::Retarget(Some(properties::Retarget {
        run,
        field: "walls",
        names: walls,
    })));
    window.update(Message::Pick(Some(h2)));
    let job = window.take_job().expect("the walls are written");
    assert_eq!(
        job.change,
        edit::Change::Set {
            statement: run,
            spot: edit::Spot::Field("walls".to_string()),
            value: "Through2".to_string(),
        }
    );

    // Otherwise a press on the hole chooses the hole.
    window.update(Message::Pick(Some(h2)));
    assert_eq!(window.looking.chosen, Some(h2));
}

#[test]
fn what_puts_a_statement_in_stays_at_the_outlines_foot_as_checking_comes_and_goes() {
    let mut window = opened(Show::Part(fake_part("a.part", 1)));
    // While checking runs nothing is left standing yet.
    assert_eq!(window.under_outline(), vec![Under::Adding]);

    let part = shown(&window).clone();
    let left = |cells| {
        Message::Checked(Arc::new(Checked {
            of: part.clone(),
            runs: vec![bedev_project::RunReport::default()],
            leftover: Some(bedev_verify::Leftover {
                cells,
                volume: 1.5,
                deepest: None,
                places: Vec::new(),
                unprobed: 0,
            }),
            failed: None,
            fineness: None,
            air: None,
            stands: None,
            sheets: None,
        }))
    };
    window.update(left(4));
    assert_eq!(window.under_outline(), vec![Under::Left, Under::Adding]);

    // What is said over it comes and goes, and it stays last.
    window.project.edits.said = Some("refused".to_string());
    assert_eq!(
        window.under_outline(),
        vec![Under::Refused, Under::Left, Under::Adding]
    );
    window.project.edits.said = None;
    window.update(left(0));
    assert_eq!(window.under_outline(), vec![Under::Adding]);
}

#[test]
fn a_part_and_what_checking_said_of_it_are_freed_off_the_thread_that_draws() {
    let first = fake_part("a.part", 2);
    let mut window = opened(Show::Part(first.clone()));
    window.update(checked(&first, Vec::new()));
    let gone = Arc::downgrade(&first);
    drop(first);

    window.update(Message::Reloaded(fake_part("a.part", 2)));
    let second = shown(&window).clone();
    window.update(checked(&second, Vec::new()));
    // Neither the window nor what checking says holds the part that was
    // shown, and it is still not freed here.
    assert!(window
        .checked()
        .is_some_and(|c| Arc::ptr_eq(&c.of, &second)));
    assert!(gone.strong_count() > 0, "freed on the thread that draws");

    let began = std::time::Instant::now();
    while gone.strong_count() > 0 {
        assert!(began.elapsed() < Duration::from_secs(10), "never freed");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn bare_startup_collapses_properties_without_showing_look_and_reopens_on_planned_reload() {
    let mut bare = Arc::try_unwrap(fake_part("a.part", 0)).expect("unique Arc");
    bare.bare = true;
    bare.runs = 2;
    let mut window = opened(Show::Part(Arc::new(bare)));
    assert_eq!(window.looking.chosen, None);
    assert!(window.looking.properties_auto_hidden);
    assert!(!panes::is_shown(&window.looking.panes, Kind::Properties));
    assert!(!panes::is_shown(&window.looking.panes, Kind::Look));
    assert!(panes::is_shown(&window.looking.panes, Kind::Outline));

    // When background planning finishes, the last run is chosen and Properties
    // opens automatically.
    window.update(Message::Reloaded(fake_part("a.part", 2)));
    assert_eq!((window.looking.stage, window.looking.chosen), (2, Some(3)));
    assert!(!window.looking.properties_auto_hidden);
    assert!(panes::is_shown(&window.looking.panes, Kind::Properties));
    assert!(!panes::is_shown(&window.looking.panes, Kind::Look));

    // Clearing selection collapses Properties cleanly without exposing Look.
    window.update(Message::ClearChoice);
    assert!(window.looking.properties_auto_hidden);
    assert!(!panes::is_shown(&window.looking.panes, Kind::Properties));
    assert!(!panes::is_shown(&window.looking.panes, Kind::Look));
}

#[test]
fn zero_run_project_omits_left_standing_row_under_outline() {
    let part = fake_part("a.part", 0);
    let mut window = opened(Show::Part(part.clone()));
    window.update(Message::Checked(Arc::new(Checked {
        of: part,
        runs: Vec::new(),
        leftover: Some(bedev_verify::Leftover {
            cells: 12,
            volume: 666.5,
            deepest: None,
            places: Vec::new(),
            unprobed: 0,
        }),
        failed: None,
        fineness: None,
        air: None,
        stands: None,
        sheets: None,
    })));
    assert_eq!(window.under_outline(), vec![Under::Adding]);
}

#[test]
fn a_project_refused_for_a_run_not_reached_says_the_cores_refusal_by_the_runs_name() {
    use crate::facts::tests::{told_on_mill, MILL, UNDERSIDE};

    let project = Project::read(UNDERSIDE).unwrap();
    let machine = bedev_project::machine(MILL).unwrap();
    let why = project.reached(&machine).expect_err("a run is not reached");
    let mut window = opened(Show::Part(fake_part("a.part", 2)));
    assert_eq!(window.unreached(), None);
    window.faulted(watch::Faulted {
        why: Arc::new(LoadError::Plan(why)),
        unread: None,
        read: Some(Arc::new(Unplanned {
            text: Numbered::of(UNDERSIDE.to_string()),
            project: Arc::new(project),
            outline: told_on_mill(UNDERSIDE),
        })),
        bare: None,
    });
    assert_eq!(
        window.unreached().as_deref(),
        Some(
            "run Face Belly: setup `Top` does not reach `Belly`: the machine cannot hold the tool along its axis there"
        )
    );
    // Nothing is said to be left standing of a project that is refused.
    assert!(window.left().is_none());
    // A fault of any other kind is the file's, and said as one.
    window.faulted(unplanned_fault(
        &TEXT.replace("tool=T1, floor=Pit", "tool=T2, floor=Pit"),
    ));
    assert_eq!(window.unreached(), None);
}

#[test]
fn a_project_newly_opened_is_seen_whole_and_fit_stands_the_eye_back_the_way_it_looks() {
    let mut window = opened(Show::Part(fake_part("/work/a.part", 1)));
    let near = views::Aim {
        around: 1.1,
        above: -0.2,
        back: 0.2,
        pan: [0.4, -0.3, 0.1],
    };
    window.update(Message::View(views::Act::Moved(near)));
    assert_eq!(window.looking.aim, near);

    // Fit looks the same way from where the whole part is in view.
    window.update(Message::View(views::Act::Fit));
    let whole = views::Aim {
        back: 1.0,
        pan: [0.0; 3],
        ..near
    };
    assert_eq!(window.target_aim(), whole);
    window.glided(views::VIEW_GLIDE * 2.0);
    assert_eq!(window.looking.aim, whole);

    // Another project is not seen from where the eye was left on this
    // one, and the 3D view is told the eye was set.
    window.update(Message::View(views::Act::Moved(near)));
    let epoch = window.looking.aim_epoch;
    let other = PathBuf::from("/work/b.part");
    let part = fake_part("/work/b.part", 1);
    window.update(Message::Opened(part, other, Arc::from(Vec::new())));
    assert_eq!(window.looking.aim, views::Aim::default());
    assert_ne!(window.looking.aim_epoch, epoch);

    // The key that fits is the 3D view's.
    use iced::keyboard::{Key, Modifiers};
    let key = Key::Character("f".into());
    let fit = window.key(&key, Modifiers::empty(), false);
    assert!(matches!(fit, Some(Message::View(views::Act::Fit))));
    assert!(window.key(&key, Modifiers::empty(), true).is_none());
    assert!(matches!(
        window.key(&key, Modifiers::CTRL, false),
        Some(Message::FocusOutlineFilter)
    ));
    assert!(window.key(&key, Modifiers::ALT, false).is_none());
}

#[test]
fn an_eye_follows_a_tool_that_leaves_what_is_in_view_and_no_other() {
    let far = |aim: &views::Aim, tip: [f32; 3]| {
        let off: [f32; 3] = std::array::from_fn(|a| tip[a] - aim.pan[a]);
        off.iter().map(|c| c * c).sum::<f32>().sqrt()
    };
    // The whole part in view: a tool anywhere on a path is within reach
    // of the centre, and all but the edge of that leaves the eye alone.
    let whole = views::Aim::default();
    for tip in [[0.0; 3], [0.5, -0.5, 0.2], [0.0, views::KEPT, 0.0]] {
        assert_eq!(whole.following(tip, 0.1), whole);
    }

    // An eye that stands near sees less. A tool past that is followed:
    // where the eye looks goes toward it, a part of the way each frame,
    // until the tool is back in view, and no further.
    let mut near = views::Aim {
        back: 0.25,
        pan: [0.1, 0.0, 0.0],
        ..whole
    };
    let tip = [0.9, 0.3, -0.2];
    let mut was = far(&near, tip);
    assert!(was > views::KEPT * near.back);
    for _ in 0..600 {
        let next = near.following(tip, 1.0 / 165.0);
        // The eye neither turns nor comes nearer.
        assert_eq!(
            (next.around, next.above, next.back),
            (near.around, near.above, near.back)
        );
        let now = far(&next, tip);
        assert!(
            now <= was && now >= views::KEPT * near.back - 1e-5,
            "{now} {was}"
        );
        (near, was) = (next, now);
    }
    assert!((was - views::KEPT * near.back).abs() < 1e-3, "{was}");
    // A frame that was long in coming does not throw the eye past it.
    let jumped = views::Aim {
        pan: [0.1, 0.0, 0.0],
        ..near
    }
    .following(tip, 60.0);
    assert!(far(&jumped, tip) >= views::KEPT * near.back - 1e-5);

    // A window follows only while a run plays, and leaves alone an eye
    // that a hand has just moved.
    let mut window = opened(Show::Part(fake_part("/work/a.part", 1)));
    let set = views::Aim {
        back: 0.1,
        pan: [3.0, 0.0, 0.0],
        ..whole
    };
    window.update(Message::View(views::Act::Moved(set)));
    window.followed(10.0);
    assert_eq!(window.looking.aim, set);
}

#[test]
fn how_the_frames_come_is_hidden_and_shown_and_remembered() {
    let mut window = opened(Show::Part(fake_part("/work/a.part", 1)));
    // As a window first is, the strip says it.
    assert!(!window.looking.frames_hidden && window.strip().is_some());
    window.update(Message::ToggleFrames);
    assert!(window.looking.frames_hidden);
    let written = window.take_remembered().expect("it is to be remembered");
    assert!(written.contains("hidden frames"), "{written}");
    // Hidden, with nothing else to say there is no strip, and what else
    // it says it still says.
    assert!(window.strip().is_none());
    window.project.wrote = vec![PathBuf::from("/work/a.Top.nc")];
    assert!(window.strip().is_some());
    window.update(Message::ToggleFrames);
    assert!(!window.looking.frames_hidden);
    assert!(!window.take_remembered().unwrap().contains("frames"));
    // A window opens as it is remembered.
    let (remembered, _) = remembered::read("hidden frames\n");
    let hidden = Window::new(Show::Part(fake_part("/work/a.part", 1)), remembered);
    assert!(hidden.looking.frames_hidden);
}

#[test]
fn a_file_held_over_the_window_is_said_and_one_dropped_is_asked_for() {
    let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    assert!(!window.looking.hovering);
    window.update(Message::Hovering(true));
    assert!(window.looking.hovering);
    window.update(Message::Hovering(false));
    let dropped = file::Want::Dropped(PathBuf::from("/work/a.step"));
    window.update(Message::File(dropped.clone()));
    assert_eq!(window.take_want(), Some(dropped));
    // Another dropped with it is not taken in while the first is.
    let other = file::Want::Dropped(PathBuf::from("/work/b.step"));
    window.update(Message::File(other));
    assert_eq!(window.take_want(), None);
}

#[test]
fn when_a_project_was_opened_is_remembered_with_it() {
    let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
    let said: Arc<[String]> = Arc::new([]);
    let path = PathBuf::from("/work/b.part");
    let before = remembered::now();
    window.update(Message::Opened(
        fake_part("/work/b.part", 1),
        path.clone(),
        said,
    ));
    let [(of, at)] = &window.looking.last_opened.clone()[..] else {
        panic!("{:?}", window.looking.last_opened);
    };
    assert!(*of == path && *at >= before);
    let text = window.take_remembered().unwrap();
    assert!(
        text.contains(&format!("opened {at} /work/b.part\n")),
        "{text}"
    );
}
