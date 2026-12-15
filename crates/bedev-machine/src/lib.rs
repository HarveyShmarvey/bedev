//! A machine as data, and G-code written for it from poses.
//!
//! A machine is a chain of joints, the direction its spindle holds the
//! tool along, and a table of the words its control reads. Nothing here
//! names a machine or a control: what one needs is said in that data.
//!
//! [`emit`] turns paths into a program. Each pose becomes joint values by
//! inverse kinematics, the values are written with the machine's words,
//! and the text is then read back with the same words, turned into poses
//! again by forward kinematics and compared with the paths. A program
//! that does not read back to the poses it was written from is refused.

mod program;
mod words;

use std::fmt;

use bedev_math::{P3, V3};
use bedev_path::Pose;

pub use program::{emit, read, Differs, EmitError, Fault, Move, ReadError, Run, Section};
pub use words::Words;

/// How far a direction may be from unit length, and two directions from
/// the same.
const DIR_EPS: f64 = 1e-9;

/// What a joint moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carried {
    /// The spindle and the tool in it.
    Tool,
    /// The table and the part on it.
    Part,
}

/// One joint of a machine.
#[derive(Debug, Clone, PartialEq)]
pub enum Joint {
    /// A slide. A value of `v` moves what it carries `v` millimetres
    /// along the unit `direction`, in the machine's frame.
    Linear {
        /// The word the control knows this joint's value by.
        word: String,
        carries: Carried,
        direction: V3,
        /// The least and greatest values the joint reaches.
        min: f64,
        max: f64,
    },
}

impl Joint {
    /// The word the control knows this joint's value by.
    pub fn word(&self) -> &str {
        match self {
            Joint::Linear { word, .. } => word,
        }
    }

    /// How far the joint's value can change, end to end.
    pub fn travel(&self) -> f64 {
        match self {
            Joint::Linear { min, max, .. } => max - min,
        }
    }

    /// How the tool's tip moves, seen from the part, for each unit of the
    /// joint's value.
    fn tip_moves(&self) -> V3 {
        match self {
            Joint::Linear {
                carries: Carried::Tool,
                direction,
                ..
            } => *direction,
            Joint::Linear {
                carries: Carried::Part,
                direction,
                ..
            } => -*direction,
        }
    }
}

/// A machine: its joints, the way its spindle points and its words.
///
/// A setup's frame is the machine's frame with every joint at nothing.
/// Where that is on the machine is set at the machine, as a work offset.
#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    /// The joints, from the machine's base outward.
    pub joints: Vec<Joint>,
    /// The unit direction from the tool's tip toward the spindle.
    pub spindle: V3,
    pub words: Words,
}

/// Why a machine's data does not describe a machine this crate can write
/// for.
#[derive(Debug, Clone, PartialEq)]
pub enum MachineError {
    /// The spindle's direction is not of unit length.
    Spindle,
    /// The joint with this word has a direction that is not of unit
    /// length, or limits that are not a least and a greater value.
    Joint(String),
    /// The joints are not three slides that between them reach every
    /// point.
    Chain,
    /// A word is empty, does not begin with a letter, or holds a digit, a
    /// sign, a point or a space.
    Word(String),
    /// One word is the start of another, so a line could be read two
    /// ways.
    Words(String, String),
    /// More decimal places than a number keeps.
    Decimals,
    /// No work offset is listed, or one is listed twice or is empty.
    Offsets,
    /// A line of the table begins with a word that moves the tool.
    LineMoves(String),
    /// A line of the table holds a blank this crate does not fill, two
    /// blanks with nothing between them, or a blank where none may be.
    Blank(String),
    /// The lines that ready a tool do not hold this blank, so a program
    /// could not say it.
    Missing(&'static str),
}

impl fmt::Display for MachineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MachineError::Spindle => write!(f, "the spindle's direction must be of unit length"),
            MachineError::Joint(word) => write!(
                f,
                "joint {word} needs a direction of unit length and a least limit below its greatest"
            ),
            MachineError::Chain => write!(
                f,
                "the machine needs three slides that between them reach every point"
            ),
            MachineError::Word(word) => write!(
                f,
                "`{word}` is not a word: it must begin with a letter and hold no digit, sign, point or space"
            ),
            MachineError::Words(a, b) => {
                write!(f, "the word `{a}` is the start of the word `{b}`")
            }
            MachineError::Decimals => write!(f, "no more than nine decimal places are written"),
            MachineError::Offsets => write!(
                f,
                "the work offsets must be at least one word, none empty and none twice"
            ),
            MachineError::LineMoves(line) => write!(
                f,
                "the line `{line}` begins with a word that moves the tool"
            ),
            MachineError::Blank(line) => {
                write!(f, "the line `{line}` holds a blank that cannot be filled")
            }
            MachineError::Missing(blank) => write!(
                f,
                "the lines that ready a tool never say {{{blank}}}"
            ),
        }
    }
}

