//! The projects the new pipeline can plan, each written out by hand.
//!
//! Nothing reads the previous engine's project text. Each project the new
//! pipeline is compared on is written again as a project of this repo's
//! own format, in `cases/`, in the same frame as its old program.
//!
//! The finished part of a case is its blank less everything on the tool's
//! side of its surfaces, which is what the paths are checked against.
//!
//! One case, `tilted_face`, is no project of the previous engine's. It
//! takes a path that stands along no axis of its frame through the same
//! stages, on a machine with a table that turns.

use std::fmt;

use bedev_machine::{Carried, Joint, Machine, Words};
use bedev_math::{P3, V3};
use bedev_path::Path;
use bedev_project::{PlanError, ProgramError, Project, ProjectError};
use bedev_tool::Silhouette;
use bedev_verify::{check, Finding, VerifyError};

/// Why the new pipeline planned no path for a project it has a case for.
#[derive(Debug, Clone, PartialEq)]
pub enum CaseError {
    Read(ProjectError),
    Plan(PlanError),
}

impl fmt::Display for CaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CaseError::Read(e) => write!(f, "{e}"),
            CaseError::Plan(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CaseError {}

/// One project as the new pipeline reads it, and the paths it plans.
#[derive(Debug, Clone)]
pub struct Case {
    pub project: Project,
    /// One path for each of the project's runs, in the order they run.
    pub paths: Vec<Path>,
    /// The machine the program is written for.
    pub machine: Machine,
}

/// The machine the old projects' programs are written for: a mill with
/// three slides that carry the tool and a spindle that stands along the
/// third, and a table of words like the ones the old programs use. Its
/// travels are stand-ins.
pub fn machine() -> Machine {
    let slide = |word: &str, direction: V3, min: f64, max: f64| Joint::Linear {
        word: word.to_string(),
        carries: Carried::Tool,
        direction,
        min,
        max,
    };
    let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    Machine {
        joints: vec![
            slide("X", V3::X, 0.0, 500.0),
            slide("Y", V3::Y, 0.0, 400.0),
            slide("Z", V3::Z, -400.0, 0.0),
        ],
        spindle: V3::Z,
        words: Words {
            decimals: 3,
            rapid: "G00".to_string(),
            feed: "G01".to_string(),
            feed_rate: "F".to_string(),
            offsets: lines(&["G54", "G55", "G56", "G57", "G58", "G59"]),
            start: lines(&["%", "G21", "G90 G17"]),
            ready: lines(&[
                "G53 G00 Z0",
                "M06 T{tool}",
                "{offset}",
                "M03 S{speed}",
                "G43 H{tool}",
            ]),
            coolant: lines(&["M08"]),
            stop: lines(&["M09", "M05", "G53 G00 Z0"]),
            end: lines(&["M30", "%"]),
        },
    }
}

/// The same mill with a table that turns the part about a line along
/// its first slide. Where the line is and how far the table turns are
/// stand-ins.
pub fn tilting_machine() -> Machine {
    let mut machine = machine();
    machine.joints.push(Joint::Rotary {
        word: "A".to_string(),
        carries: Carried::Part,
        axis: V3::X,
        through: P3::new(0.0, 200.0, -300.0),
        min: -120.0,
        max: 120.0,
    });
    machine
}

impl Case {
    /// Reads a project's text and plans its paths.
    fn of(text: &str, machine: Machine) -> Result<Case, CaseError> {
        let project = Project::read(text).map_err(CaseError::Read)?;
        let paths = project.plan().map_err(CaseError::Plan)?;
        Ok(Case {
            project,
            paths,
            machine,
        })
    }

    /// The paths, in the order they run.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.paths.iter()
    }

    /// The program that runs the paths on the case's machine.
    pub fn program(&self) -> Result<String, ProgramError> {
        self.project.program(&self.machine, &self.paths)
    }

    /// What checking each path finds, one list for each path. Each path
    /// is cut through the stock the paths before it left.
    pub fn findings(&self, tolerance: f64) -> Result<Vec<Vec<Finding>>, VerifyError> {
        let part = |p: P3| self.project.finished(p);
        let mut stock = self.project.stock().map_err(VerifyError::Stock)?;
        let mut found = Vec::new();
        for (run, path) in self.project.runs.iter().zip(&self.paths) {
            let tool = Silhouette::of(&self.project.tools[run.tool].tool);
            let checked = check(&part, &stock, &tool, path, tolerance)?;
            found.push(checked.findings);
            stock = checked.after;
        }
        Ok(found)
    }
}

