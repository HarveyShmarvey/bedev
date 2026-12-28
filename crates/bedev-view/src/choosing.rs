//! Choosing a statement of the project, and what checking says of it.

use std::sync::Arc;

use bedev_project::Line;

use crate::panes::Kind;
use crate::proposing::Cannot;
use crate::report::{Checked, Mark};
use crate::{edit, facts, outline, play, Show, Window};

impl Window {
    /// The statement chosen, as the part shown lists it: while the text
    /// listed could not be planned, the part is of another.
    pub(crate) fn chosen_drawn(&self) -> Option<usize> {
        match (&self.project.unplanned, self.part()) {
            (Some(unplanned), Some(part)) => {
                outline::again(&unplanned.outline, self.looking.chosen?, &part.outline)
            }
            _ => self.looking.chosen,
        }
    }

    /// The statements chosen alongside the chosen one, as the part shown
    /// lists them.
    pub(crate) fn also_drawn(&self) -> Vec<usize> {
        match (&self.project.unplanned, self.part()) {
            (Some(unplanned), Some(part)) => self
                .looking
                .also
                .iter()
                .filter_map(|at| outline::again(&unplanned.outline, *at, &part.outline))
                .collect(),
            _ => self.looking.also.clone(),
        }
    }

    /// Every statement chosen, the chosen one first.
    pub(crate) fn every_chosen(&self) -> Vec<usize> {
        self.looking
            .chosen
            .into_iter()
            .chain(self.looking.also.iter().copied())
            .collect()
    }

    /// Clears the chosen statement (empty-3D click or Escape) and
    /// auto-collapses Properties when `auto_properties` is enabled.
    pub(crate) fn clear_choice(&mut self) {
        self.mode.end_retarget();
        // A place marked is marked no longer, and the eye goes back.
        if self.looking.marked.take().is_some() {
            self.unsee();
        }
        self.project.edits.chose();
        self.looking.chosen = None;
        self.looking.also.clear();
        if self.looking.auto_properties
            && self.mode.adding().is_none()
            && !self.looking.hidden.is(Kind::Properties)
            && !self.looking.properties_auto_hidden
        {
            self.looking
                .layout
                .sync_from(&self.looking.panes, self.effective_hidden());
            self.looking.properties_auto_hidden = true;
            self.rebuild_panes();
        }
    }

    /// The chosen statement, as the outline lists it.
    pub(crate) fn entry(&self) -> Option<&outline::Entry> {
        self.entries().get(self.looking.chosen?)
    }

    /// What checking says of the part shown, if any of it is known.
    /// Nothing while the text shown could not be planned.
    pub(crate) fn checked(&self) -> Option<&Checked> {
        self.found().filter(|_| self.project.unplanned.is_none())
    }

