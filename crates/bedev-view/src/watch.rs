//! Watching a project's file off the drawing thread: when the file changes,
//! the project is read, planned and checked again, keeping the paths of the
//! runs above the first change, and the window is woken with the new part
//! or the fault. What of checking costs most is measured after the part is
//! handed over, and handed over when it is known.

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use bedev_project::{
    kept_findings, kept_runs, Checks, PlanError, Planned, Project, ProjectError, RunReport,
};
use bedev_stock::{Stock, StockError};
use bedev_verify::{Leftover, VerifyError};

use crate::edit::Done;
use crate::file::{FileError, Opened};
use crate::ladder::Made;
use crate::lines::Numbered;
use crate::outline::{self, Entry};
use crate::part::{Part, Prior};
use crate::program::Program;
use crate::report::Checked;
use crate::ViewError;

/// How often the watcher checks the file's modification time and size.
const POLL: Duration = Duration::from_millis(100);

/// Pause before reading again when an editor is mid-save.
const SETTLE: Duration = Duration::from_millis(25);

/// Attempts to read a changed file before reporting an I/O fault or empty file.
const RETRIES: usize = 3;

/// Why a project's file could not be read or planned.
#[derive(Debug)]
pub enum LoadError {
    /// The file could not be opened or read.
    File(std::io::Error),
    /// The project's text does not read.
    Project(ProjectError),
    /// The project's stock could not be made.
    Stock(StockError),
    /// A run of the project could not be planned.
    Plan(PlanError),
}

/// How deep a gouge or a reposition through material must be to be found,
/// in millimetres.
const TOLERANCE: f64 = 0.01;

/// One thing checking says of a run: what asks for it, and whether a
/// report has it.
type Piece = (Checks, fn(&RunReport) -> bool);

/// What checking says of a run, in the order it is measured for every
/// run in turn: what the run did that it should not have, then where its
/// tool above the flutes went into material, then how much of the tool
/// was in the cut. What is left standing is measured after the first.
const PIECES: [Piece; 3] = [
    (
        Checks {
            findings: true,
            ..Checks::NONE
        },
        |run| run.findings.is_some(),
    ),
    (
        Checks {
            body: true,
            ..Checks::NONE
        },
        |run| run.body.is_some(),
    ),
    (
        Checks {
            engagement: true,
            ..Checks::NONE
        },
        |run| run.engagement.is_some(),
    ),
];

