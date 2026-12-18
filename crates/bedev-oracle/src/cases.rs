//! The projects the new pipeline can plan, each written out by hand.
//!
//! Nothing reads the previous engine's project text. Each project the new
//! pipeline is compared on is written again as a project of this repo's
//! own format, in `cases/`, in the same frame as its old program.
//!
//! `profile_boss` and `profile_pocket` each hold the one pass round the
//! walls that their old project ends with. What the old `profile_boss`
//! clears first is not written again: the pass takes all that stands
//! beside the walls.
//!
//! A case holds the runs of its old project that something here plans,
//! and its first comment says which are left out. `pocket_levels` and
//! `chamfer_profile` hold the clearing of their pocket and not the runs
//! over its floor and round its walls, for which the clearing leaves
//! nothing standing. `profile_pocket_rough` holds the pass that leaves
//! stock on the walls and not the one that leaves the tool's radius to
//! the control. `step` holds its shoulder as a pocket, three of whose
//! edges are found open.
//!
//! Some cases are a project's case cut another way, each named after it:
//! `profile_pocket_lead`, `profile_pocket_rough_lead` and
//! `profile_boss_lead` lead their pass in and out, and
//! `pocket_levels_ramp` and `pocket_levels_helix` bring the tool down by
//! a ramp and by a helix. [`against`] says which project's old program
//! each is compared with.
//!
//! `pocket_post` holds its post as an island of the pocket's floor: a loop
//! of straight sides round the old project's circle.
//!
//! The finished part of a case is its blank less everything on the tool's
//! side of its surfaces, which is what the paths are checked against.
//!
//! One case, `tilted_face`, is no project of the previous engine's. It
//! takes a path that stands along no axis of its frame through the same
//! stages, on a machine with a table that turns.
//!
//! Another, `profile_boss_arcs`, is the pass of `profile_boss` written for
//! a machine that takes arcs. Its path is that case's, and its program has
//! an arc where the other has the chords round a corner.

use std::fmt;

use bedev_machine::Machine;

use bedev_path::Path;
use bedev_project::{PlanError, Planned, ProgramError, Project, ProjectError};
use bedev_verify::{Finding, VerifyError};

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
    /// Each of the project's runs planned, in the order they run.
    pub planned: Vec<Planned>,
    /// The machine the program is written for.
    pub machine: Machine,
}

/// The machine the old projects' programs are written for.
pub fn machine() -> Machine {
    bedev_project::machine(include_str!("../cases/mill.machine"))
        .expect("the cases' machine file reads")
}

/// The same mill with a table that turns the part.
pub fn tilting_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/tilting_mill.machine"))
        .expect("the cases' machine file reads")
}

/// The same mill taking arcs.
pub fn arc_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/arc_mill.machine"))
        .expect("the cases' machine file reads")
}

impl Case {
    /// Reads a project's text and plans its paths.
    fn of(text: &str, machine: Machine) -> Result<Case, CaseError> {
        let project = Project::read(text).map_err(CaseError::Read)?;
        let planned = project.plan().map_err(CaseError::Plan)?;
        Ok(Case {
            project,
            planned,
            machine,
        })
    }

    /// The paths, in the order they run.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.planned.iter().map(|cut| &cut.path)
    }

    /// The program that runs the paths on the case's machine.
    pub fn program(&self) -> Result<String, ProgramError> {
        self.project.program(&self.machine, &self.planned)
    }

    /// What checking each path finds, one list for each path.
    pub fn findings(&self, tolerance: f64) -> Result<Vec<Vec<Finding>>, VerifyError> {
        self.project.check(&self.planned, tolerance)
    }
}

/// The names of the cases that are no project of the previous engine's.
pub const OWN: [&str; 2] = ["profile_boss_arcs", "tilted_face"];

/// The cases that are a project's case cut another way, each with the
/// project whose old program it is compared with.
pub const OTHER_WAYS: [(&str, &str); 5] = [
    ("pocket_levels_helix", "pocket_levels"),
    ("pocket_levels_ramp", "pocket_levels"),
    ("profile_boss_lead", "profile_boss"),
    ("profile_pocket_lead", "profile_pocket"),
    ("profile_pocket_rough_lead", "profile_pocket_rough"),
];

/// The project whose old program a case is compared with, when that is
/// not the project of the case's own name.
pub fn against(name: &str) -> Option<&'static str> {
    OTHER_WAYS
        .iter()
        .find(|(case, _)| *case == name)
        .map(|(_, project)| *project)
}

