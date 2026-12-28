//! The programs of a project for the machine it names, one for each
//! setup that has runs, written where the project is planned and shown
//! with the lines each run wrote.

use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bedev_machine::{Joint, Machine};
use bedev_project::{
    Lines, PathTime, Planned, ProgramError, Project, ProjectError, Reached, StepJoints, StepTimes,
    Time, TurnTouch, Warning,
};
use bedev_verify::VerifyError;

use bedev_open::NoMachine;

use crate::lines::Numbered;
use crate::travel::{Stood, Travel};

/// A project's programs, one for each setup that has runs, in the order
/// the setups first appear among the runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub setups: Vec<SetupProgram>,
    /// The programs as the core wrote them, in the same order: what a
    /// setup's sheet is made from.
    pub written: Arc<Vec<bedev_project::Program>>,
    /// Where a turn of the part that is no step of a path takes a tool
    /// into a fixture, as the core finds it ([`Project::turn_touches`])
    /// at the tolerance checking looks with, in the programs' order.
    pub turns: Vec<TurnTouch>,
}

/// The program of one setup: the runs it holds and the lines each wrote.
#[derive(Debug, Clone, PartialEq)]
pub struct SetupProgram {
    /// Which of the project's setups.
    pub setup: usize,
    /// The setup's name.
    pub name: String,
    /// Which of the project's runs it holds, in their order.
    pub held: Range<usize>,
    pub text: Numbered,
    /// The lines each run it holds wrote, one for each in `held`.
    pub runs: Vec<Lines>,
    /// What the core warns of it, the loudest first.
    pub warnings: Vec<Warning>,
    /// False when the machine states no way to write a comment, so that
    /// the program does not say what it was written from.
    pub versions: bool,
    /// How long each run it holds takes, as the core says, one for each
    /// in `held`.
    pub times: Vec<PathTime>,
    /// How long each step of each run it holds takes, as the core says,
    /// one for each in `held`: what a run is played by.
    pub step_times: Vec<StepTimes>,
    /// Where each step of each run it holds takes each of the machine's
    /// joints, as the program writes it, one for each in `held`.
    pub joints: Vec<StepJoints>,
    /// How many letters the longest thing the core says of each joint
    /// that turns anywhere along each run it holds has, one list for each
    /// in `held`, each in the joints' order.
    pub turned_room: Vec<Vec<usize>>,
    /// The limits of each of the machine's joints that turn, and how far
    /// the whole program takes it, in the joints' order. A joint that
    /// turns has one value in a program and on the machine. A slide has
    /// two, and which a step's is on the machine the core does not say,
    /// so there is none here for a slide.
    pub travels: Vec<Travel>,
    /// Which of the project's tools each run it holds is cut with, one
    /// for each in `held`.
    pub tools: Vec<usize>,
}

/// How loudly a warning is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Voice {
    /// Every move with the part turned may be wrong.
    Loud,
    /// A joint is taken past a limit, if the machine's file is right:
    /// said as a fault is, after what is loud.
    Plain,
    /// Something was not judged.
    Quiet,
}

/// How loudly a warning is said.
pub fn voice(warning: &Warning) -> Voice {
    match warning {
        Warning::Sits { .. } => Voice::Loud,
        Warning::Past { .. } => Voice::Plain,
        Warning::Unjudged { .. }
        | Warning::Turns { .. }
        | Warning::Moves { .. }
        | Warning::MoveOrder { .. }
        | Warning::FirstTurn { .. }
        | Warning::FirstMove { .. }
        | Warning::ArcWithin { .. }
        | Warning::OwnLines { .. } => Voice::Quiet,
    }
}

/// The line of the project's text of the run a warning names, if it
/// names one.
pub fn run_line(warning: &Warning) -> Option<usize> {
    match warning {
        Warning::Sits { line, .. } | Warning::Past { line, .. } => Some(*line),
        Warning::Unjudged { .. }
        | Warning::Turns { .. }
        | Warning::Moves { .. }
        | Warning::MoveOrder { .. }
        | Warning::FirstTurn { .. }
        | Warning::FirstMove { .. }
        | Warning::ArcWithin { .. }
        | Warning::OwnLines { .. } => None,
    }
}