    /// What checking says of the part shown, if any of it is known,
    /// whether or not the text listed is the part's.
    pub(crate) fn found(&self) -> Option<&Checked> {
        let Show::Part(part) = &self.project.show else {
            return None;
        };
        let checked = self.project.checked.as_deref()?;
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

    /// Where the turns of the part that are no step of a path take a
    /// tool into a fixture, in the programs of the part shown. Nothing
    /// while the text shown could not be planned.
    pub(crate) fn turns(&self) -> &[bedev_project::TurnTouch] {
        let part = self.part().filter(|_| self.project.unplanned.is_none());
        let program = part.and_then(|part| part.program.as_ref().ok());
        program.map_or(&[], |program| &program.turns)
    }

    /// Those of them that are of the chosen statement's run.
    pub(crate) fn turns_of(&self) -> Vec<bedev_project::TurnTouch> {
        let part = self.part().filter(|_| self.project.unplanned.is_none());
        let program = part.and_then(|part| part.program.as_ref().ok());
        let run = self.entry().and_then(|entry| entry.run());
        let of = program.zip(run).map(|(program, run)| program.turns_of(run));
        of.into_iter().flatten().copied().collect()
    }

    /// How much of the chosen statement's run's cutting meets no
    /// material, when the statement is a run that is planned: nothing
    /// said of it while that is not measured yet.
    pub(crate) fn air_of(&self) -> Option<Option<&bedev_verify::Air>> {
        let run = self.entry()?.run()?;
        let air = self.checked().and_then(|checked| checked.air.as_ref());
        Some(air.and_then(|air| air.get(run)).map(|air| &air.air))
    }

    /// Shows where something was found: its run is chosen and looked at
    /// from the step it happened on, and its place is marked
    /// and seen. A place marked already is marked no longer, and the eye
    /// goes back to where it was.
    pub(crate) fn mark(&mut self, mark: Mark) {
        if let Some(statement) = mark.statement {
            if self.looking.chosen != Some(statement) {
                self.choose(statement);
            }
            let stage = self.entry().and_then(|entry| entry.stage);
            if let Some(stage) = stage.filter(|stage| *stage != self.looking.stage) {
                self.looking.stage = stage;
                self.rewind();
            }
        }
        if let Some(step) = mark.step {
            self.play(play::Act::To(step));
        }
        if let Some(at) = mark.at {
            self.looking.marked = Some(at).filter(|at| self.looking.marked != Some(*at));
            match self.looking.marked {
                Some(at) => self.see(at),
                None => self.unsee(),
            }
        }
    }

    /// Looks at a surface or a hole the report says something of: it is
    /// chosen, which lights it, the eye turns to look down on it, and the
    /// place found on it is marked and seen, or nothing where none was.
    /// A place marked on it already is marked no longer, and the eye goes
    /// back to where it was.
    pub(crate) fn look_at(&mut self, statement: usize, at: Option<bedev_math::P3>) {
        // It is looked at, and no run is pointed at it by this.
        self.mode.end_retarget();
        if at.is_some() && self.looking.marked == at && self.looking.chosen == Some(statement) {
            self.looking.marked = None;
            self.unsee();
            return;
        }
        self.choose(statement);
        self.looking.marked = at;
        if let Some(aim) = self.normal_direction().and_then(crate::views::Aim::along) {
            self.go(aim);
        }
        match at {
            Some(at) => self.see(at),
            None => self.looking.went = None,
        }
    }

    /// Chooses a statement of the outline, and shows its stage if it has
    /// one. While a run retarget is active, choosing a compatible surface
    /// writes that surface onto the run instead of changing selection.
    pub(crate) fn choose(&mut self, statement: usize) {
        if let Some(retarget) = self.mode.take_retarget() {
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
        // A proposal that waits on the library gives way to what is
        // chosen: a tool is saved to the library from its properties.
        let waits = self
            .mode
            .proposing()
            .is_some_and(|proposing| matches!(proposing.state, crate::proposing::State::Cannot));
        let lacks = || matches!(self.cannot(), Some(Cannot::NoLibrary(_) | Cannot::NoTools));
        if waits && lacks() {
            self.end_mode();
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
        let stage = stage.filter(|stage| *stage != self.looking.stage);
        if let Some(stage) = stage {
            self.looking.stage = stage;
            self.rewind();
        }
        self.looking.collapsed.expand(group);
        self.project.edits.chose();
        self.looking.chosen = Some(statement);
        self.looking.also.clear();
        if self.looking.properties_auto_hidden {
            self.bring_front(Kind::Properties);
        }
        self.looking.unrevealed = Kind::LIT.to_vec();
        // A face chosen while one is asked for is looked down on.
        self.faced();
    }

    /// Puts a statement among those chosen alongside the chosen one, or
    /// takes it from them; with none chosen it is chosen. The chosen one
    /// taken out gives its place to the first chosen beside it. While a
    /// run is being pointed anew, the statement is chosen as by a press.
    pub(crate) fn also_choose(&mut self, statement: usize) {
        let Some(entry) = self.entries().get(statement) else {
            return;
        };
        if self.mode.retarget().is_some() || self.looking.chosen.is_none() {
            self.choose(statement);
            return;
        }
        let group = outline::Group::listing(entry);
        self.project.edits.chose();
        if let Some(at) = self.looking.also.iter().position(|also| *also == statement) {
            self.looking.also.remove(at);
        } else if self.looking.chosen == Some(statement) {
            if self.looking.also.is_empty() {
                self.clear_choice();
            } else {
                let rest = self.looking.also.split_off(1);
                self.choose(self.looking.also[0]);
                self.looking.also = rest;
            }
        } else {
            self.looking.also.push(statement);
            self.looking.collapsed.expand(group);
        }
    }

    /// Chooses the first of these statements, and the rest alongside it.
    pub(crate) fn choose_all(&mut self, statements: &[usize]) {
        let Some((&first, rest)) = statements.split_first() else {
            return;
        };
        self.mode.end_retarget();
        self.choose(first);
        if self.looking.chosen != Some(first) {
            return;
        }
        for &statement in rest {
            if self.looking.chosen != Some(statement)
                && !self.looking.also.contains(&statement)
                && statement < self.entries().len()
            {
                self.also_choose(statement);
            }
        }
    }

    /// The statement of the outline shown that a statement of the part
    /// shown is: while the text listed could not be planned, the part is
    /// of another.
    fn listed(&self, statement: usize) -> Option<usize> {
        match (&self.project.unplanned, self.part()) {
            (Some(unplanned), Some(part)) => {
                outline::again(&part.outline, statement, &unplanned.outline)
            }
            _ => Some(statement),
        }
    }

    /// Chooses the statement something drawn in the 3D view is of, or with
    /// `None` clears the choice. With `also`, a press with Shift held, it
    /// is put among those chosen alongside the chosen one or taken from
    /// them, and a press on nothing changes nothing.
    ///
    /// A press on a hole's walls is one on the hole, but while a run is
    /// being pointed anew at what the walls may be and the hole may not,
    /// it is one on the walls.
    pub(crate) fn pick(&mut self, statement: Option<usize>, also: bool) {
        let listed = statement.map(|statement| self.listed(statement));
        let listed = listed.map(|listed| listed.map(|at| self.retargeted(at)));
        match (listed, also) {
            (Some(Some(statement)), false) => self.choose(statement),
            (Some(Some(statement)), true) => self.also_choose(statement),
            (Some(None), _) | (None, true) => {}
            (None, false) => self.clear_choice(),
        }
    }

    /// The walls of the hole at `statement`, while a run is being pointed
    /// anew at what they may be and the hole may not; otherwise
    /// `statement`.
    fn retargeted(&self, statement: usize) -> usize {
        let Some(retarget) = self.mode.retarget() else {
            return statement;
        };
        let entries = self.entries();
        let Some(entry) = entries.get(statement).filter(|e| !retarget.accepts(e)) else {
            return statement;
        };
        let walls = match &entry.told.facts {
            Some(facts::Facts::Hole(hole)) => hole.walls,
            _ => None,
        };
        let walls = walls.and_then(|walls| {
            let at = |e: &outline::Entry| e.placed.line == Line::Surface && e.placed.index == walls;
            entries.iter().position(at)
        });
        walls
            .filter(|walls| retarget.accepts(&entries[*walls]))
            .unwrap_or(statement)
    }

    /// Chooses a statement pressed in the outline: alongside the chosen
    /// one while Shift is held, and in its place otherwise.
    pub(crate) fn row(&mut self, statement: usize) {
        if self.looking.shift {
            self.also_choose(statement);
        } else {
            self.choose(statement);
        }
    }
}
