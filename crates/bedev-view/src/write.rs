//! Writing the project's file off the thread that draws: a change is made
//! to the text, what it makes is asked whether planning would refuse it,
//! and the file is replaced whole if it still holds what the change was
//! made to.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use bedev_machine::Machine;
use bedev_project::{PlanError, Project, Why};

use crate::caught::caught;
use crate::edit::{self, Done, Job, Refused};
use crate::outline;

/// Attempts to put the new file in the old one's place while something
/// else has the old one open.
const RETRIES: usize = 5;

/// Pause between two such attempts.
const SETTLE: Duration = Duration::from_millis(20);

/// Where the new text is written before it takes the file's place: a file
/// beside it.
fn beside(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(format!(".{}.tmp", std::process::id()));
    path.with_file_name(name)
}

/// Replaces the file's text with `text`, byte for byte, if the file holds
/// exactly `held`. The new text is written to a file beside it, which then
/// takes its place, so the file is never seen half written.
pub fn replace(path: &Path, held: &str, text: &str) -> Result<(), Refused> {
    let on_disk = std::fs::read(path).map_err(Refused::File)?;
    if on_disk != held.as_bytes() {
        return Err(Refused::Changed);
    }
    let new = beside(path);
    let written = (|| {
        let mut file = std::fs::File::create(&new)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        let mut attempts = 1;
        loop {
            match std::fs::rename(&new, path) {
                Err(e) if e.kind() == ErrorKind::PermissionDenied && attempts < RETRIES => {
                    attempts += 1;
                    thread::sleep(SETTLE);
                }
                tried => return tried,
            }
        }
    })();
    written.map_err(|e| {
        let _ = std::fs::remove_file(&new);
        Refused::File(e)
    })
}

/// Every run of `project` that [`Project::sound`] refuses, each asked
/// alone, in the runs' order: with `machine`, those in a setup that does
/// not reach what they are pointed at among them.
fn refused_runs(project: &Project, machine: Option<&Machine>) -> Vec<PlanError> {
    if project.sound(machine).is_ok() {
        return Vec::new();
    }
    let mut one = project.clone();
    let alone = |run: &bedev_project::Run| {
        one.runs = vec![run.clone()];
        one.sound(machine).err()
    };
    project.runs.iter().filter_map(alone).collect()
}

/// What a text that reads is refused for before it is written to the
/// project's file `path`, in the place of `base`: the first of its runs
/// that [`Project::sound`] refuses, with the machine the text names where
/// its file reads, for a reason it refuses no run of `base` for. So a
/// change is refused when it stops a run being planned, or puts one in a
/// setup that does not reach it, and a text that had such a run already
/// may still be changed, and mended a run at a time. A change to which
/// machine the project names is not asked which setups reach: no run was
/// put anywhere by it, and what the machine does not reach is said once
/// the text is read. Nothing for a text that does not read, which is
/// refused where it is made.
fn unsound(path: &Path, base: &str, text: &str) -> Option<Refused> {
    let project = Project::read(text).ok()?;
    let before = Project::read(base).ok();
    let same = before
        .as_ref()
        .is_some_and(|before| before.machine == project.machine);
    let machine = same
        .then(|| crate::program::load_machine(path, &project).ok())
        .flatten();
    let after = refused_runs(&project, machine.as_ref());
    if after.is_empty() {
        return None;
    }
    let before = before.map(|base| refused_runs(&base, machine.as_ref()));
    let mut had: Vec<Why> = before.into_iter().flatten().map(|e| e.why).collect();
    let fault = after.into_iter().find(|fault| {
        // Each reason the text before had is one run's.
        let was = had.iter().position(|why| *why == fault.why);
        was.map(|at| had.swap_remove(at)).is_none()
    })?;
    let entries = outline::unplanned(&project);
    let run = entries.iter().find(|entry| {
        let placed = &entry.placed;
        (placed.first..=placed.last).contains(&fault.line)
    });
    let said = match run {
        Some(run) => edit::named(&fault, run),
        None => fault.to_string(),
    };
    Some(Refused::Unsound { fault, said })
}

/// Tries a job on the project's file: makes its change, asks whether what
/// comes of it would be refused before it is planned, as [`unsound`]
/// says, and writes it if not. A change that leaves the text as it is
/// writes nothing.
pub fn run(path: &Path, job: Job) -> Done {
    run_with(path, job, Job::text)
}

