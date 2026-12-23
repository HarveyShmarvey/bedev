//! Watching a project's file off the drawing thread: when the file changes,
//! the project is read and planned again, keeping the paths of the runs
//! above the first change, and the window is woken with the new part or the
//! fault. The file is looked at while the runs are planned, and a text it
//! no longer holds is not planned to its end. What checking says is
//! measured after the part is handed over, and handed over as it is known.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bedev_project::{Line, Project, RunReport};
use bedev_session::{Followed, Held, Look, SETTLE};

use crate::caught::{caught, joined, Panicked};
use crate::edit::Done;
use crate::facts;
use crate::file::{FileError, Opened};
use crate::ladder::Made;
use crate::lines::Numbered;
use crate::measure::{Measurer, Sheet};
use crate::outline::{self, Entry};
use crate::part::{self, Part, Prior};
use crate::program::Program;
use crate::report::Checked;
use crate::scene::Shape;
use crate::ViewError;

/// How often the watcher checks the file's modification time and size.
const POLL: Duration = Duration::from_millis(100);

/// How long the runs may take to plan before the window is told that they
/// are being planned.
const SOON: Duration = Duration::from_millis(150);

/// Why a project's file could not be read or planned.
pub use bedev_session::LoadError;

/// Why a project's file `path` could not be opened, as the window's own
/// fault.
fn unopened(why: LoadError, path: PathBuf) -> ViewError {
    match why {
        LoadError::File(e) => ViewError::File(path, e),
        LoadError::Project(e) => ViewError::Project(path, e),
        LoadError::Stock(e) => ViewError::Stock(path, e),
        LoadError::Plan(e) => ViewError::Plan(path, e),
        LoadError::Panicked(e) => ViewError::Panicked(path, e),
    }
}

/// What the watcher sends the event loop when the file changes.
#[derive(Debug)]
pub(crate) enum Update {
    /// The file read and planned cleanly.
    Part(Arc<Part>),
    /// The file could not be read or planned; the last picture stays.
    Fault(Faulted),
    /// The runs of the text the file holds are being planned.
    Planning(Planning),
    /// More of what checking says of the part last handed over is known.
    Checked(Arc<Checked>),
    /// The part last handed over, with the finished part put in.
    Finished(Arc<Part>),
    /// A change the window asked for was tried on the file.
    Done(Arc<Done>),
    /// A rung of a ladder the window asked for was made, or could not be.
    Made(Arc<Made>),
    /// Something of the project that was being shown when it was sent:
    /// the count of the projects opened before it, and what of it. The
    /// window has no use for it once it shows another.
    Of(usize, Box<Update>),
    /// What the window asked for of a file is being done, and takes long
    /// enough to say so; or with nothing, came to nothing.
    Filing(Option<String>),
    /// A project was opened, to be shown and watched in the place of the
    /// one that is.
    Opened(Box<Opened>),
    /// The person picked this STEP file to import.
    Picked(PathBuf),
    /// The programs the window asked to be written were written to these
    /// files.
    Wrote(Vec<PathBuf>),
    /// The machines' files beside the project, by their names.
    Machines(Vec<String>),
    /// A machine's file stands beside the project under this name.
    Copied(String),
    /// What the window asked for of a file could not be done.
    Unopened(Arc<FileError>),
    /// A look at a STEP file being imported came, or why it did not, by
    /// the serial it was asked for under.
    Looked(u64, Result<Arc<crate::preview::Looked>, Arc<FileError>>),
    /// What the library's file keeps now.
    Kept(Arc<crate::library::Kept>),
    /// The library's file was written, saying this, or why it was not.
    Shelved(Result<String, Arc<crate::library::Unshelved>>),
    /// Runs proposed came, by the serial they were asked for under, or
    /// why none did.
    Proposed(u64, crate::proposing::Came),
}

impl Update {
    /// What kind of update this is, in a word, as the timing says it.
    pub(crate) fn word(&self) -> &'static str {
        match self {
            Update::Part(_) => "part",
            Update::Fault(_) => "fault",
            Update::Planning(_) => "planning",
            Update::Checked(_) => "checked",
            Update::Finished(_) => "finished",
            Update::Done(_) => "done",
            Update::Made(_) => "made",
            Update::Of(_, update) => update.word(),
            Update::Filing(_) => "filing",
            Update::Opened(_) => "opened",
            Update::Picked(_) => "picked",
            Update::Wrote(_) => "wrote",
            Update::Machines(_) => "machines",
            Update::Copied(_) => "copied",
            Update::Unopened(_) => "unopened",
            Update::Looked(..) => "looked",
            Update::Kept(_) => "kept",
            Update::Shelved(_) => "shelved",
            Update::Proposed(..) => "proposed",
        }
    }
}

/// How far planning the runs of a text has come.
#[derive(Debug, Clone)]
pub(crate) struct Planning {
    /// The text and its statements, to be shown while they are planned.
    pub read: Arc<Unplanned>,
    /// How many of its runs are planned.
    pub done: usize,
    /// How many it has.
    pub of: usize,
}

/// A fault in a project's file, with what of the file there still is to
/// show.
#[derive(Debug, Clone)]
pub(crate) struct Faulted {
    pub why: Arc<LoadError>,
    /// The file's text, when the file was read and its text does not.
    pub unread: Option<Arc<Numbered>>,
    /// The file's text and statements, when the text reads.
    pub read: Option<Arc<Unplanned>>,
    /// The part of that text with nothing planned, when no text of the
    /// project has been planned yet and there is no picture to stay.
    pub bare: Option<Arc<Part>>,
}

/// A project's text that reads and could not be planned, with its
/// statements as the outline lists them.
#[derive(Debug)]
pub(crate) struct Unplanned {
    pub text: Numbered,
    /// What the project's reader made of that text.
    pub project: Arc<Project>,
    pub outline: Vec<Entry>,
}

impl Unplanned {
    /// The text and its statements. Nothing when the text does not read.
    #[cfg(test)]
    pub(crate) fn of(text: &str) -> Option<Self> {
        Some(Self::read(Arc::new(Project::read(text).ok()?), text, None))
    }

    /// The text of the project's file `name` and its statements, with
    /// what can be told of them. Nothing when the text does not read.
    fn named(name: &str, text: &str) -> Option<Self> {
        Some(Self::read(
            Arc::new(Project::read(text).ok()?.from_file(name)),
            text,
            Some(name),
        ))
    }

    /// The text `project` was read from, from the project's file `name`,
    /// and its statements, with what can be told of them by the machine's
    /// file beside it.
    fn read(project: Arc<Project>, text: &str, name: Option<&str>) -> Self {
        let mut outline = outline::unplanned(&project);
        let machine =
            name.and_then(|name| crate::program::load_machine(Path::new(name), &project).ok());
        facts::tell(&mut outline, &project, machine.as_ref());
        Self {
            text: Numbered::of(text.to_string()),
            project,
            outline,
        }
    }
}

/// The text of the statements the finished part is made from: the units,
/// the stock, and the frames, curves and surfaces.
fn finishing(project: &Project, text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut of = String::new();
    for placed in &project.statements {
        let made_from = matches!(
            placed.line,
            Line::Units | Line::Stock | Line::Frame | Line::Curve | Line::Surface
        );
        let at = placed.first.saturating_sub(1)..placed.last.min(lines.len());
        for line in lines.get(at).into_iter().flatten().filter(|_| made_from) {
            of.push_str(line);
            of.push('\n');
        }
    }
    of
}

