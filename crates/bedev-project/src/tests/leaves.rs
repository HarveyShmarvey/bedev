//! The stock a pocket leaves on its floor and on its walls, each said
//! apart, through planning, checking and what is left standing.

use super::*;
use crate::WhyLeft;

/// A pocket 30 square and 6 deep with its walls stated, cleared by a
/// tool 10 across.
fn pocket(leaves: &str) -> String {
    format!(
        "\
units mm
stock Box(w=50, l=50, h=12, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -6, normal=0 0 1, u=1 0 0)
curve Mouth Loop(frame=Deep
    10 10
    40 10
    40 40
    10 40
)
surface Floor Region(loop=Mouth)
surface Sides Extrude(loop=Mouth, low=0, high=6, side=inside)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=4.0, direction=climb,
           stepdown=3, {leaves} entry=plunge, feed=800, plunge=300, lift=5,
           spindle=3000, coolant=on)
"
    )
}

#[test]
fn a_pocket_leaves_on_its_floor_and_on_its_walls_what_each_is_said_to() {
    for (floor, wall) in [(0.2, 0.6), (0.6, 0.2), (0.0, 0.5), (0.5, 0.0)] {
        let said = |name: &str, leave: f64| match leave > 0.0 {
            true => format!("{name}={leave},"),
            false => String::new(),
        };
        let leaves = format!(
            "{} {}",
            said("leave_floor", floor),
            said("leave_wall", wall)
        );
        let project = Project::read(&pocket(&leaves)).expect("reads");
        let planned = project.plan().expect("plans");
        let found = project.check(&planned, 0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        // The tip never comes lower than the floor's stock, and the
        // tool's side comes to the walls' stock and no nearer.
        let region = project.surfaces[0].region().expect("a region");
        let (mut lowest, mut nearest) = (f64::INFINITY, f64::INFINITY);
        for step in &planned[0].path.steps {
            let (uv, up) = region.locate(step.pose.tip);
            lowest = lowest.min(up);
            let off = (uv[0] - 10.0)
                .min(40.0 - uv[0])
                .min(uv[1] - 10.0)
                .min(40.0 - uv[1]);
            nearest = nearest.min(off);
        }
        assert!((lowest - floor).abs() < 1e-9, "{leaves}: {lowest}");
        assert!((nearest - 5.0 - wall).abs() < 1e-9, "{leaves}: {nearest}");
        // After it, that much stands: the stock's surface is the
        // floor's stock over the floor and the walls' stock off each
        // wall, halfway up.
        let after = &planned[0].after;
        for (x, y) in [(25.0, 25.0), (18.0, 30.0), (32.0, 17.0)] {
            let under = after.distance_at(P3::new(x, y, -6.0));
            assert!((under + floor).abs() < 1e-6, "{leaves}: {under}");
        }
        for at in [
            P3::new(10.0, 25.0, -3.0),
            P3::new(40.0, 22.0, -3.0),
            P3::new(27.0, 10.0, -3.0),
            P3::new(20.0, 40.0, -3.0),
        ] {
            let inside = after.distance_at(at);
            assert!((inside + wall).abs() < 1e-6, "{leaves}: {inside}");
        }
    }
}

#[test]
fn the_one_number_a_pocket_once_left_is_the_same_on_both() {
    let paths = |leaves: &str| -> Vec<Path> {
        let project = Project::read(&pocket(leaves)).expect("reads");
        let planned = project.plan().expect("plans");
        planned.into_iter().map(|p| p.path).collect()
    };
    let old = paths("leave=0.5,");
    assert_eq!(old, paths("leave_floor=0.5, leave_wall=0.5,"));
    assert_ne!(old, paths("leave_floor=0.5,"));
    assert_ne!(old, paths("leave_wall=0.5,"));
    assert_ne!(old, paths("leave_floor=0.5, leave_wall=0.4,"));
}

#[test]
fn stock_a_pocket_leaves_on_its_walls_that_is_no_length_or_leaves_no_room_is_refused() {
    let refused = |leaves: &str| {
        let project = Project::read(&pocket(leaves)).expect("reads");
        project.plan().expect_err("refused").why
    };
    assert_eq!(refused("leave_wall=-0.1,"), Why::Plan(OpsError::Leave));
    assert_eq!(refused("leave_floor=-0.1,"), Why::Plan(OpsError::Leave));
    // The pocket is 30 across: a tool of 10 with 10 left on each wall
    // has no room, and 6 is all that stands over the floor.
    assert_eq!(refused("leave_wall=10,"), Why::Plan(OpsError::NoRoom));
    assert_eq!(
        refused("leave_floor=6,"),
        Why::Plan(OpsError::NothingStands)
    );
    // Before anything is planned, too.
    assert!(crate::sound(&pocket("leave_wall=-0.1,"), None).is_err());
}

#[test]
fn what_a_run_leaves_beside_its_surface_is_said_to_be_left_as_a_plinth() {
    // A pocket: over its floor stands what it leaves there, and beside
    // its walls, over the floor too, the plinth it leaves on them.
    let project = Project::read(&pocket("leave_floor=0.2, leave_wall=0.6,")).expect("reads");
    let why = |at: P3, least: f64| project.why_left(0, at, least, 0.01);
    let (middle, beside) = (P3::new(25.0, 25.0, -6.0), P3::new(10.3, 25.0, -6.0));
    let left = |leave: f64| WhyLeft::Leave { run: 0, leave };
    let plinth = |leave: f64| WhyLeft::Plinth { run: 0, leave };
    let either = |why: WhyLeft| matches!(why, WhyLeft::Leave { .. } | WhyLeft::Plinth { .. });
    assert_eq!(why(middle, 0.2), left(0.2));
    assert_eq!(why(beside, 0.2), left(0.2));
    assert_eq!(why(beside, 0.45), plinth(0.6));
    assert_eq!(why(beside, 0.6), plinth(0.6));
    // Farther from air than either, it is not what the run left.
    assert!(!either(why(middle, 0.9)));
    assert_eq!(
        project.why_said(&left(0.6)),
        "the run at line 14 leaves 0.600 mm"
    );
    assert_eq!(
        project.why_said(&plinth(0.6)),
        "the run at line 14 leaves a plinth of 0.600 mm at the foot of the walls"
    );
    assert_eq!(
        plinth(0.6).to_string(),
        "the last run pointed at it leaves a plinth of 0.600 mm at the foot of the walls"
    );
    // The other way about, the least that says it is said.
    let project = Project::read(&pocket("leave_floor=0.6, leave_wall=0.2,")).expect("reads");
    let why = |least: f64| project.why_left(0, beside, least, 0.01);
    assert_eq!(why(0.15), plinth(0.2));
    assert_eq!(why(0.5), left(0.6));
    // A pass round walls: on them stands what it leaves there, and over
    // the floor under them, on the walls too, what it leaves on that.
    let sided = pocket("").replace(
        "run Pocket(setup=Top, tool=T1, floor=Floor, stepover=4.0, direction=climb,",
        "run Side(setup=Top, tool=T1, walls=Sides, direction=climb, leave_wall=0.1,\n\
         leave_floor=0.4,",
    );
    let sided = sided.replace(" entry=plunge,", "");
    let project = Project::read(&sided).expect("reads");
    let why = |least: f64| project.why_left(1, P3::new(10.0, 25.0, -5.9), least, 0.01);
    assert_eq!(why(0.1), left(0.1));
    assert_eq!(why(0.3), plinth(0.4));
    assert!(!either(why(0.9)));
}