impl std::error::Error for MachineError {}

fn is_unit(v: V3) -> bool {
    let len = v.length();
    len.is_finite() && (len - 1.0).abs() <= DIR_EPS
}

impl Machine {
    /// Whether the data describes a machine a program can be written for.
    pub fn check(&self) -> Result<(), MachineError> {
        if !is_unit(self.spindle) {
            return Err(MachineError::Spindle);
        }
        for joint in &self.joints {
            let Joint::Linear {
                word,
                direction,
                min,
                max,
                ..
            } = joint;
            if !(is_unit(*direction) && min.is_finite() && max.is_finite() && min < max) {
                return Err(MachineError::Joint(word.clone()));
            }
        }
        if self.joints.len() != 3 || self.spread().abs() <= DIR_EPS {
            return Err(MachineError::Chain);
        }
        let words: Vec<&str> = self.joints.iter().map(Joint::word).collect();
        self.words.check(&words)
    }

    /// The three ways the joints move the tip, once the chain is known to
    /// be three slides.
    fn tip_moves(&self) -> [V3; 3] {
        [0, 1, 2].map(|i| self.joints[i].tip_moves())
    }

    /// The volume the three ways the joints move the tip span: nothing
    /// when they lie in one plane.
    fn spread(&self) -> f64 {
        let c = self.tip_moves();
        c[0].dot(c[1].cross(c[2]))
    }

    /// Forward kinematics: the pose the tool has, in the setup's frame,
    /// with the joints at these values. One value for each joint, in the
    /// joints' order, on a machine that passes [`Machine::check`].
    pub fn pose(&self, values: &[f64]) -> Pose {
        let tip = self
            .joints
            .iter()
            .zip(values)
            .fold(P3::ORIGIN, |tip, (joint, v)| tip + joint.tip_moves() * *v);
        Pose {
            tip,
            axis: self.spindle,
        }
    }

    /// Inverse kinematics: the joint values that put the tool at a pose,
    /// on a machine that passes [`Machine::check`]. `None` when the pose
    /// stands along an axis the machine cannot hold the tool along.
    pub fn values(&self, pose: &Pose) -> Option<Vec<f64>> {
        if (pose.axis - self.spindle).length() > DIR_EPS {
            return None;
        }
        let c = self.tip_moves();
        let t = pose.tip - P3::ORIGIN;
        let spread = self.spread();
        Some(vec![
            t.dot(c[1].cross(c[2])) / spread,
            t.dot(c[2].cross(c[0])) / spread,
            t.dot(c[0].cross(c[1])) / spread,
        ])
    }

