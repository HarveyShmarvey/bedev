//! A setup made by pressing the face that should face up, in the place
//! of directions typed into its fields.
//!
//! While a face is asked for, a surface or a hole that is chosen, in the
//! 3D view or the outline, is the face: the eye turns to look down on it,
//! as the spindle will, and it is offered to face up. Taken, the form
//! that puts a setup in opens with the setup's `x` and `z` filled in so
//! that the face's axis can face the spindle: the part turned as little
//! as the machine's joints that turn allow, as the core says. What else a setup says is filled in there, and
//! the form writes it as it writes any statement.

use bedev_machine::Machine;
use bedev_math::V3;
use bedev_project::Line;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, opaque, row, text};
use iced::{Center, Element};

use crate::{adding, part, views, Message, Window, STATUS};

/// What begins a setup from a face, at the foot of the outline's setups.
pub const FROM_FACE: &str = "from a face\u{2026}";

/// What is said while a face is asked for and none is chosen.
pub const PRESS: &str = "press the face that should face up";

/// What puts in a setup that holds the chosen face up.
pub const ADD: &str = "add setup";

/// What offers a setup that faces what no setup reaches.
pub const FACING_THIS: &str = "add a setup facing this";

/// How close to along each other, or against each other, two directions
/// are taken to be so.
const ALONG: f64 = 1e-12;

/// Where the part's x and z point on the machine when the part is turned
/// the least way that brings `axis`, a direction of the part, along
/// `spindle`, a direction of the machine. A part whose `axis` points
/// against `spindle` is turned half round about whichever of its own x,
/// y and z is squarest to `axis`, the first of them where several are.
/// Nothing when either is no direction.
pub fn turned(axis: V3, spindle: V3) -> Option<(V3, V3)> {
    let (from, to) = (axis.unit()?, spindle.unit()?);
    let along = from.dot(to);
    let turn: Box<dyn Fn(V3) -> V3> = if along < ALONG - 1.0 {
        let squarest = [V3::X, V3::Y, V3::Z]
            .into_iter()
            .min_by(|a, b| a.dot(from).abs().total_cmp(&b.dot(from).abs()))?;
        let about = (squarest - from * squarest.dot(from)).unit()?;
        Box::new(move |v| about * (2.0 * about.dot(v)) - v)
    } else {
        let about = from.cross(to);
        Box::new(move |v| v * along + about.cross(v) + about * (about.dot(v) / (1.0 + along)))
    };
    Some((turn(V3::X), turn(V3::Z)))
}

/// The fields of a setup that holds a part so that `axis`, a direction of
/// it, can face the spindle. On a machine the part is turned as the core
/// says ([`bedev_project::facing`]): as little as the machine's joints
/// that turn allow. With no machine it is turned the least way that
/// brings `axis` straight up.
pub fn fields(machine: Option<&Machine>, axis: V3) -> Option<Vec<(&'static str, String)>> {
    let (x, z) = match machine {
        Some(machine) => {
            let facing = bedev_project::facing(machine, axis)?;
            (facing.x, facing.z)
        }
        None => turned(axis, V3::Z)?,
    };
    Some(vec![("x", said(x)), ("z", said(z))])
}

/// A direction as a setup's field says it: three numbers to nine places,
/// without the zeros at their ends.
pub fn said(direction: V3) -> String {
    let one = |v: f64| {
        let said = format!("{v:.9}");
        let said = said.trim_end_matches('0').trim_end_matches('.');
        match said {
            "-0" | "" => "0".to_string(),
            said => said.to_string(),
        }
    };
    format!(
        "{} {} {}",
        one(direction.x),
        one(direction.y),
        one(direction.z)
    )
}

impl Window {
    /// The axis of a surface or a hole, by its statement: the way a tool
    /// that cuts it stands, from it toward the spindle. Nothing for any
    /// other statement.
    fn face_axis(&self, statement: usize) -> Option<V3> {
        let entry = self.entries().get(statement)?;
        let project = self.project()?;
        match entry.placed.line {
            Line::Surface => Some(project.surfaces.get(entry.placed.index)?.axis()),
            Line::Curve if entry.told.is_hole() => {
                let curve = project.curves.get(entry.placed.index)?;
                Some(project.frames.get(curve.frame)?.normal)
            }
            _ => None,
        }
    }