impl LoadError {
    pub(crate) fn into_view(self, path: PathBuf) -> ViewError {
        match self {
            LoadError::File(e) => ViewError::File(path, e),
            LoadError::Project(e) => ViewError::Project(path, e),
            LoadError::Stock(e) => ViewError::Stock(path, e),
            LoadError::Plan(e) => ViewError::Plan(path, e),
        }
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::File(e) => write!(f, "the project's file could not be read: {e}"),
            LoadError::Project(e) => write!(f, "{e}"),
            LoadError::Stock(e) => write!(f, "{e}"),
            LoadError::Plan(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// What the watcher sends the event loop when the file changes.
#[derive(Debug)]
pub(crate) enum Update {
    /// The file read and planned cleanly.
    Part(Arc<Part>),
    /// The file could not be read or planned; the last picture stays.
    Fault(Faulted),
    /// More of what checking says of the part last handed over is known.
    Checked(Arc<Checked>),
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
    /// What the window asked for of a file could not be done.
    Unopened(Arc<FileError>),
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
    pub outline: Vec<Entry>,
}

impl Unplanned {
    /// The text and its statements. Nothing when the text does not read.
    pub(crate) fn of(text: &str) -> Option<Self> {
        let project = Project::read(text).ok()?;
        Some(Self {
            text: Numbered::of(text.to_string()),
            outline: outline::unplanned(&project),
        })
    }
}

/// The file's modification time and byte length, polled to detect saves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

/// The machine's file a project names, beside the project's file `name`,
/// and what it is stamped: what tells when either changes.
type Machine = (Option<PathBuf>, Option<Stamp>);

fn machine_stamp(name: &str, project: &Project) -> Machine {
    let machine = project
        .machine
        .as_ref()
        .map(|machine| Path::new(name).with_file_name(machine));
    let stamped = machine.as_deref().and_then(stamp);
    (machine, stamped)
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

/// The last valid project, its planned runs and the view's meshes, held off
/// the drawing thread so reloads reuse everything above the first change.
pub(crate) struct Loaded {
    name: String,
    project: Project,
    /// The project's blank. Nothing when it could not be made, which is
    /// only so while nothing is planned.
    blank: Option<Stock>,
    /// True while no text of the project has been planned: the project
    /// held is the one last read, and the part is bare.
    unplanned: bool,
    /// The machine's file as it was just before the program of the part
    /// was written from it, so that no change to it since goes unseen.
    machine: Machine,
    planned: Vec<Planned>,
    part: Arc<Part>,
    /// What checking says of each run, as far as it is known.
    reports: Vec<RunReport>,
    /// What is left standing after the last run, once it is measured.
    leftover: Option<Leftover>,
    /// Why what checking says could not be measured further, if so.
    failed: Option<VerifyError>,
}

impl Loaded {
    /// A text read and planned. One that cannot be planned is refused.
    #[cfg(test)]
    pub(crate) fn open(name: String, text: &str) -> Result<Self, LoadError> {
        match Self::read(name, text)? {
            (loaded, None) => Ok(loaded),
            (_, Some(why)) => Err(why),
        }
    }

    /// A text read, and planned if it can be. One that reads and cannot
    /// be planned is held with nothing planned, and comes with why. Only a
    /// text that does not read is refused.
    pub(crate) fn read(name: String, text: &str) -> Result<(Self, Option<LoadError>), LoadError> {
        let project = Project::read(text).map_err(LoadError::Project)?;
        let machine = machine_stamp(&name, &project);
        let (blank, planned, why) = match project.stock() {
            Err(why) => (None, Vec::new(), Some(LoadError::Stock(why))),
            Ok(blank) => match project.plan() {
                Ok(planned) => (Some(blank), planned, None),
                Err(why) => (Some(blank), Vec::new(), Some(LoadError::Plan(why))),
            },
        };
        let part = match (&blank, &why) {
            (Some(blank), None) => Part::of(name.clone(), text, &project, blank, &planned),
            _ => Part::bare(name.clone(), text, &project, blank.as_ref()),
        };
        let reports = vec![RunReport::default(); planned.len()];
        let loaded = Self {
            name,
            project,
            blank,
            unplanned: why.is_some(),
            machine,
            planned,
            part: Arc::new(part),
            reports,
            leftover: None,
            failed: None,
        };
        Ok((loaded, why))
    }

    /// Holds a text that reads and could not be planned in the place of
    /// one that was not planned either, and gives its bare part. Nothing
    /// once a text has been planned, whose picture stays, or when the text
    /// does not read.
    pub(crate) fn rebare(&mut self, text: &str) -> Option<Arc<Part>> {
        if !self.unplanned {
            return None;
        }
        let project = Project::read(text).ok()?;
        let blank = project.stock().ok();
        let part = Part::bare(self.name.clone(), text, &project, blank.as_ref());
        self.project = project;
        self.blank = blank;
        self.part = Arc::new(part);
        Some(self.part.clone())
    }

    /// What checking says of the part, as far as it is known.
    pub(crate) fn checked(&self) -> Checked {
        Checked {
            of: self.part.clone(),
            runs: self.reports.clone(),
            leftover: self.leftover.clone(),
            failed: self.failed.clone(),
        }
    }

    /// Measures one more thing checking has yet to say of the part, in
    /// the order of [`PIECES`], one thing of one run at a time. True when
    /// something was measured, and false when nothing is left to measure
    /// or measuring has failed.
    pub(crate) fn measure(&mut self) -> bool {
        if self.failed.is_some() || self.unplanned {
            return false;
        }
        let (project, planned) = (&self.project, &self.planned);
        for (at, (asked, known)) in PIECES.into_iter().enumerate() {
            // What is left standing costs little, and is measured as soon
            // as what was found is known.
            if at == 1 && self.leftover.is_none() {
                let asked = Checks {
                    leftover: true,
                    ..Checks::NONE
                };
                match project.report_from(planned, self.reports.clone(), asked, TOLERANCE) {
                    Ok(report) => self.leftover = report.leftover,
                    Err(why) => self.failed = Some(why),
                }
                return true;
            }
            let Some(run) = self.reports.iter().position(|run| !known(run)) else {
                continue;
            };
            // A report goes as far as the paths it is given, and makes
            // what it is asked for of every run it lacks it for: here the
            // one run.
            let upto = (run + 1).min(planned.len());
            let kept = self.reports[..upto].to_vec();
            match project.report_from(&planned[..upto], kept, asked, TOLERANCE) {
                Ok(report) => self.reports[..upto].clone_from_slice(&report.runs),
                Err(why) => self.failed = Some(why),
            }
            return true;
        }
        false
    }

    pub(crate) fn part(&self) -> Arc<Part> {
        self.part.clone()
    }

    /// True when the machine's file is no longer what it was when the
    /// program was written from it: it changed, was made or went.
    pub(crate) fn machine_changed(&self) -> bool {
        machine_stamp(&self.name, &self.project) != self.machine
    }

    /// Writes the program again from the machine's file as it now is,
    /// and gives the part with it: the same stages and paths, so nothing
    /// played or found is lost. Nothing while no run is planned.
    pub(crate) fn reprogram(&mut self) -> Option<Arc<Part>> {
        self.machine = machine_stamp(&self.name, &self.project);
        if self.unplanned {
            return None;
        }
        let program = Program::of(Path::new(&self.name), &self.project, &self.planned);
        self.part = Arc::new(self.part.with_program(program));
        Some(self.part.clone())
    }

    /// The fault of a text that was read from the file and refused by
    /// [`Loaded::reload`], with what of the text there is to show.
    pub(crate) fn faulted(&mut self, why: LoadError, text: &str) -> Faulted {
        let read = Unplanned::of(text).map(Arc::new);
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
    pub(crate) fn reload(&mut self, text: &str) -> Result<(Arc<Part>, usize), LoadError> {
        let project = Project::read(text).map_err(LoadError::Project)?;
        // Nothing of a project that was never planned is kept.
        let held = self.blank.as_ref().filter(|_| !self.unplanned);
        let same_stock = held.is_some() && self.project.stock == project.stock;
        let blank = match held {
            Some(blank) if same_stock => blank.clone(),
            _ => project.stock().map_err(LoadError::Stock)?,
        };
        let (kept, checked) = if self.unplanned {
            (0, 0)
        } else {
            let kept = kept_runs(&self.project, &project).min(self.planned.len());
            (kept, kept_findings(&self.project, &project))
        };
        let planned = project
            .plan_from(self.planned[..kept].to_vec())
            .map_err(LoadError::Plan)?;
        // What was said of the runs that are what they were is kept, how
        // much of the tool was in the cut with the rest.
        let checked = checked.min(self.reports.len());
        let mut reports = self.reports[..checked.min(planned.len())].to_vec();
        reports.resize_with(planned.len(), RunReport::default);
        let machine = machine_stamp(&self.name, &project);
        let prior = (!self.unplanned).then_some(Prior {
            part: &self.part,
            same_stock,
            kept_runs: kept,
        });
        let part = Arc::new(Part::update(
            self.name.clone(),
            text,
            &project,
            &blank,
            &planned,
            prior,
        ));
        self.project = project;
        self.blank = Some(blank);
        self.machine = machine;
        self.unplanned = false;
        self.planned = planned;
        self.part = part.clone();
        self.reports = reports;
        self.leftover = None;
        self.failed = None;
        Ok((part, kept))
    }
}

/// A project file already read once, ready to be watched for saves.
pub(crate) struct Source {
    path: PathBuf,
    text: String,
    stamp: Option<Stamp>,
    loaded: Loaded,
    /// Why the text could not be planned, when it reads and could not.
    why: Option<Arc<LoadError>>,
}

impl Source {
    /// Reads a project's file. A text that reads is opened whether or not
    /// it can be planned, so that what stops it can be mended; a file
    /// that cannot be read, and a text that does not read, are refused.
    pub(crate) fn open(path: &Path) -> Result<Self, ViewError> {
        let at = || path.to_path_buf();
        let stamp = stamp(path);
        let text = std::fs::read_to_string(path).map_err(|e| ViewError::File(at(), e))?;
        let (loaded, why) =
            Loaded::read(path.display().to_string(), &text).map_err(|e| e.into_view(at()))?;
        Ok(Self {
            path: at(),
            text,
            stamp,
            loaded,
            why: why.map(Arc::new),
        })
    }

    /// The fault the project was opened with, when its text reads and
    /// could not be planned: why, and the text with its statements.
    pub(crate) fn faulted(&self) -> Option<Faulted> {
        let why = self.why.clone()?;
        let read = Unplanned::of(&self.text).map(Arc::new);
        Some(Faulted {
            why,
            unread: None,
            read,
            bare: None,
        })
    }

    pub(crate) fn part(&self) -> Arc<Part> {
        self.loaded.part()
    }

    /// The project's file.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Starts the background thread that polls the file and hands each
    /// reload or fault to `send`. Stops when the returned [`Guard`] is
    /// dropped or `send` returns `false`.
    pub(crate) fn spawn(self, send: impl FnMut(Update) -> bool + Send + 'static) -> Guard {
        self.spawn_every(POLL, send)
    }

    fn spawn_every(
        mut self,
        poll: Duration,
        mut send: impl FnMut(Update) -> bool + Send + 'static,
    ) -> Guard {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = thread::spawn(move || {
            // Once it is told to stop it hands nothing more over.
            let told = flag.clone();
            let mut send = move |update| !told.load(Ordering::Relaxed) && send(update);
            let mut seen_stamp = self.stamp;
            let mut seen_text = Some(self.text);
            let mut io_faulted = false;
            // True while checking has more to say of the part handed over.
            let mut owed = true;
            // True while the part handed over is of the text the file holds.
            let mut current = self.why.is_none();

            while !flag.load(Ordering::Relaxed) {
                // What is owed is measured a piece at a time, and the file
                // is looked at between two pieces.
                if owed {
                    owed = self.loaded.measure();
                    if owed && !send(Update::Checked(Arc::new(self.loaded.checked()))) {
                        break;
                    }
                } else {
                    thread::park_timeout(poll);
                }
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                // The machine's file is no part of the project's text, and
                // the program is written from it: when it changes, is made
                // or goes, the program is written again.
                if self.loaded.machine_changed() {
                    if let Some(part) = self.loaded.reprogram().filter(|_| current) {
                        let known = Arc::new(self.loaded.checked());
                        if !send(Update::Part(part)) || !send(Update::Checked(known)) {
                            break;
                        }
                    }
                }
                if stamp(&self.path) == seen_stamp && !io_faulted {
                    continue;
                }
                match read_settled(&self.path, &flag) {
                    Ok((read_stamp, text)) => {
                        seen_stamp = read_stamp;
                        let recovered = io_faulted;
                        io_faulted = false;
                        if seen_text.as_deref() == Some(text.as_str()) && !recovered {
                            continue;
                        }
                        seen_text = Some(text.clone());
                        let reloaded = self.loaded.reload(&text);
                        current = reloaded.is_ok();
                        let update = match reloaded {
                            Ok((part, _)) => {
                                // What is known of the runs that are what
                                // they were comes with the part.
                                owed = true;
                                let known = Arc::new(self.loaded.checked());
                                if !send(Update::Part(part)) {
                                    break;
                                }
                                Update::Checked(known)
                            }
                            Err(err) => Update::Fault(self.loaded.faulted(err, &text)),
                        };
                        if !send(update) {
                            break;
                        }
                    }
                    Err((read_stamp, err)) => {
                        seen_stamp = read_stamp;
                        if !io_faulted {
                            io_faulted = true;
                            current = false;
                            seen_text = None;
                            let gone = Faulted {
                                why: Arc::new(LoadError::File(err)),
                                unread: None,
                                read: None,
                                bare: None,
                            };
                            if !send(Update::Fault(gone)) {
                                break;
                            }
                        }
                    }
                }
            }
        });
        Guard {
            stop,
            thread: Some(thread),
        }
    }
}

/// Reads `path`, retrying briefly when an editor is replacing or truncating
/// the file mid-save.
fn read_settled(
    path: &Path,
    stop: &AtomicBool,
) -> Result<(Option<Stamp>, String), (Option<Stamp>, std::io::Error)> {
    for attempt in 0..RETRIES {
        let before = stamp(path);
        match std::fs::read_to_string(path) {
            Ok(text) if !text.is_empty() || attempt + 1 == RETRIES => return Ok((before, text)),
            Ok(_) => {}
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::NotFound | ErrorKind::PermissionDenied
                ) && attempt + 1 < RETRIES => {}
            Err(err) => return Err((before, err)),
        }
        if stop.load(Ordering::Relaxed) {
            return match std::fs::read_to_string(path) {
                Ok(text) => Ok((before, text)),
                Err(err) => Err((before, err)),
            };
        }
        thread::park_timeout(SETTLE);
    }
    unreachable!()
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
}

impl Watching {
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
        self.guard = Some(source.spawn(send));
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
    use crate::program::NoProgram;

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
        let wait = Duration::from_secs(20);
        let mut watching = Watching::default();
        watching.switch(Source::open(&first).unwrap(), send(names.clone()));
        std::fs::write(&first, text(51)).unwrap();
        assert_eq!(
            read.recv_timeout(wait).unwrap(),
            first.display().to_string()
        );

        // Once the second is watched a save of the first is nothing, and
        // a save of the second is read.
        watching.switch(Source::open(&second).unwrap(), send(names.clone()));
        std::fs::write(&first, text(52)).unwrap();
        thread::sleep(POLL * 4);
        std::fs::write(&second, text(61)).unwrap();
        assert_eq!(
            read.recv_timeout(wait).unwrap(),
            second.display().to_string()
        );
        thread::sleep(POLL * 4);
        assert!(read.try_recv().is_err());
        drop(watching);
        let _ = std::fs::remove_dir_all(&dir);
    }
    use std::sync::mpsc;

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

        let (mut loaded, why) = Loaded::read("p.part".to_string(), &wide).unwrap();
        assert!(matches!(why, Some(LoadError::Plan(_))), "{why:?}");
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
        let (mut loaded, why) = Loaded::read("p.part".to_string(), &pocket("60")).unwrap();
        assert!(why.is_some());
        let bare = loaded.part();
        let (part, kept) = loaded.reload(&pocket("4.0")).unwrap();
        assert_eq!(kept, 0);
        assert!(!part.bare && part.stages.len() == 2);
        // Nothing of the bare part's shapes is taken for the stock's.
        assert!(!Arc::ptr_eq(&bare.shapes.0[0], &part.shapes.0[0]));
        assert!(loaded.measure());
        // Broken again, the picture that planned stays.
        let fault = loaded.faulted(LoadError::File(ErrorKind::Other.into()), &pocket("60"));
        assert!(fault.bare.is_none() && fault.read.is_some());
        assert!(Arc::ptr_eq(&part, &loaded.part()));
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
        let whole = loaded.checked();
        assert!(!loaded.measure());
        // It is what a report of everything says.
        let all = loaded
            .project
            .report(&loaded.planned, Checks::ALL, TOLERANCE)
            .unwrap();
        assert_eq!(all.leftover, whole.leftover);
        assert_eq!(all.runs, loaded.reports);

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
            .project
            .report(&loaded.planned, Checks::ALL, TOLERANCE)
            .unwrap();
        assert_eq!(all.runs, loaded.checked().runs);
        assert_eq!(all.leftover, loaded.checked().leftover);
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
        let initial = source.part();
        assert!(matches!(initial.program, Err(NoProgram::File(..))));
        let (tx, rx) = mpsc::channel();
        let guard = source.spawn_every(Duration::from_millis(20), move |update| {
            matches!(update, Update::Checked(_)) || tx.send(update).is_ok()
        });
        let next = || match rx.recv_timeout(Duration::from_secs(10)).expect("a part") {
            Update::Part(part) => part,
            other => panic!("expected Part, got {other:?}"),
        };

        // Made, it is read, with the project's file as it was: the part
        // is the same in all but its program.
        std::fs::write(dir.join("m.machine"), "units furlongs\n").unwrap();
        let made = next();
        assert!(
            matches!(made.program, Err(NoProgram::Reads(..))),
            "{:?}",
            made.program
        );
        assert!(Arc::ptr_eq(&initial.shapes, &made.shapes));
        assert_eq!(initial.text, made.text);

        // Gone again, the program says so.
        std::fs::remove_file(dir.join("m.machine")).unwrap();
        let gone = next();
        assert!(matches!(gone.program, Err(NoProgram::File(..))));

        // While the project's text has a fault, the picture that stays is
        // not handed over again as if it were the file's.
        let broken = named.replace("stepover=4.0", "stepover=");
        std::fs::write(&path, &broken).unwrap();
        let fault = rx.recv_timeout(Duration::from_secs(10)).expect("a fault");
        assert!(matches!(fault, Update::Fault(_)), "{fault:?}");
        std::fs::write(dir.join("m.machine"), "units furlongs\n").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());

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
        let initial = source.part();
        let (tx, rx) = mpsc::channel();
        // What checking says further comes when it is known, between the
        // parts and the faults this follows.
        let guard = source.spawn_every(Duration::from_millis(20), move |update| {
            matches!(update, Update::Checked(_)) || tx.send(update).is_ok()
        });

        // Edit the second run's stepover (different byte length guarantees a
        // stamp change even on coarse filesystem timestamps).
        let edited = TWO_RUNS.replace("stepover=4.0", "stepover=6.25");
        std::fs::write(&path, &edited).unwrap();
        let first = rx.recv_timeout(Duration::from_secs(10)).expect("reloaded");
        let Update::Part(reloaded) = first else {
            panic!("expected Part, got {first:?}");
        };
        assert!(Arc::ptr_eq(&initial.shapes.0[0], &reloaded.shapes.0[0]));
        assert!(Arc::ptr_eq(&initial.shapes.0[1], &reloaded.shapes.0[1]));
        assert_ne!(initial.shapes.0[5], reloaded.shapes.0[5]);

        // Write a syntax fault and check the fault names its line.
        let broken = edited.replace("stepover=6.25", "stepover=bad");
        std::fs::write(&path, &broken).unwrap();
        let second = rx.recv_timeout(Duration::from_secs(10)).expect("fault");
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
        let third = rx.recv_timeout(Duration::from_secs(10)).expect("recovered");
        assert!(matches!(third, Update::Part(_)), "{third:?}");

        // A text that reads and cannot be planned comes with its fault.
        let wide = edited.replace("stepover=6.25", "stepover=60");
        std::fs::write(&path, &wide).unwrap();
        let fourth = rx.recv_timeout(Duration::from_secs(10)).expect("fault");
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
}