/// The names of the cases that are no project of the previous engine's.
pub const OWN: [&str; 1] = ["tilted_face"];

/// The new pipeline's case for a project, by its name. `None` for a
/// project there is no case for.
pub fn case(name: &str) -> Option<Result<Case, CaseError>> {
    let (text, machine) = match name {
        "floor_work_offset" => (include_str!("../cases/floor_work_offset.part"), machine()),
        "profile_pocket_clear" => (
            include_str!("../cases/profile_pocket_clear.part"),
            machine(),
        ),
        "tilted_face" => (include_str!("../cases/tilted_face.part"), tilting_machine()),
        _ => return None,
    };
    Some(Case::of(text, machine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_path::Motion;

    #[test]
    fn every_case_plans_a_path() {
        for name in ["floor_work_offset", "profile_pocket_clear"] {
            let case = case(name).expect("a case").expect("plans");
            assert!(case.paths().all(|p| p.steps.len() > 4), "{name}");
        }
        assert!(case("no_such_project").is_none());
    }

    #[test]
    fn every_case_is_written_as_a_program_that_reads_back() {
        for (name, offset) in [
            ("floor_work_offset", "G55"),
            ("profile_pocket_clear", "G54"),
        ] {
            let case = case(name).expect("a case").expect("plans");
            let text = case.program().expect("written");
            assert!(text.contains(&format!("\n{offset}\n")), "{name}");
            let sections = bedev_machine::read(&machine(), &text).expect("read");
            let steps: usize = case.paths().map(|p| p.steps.len()).sum();
            let moves: usize = sections.iter().map(|s| s.moves.len()).sum();
            assert_eq!(steps, moves, "{name}");
        }
    }

    #[test]
    fn the_tilted_face_goes_through_every_stage_on_a_turned_table() {
        let case = case("tilted_face").expect("a case").expect("plans");
        let path = case.paths().next().expect("one path");
        // The tool leans 30 degrees toward the block's side and never
        // along an axis of the frame.
        let axis = path.steps[0].pose.axis;
        assert!((axis - V3::new(0.0, -0.5, 3.0_f64.sqrt() / 2.0)).length() < 1e-9);
        assert!(path.has_fixed_axis());
        // Every cut ends on the bevel's plane.
        let bevel = &case.project.surfaces[0].region;
        let on_plane = |p: P3| bevel.locate(p).1.abs() < 1e-9;
        let cuts = path.steps.iter().filter(|s| s.motion != Motion::Reposition);
        assert!(cuts.clone().count() >= 3);
        assert!(cuts.clone().all(|s| on_plane(s.pose.tip)));
        // Nothing the part keeps is cut, and the bevel is cut down to.
        let found = case.findings(0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        // The table is turned to bring that axis to the spindle before
        // the tool comes down, and stays there.
        let text = case.program().expect("written");
        let moves: Vec<&str> = text.lines().filter(|l| l.starts_with("G0")).collect();
        assert_eq!(moves[0], "G00 A-30.000");
        assert!(moves[2..].iter().all(|l| l.contains(" A-30.000")), "{text}");
        // The program read back puts the tool where the path does.
        let sections = bedev_machine::read(&case.machine, &text).expect("read");
        assert_eq!(sections[0].moves.len(), path.steps.len());
        for (m, s) in sections[0].moves.iter().zip(&path.steps) {
            let pose = case.machine.pose(&m.values, case.project.setups[0].sits);
            assert!((pose.tip - s.pose.tip).length() < 2e-3);
            assert!((pose.axis - s.pose.axis).length() < 1e-5);
        }
    }

    #[test]
    fn every_case_is_checked_and_nothing_is_found() {
        for name in ["floor_work_offset", "profile_pocket_clear"] {
            let case = case(name).expect("a case").expect("plans");
            let found = case.findings(0.01).expect("checked");
            assert!(found.iter().all(|f| f.is_empty()), "{name}: {found:?}");
        }
    }
}