/// The new pipeline's case for a project, by its name. `None` for a
/// project there is no case for.
pub fn case(name: &str) -> Option<Result<Case, CaseError>> {
    let (text, machine) = match name {
        "chamfer_profile" => (include_str!("../cases/chamfer_profile.part"), machine()),
        "floor_derive" => (include_str!("../cases/floor_derive.part"), machine()),
        "floor_work_offset" => (include_str!("../cases/floor_work_offset.part"), machine()),
        "pocket_levels" => (include_str!("../cases/pocket_levels.part"), machine()),
        "pocket_levels_helix" => (include_str!("../cases/pocket_levels_helix.part"), machine()),
        "pocket_levels_ramp" => (include_str!("../cases/pocket_levels_ramp.part"), machine()),
        "pocket_post" => (include_str!("../cases/pocket_post.part"), machine()),
        "profile_boss" => (include_str!("../cases/profile_boss.part"), machine()),
        "profile_boss_arcs" => (
            include_str!("../cases/profile_boss_arcs.part"),
            arc_machine(),
        ),
        "profile_boss_lead" => (include_str!("../cases/profile_boss_lead.part"), machine()),
        "profile_pocket" => (include_str!("../cases/profile_pocket.part"), machine()),
        "profile_pocket_arc" => (include_str!("../cases/profile_pocket_arc.part"), machine()),
        "profile_pocket_clear" => (
            include_str!("../cases/profile_pocket_clear.part"),
            machine(),
        ),
        "profile_pocket_clear_rough" => (
            include_str!("../cases/profile_pocket_clear_rough.part"),
            machine(),
        ),
        "profile_pocket_lead" => (include_str!("../cases/profile_pocket_lead.part"), machine()),
        "profile_pocket_rough" => (
            include_str!("../cases/profile_pocket_rough.part"),
            machine(),
        ),
        "profile_pocket_rough_lead" => (
            include_str!("../cases/profile_pocket_rough_lead.part"),
            machine(),
        ),
        "step" => (include_str!("../cases/step.part"), machine()),
        "tilted_face" => (include_str!("../cases/tilted_face.part"), tilting_machine()),
        _ => return None,
    };
    Some(Case::of(text, machine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_math::{P3, V3};
    use bedev_path::Motion;

    /// The cases written from the previous engine's projects.
    const FROM_OLD: [&str; 17] = [
        "chamfer_profile",
        "floor_derive",
        "floor_work_offset",
        "pocket_levels",
        "pocket_levels_helix",
        "pocket_levels_ramp",
        "pocket_post",
        "profile_boss",
        "profile_boss_lead",
        "profile_pocket",
        "profile_pocket_arc",
        "profile_pocket_clear",
        "profile_pocket_clear_rough",
        "profile_pocket_lead",
        "profile_pocket_rough",
        "profile_pocket_rough_lead",
        "step",
    ];

    #[test]
    fn a_case_cut_another_way_is_compared_with_a_project_that_has_a_case() {
        for (name, project) in OTHER_WAYS {
            assert_eq!(against(name), Some(project));
            assert!(FROM_OLD.contains(&name) && FROM_OLD.contains(&project));
            assert_eq!(against(project), None);
        }
    }

    #[test]
    fn the_step_is_entered_from_the_air_and_never_comes_down_into_material() {
        let case = case("step").expect("a case").expect("plans");
        let path = case.paths().next().expect("one path");
        // Every move down is over the air beyond the block, which is 100
        // by 80, with all of a tool of 10 clear of it.
        let mut downs = 0;
        for pair in path.steps.windows(2) {
            let (from, to) = (pair[0].pose.tip, pair[1].pose.tip);
            if to.z < from.z - 1e-9 {
                let clear = to.x >= 105.0 - 1e-6 || to.y <= -5.0 + 1e-6 || to.y >= 85.0 - 1e-6;
                assert!(clear, "down at ({}, {})", to.x, to.y);
                downs += 1;
            }
        }
        assert_eq!(downs, 1);
        // The loops reach a radius past the block on its three open
        // sides and stay a radius off the wall at 60.
        let reach = |of: fn(P3) -> f64, most: bool| {
            let all = path.steps.iter().map(|s| of(s.pose.tip));
            if most {
                all.fold(f64::NEG_INFINITY, f64::max)
            } else {
                all.fold(f64::INFINITY, f64::min)
            }
        };
        assert!((reach(|p| p.x, false) - 65.0).abs() < 1e-9);
        assert!((reach(|p| p.x, true) - 105.0).abs() < 1e-6);
        assert!((reach(|p| p.y, false) + 5.0).abs() < 1e-6);
        assert!((reach(|p| p.y, true) - 85.0).abs() < 1e-6);
    }

    #[test]
    fn every_case_plans_a_path() {
        for name in FROM_OLD {
            let case = case(name).expect("a case").expect("plans");
            assert!(case.paths().all(|p| p.steps.len() > 4), "{name}");
        }
        assert!(case("no_such_project").is_none());
    }

    #[test]
    fn every_case_is_written_as_a_program_that_reads_back() {
        for name in FROM_OLD {
            let offset = match name {
                "floor_work_offset" => "G55",
                _ => "G54",
            };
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
        let bevel = case.project.surfaces[0].region().expect("a region");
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
    fn the_boss_on_a_machine_that_takes_arcs_is_the_same_path_in_fewer_lines() {
        let chords = case("profile_boss").expect("a case").expect("plans");
        let arcs = case("profile_boss_arcs").expect("a case").expect("plans");
        let steps = |case: &Case| -> Vec<bedev_path::Step> {
            case.paths().flat_map(|p| p.steps.clone()).collect()
        };
        assert_eq!(steps(&chords), steps(&arcs));
        let (long, short) = (
            chords.program().expect("written"),
            arcs.program().expect("written"),
        );
        // One arc for each corner of the boss.
        assert_eq!(short.lines().filter(|l| l.starts_with("G02 ")).count(), 4);
        assert!(short.lines().count() * 4 < long.lines().count());
        let sections = bedev_machine::read(&arcs.machine, &short).expect("read");
        assert_eq!(
            sections[0].moves.iter().filter(|m| m.arc.is_some()).count(),
            4
        );
    }

    #[test]
    fn every_case_is_checked_and_nothing_is_found() {
        for name in FROM_OLD {
            let case = case(name).expect("a case").expect("plans");
            let found = case.findings(0.01).expect("checked");
            assert!(found.iter().all(|f| f.is_empty()), "{name}: {found:?}");
        }
    }
}