/// How the window has the finished part switched, as the watcher reads it:
/// not yet, off, or on. It is made only while it may be shown, for making
/// it takes every core the computer has.
#[derive(Debug, Clone, Default)]
pub(crate) struct Wanted(Arc<AtomicU8>);

impl Wanted {
    pub(crate) fn set(&self, switched: Option<bool>) {
        let said = match switched {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        self.0.store(said, Ordering::Relaxed);
    }

    /// Whether it is shown on a project that has runs, or none, as
    /// `Layers::of` says.
    fn shown(&self, runs: bool) -> bool {
        match self.0.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => !runs,
        }
    }
}

/// The finished part's shape, made on a thread of its own and kept while
/// the statements it is made from are what they were.
#[derive(Debug, Default)]
struct Finishing {
    /// The text of those statements, as [`finishing`] gives it.
    of: Option<String>,
    made: Option<Arc<Shape>>,
    /// The thread making it, until it is made.
    making: Option<JoinHandle<Shape>>,
    /// What the thread making it said if it panicked, until that is
    /// handed over.
    failed: Option<Panicked>,
}

/// The last valid project, its planned runs and the view's meshes, held off
/// the drawing thread so reloads reuse everything above the first change.
pub(crate) struct Loaded {
    /// The project last read or planned, with its blank and its runs as
    /// they were planned.
    held: Held,
    part: Arc<Part>,
    /// What checking says of the part, as far as it is known.
    sheet: Arc<Sheet>,
    /// The text the finished part of the project held is made from, as
    /// [`finishing`] gives it.
    key: String,
    /// The finished part last made or being made.
    finishing: Finishing,
    /// Whether the window may show the finished part.
    wanted: Wanted,
}

impl Loaded {
    /// A text read and planned. One that cannot be planned is refused.
    #[cfg(test)]
    pub(crate) fn open(name: String, text: &str) -> Result<Self, LoadError> {
        let mut loaded = Self::read(name, text)?;
        loaded.reload(text)?;
        Ok(loaded)
    }

    /// A text read, with none of its runs planned yet. A text that does
    /// not read is refused.
    pub(crate) fn read(name: String, text: &str) -> Result<Self, LoadError> {
        let held = Held::read(name, text)?;
        let project = held.project().clone();
        let part = Arc::new(Part::bare(
            held.name().to_string(),
            text,
            &project,
            held.blank(),
        ));
        let key = finishing(&project, text);
        let mut loaded = Self {
            sheet: Sheet::of(
                part.clone(),
                project,
                held.planned().clone(),
                Vec::new(),
                Vec::new(),
            ),
            held,
            part,
            key,
            finishing: Finishing::default(),
            wanted: Wanted::default(),
        };
        loaded.finish();
        Ok(loaded)
    }

    /// Puts the finished part of the project held in its part once it is
    /// made, and gives the part with it. While the window may show it, and
    /// none is made or being made from the statements it is made from as
    /// they are, it is begun.
    fn finish(&mut self) -> Option<Arc<Part>> {
        let runs = !self.held.project().runs.is_empty();
        if self.finishing.of.as_ref() != Some(&self.key) && self.wanted.shown(runs) {
            let making = self.held.blank().cloned().map(|blank| {
                let project = self.held.project().clone();
                thread::spawn(move || part::shape(project.finished_surface(&blank)))
            });
            self.finishing = Finishing {
                of: Some(self.key.clone()),
                made: None,
                making,
                failed: None,
            };
        }
        self.land()
    }

    /// Puts the finished part in the part once it is made, if it is of the
    /// project held and the part has none, and gives the part with it.
    /// What checking says from then on is said of that.
    fn land(&mut self) -> Option<Arc<Part>> {
        let finishing = &mut self.finishing;
        if finishing
            .making
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
        {
            match finishing.making.take().map(joined) {
                Some(Ok(made)) => finishing.made = Some(Arc::new(made)),
                Some(Err(panicked)) => finishing.failed = Some(panicked),
                None => {}
            }
        }
        if finishing.of.as_ref() != Some(&self.key) || self.part.finished.is_some() {
            return None;
        }
        let made = finishing.made.clone()?;
        self.part = Arc::new(self.part.with_finished(made));
        self.sheet.now_of(self.part.clone());
        Some(self.part.clone())
    }

    /// Holds a text that reads and could not be planned in the place of
    /// one that was not planned either, and gives its bare part. Nothing
    /// once a text has been planned, whose picture stays, or when the text
    /// does not read.
    pub(crate) fn rebare(&mut self, text: &str) -> Option<Arc<Part>> {
        if !self.held.rebare(text) {
            return None;
        }
        let held = &self.held;
        let part = Part::bare(held.name().to_string(), text, held.project(), held.blank());
        self.part = Arc::new(part);
        self.key = finishing(self.held.project(), text);
        self.finish();
        Some(self.part.clone())
    }

    /// What checking says of the part, as far as it is known.
    #[cfg(test)]
    pub(crate) fn checked(&self) -> Checked {
        self.sheet.checked()
    }

    /// What checking has yet to say of the part, to be measured. Nothing
    /// while no run is planned.
    fn sheet(&self) -> Option<Arc<Sheet>> {
        (!self.held.unplanned()).then(|| self.sheet.clone())
    }

    /// Measures one more thing checking has yet to say of the part. True
    /// when something was measured, and false when nothing is left to
    /// measure or measuring has failed.
    #[cfg(test)]
    pub(crate) fn measure(&mut self) -> bool {
        self.sheet().is_some_and(|sheet| sheet.measure())
    }

    pub(crate) fn part(&self) -> Arc<Part> {
        self.part.clone()
    }

    /// True when the machine's file is no longer what it was when the
    /// program was written from it: it changed, was made or went.
    pub(crate) fn machine_changed(&self) -> bool {
        self.held.machine_changed()
    }

    /// Whether the machine's file, as it now is, changes whether the text
    /// last read is refused for a run its setup does not reach.
    fn reach_changed(&mut self) -> bool {
        self.held.reach_changed()
    }

    /// Writes the program again from the machine's file as it now is,
    /// and gives the part with it: the same stages and paths, so nothing
    /// played or found is lost. Nothing while no run is planned.
    pub(crate) fn reprogram(&mut self) -> Option<Arc<Part>> {
        let (machine, program) = match self.held.machine_again()? {
            Ok(machine) => {
                let program = Program::emit(&machine, self.held.project(), self.held.planned());
                (Some(Arc::new(machine)), program)
            }
            Err(why) => (None, Err(why.into())),
        };
        let mut part = self.part.with_program(program, machine);
        // Which setups reach what is told by the machine.
        let project = self.held.project();
        facts::tell(&mut part.outline, project, part.machine.as_deref());
        self.part = Arc::new(part);
        self.sheet.now_of(self.part.clone());
        Some(self.part.clone())
    }

    /// The fault of a text that was read from the file and refused by
    /// [`Loaded::reload`], with what of the text there is to show.
    pub(crate) fn faulted(&mut self, why: LoadError, text: &str) -> Faulted {
        let read = Unplanned::named(self.held.name(), text).map(Arc::new);
        let unread = match read {
            Some(_) => None,
            None => Some(Arc::new(Numbered::of(text.to_string()))),
        };
        Faulted {
            why: Arc::new(why),
            unread,
            bare: self.rebare(text),
            read,
        }
    }

