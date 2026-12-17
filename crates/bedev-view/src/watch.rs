//! Watching a project's file off the drawing thread: when the file changes,
//! the project is read, planned and checked again, keeping the paths of the
//! runs above the first change, and the window is woken with the new part
//! or the fault.

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use bedev_project::{Cut, PlanError, Planned, Project, ProjectError};
use bedev_stock::{Stock, StockError};
use bedev_verify::VerifyError;

use crate::part::{Part, Prior};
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
    /// The project's paths could not be checked.
    Check(VerifyError),
}

/// How deep a gouge or a reposition through material must be to be found,
/// in millimetres.
const TOLERANCE: f64 = 0.01;

impl LoadError {
    pub(crate) fn into_view(self, path: PathBuf) -> ViewError {
        match self {
            LoadError::File(e) => ViewError::File(path, e),
            LoadError::Project(e) => ViewError::Project(path, e),
            LoadError::Stock(e) => ViewError::Stock(path, e),
            LoadError::Plan(e) => ViewError::Plan(path, e),
            LoadError::Check(e) => ViewError::Check(path, e),
        }
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::File(e) => write!(f, "{e}"),
            LoadError::Project(e) => write!(f, "{e}"),
            LoadError::Stock(e) => write!(f, "{e}"),
            LoadError::Plan(e) => write!(f, "{e}"),
            LoadError::Check(e) => write!(f, "{e}"),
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
    Fault(Arc<LoadError>),
}

/// The file's modification time and byte length, polled to detect saves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

/// True when `a` in `old` and `b` in `new` plan to the same path on the same
/// stock and appear under the same stage label.
fn run_same(old: &Project, a: &bedev_project::Run, new: &Project, b: &bedev_project::Run) -> bool {
    if a.setup != b.setup
        || old.setups[a.setup] != new.setups[b.setup]
        || old.tools[a.tool] != new.tools[b.tool]
        || a.how != b.how
        || a.spindle != b.spindle
        || a.coolant != b.coolant
    {
        return false;
    }
    match (a.cut, b.cut) {
        (Cut::Face { on: oa }, Cut::Face { on: ob }) => old.surfaces[oa] == new.surfaces[ob],
        (
            Cut::Pocket {
                floor: oa,
                direction: da,
            },
            Cut::Pocket {
                floor: ob,
                direction: db,
            },
        ) => da == db && old.surfaces[oa] == new.surfaces[ob],
        _ => false,
    }
}

/// How many leading runs of `new` keep the paths and stock already planned
/// for `old`.
fn kept_runs(old: &Project, new: &Project) -> usize {
    if old.stock != new.stock {
        return 0;
    }
    old.runs
        .iter()
        .zip(&new.runs)
        .take_while(|(a, b)| run_same(old, a, new, b))
        .count()
}

/// The last valid project, its planned runs and the view's meshes, held off
/// the drawing thread so reloads reuse everything above the first change.
pub(crate) struct Loaded {
    name: String,
    project: Project,
    blank: Stock,
    planned: Vec<Planned>,
    part: Arc<Part>,
}

impl Loaded {
    pub(crate) fn open(name: String, text: &str) -> Result<Self, LoadError> {
        let project = Project::read(text).map_err(LoadError::Project)?;
        let blank = project.stock().map_err(LoadError::Stock)?;
        let planned = project.plan().map_err(LoadError::Plan)?;
        let found = project
            .check(&planned, TOLERANCE)
            .map_err(LoadError::Check)?;
        let part = Arc::new(Part::of(name.clone(), &project, &blank, &planned, &found));
        Ok(Self {
            name,
            project,
            blank,
            planned,
            part,
        })
    }

    pub(crate) fn part(&self) -> Arc<Part> {
        self.part.clone()
    }

