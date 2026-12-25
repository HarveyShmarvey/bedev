//! The text, program and sheet panes: which of their lines are lit, and
//! writing the program and the sheets to files.

use std::path::PathBuf;

use bedev_project::Line;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, scrollable, space, text};
use iced::{Center, Element, Fill};

use crate::kit::{no_project, STATUS};
use crate::panes::Kind;
use crate::program::{SetupProgram, Voice};
use crate::report::{SetupSheet, Sheets, Tally};
use crate::watch::LoadError;
use crate::words;
use crate::{file, lines, outline, play, scrolled, Message, Window};

/// The most of the program pane's height that what its program is warned
/// of takes, in logical pixels.
const WARNED: f32 = 132.0;

impl Window {
    /// The lines of the text shown that are lit: the ones the chosen
    /// statement stands on, or in a text that does not read the line the
    /// fault is on.
    pub(crate) fn lit_text(&self) -> Option<(usize, usize)> {
        if self.project.faulty.is_some() {
            return match self.project.fault.as_deref() {
                Some(LoadError::Project(fault)) => Some((fault.line, fault.line)),
                _ => None,
            };
        }
        self.entry().map(|e| (e.placed.first, e.placed.last))
    }

    /// The run whose stage is shown, if a run's is.
    pub(crate) fn stage_run(&self) -> Option<usize> {
        let part = self.part()?;
        part.outline.iter().find_map(|e| {
            (e.stage == Some(self.looking.stage))
                .then(|| e.run())
                .flatten()
        })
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
        if self.project.unplanned.is_some() {
            return None;
        }
        let run = self.entry()?.run()?;
        let lines = self.shown_program()?.lines_of(run)?;
        Some((lines.first, lines.last))
    }

    /// The 1-based line of the program shown corresponding to the current
    /// playhead step on the active stage's run.
    pub(crate) fn active_program_line(&self) -> Option<usize> {
        if self.project.unplanned.is_some() {
            return None;
        }
        let head = self.looking.head.as_ref()?;
        let run = self.stage_run()?;
        let max_step = head.of.path.steps.len().checked_sub(1)?;
        let step = (head.at.floor() as usize).min(max_step);
        self.shown_program()?.lines_of(run)?.line_of(step)
    }

    /// Warning message when saving G-code should ask for confirmation first
    /// (checks still running, failed, or reported findings/touches/leftover).
    pub(crate) fn save_warning(&self) -> Option<String> {
        let Some(checked) = self.checked() else {
            return Some(words::listing::RUNNING.to_string());
        };
        let found = match checked.tally() {
            Tally::Failed => return Some(words::listing::CHECKING_FAILED.to_string()),
            Tally::Running => return Some(words::listing::RUNNING.to_string()),
            Tally::Done(found) => found,
        };
        if found.clean() {
            return None;
        }
        Some(
            found
                .phrases(words::listing::MATERIAL_LEFT_STANDING)
                .join(", "),
        )
    }

