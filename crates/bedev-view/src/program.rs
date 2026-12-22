//! The programs of a project for the machine it names, one for each
//! setup that has runs, written where the project is planned and shown
//! with the lines each run wrote.

use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use bedev_machine::Machine;
use bedev_project::{Lines, Planned, ProgramError, Project, ProjectError, Warning};

use crate::lines::Numbered;

/// A project's programs, one for each setup that has runs, in the order
/// the setups first appear among the runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub setups: Vec<SetupProgram>,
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
}

/// How loudly a warning is said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Voice {
    /// Every move with the part turned may be wrong.
    Loud,
    /// A joint is taken past a limit, if the machine's file is right.
    Plain,
    /// Something was not judged.
    Quiet,
}

/// How loudly a warning is said.
pub fn voice(warning: &Warning) -> Voice {
    match warning {
        Warning::Sits { .. } => Voice::Loud,
        Warning::Past { .. } => Voice::Plain,
        Warning::Unjudged { .. } => Voice::Quiet,
    }
}

/// The line of the project's text of the run a warning names, if it
/// names one.
pub fn run_line(warning: &Warning) -> Option<usize> {
    match warning {
        Warning::Sits { line, .. } | Warning::Past { line, .. } => Some(*line),
        Warning::Unjudged { .. } => None,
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
            NoProgram::Unplanned => NoProgram::Unplanned,
        }
    }
}

/// Reads the machine's file that `project` names beside `file`.
pub fn load_machine(file: &Path, project: &Project) -> Result<Machine, NoProgram> {
    let name = project.machine.as_ref().ok_or(NoProgram::Machine)?;
    let beside = file.with_file_name(name);
    let text = std::fs::read_to_string(&beside).map_err(|e| NoProgram::File(beside.clone(), e))?;
    bedev_project::machine(&text).map_err(|e| NoProgram::Reads(beside, e))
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
        let setups = programs.into_iter().map(|program| {
            // What is not judged is said after what is warned of, so that
            // it does not stand before it.
            let mut warnings = program.warnings;
            warnings.sort_by_key(voice);
            SetupProgram {
                setup: program.setup,
                name: project.setups[program.setup].name.clone(),
                held: program.runs,
                text: Numbered::of(program.text),
                runs: program.lines,
                warnings,
            }
        });
        Ok(Program {
            setups: setups.collect(),
        })
    }

    /// The program that holds a run.
    pub fn of_run(&self, run: usize) -> Option<&SetupProgram> {
        self.setups
            .iter()
            .find(|program| program.held.contains(&run))
    }

    /// The program of a setup, if it has runs.
    pub fn of_setup(&self, setup: usize) -> Option<&SetupProgram> {
        self.setups.iter().find(|program| program.setup == setup)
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
            setups: vec![
                SetupProgram {
                    setup: 0,
                    name: "Top".to_string(),
                    held: 0..3,
                    text: Numbered::default(),
                    runs: Vec::new(),
                    warnings: Vec::new(),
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
