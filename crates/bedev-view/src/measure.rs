//! Measuring what checking says of a part, on threads of its own: what is
//! known so far is handed over each time more of it is.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use bedev_project::{Planned, Project, RunReport};
use bedev_session::{Checking, SoFar};
use bedev_verify::AirStretches;

use crate::part::Part;
use crate::report::{Checked, SetupSheet, Sheets};
use crate::watch::Update;

/// Why no more of what checking says could be measured.
pub use bedev_session::Unmeasured;

/// The most pieces that are measured at once, under the most threads core
/// work takes at once, which leaves the rest for drawing.
const WORKERS: usize = 8;

/// What is shown of what checking says: the part it is said of, and the
/// setups' sheets of that part's programs.
struct Shown {
    /// The part it is said of.
    of: Arc<Part>,
    /// The setups' sheets, once all they say is known, of the programs
    /// of the part this is said of.
    sheets: Option<Arc<Sheets>>,
}

/// A part's project with its runs planned, and what checking says of it as
/// far as it is known.
pub struct Sheet {
    /// What checking says, measured a piece at a time.
    checking: Checking,
    /// Looked at and changed only while nothing more is put into what
    /// checking says, so that the two are always said together.
    shown: Mutex<Shown>,
}

/// What a lock holds, whatever became of the thread that held it last.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Sheet {
    /// `runs` is what is known of each run already, and what it lacks is
    /// measured a piece at a time, as [`Checking::of`] orders the
    /// pieces. How much of the runs' cutting meets no material is
    /// measured last, and with it known the setups' sheets are made:
    /// `air` is that for the first runs, as it was measured for a project
    /// whose stock and first runs were what these are, and only the rest
    /// is measured.
    pub fn of(
        of: Arc<Part>,
        project: Arc<Project>,
        planned: Arc<Vec<Planned>>,
        runs: Vec<RunReport>,
        air: Vec<AirStretches>,
    ) -> Arc<Sheet> {
        Arc::new(Sheet {
            checking: Checking::of(project, planned, runs, air),
            shown: Mutex::new(Shown { of, sheets: None }),
        })
    }

    /// What is known, as it is shown.
    pub fn checked(&self) -> Checked {
        self.checking.known(|known| {
            let shown = held(&self.shown);
            Checked {
                of: shown.of.clone(),
                runs: known.runs.clone(),
                leftover: known.leftover.clone(),
                stands: known.stands.clone(),
                air: known.air.clone(),
                sheets: shown.sheets.clone(),
                failed: known.failed.clone(),
                fineness: known.fineness,
            }
        })
    }

    /// How much of the first runs' cutting meets no material, as it was
    /// handed over to be kept, while the rest is not measured.
    #[cfg(test)]
    pub(crate) fn kept_air(&self) -> Vec<AirStretches> {
        self.checking.kept_air()
    }

    /// The same is said from now on of `part`, whose runs are the same.
    /// Its programs may not be, so the setups' sheets are made again of
    /// them.
    pub fn now_of(&self, part: Arc<Part>) {
        self.checking.known(|known| {
            let mut shown = held(&self.shown);
            shown.sheets = self.sheets(&part, known);
            shown.of = part;
        });
    }

    /// The setups' sheets as the core writes them
    /// ([`Project::sheets`]), of the programs of `of`, or why the core
    /// makes none. Nothing until all a sheet says is known, as
    /// [`SoFar::report`] says it is; and nothing for a part with no
    /// program.
    fn sheets(&self, of: &Part, known: &SoFar) -> Option<Arc<Sheets>> {
        let program = of.program.as_ref().ok()?;
        let machine = of.machine.as_deref()?;
        let report = known.report()?;
        let project = self.checking.project();
        let sheets = project.sheets(machine, &program.written, &report);
        // A sheet is given for each program, in the programs' order.
        Some(Arc::new(sheets.map(|sheets| {
            let named = program.written.iter().zip(sheets);
            let named = named.map(|(written, sheet)| SetupSheet {
                setup: written.setup,
                name: sheet.setup.name.clone(),
                text: crate::lines::Numbered::of(sheet.text()),
            });
            named.collect()
        })))
    }

    /// True while a piece is left that nobody has begun to measure, and
    /// measuring has not failed.
    fn left(&self) -> bool {
        self.checking.left()
    }

    /// Measures the next piece. True when something was measured, or
    /// could not be: a piece whose measuring panics is why no more is
    /// measured.
    pub fn measure(&self) -> bool {
        let before = || {
            #[cfg(test)]
            tests::trip(self.checking.project());
        };
        self.checking.measure_with(before, |known| {
            let mut shown = held(&self.shown);
            if shown.sheets.is_none() {
                shown.sheets = self.sheets(&shown.of, known);
            }
        })
    }
}

