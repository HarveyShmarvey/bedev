use std::path::PathBuf;

use bedev_project::{Fault, ProjectError};
use iced::keyboard::key::Named;

use super::*;
use crate::lines::Numbered;
use crate::part::{Part, Stage};
use crate::program::NoProgram;
use crate::remembered::Remembered;
use crate::scene::Shapes;
use crate::watch::LoadError;
use crate::words;
use crate::{write, Show};

const HEAD: &str = "units mm\r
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
curve Inner Loop(frame=Floor
    15 15
    45 15
    45 45
    15 45
)
surface Pit Region(loop=Inner)
";

const SKIM: &str = "run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

const CLEAR: &str =
    "run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb, entry=plunge, stepdown=5,\r
           feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

const AGAIN: &str = "run Face(setup=Top, tool=T1, on=Deck, stepover=5.0, stepdown=5,
         feed=700, plunge=300, lift=5, spindle=3000, coolant=on)
";

/// The statement of the first run in a text that begins with [`HEAD`].
const FIRST_RUN: usize = 10;

/// A part as a text that reads would show, with nothing planned.
fn part_of(text: &str) -> Arc<Part> {
    let project = Project::read(text).expect("the text reads");
    let stages: Vec<Stage> = (0..=project.runs.len())
        .map(|at| Stage {
            label: format!("stage {at}"),
            ..Stage::default()
        })
        .collect();
    Arc::new(Part {
        name: "a.part".to_string(),
        text: Numbered::of(text.to_string()),
        project: Arc::new(project.clone()),
        program: Err(NoProgram::Machine),
        machine: None,
        shapes: Arc::new(Shapes(Vec::new())),
        outline: outline::entries(&project, &stages),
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
        drawing: crate::drawing::Drawing::default(),
        normals: vec![None; project.statements.len()],
    })
}

/// A window on a project's file in a directory of the test's own.
pub(crate) struct Bench {
    dir: PathBuf,
    path: PathBuf,
    pub window: Window,
}

impl Bench {
    pub fn open(name: &str, text: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("bedev-edit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.part");
        std::fs::write(&path, text).unwrap();
        Self {
            dir,
            path,
            window: Window::new(Show::Part(part_of(text)), Remembered::default()),
        }
    }

    /// A window like [`Bench::open`]'s, whose statements are told what
    /// is known of them on a machine of three slides, whose file stands
    /// beside the project's as `mill.machine`.
    pub fn on_mill(name: &str, text: &str) -> Self {
        let mut bench = Self::open(name, text);
        let machine = bench.dir.join("mill.machine");
        std::fs::write(machine, crate::facts::tests::MILL).unwrap();
        let mut part = Arc::try_unwrap(part_of(text)).expect("the part is held once");
        part.outline = crate::facts::tests::told_on_mill(text);
        bench.window = Window::new(Show::Part(Arc::new(part)), Remembered::default());
        bench
    }

    fn act(&mut self, act: Act) {
        self.window.update(Message::Edit(act));
    }

    /// Tries the job the window asked for, if it asked for one, and tells
    /// the window what came of it.
    pub fn work(&mut self) -> bool {
        let Some(job) = self.window.take_job() else {
            return false;
        };
        let done = write::run(&self.path, job);
        self.window.done(&done);
        true
    }

    pub fn disk(&self) -> String {
        String::from_utf8(std::fs::read(&self.path).unwrap()).unwrap()
    }

    /// Shows the window what the file holds, as the watcher would.
    pub fn reload(&mut self) {
        self.window.update(Message::Reloaded(part_of(&self.disk())));
    }

    /// Types a statement whole and asks for it to be put in.
    fn whole(&mut self, typed: &str) {
        let whole = adding::Part::Whole;
        for act in [
            adding::Act::Open,
            adding::Act::Typed(whole, typed.to_string()),
            adding::Act::Enter(whole),
        ] {
            self.window.update(Message::Add(act));
        }
    }

    /// Types `value` over a field of the chosen statement and commits it.
    fn set(&mut self, field: &str, value: &str) {
        self.act(Act::Open(Spot::Field(field.to_string())));
        self.act(Act::Typed(value.to_string()));
        self.act(Act::Commit);
    }

    fn typed(&self) -> Option<(&str, Option<&str>)> {
        let editing = self.window.project.edits.editing.as_ref()?;
        Some((editing.typed.as_str(), editing.refused.as_deref()))
    }

    pub fn label(&self) -> Option<&str> {
        self.window.entry()?.label.as_deref()
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn two() -> String {
    [HEAD, SKIM, CLEAR].concat()
}

fn three() -> String {
    [HEAD, SKIM, CLEAR, AGAIN].concat()
}

#[test]
fn a_value_committed_is_written_over_its_own_bytes_and_shows_once_read_again() {
    let mut bench = Bench::open("commit", &two());
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 1));

    // Typing begins from the value as it is written.
    bench.act(Act::Open(Spot::Field("stepover".to_string())));
    assert_eq!(bench.typed(), Some(("4.0", None)));
    bench.act(Act::Typed("3.25".to_string()));
    // Nothing is written until the value is committed.
    assert!(!bench.work());
    bench.act(Act::Commit);
    assert!(bench.work());

    let wrote = [HEAD, SKIM, &CLEAR.replace("stepover=4.0", "stepover=3.25")].concat();
    assert_eq!(bench.disk(), wrote);
    assert_eq!(bench.typed(), None);

    // The window shows the value only once the file is read again.
    let stepover = |bench: &Bench| {
        let entry = bench.window.entry().unwrap();
        Spot::Field("stepover".to_string())
            .written(entry)
            .map(str::to_string)
    };
    assert_eq!(stepover(&bench).as_deref(), Some("4.0"));
    bench.reload();
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 1));
    assert_eq!(stepover(&bench).as_deref(), Some("3.25"));
}

#[test]
fn a_value_committed_as_it_stands_writes_nothing() {
    let mut bench = Bench::open("same", &two());
    bench.set("stepover", "4.0");
    assert_eq!(bench.typed(), None);
    assert!(!bench.work());
    bench.act(Act::Undo);
    assert_eq!(bench.window.project.edits.said, None);
    assert_eq!(
        bench.window.project.edits.notice.as_deref(),
        Some("nothing to undo")
    );
}

#[test]
fn a_value_refused_says_why_beside_it_and_writes_nothing() {
    let mut bench = Bench::open("refused", &two());

    // A value that does not read is refused in the words of the text.
    bench.set("stepover", "oops");
    assert!(bench.work());
    let spot = bedev_project::Spot::Field("stepover");
    let why = bedev_project::set(&two(), FIRST_RUN + 1, spot, "oops").unwrap_err();
    // Under the value it is said of the run, and not of its line.
    let why = why.to_string();
    let (line, why) = why.split_once(": ").unwrap();
    assert!(line.starts_with("line "), "{line}");
    let said = format!("run stage 2: {why}");
    assert_eq!(bench.typed(), Some(("oops", Some(said.as_str()))));
    assert_eq!(bench.disk(), two());

    // Typing on takes the refusal away and keeps what is typed.
    bench.act(Act::Typed("4, x=1".to_string()));
    assert_eq!(bench.typed(), Some(("4, x=1", None)));
    bench.act(Act::Commit);
    assert!(bench.work());
    assert_eq!(
        bench.typed(),
        Some(("4, x=1", Some("that is not written as one value")))
    );
    assert_eq!(bench.disk(), two());

    // Nothing refused can be gone back from.
    bench.act(Act::Abandon);
    assert_eq!(bench.typed(), None);
    bench.act(Act::Undo);
    assert!(!bench.work());
}

