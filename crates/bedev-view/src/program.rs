//! The program of a project for the machine it names, written where the
//! project is planned and shown with the lines each run wrote.

use std::fmt;
use std::path::{Path, PathBuf};

use bedev_machine::Machine;
use bedev_project::{Lines, Planned, ProgramError, Project, ProjectError};

use crate::lines::Numbered;

/// A project's program.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub text: Numbered,
    /// The lines each run wrote, one for each run in their order.
    pub runs: Vec<Lines>,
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
            NoProgram::Machine => write!(f, "the project has no `machine` line"),
            NoProgram::File(path, e) => write!(f, "{}: {e}", path.display()),
            NoProgram::Reads(path, e) => write!(f, "{}: {e}", path.display()),
            NoProgram::Written(e) => write!(f, "{e}"),
            NoProgram::Unplanned => write!(f, "the project's runs are not planned"),
        }
    }
}

impl std::error::Error for NoProgram {}

/// Reads the machine's file that `project` names beside `file`.
pub fn load_machine(file: &Path, project: &Project) -> Result<Machine, NoProgram> {
    let name = project.machine.as_ref().ok_or(NoProgram::Machine)?;
    let beside = file.with_file_name(name);
    let text = std::fs::read_to_string(&beside).map_err(|e| NoProgram::File(beside.clone(), e))?;
    bedev_project::machine(&text).map_err(|e| NoProgram::Reads(beside, e))
}

impl Program {
    /// Writes a project's program for an already-loaded `machine`.
    pub fn emit(
        machine: &Machine,
        project: &Project,
        planned: &[Planned],
    ) -> Result<Program, NoProgram> {
        let (text, runs) = project
            .program_lines(machine, planned)
            .map_err(NoProgram::Written)?;
        Ok(Program {
            text: Numbered::of(text),
            runs,
        })
    }

    /// Which run wrote a line of the program, from one. Nothing for a line
    /// that is the machine's own.
    pub fn run_at(&self, line: usize) -> Option<usize> {
        self.runs
            .iter()
            .position(|run| run.first <= line && line <= run.last)
    }

    /// Which run and step wrote a move or arc line of the program, from one.
    pub fn step_at(&self, line: usize) -> Option<(usize, usize)> {
        let run = self.run_at(line)?;
        let step = self.runs.get(run)?.step_at(line)?;
        Some((run, step))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_the_run_that_wrote_it_and_the_machines_own_lines_are_no_runs() {
        let program = Program {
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
        };
        let runs: Vec<_> = [0, 3, 4, 9, 10, 11, 12, 13, 20, 21]
            .map(|line| program.run_at(line))
            .into();
        assert_eq!(
            runs,
            [
                None,
                None,
                Some(0),
                Some(0),
                Some(1),
                None,
                None,
                Some(2),
                Some(2),
                None
            ]
        );
        assert_eq!(program.step_at(4), None);
        assert_eq!(program.step_at(6), Some((0, 0)));
        assert_eq!(program.step_at(7), Some((0, 2)));
        assert_eq!(program.step_at(15), Some((2, 0)));
        assert_eq!(program.step_at(20), None);
    }
}
