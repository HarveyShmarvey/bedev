//! What the window is doing with the project besides showing it. One
//! thing at a time: what begins ends what was on, the way giving it up
//! would have, so that nothing of it is left behind.
//!
//! One mode may wait under another. A proposal that cannot be made yet
//! offers the form that puts a statement in, and what it was asked for
//! is kept with the form: when the form is done with, the proposal is
//! back, to be asked for again.

use bedev_project::Asked;

use crate::proposing::{Proposes, Proposing, State};
use crate::{adding, import, properties, Window};

/// What the window is doing with the project, and so what a press on a
/// surface is for.
#[derive(Debug, Clone)]
pub(crate) enum Mode {
    /// Nothing: a surface pressed is chosen.
    Choosing,
    /// Pointing a run at the surface pressed, in the place of the one it
    /// cuts.
    Retargeting(properties::Retarget),
    /// Asking for the face a new setup should hold up: the surface
    /// pressed is it.
    Facing,
    /// Putting a statement in.
    Adding {
        adding: adding::Adding,
        /// What a proposal that could not be made yet was asked for,
        /// when the form was opened over it.
        waits: Option<Asked>,
    },
    /// Having runs proposed, or looking over those that were.
    Proposing(Proposing),
    /// Saying how the STEP file that was picked is to be imported: a
    /// face of it pressed is offered to face up.
    Importing(import::Importing),
}

impl Mode {
    /// The run being pointed at another surface, while one is.
    pub(crate) fn retarget(&self) -> Option<properties::Retarget> {
        match self {
            Mode::Retargeting(retarget) => Some(*retarget),
            _ => None,
        }
    }

    /// True while the face a new setup should hold up is asked for.
    pub(crate) fn facing(&self) -> bool {
        matches!(self, Mode::Facing)
    }

    /// The statement being put in, while one is.
    pub(crate) fn adding(&self) -> Option<&adding::Adding> {
        match self {
            Mode::Adding { adding, .. } => Some(adding),
            _ => None,
        }
    }

    pub(crate) fn adding_mut(&mut self) -> Option<&mut adding::Adding> {
        match self {
            Mode::Adding { adding, .. } => Some(adding),
            _ => None,
        }
    }

    /// The runs being proposed or looked over, while some are.
    pub(crate) fn proposing(&self) -> Option<&Proposing> {
        match self {
            Mode::Proposing(proposing) => Some(proposing),
            _ => None,
        }
    }

    pub(crate) fn proposing_mut(&mut self) -> Option<&mut Proposing> {
        match self {
            Mode::Proposing(proposing) => Some(proposing),
            _ => None,
        }
    }

    /// How the STEP file that was picked is to be imported, until it is.
    pub(crate) fn importing(&self) -> Option<&import::Importing> {
        match self {
            Mode::Importing(importing) => Some(importing),
            _ => None,
        }
    }

    pub(crate) fn importing_mut(&mut self) -> Option<&mut import::Importing> {
        match self {
            Mode::Importing(importing) => Some(importing),
            _ => None,
        }
    }

    /// No run is pointed at another surface any longer.
    pub(crate) fn end_retarget(&mut self) {
        self.take_retarget();
    }

    /// The run that was being pointed at another surface, which no
    /// longer is.
    pub(crate) fn take_retarget(&mut self) -> Option<properties::Retarget> {
        let retarget = self.retarget();
        if retarget.is_some() {
            *self = Mode::Choosing;
        }
        retarget
    }

    /// No face is asked for any longer.
    pub(crate) fn end_facing(&mut self) {
        if self.facing() {
            *self = Mode::Choosing;
        }
    }
}

impl Window {
    /// Ends whatever the window is doing, as giving it up does: nothing
    /// is written, what was typed is dropped, and what was asked for on
    /// its account is wanted no longer.
    pub(crate) fn end_mode(&mut self) {
        match std::mem::replace(&mut self.mode, Mode::Choosing) {
            Mode::Proposing(_) => self.project.jobs.forget::<Proposes>(),
            // The 3D view shows the project again from where the
            // window's eye is.
            Mode::Importing(_) => {
                self.looking.aim_epoch = self.looking.aim_epoch.wrapping_add(1);
                self.project.jobs.forget::<import::Look>();
            }
            Mode::Choosing | Mode::Retargeting(_) | Mode::Facing | Mode::Adding { .. } => {}
        }
    }

    /// Puts a statement in with this form, in the place of whatever the
    /// window was doing. A proposal that cannot be made yet waits under
    /// it.
    pub(crate) fn begin_adding(&mut self, adding: adding::Adding) {
        let waits = match &self.mode {
            Mode::Proposing(proposing) if matches!(proposing.state, State::Cannot) => Some(Asked {
                scope: proposing.scope.clone(),
                material: proposing.material.clone(),
            }),
            _ => None,
        };
        self.end_mode();
        self.mode = Mode::Adding { adding, waits };
    }

    /// The statement that was being put in, which no longer is. A
    /// proposal that waited under its form is back, as one that cannot
    /// be made yet: what it lacked may have been put in since.
    pub(crate) fn take_adding(&mut self) -> Option<adding::Adding> {
        self.mode.adding()?;
        let Mode::Adding { adding, waits } = std::mem::replace(&mut self.mode, Mode::Choosing)
        else {
            return None;
        };
        if let Some(asked) = waits {
            self.mode = Mode::Proposing(Proposing {
                scope: asked.scope,
                material: asked.material,
                text: self.held().unwrap_or_default().to_string(),
                state: State::Cannot,
                refused: None,
                applying: false,
            });
        }
        Some(adding)
    }
}

#[cfg(test)]
mod tests;
