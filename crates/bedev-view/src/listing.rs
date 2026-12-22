//! The text and program panes: which of their lines are lit, and writing
//! the program to a file.

use std::path::PathBuf;

use bedev_project::Line;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, space, text};
use iced::{Center, Element, Fill};

use crate::panes::Kind;
use crate::program::SetupProgram;
use crate::report::Tally;
use crate::watch::LoadError;
use crate::{file, lines, no_project, outline, play, scrolled, Message, Window, STATUS};

impl Window {
    /// The lines of the text shown that are lit: the ones the chosen
    /// statement stands on, or in a text that does not read the line the
    /// fault is on.
    pub(crate) fn lit_text(&self) -> Option<(usize, usize)> {
        if self.faulty.is_some() {
            return match self.fault.as_deref() {
                Some(LoadError::Project(fault)) => Some((fault.line, fault.line)),
                _ => None,
            };
        }
        self.entry().map(|e| (e.placed.first, e.placed.last))
    }

    /// The run whose stage is shown, if a run's is.
    fn stage_run(&self) -> Option<usize> {
        let part = self.part()?;
        part.outline
            .iter()
            .find_map(|e| (e.stage == Some(self.stage)).then(|| e.run()).flatten())
    }

    /// The program the program pane shows: that of the chosen setup, or
    /// of the setup of the chosen run or of the run whose stage is shown,
    /// or else the first.
    pub(crate) fn shown_program(&self) -> Option<&SetupProgram> {
        let program = self.part()?.program.as_ref().ok()?;
        let entry = self.entry();
        let setup = entry.filter(|e| e.placed.line == Line::Setup);
        let setup = setup.and_then(|e| program.of_setup(e.placed.index));
        let run = entry
            .and_then(outline::Entry::run)
            .or_else(|| self.stage_run());
        setup
            .or_else(|| program.of_run(run?))
            .or(program.setups.first())
    }

    /// The lines of the program shown that the chosen run wrote.
    pub(crate) fn lit_program(&self) -> Option<(usize, usize)> {
        // The program shown is not that of a text that could not be planned.
        if self.unplanned.is_some() {
            return None;
        }
        let run = self.entry()?.run()?;
        let lines = self.shown_program()?.lines_of(run)?;
        Some((lines.first, lines.last))
    }

    /// The 1-based line of the program shown corresponding to the current
    /// playhead step on the active stage's run.
    pub(crate) fn active_program_line(&self) -> Option<usize> {
        if self.unplanned.is_some() {
            return None;
        }
        let head = self.head.as_ref()?;
        let run = self.stage_run()?;
        let max_step = head.of.path.steps.len().checked_sub(1)?;
        let step = (head.at.floor() as usize).min(max_step);
        self.shown_program()?.lines_of(run)?.line_of(step)
    }

    /// Warning message when saving G-code should ask for confirmation first
    /// (checks still running, failed, or reported findings/touches/leftover).
    pub(crate) fn save_warning(&self) -> Option<String> {
        const RUNNING: &str = "checks are still running";
        let Some(checked) = self.checked() else {
            return Some(RUNNING.to_string());
        };
        let found = match checked.tally() {
            Tally::Failed => return Some("checking failed".to_string()),
            Tally::Running => return Some(RUNNING.to_string()),
            Tally::Done(found) => found,
        };
        if found.clean() {
            return None;
        }
        Some(found.phrases("material left standing").join(", "))
    }

    /// Starts writing the program of each setup to disk when fresh.
    pub(crate) fn save_program_now(&mut self) {
        self.save_guard = None;
        let fresh = self.stale(Kind::Program).is_none();
        let want = self.part().filter(|_| fresh).and_then(|part| {
            Some(file::Want::Program {
                project: PathBuf::from(&part.name),
                programs: part.program.as_ref().ok()?.texts(),
            })
        });
        if let Some(want) = want {
            self.update(Message::File(want));
        }
    }