    /// Reads and plans `text`, keeping the runs above the first change. On a
    /// fault, the previous valid project and part remain untouched.
    #[cfg(test)]
    pub(crate) fn reload(&mut self, text: &str) -> Result<(Arc<Part>, usize), LoadError> {
        let reloaded = self.reload_while(text, &mut |_| true)?;
        Ok(reloaded.expect("nothing stops it"))
    }

    /// Reads and plans `text`, keeping the runs above the first change, and
    /// gives its part and how many runs were kept. `on` is asked again and
    /// again while the runs are planned, told how far that has come once it
    /// has taken a moment, and the part before with its finished part put
    /// in if that is made meanwhile; and planning is given up when it says
    /// no: then nothing is given. On a fault, and when it is given up, the
    /// previous valid project and part remain, but for the finished part.
    pub(crate) fn reload_while(
        &mut self,
        text: &str,
        on: &mut dyn FnMut(Option<Update>) -> bool,
    ) -> Result<Option<(Arc<Part>, usize)>, LoadError> {
        #[cfg(not(test))]
        let mut begun = self.held.begin(text)?;
        #[cfg(test)]
        let mut begun = self.held.begin_by(text, |upto: Project, before| {
            tests::trip(&upto);
            upto.plan_from(before)
        })?;
        let project = begun.project().clone();
        let mut shapes = Vec::new();
        let read = Arc::new(Unplanned::read(
            project.clone(),
            text,
            Some(self.held.name()),
        ));
        let (began, mut told) = (Instant::now(), None);
        while begun.left() {
            let done = begun.done();
            let tell = began.elapsed() >= SOON && told != Some(done);
            let tell = tell.then(|| Planning {
                read: read.clone(),
                done,
                of: project.runs.len(),
            });
            if tell.is_some() {
                told = Some(done);
            }
            // The part shown while a text is first planned is that text's,
            // and its finished part may be made meanwhile.
            let landed = if self.held.unplanned() {
                self.finish()
            } else {
                self.land()
            };
            if let Some(part) = landed {
                if !on(Some(Update::Finished(part))) {
                    return Ok(None);
                }
            }
            if !on(tell.map(Update::Planning)) {
                return Ok(None);
            }
            // The stock a run leaves is made a shape while the run after
            // it is planned.
            if let Some(run) = begun.wait(SETTLE)? {
                let after = run.after.clone();
                shapes.push(thread::spawn(move || Arc::new(part::surface(&after))));
            }
        }
        let shapes = shapes.into_iter().map(joined);
        let shapes: Vec<Arc<Shape>> = shapes
            .collect::<Result<_, _>>()
            .map_err(LoadError::Panicked)?;
        // Every run is planned: nothing is left to wait for.
        let Ok(whole) = begun.whole() else {
            let ended = Panicked("the runs were not all planned".to_string());
            return Err(LoadError::Panicked(ended));
        };
        let kept = whole.kept;
        // What was said of the runs that are what they were is kept, how
        // much of the tool was in the cut with the rest.
        let mut reports = self.sheet.checked().runs;
        reports.truncate(whole.checked.min(whole.planned.len()));
        reports.resize_with(whole.planned.len(), RunReport::default);
        // How much of their cutting meets no material is kept for the
        // runs that start from the stock they did.
        let mut air = self
            .sheet
            .checked()
            .air
            .map_or_else(Vec::new, |air| air.to_vec());
        air.truncate(kept);
        let prior = Prior {
            part: &self.part,
            same_stock: whole.same_stock,
            kept_runs: kept,
        };
        let part = Arc::new(Part::update(
            self.held.name().to_string(),
            text,
            &whole.project,
            &whole.blank,
            &whole.planned,
            &shapes,
            Some(prior),
        ));
        let (project, planned) = (whole.project.clone(), whole.planned.clone());
        self.sheet = Sheet::of(part.clone(), project, planned, reports, air);
        self.held.hold(whole);
        self.part = part;
        self.key = finishing(self.held.project(), text);
        self.finish();
        Ok(Some((self.part.clone(), kept)))
    }
}

/// A project file already read once, ready to be watched for saves.
pub(crate) struct Source {
    file: Followed,
    text: String,
    loaded: Loaded,
}

impl Source {
    /// Reads a project's file. Its runs are planned once it is watched, so
    /// that the window has the blank and the drawing to show meanwhile, and
    /// a text that cannot be planned is opened too, so that what stops it
    /// can be mended. A file that cannot be read, and a text that does not
    /// read, are refused.
    pub(crate) fn open(path: &Path) -> Result<Self, ViewError> {
        let at = || path.to_path_buf();
        let file = Followed::open(path).map_err(|e| ViewError::File(at(), e))?;
        let text = file.text().unwrap_or_default().to_string();
        let loaded =
            Loaded::read(path.display().to_string(), &text).map_err(|e| unopened(e, at()))?;
        Ok(Self { file, text, loaded })
    }

    /// The project's part, with none of its runs planned.
    pub(crate) fn part(&self) -> Arc<Part> {
        self.loaded.part()
    }

    /// The project's file.
    pub(crate) fn path(&self) -> &Path {
        self.file.path()
    }

    /// Starts the background thread that polls the file and hands each
    /// reload or fault to `send`. Stops when the returned [`Guard`] is
    /// dropped or `send` returns `false`.
    /// `wanted` says whether the window may show the finished part.
    pub(crate) fn spawn(
        mut self,
        wanted: Wanted,
        send: impl FnMut(Update) -> bool + Send + 'static,
    ) -> Guard {
        self.loaded.wanted = wanted;
        self.spawn_every(POLL, send)
    }

    fn spawn_every(
        self,
        poll: Duration,
        mut send: impl FnMut(Update) -> bool + Send + 'static,
    ) -> Guard {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = thread::spawn(move || {
            // Once it is told to stop it hands nothing more over.
            let told = flag.clone();
            let measurer =
                Measurer::spawn(move |update| !told.load(Ordering::Relaxed) && send(update));
            let mut turns = Turns {
                file: self.file,
                owed: Some(self.text),
                current: false,
                loaded: self.loaded,
                poll,
            };
            while !flag.load(Ordering::Relaxed) {
                let went = caught(|| turns.turn(&measurer, &flag));
                let on = went.unwrap_or_else(|panicked| {
                    // What it was reading is given up, and whatever the
                    // file is next saved as is read.
                    turns.current = false;
                    turns.file.forget();
                    let fault = Faulted {
                        why: Arc::new(LoadError::Panicked(panicked)),
                        unread: None,
                        read: None,
                        bare: None,
                    };
                    measurer.send(Update::Fault(fault))
                });
                if !on {
                    break;
                }
            }
        });
        Guard {
            stop,
            thread: Some(thread),
        }
    }
}

/// What the thread that watches a project's file keeps from one look at
/// the file to the next.
struct Turns {
    /// The project's file, followed from one look at it to the next.
    file: Followed,
    loaded: Loaded,
    /// The text whose runs have yet to be planned.
    owed: Option<String>,
    /// True while the part handed over is of the text the file holds.
    current: bool,
    poll: Duration,
}