#[test]
fn a_file_changed_since_it_was_read_is_not_written() {
    let mut bench = Bench::open("stale", &two());
    let outside = two().replace("dia=10.0", "dia=12.0");
    std::fs::write(&bench.path, &outside).unwrap();

    bench.set("stepover", "3.0");
    assert!(bench.work());
    assert_eq!(
        bench.typed(),
        Some(("3.0", Some("the file has changed since it was read")))
    );
    assert_eq!(bench.disk(), outside);

    // Once the file has been read again the same value is written.
    bench.reload();
    assert_eq!(bench.typed().map(|(typed, _)| typed), Some("3.0"));
    bench.act(Act::Commit);
    assert!(bench.work());
    assert_eq!(
        bench.disk(),
        outside.replace("stepover=4.0", "stepover=3.0")
    );
    assert_eq!(bench.typed(), None);
}

#[test]
fn a_run_moved_changes_places_in_the_file_and_stays_chosen() {
    let mut bench = Bench::open("move", &three());
    bench.window.update(Message::Choose(FIRST_RUN));
    assert_eq!(bench.label(), Some("stage 1"));

    // The first run has nowhere to go up to.
    bench.act(Act::Move { down: false });
    assert!(!bench.work());

    // Down one: its lines stand under the second run's, line ends and all.
    bench.act(Act::Move { down: true });
    assert!(bench.work());
    assert_eq!(bench.disk(), [HEAD, CLEAR, SKIM, AGAIN].concat());
    bench.reload();
    assert_eq!(
        (bench.window.looking.chosen, bench.window.looking.stage),
        (Some(FIRST_RUN + 1), 2)
    );

    // Down again, to the end of the text, and no further.
    bench.act(Act::Move { down: true });
    assert!(bench.work());
    assert_eq!(bench.disk(), [HEAD, CLEAR, AGAIN, SKIM].concat());
    bench.reload();
    assert_eq!(
        (bench.window.looking.chosen, bench.window.looking.stage),
        (Some(FIRST_RUN + 2), 3)
    );
    bench.act(Act::Move { down: true });
    assert!(!bench.work());

    // A tool with no other to pass stays, and a frame is in no order a
    // person puts statements in.
    for lone in [2, 4] {
        bench.window.update(Message::Choose(lone));
        bench.act(Act::Move { down: true });
        bench.act(Act::Move { down: false });
        assert!(!bench.work());
    }
}

#[test]
fn a_setup_moved_changes_places_among_the_setups_and_stays_chosen() {
    const BACK: &str = "setup Back(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)\n";
    let text = [HEAD, BACK, SKIM].concat();
    let mut bench = Bench::open("setup", &text);
    // It stands where the first run stands under the head alone.
    let back = FIRST_RUN;
    bench.window.update(Message::Choose(back));
    assert_eq!(
        bench.window.entry().map(|e| e.placed.line),
        Some(Line::Setup)
    );

    // Up one: it stands over the setup it passes, which is no neighbour of
    // it in the text.
    bench.act(Act::Move { down: false });
    assert!(bench.work());
    let top = "setup Top(";
    let moved = [&HEAD.replace(top, &format!("{BACK}{top}")), SKIM].concat();
    assert_eq!(bench.disk(), moved);
    bench.reload();
    let chosen = bench.window.entry().and_then(|e| e.placed.name.clone());
    assert_eq!(chosen.as_deref(), Some("Back"));
    assert_eq!(bench.window.looking.chosen, Some(3));

    // It is the first setup now, and goes no higher.
    bench.act(Act::Move { down: false });
    assert!(!bench.work());

    // Undone, it stands where it stood, and is chosen there.
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), text);
    bench.reload();
    assert_eq!(bench.window.looking.chosen, Some(back));
}

#[test]
fn a_run_moved_twice_before_the_file_is_read_again_is_the_one_chosen() {
    let mut bench = Bench::open("twice", &three());
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 2));

    bench.act(Act::Move { down: false });
    // A second move asked for while the first is being made is dropped.
    bench.act(Act::Move { down: false });
    assert!(bench.work());
    assert!(!bench.work());
    assert_eq!(bench.disk(), [HEAD, SKIM, AGAIN, CLEAR].concat());

    // The next is made to the text the window wrote, not the one it shows.
    bench.act(Act::Move { down: false });
    assert!(bench.work());
    assert_eq!(bench.disk(), [HEAD, AGAIN, SKIM, CLEAR].concat());
    bench.act(Act::Move { down: false });
    assert!(!bench.work());

    bench.reload();
    assert_eq!(
        (bench.window.looking.chosen, bench.window.looking.stage),
        (Some(FIRST_RUN), 1)
    );
    assert_eq!(bench.window.project.edits.undo.len(), 2);
}

#[test]
fn undo_puts_back_what_the_window_wrote_over_and_redo_what_undo_did() {
    let mut bench = Bench::open("undo", &three());
    let first = three();
    bench.set("stepover", "4.5");
    assert!(bench.work());
    bench.reload();
    let second = bench.disk();
    assert_ne!(first, second);
    bench.act(Act::Move { down: false });
    assert!(bench.work());
    bench.reload();
    let third = bench.disk();
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 1));

    // Back over the move: the run is chosen where it stood before.
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), second);
    bench.reload();
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 2));

    // Back over the value: the bytes the window was opened on.
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk().as_bytes(), first.as_bytes());
    bench.reload();
    bench.act(Act::Undo);
    assert!(!bench.work());
    assert_eq!(bench.window.project.edits.said, None);
    assert_eq!(
        bench.window.project.edits.notice.as_deref(),
        Some("nothing to undo")
    );

    // Forward over both, the run chosen where the move put it.
    bench.act(Act::Redo);
    assert!(bench.work());
    assert_eq!(bench.disk(), second);
    assert_eq!(bench.window.project.edits.notice, None);
    bench.reload();
    bench.act(Act::Redo);
    assert!(bench.work());
    assert_eq!(bench.disk(), third);
    bench.reload();
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 1));
    bench.act(Act::Redo);
    assert!(!bench.work());
    assert_eq!(bench.window.project.edits.said, None);
    assert_eq!(
        bench.window.project.edits.notice.as_deref(),
        Some("nothing to redo")
    );

    // A new change after an undo leaves nothing to redo.
    bench.act(Act::Undo);
    assert!(bench.work());
    bench.reload();
    bench.set("feed", "650");
    assert!(bench.work());
    bench.reload();
    bench.act(Act::Redo);
    assert!(!bench.work());
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), second);
}

#[test]
fn undo_is_refused_when_the_file_is_not_what_the_window_wrote() {
    let mut bench = Bench::open("outside", &two());
    bench.set("stepover", "4.5");
    assert!(bench.work());
    bench.reload();

    let outside = bench.disk().replace("dia=10.0", "dia=12.0");
    std::fs::write(&bench.path, &outside).unwrap();
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(
        bench.window.project.edits.said.as_deref(),
        Some("the file has changed since it was read")
    );
    assert_eq!(bench.disk(), outside);

    // A text that came from outside is not the window's to go back from.
    bench.reload();
    bench.act(Act::Undo);
    assert!(!bench.work());
    assert_eq!(bench.disk(), outside);
}