    /// The text pane: the project's text as it was read, the chosen
    /// statement's lines lit.
    pub(crate) fn text(&self) -> Element<'_, Message> {
        let Some(part) = self.part() else {
            return no_project(self.palette);
        };
        let text = match (&self.faulty, &self.unplanned) {
            (Some(faulty), _) => faulty,
            (None, Some(unplanned)) => &unplanned.text,
            (None, None) => &part.text,
        };
        let listed = self.faulty.is_none();
        lines::view(
            scrolled(Kind::Text),
            text,
            self.lit_text(),
            None,
            lines::Syntax::Part,
            self.palette,
            move |line| listed && outline::at_line(self.entries(), line).is_some(),
            Message::Line,
        )
    }

    /// The program pane: the program of the setup shown with G-code syntax
    /// coloring, the chosen run's lines lit, the active playhead step highlighted, and
    /// any save-guard warning when saving while checks are pending or faulted.
    pub(crate) fn program(&self) -> Element<'_, Message> {
        let Some(part) = self.part() else {
            return no_project(self.palette);
        };
        let palette = self.palette;
        let guard = self.save_guard.as_ref().map(|why| {
            let prompt = text(format!("{why} \u{2014} save G-code anyway?"))
                .size(STATUS)
                .wrapping(Wrapping::WordOrGlyph);
            let bar = row![
                prompt,
                space::horizontal(),
                button(text("save anyway").size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::ConfirmSaveProgram)
                    .padding([1, 8])
                    .style(move |_, status| palette.small(true, status)),
                button(text("cancel").size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::CancelSaveProgram)
                    .padding([1, 8])
                    .style(move |_, status| palette.small(true, status)),
            ]
            .spacing(6)
            .align_y(Center);
            container(bar)
                .padding([5, 8])
                .width(Fill)
                .style(move |_| palette.faulted())
        });
        let shown = part.program.as_ref().map(|_| self.shown_program());
        let body: Element<'_, Message> = match shown {
            Ok(Some(program)) => lines::view(
                scrolled(Kind::Program),
                &program.text,
                self.lit_program(),
                self.active_program_line(),
                lines::Syntax::Gcode,
                palette,
                |line| program.run_at(line).is_some(),
                Message::ProgramLine,
            ),
            Ok(None) => space::vertical().into(),
            // Planning in progress is already shown by the quiet note below.
            Err(crate::program::NoProgram::Unplanned) if self.planning.is_some() => {
                space::vertical().into()
            }
            // A project with no runs has nothing wrong with it yet.
            Err(crate::program::NoProgram::Written(_)) if part.runs == 0 => column![
                text("no program yet: the project has no runs")
                    .color(palette.quiet)
                    .wrapping(Wrapping::WordOrGlyph),
                space::vertical()
            ]
            .into(),
            Err(why) => column![
                text(why.to_string())
                    .color(if why.quiet() {
                        palette.quiet
                    } else {
                        palette.fault
                    })
                    .wrapping(Wrapping::WordOrGlyph),
                space::vertical()
            ]
            .into(),
        };
        match guard {
            Some(guard) => column![guard, body].spacing(6).into(),
            None => body,
        }
    }

    /// Chooses the run that wrote this line of the program shown, and
    /// plays it to the step the line is of.
    pub(crate) fn program_line(&mut self, line: usize) {
        let planned = self.part().filter(|_| self.unplanned.is_none());
        let hit = planned.and_then(|part| {
            let program = self.shown_program()?;
            let (run, step) = match program.step_at(line) {
                Some((run, step)) => (run, Some(step)),
                None => (program.run_at(line)?, None),
            };
            let statement = outline::nth(&part.outline, Line::Run, run)?;
            Some((statement, step))
        });
        if let Some((statement, step)) = hit {
            if self.chosen != Some(statement) {
                self.choose(statement);
            }
            if let Some(step) = step {
                self.play(play::Act::To(step));
                self.last_program_line = Some(line);
            }
        }
    }

    /// Writes the program of each setup to a file, or first asks whether to when checking
    /// has not finished or found anything.
    pub(crate) fn save_program(&mut self) {
        if self.stale(Kind::Program).is_some()
            || self.filing.is_some()
            || self.part().is_none_or(|part| part.program.is_err())
        {
            return;
        }
        match self.save_warning() {
            Some(warning) => self.save_guard = Some(warning),
            None => self.save_program_now(),
        }
    }
}