    /// The chosen statement, when it is a face: a surface or a hole.
    pub(crate) fn face(&self) -> Option<usize> {
        let chosen = self.chosen.filter(|_| self.also.is_empty())?;
        self.face_axis(chosen).map(|_| chosen)
    }

    /// The fields of a setup that holds a surface or a hole, by its
    /// statement, so that its axis can face the spindle of the machine
    /// the project names, or straight up where none was read.
    pub(crate) fn facing_fields(&self, statement: usize) -> Option<Vec<(&'static str, String)>> {
        let axis = self.face_axis(statement)?;
        let machine = self.part().and_then(|part| part.machine.as_deref());
        fields(machine, axis)
    }

    /// Asks for the face that should face up, or no longer. One chosen
    /// already is looked at.
    pub(crate) fn ask_face(&mut self, asked: bool) {
        self.facing = asked && self.part().is_some() && self.adding.is_none();
        if self.facing {
            self.retarget = None;
            self.faced();
        }
    }

    /// While a face is asked for, turns the eye to look down on the one
    /// chosen, as the spindle will when it faces up.
    pub(crate) fn faced(&mut self) {
        if !self.facing {
            return;
        }
        let Some(axis) = self.face().and_then(|face| self.face_axis(face)) else {
            return;
        };
        let stage = self.part().and_then(|part| part.stages.get(self.stage));
        let held = stage.map_or(part::PLACED, |stage| stage.held);
        let axis = [axis.x as f32, axis.y as f32, axis.z as f32];
        let seen: [f32; 3] =
            std::array::from_fn(|row| (0..3).map(|k| held[k][row] * axis[k]).sum());
        if let Some(aim) = views::Aim::along(seen) {
            self.glide_to(aim, views::VIEW_GLIDE);
        }
    }

