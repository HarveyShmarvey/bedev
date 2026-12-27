//! What checking says of a project whose runs are planned, measured a
//! piece at a time, so that each piece can be said as soon as it is
//! known, by as many threads as ask for the next piece.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bedev_project::{Checks, Fineness, Planned, Project, Report, RunReport, Stands, TOLERANCE};
use bedev_verify::{AirStretches, BodyChecked, Engagement, Leftover, VerifyError};

use crate::caught::{caught, Panicked};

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

impl fmt::Display for Unmeasured {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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

/// What checking says of a project, as far as it is known.
#[derive(Debug, Clone)]
pub struct SoFar {
    /// What is known of each run.
    pub runs: Vec<RunReport>,
    pub leftover: Option<Leftover>,
    /// Each place the leftover lists, with the surface it stands on and
    /// why it was left, as the core says it.
    pub stands: Option<Vec<Stands>>,
    /// How much of each run's cutting meets no material, and every
    /// stretch of it.
    pub air: Option<Arc<Vec<AirStretches>>>,
    /// How finely the pieces measured so far looked.
    pub fineness: Option<Fineness>,
    /// Why no more is measured.
    pub failed: Option<Unmeasured>,
}

impl SoFar {
    /// The report a setup's sheet is made from, once all a sheet says is
    /// known, as `cargo bedev emit --sheet` asks it: what each run did
    /// that it should not have, what its tool above the flutes touched,
    /// and how much of its cutting meets no material. Nothing until
    /// then, and nothing once measuring has failed.
    pub fn report(&self) -> Option<Report> {
        let checked = |run: &RunReport| run.findings.is_some() && run.body.is_some();
        if self.failed.is_some() || !self.runs.iter().all(checked) {
            return None;
        }
        Some(Report {
            fineness: self.fineness?,
            runs: self.runs.clone(),
            leftover: self.leftover.clone(),
            stands: self.stands.clone(),
            air: Some(self.air.as_ref()?.iter().map(|run| run.air).collect()),
        })
    }
}

/// What is known so far, and what has yet to be measured.
struct Known {
    so_far: SoFar,
    /// How much of the first runs' cutting meets no material, kept from
    /// a project whose stock and first runs were these, until the rest
    /// is measured.
    kept_air: Vec<AirStretches>,
    /// The pieces nobody has begun to measure, the first to be measured
    /// last.
    left: Vec<Piece>,
}

/// A project with its runs planned, and what checking says of it as far
/// as it is known.
pub struct Checking {
    project: Arc<Project>,
    planned: Arc<Vec<Planned>>,
    known: Mutex<Known>,
}

/// What a lock holds, whatever became of the thread that held it last.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Checking {
    /// `runs` is what is known of each run already. What it lacks is
    /// measured for every run in turn: what the run did that it should not
    /// have, then where its tool above the flutes went into material, then
    /// how much of the tool was in the cut. What is left standing costs
    /// little, and is measured after the first. How much of the runs'
    /// cutting meets no material is measured last: `air` is that for the
    /// first runs, as it was measured for a project whose stock and first
    /// runs were what these are, and only the rest is measured.
    pub fn of(
        project: Arc<Project>,
        planned: Arc<Vec<Planned>>,
        runs: Vec<RunReport>,
        air: Vec<AirStretches>,
    ) -> Checking {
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
        Checking {
            project,
            planned,
            known: Mutex::new(Known {
                so_far: SoFar {
                    runs,
                    leftover: None,
                    stands: None,
                    air: None,
                    fineness: None,
                    failed: None,
                },
                kept_air: air,
                left,
            }),
        }
    }

    /// The project that is checked.
    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    /// What `of` makes of what is known so far. Nothing more is put in
    /// while it looks.
    pub fn known<T>(&self, of: impl FnOnce(&SoFar) -> T) -> T {
        of(&held(&self.known).so_far)
    }

    /// True while a piece is left that nobody has begun to measure, and
    /// measuring has not failed.
    pub fn left(&self) -> bool {
        let known = held(&self.known);
        known.so_far.failed.is_none() && !known.left.is_empty()
    }

    /// How much of the first runs' cutting meets no material, as it was
    /// handed over to be kept, while the rest is not measured.
    pub fn kept_air(&self) -> Vec<AirStretches> {
        held(&self.known).kept_air.clone()
    }

    /// Takes the next piece to measure. Nothing once none is left, or
    /// measuring has failed.
    fn next(&self) -> Option<Piece> {
        let mut known = held(&self.known);
        match known.so_far.failed {
            Some(_) => None,
            None => known.left.pop(),
        }
    }

    /// What a piece says, and how finely the report it is of looked,
    /// where it is of a report.
    fn made(&self, piece: Piece) -> Result<(Said, Option<Fineness>), VerifyError> {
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
        self.measure_with(|| (), |_| ())
    }