#[test]
fn a_text_that_reads_and_is_not_planned_shows_its_statements_to_be_changed() {
    let mut bench = Bench::open("unplanned", &two());
    // A tool too wide for the pocket is found by planning alone, so it is
    // written.
    let (tool, pocket) = (2, FIRST_RUN + 1);
    bench.window.update(Message::Choose(tool));
    bench.set("dia", "70");
    assert!(bench.work());
    let wide = bench.disk();
    assert_ne!(wide, two());
    bench.window.update(Message::Choose(pocket));

    // The watcher reads the text and cannot plan it.
    let planned = match &bench.window.project.show {
        Show::Part(part) => part.clone(),
        Show::Solids(_) => unreachable!(),
    };
    let unplanned = Arc::new(Unplanned::of(&wide).unwrap());
    bench.window.update(Message::Unplanned(unplanned));
    assert!(matches!(&bench.window.project.show, Show::Part(part) if Arc::ptr_eq(part, &planned)));
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 1));
    assert_eq!(bench.label(), Some("Pocket Pit"));
    assert_eq!(bench.window.held(), Some(wide.as_str()));
    // The program and the stages are the last planned project's.
    assert_eq!(
        (bench.window.lit_program(), bench.window.looking.stage),
        (None, 2)
    );
    // What was drawn of the same statement is still looked at.
    bench.window.update(Message::Choose(1));
    assert_eq!(bench.window.looking.stage, 0);
    bench.window.update(Message::Choose(FIRST_RUN + 1));

    // The value is changed again from what the new text says.
    bench.window.update(Message::Choose(tool));
    bench.act(Act::Open(Spot::Field("dia".to_string())));
    assert_eq!(bench.typed(), Some(("70", None)));
    bench.act(Act::Typed("8".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    assert_eq!(bench.disk(), wide.replace("dia=70", "dia=8"));
    bench.reload();
    assert!(bench.window.project.unplanned.is_none());
    bench.window.update(Message::Choose(pocket));
    assert_eq!(bench.label(), Some("stage 2"));

    // Both changes are gone back from, through the text never planned.
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), wide);
    bench
        .window
        .update(Message::Unplanned(Arc::new(Unplanned::of(&wide).unwrap())));
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), two());
}

#[test]
fn a_text_that_does_not_read_shows_the_last_planned_statements_again() {
    let mut bench = Bench::open("unread", &three());
    bench.set("stepover", "3.5");
    assert!(bench.work());
    // Unplanned, the text has its first run moved to the end.
    let moved = [HEAD, CLEAR, AGAIN, SKIM].concat();
    bench.window.update(Message::Choose(FIRST_RUN));
    bench
        .window
        .update(Message::Unplanned(Arc::new(Unplanned::of(&moved).unwrap())));
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN));
    assert_eq!(bench.label(), Some("Pocket Pit"));

    bench.window.update(Message::Choose(1));
    bench
        .window
        .update(Message::Fault(Arc::new(LoadError::Project(ProjectError {
            line: 1,
            fault: Fault::Missing("lift"),
        }))));
    assert!(bench.window.project.unplanned.is_none());
    assert_eq!(bench.window.looking.chosen, Some(1));
    assert_eq!(bench.window.held(), Some(three().as_str()));
    // Nothing the window wrote is gone back to over a text from outside.
    bench.act(Act::Undo);
    assert!(!bench.work());
}

#[test]
fn choosing_another_statement_abandons_what_is_typed() {
    let mut bench = Bench::open("choose", &two());
    bench.act(Act::Open(Spot::Field("feed".to_string())));
    bench.act(Act::Typed("1".to_string()));
    bench.window.update(Message::Choose(2));
    assert_eq!(bench.typed(), None);

    // A spot the chosen statement does not have is not typed over.
    bench.act(Act::Open(Spot::Field("feed".to_string())));
    assert_eq!(bench.typed(), None);
    bench.act(Act::Open(Spot::Kind));
    assert_eq!(bench.typed(), Some(("Endmill", None)));
    bench.act(Act::Abandon);
    bench.window.update(Message::Choose(5));
    bench.act(Act::Open(Spot::Row(2)));
    assert_eq!(bench.typed(), Some(("60 60", None)));
    bench.act(Act::Abandon);
    bench.window.update(Message::Choose(0));
    bench.act(Act::Open(Spot::Value));
    assert_eq!(bench.typed(), Some(("mm", None)));
}

/// A widget that takes the keyboard, as an operation sees it.
struct Keyed(bool);

impl Focusable for Keyed {
    fn is_focused(&self) -> bool {
        self.0
    }

    fn focus(&mut self) {
        self.0 = true;
    }

    fn unfocus(&mut self) {
        self.0 = false;
    }
}

#[test]
fn the_value_typed_is_given_the_keyboard_once_and_abandoned_when_it_loses_it() {
    let mut bench = Bench::open("focus", &two());
    // What the first frame brings into sight is not looked at here.
    bench.window.operations();
    assert!(bench.window.operations().is_empty());

    bench.act(Act::Open(Spot::Field("feed".to_string())));
    let (mut value, mut other) = (Keyed(false), Keyed(true));
    let frame = |bench: &mut Bench, value: &mut Keyed, other: &mut Keyed| {
        let mut operations = bench.window.operations();
        for operation in &mut operations {
            operation.focusable(Some(&input()), Rectangle::default(), value);
            operation.focusable(None, Rectangle::default(), other);
        }
        operations.len()
    };
    // The first frame gives it the keyboard and takes it from any other.
    assert_eq!(frame(&mut bench, &mut value, &mut other), 1);
    assert!(value.0 && !other.0);
    // Later frames only look: another widget may take the keyboard.
    other.0 = true;
    assert_eq!(frame(&mut bench, &mut value, &mut other), 1);
    assert!(value.0 && other.0);
    assert!(bench.typed().is_some());

    // A frame after the value is seen without the keyboard, it is dropped.
    value.0 = false;
    assert_eq!(frame(&mut bench, &mut value, &mut other), 1);
    assert!(bench.typed().is_some());
    assert_eq!(frame(&mut bench, &mut value, &mut other), 0);
    assert_eq!(bench.typed(), None);
}

#[test]
fn keys_say_what_the_window_is_to_do() {
    let mut bench = Bench::open("keys", &three());
    let said = |bench: &Bench, key: Key, modifiers: Modifiers, captured: bool| {
        bench
            .window
            .key(&key, modifiers, captured)
            .map(|message| format!("{message:?}"))
    };
    let named = |bench: &Bench, key: Named, modifiers: Modifiers| {
        said(bench, Key::Named(key), modifiers, false)
    };
    let letter = |bench: &Bench, letter: &str, modifiers: Modifiers| {
        said(bench, Key::Character(letter.into()), modifiers, false)
    };
    let edit = |act: Act| Some(format!("{:?}", Message::Edit(act)));
    let choose = |at: usize| Some(format!("{:?}", Message::Choose(at)));
    let none = Modifiers::empty();

    assert_eq!(letter(&bench, "z", Modifiers::COMMAND), edit(Act::Undo));
    assert_eq!(letter(&bench, "y", Modifiers::COMMAND), edit(Act::Redo));
    assert_eq!(
        letter(&bench, "Z", Modifiers::COMMAND | Modifiers::SHIFT),
        edit(Act::Redo)
    );
    assert_eq!(letter(&bench, "z", none), None);
    assert_eq!(
        named(&bench, Named::ArrowUp, Modifiers::ALT),
        edit(Act::Move { down: false })
    );
    assert_eq!(
        named(&bench, Named::ArrowDown, Modifiers::ALT),
        edit(Act::Move { down: true })
    );
    // The arrows alone walk the visible outline order.
    assert_eq!(named(&bench, Named::ArrowUp, none), choose(FIRST_RUN + 1));
    assert_eq!(named(&bench, Named::ArrowDown, none), None);
    bench.window.update(Message::Choose(FIRST_RUN + 1));
    assert_eq!(named(&bench, Named::ArrowDown, none), choose(FIRST_RUN + 2));
    bench.window.update(Message::Choose(FIRST_RUN + 2));
    // Escape clears the active choice, and does nothing once nothing is chosen.
    assert_eq!(
        named(&bench, Named::Escape, none),
        Some(format!("{:?}", Message::ClearChoice))
    );
    bench.window.update(Message::ClearChoice);
    assert_eq!(named(&bench, Named::Escape, none), None);
    bench.window.update(Message::Choose(FIRST_RUN + 2));
    // A key a widget took is not the window's.
    let taken = said(&bench, Key::Character("z".into()), Modifiers::COMMAND, true);
    assert_eq!(taken, None);

    // While a value is typed the keys are its own, but for the one that
    // abandons it, whether or not the value took it.
    bench.act(Act::Open(Spot::Field("feed".to_string())));
    assert_eq!(letter(&bench, "z", Modifiers::COMMAND), None);
    assert_eq!(named(&bench, Named::ArrowUp, Modifiers::ALT), None);
    assert_eq!(named(&bench, Named::ArrowDown, none), None);
    assert_eq!(named(&bench, Named::Escape, none), edit(Act::Abandon));
    let taken = said(&bench, Key::Named(Named::Escape), none, true);
    assert_eq!(taken, edit(Act::Abandon));
}

