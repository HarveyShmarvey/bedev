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
//! `pocket_post` holds its post as an island of the pocket's floor: a
//! circle, as the old project's post is.
//!
//! `cylinder_boss` and `cylinder_bore` go round the walls of a circle,
//! outside it and inside it, and `cylinder_boss_arcs` is the first on a
//! machine that takes arcs: the same path, and a program that goes round
//! the boss in one arc at each level. `profile_boss_arc` goes round a
//! boss with corners on that machine, in an arc at each corner.
//!
//! `pocket_levels_inch` is `pocket_levels` written in inches, for a
//! machine whose control takes a program in inches. Its paths are the
//! millimetre case's, so it is compared with the same old program.
//!
//! `disc_step` is cut from a round blank. Its level is a region whose
//! loop of straight sides lies just outside the round.
//!
//! `side_slot_setups` holds its part two ways, as two setups of one
//! project. The previous engine cut it as two projects, one for each way
//! the part is held. [`held`] says which project's old program each
//! setup's paths are compared with, as the machine sees them.
//!
//! The finished part of a case is its blank less everything on the tool's
//! side of its surfaces, which is what the paths are checked against.
//!
//! One case, `tilted_face`, is no project of the previous engine's. It
//! takes a path that stands along no axis of its frame through the same
//! stages, on a machine with a table that turns. `compound_face` cuts a
//! corner off a block, square to a plane that leans from every axis of
//! its frame, on a machine whose table both tilts and turns, and faces
//! the block's front side at the end of the tilt.
//!
//! `cbore` holds the two holes its old project drills and not the seats an
//! end mill then sinks on them. The old program takes the drill's tip to
//! the holes' depth. The case takes the drill's full diameter there, so
//! its tip ends the length of the point deeper.
//!
//! `drilled_plate` is no project of the previous engine's either: a plate
//! with a hole drilled through each corner in pecks and one in its middle
//! that does not go through. `tilted_drill` is `tilted_face` with a hole
//! drilled square to the bevel, the drill leaning as the end mill does.
//!
//! Another, `profile_boss_arcs`, is the pass of `profile_boss` written for
//! a machine that takes arcs. Its path is that case's, and its program has
//! an arc where the other has the chords round a corner.
//!
//! `chamfer` and `edge_round` hold their project's bore, cleared in one
//! run and its mouth broken by a chamfer mill and by a corner rounder.
//! Their boss is left out: what is outside a boss's walls is no part of
//! the finished part, and in the old project the bore stands there. Four
//! more cases of broken edges are no project of the previous engine's:
//! `chamfer_boss` chamfers the top edge of a boss with straight sides,
//! `chamfer_post` of a round one, `chamfer_post_arcs` is that on a
//! machine that takes arcs, and `round_pocket` rounds the top edge of a
//! pocket with round corners. Each cuts its walls first, so that nothing
//! is left standing once the edge is broken.
//!
//! `chamfer_whole` and `edge_round_whole` are those two projects said
//! whole: the bore and the boss beside it in one block. The boss's walls
//! say the moat they stand inside, so the space they take ends there and
//! the block round the bore is kept. `pocket_boss` is no project of the
//! previous engine's: a pocket with a boss standing in it, whose walls
//! say the boss is left out of their space, and the boss's walls say the
//! pocket they stand inside.
//!
//! `side_groove` is no project of the previous engine's: a block with a
//! groove round three of its sides, the part over it and under it, cut by
//! a cutter wider than its neck that comes down beside the block.
//!
//! `side_slot_fixtures` is no project of the previous engine's: the
//! block of `side_slot_setups` with what holds it in each setup said, a
//! vice's two jaws and a stop, none of which a tool goes into.
//!
//! `profile_boss_passes` and `profile_pocket_ramp` are no projects of the
//! previous engine's: the walls of `profile_boss` cut in several times
//! round with a spring pass, the stock beside them read from the block,
//! and the slot of `profile_pocket` twice as deep, come down to by a ramp
//! and stopped short of its floor and its walls.
//!
//! `profile_boss_stretches` is no project of the previous engine's: a
//! boss at one end of a block as wide as it is, in a setup that says
//! `skip=stretches`. Material stands beside one of its walls only, and
//! the pass round it leaves out most of the way along the other three.
//! `profile_boss_fast_feed` is the same boss in a setup that says how its
//! tool comes down and lifts as well: at a fast feed through air, and at
//! the plunge feed from a stated height above material.
//!
//! `profile_boss_restate` is no project of the previous engine's: the
//! boss of `profile_boss_passes` gone round at two levels with one tool,
//! in a setup that says `restate=tool`.
//!
//! `profile_wear` is no project of the previous engine's: a boss gone
//! round outside its walls and a window in it inside them, on a machine
//! that states words for wear compensation, which the pass at each's
//! walls is written with.
//!
//! `tilted_tap` is no project of the previous engine's either: the hole of
//! `tilted_drill` spotted, drilled and tapped, on a machine that states
//! its own cycles, so that each hole is one line of one.
//!
//! `drilled_plate_calls` and `profile_wear_calls` are no projects of the
//! previous engine's: a plate spotted, drilled in pecks and in one go,
//! and tapped, and the walls of `profile_wear`, on a machine whose
//! control calls its cycles by name, has one made after every move, and
//! keeps a wear register for each edge of the tool in the spindle.
//!
//! `spot_ream` is no project of the previous engine's: two holes spotted,
//! one drilled and chamfered at its mouth by a second spot, the other
//! drilled and reamed.
//!
//! `pocket_foot` is no project of the previous engine's: a pocket with a
//! boss standing in it and a round all the way along the foot of the
//! walls of both, kept out of by a tool with a sharp corner and cut to
//! its form by one whose corner is as large.
//!
//! `pocket_leaves` is no project of the previous engine's: that pocket
//! with a round of 1 at the foot of its walls, cleared by a tool with a
//! corner of 0.5 that leaves 0.4 on the floor and 0.3 on the walls, each
//! said apart, and then finished.
//!
//! `cad_demo_three` is no project of the previous engine's either: the
//! owner's tube, from its STEP file through import, on the trunnion. It
//! is cut through each open end with the table tilted a quarter turn, its
//! walls with the tool's side along them, the axis turning as it goes
//! round, and in a second setup its end at z 0, where the blank held it.
//! It takes about half a minute to check, so its test is slow.
//!
//! `cad_demo_two` is no project of the previous engine's either: the
//! owner's block, from its STEP file through import and then through
//! proposing, on the owner's mill. Its test is slow too.
//!
//! `disc_ribs` is no project of the previous engine's: the owner's ribbed
//! disc, from its STEP file through import, on the owner's machine. Two
//! pads at its rim and two L-shaped bosses stand on its floor, each in
//! what is gone round the others, and it is cut in one setup: its top
//! faced, its floor cleared between them and their walls cut with the
//! tool's side. The corner where each boss's arms meet is sharp, and the
//! tool's radius stands there. Its test is slow.

use std::fmt;

use bedev_machine::Machine;

use bedev_math::V3;
use bedev_path::Path;
use bedev_project::{
    Fineness, PlanError, Planned, Program, ProgramError, Project, ProjectError, TOLERANCE,
};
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

/// The owner's vertical machining centre with a rotary table about its
/// first slide.
pub fn vmc_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/vmc_a.machine"))
        .expect("the cases' machine file reads")
}

/// The owner's machining centre with a control that calls its cycles by
/// name.
pub fn calling_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/vmc_a_calls.machine"))
        .expect("the cases' machine file reads")
}

/// The same mill with a table that turns the part.
pub fn tilting_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/tilting_mill.machine"))
        .expect("the cases' machine file reads")
}

/// A mill whose table tilts the part and turns it on the tilt.
pub fn trunnion_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/trunnion_mill.machine"))
        .expect("the cases' machine file reads")
}

/// The owner's mill: a table that tilts the part and turns it on the
/// tilt, with the machine's own limits and lines.
pub fn owners_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/trunnion.machine"))
        .expect("the cases' machine file reads")
}

/// The same mill with a control that takes a program in inches or in
/// millimetres.
pub fn inch_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/inch_mill.machine"))
        .expect("the cases' machine file reads")
}

/// The same mill taking arcs.
pub fn arc_machine() -> Machine {
    bedev_project::machine(include_str!("../cases/arc_mill.machine"))
        .expect("the cases' machine file reads")
}