    /// Starts writing the program of each setup to disk when fresh.
    pub(crate) fn save_program_now(&mut self) {
        self.project.save_guard = None;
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
            return no_project(self.looking.palette);
        };
        let text = match (&self.project.faulty, &self.project.unplanned) {
            (Some(faulty), _) => faulty,
            (None, Some(unplanned)) => &unplanned.text,
            (None, None) => &part.text,
        };
        let listed = self.project.faulty.is_none();
        lines::view(
            scrolled(Kind::Text),
            text,
            self.lit_text(),
            None,
            lines::Syntax::Part,
            self.looking.palette,
            move |line| listed && outline::at_line(self.entries(), line).is_some(),
            Message::Line,
        )
    }

    /// The program pane: the program of the setup shown with G-code syntax
    /// coloring, the chosen run's lines lit, the active playhead step highlighted, and
    /// any save-guard warning when saving while checks are pending or faulted.
    pub(crate) fn program(&self) -> Element<'_, Message> {
        let Some(part) = self.part() else {
            return no_project(self.looking.palette);
        };
        let palette = self.looking.palette;
        let guard = self.project.save_guard.as_ref().map(|why| {
            let prompt = text(words::listing::save_g_code_anyway(&why))
                .size(STATUS)
                .wrapping(Wrapping::WordOrGlyph);
            let bar = row![
                prompt,
                space::horizontal(),
                button(
                    text(words::listing::SAVE_ANYWAY)
                        .size(STATUS)
                        .wrapping(Wrapping::None)
                )
                .on_press(Message::ConfirmSaveProgram)
                .padding([1, 8])
                .style(move |_, status| palette.small(true, status)),
                button(
                    text(words::listing::CANCEL)
                        .size(STATUS)
                        .wrapping(Wrapping::None)
                )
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
        // What the program shown is warned of stands over it, and is
        // not said of a text the program is not of.
        let fresh = self.project.unplanned.is_none();
        let warned = shown
            .ok()
            .flatten()
            .filter(|program| fresh && program.warned())
            .map(|program| self.warned(program));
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
            Err(crate::program::NoProgram::Unplanned) if self.project.planning.is_some() => {
                space::vertical().into()
            }
            // A project with no runs has nothing wrong with it yet.
            Err(crate::program::NoProgram::Written(_)) if part.runs == 0 => column![
                text(words::listing::NO_PROGRAM_YET_THE_PROJECT_HAS)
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
        if guard.is_none() && warned.is_none() {
            return body;
        }
        column![]
            .push(guard)
            .push(warned)
            .push(body)
            .spacing(6)
            .into()
    }

    /// What a program is warned of, in the core's words: each that names
    /// a run pressed to choose it, a turned part whose place is not said
    /// as a fault is, and what was not judged small and quiet. It takes
    /// no more of the pane than a few lines, and is scrolled past that.
    fn warned<'a>(&'a self, program: &'a SetupProgram) -> Element<'a, Message> {
        let palette = self.looking.palette;
        let mut rows = column![].spacing(2);
        // That it does not say what it was written from is said first.
        if !program.versions {
            let said = text(words::program::UNSAID)
                .color(palette.fault)
                .wrapping(Wrapping::WordOrGlyph);
            rows = rows.push(container(said).padding([2, 6]).width(Fill));
        }
        for warning in &program.warnings {
            let voice = crate::program::voice(warning);
            let said = text(warning.to_string())
                .color(match voice {
                    Voice::Loud => palette.fault,
                    Voice::Plain => palette.warns,
                    Voice::Quiet => palette.quiet,
                })
                .wrapping(Wrapping::WordOrGlyph);
            let said = match voice {
                Voice::Quiet => said.size(STATUS),
                Voice::Loud | Voice::Plain => said,
            };
            let row: Element<'_, Message> = match crate::program::run_line(warning) {
                Some(line) => button(said)
                    .on_press(Message::Line(line))
                    .padding([2, 6])
                    .width(Fill)
                    .style(move |_, status| palette.place(false, status))
                    .into(),
                None => container(said).padding([2, 6]).width(Fill).into(),
            };
            rows = rows.push(row);
        }
        container(
            scrollable(rows)
                .direction(scrollable::Direction::Vertical(outline::bar()))
                .style(move |_, status| palette.scroll(status)),
        )
        .max_height(WARNED)
        .width(Fill)
        .into()
    }

    /// Chooses the run that wrote this line of the program shown, and
    /// plays it to the step the line is of.
    pub(crate) fn program_line(&mut self, line: usize) {
        let planned = self.part().filter(|_| self.project.unplanned.is_none());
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
            if self.looking.chosen != Some(statement) {
                self.choose(statement);
            }
            if let Some(step) = step {
                self.play(play::Act::To(step));
                self.looking.last_program_line = Some(line);
            }
        }
    }

    /// The setups' sheets of the part shown, once checking has said all
    /// a sheet says, or why the core makes none.
    fn sheets(&self) -> Option<&Sheets> {
        // While the file has a fault what was made of the part shown
        // stays, as what the report says does.
        let stale = self.stale(Kind::Sheet).is_some();
        let checked = if stale { self.found() } else { self.checked() };
        checked?.sheets.as_deref()
    }

    /// The sheet the sheet pane shows: that of the setup whose program
    /// the program pane shows.
    pub(crate) fn shown_sheet(&self) -> Option<&SetupSheet> {
        let setup = self.shown_program()?.setup;
        let sheets = self.sheets()?.as_ref().ok()?;
        sheets.iter().find(|sheet| sheet.setup == setup)
    }

    /// Each setup's name and its sheet, to be written to files: nothing
    /// until they are made, or while they are not those of the text the
    /// file holds.
    pub(crate) fn sheets_to_write(&self) -> Option<Vec<(String, String)>> {
        if self.stale(Kind::Sheet).is_some() {
            return None;
        }
        let sheets = self.sheets()?.as_ref().ok()?;
        let text = |sheet: &SetupSheet| (sheet.name.clone(), sheet.text.text().to_string());
        Some(sheets.iter().map(text).collect())
    }

    /// Starts writing the sheet of each setup to a file.
    pub(crate) fn save_sheets(&mut self) {
        if self.project.filing.is_some() {
            return;
        }
        let project = self.part().map(|part| PathBuf::from(&part.name));
        if let (Some(project), Some(sheets)) = (project, self.sheets_to_write()) {
            self.update(Message::File(file::Want::Sheets { project, sheets }));
        }
    }

    /// The sheet pane: the sheet of the setup whose program is shown, as
    /// the core writes it, in the letters the program is in. Until
    /// checking has said all a sheet says, it says so; and a project
    /// with no program has no sheet, for the program's reason.
    pub(crate) fn sheet(&self) -> Element<'_, Message> {
        let Some(part) = self.part() else {
            return no_project(self.looking.palette);
        };
        let palette = self.looking.palette;
        let said = |said: String, quiet: bool| -> Element<'_, Message> {
            let colour = if quiet { palette.quiet } else { palette.fault };
            column![
                text(said).color(colour).wrapping(Wrapping::WordOrGlyph),
                space::vertical()
            ]
            .into()
        };
        match &part.program {
            Err(crate::program::NoProgram::Unplanned) if self.project.planning.is_some() => {
                return space::vertical().into();
            }
            Err(crate::program::NoProgram::Written(_)) if part.runs == 0 => {
                return said(words::listing::NO_SHEET_YET.to_string(), true);
            }
            Err(why) => return said(why.to_string(), why.quiet()),
            Ok(_) => {}
        }
        if self.project.unplanned.is_some() {
            return space::vertical().into();
        }
        match (self.sheets(), self.shown_sheet()) {
            (_, Some(sheet)) => lines::view(
                scrolled(Kind::Sheet),
                &sheet.text,
                None,
                None,
                lines::Syntax::Sheet,
                palette,
                |_| false,
                Message::Line,
            ),
            (Some(Err(why)), _) => said(why.to_string(), false),
            // Why checking stopped is said in the report.
            _ if self
                .checked()
                .is_some_and(|checked| checked.failed.is_some()) =>
            {
                said(words::listing::sheet_waits_checking_failed(), false)
            }
            _ => said(words::listing::sheet_waits(&words::report::CHECKING), true),
        }
    }

    /// Writes the program of each setup to a file, or first asks whether to when checking
    /// has not finished or found anything.
    pub(crate) fn save_program(&mut self) {
        if self.stale(Kind::Program).is_some()
            || self.project.filing.is_some()
            || self.part().is_none_or(|part| part.program.is_err())
        {
            return;
        }
        match self.save_warning() {
            Some(warning) => self.project.save_guard = Some(warning),
            None => self.save_program_now(),
        }
    }
}