/// What is being measured, and what hands things over. One lock holds
/// both, so that nothing said of a part is handed over after the part that
/// takes its place.
struct Slot<S> {
    now: Option<Arc<Sheet>>,
    closed: bool,
    send: S,
}

/// The threads that measure the part last handed over.
pub struct Measurer<S: FnMut(Update) -> bool + Send + 'static> {
    slot: Arc<(Mutex<Slot<S>>, Condvar)>,
}

impl<S: FnMut(Update) -> bool + Send + 'static> Measurer<S> {
    /// Starts the threads, with nothing to measure yet. `send` says no once
    /// nothing more is wanted.
    pub fn spawn(send: S) -> Self {
        let slot = Arc::new((
            Mutex::new(Slot {
                now: None,
                closed: false,
                send,
            }),
            Condvar::new(),
        ));
        for _ in 0..bedev_stock::most_threads().min(WORKERS) {
            let slot = slot.clone();
            thread::spawn(move || work(&slot));
        }
        Self { slot }
    }

    /// Hands something over. False once nothing more is wanted.
    pub fn send(&self, update: Update) -> bool {
        (held(&self.slot.0).send)(update)
    }

    /// Hands a part over with what is known of it, and measures what is
    /// not. A piece of the part before that is being measured is finished
    /// and is nothing to anyone.
    pub fn measure(&self, part: Arc<Part>, sheet: Option<Arc<Sheet>>) -> bool {
        let (lock, more) = &*self.slot;
        let mut slot = held(lock);
        let known = sheet.as_ref().map(|sheet| sheet.checked());
        slot.now = sheet;
        let sent = (slot.send)(Update::Part(part))
            && known.is_none_or(|known| (slot.send)(Update::Checked(Arc::new(known))));
        more.notify_all();
        sent
    }
}

/// What each thread does: measures pieces of whatever is there to be
/// measured, and waits while there is nothing.
fn work<S: FnMut(Update) -> bool>(slot: &(Mutex<Slot<S>>, Condvar)) {
    let (lock, more) = slot;
    let mut slot = held(lock);
    while !slot.closed {
        let sheet = slot.now.clone().filter(|sheet| sheet.left());
        let Some(sheet) = sheet else {
            slot = more.wait(slot).unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        drop(slot);
        let measured = sheet.measure();
        slot = held(lock);
        let shown = |now: &Arc<Sheet>| Arc::ptr_eq(now, &sheet);
        if measured && !slot.closed && slot.now.as_ref().is_some_and(shown) {
            // Whether more is wanted is asked by what watches the file.
            let _ = (slot.send)(Update::Checked(Arc::new(sheet.checked())));
        }
    }
}

/// The threads end once the piece each is measuring is, and nothing waits
/// for them.
impl<S: FnMut(Update) -> bool + Send + 'static> Drop for Measurer<S> {
    fn drop(&mut self) {
        held(&self.slot.0).closed = true;
        self.slot.1.notify_all();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The name of a tool whose project panics where it is measured.
    pub(crate) const TRIPS: &str = "T98";

    /// Panics for a project that has a tool named [`TRIPS`].
    pub(super) fn trip(project: &Project) {
        if project.tools.iter().any(|tool| tool.name == TRIPS) {
            panic!("tripped while measuring");
        }
    }
}