impl Case {
    /// Reads a project's text and plans its paths for the machine.
    fn of(text: &str, machine: Machine) -> Result<Case, CaseError> {
        let project = Project::read(text).map_err(CaseError::Read)?;
        let project = project.planned_for(&machine);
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

    /// The paths of the setup with this name, in the order they run, as
    /// the machine sees them: each pose turned as the setup turns the
    /// part, and measured from `zero`, a point of the setup's frame.
    pub fn seen(&self, setup: &str, zero: [f64; 3]) -> Vec<Path> {
        let zero = V3::new(zero[0], zero[1], zero[2]);
        let mut seen = Vec::new();
        for (run, cut) in self.project.runs.iter().zip(&self.planned) {
            let held = &self.project.setups[run.setup];
            if held.name != setup {
                continue;
            }
            let mut path = cut.path.clone();
            for step in &mut path.steps {
                step.pose = held.on_machine(&step.pose);
                step.pose.tip = step.pose.tip + zero * -1.0;
            }
            seen.push(path);
        }
        seen
    }

    /// The program that runs the paths on the case's machine.
    pub fn program(&self) -> Result<String, ProgramError> {
        self.project.program(&self.machine, &self.planned)
    }

    /// The program of each setup on the case's machine.
    pub fn programs(&self) -> Result<Vec<Program>, ProgramError> {
        self.project.programs(&self.machine, &self.planned)
    }

    /// How finely checking the paths looks, at the tolerance every
    /// project is checked to.
    pub fn fineness(&self) -> Result<Fineness, VerifyError> {
        self.project.fineness(TOLERANCE).map_err(VerifyError::Stock)
    }

    /// What checking each path finds, one list for each path.
    pub fn findings(&self, tolerance: f64) -> Result<Vec<Vec<Finding>>, VerifyError> {
        self.project.check(&self.planned, tolerance)
    }
}

/// The names of the cases that are no project of the previous engine's.
pub const OWN: [&str; 27] = [
    "cad_demo_three",
    "cad_demo_two",
    "chamfer_boss",
    "chamfer_post",
    "chamfer_post_arcs",
    "compound_face",
    "disc_ribs",
    "drilled_plate",
    "drilled_plate_calls",
    "pocket_boss",
    "pocket_foot",
    "pocket_leaves",
    "profile_boss_arcs",
    "profile_boss_fast_feed",
    "profile_boss_passes",
    "profile_boss_restate",
    "profile_boss_stretches",
    "profile_pocket_ramp",
    "profile_wear",
    "profile_wear_calls",
    "round_pocket",
    "side_groove",
    "side_slot_fixtures",
    "spot_ream",
    "tilted_drill",
    "tilted_face",
    "tilted_tap",
];

/// The cases that are a project's case cut another way, each with the
/// project whose old program it is compared with.
pub const OTHER_WAYS: [(&str, &str); 8] = [
    ("chamfer_whole", "chamfer"),
    ("edge_round_whole", "edge_round"),
    ("pocket_levels_helix", "pocket_levels"),
    ("pocket_levels_inch", "pocket_levels"),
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

/// One way a case holds its part: the setup's name, the project whose
/// old program cut the part held that way, and where that program's zero
/// is in the setup's frame.
pub type Held = (&'static str, &'static str, [f64; 3]);

/// The cases that hold their part more than one way, each with its
/// setups.
pub const SETUPS: [(&str, &[Held]); 1] = [(
    "side_slot_setups",
    &[
        ("Top", "side_slot", [0.0, 0.0, 0.0]),
        ("Side", "side_slot_side", [-30.0, 0.0, 0.0]),
    ],
)];

/// The ways a case holds its part, when it holds it more than one way.
pub fn held(name: &str) -> Option<&'static [Held]> {
    SETUPS
        .iter()
        .find(|(case, _)| *case == name)
        .map(|(_, setups)| *setups)
}

/// The new pipeline's case for a project, by its name. `None` for a
/// project there is no case for.
pub fn case(name: &str) -> Option<Result<Case, CaseError>> {
    let (text, machine) = match name {
        "cad_demo_three" => (
            include_str!("../cases/cad_demo_three.part"),
            trunnion_machine(),
        ),
        "cad_demo_two" => (include_str!("../cases/cad_demo_two.part"), owners_machine()),
        "cbore" => (include_str!("../cases/cbore.part"), machine()),
        "chamfer" => (include_str!("../cases/chamfer.part"), machine()),
        "chamfer_boss" => (include_str!("../cases/chamfer_boss.part"), machine()),
        "chamfer_post" => (include_str!("../cases/chamfer_post.part"), machine()),
        "chamfer_post_arcs" => (
            include_str!("../cases/chamfer_post_arcs.part"),
            arc_machine(),
        ),
        "chamfer_profile" => (include_str!("../cases/chamfer_profile.part"), machine()),
        "chamfer_whole" => (include_str!("../cases/chamfer_whole.part"), machine()),
        "compound_face" => (
            include_str!("../cases/compound_face.part"),
            trunnion_machine(),
        ),
        "cylinder_bore" => (include_str!("../cases/cylinder_bore.part"), machine()),
        "cylinder_boss" => (include_str!("../cases/cylinder_boss.part"), machine()),
        "cylinder_boss_arcs" => (
            include_str!("../cases/cylinder_boss_arcs.part"),
            arc_machine(),
        ),
        "disc_ribs" => (include_str!("../cases/disc_ribs.part"), vmc_machine()),
        "disc_step" => (include_str!("../cases/disc_step.part"), machine()),
        "drilled_plate" => (include_str!("../cases/drilled_plate.part"), machine()),
        "drilled_plate_calls" => (
            include_str!("../cases/drilled_plate_calls.part"),
            calling_machine(),
        ),
        "edge_round" => (include_str!("../cases/edge_round.part"), machine()),
        "edge_round_whole" => (include_str!("../cases/edge_round_whole.part"), machine()),
        "floor_derive" => (include_str!("../cases/floor_derive.part"), machine()),
        "floor_work_offset" => (include_str!("../cases/floor_work_offset.part"), machine()),
        "pocket_foot" => (include_str!("../cases/pocket_foot.part"), machine()),
        "pocket_leaves" => (include_str!("../cases/pocket_leaves.part"), machine()),
        "pocket_levels" => (include_str!("../cases/pocket_levels.part"), machine()),
        "pocket_levels_helix" => (include_str!("../cases/pocket_levels_helix.part"), machine()),
        "pocket_levels_inch" => (
            include_str!("../cases/pocket_levels_inch.part"),
            inch_machine(),
        ),
        "pocket_levels_ramp" => (include_str!("../cases/pocket_levels_ramp.part"), machine()),
        "pocket_boss" => (include_str!("../cases/pocket_boss.part"), machine()),
        "pocket_post" => (include_str!("../cases/pocket_post.part"), machine()),
        "profile_boss" => (include_str!("../cases/profile_boss.part"), machine()),
        "profile_boss_arc" => (
            include_str!("../cases/profile_boss_arc.part"),
            arc_machine(),
        ),
        "profile_boss_arcs" => (
            include_str!("../cases/profile_boss_arcs.part"),
            arc_machine(),
        ),
        "profile_boss_lead" => (include_str!("../cases/profile_boss_lead.part"), machine()),
        "profile_boss_passes" => (include_str!("../cases/profile_boss_passes.part"), machine()),
        "profile_boss_fast_feed" => (
            include_str!("../cases/profile_boss_fast_feed.part"),
            machine(),
        ),
        "profile_boss_restate" => (
            include_str!("../cases/profile_boss_restate.part"),
            machine(),
        ),
        "profile_boss_stretches" => (
            include_str!("../cases/profile_boss_stretches.part"),
            machine(),
        ),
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
        "profile_pocket_ramp" => (include_str!("../cases/profile_pocket_ramp.part"), machine()),
        "profile_pocket_lead" => (include_str!("../cases/profile_pocket_lead.part"), machine()),
        "profile_pocket_rough" => (
            include_str!("../cases/profile_pocket_rough.part"),
            machine(),
        ),
        "profile_pocket_rough_lead" => (
            include_str!("../cases/profile_pocket_rough_lead.part"),
            machine(),
        ),
        "profile_wear" => (include_str!("../cases/profile_wear.part"), arc_machine()),
        "profile_wear_calls" => (
            include_str!("../cases/profile_wear_calls.part"),
            calling_machine(),
        ),
        "round_pocket" => (include_str!("../cases/round_pocket.part"), machine()),
        "side_groove" => (include_str!("../cases/side_groove.part"), machine()),
        "side_slot_fixtures" => (include_str!("../cases/side_slot_fixtures.part"), machine()),
        "side_slot_setups" => (include_str!("../cases/side_slot_setups.part"), machine()),
        "step" => (include_str!("../cases/step.part"), machine()),
        "spot_ream" => (include_str!("../cases/spot_ream.part"), machine()),
        "tilted_drill" => (
            include_str!("../cases/tilted_drill.part"),
            tilting_machine(),
        ),
        "tilted_face" => (include_str!("../cases/tilted_face.part"), tilting_machine()),
        "tilted_tap" => (include_str!("../cases/tilted_tap.part"), tilting_machine()),
        _ => return None,
    };
    Some(Case::of(text, machine))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owners_mill_reads_with_its_own_travels_and_the_way_a_turns() {
        use bedev_machine::Joint;
        let machine = owners_machine();
        let mut travels = Vec::new();
        let mut tilts = Vec::new();
        for joint in &machine.joints {
            match joint {
                Joint::Linear { min, max, .. } => travels.push((*min, *max)),
                Joint::Rotary {
                    word,
                    axis,
                    through,
                    ..
                } if word == "A" => tilts.push((*axis, *through)),
                Joint::Rotary { .. } => {}
            }
        }
        assert_eq!(travels, [(-350.0, 350.0), (-420.0, 0.0), (-380.0, 0.0)]);
        // A positive turn of A tips the part's top toward +Y.
        // about a line 5 above the table's top.
        assert_eq!(
            tilts,
            [(V3::new(-1.0, 0.0, 0.0), P3::new(-209.0, -295.0, -425.0))]
        );
    }
    use bedev_machine::Held;
    use bedev_math::{P3, V3};
    use bedev_path::Motion;
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};

