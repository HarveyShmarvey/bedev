//! Choosing a statement of the project, and what checking says of it.

use std::sync::Arc;

use crate::panes::Kind;
use crate::report::{Checked, Mark};
use crate::{edit, outline, play, Show, Window};

impl Window {
    /// The statement chosen, as the part shown lists it: while the text
    /// listed could not be planned, the part is of another.
    pub(crate) fn chosen_drawn(&self) -> Option<usize> {
        match (&self.unplanned, self.part()) {
            (Some(unplanned), Some(part)) => {
                outline::again(&unplanned.outline, self.chosen?, &part.outline)
            }
            _ => self.chosen,
        }
    }

    /// Clears the chosen statement (empty-3D click or Escape) and
    /// auto-collapses Properties when `auto_properties` is enabled.
    pub(crate) fn clear_choice(&mut self) {
        self.retarget = None;
        self.edits.chose();
        self.chosen = None;
        if self.auto_properties
            && self.adding.is_none()
            && !self.hidden.is(Kind::Properties)
            && !self.properties_auto_hidden
        {
            self.layout.sync_from(&self.panes, self.effective_hidden());
            self.properties_auto_hidden = true;
            self.rebuild_panes();
        }
    }

    /// The chosen statement, as the outline lists it.
    pub(crate) fn entry(&self) -> Option<&outline::Entry> {
        self.entries().get(self.chosen?)
    }

    /// What checking says of the part shown, if any of it is known.
    /// Nothing while the text shown could not be planned.
    pub(crate) fn checked(&self) -> Option<&Checked> {
        self.found().filter(|_| self.unplanned.is_none())
    }

    /// What checking says of the part shown, if any of it is known,
    /// whether or not the text listed is the part's.
    pub(crate) fn found(&self) -> Option<&Checked> {
        let Show::Part(part) = &self.show else {
            return None;
        };
        let checked = self.checked.as_deref()?;
        // What is said of a part is said of it with its finished part put
        // in, which is the same reading.
        let of = Arc::ptr_eq(&checked.of, part) || checked.of.reading == part.reading;
        of.then_some(checked)
    }

    /// What checking says of each run of the part shown, as far as it is
    /// known.
    pub(crate) fn reports(&self) -> &[bedev_project::RunReport] {
        self.checked().map_or(&[], |checked| &checked.runs)
    }

    /// What checking says of the chosen statement's run, as far as it is
    /// known, when the statement is a run that is planned.
    pub(crate) fn said_of(&self) -> Option<&bedev_project::RunReport> {
        /// What is known of a run before anything is.
        static UNKNOWN: bedev_project::RunReport = bedev_project::RunReport {
            findings: None,
            engagement: None,
            body: None,
        };
        let run = self.entry()?.run()?;
        Some(self.reports().get(run).unwrap_or(&UNKNOWN))
    }

    /// Shows where something was found: its run is chosen and looked at
    /// from the step it happened on, and its place is marked. A place
    /// marked already is marked no longer.
    pub(crate) fn mark(&mut self, mark: Mark) {
        if let Some(statement) = mark.statement {
            if self.chosen != Some(statement) {
                self.choose(statement);
            }
            let stage = self.entry().and_then(|entry| entry.stage);
            if let Some(stage) = stage.filter(|stage| *stage != self.stage) {
                self.stage = stage;
                self.rewind();
            }
        }
        if let Some(step) = mark.step {
            self.play(play::Act::To(step));
        }
        if let Some(at) = mark.at {
            self.marked = Some(at).filter(|at| self.marked != Some(*at));
        }
    }

    /// Chooses a statement of the outline, and shows its stage if it has
    /// one. While a run retarget is active, choosing a compatible surface
    /// writes that surface onto the run instead of changing selection.
    pub(crate) fn choose(&mut self, statement: usize) {
        if let Some(retarget) = self.retarget.take() {
            if let Some(name) = self
                .entries()
                .get(statement)
                .filter(|e| retarget.accepts(e))
                .and_then(|e| e.placed.name.clone())
            {
                self.ask(
                    self.held().map(str::to_string),
                    edit::Change::Set {
                        statement: retarget.run,
                        spot: edit::Spot::Field(retarget.field.to_string()),
                        value: name,
                    },
                );
                return;
            }
        }
        let Some(entry) = self.entries().get(statement) else {
            return;
        };
        let group = outline::Group::listing(entry);
        // Another run is looked at from its end, as it was left. One that
        // is not planned is looked at as it was before, if it was.
        let was = || {
            let drawn = &self.part()?.outline;
            let was = &drawn[outline::again(self.entries(), statement, drawn)?];
            was.stage.filter(|_| was.label == entry.label)
        };
        let stage = entry.stage.or_else(was);
        let stage = stage.filter(|stage| *stage != self.stage);
        if let Some(stage) = stage {
            self.stage = stage;
            self.rewind();
        }
        self.collapsed.expand(group);
        self.edits.chose();
        self.chosen = Some(statement);
        if self.properties_auto_hidden {
            self.bring_front(Kind::Properties);
        }
        self.unrevealed = Kind::LIT.to_vec();
    }

    /// Chooses the statement something drawn in the 3D view is of, or with
    /// `None` clears the choice.
    pub(crate) fn pick(&mut self, statement: Option<usize>) {
        match statement {
            Some(statement) => {
                let listed = match (&self.unplanned, self.part()) {
                    (Some(unplanned), Some(part)) => {
                        outline::again(&part.outline, statement, &unplanned.outline)
                    }
                    _ => Some(statement),
                };
                if let Some(statement) = listed {
                    self.choose(statement);
                }
            }
            None => self.clear_choice(),
        }
    }
}
