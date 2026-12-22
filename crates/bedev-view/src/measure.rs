//! Measuring what checking says of a part, on threads of its own: what is
//! known so far is handed over each time more of it is.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use bedev_project::{Checks, Fineness, Planned, Project, Report, RunReport, Stands};
use bedev_verify::{AirStretches, BodyChecked, Engagement, Leftover, VerifyError};

use crate::caught::{caught, Panicked};
use crate::part::Part;
use crate::report::{Checked, SetupSheet, Sheets};
use crate::watch::Update;

/// How deep a gouge or a reposition through material must be to be found,
/// in millimetres.
pub use bedev_project::TOLERANCE;

/// The most pieces that are measured at once, under the most threads core
/// work takes at once, which leaves the rest for drawing.
const WORKERS: usize = 8;

/// One thing checking says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece {
    /// What this run did that it should not have.
    Findings(usize),
    /// What is left standing after the last run.
    Leftover,
    /// Where this run's tool above the flutes went into material.
    Body(usize),
    /// How much of this run's tool was in the cut.
    Engagement(usize),
    /// How much of every run's cutting meets no material, and where. The
    /// core says it of all the runs at once, but for the first that it
    /// is told it for.
    Air,
}

/// Why no more of what checking says could be measured.
#[derive(Debug, Clone, PartialEq)]
pub enum Unmeasured {
    /// Checking could not be done.
    Verify(VerifyError),
    /// What was measuring panicked.
    Panicked(Panicked),
}