/// The statements of [`HEAD`] the tests put things into and take them out
/// of.
const TOOL: usize = 2;
const OUTER: usize = 5;

/// What the chosen statement's fields are called, in the order written.
fn fields(bench: &Bench) -> Vec<&str> {
    let placed = &bench.window.entry().unwrap().placed;
    placed.fields.iter().map(|f| f.name.as_str()).collect()
}

#[test]
fn a_field_is_put_in_as_it_is_typed_and_taken_out_again() {
    let mut bench = Bench::open("field", &two());
    bench.window.update(Message::Choose(TOOL));

    // What is new is typed from nothing, and nothing typed is nothing new.
    bench.act(Act::Open(Spot::NewField));
    assert_eq!(bench.typed(), Some(("", None)));
    bench.act(Act::Commit);
    assert_eq!(bench.typed(), None);
    assert!(!bench.work());

    bench.act(Act::Open(Spot::NewField));
    bench.act(Act::Typed(" flute_len = 6".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    let put = bedev_project::insert_field(&two(), TOOL, "flute_len", "6").unwrap();
    assert_eq!(bench.disk(), put);
    assert_eq!(bench.typed(), None);
    bench.reload();
    assert_eq!(bench.window.looking.chosen, Some(TOOL));
    assert_eq!(fields(&bench), ["dia", "flute_len"]);

    bench.act(Act::RemoveField("flute_len".to_string()));
    assert!(bench.work());
    let taken = bedev_project::remove_field(&put, TOOL, "flute_len").unwrap();
    assert_eq!(bench.disk(), taken);
    bench.reload();
    assert_eq!(fields(&bench), ["dia"]);

    // Each is one step to go back from.
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), put);
    bench.reload();
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), two());
}

#[test]
fn a_field_refused_says_why_where_it_was_asked_for_and_writes_nothing() {
    let mut bench = Bench::open("field-refused", &two());
    bench.window.update(Message::Choose(TOOL));

    // A field with no `=` is not asked of the text at all.
    bench.act(Act::Open(Spot::NewField));
    bench.act(Act::Typed("flute_len 6".to_string()));
    bench.act(Act::Commit);
    assert_eq!(
        bench.typed(),
        Some(("flute_len 6", Some(words::edit::NO_EQUALS)))
    );
    assert!(!bench.work());

    // One the text does not take is refused in the text's words.
    bench.act(Act::Typed("nonsense=6".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    let why = bedev_project::insert_field(&two(), TOOL, "nonsense", "6").unwrap_err();
    // It is said of the tool, and not of its line.
    let why = why.to_string();
    let (_, why) = why.split_once(": ").unwrap();
    let said = format!("tool T1: {why}");
    assert_eq!(bench.typed(), Some(("nonsense=6", Some(said.as_str()))));
    assert_eq!(bench.disk(), two());
    bench.act(Act::Abandon);

    // A field the statement cannot lose is kept, and why is said on it.
    bench.act(Act::RemoveField("dia".to_string()));
    assert!(bench.work());
    let why = bedev_project::remove_field(&two(), TOOL, "dia").unwrap_err();
    assert_eq!(
        bench.window.project.edits.kept,
        Some((Spot::Field("dia".to_string()), why.to_string()))
    );
    assert_eq!(bench.window.project.edits.said, None);
    assert_eq!(bench.disk(), two());

    // Asking for something else takes what was said away.
    bench.act(Act::Open(Spot::NewField));
    assert_eq!(bench.window.project.edits.kept, None);
}

#[test]
fn a_curve_put_in_with_no_rows_is_given_its_first() {
    let mut bench = Bench::open("first-row", &two());
    bench.window.update(Message::Choose(OUTER));
    assert!(!bench.window.entry().unwrap().lacks_rows());
    let mut put = |spot: Option<Spot>, typed: &str| {
        match spot {
            Some(spot) => {
                bench.act(Act::Open(spot));
                bench.act(Act::Typed(typed.to_string()));
                bench.act(Act::Commit);
            }
            None => bench.whole(typed),
        }
        assert!(bench.work());
        bench.reload();
        let entry = bench.window.entry().unwrap();
        (entry.lacks_rows(), entry.placed.rows.len())
    };
    // One drawn by its fields has what it draws already.
    let circle = "curve Ring Circle(frame=Skim, centre=9 9, dia=4)";
    assert_eq!(put(None, circle), (false, 0));
    let bare = "curve Bare Loop(frame=Skim)";
    assert_eq!(put(None, bare), (true, 0));
    assert_eq!(put(Some(Spot::NewRow(0)), "1 2"), (false, 1));
    assert_eq!(put(Some(Spot::NewRow(1)), "9 2"), (false, 2));
}

#[test]
fn a_row_is_put_in_under_another_and_taken_out_again() {
    let mut bench = Bench::open("row", &two());
    bench.window.update(Message::Choose(OUTER));
    let rows = |bench: &Bench| bench.window.entry().unwrap().placed.rows.len();
    assert_eq!(rows(&bench), 4);

    bench.act(Act::Open(Spot::NewRow(2)));
    bench.act(Act::Typed("60 30".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    let put = bedev_project::insert_row(&two(), OUTER, 2, "60 30").unwrap();
    assert_eq!(bench.disk(), put);
    bench.reload();
    assert_eq!(rows(&bench), 5);
    bench.act(Act::Open(Spot::Row(2)));
    assert_eq!(bench.typed(), Some(("60 30", None)));
    bench.act(Act::Abandon);

    bench.act(Act::RemoveRow(2));
    assert!(bench.work());
    assert_eq!(
        bench.disk(),
        bedev_project::remove_row(&put, OUTER, 2).unwrap()
    );
    bench.reload();
    assert_eq!(rows(&bench), 4);

    // A row that is not there is not taken out, and that is said on it.
    bench.act(Act::RemoveRow(9));
    assert!(bench.work());
    let (spot, _) = bench.window.project.edits.kept.clone().unwrap();
    assert_eq!(spot, Spot::Row(9));

    // A statement with no bracket has nothing put into it.
    bench.window.update(Message::Choose(0));
    bench.act(Act::Open(Spot::NewField));
    bench.act(Act::Typed("a=1".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    assert_eq!(
        bench.typed(),
        Some(("a=1", Some("the statement has no bracket")))
    );
}

/// A run written on one line, as it is typed.
const TYPED: &str = "run Face(setup=Top, tool=T1, on=Deck, stepover=5.0, stepdown=5, \
                     feed=700, plunge=300, lift=5, spindle=3000, coolant=on)";

#[test]
fn a_statement_typed_is_put_in_under_the_chosen_one_and_chosen() {
    let mut bench = Bench::open("statement", &two());
    bench.window.update(Message::Choose(FIRST_RUN));

    bench.whole(TYPED);
    assert!(bench.work());
    let put = bedev_project::insert_after(&two(), FIRST_RUN, TYPED).unwrap();
    assert_eq!(bench.disk(), put);
    assert!(bench.window.project.adding.is_none());
    bench.reload();
    assert_eq!(
        (bench.window.looking.chosen, bench.window.looking.stage),
        (Some(FIRST_RUN + 1), 2)
    );

    // With nothing chosen it is put in at the text's end.
    bench.window.looking.chosen = None;
    bench.whole(TYPED);
    assert!(bench.work());
    assert_eq!(
        bench.disk(),
        bedev_project::insert_after(&put, FIRST_RUN + 2, TYPED).unwrap()
    );
    bench.reload();
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 3));

    // What does not read as a statement stays typed, with why.
    let held = bench.disk();
    bench.whole("run Nothing(");
    assert!(bench.work());
    assert!(bench.window.project.adding.is_some());
    assert_eq!(
        (bench.disk(), bench.window.project.edits.said.clone()),
        (held, None)
    );
}

#[test]
fn a_statement_is_taken_out_and_the_one_in_its_place_is_chosen() {
    let mut bench = Bench::open("remove", &three());
    bench.window.update(Message::Choose(FIRST_RUN));

    bench.act(Act::Remove);
    assert!(bench.work());
    assert_eq!(bench.disk(), [HEAD, CLEAR, AGAIN].concat());
    bench.reload();
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN));

    // Where the last is taken out, the one before it is.
    bench.window.update(Message::Choose(FIRST_RUN + 1));
    bench.act(Act::Remove);
    assert!(bench.work());
    assert_eq!(bench.disk(), [HEAD, CLEAR].concat());
    bench.reload();
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN));

    // One that others name is not taken out, and why is said.
    bench.window.update(Message::Choose(TOOL));
    bench.act(Act::Remove);
    assert!(bench.work());
    let why = bedev_project::remove_statement(&[HEAD, CLEAR].concat(), TOOL).unwrap_err();
    assert_eq!(bench.window.project.edits.said, Some(why.to_string()));
    assert_eq!(bench.disk(), [HEAD, CLEAR].concat());

    // Taking out is gone back from.
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), [HEAD, CLEAR, AGAIN].concat());
}