/// As [`run`], with the text the job's change makes given by `text`. A
/// change that panics while it is made or written is refused as that.
fn run_with(path: &Path, job: Job, text: fn(&Job) -> Result<String, Refused>) -> Done {
    let wrote = caught(|| {
        let text = text(&job)?;
        if text != job.base {
            if let Some(refused) = unsound(path, &job.base, &text).filter(|_| job.change.asked()) {
                return Err(refused);
            }
            replace(path, &job.base, &text)?;
        }
        Ok(text)
    });
    let wrote = wrote.unwrap_or_else(|panicked| Err(Refused::Panicked(panicked)));
    Done { job, wrote }
}

/// The thread that tries jobs on one project's file.
pub struct Writer {
    jobs: Option<mpsc::Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    /// Starts the thread. Each job handed to it is tried in turn and
    /// given to `send` once done.
    pub fn spawn(path: PathBuf, mut send: impl FnMut(Done) + Send + 'static) -> Self {
        let (jobs, asked) = mpsc::channel();
        let thread = thread::spawn(move || {
            for job in asked {
                send(run(&path, job));
            }
        });
        Self {
            jobs: Some(jobs),
            thread: Some(thread),
        }
    }

    pub fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            // The thread ends only when this is dropped.
            let _ = jobs.send(job);
        }
    }
}

/// Jobs already handed over are finished before the thread is let go.
impl Drop for Writer {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of this test's own, under the system's.
    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bedev-write-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_file_holds_exactly_the_new_text_and_nothing_is_left_beside_it() {
        let dir = dir("exact");
        let path = dir.join("a.part");
        // Line ends of both kinds, a mark at the front and no line end at
        // the back all stay as they are given.
        let held = "\u{feff}units mm\r\nstock Box(w=1)\r\n# done";
        let text = "\u{feff}units mm\r\nstock Box(w=25)\n# done\r\n";
        std::fs::write(&path, held).unwrap();

        replace(&path, held, text).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), text.as_bytes());
        assert_eq!(names(&dir), ["a.part"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_holds_something_else_is_left_alone() {
        let dir = dir("changed");
        let path = dir.join("a.part");
        std::fs::write(&path, "units mm\r\n").unwrap();

        // The same text with another line end is another text.
        let refused = replace(&path, "units mm\n", "units inch\n");
        assert!(matches!(refused, Err(Refused::Changed)), "{refused:?}");
        assert_eq!(std::fs::read(&path).unwrap(), b"units mm\r\n");
        assert_eq!(names(&dir), ["a.part"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_gone_is_not_made() {
        let dir = dir("gone");
        let path = dir.join("a.part");
        let refused = replace(&path, "", "units mm\n");
        assert!(matches!(refused, Err(Refused::File(_))), "{refused:?}");
        assert!(names(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_change_that_panics_is_refused_and_the_file_is_left_as_it_was() {
        use crate::edit::{Change, Step};

        let dir = dir("panics");
        let path = dir.join("a.part");
        std::fs::write(&path, "one").unwrap();
        let job = Job {
            base: "one".to_string(),
            change: Change::Undo(Step {
                text: "two".to_string(),
                chosen: None,
            }),
        };
        let done = run_with(&path, job.clone(), |_| panic!("the change went wrong"));
        assert_eq!(done.job, job);
        let Err(Refused::Panicked(why)) = &done.wrote else {
            panic!("{:?}", done.wrote);
        };
        assert!(why.to_string().contains("the change went wrong"), "{why}");
        assert_eq!(std::fs::read(&path).unwrap(), b"one");
        // The next change is written as any other.
        assert!(run(&path, job).wrote.is_ok());
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_thread_tries_each_job_in_turn_and_finishes_before_it_is_let_go() {
        use crate::edit::{Change, Step};

        let dir = dir("thread");
        let path = dir.join("a.part");
        std::fs::write(&path, "one").unwrap();
        let put = |base: &str, text: &str| Job {
            base: base.to_string(),
            change: Change::Undo(Step {
                text: text.to_string(),
                chosen: None,
            }),
        };
        let (done, tried) = mpsc::channel();
        let writer = Writer::spawn(path.clone(), move |d| done.send(d).unwrap());
        writer.send(put("one", "two"));
        writer.send(put("one", "three"));
        writer.send(put("two", "four"));
        drop(writer);

        let wrote: Vec<_> = tried.iter().map(|done| done.wrote.is_ok()).collect();
        assert_eq!(wrote, [true, false, true]);
        assert_eq!(std::fs::read(&path).unwrap(), b"four");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
