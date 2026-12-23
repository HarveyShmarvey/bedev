//! A project held from one text of its file to the next: its runs are
//! planned one at a time on a thread of their own, keeping the paths of
//! the runs above the first change, and planning is given up when what
//! waits for it is let go.

use std::fmt;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bedev_machine::Machine;
use bedev_project::{kept_findings, kept_runs, PlanError, Planned, Project, ProjectError};
use bedev_stock::{Stock, StockError};

use crate::caught::{caught, Panicked};
use crate::files::{machine_beside, NoMachine};
use crate::follow::{machine_stamp, MachineStamp};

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
    /// What reads and plans the project panicked.
    Panicked(Panicked),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::File(e) => write!(f, "the project's file could not be read: {e}"),
            LoadError::Project(e) => write!(f, "{e}"),
            LoadError::Stock(e) => write!(f, "{e}"),
            LoadError::Plan(e) => write!(f, "{e}"),
            LoadError::Panicked(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// How one run more is planned: the project less the runs after it, and
/// the runs before it as they were planned, give those with it.
pub trait Plans: Fn(Project, Vec<Planned>) -> Result<Vec<Planned>, PlanError> {}

impl<F: Fn(Project, Vec<Planned>) -> Result<Vec<Planned>, PlanError>> Plans for F {}

/// One run planned, or why it was not.
type Next = Result<Planned, LoadError>;

/// Plans the runs of a project that come after the ones in `kept`, by
/// `plan`, on a thread of its own, and hands each over as it is planned.
/// Once what is returned is let go, no further run is planned. A run that
/// panics while it is planned is handed over as that, and none is planned
/// after it.
fn plan_each(
    project: Arc<Project>,
    mut kept: Vec<Planned>,
    plan: impl Plans + Send + 'static,
) -> mpsc::Receiver<Next> {
    let (hand, taken) = mpsc::channel();
    thread::spawn(move || {
        for run in kept.len()..project.runs.len() {
            let mut upto = Project::clone(&project);
            upto.runs.truncate(run + 1);
            let before = std::mem::take(&mut kept);
            kept = match caught(|| plan(upto, before)) {
                Ok(Ok(planned)) => planned,
                Ok(Err(why)) => {
                    let _ = hand.send(Err(LoadError::Plan(why)));
                    return;
                }
                Err(panicked) => {
                    let _ = hand.send(Err(LoadError::Panicked(panicked)));
                    return;
                }
            };
            let Some(last) = kept.last().cloned() else {
                return;
            };
            if hand.send(Ok(last)).is_err() {
                return;
            }
        }
    });
    taken
}

/// The last project of a file that read, with its blank and its runs as
/// far as they were planned, and the machine's file as it was when it was
/// last asked: what a text read anew keeps the first runs of.
#[derive(Debug)]
pub struct Held {
    /// The project's file.
    name: String,
    project: Arc<Project>,
    /// The project's blank. Nothing when it could not be made, which is
    /// only so while nothing is planned.
    blank: Option<Stock>,
    /// True while no text of the project has been planned: the project
    /// held is the one last read.
    unplanned: bool,
    /// The machine's file as it was just before the program of the
    /// project held was to be written from it, so that no change to it
    /// since goes unseen.
    machine: MachineStamp,
    /// The project of the text last read, when it was refused because a
    /// run of it is in a setup that does not reach what it is pointed at,
    /// and the machine's file as it was just before it was asked: when
    /// that changes the text is asked again.
    unreached: Option<(Arc<Project>, MachineStamp)>,
    planned: Arc<Vec<Planned>>,
}

impl Held {
    /// A text read from the file `name`, with none of its runs planned
    /// yet. A text that does not read is refused. The project is its
    /// file's, by name: a program says the name.
    pub fn read(name: String, text: &str) -> Result<Held, LoadError> {
        let project = Project::read(text).map_err(LoadError::Project)?;
        let project = Arc::new(project.from_file(&name));
        let machine = machine_stamp(Path::new(&name), &project);
        let blank = project.stock().ok();
        Ok(Held {
            name,
            project,
            blank,
            unplanned: true,
            machine,
            unreached: None,
            planned: Arc::new(Vec::new()),
        })
    }

    /// The project's file.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The project held: the last that was planned, or while none has
    /// been, the last that read.
    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    /// Its blank. Nothing when it could not be made, which is only so
    /// while nothing is planned.
    pub fn blank(&self) -> Option<&Stock> {
        self.blank.as_ref()
    }

    /// Its runs as they were planned: none while nothing is planned.
    pub fn planned(&self) -> &Arc<Vec<Planned>> {
        &self.planned
    }

    /// True while no text of the project has been planned.
    pub fn unplanned(&self) -> bool {
        self.unplanned
    }

    /// Holds a text that reads and could not be planned in the place of
    /// one that was not planned either. False, and nothing is changed,
    /// once a text has been planned, or when the text does not read.
    pub fn rebare(&mut self, text: &str) -> bool {
        if !self.unplanned {
            return false;
        }
        let Ok(project) = Project::read(text) else {
            return false;
        };
        let project = project.from_file(&self.name);
        self.blank = project.stock().ok();
        self.project = Arc::new(project);
        true
    }

    /// True when the machine's file is no longer what it was when it was
    /// last asked: it changed, was made or went.
    pub fn machine_changed(&self) -> bool {
        let file = Path::new(&self.name);
        match &self.unreached {
            Some((project, machine)) => machine_stamp(file, project) != *machine,
            None => machine_stamp(file, &self.project) != self.machine,
        }
    }

    /// Whether the machine's file, as it now is, changes whether the text
    /// last read is refused for a run its setup does not reach, or what
    /// its paths are: a text that was refused for such a run is to be
    /// asked again, and so is one that was planned and has such a run
    /// now, or was planned with rates that are no longer the machine's
    /// where a setup of it leaves out stretches of a pass.
    pub fn reach_changed(&mut self) -> bool {
        if self.unreached.take().is_some() {
            return true;
        }
        if self.unplanned {
            return false;
        }
        let machine = machine_beside(Path::new(&self.name), &self.project).ok();
        let unreached = |machine: &Machine| self.project.reached(machine).is_err();
        machine.as_ref().is_some_and(unreached) || self.project.rates_differ(machine.as_ref())
    }

    /// The machine's file read again as it now is, for the program of the
    /// project held to be written from again, or why it was not read. The
    /// file is first taken to be what it now is, so that only a change
    /// from here on is one. Nothing while no run is planned.
    pub fn machine_again(&mut self) -> Option<Result<Machine, NoMachine>> {
        self.machine = machine_stamp(Path::new(&self.name), &self.project);
        if self.unplanned {
            return None;
        }
        Some(machine_beside(Path::new(&self.name), &self.project))
    }

    /// Reads `text` and begins to plan its runs, keeping the runs above
    /// the first change. Nothing held is changed until what is begun is
    /// held in its place, but which text was last refused for a run its
    /// setup does not reach.
    pub fn begin(&mut self, text: &str) -> Result<Begun, LoadError> {
        self.begin_by(text, |upto: Project, before| upto.plan_from(before))
    }

    /// As [`Held::begin`], with each run planned by `plan`.
    pub fn begin_by(
        &mut self,
        text: &str,
        plan: impl Plans + Send + 'static,
    ) -> Result<Begun, LoadError> {
        let project = Project::read(text).map_err(LoadError::Project)?;
        let project = project.from_file(&self.name);
        // A run in a setup that does not reach what it is pointed at
        // cannot be written, and planning, which knows nothing of where
        // a machine reaches, would take what it cuts from the stock: the
        // core refuses the project before anything of it is planned.
        self.unreached = None;
        let file = Path::new(&self.name);
        let stamped = machine_stamp(file, &project);
        // The project is planned for the machine it names, as its file
        // now is: with its rates, where a setup leaves out stretches of
        // a pass. With no machine read it is planned for none.
        let project = match machine_beside(file, &project) {
            Ok(machine) => {
                let project = Arc::new(project.planned_for(&machine));
                if let Err(why) = project.reached(&machine) {
                    self.unreached = Some((project, stamped));
                    return Err(LoadError::Plan(why));
                }
                project
            }
            Err(_) => Arc::new(project),
        };
        let same_stock = self.blank.is_some() && self.project.stock == project.stock;
        let blank = match &self.blank {
            Some(blank) if same_stock => blank.clone(),
            _ => project.stock().map_err(LoadError::Stock)?,
        };
        // Nothing of a project that was never planned is kept but its
        // blank.
        let (kept, checked) = if self.unplanned {
            (0, 0)
        } else {
            let kept = kept_runs(&self.project, &project).min(self.planned.len());
            (kept, kept_findings(&self.project, &project))
        };
        let planned = self.planned[..kept].to_vec();
        let next = plan_each(project.clone(), planned.clone(), plan);
        Ok(Begun {
            name: self.name.clone(),
            project,
            blank,
            same_stock,
            kept,
            checked,
            planned,
            next,
        })
    }

    /// Holds a project whose runs are all planned in the place of the one
    /// held.
    pub fn hold(&mut self, whole: Whole) {
        self.project = whole.project;
        self.blank = Some(whole.blank);
        self.machine = whole.machine;
        self.unplanned = false;
        self.planned = whole.planned;
    }
}

/// A text that reads, whose runs are being planned. Once it is let go, no
/// further run of it is planned.
#[derive(Debug)]
pub struct Begun {
    name: String,
    project: Arc<Project>,
    blank: Stock,
    same_stock: bool,
    kept: usize,
    checked: usize,
    planned: Vec<Planned>,
    next: mpsc::Receiver<Next>,
}

impl Begun {
    /// The project the text reads as.
    pub fn project(&self) -> &Arc<Project> {
        &self.project
    }

    /// How many of its runs are planned, the ones kept among them.
    pub fn done(&self) -> usize {
        self.planned.len()
    }

    /// True while a run of it is not planned yet.
    pub fn left(&self) -> bool {
        self.planned.len() < self.project.runs.len()
    }

    /// Waits no longer than `wait` for the next run to be planned, and
    /// gives it if it was. A run that cannot be planned, and one that
    /// panics while it is, is why no more are.
    pub fn wait(&mut self, wait: Duration) -> Result<Option<&Planned>, LoadError> {
        match self.next.recv_timeout(wait) {
            Ok(Ok(run)) => {
                self.planned.push(run);
                Ok(self.planned.last())
            }
            Ok(Err(why)) => Err(why),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            // The thread that plans hands over every run or why not.
            Err(RecvTimeoutError::Disconnected) => {
                let ended = Panicked("the runs were not all planned".to_string());
                Err(LoadError::Panicked(ended))
            }
        }
    }

    /// The project with its runs planned, once they all are, with the
    /// machine's file taken as it is now: it is asked for just before the
    /// program is written from that file, so that no change to it since
    /// goes unseen. Nothing while a run is left to plan, and then no
    /// further run is planned.
    pub fn whole(self) -> Option<Whole> {
        if self.left() {
            return None;
        }
        let machine = machine_stamp(Path::new(&self.name), &self.project);
        Some(Whole {
            project: self.project,
            blank: self.blank,
            same_stock: self.same_stock,
            kept: self.kept,
            checked: self.checked,
            planned: Arc::new(self.planned),
            machine,
        })
    }
}

/// A project whose runs are all planned, and what of the project held
/// before it it keeps.
#[derive(Debug)]
pub struct Whole {
    pub project: Arc<Project>,
    pub blank: Stock,
    /// True when the blank is the one the project held before had.
    pub same_stock: bool,
    /// How many of the first runs are the ones planned before, as
    /// [`kept_runs`] counts them.
    pub kept: usize,
    /// How many of the first runs' findings are still what was found of
    /// them before, as [`kept_findings`] counts them.
    pub checked: usize,
    pub planned: Arc<Vec<Planned>>,
    machine: MachineStamp,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pocket whose stepover is `stepover`, of a tool 10 across, and a
    /// second like it.
    fn pockets(first: &str, second: &str) -> String {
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
run Pocket(setup=Top, tool=T1, floor=Pit, stepover={first}, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover={second}, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
"
        )
    }

    const WAIT: Duration = Duration::from_secs(120);

    /// Whether two plans have the same paths.
    fn same(one: &[Planned], other: &[Planned]) -> bool {
        let paths = one.iter().zip(other);
        one.len() == other.len() && paths.into_iter().all(|(a, b)| a.path == b.path)
    }

    fn planned(held: &mut Held, text: &str) -> Result<Whole, LoadError> {
        let mut begun = held.begin(text)?;
        while begun.left() {
            begun.wait(WAIT)?;
        }
        Ok(begun.whole().expect("every run is planned"))
    }

    /// A boss with a wall that bows out past the side of its blank, in a
    /// setup that leaves out stretches of a pass: a pass round it goes
    /// along the bow in air, little farther than the way straight over.
    const BOWED: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=80, l=140, h=12, x=0, y=-20, z=0)
tool T1 Endmill(dia=8.0)
setup Top(offset=G54, sits=100 170 -220, skip=stretches)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck
    40 0
    40 100
    0 100
    -4.3 90
    -8.2 80
    -11.3 70
    -13.3 60
    -14 50
    -13.3 40
    -11.3 30
    -8.2 20
    -4.3 10
    0 0
)
surface Walls Extrude(loop=Rim, low=-6, high=0, side=outside)
run Side(setup=Top, tool=T1, walls=Walls, direction=climb, stepdown=3,
         chord=0.01, feed=800, plunge=300, lift=5, spindle=3000,
         coolant=on)