#[test]
fn a_setup_is_taken_out_with_the_fixtures_that_name_it() {
    const SPARE: &str = "setup Spare(offset=G55, sits=0 0 0)
fixture Jaw Box(setup=Spare, w=10, l=10, h=10, x=-40, y=0, z=0)
";
    let text = [two().as_str(), SPARE].concat();
    let mut bench = Bench::open("setup-out", &text);
    let spare = FIRST_RUN + 2;
    // It goes as the core takes a setup out, its fixture with it, in
    // one change.
    bench.window.update(Message::Choose(spare));
    bench.act(Act::Remove);
    assert!(bench.work());
    assert_eq!(bench.window.project.edits.said, None);
    assert_eq!(bench.disk(), two());
    assert_eq!(
        bedev_project::remove_setup(&text, spare).as_deref(),
        Ok(two().as_str())
    );
    // And one step back puts both in again.
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), text);

    // A setup a run is cut in stays, and why is what the core says.
    bench.reload();
    bench.window.update(Message::Choose(SETUP));
    bench.act(Act::Remove);
    assert!(bench.work());
    let why = bedev_project::remove_setup(&text, SETUP).unwrap_err();
    assert_eq!(bench.window.project.edits.said, Some(why.to_string()));
    assert_eq!(bench.disk(), text);
}