/// Why a project has no program to show.
#[derive(Debug)]
pub enum NoProgram {
    /// The project names no machine.
    Machine,
    /// The machine's file could not be opened or read.
    File(PathBuf, std::io::Error),
    /// The machine's text does not read.
    Reads(PathBuf, ProjectError),
    /// The turns of the part between the runs could not be followed
    /// against the fixtures.
    Turns(VerifyError),
    /// The paths could not be written for the machine.
    Written(ProgramError),
    /// The project's runs are not planned.
    Unplanned,
}

impl fmt::Display for NoProgram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NoProgram::Machine => write!(f, "no program yet: the project has no `machine` line"),
            NoProgram::File(path, e) => write!(f, "{}: {e}", path.display()),
            NoProgram::Reads(path, e) => write!(f, "{}: {e}", path.display()),
            NoProgram::Written(e) => write!(f, "{e}"),
            NoProgram::Turns(e) => write!(f, "{e}"),
            NoProgram::Unplanned => write!(f, "the project's runs are not planned"),
        }
    }
}

impl std::error::Error for NoProgram {}

impl NoProgram {
    /// True where nothing is wrong, only not said yet: a project that
    /// names no machine has no program until it does, as a project with
    /// no runs has nothing cut.
    pub fn quiet(&self) -> bool {
        matches!(self, NoProgram::Machine)
    }

    /// The same reason again, saying what this says.
    pub fn again(&self) -> NoProgram {
        match self {
            NoProgram::Machine => NoProgram::Machine,
            NoProgram::File(path, e) => {
                NoProgram::File(path.clone(), std::io::Error::new(e.kind(), e.to_string()))
            }
            NoProgram::Reads(path, e) => NoProgram::Reads(path.clone(), e.clone()),
            NoProgram::Written(e) => NoProgram::Written(e.clone()),
            NoProgram::Turns(e) => NoProgram::Turns(e.clone()),
            NoProgram::Unplanned => NoProgram::Unplanned,
        }
    }
}

impl From<NoMachine> for NoProgram {
    fn from(why: NoMachine) -> NoProgram {
        match why {
            NoMachine::NotNamed => NoProgram::Machine,
            NoMachine::File(path, e) => NoProgram::File(path, e),
            NoMachine::Reads(path, e) => NoProgram::Reads(path, e),
        }
    }
}

/// Reads the machine's file that `project` names beside `file`.
pub fn load_machine(file: &Path, project: &Project) -> Result<Machine, NoProgram> {
    bedev_open::machine_beside(file, project).map_err(NoProgram::from)
}

/// How many letters the longest thing the core says of each joint that
/// turns anywhere along a run has, in the joints' order.
fn turned_room(joints: &StepJoints) -> Vec<usize> {
    let mut rooms = Vec::new();
    for step in 0..joints.steps() {
        let turned = joints.at(step).filter(|joint| joint.turns);
        for (at, joint) in turned.enumerate() {
            let said = joint.to_string().chars().count();
            match rooms.get_mut(at) {
                Some(room) => *room = said.max(*room),
                None => rooms.push(said),
            }
        }
    }
    rooms
}

/// The limits of each of the machine's joints that turn, and how far the
/// runs of a program that reach these values take it.
fn travels(machine: &Machine, reached: &[Vec<Reached>]) -> Vec<Travel> {
    let joints = machine.joints.iter().enumerate();
    let travel = |(at, joint): (usize, &Joint)| {
        let Joint::Rotary { min, max, .. } = joint else {
            return None;
        };
        let (mut least, mut greatest) = (f64::INFINITY, f64::NEG_INFINITY);
        for run in reached {
            if let Some(Reached::Between {
                least: low,
                greatest: high,
            }) = run.get(at)
            {
                (least, greatest) = (least.min(*low), greatest.max(*high));
            }
        }
        Some(Travel {
            min: *min,
            max: *max,
            least,
            greatest,
            slack: 0.5000001 / 10f64.powi(machine.words.decimals as i32),
        })
    };
    joints.filter_map(travel).collect()
}

