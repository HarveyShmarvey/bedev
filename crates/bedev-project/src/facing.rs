//! How a part is turned on a machine so that one direction of it faces
//! the spindle: what a setup made from a face states as its `x` and `z`.

use bedev_machine::{Joint, Machine};
use bedev_math::{P3, V3};
use bedev_path::Pose;

/// How close to against each other two directions are taken to be so.
const AGAINST: f64 = 1e-12;

/// How a part is turned on a machine so that a direction of it can face
/// the spindle.
#[derive(Debug, Clone, PartialEq)]
pub struct Facing {
    /// Where the part's x points on the machine, with every joint at
    /// nothing: a setup's `x`.
    pub x: V3,
    /// Where the part's z points there: a setup's `z`.
    pub z: V3,
    /// Each joint of the machine that turns, by its word, with the
    /// degrees it is at while the tool stands along the direction, in
    /// the joints' order. Empty on a machine with none, and where the
    /// machine cannot hold the tool along its own spindle.
    pub turns: Vec<(String, f64)>,
}

/// Where the part's x and z point when the part is turned the least way
/// that brings `from`, a unit direction of the part, along `to`, a unit
/// direction of the machine. A part whose `from` points against `to` is
/// turned half round about whichever of its own x, y and z is squarest
/// to `from`, the first of them where several are.
fn least_turn(from: V3, to: V3) -> Option<(V3, V3)> {
    let along = from.dot(to);
    if along < AGAINST - 1.0 {
        let squarest = [V3::X, V3::Y, V3::Z]
            .into_iter()
            .min_by(|a, b| a.dot(from).abs().total_cmp(&b.dot(from).abs()))?;
        let about = (squarest - from * squarest.dot(from)).unit()?;
        let turn = |v: V3| about * (2.0 * about.dot(v)) - v;
        return Some((turn(V3::X), turn(V3::Z)));
    }
    let about = from.cross(to);
    let turn = |v: V3| v * along + about.cross(v) + about * (about.dot(v) / (1.0 + along));
    Some((turn(V3::X), turn(V3::Z)))
}

/// The values of the machine's joints that turn while it holds the tool
/// along a direction of its own frame, the part unturned by any setup.
/// None where it cannot, within its joints' limits.
fn held(machine: &Machine, along: V3) -> Option<Vec<(String, f64)>> {
    let pose = Pose {
        tip: P3::ORIGIN,
        axis: along,
    };
    let values = machine.values(&pose, P3::ORIGIN)?;
    let turns = machine.joints.iter().zip(values);
    Some(
        turns
            .filter(|(joint, _)| joint.turns())
            .map(|(joint, value)| (joint.word().to_string(), value))
            .collect(),
    )
}

