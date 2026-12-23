//! Wear compensation: where a path asks for the tool to be shifted to
//! one side of its way by what a register of the machine holds, the
//! machine's words for it are written on the moves the shift comes on
//! and goes off during, or each as a line of its own before its move.
//!
//! A control shifts the tool in the plane its arcs lie in. So a stretch
//! with the shift on is written only where the tool stays in one of the
//! machine's planes, square to its own axis, from the move the shift
//! comes on during to the one it goes off during: no joint that is not
//! one of the plane's two slides is written at another number between
//! them. Left and right are the path's about the tool's axis, and the
//! machine's seen from the side the rising values of the plane's third
//! slide take the tool to, which is the other way about where that slide
//! takes the tool down its own axis.

use bedev_math::P3;
use bedev_path::{Motion, Shifted};

use super::{EmitError, Run, Solved, SLACK};
use crate::words::Wearing;
use crate::{Machine, DIR_EPS};

/// The shift a move read from a program is made with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    /// Whether the words that turned it on are the machine's for a
    /// shift to the left.
    pub left: bool,
    /// Which of the machine's planes was chosen when they did, the
    /// first being 0.
    pub plane: usize,
}

/// One stretch of a path as it is written with the shift on.
pub(super) struct Stretch {
    /// The step whose line holds the words that turn the shift on.
    pub on: usize,
    /// The step whose line holds the words that turn it off.
    pub off: usize,
    /// The plane the shift is made in.
    pub plane: usize,
    /// Whether the machine's words for a shift to the left are the ones
    /// written.
    pub left: bool,
}

impl Machine {
    /// Whether the tool stands square to one of the machine's planes
    /// with the joints at these values, and if so whether the plane's
    /// third slide, as its values rise, takes the tool the way its axis
    /// points: `Some(true)` where left about the tool's axis is the
    /// machine's left in that plane, `Some(false)` where it is the
    /// machine's right, and `None` where the tool leans to the plane or
    /// the plane is none of the machine's.
    fn faces(&self, plane: usize, values: &[f64], origin: P3) -> Option<bool> {
        let span = self.span(plane)?;
        let at = self.pose(values, origin);
        // How far along the tool's axis the tip goes as one slide's
        // value rises by one.
        let along = |joint: usize| {
            let mut moved = values.to_vec();
            moved[joint] += 1.0;
            (self.pose(&moved, origin).tip - at.tip).dot(at.axis)
        };
        let across = |joint: usize| along(joint).abs() <= DIR_EPS.sqrt();
        let up = along(span.third);
        (across(span.first) && across(span.second) && up.abs() >= 1.0 - DIR_EPS.sqrt())
            .then_some(up > 0.0)
    }

    /// The first of the machine's planes the tool stands square to with
    /// the joints at these values, and whether left about the tool's
    /// axis is the machine's left in it.
    fn wear_plane(&self, values: &[f64], origin: P3) -> Option<(usize, bool)> {
        let planes = self.words.arcs.as_ref()?.planes.len();
        (0..planes).find_map(|plane| Some((plane, self.faces(plane, values, origin)?)))
    }

    /// The side about the tool's axis that a shift read from a program
    /// is to, with the joints at these values. `None` where the tool
    /// does not stand square to the plane the shift was turned on in.
    pub(crate) fn shifted(&self, shift: Shift, values: &[f64], origin: P3) -> Option<Shifted> {
        let same = self.faces(shift.plane, values, origin)?;
        Some(if shift.left == same {
            Shifted::Left
        } else {
            Shifted::Right
        })
    }
}

/// The side a path says the tool is shifted to for the cut that arrives
/// at a step: from the step the shift comes on during to the one before
/// it goes off during.
pub(super) fn worn_at(run: &Run, step: usize) -> Option<Shifted> {
    let held = |w: &&bedev_path::Wear| w.on <= step && step < w.off;
    run.wear.iter().find(held).map(|w| w.side)
}