impl Turns {
    /// Plans the text that is owed, or waits a moment, and then looks at
    /// the machine's file and the project's. False once nothing more is
    /// wanted.
    fn turn<S>(&mut self, measurer: &Measurer<S>, flag: &AtomicBool) -> bool
    where
        S: FnMut(Update) -> bool + Send + 'static,
    {
        if let Some(text) = self.owed.take() {
            let file = &self.file;
            let reloaded = self.loaded.reload_while(&text, &mut |told| {
                let wanted = told.is_none_or(|told| measurer.send(told));
                wanted && !flag.load(Ordering::Relaxed) && file.unchanged()
            });
            self.current = matches!(reloaded, Ok(Some(_)));
            let sent = match reloaded {
                // The file has changed again, and what it holds now
                // is read below: planned in the place of this, or
                // this again when it is the same.
                Ok(None) => {
                    self.file.forget();
                    true
                }
                // What is known of the runs that are what they were
                // comes with the part.
                Ok(Some((part, _))) => measurer.measure(part, self.loaded.sheet()),
                Err(err) => measurer.send(Update::Fault(self.loaded.faulted(err, &text))),
            };
            if !sent {
                return false;
            }
        } else {
            thread::park_timeout(self.poll);
        }
        if flag.load(Ordering::Relaxed) {
            return false;
        }
        // The finished part is made after the part, and comes when
        // it is.
        if let Some(part) = self.loaded.finish() {
            if !measurer.send(Update::Finished(part)) {
                return false;
            }
        }
        // A finished part that was not made is said, and the part stands
        // without it.
        if let Some(panicked) = self.loaded.finishing.failed.take() {
            let why = Arc::new(FileError::Panicked(panicked));
            if !measurer.send(Update::Unopened(why)) {
                return false;
            }
        }
        // The machine's file is no part of the project's text, and
        // the program is written from it: when it changes, is made
        // or goes, the program is written again.
        // Which setups reach what is the machine's to say too: a text
        // it refuses or refuses no longer is read again.
        if self.loaded.machine_changed() {
            if self.loaded.reach_changed() {
                self.owed = self.file.text().map(str::to_string);
            } else if let Some(part) = self.loaded.reprogram().filter(|_| self.current) {
                if !measurer.measure(part, self.loaded.sheet()) {
                    return false;
                }
            }
        }
        match self.file.look(flag) {
            Look::Same => {}
            Look::Text(text) => self.owed = Some(text),
            Look::Gone(why) => {
                self.current = false;
                let gone = Faulted {
                    why: Arc::new(LoadError::File(why)),
                    unread: None,
                    read: None,
                    bare: None,
                };
                if !measurer.send(Update::Fault(gone)) {
                    return false;
                }
            }
        }
        true
    }
}

/// Stops the watcher thread when dropped.
pub(crate) struct Guard {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Guard {
    /// Tells the thread to stop, without waiting until it has.
    fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = &self.thread {
            thread.thread().unpark();
        }
    }
}

/// The watch kept on the project the window shows, which may be changed
/// for a watch on another.
#[derive(Default)]
pub(crate) struct Watching {
    guard: Option<Guard>,
    /// Whether the window may show the finished part, told to every watch.
    wanted: Wanted,
}

impl Watching {
    /// How the window has the finished part switched.
    pub(crate) fn want(&self, switched: Option<bool>) {
        self.wanted.set(switched);
    }