";

    #[test]
    fn a_project_is_planned_for_its_machine_and_again_when_the_machines_rates_change() {
        let dir = std::env::temp_dir().join(format!("bedev-session-rates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        let plain = std::fs::read_to_string(cases.join("mill.machine")).unwrap();
        let rates = "rapid_rate X 60000\nrapid_rate Y 60000\nrapid_rate Z 60000\n";
        let rated = format!("{plain}{rates}");
        let machine = dir.join("mill.machine");
        let file = dir.join("p.part");
        std::fs::write(&machine, &plain).unwrap();
        std::fs::write(&file, BOWED).unwrap();
        let name = file.to_string_lossy().into_owned();

        // A machine that states no rates: the project is planned as one
        // that knows none.
        let bare = Project::read(BOWED).unwrap().plan().unwrap();
        let mut held = Held::read(name, BOWED).unwrap();
        let whole = planned(&mut held, BOWED).unwrap();
        assert_eq!(whole.project.rapid, None);
        assert!(same(&whole.planned, &bare));
        held.hold(whole);
        assert!(!held.machine_changed());

        // Its file states them now: the text is to be asked again, and
        // is planned with them, no run kept, as the command line plans
        // it.
        std::fs::write(&machine, &rated).unwrap();
        assert!(held.machine_changed() && held.reach_changed());
        let whole = planned(&mut held, BOWED).unwrap();
        assert!(whole.project.rapid.is_some());
        assert_eq!(whole.kept, 0);
        assert!(!same(&whole.planned, &bare));
        let opened = crate::open(&file).unwrap();
        assert_eq!(opened.project.rapid, whole.project.rapid);
        assert!(same(&whole.planned, &opened.project.plan().unwrap()));
        held.hold(whole);
        assert!(!held.machine_changed());

        // A change to the file that is none to its rates asks nothing
        // again, and one that takes them away does. So does the file's
        // going.
        std::fs::write(&machine, format!("{rated}tool_change_time 6\n")).unwrap();
        assert!(held.machine_changed() && !held.reach_changed());
        assert!(held.machine_again().is_some_and(|read| read.is_ok()));
        std::fs::remove_file(&machine).unwrap();
        assert!(held.machine_changed() && held.reach_changed());
        let whole = planned(&mut held, BOWED).unwrap();
        assert_eq!(whole.project.rapid, None);
        assert!(same(&whole.planned, &bare));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_text_read_anew_keeps_the_runs_above_its_first_change() {
        let text = pockets("4.0", "4.0");
        let mut held = Held::read("p.part".to_string(), &text).unwrap();
        assert!(held.unplanned() && held.planned().is_empty());
        assert_eq!(held.project().file.as_deref(), Some("p.part"));
        assert!(held.blank().is_some());

        // Nothing of a project that was never planned is kept but its
        // blank, and nothing held changes until what is planned is held.
        let whole = planned(&mut held, &text).unwrap();
        assert_eq!((whole.same_stock, whole.kept, whole.checked), (true, 0, 0));
        assert!(held.unplanned());
        let all = held.project().plan().unwrap();
        assert!(same(&whole.planned, &all));
        held.hold(whole);
        assert!(!held.unplanned());
        assert!(same(held.planned(), &all));

        // The first run is what it was, and is the very run planned
        // before; the second is planned again.
        let changed = pockets("4.0", "3.0");
        let mut begun = held.begin(&changed).unwrap();
        assert_eq!(begun.done(), 1);
        assert!(begun.left());
        while begun.left() {
            begun.wait(WAIT).unwrap();
        }
        let whole = begun.whole().expect("every run is planned");
        assert_eq!((whole.same_stock, whole.kept), (true, 1));
        assert!(whole.planned[0].path == all[0].path);
        assert!(whole.planned[1].path != all[1].path);
        assert!(same(&whole.planned, &whole.project.plan().unwrap()));

        // A text let go while it is planned changes nothing held, and
        // one whose runs are not all planned is not held whole.
        let begun = held.begin(&pockets("3.0", "3.0")).unwrap();
        assert_eq!(begun.done(), 0);
        assert!(begun.whole().is_none());
        assert!(same(held.planned(), &all));

        // A text that does not read, and a run that cannot be planned,
        // are why, and what is held stays.
        let unread = held.begin("units furlongs\n").unwrap_err();
        assert!(matches!(unread, LoadError::Project(_)), "{unread}");
        let wide = planned(&mut held, &pockets("4.0", "40.0")).unwrap_err();
        assert!(matches!(wide, LoadError::Plan(_)), "{wide}");
        assert!(same(held.planned(), &all));
        assert!(!held.rebare(&changed));
    }

    #[test]
    fn a_run_that_panics_while_it_is_planned_is_why_no_more_are() {
        let text = pockets("4.0", "4.0");
        let mut held = Held::read("p.part".to_string(), &text).unwrap();
        let mut begun = held
            .begin_by(&text, |upto: Project, before: Vec<Planned>| {
                assert!(upto.runs.len() < 2, "tripped at the second run");
                upto.plan_from(before)
            })
            .unwrap();
        assert!(begun.wait(WAIT).unwrap().is_some());
        let why = loop {
            match begun.wait(WAIT) {
                Ok(_) => {}
                Err(why) => break why,
            }
        };
        let LoadError::Panicked(said) = &why else {
            panic!("{why}");
        };
        assert!(
            said.to_string().contains("tripped at the second run"),
            "{said}"
        );
        // The thread that planned is gone, and that is said too.
        let after = begun.wait(WAIT).unwrap_err();
        assert!(matches!(after, LoadError::Panicked(_)), "{after}");
        assert!(held.unplanned());
    }

    #[test]
    fn a_text_not_planned_is_held_bare_until_one_is() {
        let narrow = pockets("40.0", "4.0");
        let mut held = Held::read("p.part".to_string(), &narrow).unwrap();
        assert!(planned(&mut held, &narrow).is_err());
        let other = narrow.replace("w=60", "w=70");
        assert!(!held.rebare("units furlongs\n"));
        assert!(held.rebare(&other));
        assert_eq!(
            *held.project().as_ref(),
            Project::read(&other).unwrap().from_file("p.part")
        );
        assert!(held.unplanned() && held.machine_again().is_none());
        assert!(!held.machine_changed() && !held.reach_changed());
    }
}
