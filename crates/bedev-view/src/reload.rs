//! What the window does as the project's file is opened, read again,
//! planned and found at fault.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

use bedev_project::Line;

use crate::away::away;
use crate::ladder::Ladder;
use crate::panes::{Arrangement, Kind};
use crate::part::Part;
use crate::play::Playhead;
use crate::proposing::Proposes;
use crate::watch::{Faulted, LoadError};
use crate::{edit, lines, outline, remembered, watch, Message, Show, Window};

impl Window {
    /// Takes in a fault in the project's file, with what of the file
    /// there is to show.
    pub(crate) fn faulted(&mut self, faulted: Faulted) {
        if let Some(part) = faulted.bare {
            self.update(Message::Bare(part));
        }
        if let Some(read) = faulted.read {
            self.update(Message::Unplanned(read));
        }
        self.update(Message::Fault(faulted.why));
        if let Some(text) = faulted.unread {
            self.update(Message::Unread(text));
        }
    }

    /// What a kind of pane says over what it shows while the file has a
    /// fault, or its runs are being planned, when what it shows is not what
    /// the file holds.
    pub(crate) fn stale(&self, kind: Kind) -> Option<Cow<'static, str>> {
        if let Some((done, of)) = self.planning {
            let planned = matches!(
                kind,
                Kind::View | Kind::Program | Kind::Report | Kind::Sheet
            );
            return planned.then(|| format!("planning the runs: {done} of {of}").into());
        }
        let fault = self.fault.as_deref()?;
        let part = self.part()?;
        // The statements shown are not those of the text the file holds.
        let unread = matches!(fault, LoadError::Project(_) | LoadError::File(_));
        let said = match kind {
            Kind::Look => false,
            Kind::Outline | Kind::Properties => unread,
            // A text that does not read is shown as the file holds it.
            Kind::Text => unread && self.faulty.is_none(),
            Kind::View | Kind::Report => true,
            // A part with nothing planned has no program, and says so.
            Kind::Program | Kind::Sheet => !part.bare,
        };
        let never = part.bare && !unread;
        said.then_some(if never { UNPLANNED } else { STALE }.into())
    }

    /// A part's last stage, and the run that left it, if a run did.
    pub(crate) fn last_of(part: &Part) -> (usize, Option<usize>) {
        let last = part.stages.len().saturating_sub(1);
        let run = |e: &outline::Entry| e.placed.line == Line::Run && e.stage == Some(last);
        (last, part.outline.iter().position(run))
    }

    /// Shows a project that was opened in the place of what was shown.
    /// What was chosen, played, changed and found is of the project that
    /// is gone, and goes with it; how the window is looked at stays.
    pub(crate) fn opened(&mut self, part: Arc<Part>, path: PathBuf, unsaid: &[String]) {
        crate::printed::print(format!("opened: {}", part.name));
        // A window that was on no project takes the panes of one that is.
        if matches!(self.show, Show::Solids(_)) {
            let arrangement = self.arranged.take();
            self.layout = arrangement.unwrap_or_else(|| Arrangement::first(true));
        }
        (self.stage, self.chosen) = Self::last_of(&part);
        self.also.clear();
        self.properties_auto_hidden =
            self.auto_properties && self.chosen.is_none() && !self.hidden.is(Kind::Properties);
        self.rebuild_panes();
        self.collapsed = outline::Collapsed::default();
        self.retarget = None;
        self.outline_filter.clear();
        self.facing = false;
        self.toast = None;
        self.head = Self::head_of(&part, self.stage);
        // A project newly opened is seen whole, wherever the eye was left
        // on the one before.
        self.aim = crate::views::Aim::default();
        self.aim_epoch = self.aim_epoch.wrapping_add(1);
        self.glide = None;
        self.eye_held = 0.0;
        // What was shown is let go of off this thread, for freeing it takes
        // longer than a frame may.
        away(std::mem::replace(&mut self.show, Show::Part(part)));
        std::mem::take(&mut self.ladders)
            .into_iter()
            .for_each(Ladder::let_go);
        away(self.shapes.take());
        self.stood = None;
        self.tinted = None;
        away(self.leftover.take());
        self.painted = None;
        away(self.painting.take());
        away(self.checked.take());
        self.marked = None;
        self.went = None;
        self.fault = None;
        self.planning = None;
        self.wrote.clear();
        self.save_guard = None;
        self.last_program_line = None;
        self.unplanned = None;
        self.faulty = None;
        self.edits = edit::Edits::default();
        // What comes of a change of the project before is nothing to this.
        self.shown_nth += 1;
        self.adding = None;
        self.proposing = None;
        self.jobs.forget::<Proposes>();
        self.landing = None;
        self.landed = None;
        self.timeline_over = None;
        self.unrevealed = Kind::LIT.to_vec();
        self.places = lines::Places::default();
        self.replaced = true;
        self.end_import();
        self.unopened = None;
        self.hovered = None;
        self.unsaid = unsaid.to_vec();
        remembered::noted(
            &mut self.recent,
            &mut self.last_opened,
            path,
            remembered::now(),
        );
        self.changed = true;
    }

    /// Shows the part of a text that reads, with nothing planned.
    pub(crate) fn bare(&mut self, part: Arc<Part>) {
        if matches!(self.show, Show::Part(_)) {
            away(std::mem::replace(&mut self.show, Show::Part(part)));
            self.stage = 0;
            self.head = None;
            std::mem::take(&mut self.ladders)
                .into_iter()
                .for_each(Ladder::let_go);
            away(self.shapes.take());
            self.stood = None;
            self.tinted = None;
            away(self.leftover.take());
            self.painted = None;
            away(self.painting.take());
            away(self.checked.take());
            self.marked = None;
            self.went = None;
        }
    }

    /// Takes in a part the file changed to that planned cleanly.
    pub(crate) fn reloaded(&mut self, part: Arc<Part>) {
        crate::printed::print(format!("reloaded: {}", part.name));
        self.edits.planned();
        self.fault = None;
        self.faulty = None;
        self.planning = None;
        self.wrote.clear();
        self.save_guard = None;
        self.last_program_line = None;
        self.hovered = None;
        self.retarget = None;
        if matches!(self.show, Show::Part(_)) {
            let was_bare = self.part().is_some_and(|part| part.bare);
            self.stage = self.stage.min(part.stages.len().saturating_sub(1));
            // What was marked was found on the part that is gone.
            self.marked = None;
            self.went = None;
            self.read_again(part.text.text(), &part.outline);
            // A run chosen while nothing was planned is looked at
            // now that it is.
            if self.unplanned.take().is_some() {
                let chosen = self.chosen.and_then(|at| part.outline.get(at));
                if let Some(stage) = chosen.and_then(|entry| entry.stage) {
                    self.stage = stage;
                }
            }
            // A part with nothing planned had no stage to look at:
            // planned, it is looked at by the run chosen, or with
            // none chosen as a part just opened is.
            if was_bare {
                let chosen = self.chosen.and_then(|at| part.outline.get(at));
                match chosen.and_then(|entry| entry.stage) {
                    Some(stage) => self.stage = stage,
                    None if self.chosen.is_none() => {
                        (self.stage, self.chosen) = Self::last_of(&part);
                    }
                    None => {}
                }
                if self.chosen.is_some() && self.properties_auto_hidden {
                    self.bring_front(Kind::Properties);
                }
            }
            // What `apply` put in is looked at by its first run.
            self.landed = self
                .landed
                .take()
                .filter(|(text, _)| text == part.text.text());
            if let Some(landing) = self.landing.take() {
                self.land(&part, &landing);
            }
            // The playhead stays on a run whose path is what it
            // was, and the ladders of the runs that are what they
            // were are kept.
            let played = part.stages.get(self.stage).and_then(|s| s.played.as_ref());
            self.head = match (&self.head, played) {
                (Some(head), Some(played)) => Some(head.again(played)),
                (None, Some(played)) => Some(Playhead::at_end(played.clone())),
                (_, None) => None,
            };
            let (kept, gone) = std::mem::take(&mut self.ladders)
                .into_iter()
                .partition(|ladder| {
                    let mut runs = part.stages.iter().filter_map(|s| s.played.as_ref());
                    runs.any(|played| Arc::ptr_eq(played, &ladder.of))
                });
            self.ladders = kept;
            gone.into_iter().for_each(Ladder::let_go);
            let held = self.handed();
            away(std::mem::replace(&mut self.show, Show::Part(part)));
            self.hand(held);
            // A playhead that stays where it was, on a run whose
            // stock is no longer what it was, has no ladder yet.
            self.want();
            self.unrevealed = Kind::LIT.to_vec();
        }
    }

    /// Takes in the part shown with its finished part put in, which is
    /// shown in its place and looked at as it was. A part that is not the
    /// one shown is nothing.
    pub(crate) fn finished(&mut self, part: Arc<Part>) {
        let Show::Part(shown) = &self.show else {
            return away(part);
        };
        if part.finishes(shown) {
            let held = self.handed();
            away(std::mem::replace(&mut self.show, Show::Part(part)));
            self.hand(held);
        } else {
            away(part);
        }
    }

    /// Takes in how far the runs of the text the file holds are planned.
    pub(crate) fn planning_runs(&mut self, planning: watch::Planning) {
        self.planning = Some((planning.done, planning.of));
        self.fault = None;
        self.faulty = None;
        self.wrote.clear();
        if self.held() != Some(planning.read.text.text()) {
            self.unplanned(planning.read);
        }
    }

    /// Takes in why the file could not be read or planned.
    pub(crate) fn file_fault(&mut self, fault: Arc<LoadError>) {
        crate::printed::print(format!("fault: {fault}"));
        self.planning = None;
        self.faulty = None;
        if matches!(*fault, LoadError::Project(_)) {
            self.unread();
        }
        // A run the window's own change stops being planned is refused
        // where the change was typed, and the fault is the file's only if
        // the text before cannot be put back.
        let refused = match &*fault {
            LoadError::Plan(fault) => self.refuse_tried(fault),
            _ => false,
        };
        if !refused {
            self.edits.planned();
        }
        self.landing = None;
        self.fault = Some(fault);
    }
}

/// What a pane says over what it shows of the project as it was before
/// the fault the file now has.
pub(crate) const STALE: &str = "as it was before the fault";

/// What a pane says over what it shows of a project none of whose texts
/// has been planned.
pub(crate) const UNPLANNED: &str = "the runs are not planned";