/// The stretches of one path that are written with the shift on, or why
/// the machine cannot be told of one.
pub(super) fn stretches(
    machine: &Machine,
    run: &Run,
    path: usize,
    solved: &Solved,
) -> Result<Vec<Stretch>, EmitError> {
    let words = &machine.words;
    let (steps, values) = (&run.path.steps, &solved.values);
    let mut out = Vec::with_capacity(run.wear.len());
    let mut after = 0;
    for wear in run.wear {
        if words.wear.is_none() {
            return Err(EmitError::NoWear { path });
        }
        let (on, off) = (wear.on, wear.off);
        // It comes on after the stretch before it went off, during a
        // move from a step of the path, and goes off during a later one.
        if !(on > after && on < off && off < steps.len()) {
            return Err(EmitError::WearSteps { path, step: on });
        }
        after = off;
        if let Some(step) = (on..=off).find(|s| steps[*s].motion == Motion::Reposition) {
            return Err(EmitError::WearSteps { path, step });
        }
        let from = &values[on - 1];
        let (plane, same) = machine
            .wear_plane(from, run.origin)
            .ok_or(EmitError::WearPlane { path, step: on })?;
        let span = machine
            .span(plane)
            .ok_or(EmitError::WearPlane { path, step: on })?;
        let of_plane = |j: usize| j == span.first || j == span.second;
        let leaves = |step: &usize| {
            let at = &values[*step];
            let stays = (0..machine.joints.len())
                .all(|j| of_plane(j) || words.number(at[j]) == words.number(from[j]));
            !(stays && solved.on_way[*step].is_empty())
        };
        if let Some(step) = (on..=off).find(leaves) {
            return Err(EmitError::WearPlane { path, step });
        }
        // Each of the two moves goes somewhere as it is written, and as
        // far as the machine needs to bring the shift on or take it off.
        let least = words.wear.as_ref().and_then(|w| w.lead).unwrap_or(0.0);
        for step in [on, off] {
            let (a, b) = (&values[step - 1], &values[step]);
            let moves = [span.first, span.second]
                .iter()
                .any(|j| words.number(a[*j]) != words.number(b[*j]));
            let long = (steps[step].pose.tip - steps[step - 1].pose.tip).length();
            if !moves || long + SLACK < least {
                return Err(EmitError::WearLead {
                    path,
                    step,
                    long,
                    least,
                });
            }
        }
        out.push(Stretch {
            on,
            off,
            plane,
            left: (wear.side == Shifted::Left) == same,
        });
    }
    Ok(out)
}

/// What a stretch's two lines hold: the words that turn the shift on,
/// with the tool's number, and those that turn it off.
pub(super) fn said(wearing: &Wearing, stretch: &Stretch, tool: u32) -> (String, String) {
    let on = if stretch.left {
        &wearing.left
    } else {
        &wearing.right
    };
    (
        Wearing::filled(on, tool),
        Wearing::filled(&wearing.off, tool),
    )
}

/// What a line that moves says of the shift, if it says anything:
/// whether it turns it on to the machine's left, `Some(true)`, on to its
/// right, `Some(false)`, or off, `None`; and the line without those
/// words. The words stand after the line's first, filled for this tool.
pub(super) fn turned(wearing: &Wearing, tool: u32, line: &str) -> Option<(Option<bool>, String)> {
    let (first, rest) = line.split_once(' ')?;
    let all = [
        (&wearing.left, Some(true)),
        (&wearing.right, Some(false)),
        (&wearing.off, None),
    ];
    all.into_iter().find_map(|(text, turn)| {
        let text = Wearing::filled(text, tool);
        let after = rest.strip_prefix(text.as_str())?;
        let after = match after.strip_prefix(' ') {
            Some(after) => format!("{first} {after}"),
            None if after.is_empty() => first.to_string(),
            None => return None,
        };
        Some((turn, after))
    })
}

/// What a line of its own says of the shift, on a machine whose words
/// for wear compensation are each such a line: whether the move after
/// it is made as the shift comes on to the machine's left, `Some(true)`,
/// on to its right, `Some(false)`, or as it goes off, `None`. The line is
/// the words filled for this tool and nothing more.
pub(super) fn alone(wearing: &Wearing, tool: u32, line: &str) -> Option<Option<bool>> {
    let all = [
        (&wearing.left, Some(true)),
        (&wearing.right, Some(false)),
        (&wearing.off, None),
    ];
    all.into_iter()
        .find_map(|(text, turn)| (Wearing::filled(text, tool) == line).then_some(turn))
}