    /// Reads and plans `text`, keeping the runs above the first change. On a
    /// fault, the previous valid project and part remain untouched.
    pub(crate) fn reload(&mut self, text: &str) -> Result<(Arc<Part>, usize), LoadError> {
        let project = Project::read(text).map_err(LoadError::Project)?;
        let same_stock = self.project.stock == project.stock;
        let blank = if same_stock {
            self.blank.clone()
        } else {
            project.stock().map_err(LoadError::Stock)?
        };
        let kept = kept_runs(&self.project, &project);
        let planned = project
            .plan_from(self.planned[..kept].to_vec())
            .map_err(LoadError::Plan)?;
        let found = project
            .check(&planned, TOLERANCE)
            .map_err(LoadError::Check)?;
        let part = Arc::new(Part::update(
            self.name.clone(),
            &project,
            &blank,
            &planned,
            &found,
            Some(Prior {
                part: &self.part,
                same_stock,
                kept_runs: kept,
            }),
        ));
        self.project = project;
        self.blank = blank;
        self.planned = planned;
        self.part = part.clone();
        Ok((part, kept))
    }
}

/// A project file already read once, ready to be watched for saves.
pub(crate) struct Source {
    path: PathBuf,
    text: String,
    stamp: Option<Stamp>,
    loaded: Loaded,
}

impl Source {
    pub(crate) fn open(path: &Path) -> Result<Self, ViewError> {
        let at = || path.to_path_buf();
        let stamp = stamp(path);
        let text = std::fs::read_to_string(path).map_err(|e| ViewError::File(at(), e))?;
        let loaded =
            Loaded::open(path.display().to_string(), &text).map_err(|e| e.into_view(at()))?;
        Ok(Self {
            path: at(),
            text,
            stamp,
            loaded,
        })
    }

    pub(crate) fn part(&self) -> Arc<Part> {
        self.loaded.part()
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
            let mut seen_stamp = self.stamp;
            let mut seen_text = Some(self.text);
            let mut io_faulted = false;

            while !flag.load(Ordering::Relaxed) {
                thread::park_timeout(poll);
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let current = stamp(&self.path);
                if current == seen_stamp && !io_faulted {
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
                        let update = match self.loaded.reload(&text) {
                            Ok((part, _)) => Update::Part(part),
                            Err(err) => Update::Fault(Arc::new(err)),
                        };
                        if !send(update) {
                            break;
                        }
                    }
                    Err((read_stamp, err)) => {
                        seen_stamp = read_stamp;
                        if !io_faulted {
                            io_faulted = true;
                            seen_text = None;
                            if !send(Update::Fault(Arc::new(LoadError::File(err)))) {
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
    use std::sync::mpsc;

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
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb,
           feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    #[test]
    fn kept_runs_keeps_runs_above_the_first_change_and_drops_affected_ones() {
        let base = Project::read(TWO_RUNS).unwrap();

        // Changing the second run's stepover keeps the first run.
        let step = Project::read(&TWO_RUNS.replace("stepover=4.0", "stepover=5.0")).unwrap();
        assert_eq!(kept_runs(&base, &step), 1);

        // Changing a surface used only by the second run keeps the first run.
        let floor = Project::read(&TWO_RUNS.replace("origin=0 0 -5", "origin=0 0 -6")).unwrap();
        assert_eq!(kept_runs(&base, &floor), 1);

        // Changing the first run's stepover drops both.
        let first = Project::read(&TWO_RUNS.replace("stepover=6.0", "stepover=7.0")).unwrap();
        assert_eq!(kept_runs(&base, &first), 0);

        // Changing the stock drops all runs.
        let stock = Project::read(&TWO_RUNS.replace("h=20", "h=25")).unwrap();
        assert_eq!(kept_runs(&base, &stock), 0);

        // Changing a tool declared after the first run drops the first run too.
        let tool = Project::read(&TWO_RUNS.replace("dia=10.0", "dia=8.0")).unwrap();
        assert_eq!(kept_runs(&base, &tool), 0);

        // Adding a comment shifts line numbers without invalidating any run.
        let comment = Project::read(&format!("# note\n{TWO_RUNS}")).unwrap();
        assert_eq!(kept_runs(&base, &comment), 2);
    }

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
    fn watcher_reloads_on_save_reports_faults_and_recovers() {
        let dir = std::env::temp_dir().join(format!("bedev-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("case.part");
        std::fs::write(&path, TWO_RUNS).unwrap();

        let source = Source::open(&path).unwrap();
        let initial = source.part();
        let (tx, rx) = mpsc::channel();
        let guard = source.spawn_every(Duration::from_millis(20), move |u| tx.send(u).is_ok());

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
        let Update::Fault(err) = second else {
            panic!("expected Fault, got {second:?}");
        };
        assert!(err.to_string().contains("line "), "{err}");

        // Restore the valid text and check the watcher clears the fault.
        std::fs::write(&path, &edited).unwrap();
        let third = rx.recv_timeout(Duration::from_secs(10)).expect("recovered");
        assert!(matches!(third, Update::Part(_)), "{third:?}");

        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