    /// Which joints move the tip along the spindle's direction and no
    /// other way.
    fn along_spindle(&self) -> Vec<bool> {
        self.joints
            .iter()
            .map(|j| j.tip_moves().dot(self.spindle).abs() >= 1.0 - DIR_EPS)
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn words() -> Words {
        let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Words {
            decimals: 3,
            rapid: "G00".to_string(),
            feed: "G01".to_string(),
            feed_rate: "F".to_string(),
            offsets: lines(&["G54", "G55", "G56"]),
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
        }
    }

    fn slide(word: &str, carries: Carried, direction: V3, min: f64, max: f64) -> Joint {
        Joint::Linear {
            word: word.to_string(),
            carries,
            direction,
            min,
            max,
        }
    }

    /// A mill whose spindle stands up and whose three slides all carry
    /// the tool.
    pub(crate) fn upright() -> Machine {
        Machine {
            joints: vec![
                slide("X", Carried::Tool, V3::X, 0.0, 500.0),
                slide("Y", Carried::Tool, V3::Y, 0.0, 400.0),
                slide("Z", Carried::Tool, V3::Z, -300.0, 0.0),
            ],
            spindle: V3::Z,
            words: words(),
        }
    }

    /// A mill whose spindle lies along a direction that is no frame
    /// axis, with a table that carries the part on two slides and a
    /// quill that slides along the spindle.
    pub(crate) fn lying() -> Machine {
        let spindle = V3::new(0.6, 0.0, 0.8);
        let a = V3::Y;
        let b = spindle.cross(a);
        Machine {
            joints: vec![
                slide("U", Carried::Part, a, -200.0, 200.0),
                slide("V", Carried::Part, b, -200.0, 200.0),
                slide("W", Carried::Tool, spindle, -150.0, 150.0),
            ],
            spindle,
            words: words(),
        }
    }

    #[test]
    fn joint_values_put_the_tool_back_at_the_pose_they_were_found_for() {
        for machine in [upright(), lying()] {
            machine.check().expect("sound");
            let pose = Pose {
                tip: P3::new(12.5, -7.25, 3.125),
                axis: machine.spindle,
            };
            let values = machine.values(&pose).expect("reached");
            let back = machine.pose(&values);
            assert!((back.tip - pose.tip).length() < 1e-12);
            assert_eq!(back.axis, pose.axis);
        }
        // On the upright machine the values are the coordinates.
        let pose = Pose {
            tip: P3::new(12.5, -7.25, 3.125),
            axis: V3::Z,
        };
        assert_eq!(upright().values(&pose), Some(vec![12.5, -7.25, 3.125]));
    }

    #[test]
    fn a_slide_that_carries_the_part_moves_the_tip_the_other_way() {
        let machine = lying();
        let tip = machine.pose(&[10.0, 0.0, 0.0]).tip;
        assert!((tip - P3::new(0.0, -10.0, 0.0)).length() < 1e-12);
        let tip = machine.pose(&[0.0, 0.0, 10.0]).tip;
        assert!((tip - P3::new(6.0, 0.0, 8.0)).length() < 1e-12);
    }

    #[test]
    fn a_pose_the_spindle_cannot_stand_along_has_no_joint_values() {
        let pose = Pose {
            tip: P3::ORIGIN,
            axis: V3::new(0.0, 0.6, 0.8),
        };
        assert_eq!(upright().values(&pose), None);
        assert_eq!(lying().values(&pose), None);
    }

    #[test]
    fn only_the_slide_along_the_spindle_is_along_it() {
        assert_eq!(upright().along_spindle(), vec![false, false, true]);
        assert_eq!(lying().along_spindle(), vec![false, false, true]);
    }

    #[test]
    fn data_that_is_not_a_machine_is_refused() {
        let with = |change: fn(&mut Machine)| {
            let mut m = upright();
            change(&mut m);
            m.check()
        };
        assert_eq!(with(|_| {}), Ok(()));
        assert_eq!(
            with(|m| m.spindle = V3::new(0.0, 0.0, 2.0)),
            Err(MachineError::Spindle)
        );
        assert_eq!(
            with(|m| m.joints[1] = slide("Y", Carried::Tool, V3::Y, 5.0, 5.0)),
            Err(MachineError::Joint("Y".to_string()))
        );
        assert_eq!(
            with(|m| m.joints[1] = slide("Y", Carried::Tool, V3::X, 0.0, 5.0)),
            Err(MachineError::Chain)
        );
        assert_eq!(
            with(|m| {
                m.joints.pop();
            }),
            Err(MachineError::Chain)
        );
        assert_eq!(
            with(|m| m.joints[0] = slide("Y", Carried::Tool, V3::X, 0.0, 5.0)),
            Err(MachineError::Words("Y".to_string(), "Y".to_string()))
        );
    }
}