    /// A case by its name, planned once for all the tests that ask for
    /// it: planning gives the same paths each time, and the tests run
    /// side by side, so one that asks while another plans waits for it.
    fn planned(name: &str) -> &'static Case {
        static CASES: Mutex<BTreeMap<String, &'static OnceLock<Case>>> =
            Mutex::new(BTreeMap::new());
        // The lock is let go before planning, so a case that does not
        // plan fails its own tests and no others.
        let cell = *CASES
            .lock()
            .expect("nothing panics holding the lock")
            .entry(name.to_string())
            .or_insert_with(|| Box::leak(Box::new(OnceLock::new())));
        cell.get_or_init(|| case(name).expect("a case").expect("plans"))
    }

    /// The cases written from the previous engine's projects.
    const FROM_OLD: [&str; 29] = [
        "cbore",
        "chamfer",
        "chamfer_profile",
        "chamfer_whole",
        "cylinder_bore",
        "cylinder_boss",
        "cylinder_boss_arcs",
        "disc_step",
        "edge_round",
        "edge_round_whole",
        "floor_derive",
        "floor_work_offset",
        "pocket_levels",
        "pocket_levels_helix",
        "pocket_levels_inch",
        "pocket_levels_ramp",
        "pocket_post",
        "profile_boss",
        "profile_boss_arc",
        "profile_boss_lead",
        "profile_pocket",
        "profile_pocket_arc",
        "profile_pocket_clear",
        "profile_pocket_clear_rough",
        "profile_pocket_lead",
        "profile_pocket_rough",
        "profile_pocket_rough_lead",
        "side_slot_setups",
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
        let case = planned("step");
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
            let case = planned(name);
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
            let case = planned(name);
            let text = case.program().expect("written");
            assert!(text.contains(&format!("\n{offset}\n")), "{name}");
            assert_eq!(text.contains("\nM00\n"), held(name).is_some(), "{name}");
            let sections = bedev_machine::read(&case.machine, &text).expect("read");
            let steps: usize = case.paths().map(|p| p.steps.len()).sum();
            let moves = sections.iter().flat_map(|s| &s.moves);
            // A move for each step, but that an arc stands for the
            // steps along it.
            if moves.clone().any(|m| m.arc.is_some()) {
                assert!(moves.count() < steps, "{name}");
            } else {
                assert_eq!(steps, moves.count(), "{name}");
            }
            programs_of(name, case, &text);
        }
    }

    /// Says that a case has a program for each setup, and one that holds
    /// its part one way the one program `text` it had, and that each
    /// reads back to its own runs' paths.
    fn programs_of(name: &str, case: &Case, text: &str) {
        let programs = case.programs().expect("written");
        match held(name) {
            None => {
                assert_eq!(programs.len(), 1, "{name}");
                assert_eq!(programs[0].text, text, "{name}");
                assert_eq!(programs[0].runs, 0..case.planned.len(), "{name}");
            }
            Some(setups) => {
                let names: Vec<&str> = programs
                    .iter()
                    .map(|p| case.project.setups[p.setup].name.as_str())
                    .collect();
                let held: Vec<&str> = setups.iter().map(|(setup, ..)| *setup).collect();
                assert_eq!(names, held, "{name}");
            }
        }
        for program in &programs {
            assert!(!program.text.contains("\nM00\n"), "{name}");
            let sections = bedev_machine::read(&case.machine, &program.text).expect("read");
            assert_eq!(sections.len(), program.runs.len(), "{name}");
            for (section, run) in sections.iter().zip(program.runs.clone()) {
                // A move for each step, but that an arc stands for the
                // steps along it.
                let steps = &case.planned[run].path.steps;
                if section.moves.iter().any(|m| m.arc.is_some()) {
                    assert!(section.moves.len() < steps.len(), "{name}");
                    continue;
                }
                assert_eq!(section.moves.len(), steps.len(), "{name}");
                let setup = &case.project.setups[case.project.runs[run].setup];
                for (m, s) in section.moves.iter().zip(steps) {
                    let back = setup.on_part(&case.machine.pose(&m.values, setup.sits));
                    assert!((back.tip - s.pose.tip).length() < 2e-3, "{name}");
                    assert!((back.axis - s.pose.axis).length() < 1e-5, "{name}");
                }
            }
        }
    }

    #[test]
    fn the_tilted_face_goes_through_every_stage_on_a_turned_table() {
        let case = planned("tilted_face");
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
        // No line turns it to anywhere else.
        let turned = text
            .lines()
            .filter(|l| !l.starts_with('(') && l.contains(" A"));
        assert!(turned.clone().count() > 1, "{text}");
        assert!(turned.clone().all(|l| l.contains(" A-30.000")), "{text}");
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
    fn the_compound_face_tilts_and_turns_the_table_and_holds_both_through_the_path() {
        let case = planned("compound_face");
        let path = case.paths().next().expect("one path");
        // The tool leans from every axis of the frame.
        let axis = path.steps[0].pose.axis;
        assert!((axis - V3::new(-1.0, -1.0, 1.0) * (1.0 / 3.0_f64.sqrt())).length() < 1e-9);
        assert!(path.has_fixed_axis());
        let found = case.findings(0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        // Both joints are turned before the tool comes down, and every
        // move after says both. The front side is faced with the tilt at
        // its limit.
        let text = case.program().expect("written");
        let turns: Vec<&str> = text.lines().filter(|l| l.starts_with("G00 A")).collect();
        assert_eq!(turns, ["G00 A-54.736 C45.000", "G00 A-90.000 C0.000"]);
        let sections = bedev_machine::read(&case.machine, &text).expect("read");
        assert_eq!(sections.len(), 2);
        for (section, path) in sections.iter().zip(case.paths()) {
            assert_eq!(section.moves.len(), path.steps.len());
            let turned = &section.moves[0].values[3..];
            for (m, s) in section.moves.iter().zip(&path.steps) {
                assert_eq!(&m.values[3..], turned);
                let pose = case.machine.pose(&m.values, case.project.setups[0].sits);
                assert!((pose.tip - s.pose.tip).length() < 2e-3);
                assert!((pose.axis - s.pose.axis).length() < 1e-5);
            }
        }
    }

    #[test]
    fn the_compound_face_ends_with_both_joints_that_turn_where_the_machine_says() {
        let mut case = planned("compound_face").clone();
        let text = format!(
            "{}\nend_at C 0\nend_at A 0\n",
            include_str!("../cases/trunnion_mill.machine")
        );
        case.machine = bedev_project::machine(&text).expect("reads");
        let program = case.program().expect("written");
        assert!(
            program.ends_with("G53 G00 Z0\nG00 A0.000 C0.000\nM30\n%\n"),
            "{program}"
        );
        assert_eq!(
            bedev_machine::read(&case.machine, &program).map(|s| s.len()),
            Ok(2)
        );
    }

    #[test]
    fn each_brake_of_the_compound_face_lets_go_only_for_its_own_joints_turns() {
        let mut case = planned("compound_face").clone();
        let text = format!(
            "{}\nend_at A 0\nend_at C 0\nclamp A \"M10\"\nrelease A \"M11\"\nclamp C \"M12\"\nrelease C \"M13\"\n",
            include_str!("../cases/trunnion_mill.machine")
        );
        case.machine = bedev_project::machine(&text).expect("reads");
        let program = case.program().expect("written");
        // Both joints turn for each path, so both brakes let go before
        // the turn and hold after it.
        for turn in ["G00 A-54.736 C45.000", "G00 A-90.000 C0.000"] {
            assert!(
                program.contains(&format!("\nM11\nM13\n{turn}\nM10\nM12\n")),
                "{program}"
            );
        }
        // At the end only A turns: C already stands at 0.
        assert!(
            program.ends_with("G53 G00 Z0\nM11\nG00 A0.000 C0.000\nM30\n%\n"),
            "{program}"
        );
        let sections = bedev_machine::read(&case.machine, &program).expect("read");
        let clamped = [Held::Clamped, Held::Clamped];
        for m in sections.iter().flat_map(|s| &s.moves) {
            assert_eq!(m.held[3..], clamped);
        }
    }

    #[test]
    #[ignore = "slow"]
    fn the_block_proposed_from_its_model_is_cut_on_the_owners_mill_with_nothing_found() {
        let case = planned("cad_demo_two");
        let found = case.findings(0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        let programs = case.programs().expect("written");
        let names: Vec<&str> = programs
            .iter()
            .map(|p| case.project.setups[p.setup].name.as_str())
            .collect();
        assert_eq!(names, ["Top", "Back"]);
    }

    #[test]
    #[ignore = "slow"]
    fn the_tube_is_cut_through_both_ends_tilted_a_quarter_turn_and_its_held_end_faced_after() {
        let case = planned("cad_demo_three");
        let found = case.findings(0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        let programs = case.programs().expect("written");
        let names: Vec<&str> = programs
            .iter()
            .map(|p| case.project.setups[p.setup].name.as_str())
            .collect();
        assert_eq!(names, ["Ends", "Back"]);
        let mut turning = 0;
        for program in &programs {
            let sections = bedev_machine::read(&case.machine, &program.text).expect("read");
            assert_eq!(sections.len(), program.runs.len());
            for (section, run) in sections.iter().zip(program.runs.clone()) {
                let path = &case.planned[run].path;
                if !path.has_fixed_axis() {
                    turning += 1;
                }
                // From the end at z 30 with C at nothing, from the end at
                // z 0 with C a half turn on, the tilt within the walls'
                // lean of a quarter turn; the end at z 0 faced with
                // neither turned.
                let from_top = path.steps[0].pose.axis.z > 0.0;
                let (a, c) = match case.project.setups[program.setup].name.as_str() {
                    "Ends" if from_top => (90.0, 0.0),
                    "Ends" => (90.0, -180.0),
                    _ => (0.0, 0.0),
                };
                for m in &section.moves {
                    assert!((m.values[3] - a).abs() <= 2.5, "{:?}", m.values);
                    assert!((m.values[4] - c).abs() <= 2.5, "{:?}", m.values);
                }
            }
        }
        // Both walls are cut with the axis turning, in inverse time.
        assert_eq!(turning, 2);
        assert!(programs[0].text.contains("\nG93\n"));
        assert!(!programs[1].text.contains("\nG93\n"));
    }

    #[test]
    #[ignore = "slow"]
    fn the_ribbed_disc_is_cut_in_one_setup_leaving_only_the_tools_radius_in_the_bosses_corners() {
        let case = planned("disc_ribs");
        let project = &case.project;
        let report = reported(project, &case.planned);
        for (run, said) in report.runs.iter().enumerate() {
            assert_eq!(said.findings.as_deref(), Some(&[][..]), "run {run}");
            let body = said.body.as_ref().expect("the body");
            assert!(body.touches.is_empty(), "run {run}: {:?}", body.touches);
            assert!(body.unjudged.is_empty(), "run {run}: {:?}", body.unjudged);
        }
        // Each wall that stands on the floor is cut by a run.
        for name in ["Walls1", "Walls2", "Walls3", "Walls4", "Floor1", "Outer1"] {
            let surface = project.surfaces.iter().position(|s| s.name == name);
            let cut = project.runs.iter().any(|r| r.cut.surface() == surface);
            assert!(surface.is_some() && cut, "{name}");
        }
        // Something is left, and it stands in the corner where a boss's
        // arms meet, on the side the tool is, no farther from the corner
        // than the finishing tool's radius leaves there: nowhere else on
        // the floor or round the walls is the stock outside the finished
        // part, and more than the tolerance under the stock's surface, by
        // more than the chord the runs go round arcs to as well.
        let left = report.leftover.expect("the leftover");
        assert!(left.cells > 0, "{left}");
        let radius = 3.0;
        let last = &case.planned.last().expect("a path").after;
        let mut seen = 0;
        for z in [20.5, 25.0, 29.5] {
            for i in 0..=244 {
                for j in 0..=244 {
                    let p = P3::new(-61.0 + 0.5 * i as f64, -61.0 + 0.5 * j as f64, z);
                    let deep = 0.01 + 0.01;
                    if last.distance_at(p) >= -deep || project.finished(p) <= deep {
                        continue;
                    }
                    let side = p.x.signum();
                    let (dx, dy) = (p.x - 20.5 * side, p.y + 8.0);
                    let near = (dx * dx + dy * dy).sqrt() < radius * 2.0_f64.sqrt();
                    assert!(near && dx * side > 0.0 && dy > 0.0, "{p:?}");
                    seen += 1;
                }
            }
        }
        assert!(seen > 0);
        // One program, for `Top`, read back as the runs it writes.
        let programs = case.programs().expect("written");
        assert_eq!(programs.len(), 1);
        let program = &programs[0];
        assert_eq!(project.setups[program.setup].name, "Top");
        let sections = bedev_machine::read(&case.machine, &program.text).expect("read");
        assert_eq!(sections.len(), project.runs.len());
    }

    /// How far a point is from the axis of a hole, and how high above
    /// its mouth.
    fn in_hole(case: &Case, curve: usize, p: P3) -> (f64, f64) {
        let drawn = &case.project.curves[curve];
        let frame = &case.project.frames[drawn.frame];
        let (centre, _) = drawn.circle().expect("a circle");
        let d = p - frame.at(centre);
        let up = d.dot(frame.normal);
        ((d - frame.normal * up).length(), up)
    }

    #[test]
    fn the_plate_is_drilled_through_at_its_corners_and_part_way_in_its_middle() {
        let case = planned("drilled_plate");
        let found = case.findings(0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        let (pecked, plain) = (&case.planned[0], &case.planned[1]);
        // Each corner hole in its turn, the tip on its axis, down to the
        // point's length past 13, no bite deeper than the peck.
        let holes = case.project.runs[0].cut.holes().to_vec();
        assert_eq!(holes.len(), 4);
        let point = case.project.tools[0].tool.point_len().expect("a point");
        let cuts: Vec<P3> = pecked
            .path
            .steps
            .iter()
            .filter(|s| s.motion != Motion::Reposition)
            .map(|s| s.pose.tip)
            .collect();
        assert_eq!(cuts.len() % 4, 0);
        for (hole, bites) in holes.iter().zip(cuts.chunks(cuts.len() / 4)) {
            let mut reached = 0.0;
            for &tip in bites {
                let (off, up) = in_hole(case, *hole, tip);
                assert!(off < 1e-9);
                assert!(-up > reached && -up - reached <= 3.4 + 1e-9);
                reached = -up;
            }
            assert!((reached - 13.0 - point).abs() < 1e-9);
        }
        // Every hole is open from the plate's top out of its far side,
        // and the plate stands beside it.
        for &hole in &holes {
            let frame = &case.project.frames[case.project.curves[hole].frame];
            let (centre, _) = case.project.curves[hole].circle().expect("a circle");
            for down in [0.3, 6.0, 11.7] {
                let at = |off: f64| frame.at([centre[0] + off, centre[1]]) + frame.normal * -down;
                assert!(pecked.after.distance_at(at(0.0)) > 0.0);
                assert!(pecked.after.distance_at(at(1.5)) > 0.0);
                assert!(pecked.after.distance_at(at(2.0)) < 0.0);
            }
        }
        // The middle hole ends in the plate, under the cone its walls
        // say.
        let tip = plain.path.steps[1].pose.tip;
        let (off, up) = in_hole(case, case.project.runs[1].cut.holes()[0], tip);
        let point = case.project.tools[1].tool.point_len().expect("a point");
        assert!(off < 1e-9 && (up + 8.0 + point).abs() < 1e-9);
        assert!(plain.after.distance_at(tip + V3::Z * -0.3) < 0.0);
        // Nothing is left standing in any hole.
        let last = &case.planned[1].after;
        let part = |p: P3| case.project.finished(p);
        let left = bedev_verify::leftover(&part, last, 0.05, 1).expect("measured");
        assert!(left.deepest.is_none(), "{:?}", left.deepest);
        let text = case.program().expect("written");
        let sections = bedev_machine::read(&case.machine, &text).expect("read");
        assert_eq!(sections.len(), 2);
    }

    #[test]
    fn the_plate_of_a_machine_that_calls_its_cycles_is_a_call_and_a_move_to_each_hole() {
        let case = planned("drilled_plate_calls");
        let found = case.findings(0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        let text = case.program().expect("written");
        // Each run is its cycle called once, and no cut is a move.
        let calls: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("MCALL "))
            .map(|call| &call[..call.find('(').expect("a bracket")])
            .collect();
        assert_eq!(calls, ["CYCLE82", "CYCLE83", "CYCLE81", "CYCLE84"]);
        assert_eq!(text.lines().filter(|l| *l == "MCALL").count(), 4);
        assert!(!text.lines().any(|l| l.starts_with("G1 ")), "{text}");
        // The spot, the pecks and the drill say their feed before the
        // call, and the tap its pitch and the spindle's speed in it.
        let fed: Vec<&str> = text.lines().filter(|l| l.starts_with('F')).collect();
        assert_eq!(fed, ["F100.000", "F120.000", "F150.000"]);
        assert!(text.contains(",0.800,0,500,500)\n"), "{text}");
        // A move to each hole follows its call: five, four, one, four.
        let lines: Vec<&str> = text.lines().collect();
        let holes = |call: &str| {
            let at = lines.iter().position(|l| l.contains(call)).expect("it");
            let after = lines[at + 1..].iter();
            after.take_while(|l| l.starts_with("G0 ")).count()
        };
        let made = ["CYCLE82", "CYCLE83", "CYCLE81", "CYCLE84"].map(holes);
        assert_eq!(made, [5, 4, 1, 4]);
        // The drill's bites are the path's: read back, each run is a
        // move for every step, where the path has it.
        assert!(case.planned[1].path.steps.len() > 4 * 12);
        programs_of("drilled_plate_calls", case, &text);
        // The edge whose lengths apply is said for every run, after the
        // line that takes them off.
        assert_eq!(text.lines().filter(|l| *l == "D1").count(), 4);
    }

    #[test]
    fn walls_are_brought_to_size_by_the_register_of_the_edge_in_the_spindle() {
        let case = planned("profile_wear_calls");
        let found = case.findings(0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        // The paths are those of the machine that names a register.
        let named = planned("profile_wear");
        assert!(case.paths().eq(named.paths()));
        let text = case.program().expect("written");
        let programs = case.programs().expect("written");
        assert_eq!(programs[0].worn, vec![vec!["G41".to_string()]; 2]);
        // The shift comes on and goes off on a move's own line, with no
        // register named there, the edge chosen where the tool is
        // readied.
        let on: Vec<&str> = text.lines().filter(|l| l.contains("G41")).collect();
        let off: Vec<&str> = text.lines().filter(|l| l.contains(" G40 ")).collect();
        assert_eq!((on.len(), off.len()), (2, 2), "{text}");
        assert!(on.iter().all(|l| l.starts_with("G1 G41 X")), "{text}");
        assert!(off.iter().all(|l| l.starts_with("G1 G40 X")), "{text}");
        assert_eq!(text.lines().filter(|l| *l == "D1").count(), 2);
        // Read back, the cuts between are made shifted.
        let sections = bedev_machine::read(&case.machine, &text).expect("read");
        for section in &sections {
            assert!(section.moves.iter().any(|m| m.shift.is_some()));
        }
    }

    #[test]
    fn a_hole_square_to_the_bevel_is_drilled_with_the_table_turned() {
        let case = planned("tilted_drill");
        let found = case.findings(0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        let path = &case.planned[1].path;
        let lean = V3::new(0.0, -0.5, 3.0_f64.sqrt() / 2.0);
        assert!(path
            .steps
            .iter()
            .all(|s| (s.pose.axis - lean).length() < 1e-9));
        let hole = case.project.runs[1].cut.holes()[0];
        let point = case.project.tools[1].tool.point_len().expect("a point");
        let mut deepest = 0.0_f64;
        for s in &path.steps {
            let (off, up) = in_hole(case, hole, s.pose.tip);
            assert!(off < 1e-9);
            // The drill comes out to a lift above the bevel the face
            // left, and no higher.
            assert!(up <= 5.0 + 1e-6, "{up}");
            deepest = deepest.max(-up);
        }
        assert!((deepest - 6.0 - point).abs() < 1e-9);
        let text = case.program().expect("written");
        let drilled = text.split("M06 T2").nth(1).expect("the drill's part");
        let moves: Vec<&str> = drilled.lines().filter(|l| l.starts_with("G0")).collect();
        assert_eq!(moves[0], "G00 A-30.000");
        // No line turns it to anywhere else.
        let turned = drilled.lines().filter(|l| l.contains(" A"));
        assert!(turned.clone().count() > 1, "{text}");
        assert!(turned.clone().all(|l| l.contains(" A-30.000")), "{text}");
    }

    #[test]
    fn the_boss_on_a_machine_that_takes_arcs_is_the_same_path_in_fewer_lines() {
        let chords = planned("profile_boss");
        let arcs = planned("profile_boss_arcs");
        let steps = |case: &Case| -> Vec<bedev_path::Step> {
            case.paths().flat_map(|p| p.steps.clone()).collect()
        };
        assert_eq!(steps(chords), steps(arcs));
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

    /// A program without its comments, which the cases' machines write in
    /// round brackets.
    fn bare(text: &str) -> String {
        let comment = |line: &&str| line.starts_with('(') && line.ends_with(')');
        let kept = text.lines().filter(|line| !comment(line));
        kept.map(|line| format!("{line}\n")).collect()
    }

    /// A program read back, held against the steps it was written from:
    /// how many of its moves are arcs.
    fn read_back(case: &Case, text: &str) -> usize {
        let sections = bedev_machine::read(&case.machine, text).expect("read");
        let steps: Vec<&bedev_path::Step> = case.paths().flat_map(|p| &p.steps).collect();
        let moves: Vec<_> = sections.iter().flat_map(|s| &s.moves).collect();
        // Each move ends on a step of the path, in the path's order, and
        // the last on the last: an arc stands for the steps along it.
        let mut at = 0;
        for m in &moves {
            let pose = case.machine.pose(&m.values, case.project.setups[0].sits);
            let near = |s: &bedev_path::Step| {
                (pose.tip - s.pose.tip).length() < 2e-3 && (pose.axis - s.pose.axis).length() < 1e-5
            };
            at += steps[at..].iter().position(|s| near(s)).expect("a step") + 1;
        }
        assert_eq!(at, steps.len());
        moves.iter().filter(|m| m.arc.is_some()).count()
    }

    #[test]
    fn a_round_boss_is_gone_round_in_chords_or_in_one_arc_at_each_level_as_the_machine_takes() {
        let chords = planned("cylinder_boss");
        let arcs = planned("cylinder_boss_arcs");
        let steps = |case: &Case| -> Vec<bedev_path::Step> {
            case.paths().flat_map(|p| p.steps.clone()).collect()
        };
        assert_eq!(steps(chords), steps(arcs));
        // Every cut that follows the wall ends on one circle about the
        // boss's axis, a tool's radius and no more than the chord
        // tolerance off the wall.
        let path = chords.paths().next().expect("one path");
        let mut round = 0;
        for pair in path.steps.windows(2) {
            let (a, b) = (pair[0].pose.tip, pair[1].pose.tip);
            if pair[1].motion != Motion::Reposition && (a.z - b.z).abs() < 1e-9 {
                for p in [a, b] {
                    let far = ((p.x - 50.0).powi(2) + (p.y - 50.0).powi(2)).sqrt();
                    assert!((25.0..=25.001 + 1e-9).contains(&far), "{far}");
                }
                round += 1;
            }
        }
        assert!(round > 300, "{round}");
        let (long, short) = (
            chords.program().expect("written"),
            arcs.program().expect("written"),
        );
        // Three levels, and one arc all the way round at each.
        assert_eq!(short.lines().filter(|l| l.starts_with("G02 ")).count(), 3);
        assert!(bare(&short).lines().count() < 30, "{short}");
        assert!(long.lines().count() > 1000);
        assert!(!long.contains("G02") && !long.contains("G03"));
        assert_eq!(read_back(arcs, &short), 3);
        assert_eq!(read_back(chords, &long), 0);
    }

    #[test]
    fn a_boss_with_corners_is_gone_round_in_an_arc_at_each_corner() {
        let case = planned("profile_boss_arc");
        let text = case.program().expect("written");
        assert_eq!(text.lines().filter(|l| l.starts_with("G02 ")).count(), 4);
        assert_eq!(read_back(case, &text), 4);
    }

    #[test]
    fn a_round_bore_and_a_pocket_round_a_round_post_keep_to_their_circles() {
        // The bore's tool is inside a circle of 40 about 50 50, and its
        // centre never farther from the axis than 15.
        let bore = planned("cylinder_bore");
        for s in bore.paths().flat_map(|p| &p.steps) {
            let far = ((s.pose.tip.x - 50.0).powi(2) + (s.pose.tip.y - 50.0).powi(2)).sqrt();
            assert!(far <= 15.0 + 1e-9, "{far}");
        }
        let text = bore.program().expect("written");
        assert_eq!(read_back(bore, &text), 0);
        // The pocket's tool never comes nearer the post's axis than the
        // post's radius and its own, at any height it cuts at.
        let post = planned("pocket_post");
        let mut nearest = f64::INFINITY;
        for s in post.paths().flat_map(|p| &p.steps) {
            if s.motion != Motion::Reposition {
                let far = ((s.pose.tip.x - 50.0).powi(2) + (s.pose.tip.y - 50.0).powi(2)).sqrt();
                nearest = nearest.min(far);
            }
        }
        assert!(
            (11.0 - 1e-9..=11.001 + 1e-9).contains(&nearest),
            "{nearest}"
        );
    }

    #[test]
    fn the_block_stood_on_its_side_is_cut_as_the_machine_sees_it() {
        let case = planned("side_slot_setups");
        let (top, side) = (&case.planned[0], &case.planned[1]);
        // In the part's frame the slot's tool lies along -x, and it
        // comes in over the step the first run cut.
        let out = V3::new(-1.0, 0.0, 0.0);
        assert!(side.path.steps.iter().all(|s| s.pose.axis == out));
        assert!(!top.after.material_at(P3::new(1.5, 20.0, -9.0)));
        assert!(top.after.material_at(P3::new(1.5, 20.0, -11.0)));
        assert!(!side.after.material_at(P3::new(1.5, 20.0, -11.0)));
        // The program stops once, between the two setups, and reads back
        // to each setup's poses as the machine sees them: the tool along
        // the spindle, and the slot 3 below the face that is up.
        let text = case.program().expect("written");
        assert_eq!(text.lines().filter(|l| *l == "M00").count(), 1);
        let sections = bedev_machine::read(&case.machine, &text).expect("read");
        assert_eq!((sections[0].moved, sections[1].moved), (false, true));
        assert_eq!((sections[0].offset, sections[1].offset), (0, 1));
        for (name, section) in ["Top", "Side"].into_iter().zip(&sections) {
            let seen = case.seen(name, [0.0; 3]);
            assert_eq!(seen.len(), 1);
            assert_eq!(section.moves.len(), seen[0].steps.len());
            for (m, s) in section.moves.iter().zip(&seen[0].steps) {
                let pose = case.machine.pose(&m.values, P3::ORIGIN);
                assert!((pose.tip - s.pose.tip).length() < 2e-3);
                assert_eq!(s.pose.axis, case.machine.spindle);
            }
        }
        let lowest = sections[1].moves.iter().map(|m| m.values[2]);
        assert_eq!(lowest.fold(f64::INFINITY, f64::min), -3.0);
        // Measured from the old program's zero, the slot is where the
        // old project drew it.
        let seen = case.seen("Side", [-30.0, 0.0, 0.0]);
        let cuts = seen[0]
            .steps
            .iter()
            .filter(|s| s.motion != Motion::Reposition);
        assert!(cuts.clone().count() > 4);
        for cut in cuts {
            let tip = cut.pose.tip;
            assert!((9.5 - 1e-9..=21.5 + 1e-9).contains(&tip.x), "{tip:?}");
            assert!((19.5 - 1e-9..=20.5 + 1e-9).contains(&tip.y), "{tip:?}");
        }
    }

    #[test]
    fn the_part_written_in_inches_is_the_same_paths_and_a_program_in_inches() {
        let mm = planned("pocket_levels");
        let inch = planned("pocket_levels_inch");
        assert_eq!(inch.project.units, bedev_project::Unit::Inch);
        // The same steps, each pose within a billionth of a millimetre
        // and each feed the same to as near.
        let steps = |case: &Case| -> Vec<bedev_path::Step> {
            case.paths().flat_map(|p| p.steps.clone()).collect()
        };
        let (a, b) = (steps(mm), steps(inch));
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            assert!((a.pose.tip - b.pose.tip).length() < 1e-9);
            assert_eq!(a.pose.axis, b.pose.axis);
            match (a.motion, b.motion) {
                (Motion::Reposition, Motion::Reposition) => {}
                (Motion::Cut { feed: fa, .. }, Motion::Cut { feed: fb, .. }) => {
                    assert!((fa - fb).abs() < 1e-9)
                }
                other => panic!("{other:?}"),
            }
        }
        // The program says it is in inches, with four decimal places:
        // the pocket's floor 12 mm down and the feed of 800 mm a minute.
        let text = inch.program().expect("written");
        assert_eq!(text.lines().nth(1), Some("G20"));
        assert!(text.contains(" Z-0.4724"), "{text}");
        assert!(text.contains(" F31.4961"), "{text}");
        assert!(text.contains("\nM03 S3000.0000\n"), "{text}");
        // Read back it is millimetres again, where the paths are.
        let sections = bedev_machine::read(&inch.machine, &text).expect("read");
        assert_eq!(sections[0].moves.len(), a.len());
        for (m, s) in sections[0].moves.iter().zip(&a) {
            let pose = inch.machine.pose(&m.values, P3::ORIGIN);
            assert!((pose.tip - s.pose.tip).length() < 3e-3);
            if let (Some(read), Motion::Cut { feed, .. }) = (m.feed, s.motion) {
                assert!((read - feed).abs() < 2e-3);
            }
        }
        // On a machine that states no unit the same project is written
        // in millimetres, as the millimetre case is.
        // What each says it was written from is its own.
        let lines = |program: Result<String, ProgramError>| program.map(|text| bare(&text));
        let plain = inch.project.program(&mm.machine, &inch.planned);
        assert_eq!(lines(plain), lines(mm.program()));
        // And the millimetre project, on the machine that takes either,
        // is written in millimetres with the word that says so.
        let either = mm.project.program(&inch.machine, &mm.planned);
        assert_eq!(lines(either), lines(mm.program()));
    }

    #[test]
    fn the_disc_is_round_and_the_pass_round_its_pad_runs_off_it() {
        let case = planned("disc_step");
        let blank = case.project.stock().expect("stock");
        // Inside the round, and at a corner of the box about it.
        assert!(blank.material_at(P3::new(0.0, 59.0, -5.0)));
        assert!(!blank.material_at(P3::new(55.0, 55.0, -5.0)));
        // The level is cut down round the pad, which is left standing.
        let (level, pass) = (&case.planned[0], &case.planned[1]);
        assert!(!level.after.material_at(P3::new(0.0, 0.0, -5.0)));
        assert!(level.after.material_at(P3::new(0.0, 0.0, -11.0)));
        assert!(pass.after.material_at(P3::new(44.0, 0.0, -5.0)));
        // The pass goes round the pad with the tool's centre past the
        // round, over nothing.
        let far = |p: P3| (p.x * p.x + p.y * p.y).sqrt();
        let cuts = pass
            .path
            .steps
            .iter()
            .filter(|s| s.motion != Motion::Reposition);
        assert!(cuts.clone().count() > 8);
        assert!(cuts.clone().any(|s| far(s.pose.tip) > 60.0));
    }

    /// The cases that break an edge, each with the surface whose edge it
    /// is.
    const BROKEN: [(&str, &str); 6] = [
        ("chamfer", "Bore"),
        ("chamfer_boss", "Rim"),
        ("chamfer_post", "Post"),
        ("chamfer_post_arcs", "Post"),
        ("edge_round", "Bore"),
        ("round_pocket", "Wall"),
    ];

    /// What checking says of a project's paths, but for how much of the
    /// tool is in the cut.
    fn reported(project: &Project, planned: &[Planned]) -> bedev_project::Report {
        let checks = bedev_project::Checks {
            engagement: false,
            ..bedev_project::Checks::ALL
        };
        project.report(planned, checks, 0.01).expect("checked")
    }

    #[test]
    fn an_edge_that_is_broken_leaves_nothing_standing_and_one_that_is_not_stands_at_the_edge() {
        for (name, edge) in BROKEN {
            let case = planned(name);
            let project = &case.project;
            assert_eq!(project.runs.last().map(|r| r.cut.word()), Some("Edge"));
            let walls = project
                .surfaces
                .iter()
                .find(|s| s.name == edge)
                .and_then(|s| s.extrude())
                .expect("walls");
            let size = walls.broken().expect("a broken edge").size();
            // The pass is one height, with the tool's tip under the
            // walls' high end and over their low one.
            let path = &case.planned.last().expect("a path").path;
            let n = path.steps.len();
            let tip = walls.locate(path.steps[1].pose.tip).1;
            assert!(tip < walls.high() - size && tip > walls.low(), "{name}");
            for step in &path.steps[1..n - 1] {
                assert_ne!(step.motion, Motion::Reposition, "{name}");
                assert!((walls.locate(step.pose.tip).1 - tip).abs() < 1e-9, "{name}");
            }
            let report = reported(project, &case.planned);
            for run in &report.runs {
                assert_eq!(run.findings.as_deref(), Some(&[][..]), "{name}");
                let body = run.body.as_ref().expect("the body");
                assert!(body.touches.is_empty(), "{name}: {:?}", body.touches);
            }
            let left = report.leftover.expect("the leftover");
            assert_eq!(left.cells, 0, "{name}: {:?}", left.deepest);

            // Without the last run the sharp edge stands, and what is
            // thickest stands at it: within the break's size of the walls
            // and of their high end.
            let before = &case.planned[..case.planned.len() - 1];
            let mut sharp = project.clone();
            sharp.runs.pop();
            let left = reported(&sharp, before).leftover.expect("the leftover");
            assert!(left.cells > 0, "{name}");
            let thickest = left.deepest.expect("a place");
            assert!(thickest.thickness > 0.25 * size, "{name}: {thickest:?}");
            assert!(walls.distance_tool_side(thickest.at).abs() < 0.02, "{name}");
            let (_, height) = walls.locate(thickest.at);
            let under = walls.high() - height;
            assert!(under > -0.02 && under < size + 0.02, "{name}: {thickest:?}");
        }
    }

    #[test]
    fn a_round_edge_is_broken_in_chords_or_in_an_arc_as_the_machine_takes() {
        let chords = planned("chamfer_post");
        let arcs = planned("chamfer_post_arcs");
        let steps = |case: &Case| -> Vec<bedev_path::Step> {
            case.paths().flat_map(|p| p.steps.clone()).collect()
        };
        assert_eq!(steps(chords), steps(arcs));
        // Every cut of the pass ends on one circle about the post's
        // axis: as far from its wall as the chamfer mill is set, and no
        // more than the chord tolerance farther.
        let pass = &arcs.planned[1].path;
        let far = |p: P3| (p.x * p.x + p.y * p.y).sqrt();
        let first = far(pass.steps[1].pose.tip);
        assert!(first > 12.5 + 0.25 && first < 12.5 + 5.75, "{first}");
        for step in &pass.steps[1..pass.steps.len() - 1] {
            assert!((far(step.pose.tip) - first).abs() < 1e-9);
        }
        let (long, short) = (
            chords.program().expect("written"),
            arcs.program().expect("written"),
        );
        assert!(!long.contains("G02 ") && !long.contains("G03 "));
        assert_eq!(read_back(chords, &long), 0);
        // One arc round the wall and one round the edge.
        assert_eq!(read_back(arcs, &short), 2);
        assert!(short.lines().count() * 8 < long.lines().count());
    }

    #[test]
    fn walls_that_say_what_bounds_them_are_cut_and_nothing_is_gouged_or_left_standing() {
        for (name, walls) in [
            ("pocket_boss", vec!["PocketWalls", "BossWalls"]),
            ("chamfer_whole", vec!["Boss"]),
            ("edge_round_whole", vec!["Boss"]),
        ] {
            let case = planned(name);
            let project = &case.project;
            for walls in walls {
                let walls = project
                    .surfaces
                    .iter()
                    .find(|s| s.name == walls)
                    .and_then(|s| s.extrude())
                    .expect("walls");
                assert!(walls.bounding().count() == 1, "{name}");
            }
            let report = reported(project, &case.planned);
            for run in &report.runs {
                assert_eq!(run.findings.as_deref(), Some(&[][..]), "{name}");
                assert!(
                    run.body.as_ref().expect("the body").touches.is_empty(),
                    "{name}"
                );
            }
            assert_eq!(report.leftover.expect("the leftover").cells, 0, "{name}");
            let text = case.program().expect("written");
            bedev_machine::read(&case.machine, &text).expect("read back");
        }
        // The boss stands, the bore beside it is empty, and the block
        // between the bore and the moat is kept.
        let whole = planned("chamfer_whole");
        let last = &whole.planned.last().expect("a run").after;
        assert!(last.material_at(P3::new(90.0, 50.0, -6.0)));
        assert!(!last.material_at(P3::new(30.0, 50.0, -6.0)));
        assert!(!last.material_at(P3::new(115.0, 50.0, -6.0)));
        assert!(last.material_at(P3::new(30.0, 85.0, -6.0)));
        assert!(whole.project.finished(P3::new(30.0, 85.0, -6.0)) < -5.0);
    }

    #[test]
    #[ignore = "slow"]
    fn rounds_at_the_foot_of_walls_are_kept_out_of_and_then_cut_with_nothing_left() {
        let case = planned("pocket_foot");
        let report = reported(&case.project, &case.planned);
        for run in &report.runs {
            assert_eq!(run.findings.as_deref(), Some(&[][..]));
        }
        assert_eq!(report.leftover.expect("the leftover").cells, 0);
        // The round is in the part beside the pocket's wall and beside
        // the boss's, and the stock has it once it is cut.
        let after = &case.planned.last().expect("a run").after;
        for (x, y) in [(50.0, 15.0), (80.0, 40.0), (52.0, 51.0)] {
            let way = match (x, y) {
                (50.0, _) => V3::Y,
                (80.0, _) => -V3::X,
                _ => V3::Y,
            };
            for (out, stands) in [(0.3, true), (0.6, false)] {
                let p = P3::new(x, y, -6.0) + (way + V3::Z) * out;
                assert_eq!(case.project.finished(p) < 0.0, stands, "{x} {y} {out}");
                assert_eq!(after.material_at(p), stands, "{x} {y} {out}");
            }
        }
        // The same runs with a sharp corner at the walls are refused, and
        // with a larger one what it leaves is found.
        let text = include_str!("../cases/pocket_foot.part");
        let sharp = Project::read(&text.replace(", corner_radius=1.5", "")).expect("read");
        let refused = sharp.plan().expect_err("into the round").to_string();
        assert!(
            refused.contains("1.500 mm") && refused.contains("0.000 mm"),
            "{refused}"
        );
        let large = text.replace("corner_radius=1.5", "corner_radius=3");
        let large = Project::read(&large).expect("read");
        let report = reported(&large, &large.plan().expect("plans"));
        assert!(report.leftover.expect("the leftover").cells > 0);
        assert!(report
            .runs
            .iter()
            .all(|r| r.findings.as_deref() == Some(&[][..])));
        let text = case.program().expect("written");
        bedev_machine::read(&case.machine, &text).expect("read back");
    }

    #[test]
    #[ignore = "slow"]
    fn a_pocket_leaves_what_it_says_on_its_floor_and_on_its_walls_and_the_finish_takes_both() {
        let case = planned("pocket_leaves");
        let report = reported(&case.project, &case.planned);
        for run in &report.runs {
            assert_eq!(run.findings.as_deref(), Some(&[][..]));
        }
        assert_eq!(report.leftover.expect("the leftover").cells, 0);
        // After the clearing, the floor's stock stands over the floor:
        // its surface is 0.4 over the floor's plane. On the walls,
        // beside the pocket's and beside the boss's and above their
        // rounds, stands 0.3 and what keeps the tool's corner of 0.5 on
        // the round of 1 grown by 0.3 with its tip 0.4 up: the root of
        // 0.2 squared less 0.1 squared short of 0.5.
        let rough = &case.planned[0].after;
        for (x, y) in [(35.0, 30.0), (65.0, 55.0), (30.0, 50.0)] {
            let under = rough.distance_at(P3::new(x, y, -6.0));
            assert!((under + 0.4).abs() < 1e-6, "{x} {y}: {under}");
        }
        let aside = 0.5 - (0.2f64 * 0.2 - 0.1 * 0.1).sqrt();
        assert!(aside > 0.3 && aside < 0.33);
        for at in [
            P3::new(50.0, 15.0, -3.0),
            P3::new(80.0, 40.0, -3.0),
            P3::new(20.0, 40.0, -3.0),
            P3::new(52.0, 51.0, -3.0),
            P3::new(41.0, 40.0, -3.0),
        ] {
            let inside = rough.distance_at(at);
            assert!((inside + aside).abs() < 0.011, "{at:?}: {inside}");
        }
        // Said as one old `leave`, the same pocket leaves that on both,
        // and is the pocket the two new words say with one number.
        let text = include_str!("../cases/pocket_leaves.part");
        let both = "leave_floor=0.4, leave_wall=0.3,";
        assert!(text.contains(both));
        let old = Project::read(&text.replace(both, "leave=0.4,")).expect("read");
        let new = text.replace(both, "leave_floor=0.4, leave_wall=0.4,");
        let new = Project::read(&new).expect("read");
        assert_eq!(old.runs, new.runs);
        let text = case.program().expect("written");
        bedev_machine::read(&case.machine, &text).expect("read back");
    }

    #[test]
    fn a_groove_under_the_part_is_cut_from_beside_the_block_and_nothing_is_left() {
        let case = planned("side_groove");
        let report = reported(&case.project, &case.planned);
        for run in &report.runs {
            assert_eq!(run.findings.as_deref(), Some(&[][..]));
            let body = run.body.as_ref().expect("the body");
            assert!(body.touches.is_empty(), "{:?}", body.touches);
        }
        assert_eq!(report.leftover.expect("the leftover").cells, 0);
        // The cutter is 25 across and moves up and down only with all of
        // it clear of the block, by the lift of 5.
        let path = &case.planned[1].path;
        let mut downs = 0;
        for pair in path.steps.windows(2) {
            let (from, to) = (pair[0].pose.tip, pair[1].pose.tip);
            if from.z != to.z {
                let out = |v: f64, side: f64| (-v).max(v - side).max(0.0);
                let (x, y) = (out(to.x, 90.0), out(to.y, 56.0));
                assert!((x * x + y * y).sqrt() > 12.5 + 4.5, "({}, {})", to.x, to.y);
                assert_eq!((from.x, from.y), (to.x, to.y));
                downs += usize::from(to.z < from.z);
            }
        }
        assert_eq!(downs, 2, "one for each level");
        let text = case.program().expect("written");
        bedev_machine::read(&case.machine, &text).expect("read back");
    }

    #[test]
    fn the_boss_at_a_blocks_end_is_gone_round_where_material_stands_and_lifted_over_the_rest() {
        let case = planned("profile_boss_stretches");
        let project = &case.project;
        assert!(project.setups[0].trims_air);
        // The same boss with every stretch of its pass cut.
        let text = include_str!("../cases/profile_boss_stretches.part");
        let whole = Case::of(&text.replace(", skip=stretches", ""), machine()).expect("plans");
        assert!(!whole.project.setups[0].skips_air);
        let all = bedev_project::Checks::ALL;
        let (now, then) = (
            project.report(&case.planned, all, 0.01).expect("checked"),
            whole
                .project
                .report(&whole.planned, all, 0.01)
                .expect("checked"),
        );
        // Nothing is gouged, touched or left standing either way, and
        // the tool is no deeper or wider in the cut.
        for report in [&now, &then] {
            let run = &report.runs[0];
            assert_eq!(run.findings.as_deref(), Some(&[][..]));
            assert!(run.body.as_ref().expect("the body").touches.is_empty());
            assert_eq!(report.leftover.as_ref().expect("the leftover").cells, 0);
        }
        let most = |report: &bedev_project::Report| {
            let engaged = report.runs[0].engagement.expect("engaged");
            let amount = |worst: Option<bedev_verify::Worst>| worst.map_or(0.0, |w| w.amount);
            (amount(engaged.axial), amount(engaged.radial))
        };
        assert_eq!(most(&now), most(&then));
        // As much of the cutting meets material, in two thirds of the
        // time at the feeds.
        let (now, then) = (now.air.expect("air")[0], then.air.expect("air")[0]);
        let met = |air: &bedev_verify::Air| air.cuts.length - air.air.length;
        assert!((met(&now) - met(&then)).abs() < 0.02 * met(&then));
        assert!(
            now.cuts.minutes < 0.67 * then.cuts.minutes,
            "{now:?} {then:?}"
        );
        // The tool lifts and comes down again once more at each of the
        // two levels, and the program reads back.
        let lifts = |case: &Case| {
            let steps = &case.planned[0].path.steps;
            let down = |pair: &&[bedev_path::Step]| {
                pair[0].motion == bedev_path::Motion::Reposition
                    && pair[1].motion != bedev_path::Motion::Reposition
            };
            steps.windows(2).filter(down).count()
        };
        assert_eq!((lifts(case), lifts(&whole)), (4, 2));
        let text = case.program().expect("written");
        bedev_machine::read(&case.machine, &text).expect("read back");
    }

    #[test]
    fn a_boss_is_written_the_same_wherever_its_program_says_things_again() {
        let case = planned("profile_boss_restate");
        let said = include_str!("../cases/profile_boss_restate.part");
        let at = |word: &str| {
            let text = said.replace("restate=tool", &format!("restate={word}"));
            assert_eq!(text == said, word == "tool");
            let project = bedev_project::Project::read(&text).expect("read");
            let written = project.program(&case.machine, &case.planned);
            written.expect("written")
        };
        let count = |text: &str, line: &str| text.lines().filter(|l| *l == line).count();
        let [line, run, tool, never] = ["line", "run", "tool", "never"].map(at);
        assert_eq!(tool, case.program().expect("written"));
        // The tool is changed once where the program says so, and each
        // program is shorter than the one that says more.
        for (text, changes) in [(&line, 2), (&run, 2), (&tool, 1), (&never, 1)] {
            assert_eq!(count(text, "M06 T5"), changes);
            assert_eq!(count(text, "G54"), changes);
            assert_eq!(count(text, "M03 S3000.000"), 2);
        }
        assert!(line.len() > 2 * run.len() && run.len() > tool.len());
        // Every one reads back to the same tools, offsets and moves.
        let read = |text: &str| bedev_machine::read(&case.machine, text).expect("read back");
        let whole = read(&line);
        for text in [&run, &tool, &never] {
            assert_eq!(read(text), whole);
        }
    }

    #[test]
    fn a_boss_is_come_down_to_and_left_at_a_fast_feed_and_nothing_is_found() {
        let case = planned("profile_boss_fast_feed");
        let bare = planned("profile_boss_stretches");
        let all = bedev_project::Checks::ALL;
        let checked = |case: &Case| {
            let report = case.project.report(&case.planned, all, 0.01);
            report.expect("checked")
        };
        let (now, then) = (checked(case), checked(bare));
        for report in [&now, &then] {
            let run = &report.runs[0];
            assert_eq!(run.findings.as_deref(), Some(&[][..]));
            assert!(run.body.as_ref().expect("the body").touches.is_empty());
            assert_eq!(report.leftover.as_ref().expect("the leftover").cells, 0);
        }
        // Each of the four ways down is a fast feed and then the plunge
        // feed for the last 2, or for more where material is met on the
        // way, and each lift is a fast feed.
        let steps = &case.planned[0].path.steps;
        let feed = |i: usize| match steps[i].motion {
            bedev_path::Motion::Cut { feed, .. } => Some(feed),
            bedev_path::Motion::Reposition => None,
        };
        let rise = |i: usize| steps[i].pose.tip.z - steps[i - 1].pose.tip.z;
        let downs: Vec<usize> = (1..steps.len()).filter(|&i| rise(i) < 0.0).collect();
        let lifts: Vec<usize> = (1..steps.len()).filter(|&i| rise(i) > 0.0).collect();
        assert_eq!((downs.len(), lifts.len()), (8, 4));
        for down in downs.chunks(2) {
            assert_eq!(down[0] + 1, down[1]);
            assert_eq!([feed(down[0]), feed(down[1])], [Some(3000.0), Some(300.0)]);
            assert!(rise(down[1]) <= -2.0 + 1e-6, "{}", rise(down[1]));
        }
        assert!(lifts.iter().all(|&i| feed(i) == Some(3000.0)));
        let text = case.program().expect("written");
        bedev_machine::read(&case.machine, &text).expect("read back");
        // It takes less time at its feeds, though its lifts are fed.
        let minutes = |report: &bedev_project::Report| report.air.as_ref().expect("air")[0].cuts;
        assert!(minutes(&now).minutes < minutes(&then).minutes);
    }

    #[test]
    fn the_block_held_by_fixtures_is_cut_as_it_is_without_them_and_touches_none() {
        let case = planned("side_slot_fixtures");
        let project = &case.project;
        let fixtures = |setup: usize| project.setups[setup].fixtures.len();
        assert_eq!((fixtures(0), fixtures(1)), (3, 3));
        let checks = bedev_project::Checks {
            findings: true,
            body: true,
            ..bedev_project::Checks::NONE
        };
        let report = project
            .report(&case.planned, checks, 0.01)
            .expect("checked");
        for run in &report.runs {
            assert_eq!(run.findings.as_deref(), Some(&[][..]));
            let body = run.body.as_ref().expect("checked");
            assert_eq!(body.touches, []);
        }
        // A fixture changes no program.
        let bare = planned("side_slot_setups");
        let texts = |case: &Case| -> Vec<String> {
            let programs = case.programs().expect("written");
            programs.into_iter().map(|p| p.text).collect()
        };
        let (held, free) = (texts(case), texts(bare));
        assert_eq!(held.len(), 2);
        for (held, free) in held.iter().zip(&free) {
            // But what each says it was written from.
            let moves = |text: &str| -> Vec<String> {
                let lines = text.lines().filter(|line| !line.starts_with('('));
                lines.map(str::to_string).collect()
            };
            assert_eq!(moves(held), moves(free));
        }
    }

    #[test]
    fn every_case_is_checked_and_nothing_is_found() {
        for name in FROM_OLD {
            let case = planned(name);
            let found = case.findings(0.01).expect("checked");
            assert!(found.iter().all(|f| f.is_empty()), "{name}: {found:?}");
        }
    }
}