/// What the core says one joint that turns is at a step of a run, as a
/// line of the program says it, how many letters the longest it says of
/// it anywhere along the run has, and where that is along its travel.
#[derive(Debug, Clone, PartialEq)]
pub struct Turned {
    pub said: String,
    pub room: usize,
    pub stood: Stood,
}

impl Program {
    /// Writes a project's programs for an already-loaded `machine`, as
    /// [`Project::programs`] gives them.
    pub fn emit(
        machine: &Machine,
        project: &Project,
        planned: &[Planned],
    ) -> Result<Program, NoProgram> {
        let programs = project
            .programs(machine, planned)
            .map_err(NoProgram::Written)?;
        let mut turns = Vec::new();
        for program in &programs {
            let found = project.turn_touches(program, bedev_project::TOLERANCE);
            turns.extend(found.map_err(NoProgram::Turns)?);
        }
        let written = Arc::new(programs.clone());
        let setups = programs.into_iter().map(|program| {
            // What is not judged is said after what is warned of, so that
            // it does not stand before it.
            let mut warnings = program.warnings;
            warnings.sort_by_key(voice);
            SetupProgram {
                setup: program.setup,
                name: project.setups[program.setup].name.clone(),
                text: Numbered::of(program.text),
                runs: program.lines,
                warnings,
                tools: project.runs[program.runs.clone()]
                    .iter()
                    .map(|run| run.tool)
                    .collect(),
                held: program.runs,
                times: program.times,
                step_times: program.step_times,
                turned_room: program.joints.iter().map(turned_room).collect(),
                joints: program.joints,
                travels: travels(machine, &program.reached),
                versions: program.versions,
            }
        });
        Ok(Program {
            setups: setups.collect(),
            written,
            turns,
        })
    }

    /// Where the turns of a run take a tool into a fixture: the turn
    /// written before the run, and for the last run of a program the
    /// turn that ends it.
    pub fn turns_of(&self, run: usize) -> impl Iterator<Item = &TurnTouch> {
        self.turns.iter().filter(move |touch| touch.run == run)
    }

    /// The program that holds a run.
    pub fn of_run(&self, run: usize) -> Option<&SetupProgram> {
        self.setups
            .iter()
            .find(|program| program.held.contains(&run))
    }

    /// How long a run takes, as the core says, if a program holds it.
    pub fn time_of(&self, run: usize) -> Option<&PathTime> {
        self.of_run(run)?.time_of(run)
    }

    /// How long each step of a run takes, as the core says, if a program
    /// holds it.
    pub fn step_times_of(&self, run: usize) -> Option<&StepTimes> {
        let program = self.of_run(run)?;
        program.step_times.get(run - program.held.start)
    }

    /// Where each step of a run takes each of the machine's joints, if a
    /// program holds it.
    pub fn joints_of(&self, run: usize) -> Option<&StepJoints> {
        let program = self.of_run(run)?;
        program.joints.get(run - program.held.start)
    }

    /// What the core says each joint that turns is at a step of a run, in
    /// the joints' order. Nothing on a machine with no joint that turns.
    pub fn turned_at(&self, run: usize, step: usize) -> Vec<Turned> {
        let Some((program, joints)) = self.of_run(run).zip(self.joints_of(run)) else {
            return Vec::new();
        };
        let rooms = program.turned_room.get(run - program.held.start);
        let turned = joints.at(step).filter(|joint| joint.turns);
        turned
            .zip(rooms.into_iter().flatten().zip(&program.travels))
            .map(|(joint, (room, travel))| Turned {
                said: joint.to_string(),
                room: *room,
                stood: Stood {
                    travel: *travel,
                    at: joint.value,
                },
            })
            .collect()
    }