    /// As [`Checking::measure`]: `before` is done first where the piece
    /// is measured, so that a panic in it is one in the measuring, and
    /// `then` is given what is known once the piece is put in, before
    /// anything else looks at it.
    pub fn measure_with(&self, before: impl FnOnce(), then: impl FnOnce(&SoFar)) -> bool {
        let Some(piece) = self.next() else {
            return false;
        };
        let made = caught(|| {
            before();
            self.made(piece)
        });
        let made = match made {
            Ok(made) => made.map_err(Unmeasured::Verify),
            Err(panicked) => Err(Unmeasured::Panicked(panicked)),
        };
        let mut known = held(&self.known);
        let so_far = &mut known.so_far;
        let said = match made {
            Err(why) => {
                so_far.failed = Some(why);
                return true;
            }
            Ok((said, fineness)) => {
                so_far.fineness = fineness.or(so_far.fineness);
                said
            }
        };
        match said {
            Said::Leftover(left, stands) => (so_far.leftover, so_far.stands) = (left, stands),
            Said::Air(air) => so_far.air = Some(Arc::new(air)),
            Said::Run(run, said) => {
                let run = &mut so_far.runs[run];
                run.findings = said.findings.or(run.findings.take());
                run.engagement = said.engagement.or(run.engagement.take());
                run.body = said.body.or(run.body.take());
            }
        }
        then(so_far);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block with two pockets in it, the second inside the first.
    const POCKETS: &str = "units mm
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
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=3.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    fn planned() -> (Arc<Project>, Arc<Vec<Planned>>) {
        let project = Project::read(POCKETS).unwrap();
        let planned = project.plan().unwrap();
        (Arc::new(project), Arc::new(planned))
    }

    #[test]
    fn the_pieces_together_say_what_the_whole_report_says() {
        let (project, planned) = planned();
        let whole = project.report(&planned, Checks::ALL, TOLERANCE).unwrap();
        let runs = vec![RunReport::default(); planned.len()];
        let checking = Checking::of(project.clone(), planned.clone(), runs, Vec::new());
        assert!(checking.left());
        assert!(checking.known(|so_far| so_far.report().is_none()));

        // The first run's findings come first, then what is left standing,
        // and how finely the check looked comes with the first piece.
        let mut pieces = 0;
        let mut seen = Vec::new();
        while checking.measure_with(|| (), |so_far| seen.push(so_far.clone())) {
            pieces += 1;
        }
        // Findings, body and engagement of each run, the leftover and the air.
        assert_eq!(pieces, 3 * planned.len() + 2);
        assert_eq!(seen.len(), pieces);
        assert!(seen[0].runs[0].findings.is_some() && seen[0].runs[1].findings.is_none());
        assert_eq!(seen[0].fineness, Some(whole.fineness));
        assert!(seen[1].leftover.is_none() && seen[2].leftover.is_some());
        let last = pieces - 1;
        assert!(seen[last - 1].air.is_none() && seen[last].air.is_some());
        // A sheet's report is whole only once the air is known.
        assert!(seen[last - 1].report().is_none());
        assert!(!checking.left() && !checking.measure());

        let report = checking.known(SoFar::report).expect("all is known");
        assert_eq!(report.fineness, whole.fineness);
        assert_eq!(report.runs, whole.runs);
        assert_eq!(report.leftover, whole.leftover);
        assert_eq!(report.stands, whole.stands);
        assert_eq!(report.air, whole.air);
        let air = checking.known(|so_far| so_far.air.clone()).unwrap();
        assert_eq!(
            *air,
            project.air_from(&planned, Vec::new(), TOLERANCE).unwrap()
        );
    }

    #[test]
    fn what_is_known_already_is_not_measured_again() {
        let (project, planned) = planned();
        let whole = project.report(&planned, Checks::ALL, TOLERANCE).unwrap();
        let air = project.air_from(&planned, Vec::new(), TOLERANCE).unwrap();
        // The first run is known whole, and its air is kept.
        let runs = vec![whole.runs[0].clone(), RunReport::default()];
        let kept = vec![air[0].clone()];
        let checking = Checking::of(project.clone(), planned.clone(), runs, kept.clone());
        assert_eq!(checking.kept_air(), kept);
        let mut pieces = 0;
        while checking.measure() {
            pieces += 1;
        }
        // The second run's three, the leftover and the air.
        assert_eq!(pieces, 5);
        assert!(checking.kept_air().is_empty());
        let report = checking.known(SoFar::report).expect("all is known");
        assert_eq!(report.runs, whole.runs);
        assert_eq!(report.air, whole.air);
        assert_eq!(*checking.known(|so_far| so_far.air.clone()).unwrap(), air);

        // A project with no runs has only what is left standing to say.
        let bare = Arc::new(Project::read(&POCKETS[..POCKETS.find("run ").unwrap()]).unwrap());
        let checking = Checking::of(bare, Arc::new(Vec::new()), Vec::new(), Vec::new());
        assert!(checking.measure() && !checking.measure());
        assert!(checking.known(|so_far| so_far.fineness.is_some() && so_far.air.is_none()));
    }

    #[test]
    fn a_piece_whose_measuring_panics_is_why_no_more_is_measured() {
        let (project, planned) = planned();
        let runs = vec![RunReport::default(); planned.len()];
        let checking = Checking::of(project, planned, runs, Vec::new());
        let mut told = false;
        assert!(checking.measure_with(|| panic!("tripped while measuring"), |_| told = true));
        assert!(!told);
        let failed = checking.known(|so_far| so_far.failed.clone());
        let Some(Unmeasured::Panicked(why)) = &failed else {
            panic!("{failed:?}");
        };
        assert!(why.to_string().contains("tripped while measuring"), "{why}");
        assert!(!checking.left() && !checking.measure());
        assert!(checking.known(|so_far| so_far.report().is_none()));
    }
}