/// How a part is turned on `machine` so that `axis`, a direction of the
/// part, can face the spindle: the tool then stands along it, from the
/// part toward the spindle. None when `axis` is no direction.
///
/// The part is turned as little as the machine allows. Where its joints
/// that turn bring `axis` to the spindle with the part as it is drawn,
/// the part is not turned at all. Otherwise it is turned the least way
/// that brings `axis` to the nearest direction the machine's first joint
/// that turns then brings to the spindle; and where there is no such
/// joint, or `axis` lies along its line, or its limits stop it, the
/// least way that brings `axis` to the spindle itself.
pub fn facing(machine: &Machine, axis: V3) -> Option<Facing> {
    let (from, spindle) = (axis.unit()?, machine.spindle.unit()?);
    if let Some(turns) = held(machine, from) {
        return Some(Facing {
            x: V3::X,
            z: V3::Z,
            turns,
        });
    }
    // The directions a joint brings to the spindle are as far along its
    // line as the spindle is: the nearest of them to `from` is the one on
    // the same side of that line.
    let first = machine.joints.iter().find_map(|joint| match joint {
        Joint::Rotary { axis, .. } => Some(*axis),
        Joint::Linear { .. } => None,
    });
    let nearest = first.and_then(|line| {
        let level = spindle.dot(line);
        let beside = (from - line * from.dot(line)).unit()?;
        let to = (line * level + beside * (1.0 - level * level).max(0.0).sqrt()).unit()?;
        let turns = held(machine, to)?;
        let (x, z) = least_turn(from, to)?;
        Some(Facing { x, z, turns })
    });
    nearest.or_else(|| {
        let (x, z) = least_turn(from, spindle)?;
        let turns = held(machine, spindle).unwrap_or_default();
        Some(Facing { x, z, turns })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{machine, Turned};

    fn mill() -> Machine {
        machine(include_str!("../../bedev-oracle/cases/mill.machine")).expect("reads")
    }

    /// The machine with a table that turns, as its file states it: the
    /// table turns from -100 to 120.
    fn stopped() -> Machine {
        machine(include_str!("../../bedev-oracle/cases/vmc_a.machine")).expect("reads")
    }

    /// The same machine with a table that turns a whole turn each way.
    fn with_a() -> Machine {
        let text = include_str!("../../bedev-oracle/cases/vmc_a.machine");
        let free = text.replace("min=-100, max=120", "min=-360, max=360");
        assert_ne!(free, text);
        machine(&free).expect("reads")
    }

    fn near(a: V3, b: V3) -> bool {
        (a - b).length() < 1e-9
    }

    fn turned(facing: &Facing) -> Turned {
        Turned {
            x: facing.x,
            y: facing.z.cross(facing.x),
            z: facing.z,
        }
    }

    /// Directions of every kind: along each of the part's own, against
    /// them, and leaning.
    fn axes() -> Vec<V3> {
        let mut axes = vec![V3::X, V3::Y, V3::Z, -V3::X, -V3::Y, -V3::Z];
        axes.extend([
            V3::new(0.3, -0.5, 0.8),
            V3::new(1.0, 1.0, 0.0),
            V3::new(-2.0, 0.1, -0.4),
            V3::new(0.0, 3.0, 4.0),
        ]);
        axes
    }

    #[test]
    fn the_part_stays_square_and_the_machine_holds_the_tool_along_the_direction() {
        for machine in [mill(), with_a()] {
            for axis in axes() {
                let facing = facing(&machine, axis).expect("a direction");
                let (x, z) = (facing.x, facing.z);
                assert!((x.length() - 1.0).abs() < 1e-12 && (z.length() - 1.0).abs() < 1e-12);
                assert!(x.dot(z).abs() < 1e-12, "{axis:?}");
                // The direction as the machine sees it is one it holds
                // the tool along, with its joints where the answer says.
                let seen = turned(&facing).on_machine(axis.unit().expect("a direction"));
                let pose = Pose {
                    tip: P3::ORIGIN,
                    axis: seen,
                };
                let values = machine.values(&pose, P3::ORIGIN).expect("held");
                let turns = machine.joints.iter().zip(&values);
                let turns: Vec<(String, f64)> = turns
                    .filter(|(joint, _)| joint.turns())
                    .map(|(joint, value)| (joint.word().to_string(), *value))
                    .collect();
                assert_eq!(facing.turns, turns, "{axis:?}");
                assert!(near(machine.pose(&values, P3::ORIGIN).axis, seen));
            }
        }
        assert_eq!(facing(&mill(), V3::new(0.0, 0.0, 0.0)), None);
    }

    #[test]
    fn a_machine_with_no_joint_that_turns_has_the_part_turned_the_least_way_to_its_spindle() {
        let machine = mill();
        for axis in axes() {
            let facing = facing(&machine, axis).expect("a direction");
            assert!(facing.turns.is_empty());
            let unit = axis.unit().expect("a direction");
            assert!(near(turned(&facing).on_machine(unit), machine.spindle));
        }
        // Up already, the part is left as it is; down, it is turned over
        // about its own x; a side goes up the short way.
        let up = facing(&machine, V3::Z).expect("a direction");
        assert_eq!((up.x, up.z), (V3::X, V3::Z));
        let down = facing(&machine, -V3::Z).expect("a direction");
        assert!(near(down.x, V3::X) && near(down.z, -V3::Z));
        let side = facing(&machine, V3::X).expect("a direction");
        assert!(near(side.x, V3::Z) && near(side.z, -V3::X));
    }

    #[test]
    fn a_joint_that_turns_the_part_faces_what_it_can_with_the_part_as_it_is() {
        let machine = with_a();
        // Round the line the table turns about, every direction is
        // faced by turning the table, and the part is not turned.
        for (axis, degrees) in [(V3::Z, 0.0), (-V3::Z, 180.0), (V3::Y, 90.0), (-V3::Y, 90.0)] {
            let facing = facing(&machine, axis).expect("a direction");
            assert_eq!((facing.x, facing.z), (V3::X, V3::Z), "{axis:?}");
            let [(word, value)] = &facing.turns[..] else {
                panic!("{:?}", facing.turns)
            };
            assert_eq!(word, "A");
            assert!((value.abs() - degrees).abs() < 1e-9, "{axis:?} {value}");
        }
        // Along that line the table does not help: the part is turned
        // the least way to the spindle, as on a machine without one.
        let along = facing(&machine, V3::X).expect("a direction");
        assert!(near(along.x, V3::Z) && near(along.z, -V3::X));
        assert_eq!(along.turns, [("A".to_string(), 0.0)]);
        // A direction that leans off the plane the table turns it in is
        // brought into that plane, and no farther.
        let lean = V3::new(1.0, 1.0, 0.0).unit().expect("a direction");
        let leaning = facing(&machine, lean).expect("a direction");
        assert!(near(turned(&leaning).on_machine(lean), V3::Y));
        assert!(near(leaning.z, V3::Z));
    }

    #[test]
    fn a_table_its_limits_stop_faces_what_it_reaches_and_the_part_is_turned_for_the_rest() {
        let machine = stopped();
        // Up and both sides are within the table's limits.
        for (axis, degrees) in [(V3::Z, 0.0), (V3::Y, 90.0), (-V3::Y, 90.0)] {
            let facing = facing(&machine, axis).expect("a direction");
            assert_eq!((facing.x, facing.z), (V3::X, V3::Z), "{axis:?}");
            let [(word, value)] = &facing.turns[..] else {
                panic!("{:?}", facing.turns)
            };
            assert_eq!(word, "A");
            assert!((value.abs() - degrees).abs() < 1e-9, "{axis:?} {value}");
        }
        // The underside is half a turn away, past them: the part is
        // turned over, and the table is left where it is.
        let down = facing(&machine, -V3::Z).expect("a direction");
        assert!(near(down.x, V3::X) && near(down.z, -V3::Z));
        assert_eq!(down.turns, [("A".to_string(), 0.0)]);
    }
}