    /// Watches `source` from now on, and what was watched no longer:
    /// nothing more of it is handed over once this returns. Its thread is
    /// waited for off this one, for it may be in the middle of measuring.
    pub(crate) fn switch(
        &mut self,
        source: Source,
        send: impl FnMut(Update) -> bool + Send + 'static,
    ) {
        if let Some(old) = self.guard.take() {
            old.stop();
            thread::spawn(move || drop(old));
        }
        self.guard = Some(source.spawn(self.wanted.clone(), send));
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::TOLERANCE;
    use crate::program::NoProgram;
    use bedev_project::Checks;
    use std::io::ErrorKind;

    /// How long a test waits for what must come. A stock is made a shape
    /// in seconds, and in many more on a machine that is busy, so this is
    /// long enough that only what never comes runs it out.
    const WAIT: Duration = Duration::from_secs(120);

    #[test]
    #[ignore = "slow"]
    fn the_watch_is_changed_from_one_project_to_another() {
        use std::sync::mpsc;

        let dir = std::env::temp_dir().join(format!("bedev-switch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = |w: u32| format!("units mm\nstock Box(w={w}, l=50, h=20, x=0, y=0, z=0)\n");
        let (first, second) = (dir.join("first.part"), dir.join("second.part"));
        std::fs::write(&first, text(50)).unwrap();
        std::fs::write(&second, text(60)).unwrap();

        // Each watch hands over the names of the parts it reads again.
        let (names, read) = mpsc::channel::<String>();
        let send = |names: mpsc::Sender<String>| {
            move |update| {
                if let Update::Part(part) = update {
                    let _ = names.send(part.name.clone());
                }
                true
            }
        };
        let mut watching = Watching::default();
        watching.switch(Source::open(&first).unwrap(), send(names.clone()));
        // Each is handed over as it was opened, and then as it is saved.
        read.recv_timeout(WAIT).unwrap();
        std::fs::write(&first, text(51)).unwrap();
        assert_eq!(
            read.recv_timeout(WAIT).unwrap(),
            first.display().to_string()
        );

        // Once the second is watched a save of the first is nothing, and
        // a save of the second is read.
        watching.switch(Source::open(&second).unwrap(), send(names.clone()));
        assert_eq!(
            read.recv_timeout(WAIT).unwrap(),
            second.display().to_string()
        );
        std::fs::write(&first, text(52)).unwrap();
        thread::sleep(POLL * 4);
        std::fs::write(&second, text(61)).unwrap();
        assert_eq!(
            read.recv_timeout(WAIT).unwrap(),
            second.display().to_string()
        );
        thread::sleep(POLL * 4);
        assert!(read.try_recv().is_err());
        drop(watching);
        let _ = std::fs::remove_dir_all(&dir);
    }
    use std::sync::mpsc;

    /// The name of a tool whose project panics where its runs are planned.
    const TRIPS: &str = "T99";

    /// Panics for a project that has a tool named [`TRIPS`].
    pub(super) fn trip(project: &Project) {
        if project.tools.iter().any(|tool| tool.name == TRIPS) {
            panic!("tripped while planning");
        }
    }

    #[test]
    fn a_panic_while_planning_is_a_fault_and_the_next_save_is_read() {
        let dir = std::env::temp_dir().join(format!("bedev-panics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("case.part");
        std::fs::write(&path, pocket("4.0").replace("T1", TRIPS)).unwrap();

        let source = Source::open(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        let guard = source.spawn_every(Duration::from_millis(20), move |update| {
            let aside = matches!(
                update,
                Update::Checked(_) | Update::Planning(_) | Update::Finished(_)
            );
            aside || tx.send(update).is_ok()
        });
        let first = rx.recv_timeout(WAIT).expect("a fault");
        let Update::Fault(fault) = first else {
            panic!("expected Fault, got {first:?}");
        };
        let LoadError::Panicked(why) = &*fault.why else {
            panic!("{}", fault.why);
        };
        assert!(why.to_string().contains("tripped while planning"), "{why}");

        // The watch goes on, and the file saved again is read and planned.
        std::fs::write(&path, pocket("4.0")).unwrap();
        let second = rx.recv_timeout(WAIT).expect("a part");
        assert!(matches!(second, Update::Part(_)), "{second:?}");
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_panic_while_measuring_is_why_no_more_is_measured() {
        use crate::measure::{tests::TRIPS, Unmeasured};

        let text = pocket("4.0").replace("T1", TRIPS);
        let mut loaded = Loaded::open("p.part".to_string(), &text).unwrap();
        assert!(loaded.measure());
        let checked = loaded.checked();
        let Some(Unmeasured::Panicked(why)) = &checked.failed else {
            panic!("{:?}", checked.failed);
        };
        assert!(why.to_string().contains("tripped while measuring"), "{why}");
        assert!(!loaded.measure());
    }

    /// A pocket whose stepover is `stepover`, of a tool 10 across.
    fn pocket(stepover: &str) -> String {
        format!(
            "units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Floor(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Inner Loop(frame=Floor
    15 15
    45 15
    45 45
    15 45
)
surface Pit Region(loop=Inner)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover={stepover}, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
"
        )
    }

    #[test]
    #[ignore = "slow"]
    fn a_text_that_reads_and_is_not_planned_is_opened_bare_with_its_fault() {
        let wide = pocket("60");
        // Opened strictly it is refused, as a text that does not read is.
        let refused = Loaded::open("p.part".to_string(), &wide);
        assert!(matches!(refused, Err(LoadError::Plan(_))));
        let unread = Loaded::read("p.part".to_string(), "units furlongs\n");
        assert!(matches!(unread, Err(LoadError::Project(_))));

        let mut loaded = Loaded::read("p.part".to_string(), &wide).unwrap();
        let why = loaded.reload(&wide).unwrap_err();
        assert!(matches!(why, LoadError::Plan(_)), "{why:?}");
        let part = loaded.part();
        // The blank and the drawing are there to show, and every statement
        // is listed; no run has a stage or a program.
        assert!(part.bare && part.stages.len() == 1);
        assert!(!part.drawing.items.is_empty());
        assert!(matches!(part.program, Err(NoProgram::Unplanned)));
        let project = Project::read(&wide).unwrap();
        assert_eq!(part.outline.len(), project.statements.len());
        for entry in &part.outline {
            let stock = entry.placed.line == bedev_project::Line::Stock;
            assert_eq!(entry.stage, stock.then_some(0), "{:?}", entry.placed.line);
        }
        // Nothing of it is measured.
        assert!(!loaded.measure());

        // Another text that cannot be planned is held in its place, and
        // one that does not read leaves it.
        let wider = pocket("70").replace("w=60", "w=90");
        let fault = loaded.faulted(LoadError::File(ErrorKind::Other.into()), &wider);
        let bare = fault.bare.expect("nothing was planned yet");
        assert!(bare.bare && Arc::ptr_eq(&bare, &loaded.part()));
        assert_eq!(bare.text.text(), wider);
        assert!(fault.read.is_some() && fault.unread.is_none());
        let broken = wider.replace("stepover=70", "stepover=");
        let fault = loaded.faulted(LoadError::File(ErrorKind::Other.into()), &broken);
        assert!(fault.bare.is_none() && fault.read.is_none());
        assert_eq!(
            fault.unread.map(|text| text.text().to_string()),
            Some(broken)
        );
        assert!(Arc::ptr_eq(&bare, &loaded.part()));
    }

    #[test]
    #[ignore = "slow"]
    fn a_text_opened_bare_is_planned_once_it_is_mended() {
        let mut loaded = Loaded::read("p.part".to_string(), &pocket("60")).unwrap();
        assert!(loaded.reload(&pocket("60")).is_err());
        let bare = loaded.part();
        let (part, kept) = loaded.reload(&pocket("4.0")).unwrap();
        assert_eq!(kept, 0);
        assert!(!part.bare && part.stages.len() == 2);
        // The blank is the one that was shown, and nothing else of the bare
        // part is taken for a stock's.
        assert!(Arc::ptr_eq(&bare.shapes.0[0], &part.shapes.0[0]));
        assert!(!Arc::ptr_eq(&bare.shapes.0[1], &part.shapes.0[1]));
        // Nor is the blank, when the text mended has another.
        let mut other = Loaded::read("p.part".to_string(), &pocket("60")).unwrap();
        let (cut, _) = other
            .reload(&pocket("4.0").replace("h=20", "h=24"))
            .unwrap();
        assert!(cut.shapes.0[0] != part.shapes.0[0]);
        assert!(loaded.measure());
        // Broken again, the picture that planned stays.
        let fault = loaded.faulted(LoadError::File(ErrorKind::Other.into()), &pocket("60"));
        assert!(fault.bare.is_none() && fault.read.is_some());
        assert!(Arc::ptr_eq(&part, &loaded.part()));
    }

    #[test]
    fn the_finished_part_is_made_from_the_units_the_stock_and_the_surfaces_alone() {
        let text = pocket("4.0");
        let of = |text: &str| finishing(&Project::read(text).unwrap(), text);
        let made = of(&text);
        assert!(made.starts_with("units mm\nstock Box(w=60"), "{made}");
        assert!(made.contains("surface Pit Region(loop=Inner)") && made.contains("    45 45"));
        assert!(!made.contains("tool") && !made.contains("run") && !made.contains("setup"));
        // A run, a tool or a comment changed, it is what it was.
        assert_eq!(of(&text.replace("stepover=4.0", "stepover=3.0")), made);
        assert_eq!(of(&text.replace("dia=10.0", "dia=8.0")), made);
        assert_eq!(of(&format!("# a note\n{text}")), made);
        // The stock or a surface's loop changed, it is not.
        assert_ne!(of(&text.replace("h=20", "h=24")), made);
        assert_ne!(of(&text.replace("45 45", "44 45")), made);
    }

    /// Asks again and again for the finished part until it is put in.
    fn landed(loaded: &mut Loaded) -> Arc<Part> {
        let began = Instant::now();
        loop {
            if let Some(part) = loaded.finish() {
                return part;
            }
            assert!(began.elapsed() < WAIT, "never made");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    #[ignore = "slow"]
    fn the_finished_part_comes_after_the_part_and_is_kept_while_it_is_what_it_was() {
        let planned = pocket("4.0");
        let unrun = planned.split("run ").next().unwrap().to_string();
        let mut loaded = Loaded::read("p.part".to_string(), &unrun).unwrap();
        let first = loaded.part();
        let part = landed(&mut loaded);
        assert!(part.finishes(&first) && loaded.land().is_none());
        // What checking says is said of the part with it.
        assert!(Arc::ptr_eq(&loaded.checked().of, &part));
        let at = part.finished.unwrap();
        let shape = part.shapes.0[at].clone();
        assert!(!shape.lines && !shape.indices.is_empty());
        // It is no larger than the blank, and the pocket is out of it.
        for vertex in &shape.vertices {
            let from: f32 = (0..3).map(|a| (vertex[a] - part.centre[a]).powi(2)).sum();
            assert!(from.sqrt() <= part.reach * 1.001);
        }
        let floor = shape
            .vertices
            .iter()
            .filter(|v| (20.0..40.0).contains(&v[0]) && (20.0..40.0).contains(&v[1]));
        assert!(floor.into_iter().all(|v| v[2] < -4.0), "the pocket's floor");

        // A run put in leaves it as it was: the part planned has it at once.
        let (run, _) = loaded.reload(&planned).unwrap();
        assert!(Arc::ptr_eq(&run.shapes.0[run.finished.unwrap()], &shape));
        assert!(loaded.land().is_none());
        // Its stock changed, it is not made again while a project with
        // runs does not show it, and is once it is switched on.
        let (taller, _) = loaded.reload(&planned.replace("h=20", "h=24")).unwrap();
        assert!(taller.finished.is_none() && loaded.finishing.making.is_none());
        assert!(loaded.finish().is_none() && loaded.finishing.making.is_none());
        loaded.wanted.set(Some(true));
        let again = landed(&mut loaded);
        assert!(!Arc::ptr_eq(
            &again.shapes.0[again.finished.unwrap()],
            &shape
        ));
        // Switched off, a project with no runs does not make it either.
        loaded.wanted.set(Some(false));
        let (unrun, _) = loaded.reload(&unrun.replace("w=60", "w=64")).unwrap();
        assert!(unrun.finished.is_none() && loaded.finishing.making.is_none());
    }

    const TWO_RUNS: &str = "units mm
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
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb, entry=plunge, stepdown=5,
           feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    #[test]
    #[ignore = "slow"]
    fn reload_reuses_kept_shapes_and_preserves_last_part_on_fault() {
        let mut loaded = Loaded::open("two.part".to_string(), TWO_RUNS).unwrap();
        let before = loaded.part();

        // Editing the second run keeps the blank and the first run's shapes.
        let edited = TWO_RUNS.replace("stepover=4.0", "stepover=6.0");
        let (after, kept) = loaded.reload(&edited).unwrap();
        assert_eq!(kept, 1);
        assert!(Arc::ptr_eq(&before.shapes.0[0], &after.shapes.0[0]));
        assert!(Arc::ptr_eq(&before.shapes.0[1], &after.shapes.0[1]));
        assert!(Arc::ptr_eq(&before.shapes.0[2], &after.shapes.0[2]));
        assert!(Arc::ptr_eq(&before.shapes.0[3], &after.shapes.0[3]));
        assert!(!Arc::ptr_eq(&before.shapes.0[4], &after.shapes.0[4]));
        assert_ne!(before.shapes.0[5], after.shapes.0[5]);
        // Nothing of the drawing changed, so its shapes are the ones they
        // were.
        assert!(!after.drawing.items.is_empty());
        assert_eq!(before.drawing, after.drawing);
        for item in &after.drawing.items {
            for shape in [Some(item.lines), item.faces].into_iter().flatten() {
                assert!(Arc::ptr_eq(&before.shapes.0[shape], &after.shapes.0[shape]));
            }
        }

        // A broken file returns its fault with a line and keeps the last part.
        let broken = edited.replace("stepover=6.0", "stepover=oops");
        let err = loaded.reload(&broken).unwrap_err();
        assert!(err.to_string().contains("line "), "{err}");
        assert!(Arc::ptr_eq(&loaded.part(), &after));

        // Saving the previous valid text recovers cleanly and keeps all runs.
        let (recovered, kept) = loaded.reload(&edited).unwrap();
        assert_eq!(kept, 2);
        assert!(Arc::ptr_eq(&after.shapes.0[0], &recovered.shapes.0[0]));
        assert!(Arc::ptr_eq(&after.shapes.0[4], &recovered.shapes.0[4]));
    }

    #[test]
    #[ignore = "slow"]
    fn planning_says_how_far_it_has_come_and_is_given_up_when_it_is_told_to() {
        let mut loaded = Loaded::open("two.part".to_string(), TWO_RUNS).unwrap();
        let before = loaded.part();
        // The first run changed, both are planned again.
        let edited = TWO_RUNS.replace("stepover=6.0", "stepover=1.0");
        let given_up = loaded.reload_while(&edited, &mut |_| false).unwrap();
        assert!(given_up.is_none() && Arc::ptr_eq(&before, &loaded.part()));

        // It is not said at once, and then once for each run, of the text
        // being planned.
        let mut said = Vec::new();
        let reloaded = loaded.reload_while(&edited, &mut |told| {
            if let Some(Update::Planning(Planning { read, done, of })) = told {
                assert_eq!((read.text.text(), of), (&*edited, 2));
                said.push(done);
            }
            true
        });
        assert_eq!(reloaded.unwrap().map(|(_, kept)| kept), Some(0));
        assert!(said.is_sorted_by(|a, b| a < b), "{said:?}");
    }

    #[test]
    #[ignore = "slow"]
    fn what_checking_says_is_measured_after_the_part_and_kept_for_runs_that_are_what_they_were() {
        let mut loaded = Loaded::open("two.part".to_string(), TWO_RUNS).unwrap();
        // The part comes before anything checking says of it.
        let first = loaded.checked();
        assert!(Arc::ptr_eq(&first.of, &loaded.part()));
        assert_eq!(first.runs, vec![RunReport::default(); 2]);
        assert!(first.leftover.is_none() && first.failed.is_none());

        // What each run did that it should not have is known first, a
        // run at a time, and then what is left standing.
        assert!(loaded.measure());
        let one = loaded.checked();
        assert!(one.runs[0].findings.is_some() && one.runs[1].findings.is_none());
        // With the first of it comes how finely it looked, which is how
        // finely the project says its checking looks.
        assert!(first.fineness.is_none());
        let project = Project::read(TWO_RUNS).unwrap();
        assert_eq!(
            one.fineness,
            project.fineness(crate::measure::TOLERANCE).ok()
        );
        assert!(one.fineness.is_some());
        assert!(loaded.measure());
        assert!(loaded.checked().leftover.is_none());
        assert!(loaded.measure());
        let left = loaded.checked();
        assert!(left.leftover.is_some());
        assert!(left.runs.iter().all(|run| run.findings.is_some()));
        assert!(left
            .runs
            .iter()
            .all(|run| run.body.is_none() && run.engagement.is_none()));
        // Then the tool above its flutes, and then how much of it was in
        // the cut.
        for _ in 0..2 {
            assert!(loaded.measure());
        }
        assert!(loaded.checked().runs.iter().all(|run| run.body.is_some()));
        assert!(loaded.checked().runs[0].engagement.is_none());
        for _ in 0..2 {
            assert!(loaded.measure());
        }
        // Last, how much of each run's cutting meets no material.
        assert!(loaded.checked().air.is_none());
        assert!(loaded.measure());
        let whole = loaded.checked();
        assert!(!loaded.measure());
        // It is what a report of everything says.
        let all = loaded
            .held
            .project()
            .report(loaded.held.planned(), Checks::ALL, TOLERANCE)
            .unwrap();
        assert_eq!(all.leftover, whole.leftover);
        assert_eq!(all.runs, whole.runs);
        assert_eq!(all.air, whole.air_said());

        // With the second run changed, what was said of the first is
        // kept, and the rest is measured again.
        let edited = TWO_RUNS.replace("stepover=4.0", "stepover=6.0");
        loaded.reload(&edited).unwrap();
        let again = loaded.checked();
        assert_eq!(again.runs[0], whole.runs[0]);
        assert_eq!(again.runs[1], RunReport::default());
        assert!(again.leftover.is_none());
        while loaded.measure() {}
        let all = loaded
            .held
            .project()
            .report(loaded.held.planned(), Checks::ALL, TOLERANCE)
            .unwrap();
        assert_eq!(all.runs, loaded.checked().runs);
        assert_eq!(all.leftover, loaded.checked().leftover);
    }

    #[test]
    fn the_windows_program_for_a_file_is_the_one_the_core_writes_for_it_by_its_name() {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        let file = cases.join("drilled_plate.part");
        let text = std::fs::read_to_string(&file).unwrap();
        let name = file.to_string_lossy().into_owned();
        let project = Project::read(&text).unwrap().from_file(&name);
        let machine = crate::program::load_machine(&file, &project).unwrap();
        let planned = project.plan().unwrap();
        let core = project.programs(&machine, &planned).unwrap();
        let core: Vec<&str> = core.iter().map(|program| program.text.as_str()).collect();
        // The program says the file's name, and not the folders it is in.
        assert!(
            core[0].contains("(PROJECT DRILLED_PLATE.PART "),
            "{}",
            core[0]
        );

        let window = |loaded: &Loaded| -> Vec<String> {
            let program = loaded.part.program.as_ref().unwrap();
            program.texts().into_iter().map(|(_, text)| text).collect()
        };
        // Opened, and read again after a save.
        let mut loaded = Loaded::open(name, &text).unwrap();
        assert_eq!(window(&loaded), core);
        loaded.reload(&text).unwrap();
        assert_eq!(window(&loaded), core);
        // Without its name the program is another, which is why the
        // window gives it.
        let unnamed = Project::read(&text).unwrap();
        let unnamed = unnamed.programs(&machine, &planned).unwrap();
        assert_ne!(unnamed[0].text, core[0]);
    }

    #[test]
    fn how_much_cuts_air_is_kept_for_the_runs_that_are_what_they_were() {
        use bedev_verify::{BodyChecked, Engagement};
        let loaded = Loaded::open("two.part".to_string(), TWO_RUNS).unwrap();
        let (project, planned) = (loaded.held.project().clone(), loaded.held.planned().clone());
        let fresh = project.air_from(&planned, Vec::new(), TOLERANCE).unwrap();
        assert_eq!(fresh.len(), 2);
        // What it is told for the first run is not measured again: it is
        // handed back as it was given, and only the rest is made.
        let mut told = fresh[0].clone();
        told.air.air.length += 1.0;
        let known = RunReport {
            findings: Some(Vec::new()),
            engagement: Some(Engagement {
                axial: None,
                radial: None,
                flute_length: None,
            }),
            body: Some(BodyChecked {
                touches: Vec::new(),
                unjudged: Vec::new(),
            }),
        };
        let sheet = Sheet::of(
            loaded.part(),
            project,
            planned,
            vec![known; 2],
            vec![told.clone()],
        );
        while sheet.measure() {}
        let air = sheet.checked().air.expect("measured");
        assert_eq!(*air, vec![told, fresh[1].clone()]);

        // A reload that changes the second run alone keeps the first
        // run's, and one that changes the first keeps none.
        let mut loaded = loaded;
        while loaded.measure() {}
        let second = TWO_RUNS.replace("stepover=4.0", "stepover=6.0");
        assert_ne!(second, TWO_RUNS);
        let (_, kept) = loaded.reload(&second).unwrap();
        assert_eq!(kept, 1);
        assert_eq!(loaded.sheet.kept_air(), vec![fresh[0].clone()]);
    }

    #[test]
    fn how_much_cuts_air_is_measured_last_and_then_the_sheets_are_what_the_core_writes() {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        let file = cases.join("drilled_plate.part");
        let text = std::fs::read_to_string(&file).unwrap();
        let name = file.to_string_lossy().into_owned();
        let mut loaded = Loaded::open(name.clone(), &text).unwrap();
        let runs = loaded.held.project().runs.len();
        // Until how much cuts air is known there is no sheet, though
        // everything else is.
        for _ in 0..3 * runs + 1 {
            assert!(loaded.measure());
        }
        let before = loaded.checked();
        assert!(before.runs.iter().all(|run| run.engagement.is_some()));
        assert!(before.air.is_none() && before.sheets.is_none());
        assert!(loaded.measure());
        assert!(!loaded.measure());
        let whole = loaded.checked();

        // It is what a report of everything says, and the sheets are the
        // ones the core makes of that report, a setup to each.
        let project = Project::read(&text).unwrap().from_file(&name);
        let machine = crate::program::load_machine(&file, &project).unwrap();
        let planned = project.plan().unwrap();
        let report = project.report(&planned, Checks::ALL, TOLERANCE).unwrap();
        assert_eq!(whole.air_said(), report.air);
        assert_eq!(whole.air.as_ref().map(|air| air.len()), Some(runs));
        let programs = project.programs(&machine, &planned).unwrap();
        let core = project.sheets(&machine, &programs, &report).unwrap();
        let sheets = whole.sheets.as_deref().expect("the sheets are made");
        let sheets = sheets.as_ref().expect("the core makes them");
        assert_eq!(sheets.len(), core.len());
        for ((sheet, core), program) in sheets.iter().zip(&core).zip(&programs) {
            assert_eq!(sheet.text.text(), core.text());
            assert_eq!(sheet.setup, program.setup);
            assert_eq!(sheet.name, project.setups[program.setup].name);
            assert!(sheet.text.text().contains("in air"), "{}", core.text());
        }

        // Said from now on of a part, the sheets are made again of that
        // part's programs.
        loaded.sheet.now_of(loaded.part.clone());
        let again = loaded.checked();
        let (made, was) = (again.sheets.unwrap(), whole.sheets.unwrap());
        assert!(!Arc::ptr_eq(&made, &was));
        assert_eq!(made, was);
    }

    #[test]
    #[ignore = "slow"]
    fn the_program_is_written_again_when_the_machines_file_changes() {
        let dir = std::env::temp_dir().join(format!("bedev-machine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("case.part");
        let named = pocket("4.0").replace("units mm\n", "units mm\nmachine \"m.machine\"\n");
        std::fs::write(&path, &named).unwrap();

        // The machine's file is not there when the project is opened.
        let source = Source::open(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        let guard = source.spawn_every(Duration::from_millis(20), move |update| {
            let aside = matches!(
                update,
                Update::Checked(_) | Update::Planning(_) | Update::Finished(_)
            );
            aside || tx.send(update).is_ok()
        });
        let next = || match rx.recv_timeout(WAIT).expect("a part") {
            Update::Part(part) => part,
            other => panic!("expected Part, got {other:?}"),
        };
        let initial = next();
        assert!(matches!(initial.program, Err(NoProgram::File(..))));

        // Made, it is read, with the project's file as it was: the part
        // is the same in all but its program.
        std::fs::write(dir.join("m.machine"), "units furlongs\n").unwrap();
        let made = next();
        assert!(
            matches!(made.program, Err(NoProgram::Reads(..))),
            "{:?}",
            made.program
        );
        assert_eq!(initial.reading, made.reading);
        let kept = initial.shapes.0.iter().zip(&made.shapes.0);
        assert!(kept.into_iter().all(|(a, b)| Arc::ptr_eq(a, b)));
        assert_eq!(initial.text, made.text);

        // Gone again, the program says so.
        std::fs::remove_file(dir.join("m.machine")).unwrap();
        let gone = next();
        assert!(matches!(gone.program, Err(NoProgram::File(..))));

        // While the project's text has a fault, the picture that stays is
        // not handed over again as if it were the file's.
        let broken = named.replace("stepover=4.0", "stepover=");
        std::fs::write(&path, &broken).unwrap();
        let fault = rx.recv_timeout(WAIT).expect("a fault");
        assert!(matches!(fault, Update::Fault(_)), "{fault:?}");
        std::fs::write(dir.join("m.machine"), "units furlongs\n").unwrap();
        // The machine's file is looked at before the project's, so had the
        // picture been handed over it would come before the text mended.
        let mended = named.replace("stepover=4.0", "stepover=5.0");
        std::fs::write(&path, &mended).unwrap();
        let after = next();
        assert_eq!(after.text.text(), mended);
        assert!(
            matches!(after.program, Err(NoProgram::Reads(..))),
            "{:?}",
            after.program
        );

        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "slow"]
    fn watcher_reloads_on_save_reports_faults_and_recovers() {
        let dir = std::env::temp_dir().join(format!("bedev-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("case.part");
        std::fs::write(&path, TWO_RUNS).unwrap();

        let source = Source::open(&path).unwrap();
        assert!(source.part().bare);
        let (tx, rx) = mpsc::channel();
        // What checking says further comes when it is known, between the
        // parts and the faults this follows.
        let guard = source.spawn_every(Duration::from_millis(20), move |update| {
            let aside = matches!(
                update,
                Update::Checked(_) | Update::Planning(_) | Update::Finished(_)
            );
            aside || tx.send(update).is_ok()
        });

        let initial = rx.recv_timeout(WAIT).expect("planned");
        let Update::Part(initial) = initial else {
            panic!("expected Part, got {initial:?}");
        };

        // Edit the second run's stepover (different byte length guarantees a
        // stamp change even on coarse filesystem timestamps).
        let edited = TWO_RUNS.replace("stepover=4.0", "stepover=6.25");
        std::fs::write(&path, &edited).unwrap();
        let first = rx.recv_timeout(WAIT).expect("reloaded");
        let Update::Part(reloaded) = first else {
            panic!("expected Part, got {first:?}");
        };
        assert!(Arc::ptr_eq(&initial.shapes.0[0], &reloaded.shapes.0[0]));
        assert!(Arc::ptr_eq(&initial.shapes.0[1], &reloaded.shapes.0[1]));
        assert_ne!(initial.shapes.0[5], reloaded.shapes.0[5]);

        // Write a syntax fault and check the fault names its line.
        let broken = edited.replace("stepover=6.25", "stepover=bad");
        std::fs::write(&path, &broken).unwrap();
        let second = rx.recv_timeout(WAIT).expect("fault");
        let Update::Fault(fault) = second else {
            panic!("expected Fault, got {second:?}");
        };
        assert!(fault.why.to_string().contains("line "), "{}", fault.why);
        assert!(fault.read.is_none() && fault.bare.is_none());
        // The file's own text comes with it, to be shown as it is.
        assert_eq!(
            fault.unread.as_ref().map(|text| text.text()),
            Some(&*broken)
        );

        // Restore the valid text and check the watcher clears the fault.
        std::fs::write(&path, &edited).unwrap();
        let third = rx.recv_timeout(WAIT).expect("recovered");
        assert!(matches!(third, Update::Part(_)), "{third:?}");

        // A text that reads and cannot be planned comes with its fault.
        let wide = edited.replace("stepover=6.25", "stepover=60");
        std::fs::write(&path, &wide).unwrap();
        let fourth = rx.recv_timeout(WAIT).expect("fault");
        let Update::Fault(fault) = fourth else {
            panic!("expected Fault, got {fourth:?}");
        };
        assert!(matches!(*fault.why, LoadError::Plan(_)), "{}", fault.why);
        let read = fault.read.expect("the text reads");
        assert_eq!(read.text.text(), wide);
        assert_eq!(read.outline.len(), initial.outline.len());
        // The picture of the text that planned stays.
        assert!(fault.unread.is_none() && fault.bare.is_none());

        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_run_its_setup_does_not_reach_is_refused_and_nothing_is_planned() {
        use crate::facts::tests::{MILL, UNDERSIDE};
        use bedev_project::Why;

        let dir = std::env::temp_dir().join(format!("bedev-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mill.machine"), MILL).unwrap();
        let name = dir.join("p.part").display().to_string();
        let mut loaded = Loaded::read(name, UNDERSIDE).unwrap();
        let Err(LoadError::Plan(why)) = loaded.reload(UNDERSIDE) else {
            panic!("it is refused");
        };
        assert!(matches!(why.why, Why::NotReached { .. }), "{why}");
        assert_eq!(why.to_string(), "line 25: setup `Top` does not reach `Belly`: the machine cannot hold the tool along its axis there");
        // Nothing was planned, so nothing says what would be left.
        assert!(loaded.sheet().is_none());
        assert!(loaded.part().bare);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "slow"]
    fn a_text_refused_for_a_run_not_reached_is_asked_again_when_the_machine_changes() {
        use crate::facts::tests::{MILL, UNDERSIDE};
        use bedev_project::Why;

        let dir = std::env::temp_dir().join(format!("bedev-unreached-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.part");
        std::fs::write(&path, UNDERSIDE).unwrap();
        std::fs::write(dir.join("mill.machine"), MILL).unwrap();

        let source = Source::open(&path).unwrap();
        let (tx, rx) = mpsc::channel();
        let guard = source.spawn_every(Duration::from_millis(20), move |update| {
            let aside = matches!(
                update,
                Update::Checked(_) | Update::Planning(_) | Update::Finished(_)
            );
            aside || tx.send(update).is_ok()
        });
        let refused = |update: Update| {
            let Update::Fault(fault) = update else {
                panic!("expected Fault, got {update:?}");
            };
            let LoadError::Plan(why) = &*fault.why else {
                panic!("{}", fault.why);
            };
            assert_eq!(
                why.why,
                Why::NotReached {
                    setup: "Top".to_string(),
                    target: "Belly".to_string()
                }
            );
            // Its statements are shown, the run marked, and nothing of
            // it is planned.
            let read = fault.read.as_ref().expect("the text reads");
            let runs = read.outline.iter().filter(|e| e.placed.line == Line::Run);
            let reached: Vec<_> = runs.map(|e| e.told.reached).collect();
            assert_eq!(reached, [Some(true), Some(false)]);
            assert!(fault.bare.as_ref().is_none_or(|part| part.bare));
        };
        refused(rx.recv_timeout(WAIT).expect("a fault"));

        // With no machine to say which setups reach, planning has it.
        std::fs::remove_file(dir.join("mill.machine")).unwrap();
        let planned = rx.recv_timeout(WAIT).expect("a part");
        assert!(matches!(planned, Update::Part(_)), "{planned:?}");
        // The machine back, the same text is refused again.
        std::fs::write(dir.join("mill.machine"), MILL).unwrap();
        refused(rx.recv_timeout(WAIT).expect("a fault"));

        // The run put in the setup that reaches, it is planned.
        let mended = UNDERSIDE.replace(
            "setup=Top, tool=T1, on=Belly",
            "setup=Under, tool=T1, on=Belly",
        );
        std::fs::write(&path, mended).unwrap();
        let planned = rx.recv_timeout(WAIT).expect("a part");
        assert!(matches!(planned, Update::Part(_)), "{planned:?}");
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