    /// What stands over the 3D view while a face is asked for: that one
    /// is to be pressed, or the one chosen and what puts in a setup that
    /// holds it up, and what gives it up.
    pub(crate) fn facing_banner(&self) -> Option<Element<'_, Message>> {
        if !self.facing {
            return None;
        }
        let palette = self.palette;
        let small = |said: String| text(said).size(STATUS).wrapping(Wrapping::None);
        let does = |word: &'static str, act: Message| {
            button(small(word.to_string()))
                .on_press(act)
                .padding([1, 7])
                .style(move |_, status| palette.small(true, status))
        };
        let named = self.face().and_then(|face| {
            let name = self.entries().get(face)?.placed.name.clone()?;
            Some((face, name))
        });
        let mut bar = row![].spacing(8).align_y(Center);
        match named {
            Some((face, name)) => {
                let add = Message::Add(adding::Act::SetupFacing(face));
                bar = bar
                    .push(small(format!("`{name}` faces up")))
                    .push(does(ADD, add));
            }
            None => bar = bar.push(small(PRESS.to_string())),
        }
        bar = bar.push(does("cancel", Message::Facing(false)));
        Some(opaque(
            container(bar)
                .padding([5, 10])
                .style(move |_| palette.overlay()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: V3, b: V3) -> bool {
        (a - b).length() < 1e-12
    }

    /// The part's y on the machine, from its x and z there.
    fn third(x: V3, z: V3) -> V3 {
        z.cross(x)
    }

    #[test]
    fn on_a_machine_the_part_is_turned_as_the_core_says_and_no_more() {
        // The machine with its table free to turn a whole turn each way.
        let text = include_str!("../../bedev-oracle/cases/vmc_a.machine");
        let text = text.replace("min=-100, max=120", "min=-360, max=360");
        let machine = bedev_project::machine(&text).expect("reads");
        let unturned = vec![("x", "1 0 0".to_string()), ("z", "0 0 1".to_string())];
        // The machine's joint that turns brings the underside and both
        // sides to the spindle with the part as it is drawn.
        for axis in [V3::Z, V3::Z * -1.0, V3::Y, V3::Y * -1.0] {
            assert_eq!(fields(Some(&machine), axis), Some(unturned.clone()));
        }
        // An end is not brought there by it: the part is turned, as the
        // core turns it.
        let end = bedev_project::facing(&machine, V3::X).expect("a direction");
        let turned_so = vec![("x", said(end.x)), ("z", said(end.z))];
        assert_eq!(fields(Some(&machine), V3::X), Some(turned_so.clone()));
        assert_ne!(turned_so, unturned);
        // With no machine the underside is turned straight up.
        let (x, z) = turned(V3::Z * -1.0, V3::Z).unwrap();
        let up = fields(None, V3::Z * -1.0);
        assert_eq!(up, Some(vec![("x", said(x)), ("z", said(z))]));
        assert_ne!(up, Some(unturned));
        assert_eq!(fields(Some(&machine), V3::new(0.0, 0.0, 0.0)), None);
    }

    #[test]
    fn the_face_is_brought_along_the_spindle_and_the_part_stays_square() {
        let lean = V3::new(0.3, -0.5, 0.8);
        let spindles = [V3::Z, V3::new(0.0, -1.0, 0.0), V3::new(0.6, 0.0, 0.8)];
        let axes = [V3::X, V3::Y, V3::Z, V3::X * -1.0, V3::Z * -1.0, lean];
        for spindle in spindles {
            for axis in axes {
                let (x, z) = turned(axis, spindle).expect("both are directions");
                let y = third(x, z);
                // Unit, square and right-handed.
                assert!((x.length() - 1.0).abs() < 1e-12 && (z.length() - 1.0).abs() < 1e-12);
                assert!(x.dot(z).abs() < 1e-12, "{axis:?} {spindle:?}");
                // The face's axis, a direction of the part, on the machine.
                let unit = axis.unit().unwrap();
                let on_machine = x * unit.x + y * unit.y + z * unit.z;
                assert!(near(on_machine, spindle.unit().unwrap()), "{axis:?}");
            }
        }
    }

    #[test]
    fn a_face_that_is_up_already_leaves_the_part_as_it_is_and_one_that_is_down_turns_it_over() {
        assert_eq!(turned(V3::Z, V3::Z), Some((V3::X, V3::Z)));
        // The underside up: half round about the part's x, which stays.
        let (x, z) = turned(V3::Z * -1.0, V3::Z).unwrap();
        assert!(near(x, V3::X) && near(z, V3::Z * -1.0));
        // A side up: its direction is the machine's z, and the part's z
        // goes where the least turn takes it.
        let (x, z) = turned(V3::X, V3::Z).unwrap();
        assert!(near(x, V3::Z) && near(z, V3::X * -1.0));
        assert_eq!(turned(V3::new(0.0, 0.0, 0.0), V3::Z), None);
    }

    #[test]
    fn a_direction_is_said_so_that_the_reader_takes_it_as_square() {
        assert_eq!(said(V3::new(1.0, 0.0, -0.0)), "1 0 0");
        assert_eq!(said(V3::new(-1.0, 1e-17, 0.5)), "-1 0 0.5");
        // What is written of a face that leans reads as a setup.
        let (x, z) = turned(V3::new(0.3, -0.5, 0.8), V3::Z).unwrap();
        let text = format!(
            "units mm\nstock Box(w=10, l=10, h=10, x=0, y=0, z=0)\n\
             setup Lean(offset=G54, sits=0 0 0, x={}, z={})\n",
            said(x),
            said(z)
        );
        let project = bedev_project::Project::read(&text).expect("it reads");
        let turned = project.setups[0].turned.expect("it is turned");
        let lean = V3::new(0.3, -0.5, 0.8).unit().unwrap();
        assert!((turned.on_machine(lean) - V3::Z).length() < 1e-8);
    }
}