impl std::fmt::Display for Unmeasured {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unmeasured::Verify(e) => write!(f, "{e}"),
            Unmeasured::Panicked(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Unmeasured {}

/// What a piece said once it was measured.
enum Said {
    Run(usize, RunReport),
    Leftover(Option<Leftover>, Option<Vec<Stands>>),
    Air(Vec<AirStretches>),
}

/// What is known so far, and what has yet to be measured.
struct Known {
    /// The part it is said of.
    of: Arc<Part>,
    runs: Vec<RunReport>,
    leftover: Option<Leftover>,
    /// Each place the leftover lists, with the surface it stands on and
    /// why it was left, as the core says it.
    stands: Option<Vec<Stands>>,
    /// How much of each run's cutting meets no material, and every
    /// stretch of it.
    air: Option<Arc<Vec<AirStretches>>>,
    /// That for the first runs, kept from a project whose stock and
    /// first runs were these, until the rest is measured.
    kept_air: Vec<AirStretches>,
    /// The setups' sheets, once all they say is known, of the programs
    /// of the part this is said of.
    sheets: Option<Arc<Sheets>>,
    /// How finely the pieces measured so far looked.
    fineness: Option<Fineness>,
    failed: Option<Unmeasured>,
    /// The pieces nobody has begun to measure, the first to be measured
    /// last.
    left: Vec<Piece>,
}

/// A part's project with its runs planned, and what checking says of it as
/// far as it is known.
pub struct Sheet {
    project: Arc<Project>,
    planned: Arc<Vec<Planned>>,
    known: Mutex<Known>,
}

/// What a lock holds, whatever became of the thread that held it last.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Sheet {
    /// `runs` is what is known of each run already. What it lacks is
    /// measured for every run in turn: what the run did that it should not
    /// have, then where its tool above the flutes went into material, then
    /// how much of the tool was in the cut. What is left standing costs
    /// little, and is measured after the first. How much of the runs'
    /// cutting meets no material is measured last, and with it known
    /// the setups' sheets are made: `air` is that for the first runs,
    /// as it was measured for a project whose stock and first runs were
    /// what these are, and only the rest is measured.
    pub fn of(
        of: Arc<Part>,
        project: Arc<Project>,
        planned: Arc<Vec<Planned>>,
        runs: Vec<RunReport>,
        air: Vec<AirStretches>,
    ) -> Arc<Sheet> {
        let lacks = |known: fn(&RunReport) -> bool, piece: fn(usize) -> Piece| {
            let lacking = runs.iter().enumerate().filter(move |(_, run)| !known(run));
            lacking.map(move |(run, _)| piece(run))
        };
        let mut left: Vec<Piece> = lacks(|run| run.findings.is_some(), Piece::Findings)
            .chain([Piece::Leftover])
            .chain(lacks(|run| run.body.is_some(), Piece::Body))
            .chain(lacks(|run| run.engagement.is_some(), Piece::Engagement))
            .chain((!runs.is_empty()).then_some(Piece::Air))
            .collect();
        left.reverse();
        Arc::new(Sheet {
            project,
            planned,
            known: Mutex::new(Known {
                of,
                runs,
                leftover: None,
                stands: None,
                air: None,
                kept_air: air,
                sheets: None,
                fineness: None,
                failed: None,
                left,
            }),
        })
    }

    /// What is known, as it is shown.
    pub fn checked(&self) -> Checked {
        let known = held(&self.known);
        Checked {
            of: known.of.clone(),
            runs: known.runs.clone(),
            leftover: known.leftover.clone(),
            stands: known.stands.clone(),
            air: known.air.clone(),
            sheets: known.sheets.clone(),
            failed: known.failed.clone(),
            fineness: known.fineness,
        }
    }

    /// How much of the first runs' cutting meets no material, as it was
    /// handed over to be kept, while the rest is not measured.
    #[cfg(test)]
    pub(crate) fn kept_air(&self) -> Vec<AirStretches> {
        held(&self.known).kept_air.clone()
    }

    /// The same is said from now on of `part`, whose runs are the same.
    /// Its programs may not be, so the setups' sheets are made again of
    /// them.
    pub fn now_of(&self, part: Arc<Part>) {
        let mut known = held(&self.known);
        known.of = part;
        known.sheets = self.sheets(&known);
    }

    /// The setups' sheets as the core writes them
    /// ([`Project::sheets`]), of the programs of the part this is said
    /// of, or why the core makes none. Nothing until all a sheet says is
    /// known, as `cargo bedev emit --sheet` asks it: what each run did
    /// that it should not have, what its tool above the flutes touched,
    /// and how much of its cutting meets no material; and nothing for a
    /// part with no program.
    fn sheets(&self, known: &Known) -> Option<Arc<Sheets>> {
        let program = known.of.program.as_ref().ok()?;
        let machine = known.of.machine.as_deref()?;
        let checked = |run: &RunReport| run.findings.is_some() && run.body.is_some();
        if known.failed.is_some() || !known.runs.iter().all(checked) {
            return None;
        }
        let report = Report {
            fineness: known.fineness?,
            runs: known.runs.clone(),
            leftover: known.leftover.clone(),
            stands: known.stands.clone(),
            air: Some(known.air.as_ref()?.iter().map(|run| run.air).collect()),
        };
        let sheets = self.project.sheets(machine, &program.written, &report);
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

    /// Takes the next piece to measure. Nothing once none is left, or
    /// measuring has failed.
    fn next(&self) -> Option<Piece> {
        let mut known = held(&self.known);
        match known.failed {
            Some(_) => None,
            None => known.left.pop(),
        }
    }

    /// What a piece says, and how finely the report it is of looked,
    /// where it is of a report.
    fn made(&self, piece: Piece) -> Result<(Said, Option<Fineness>), VerifyError> {
        #[cfg(test)]
        tests::trip(&self.project);
        let mut asked = Checks::NONE;
        let run = match piece {
            Piece::Leftover => {
                asked.leftover = true;
                let report =
                    self.project
                        .report_from(&self.planned, Vec::new(), asked, TOLERANCE)?;
                let said = Said::Leftover(report.leftover, report.stands);
                return Ok((said, Some(report.fineness)));
            }
            Piece::Findings(run) => {
                asked.findings = true;
                run
            }
            Piece::Body(run) => {
                asked.body = true;
                run
            }
            Piece::Engagement(run) => {
                asked.engagement = true;
                run
            }
            Piece::Air => {
                let kept = std::mem::take(&mut held(&self.known).kept_air);
                let air = self.project.air_from(&self.planned, kept, TOLERANCE)?;
                return Ok((Said::Air(air), None));
            }
        };
        // A report goes as far as the paths it is given, and makes what it
        // is asked for of every run it is not told it for. Only the last of
        // these is wanted, so something stands for each before it.
        let stands = RunReport {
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
        let upto = &self.planned[..=run];
        let report = self
            .project
            .report_from(upto, vec![stands; run], asked, TOLERANCE)?;
        let fineness = Some(report.fineness);
        let said = report.runs.into_iter().nth(run).unwrap_or_default();
        Ok((Said::Run(run, said), fineness))
    }

    /// Measures the next piece. True when something was measured, or
    /// could not be: a piece whose measuring panics is why no more is
    /// measured.
    pub fn measure(&self) -> bool {
        let Some(piece) = self.next() else {
            return false;
        };
        let made = match caught(|| self.made(piece)) {
            Ok(made) => made.map_err(Unmeasured::Verify),
            Err(panicked) => Err(Unmeasured::Panicked(panicked)),
        };
        let mut known = held(&self.known);
        let said = match made {
            Err(why) => {
                known.failed = Some(why);
                return true;
            }
            Ok((said, fineness)) => {
                known.fineness = fineness.or(known.fineness);
                said
            }
        };
        match said {
            Said::Leftover(left, stands) => (known.leftover, known.stands) = (left, stands),
            Said::Air(air) => known.air = Some(Arc::new(air)),
            Said::Run(run, said) => {
                let run = &mut known.runs[run];
                run.findings = said.findings.or(run.findings.take());
                run.engagement = said.engagement.or(run.engagement.take());
                run.body = said.body.or(run.body.take());
            }
        }
        if known.sheets.is_none() {
            known.sheets = self.sheets(&known);
        }
        true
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
        let sheet = slot.now.clone().filter(|sheet| {
            let known = held(&sheet.known);
            known.failed.is_none() && !known.left.is_empty()
        });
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