    /// What [`Program::turned_at`] says at a place along a run, in steps
    /// from its first: the words are of the step last passed, and where a
    /// joint stands is between that step's value and the next one's, as
    /// far along as the place is.
    pub fn turned_along(&self, run: usize, at: f64) -> Vec<Turned> {
        let step = at.floor();
        let mut turned = self.turned_at(run, step as usize);
        let next = self.turned_at(run, step as usize + 1);
        for (joint, next) in turned.iter_mut().zip(next) {
            joint.stood.at += (next.stood.at - joint.stood.at) * (at - step);
        }
        turned
    }

    /// The program of a setup, if it has runs.
    pub fn of_setup(&self, setup: usize) -> Option<&SetupProgram> {
        self.setups.iter().find(|program| program.setup == setup)
    }

    /// Whether a project checking found nothing in is still not to be
    /// called clean: a program is warned of as a fault is, of a turned
    /// part whose place is not said, of a joint taken past a limit or of
    /// not saying what it was written from, which is true, or the turns
    /// of the part between its runs are not judged, which is false. None
    /// where neither is so.
    pub fn unclean(&self) -> Option<bool> {
        let warnings = || self.setups.iter().flat_map(|program| &program.warnings);
        let loud = self.setups.iter().any(|program| !program.versions)
            || warnings().any(|warning| voice(warning) != Voice::Quiet);
        let turns = warnings().any(|warning| matches!(warning, Warning::Turns { .. }));
        (loud || turns).then_some(loud)
    }

    /// Each setup's name and its program's text, in their order.
    pub fn texts(&self) -> Vec<(String, String)> {
        let text = |program: &SetupProgram| (program.name.clone(), program.text.text().to_string());
        self.setups.iter().map(text).collect()
    }
}

impl SetupProgram {
    /// The lines a run wrote, if this program holds it.
    pub fn lines_of(&self, run: usize) -> Option<&Lines> {
        self.runs.get(run.checked_sub(self.held.start)?)
    }

    /// True when there is something to warn of the program: what the
    /// core warns of it, or that it does not say what it was written
    /// from.
    pub fn warned(&self) -> bool {
        !self.warnings.is_empty() || !self.versions
    }

    /// How long a run takes, if this program holds it.
    pub fn time_of(&self, run: usize) -> Option<&PathTime> {
        self.times.get(run.checked_sub(self.held.start)?)
    }

    /// How long the whole program takes: the core's sum of its runs'.
    pub fn time(&self) -> Time {
        Time::of(&self.times)
    }

    /// Which of the project's runs wrote a line of the program, from one.
    /// Nothing for a line that is the machine's own.
    pub fn run_at(&self, line: usize) -> Option<usize> {
        let at = self
            .runs
            .iter()
            .position(|run| run.first <= line && line <= run.last)?;
        Some(self.held.start + at)
    }

