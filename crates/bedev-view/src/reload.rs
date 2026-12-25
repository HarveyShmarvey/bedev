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
use crate::words;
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
        if let Some((done, of)) = self.project.planning {
            let planned = matches!(
                kind,
                Kind::View | Kind::Program | Kind::Report | Kind::Sheet
            );
            return planned.then(|| words::reload::planning_the_runs_of(&done, &of).into());
        }
        let fault = self.project.fault.as_deref()?;
        let part = self.part()?;
        // The statements shown are not those of the text the file holds.
        let unread = matches!(fault, LoadError::Project(_) | LoadError::File(_));
        let said = match kind {
            Kind::Look => false,
            Kind::Outline | Kind::Properties => unread,
            // A text that does not read is shown as the file holds it.
            Kind::Text => unread && self.project.faulty.is_none(),
            Kind::View | Kind::Report => true,
            // A part with nothing planned has no program, and says so.
            Kind::Program | Kind::Sheet => !part.bare,
        };
        let never = part.bare && !unread;
        said.then_some(
            if never {
                words::reload::UNPLANNED
            } else {
                words::reload::STALE
            }
            .into(),
        )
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
        if matches!(self.project.show, Show::Solids(_)) {
            let arrangement = self.looking.arranged.take();
            self.looking.layout = arrangement.unwrap_or_else(|| Arrangement::first(true));
        }
        (self.looking.stage, self.looking.chosen) = Self::last_of(&part);
        self.looking.also.clear();
        self.looking.properties_auto_hidden = self.looking.auto_properties
            && self.looking.chosen.is_none()
            && !self.looking.hidden.is(Kind::Properties);
        self.rebuild_panes();
        self.looking.collapsed = outline::Collapsed::default();
        self.mode.end_retarget();
        self.looking.outline_filter.clear();
        self.mode.end_facing();
        self.looking.toast = None;
        self.looking.head = Self::head_of(&part, self.looking.stage);
        // A project newly opened is seen whole, wherever the eye was left
        // on the one before.
        self.looking.aim = crate::views::Aim::default();
        self.looking.aim_epoch = self.looking.aim_epoch.wrapping_add(1);
        self.looking.glide = None;
        self.looking.eye_held = 0.0;
        // What was shown is let go of off this thread, for freeing it takes
        // longer than a frame may.
        away(std::mem::replace(&mut self.project.show, Show::Part(part)));
        std::mem::take(&mut self.project.ladders)
            .into_iter()
            .for_each(Ladder::let_go);
        away(self.project.shapes.take());
        self.project.stood = None;
        self.project.tinted = None;
        away(self.project.leftover.take());
        self.project.painted = None;
        away(self.project.painting.take());
        away(self.project.checked.take());
        self.looking.marked = None;
        self.looking.went = None;
        self.project.fault = None;
        self.project.planning = None;
        self.project.wrote.clear();
        self.project.save_guard = None;
        self.looking.last_program_line = None;
        self.project.unplanned = None;
        self.project.faulty = None;
        self.project.edits = edit::Edits::default();
        // What comes of a change of the project before is nothing to this.
        self.project.shown_nth += 1;
        self.project.adding = None;
        self.project.proposing = None;
        self.project.jobs.forget::<Proposes>();
        self.project.landing = None;
        self.project.landed = None;
        self.looking.timeline_over = None;
        self.looking.unrevealed = Kind::LIT.to_vec();
        self.looking.places = lines::Places::default();
        self.looking.replaced = true;
        self.end_import();
        self.project.unopened = None;
        self.looking.hovered = None;
        self.project.unsaid = unsaid.to_vec();
        remembered::noted(
            &mut self.looking.recent,
            &mut self.looking.last_opened,
            path,
            remembered::now(),
        );
        self.looking.changed = true;
    }

    /// Shows the part of a text that reads, with nothing planned.
    pub(crate) fn bare(&mut self, part: Arc<Part>) {
        if matches!(self.project.show, Show::Part(_)) {
            away(std::mem::replace(&mut self.project.show, Show::Part(part)));
            self.looking.stage = 0;
            self.looking.head = None;
            std::mem::take(&mut self.project.ladders)
                .into_iter()
                .for_each(Ladder::let_go);
            away(self.project.shapes.take());
            self.project.stood = None;
            self.project.tinted = None;
            away(self.project.leftover.take());
            self.project.painted = None;
            away(self.project.painting.take());
            away(self.project.checked.take());
            self.looking.marked = None;
            self.looking.went = None;
        }
    }

    /// Takes in a part the file changed to that planned cleanly.
    pub(crate) fn reloaded(&mut self, part: Arc<Part>) {
        crate::printed::print(format!("reloaded: {}", part.name));
        self.project.edits.planned();
        self.project.fault = None;
        self.project.faulty = None;
        self.project.planning = None;
        self.project.wrote.clear();
        self.project.save_guard = None;
        self.looking.last_program_line = None;
        self.looking.hovered = None;
        self.mode.end_retarget();
        if matches!(self.project.show, Show::Part(_)) {
            let was_bare = self.part().is_some_and(|part| part.bare);
            self.looking.stage = self.looking.stage.min(part.stages.len().saturating_sub(1));
            // What was marked was found on the part that is gone.
            self.looking.marked = None;
            self.looking.went = None;
            self.read_again(part.text.text(), &part.outline);
            // A run chosen while nothing was planned is looked at
            // now that it is.
            if self.project.unplanned.take().is_some() {
                let chosen = self.looking.chosen.and_then(|at| part.outline.get(at));
                if let Some(stage) = chosen.and_then(|entry| entry.stage) {
                    self.looking.stage = stage;
                }
            }
            // A part with nothing planned had no stage to look at:
            // planned, it is looked at by the run chosen, or with
            // none chosen as a part just opened is.
            if was_bare {
                let chosen = self.looking.chosen.and_then(|at| part.outline.get(at));
                match chosen.and_then(|entry| entry.stage) {
                    Some(stage) => self.looking.stage = stage,
                    None if self.looking.chosen.is_none() => {
                        (self.looking.stage, self.looking.chosen) = Self::last_of(&part);
                    }
                    None => {}
                }
                if self.looking.chosen.is_some() && self.looking.properties_auto_hidden {
                    self.bring_front(Kind::Properties);
                }
            }
            // What `apply` put in is looked at by its first run.
            self.project.landed = self
                .project
                .landed
                .take()
                .filter(|(text, _)| text == part.text.text());
            if let Some(landing) = self.project.landing.take() {
                self.land(&part, &landing);
            }
            // The playhead stays on a run whose path is what it
            // was, and the ladders of the runs that are what they
            // were are kept.
            let played = part
                .stages
                .get(self.looking.stage)
                .and_then(|s| s.played.as_ref());
            self.looking.head = match (&self.looking.head, played) {
                (Some(head), Some(played)) => Some(head.again(played)),
                (None, Some(played)) => Some(Playhead::at_end(played.clone())),
                (_, None) => None,
            };
            let (kept, gone) = std::mem::take(&mut self.project.ladders)
                .into_iter()
                .partition(|ladder| {
                    let mut runs = part.stages.iter().filter_map(|s| s.played.as_ref());
                    runs.any(|played| Arc::ptr_eq(played, &ladder.of))
                });
            self.project.ladders = kept;
            gone.into_iter().for_each(Ladder::let_go);
            let held = self.handed();
            away(std::mem::replace(&mut self.project.show, Show::Part(part)));
            self.hand(held);
            // A playhead that stays where it was, on a run whose
            // stock is no longer what it was, has no ladder yet.
            self.want();
            self.looking.unrevealed = Kind::LIT.to_vec();
        }
    }

    /// Takes in the part shown with its finished part put in, which is
    /// shown in its place and looked at as it was. A part that is not the
    /// one shown is nothing.
    pub(crate) fn finished(&mut self, part: Arc<Part>) {
        let Show::Part(shown) = &self.project.show else {
            return away(part);
        };
        if part.finishes(shown) {
            let held = self.handed();
            away(std::mem::replace(&mut self.project.show, Show::Part(part)));
            self.hand(held);
        } else {
            away(part);
        }
    }

    /// Takes in how far the runs of the text the file holds are planned.
    pub(crate) fn planning_runs(&mut self, planning: watch::Planning) {
        self.project.planning = Some((planning.done, planning.of));
        self.project.fault = None;
        self.project.faulty = None;
        self.project.wrote.clear();
        if self.held() != Some(planning.read.text.text()) {
            self.unplanned(planning.read);
        }
    }

    /// Takes in why the file could not be read or planned.
    pub(crate) fn file_fault(&mut self, fault: Arc<LoadError>) {
        crate::printed::print(format!("fault: {fault}"));
        self.project.planning = None;
        self.project.faulty = None;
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
            self.project.edits.planned();
        }
        self.project.landing = None;
        self.project.fault = Some(fault);
    }
}