#[test]
fn a_statement_is_written_again_under_itself_and_the_new_one_chosen() {
    let mut bench = Bench::open("duplicate", &two());
    bench.window.update(Message::Choose(FIRST_RUN + 1));
    bench.act(Act::Duplicate);
    assert!(bench.work());
    bench.reload();
    assert_eq!(
        (bench.window.looking.chosen, bench.window.looking.stage),
        (Some(FIRST_RUN + 2), 3)
    );
    // Both say the same, field for field, and the text before is as it
    // was.
    let project = Project::read(&bench.disk()).unwrap();
    let said = |at: usize| {
        let placed = &project.statements[at];
        let fields = placed.fields.iter();
        fields
            .map(|f| (f.name.clone(), f.value.text.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(said(FIRST_RUN + 1), said(FIRST_RUN + 2));
    assert!(bench.disk().starts_with(&two()));
}

#[test]
fn a_job_the_window_did_not_ask_for_is_nothing_to_it() {
    let mut bench = Bench::open("stray", &two());
    let job = Job {
        base: two(),
        change: Change::Remove {
            statement: FIRST_RUN,
        },
    };
    let done = Done {
        job,
        wrote: Ok([HEAD, CLEAR].concat()),
    };
    bench.window.done(&done);
    bench.act(Act::Undo);
    assert!(!bench.work());
    assert_eq!(bench.window.project.edits.said, None);
    assert_eq!(
        bench.window.project.edits.notice.as_deref(),
        Some("nothing to undo")
    );
}

#[test]
fn something_is_typed_in_when_a_widget_has_the_keyboard() {
    struct Entry(bool);
    impl Focusable for Entry {
        fn is_focused(&self) -> bool {
            self.0
        }
        fn focus(&mut self) {
            self.0 = true;
        }
        fn unfocus(&mut self) {
            self.0 = false;
        }
    }
    let asked = |entries: &mut [Entry]| {
        let mut typing = Typing::default();
        for entry in entries {
            typing.focusable(None, Rectangle::default(), entry);
        }
        typing.any
    };
    assert!(!asked(&mut []));
    assert!(!asked(&mut [Entry(false), Entry(false)]));
    // Whichever has it, and whether it goes by a name or not.
    assert!(asked(&mut [Entry(false), Entry(true)]));
    assert!(asked(&mut [Entry(true), Entry(false)]));
}

/// The fault of a line that does not read.
fn unread_fault(line: usize) -> Arc<LoadError> {
    Arc::new(LoadError::Project(ProjectError {
        line,
        fault: Fault::Missing("lift"),
    }))
}

#[test]
fn what_is_not_what_the_file_holds_says_so() {
    use crate::panes::Kind;
    use crate::watch::Faulted;
    const ALL: [Kind; 8] = Kind::ALL;
    let stale = |bench: &Bench| -> Vec<Kind> {
        let said = |kind: &Kind| bench.window.stale(*kind).is_some();
        ALL.into_iter().filter(said).collect()
    };
    let mut bench = Bench::open("notes", &three());
    assert_eq!(stale(&bench), []);

    // A text that reads and is not planned: its statements and its text
    // are the file's, and what was planned is of the text before.
    let moved = [HEAD, CLEAR, AGAIN, SKIM].concat();
    bench.window.faulted(Faulted {
        why: Arc::new(LoadError::File(std::io::ErrorKind::Other.into())),
        unread: None,
        read: Some(Arc::new(Unplanned::of(&moved).unwrap())),
        bare: None,
    });
    bench.window.project.fault = Some(Arc::new(LoadError::Stock(
        bedev_stock::StockError::NoVolume,
    )));
    assert_eq!(
        stale(&bench),
        [Kind::View, Kind::Program, Kind::Report, Kind::Sheet]
    );

    // A text that does not read is shown as the file holds it, with the
    // line of the fault lit and none of its lines a statement's; all else
    // is of the text before.
    let broken = moved.replace("lift=5", "lift=");
    bench.window.faulted(Faulted {
        why: unread_fault(3),
        unread: Some(Arc::new(Numbered::of(broken.clone()))),
        read: None,
        bare: None,
    });
    assert_eq!(
        stale(&bench),
        [
            Kind::Outline,
            Kind::Properties,
            Kind::View,
            Kind::Program,
            Kind::Report,
            Kind::Sheet
        ]
    );
    assert_eq!(bench.window.lit_text(), Some((3, 3)));
    let chosen = bench.window.looking.chosen;
    bench.window.update(Message::Line(1));
    assert_eq!(bench.window.looking.chosen, chosen);

    // A file that is gone leaves the text of the part, and says so.
    bench.window.faulted(Faulted {
        why: Arc::new(LoadError::File(std::io::ErrorKind::NotFound.into())),
        unread: None,
        read: None,
        bare: None,
    });
    assert!(bench.window.project.faulty.is_none());
    assert!(stale(&bench).contains(&Kind::Text));

    // Mended, nothing says anything.
    bench.window.update(Message::Reloaded(part_of(&three())));
    assert_eq!(stale(&bench), []);
    assert!(bench.window.project.faulty.is_none());
}

#[test]
fn a_press_in_the_view_chooses_the_statement_as_the_outline_lists_it() {
    let mut bench = Bench::open("pick", &three());
    bench.window.update(Message::Pick(Some(FIRST_RUN)));
    assert_eq!(bench.label(), Some("stage 1"));
    assert_eq!(bench.window.chosen_drawn(), Some(FIRST_RUN));

    // The text listed has a frame the part shown has not, so every run
    // stands one further down in it.
    let more = [
        HEAD,
        "frame Extra(origin=0 0 -1, normal=0 0 1, u=1 0 0)\n",
        SKIM,
        CLEAR,
        AGAIN,
    ]
    .concat();
    bench
        .window
        .update(Message::Unplanned(Arc::new(Unplanned::of(&more).unwrap())));
    bench.window.update(Message::Pick(Some(FIRST_RUN + 1)));
    assert_eq!(bench.window.looking.chosen, Some(FIRST_RUN + 2));
    assert_eq!(bench.label(), Some("Pocket Pit"));
    assert_eq!(bench.window.chosen_drawn(), Some(FIRST_RUN + 1));
    // The frame the part has not lights nothing in the view.
    bench.window.update(Message::Choose(FIRST_RUN));
    assert_eq!(bench.window.chosen_drawn(), None);
}

#[test]
fn the_text_shown_read_again_keeps_what_undo_puts_back() {
    let mut bench = Bench::open("shown-again", &two());
    bench.set("stepover", "3.0");
    assert!(bench.work());
    bench.reload();
    let changed = bench.disk();
    assert_ne!(changed, two());
    // The same text comes again, as when the machine's file changed.
    bench.reload();
    bench.act(Act::Undo);
    assert!(bench.work());
    assert_eq!(bench.disk(), two());
    // And again before the window has read what it wrote.
    bench.window.update(Message::Reloaded(part_of(&changed)));
    bench.reload();
    bench.act(Act::Redo);
    assert!(bench.work());
    assert_eq!(bench.disk(), changed);
}

#[test]
fn a_part_planned_at_last_is_looked_at_by_the_run_chosen() {
    use crate::watch::Faulted;
    let bare = |text: &str| {
        let project = Project::read(text).unwrap();
        Arc::new(Part::bare("a.part".to_string(), text, &project, None))
    };
    let fault = |text: &str| Faulted {
        why: Arc::new(LoadError::Stock(bedev_stock::StockError::NoVolume)),
        unread: None,
        read: Some(Arc::new(Unplanned::of(text).unwrap())),
        bare: Some(bare(text)),
    };
    // Opened with nothing planned, nothing is chosen and no stage is
    // looked at; mended from outside, it is looked at as one just opened.
    let mut window = Window::new(Show::Part(bare(&three())), Remembered::default());
    window.faulted(fault(&three()));
    assert_eq!((window.looking.stage, window.looking.chosen), (0, None));
    assert!(window.project.fault.is_some());
    window.update(Message::Reloaded(part_of(&three())));
    assert_eq!(
        (window.looking.stage, window.looking.chosen),
        (3, Some(FIRST_RUN + 2))
    );
    assert!(window.project.fault.is_none());

    // With a run chosen to be mended, that run's stage is looked at.
    let mut window = Window::new(Show::Part(bare(&three())), Remembered::default());
    window.faulted(fault(&three()));
    window.update(Message::Choose(FIRST_RUN + 1));
    assert_eq!(window.looking.stage, 0);
    window.update(Message::Reloaded(part_of(&three())));
    assert_eq!(
        (window.looking.stage, window.looking.chosen),
        (2, Some(FIRST_RUN + 1))
    );
}

/// The setup of [`HEAD`].
const SETUP: usize = 3;

/// The fields typed together, and what is typed at each.
fn together(bench: &Bench) -> Vec<(&'static str, &str)> {
    let editing = bench
        .window
        .project
        .edits
        .editing
        .as_ref()
        .expect("something is typed");
    let names = editing.names().iter().copied();
    names
        .zip(editing.values.iter().map(String::as_str))
        .collect()
}

#[test]
fn fields_that_go_together_are_put_in_turned_and_taken_out_as_one() {
    let mut bench = Bench::open("together", &two());
    bench.window.update(Message::Choose(SETUP));

    // `+` on a setup's x brings in its z with it, empty to be typed.
    bench.act(Act::Open(Spot::NewField));
    bench.act(Act::PickField("x"));
    assert_eq!(together(&bench), [("x", ""), ("z", "")]);
    bench.act(Act::TypedAt(0, "0 1 0".to_string()));
    bench.act(Act::TypedAt(1, "0 0 1".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    let put =
        bedev_project::set_fields(&two(), SETUP, &[("x", Some("0 1 0")), ("z", Some("0 0 1"))])
            .unwrap();
    assert_eq!(bench.disk(), put);
    assert_eq!(
        bench
            .window
            .project
            .edits
            .editing
            .as_ref()
            .map(|e| e.names().len()),
        None
    );
    bench.reload();
    assert_eq!(fields(&bench), ["offset", "sits", "x", "z"]);

    // Either typed over brings up both as they are, and they turn as one,
    // where one at a time would not read.
    bench.act(Act::Open(Spot::Field("z".to_string())));
    assert_eq!(together(&bench), [("x", "0 1 0"), ("z", "0 0 1")]);
    let alone = bedev_project::set(&put, SETUP, bedev_project::Spot::Field("x"), "0 0 1");
    assert!(alone.is_err(), "x alone does not turn");
    bench.act(Act::TypedAt(0, "0 0 1".to_string()));
    bench.act(Act::TypedAt(1, "0 1 0".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    let turned =
        bedev_project::set_fields(&put, SETUP, &[("x", Some("0 0 1")), ("z", Some("0 1 0"))])
            .unwrap();
    assert_eq!(bench.disk(), turned);
    bench.reload();

    // Tab goes from one to the other.
    bench.act(Act::Open(Spot::Field("x".to_string())));
    let tab = Key::Named(Named::Tab);
    let key = bench.window.key(&tab, Modifiers::empty(), true);
    assert!(matches!(key, Some(Message::Edit(Act::Go { on: true }))));
    bench.act(Act::Abandon);

    // What goes together goes out together.
    bench.act(Act::RemoveField("x".to_string()));
    assert!(bench.work());
    assert_eq!(bench.disk(), two());
}

#[test]
fn a_field_typed_alone_that_needs_another_brings_it_up_and_writes_nothing() {
    let mut bench = Bench::open("together-typed", &two());
    bench.window.update(Message::Choose(SETUP));
    bench.act(Act::Open(Spot::NewField));
    bench.act(Act::Typed("x=0 1 0".to_string()));
    bench.act(Act::Commit);
    assert!(!bench.work());
    assert_eq!(together(&bench), [("x", "0 1 0"), ("z", "")]);

    // A group refused says why under the field the fault names.
    bench.act(Act::TypedAt(1, "0 1 0".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    let editing = bench.window.project.edits.editing.as_ref().unwrap();
    assert!(editing.refused.is_some());
    assert_eq!(bench.disk(), two());
}

#[test]
fn an_entry_turned_brings_up_what_it_needs_and_what_it_has_no_place_for() {
    let mut bench = Bench::open("entry", &two());
    let run = FIRST_RUN + 1;
    assert_eq!(bench.window.looking.chosen, Some(run));

    // A helix needs a ramp, a diameter and, coming down as chords, a
    // chord: they come up empty under the entry, and nothing is written.
    bench.set("entry", "helix");
    assert!(!bench.work());
    assert_eq!(
        together(&bench),
        [
            ("entry", "helix"),
            ("ramp", ""),
            ("helix", ""),
            ("chord", "")
        ]
    );
    // Left empty, they are refused under the first the reader names.
    bench.act(Act::Commit);
    assert!(bench.work());
    let editing = bench.window.project.edits.editing.as_ref().unwrap();
    assert!(editing.refused.is_some());
    assert!(editing.refused_at.is_some());
    assert_eq!(bench.disk(), two());

    for (at, typed) in [(1, "3"), (2, "6"), (3, "0.01")] {
        bench.act(Act::TypedAt(at, typed.to_string()));
    }
    bench.act(Act::Commit);
    assert!(bench.work());
    let helix = bedev_project::set_fields(
        &two(),
        run,
        &[
            ("entry", Some("helix")),
            ("ramp", Some("3")),
            ("helix", Some("6")),
            ("chord", Some("0.01")),
        ],
    )
    .unwrap();
    assert_eq!(bench.disk(), helix);
    bench.reload();

    // A plunge has no place for them: they come up empty, to go.
    bench.set("entry", "plunge");
    assert!(!bench.work());
    assert_eq!(
        together(&bench),
        [
            ("entry", "plunge"),
            ("ramp", ""),
            ("helix", ""),
            ("chord", "")
        ]
    );
    bench.act(Act::Commit);
    assert!(bench.work());
    assert_eq!(bench.disk(), two());
}

/// What is offered at the value typed over that has the keyboard.
fn offered(bench: &Bench) -> Option<Vec<String>> {
    let editing = bench.window.project.edits.editing.as_ref()?;
    let offered = editing.offered.get(editing.typing_at())?.as_ref()?;
    Some(offered.offers.iter().map(|o| o.text.clone()).collect())
}

#[test]
fn a_value_typed_over_is_offered_what_the_add_form_offers_and_one_pressed_is_written() {
    let mut bench = Bench::open("offered", &two());
    let open = |bench: &mut Bench, field: &str| {
        bench.act(Act::Open(Spot::Field(field.to_string())));
        offered(bench)
    };
    let words = |words: &[&str]| Some(words.iter().map(|w| w.to_string()).collect());
    assert_eq!(
        open(&mut bench, "direction"),
        words(&["climb", "conventional"])
    );
    assert_eq!(
        open(&mut bench, "entry"),
        words(&["plunge", "ramp", "helix"])
    );
    assert_eq!(open(&mut bench, "coolant"), words(&["on", "off"]));
    assert_eq!(open(&mut bench, "tool"), words(&["T1"]));
    assert_eq!(open(&mut bench, "setup"), words(&["Top"]));
    assert_eq!(open(&mut bench, "floor"), words(&["Deck", "Pit"]));
    // Where a value stands already, what other runs have is not offered.
    assert_eq!(open(&mut bench, "feed"), None);

    // The arrows go through what is offered, and nothing is written.
    bench.act(Act::Open(Spot::Field("direction".to_string())));
    let key = |bench: &Bench, named| {
        let key = Key::Named(named);
        bench.window.key(&key, Modifiers::empty(), true)
    };
    let down = key(&bench, Named::ArrowDown).expect("the arrows are heard");
    bench.window.update(down);
    assert_eq!(bench.typed(), Some(("conventional", None)));
    assert!(!bench.work());

    // One pressed is written at once.
    bench.act(Act::Open(Spot::Field("direction".to_string())));
    bench.act(Act::Take("conventional".to_string()));
    assert!(bench.work());
    let wrote = CLEAR.replace("direction=climb", "direction=conventional");
    assert_eq!(bench.disk(), [HEAD, SKIM, &wrote].concat());
    assert_eq!(bench.typed(), None);
}

#[test]
fn a_value_pressed_that_needs_others_brings_them_up_with_what_is_offered_for_each() {
    let mut bench = Bench::open("offered-entry", &two());
    bench.act(Act::Open(Spot::Field("entry".to_string())));
    bench.act(Act::Take("helix".to_string()));
    assert!(!bench.work());
    assert_eq!(
        together(&bench),
        [
            ("entry", "helix"),
            ("ramp", ""),
            ("helix", ""),
            ("chord", "")
        ]
    );
    // The entry is offered its words, and the numbers nothing.
    let editing = bench.window.project.edits.editing.as_ref().unwrap();
    let offers: Vec<bool> = editing.offered.iter().map(Option::is_some).collect();
    assert_eq!(offers, [true, false, false, false]);
    // A word pressed among fields typed together is taken in, and written
    // with them.
    editing.at.store(0, Ordering::Relaxed);
    bench.act(Act::Take("ramp".to_string()));
    assert!(!bench.work());
    assert_eq!(together(&bench)[0], ("entry", "ramp"));
}

#[test]
fn a_setups_offset_is_offered_the_machines_offsets() {
    let mut bench = Bench::open("offered-offset", &two());
    bench.window.update(Message::Choose(SETUP));
    // With no machine read, the offsets the setups have are offered.
    bench.act(Act::Open(Spot::Field("offset".to_string())));
    assert_eq!(offered(&bench), Some(vec!["G54".to_string()]));
    bench.act(Act::Abandon);

    let mut part = Arc::try_unwrap(part_of(&two())).expect("held once");
    let machine = include_str!("../../../bedev-oracle/cases/mill.machine");
    let machine = bedev_project::machine(machine).expect("the machine reads");
    part.machine = Some(Arc::new(machine));
    bench.window.update(Message::Reloaded(Arc::new(part)));
    assert_eq!(bench.window.looking.chosen, Some(SETUP));
    bench.act(Act::Open(Spot::Field("offset".to_string())));
    let offsets = ["G54", "G55", "G56", "G57", "G58", "G59"].map(String::from);
    assert_eq!(offered(&bench), Some(offsets.to_vec()));
    let editing = bench.window.project.edits.editing.as_ref().unwrap();
    assert!(!editing.offered[0].as_ref().unwrap().used);
    bench.act(Act::Take("G55".to_string()));
    assert!(bench.work());
    assert!(bench.disk().contains("setup Top(offset=G55, sits=0 0 0)"));
}

#[test]
fn a_machines_file_is_offered_the_librarys_machines_and_those_beside_the_project() {
    let text = two().replacen("units mm\r\n", "units mm\r\nmachine \"mill.machine\"\n", 1);
    let mut bench = Bench::open("offered-machine", &text);
    let folder = bench.window.folder().expect("a project is open");
    let library = bench.dir.join("library.txt");
    std::fs::write(&library, "units mm\nmachine Mill \"mills/vmc.machine\"\n").unwrap();
    let kept = Arc::new(crate::library::Kept::read(&library));
    bench.window.update(Message::Kept(kept));
    bench.window.update(Message::Choose(1));
    assert_eq!(bench.window.entry().unwrap().placed.line, Line::Machine);

    // The files beside the project are listed off the thread that draws.
    bench.act(Act::Open(Spot::Value));
    assert_eq!(
        bench.window.take_want(),
        Some(Want::Machines(folder.clone()))
    );
    // The library's machine is written as the add form puts it in, from
    // the project's folder, and is known by its name.
    let vmc = offered(&bench).unwrap().concat();
    assert!(vmc.ends_with("mills/vmc.machine\""), "{vmc}");
    let editing = bench.window.project.edits.editing.as_ref().unwrap();
    let mill = &editing.offered[0].as_ref().unwrap().offers[0];
    assert_eq!(mill.beside.as_deref(), Some("Mill"));
    let files = ["arc.machine", "mill.machine"].map(String::from).to_vec();
    bench
        .window
        .filed(Ok(Some(crate::file::Came::Machines(files))));
    let quoted = ["\"arc.machine\"", "\"mill.machine\""].map(String::from);
    assert_eq!(offered(&bench), Some([&[vmc][..], &quoted].concat()));
    // One pressed is written at once.
    bench.act(Act::Take("\"arc.machine\"".to_string()));
    assert!(bench.work());
    assert!(bench.disk().contains("machine \"arc.machine\"\n"));

    // One picked elsewhere is copied beside the project, and written.
    bench.reload();
    bench.act(Act::Open(Spot::Value));
    assert!(bench.window.take_want().is_some());
    bench
        .window
        .filed(Ok(Some(crate::file::Came::Machines(Vec::new()))));
    bench.act(Act::Choose);
    assert_eq!(bench.window.take_want(), Some(Want::Machine(folder)));
    bench.window.filed(Ok(Some(crate::file::Came::Machine(
        "bench.machine".to_string(),
    ))));
    assert!(bench.work());
    assert!(bench.disk().contains("machine \"bench.machine\"\n"));
}

#[test]
fn a_value_offered_something_stays_open_when_it_loses_the_keyboard() {
    let mut bench = Bench::open("offered-focus", &two());
    bench.window.operations();
    bench.act(Act::Open(Spot::Field("direction".to_string())));
    let mut value = Keyed(false);
    let frame = |bench: &mut Bench, value: &mut Keyed| {
        for mut operation in bench.window.operations() {
            operation.focusable(Some(&input()), Rectangle::default(), value);
        }
    };
    frame(&mut bench, &mut value);
    // What is offered is pressed with the mouse, which takes the keyboard
    // from the value: it stays to be pressed.
    value.0 = false;
    frame(&mut bench, &mut value);
    frame(&mut bench, &mut value);
    assert!(bench.typed().is_some());
    bench.act(Act::Take("conventional".to_string()));
    assert!(bench.work());
}

#[test]
fn a_setup_typed_that_does_not_reach_is_refused_under_the_field_and_nothing_is_written() {
    use crate::facts::tests::UNDERSIDE;
    let mut bench = Bench::on_mill("unreaching", UNDERSIDE);
    let runs: Vec<usize> = (0..2)
        .map(|nth| outline::nth(bench.window.entries(), Line::Run, nth).unwrap())
        .collect();
    let typed = |bench: &mut Bench, run: usize, setup: &str| {
        bench.window.update(Message::Choose(run));
        bench.act(Act::Open(Spot::Field("setup".to_string())));
        bench.act(Act::Typed(setup.to_string()));
        bench.act(Act::Commit);
        bench.work()
    };
    // The run pointed at the top is not put in the setup turned over: the
    // core refuses the text before it is written, in its own words.
    assert!(typed(&mut bench, runs[0], "Under"));
    assert_eq!(bench.disk(), UNDERSIDE);
    let editing = bench
        .window
        .project
        .edits
        .editing
        .as_ref()
        .expect("still typed");
    assert_eq!(editing.typed, "Under");
    assert_eq!(
        editing.refused.as_deref(),
        Some(
            "run Face Deck: setup `Under` does not reach `Deck`: the machine cannot hold the tool along its axis there"
        )
    );
    assert!(bench.window.project.edits.refused);
    assert!(!bench.window.project.edits.can_undo());
    // Typed over, it is said no longer.
    bench.act(Act::Typed("Top".to_string()));
    let editing = bench
        .window
        .project
        .edits
        .editing
        .as_ref()
        .expect("still typed");
    assert!(editing.refused.is_none());
    bench.act(Act::Abandon);
    // The run that is in a setup that does not reach is put in the one
    // that does, though the text before it was one the core refuses.
    assert!(typed(&mut bench, runs[1], "Under"));
    assert!(bench.disk().contains("setup=Under, tool=T1, on=Belly"));
    assert!(bench.window.project.edits.editing.is_none());
}

#[test]
fn a_value_planning_would_refuse_is_refused_under_it_and_never_written() {
    use crate::facts::tests::UNDERSIDE;
    let mut bench = Bench::on_mill("unsound", UNDERSIDE);
    let deck = outline::nth(bench.window.entries(), Line::Run, 0).unwrap();
    bench.window.update(Message::Choose(deck));
    bench.set("feed", "-5");
    assert!(bench.work());
    assert_eq!(bench.disk(), UNDERSIDE);
    let (typed, why) = bench.typed().expect("still typed");
    assert_eq!(typed, "-5");
    let why = why.expect("why");
    assert!(why.starts_with("run Face Deck: "), "{why}");
    assert!(!why.contains("line "), "{why}");
    // What stands in the file already, a run its setup does not reach,
    // does not stop another value being written.
    bench.act(Act::Typed("700".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    assert!(bench.disk().contains("feed=700"));

    // A change to a tool that stops a run that uses it is refused by the
    // run's name, where the tool's value is typed.
    bench.reload();
    let tool = outline::nth(bench.window.entries(), Line::Tool, 0).unwrap();
    bench.window.update(Message::Choose(tool));
    let held = bench.disk();
    bench.set("dia", "5");
    assert!(bench.work());
    assert_eq!(bench.disk(), held);
    let (_, why) = bench.typed().expect("still typed");
    assert!(why.expect("why").starts_with("run Face Deck: "), "{why:?}");
}

#[test]
fn a_runs_tool_is_offered_those_it_may_take_and_one_typed_that_it_may_not_is_refused() {
    use crate::adding::tests::DRILLED;
    let mut bench = Bench::open("fitting", DRILLED);
    let run = outline::nth(bench.window.entries(), Line::Run, 0).unwrap();
    bench.window.update(Message::Choose(run));
    bench.act(Act::Open(Spot::Field("tool".to_string())));
    let editing = bench
        .window
        .project
        .edits
        .editing
        .as_ref()
        .expect("typed over");
    let offered = editing.offered[0].as_ref().expect("tools are offered");
    let names: Vec<&str> = offered.offers.iter().map(|o| o.text.as_str()).collect();
    assert_eq!(names, ["T3"]);
    // The 6 mm drill typed all the same is refused before it is written,
    // in the core's words.
    bench.act(Act::Typed("T4".to_string()));
    bench.act(Act::Commit);
    assert!(bench.work());
    assert_eq!(bench.disk(), DRILLED);
    let (_, why) = bench.typed().expect("still typed");
    let why = why.expect("why");
    assert!(
        why.starts_with("run Drill H1 H2 H3 H4: `H1` is 3."),
        "{why}"
    );
    assert!(
        why.contains(" mm across and `T4` is 6 mm: a drill makes"),
        "{why}"
    );
}

#[test]
fn a_machine_named_is_written_though_it_does_not_reach_a_run_that_stands() {
    use crate::facts::tests::UNDERSIDE;
    let bare = UNDERSIDE.replace("machine \"mill.machine\"\n", "");
    assert_ne!(bare, UNDERSIDE);
    let mut bench = Bench::on_mill("names-machine", &bare);
    bench.window.update(Message::Choose(0));
    bench.whole("machine \"mill.machine\"");
    assert!(bench.work());
    assert_eq!(bench.disk(), UNDERSIDE);
}