    /// Which of the project's runs, and which step of it, wrote a move or
    /// arc line of the program, from one.
    pub fn step_at(&self, line: usize) -> Option<(usize, usize)> {
        let run = self.run_at(line)?;
        let step = self.lines_of(run)?.step_at(line)?;
        Some((run, step))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_with_no_machine_is_said_quietly_and_a_fault_is_not() {
        assert!(NoProgram::Machine.quiet());
        assert!(NoProgram::Machine.to_string().starts_with("no program yet"));
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert!(!NoProgram::File(PathBuf::from("m.machine"), missing).quiet());
        assert!(!NoProgram::Unplanned.quiet());
    }

    /// A bevel along one top edge of a block, cut with the tool square
    /// to it, so that the table of `tilting_mill.machine` turns the part.
    const BEVEL: &str = "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Bevel(origin=0 0 -3.4641016151, normal=0 -1 1.7320508076, u=1 0 0)
curve Edge Loop(frame=Bevel
    0 0
    60 0
    60 6.9282032303
    0 6.9282032303
)
surface Chamfer Region(loop=Edge)
run Face(setup=Top, tool=T1, on=Chamfer, stepover=6.0, stepdown=3,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    /// A block faced from above and then bevelled with the table of
    /// `tilting_mill.machine` turned 30 degrees, with a block held half
    /// way through the turn between the two runs where the tool's tip
    /// is if the slides stand as [`LOW`] says.
    pub(crate) const TURNED: &str = "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0, gauge_len=120)
setup Top(offset=G54, sits=100 170 -220)
fixture Arm Box(setup=Top, w=20, l=20, h=20, x=290, y=5.3, z=81.4)
frame Skim(origin=0 0 -1, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Skim
    0 0
    60 0
    60 60
    0 60
)
surface Deck Region(loop=Rim)
frame Bevel(origin=0 0 -3.4641016151, normal=0 -1 1.7320508076, u=1 0 0)
curve Edge Loop(frame=Bevel
    0 0
    60 0
    60 6.9282032303
    0 6.9282032303
)
surface Chamfer Region(loop=Edge)
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=1,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Face(setup=Top, tool=T1, on=Chamfer, stepover=6.0, stepdown=3,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    /// The table turns with the spindle well along the first slide from
    /// where the runs cut and 30 under the top of the third.
    pub(crate) const LOW: &str = "orbit_at X 400\norbit_at Z -30\n";

    /// The text of the tilting mill, which says of where its slides
    /// stand while its table turns only these lines.
    pub(crate) fn tilting(orbit_at: &str) -> String {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        let own = std::fs::read_to_string(cases.join("tilting_mill.machine")).unwrap();
        let own = own.lines().filter(|line| !line.starts_with("orbit_at"));
        own.map(|line| format!("{line}\n")).collect::<String>() + orbit_at
    }

    #[test]
    fn a_program_holds_what_its_turns_touch_as_the_core_finds_it() {
        let project = Project::read(TURNED).unwrap();
        let planned = project.plan().unwrap();
        let machine = bedev_project::machine(&tilting(LOW)).unwrap();
        let core = project.programs(&machine, &planned).unwrap();
        let found = project
            .turn_touches(&core[0], bedev_project::TOLERANCE)
            .unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        let program = Program::emit(&machine, &project, &planned).unwrap();
        assert_eq!(program.turns, found);
        // It is of the run the turn is written before, and of no other.
        assert_eq!(program.turns_of(1).count(), 1);
        assert_eq!(program.turns_of(0).count(), 0);
        // With the spindle at the top of its slide the turn passes over.
        let high = bedev_project::machine(&tilting("orbit_at X 400\norbit_at Z 0\n")).unwrap();
        let program = Program::emit(&high, &project, &planned).unwrap();
        assert_eq!(program.turns, []);
    }

    #[test]
    fn turns_that_are_not_judged_are_said_as_what_else_is_not() {
        let project = Project::read(TURNED).unwrap();
        let planned = project.plan().unwrap();
        // The machine does not say where its slides stand for a turn.
        let unsaid = bedev_project::machine(&tilting("")).unwrap();
        let program = Program::emit(&unsaid, &project, &planned).unwrap();
        let warnings = &program.setups[0].warnings;
        let turns = warnings.iter().find(|w| matches!(w, Warning::Turns { .. }));
        let turns = turns.unwrap_or_else(|| panic!("{warnings:?}"));
        assert_eq!((voice(turns), run_line(turns)), (Voice::Quiet, None));
        // It says where they stand, and not where the joints that turn
        // stand before the first turn.
        let low = bedev_project::machine(&tilting(LOW)).unwrap();
        let program = Program::emit(&low, &project, &planned).unwrap();
        let warnings = &program.setups[0].warnings;
        let first = warnings
            .iter()
            .find(|w| matches!(w, Warning::FirstTurn { .. }));
        let first = first.unwrap_or_else(|| panic!("{warnings:?}"));
        assert_eq!((voice(first), run_line(first)), (Voice::Quiet, None));
        assert!(program.setups[0].warned());
    }

    #[test]
    fn a_program_keeps_what_the_core_warns_of_it_and_says_the_loudest_first() {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        let project = Project::read(BEVEL).unwrap();
        let planned = project.plan().unwrap();
        let machine = load_machine(&cases.join("bevel.part"), &project).unwrap();
        let core = project.programs(&machine, &planned).unwrap();
        let program = Program::emit(&machine, &project, &planned).unwrap();
        let kept = &program.setups[0].warnings;
        // Nothing the core says is dropped, and nothing is added.
        assert_eq!(kept.len(), core[0].warnings.len());
        assert!(core[0].warnings.iter().all(|w| kept.contains(w)));
        // The turned part whose place is not said comes first, and names
        // its run; what is not judged comes last, and names none.
        assert!(matches!(kept[0], Warning::Sits { .. }), "{kept:?}");
        assert_eq!(
            (voice(&kept[0]), run_line(&kept[0])),
            (Voice::Loud, Some(14))
        );
        let last = kept.last().unwrap();
        assert!(matches!(last, Warning::Unjudged { .. }), "{kept:?}");
        assert_eq!((voice(last), run_line(last)), (Voice::Quiet, None));
        assert!(kept.is_sorted_by_key(voice));
        // The joints that turn are said at each step in the core's
        // words, in room the longest of them along the run has.
        let joints = &core[0].joints[0];
        let steps = 0..joints.steps();
        let said: Vec<Vec<Turned>> = steps.map(|step| program.turned_at(0, step)).collect();
        let room = said[0][0].room;
        for (step, said) in said.iter().enumerate() {
            let [turned] = &said[..] else {
                panic!("{said:?}");
            };
            assert_eq!((&turned.said, turned.room), (&joints.turned_at(step), room));
            assert!(turned.said.chars().count() <= room, "{turned:?}");
        }
        assert!(said.iter().any(|said| said[0].said.chars().count() == room));
        assert!(program.turned_at(1, 0).is_empty());
    }

    #[test]
    fn each_joint_that_turns_stands_along_its_own_limits_and_no_slide_does() {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        let text = std::fs::read_to_string(cases.join("compound_face.part")).unwrap();
        let project = Project::read(&text).unwrap();
        let planned = project.plan().unwrap();
        let machine = load_machine(&cases.join("compound_face.part"), &project).unwrap();
        let program = Program::emit(&machine, &project, &planned).unwrap();
        let limits = |travels: &[Travel]| -> Vec<(f64, f64)> {
            travels.iter().map(|t| (t.min, t.max)).collect()
        };
        // The slides of the machine have limits too, and no bar.
        let travels = &program.setups[0].travels;
        assert_eq!(limits(travels), [(-100.0, 120.0), (-3600.0, 3600.0)]);
        // Every step of every run stands within what the program takes
        // the joint through, and one stands at each end of it.
        let mut stood = Vec::new();
        for run in program.setups[0].held.clone() {
            for step in 0..program.joints_of(run).unwrap().steps() {
                let turned = program.turned_at(run, step);
                assert_eq!(turned.len(), 2);
                assert!(turned[0].said.starts_with('A') && turned[1].said.starts_with('C'));
                stood.push([turned[0].stood.at, turned[1].stood.at]);
            }
        }
        for (joint, travel) in travels.iter().enumerate() {
            let at = || stood.iter().map(|at| at[joint]);
            let least = at().fold(f64::INFINITY, f64::min);
            let greatest = at().fold(f64::NEG_INFINITY, f64::max);
            assert!((least - travel.least).abs() <= travel.slack, "{travel:?}");
            assert!((greatest - travel.greatest).abs() <= travel.slack);
        }
        // Between two steps a joint stands between their values, under
        // the words of the first, and past the last step at its value.
        let run = program.setups[0].held.start;
        let steps = program.joints_of(run).unwrap().steps();
        for step in 0..steps {
            let of = program.turned_at(run, step);
            assert_eq!(program.turned_along(run, step as f64), of);
            let next = program.turned_at(run, (step + 1).min(steps - 1));
            for (joint, along) in program
                .turned_along(run, step as f64 + 0.25)
                .iter()
                .enumerate()
            {
                let (from, to) = (of[joint].stood.at, next[joint].stood.at);
                assert!((along.stood.at - (from * 0.75 + to * 0.25)).abs() < 1e-9);
                assert_eq!(along.said, of[joint].said);
            }
        }
        // A step no run has stands nowhere, and neither does a run no
        // program holds.
        assert!(program.turned_at(0, usize::MAX).is_empty());
        assert!(program.turned_at(9, 0).is_empty());

        // Degrees are degrees in a program written in inches.
        let mill = tilting(LOW)
            .replace("decimals 3", "writes inch(word=G20, decimals=4)")
            .replace("start \"G21\"", "start \"{units}\"");
        let mill = bedev_project::machine(&mill).unwrap();
        let inch = "\
units inch
machine \"tilting_mill.machine\"
stock Box(w=2, l=2, h=1, x=0, y=0, z=0)
tool T1 Endmill(dia=0.5)
setup Top(offset=G54, sits=4 7 -9)
frame Bevel(origin=0 0 -0.1732050808, normal=0 -1 1.7320508076, u=1 0 0)
curve Edge Loop(frame=Bevel
    0 0
    2 0
    2 0.3464101615
    0 0.3464101615
)
surface Chamfer Region(loop=Edge)
run Face(setup=Top, tool=T1, on=Chamfer, stepover=0.3, stepdown=0.2,
         feed=30, plunge=10, lift=0.2, spindle=3000, coolant=on)
";
        let inch = Project::read(inch).unwrap();
        let program = Program::emit(&mill, &inch, &inch.plan().unwrap()).unwrap();
        assert!(program.setups[0].text.text().contains("G20"));
        let turned = program.turned_at(0, 0);
        assert_eq!(limits(&program.setups[0].travels), [(-120.0, 120.0)]);
        assert_eq!((turned.len(), turned[0].stood.at.abs()), (1, 30.0));
    }

    #[test]
    fn a_programs_comments_are_no_steps_and_one_without_them_is_warned_of() {
        let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        let file = cases.join("drilled_plate.part");
        let text = std::fs::read_to_string(&file).unwrap();
        let project = Project::read(&text)
            .unwrap()
            .from_file("drilled_plate.part");
        let planned = project.plan().unwrap();
        let machine = load_machine(&file, &project).unwrap();
        let program = Program::emit(&machine, &project, &planned).unwrap();
        let top = &program.setups[0];
        assert!(top.versions);
        assert_eq!(top.warned(), !top.warnings.is_empty());
        // The lines that say what the program was written from are no
        // run's, and the line that names a run is its run's and no step
        // of it, wherever the run's lines begin.
        let line = |begins: &str| {
            let lines = top.text.text().lines();
            1 + lines.clone().position(|l| l.starts_with(begins)).unwrap()
        };
        for header in ["(BEDEV ", "(PROJECT ", "(MACHINE ", "(SETUP "] {
            assert_eq!(top.run_at(line(header)), None, "{header}");
        }
        for run in top.held.clone() {
            let named = line(&format!("(RUN {} ", run + 1));
            assert_eq!(top.run_at(named), Some(run));
            assert_eq!(top.step_at(named), None);
            let lines = top.lines_of(run).unwrap();
            assert!(lines.first <= named && named <= lines.last);
            // Every step's line is a line of its run that moves.
            for (step, wrote) in lines.steps.iter().enumerate() {
                assert_eq!(top.step_at(*wrote).map(|(of, _)| of), Some(run), "{step}");
                assert!(*wrote > named);
            }
        }
        // One time a run, and their sum is the program's.
        assert_eq!(top.times.len(), top.held.len());
        // Each run's steps' times and joints are the core's, one a step.
        for run in top.held.clone() {
            let steps = project.plan().unwrap()[run].path.steps.len();
            assert_eq!(program.step_times_of(run).unwrap().steps.len(), steps);
            assert_eq!(program.joints_of(run).unwrap().steps(), steps);
            let time = program.time_of(run).unwrap();
            assert_eq!(program.step_times_of(run).unwrap().cutting(), time.cutting);
        }
        assert!(program.step_times_of(top.held.end).is_none());
        // A machine with no joint that turns has none to say.
        assert!(program.turned_at(0, 0).is_empty() && top.travels.is_empty());
        assert_eq!(top.tools, [project.runs[0].tool, project.runs[1].tool]);
        assert_eq!(top.time(), bedev_project::Time::of(&top.times));

        // A machine that states no way to write a comment has a program
        // that does not say what it was written from, and that is warned
        // of, in the words `bedev emit` warns in.
        let stated = std::fs::read_to_string(cases.join("mill.machine")).unwrap();
        let silent: String = stated
            .lines()
            .filter(|line| !line.starts_with("comment"))
            .map(|line| format!("{line}\n"))
            .collect();
        let silent = bedev_project::machine(&silent).unwrap();
        let program = Program::emit(&silent, &project, &planned).unwrap();
        let top = &program.setups[0];
        assert!(!top.versions && top.warned());
        assert!(!top.text.text().contains("(BEDEV"));
        assert!(crate::words::program::UNSAID.starts_with("the machine does not state `comment`"));
        for run in top.held.clone() {
            let lines = top.lines_of(run).unwrap();
            // A line two runs share is the earlier one's, and each
            // step's line is its own run's.
            assert!(top.run_at(lines.first).is_some_and(|of| of <= run));
            let first = lines.steps[0];
            assert_eq!(top.step_at(first), Some((run, 0)));
        }
    }

    #[test]
    fn a_line_is_the_run_that_wrote_it_and_the_machines_own_lines_are_no_runs() {
        // The second setup's program, which holds the project's runs from
        // the fourth on.
        let program = SetupProgram {
            setup: 1,
            name: "Side".to_string(),
            held: 3..6,
            text: Numbered::default(),
            runs: vec![
                Lines {
                    first: 4,
                    last: 9,
                    steps: vec![6, 7, 7, 8],
                },
                Lines {
                    first: 10,
                    last: 10,
                    steps: Vec::new(),
                },
                Lines {
                    first: 13,
                    last: 20,
                    steps: vec![15, 16],
                },
            ],
            warnings: Vec::new(),
            times: Vec::new(),
            step_times: Vec::new(),
            joints: Vec::new(),
            turned_room: Vec::new(),
            travels: Vec::new(),
            tools: Vec::new(),
            versions: true,
        };
        let runs: Vec<_> = [0, 3, 4, 9, 10, 11, 12, 13, 20, 21]
            .map(|line| program.run_at(line))
            .into();
        assert_eq!(
            runs,
            [
                None,
                None,
                Some(3),
                Some(3),
                Some(4),
                None,
                None,
                Some(5),
                Some(5),
                None
            ]
        );
        assert_eq!(program.step_at(4), None);
        assert_eq!(program.step_at(6), Some((3, 0)));
        assert_eq!(program.step_at(7), Some((3, 2)));
        assert_eq!(program.step_at(15), Some((5, 0)));
        assert_eq!(program.step_at(20), None);
        assert_eq!(program.lines_of(4).map(|lines| lines.first), Some(10));
        assert!(program.lines_of(2).is_none() && program.lines_of(6).is_none());

        let programs = Program {
            written: Arc::default(),
            turns: Vec::new(),
            setups: vec![
                SetupProgram {
                    setup: 0,
                    name: "Top".to_string(),
                    held: 0..3,
                    text: Numbered::default(),
                    runs: Vec::new(),
                    warnings: Vec::new(),
                    times: Vec::new(),
                    step_times: Vec::new(),
                    joints: Vec::new(),
                    turned_room: Vec::new(),
                    travels: Vec::new(),
                    tools: Vec::new(),
                    versions: true,
                },
                program,
            ],
        };
        assert_eq!(programs.of_run(2).map(|p| p.setup), Some(0));
        assert_eq!(programs.of_run(3).map(|p| p.setup), Some(1));
        assert!(programs.of_run(6).is_none());
        assert_eq!(programs.of_setup(1).map(|p| p.held.clone()), Some(3..6));
        assert!(programs.of_setup(2).is_none());
    }
}
