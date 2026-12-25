//! What a window on no project says in the middle of its 3D view: that a
//! STEP file or a project's may be dropped on it, what is pressed to
//! open one or import one, and the projects last opened, each a row
//! with its name, its folder and how long ago it was opened, pressed to
//! open it.
//!
//! The rows are what the window remembers (`remembered.rs`), so a window
//! opened fresh has none.

use std::path::{Path, PathBuf};

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, opaque, row, space, text};
use iced::{Center, Element, Fill};

use crate::palette::Palette;
use crate::{file, remembered, report, Message, Window, STATUS, STRONG, WORDS};

/// What the window says may be dropped on it.
pub const DROP: &str = "drop a STEP or .part file here";

/// What it says while a file is held over it.
pub const LET_GO: &str = "let go to open it";

/// What stands over the projects last opened.
pub const RECENT: &str = "recent";

/// The size of the words that invite, and of what is pressed under them.
const LARGE: f32 = 18.0;

/// How wide the invitation stands at most.
const WIDE: f32 = 460.0;

/// How many letters of a folder a row says at most: the last of them,
/// which tell one folder from another.
const FOLDER: usize = 52;

/// A folder as a row says it: whole, or its end after a mark that the
/// rest is left out.
fn shortened(folder: String) -> String {
    let letters = folder.chars().count();
    if letters <= FOLDER {
        return folder;
    }
    let end: String = folder.chars().skip(letters - (FOLDER - 1)).collect();
    format!("\u{2026}{end}")
}

/// One of the projects last opened, as its row says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The file, which pressing the row opens.
    pub path: PathBuf,
    /// The file's name.
    pub name: String,
    /// The folder it is in.
    pub folder: String,
    /// How long ago it was last opened, when that is known.
    pub when: Option<String>,
}

/// The rows of the projects last opened, the latest first, at `now` in
/// seconds since the first of 1970.
pub fn rows(recent: &[PathBuf], last_opened: &[(PathBuf, u64)], now: u64) -> Vec<Row> {
    let said = |path: Option<&Path>| path.map_or(String::new(), |p| p.display().to_string());
    let row = |path: &PathBuf| Row {
        path: path.clone(),
        name: said(path.file_name().map(Path::new)),
        folder: shortened(said(path.parent())),
        when: last_opened
            .iter()
            .find(|(other, _)| other == path)
            .map(|(_, then)| remembered::ago(now, *then)),
    };
    recent.iter().map(row).collect()
}

impl Window {
    /// What a window on no project says in the middle of its 3D view.
    pub(crate) fn invite(&self) -> Element<'_, Message> {
        let palette = self.palette;
        // Nothing more is asked for while something is.
        let free = self.filing.is_none();
        let primary = |word: &'static str, want: file::Want| {
            button(text(word).size(LARGE).wrapping(Wrapping::None))
                .on_press_maybe(free.then_some(Message::File(want)))
                .padding([6, 18])
                .style(move |_, status| palette.primary(free, status))
        };
        let secondary = |word: &'static str, want: file::Want| {
            button(text(word).size(LARGE).wrapping(Wrapping::None))
                .on_press_maybe(free.then_some(Message::File(want)))
                .padding([6, 18])
                .style(move |_, status| palette.small(free, status))
        };
        let says = if self.hovering { LET_GO } else { DROP };
        let mut all = column![
            text(says).size(LARGE).font(STRONG).wrapping(Wrapping::None),
            row![
                primary("open\u{2026}", file::Want::Open),
                secondary("import STEP\u{2026}", file::Want::Model),
            ]
            .spacing(10),
        ]
        .spacing(14)
        .align_x(Center);
        let rows = rows(&self.recent, &self.last_opened, remembered::now());
        if !rows.is_empty() {
            let mut list = column![report::heading(RECENT, palette)].spacing(4);
            for row in rows {
                list = list.push(recent(row, free, palette));
            }
            all = all.push(list.width(Fill));
        }
        let lit = self.hovering;
        let card = container(all)
            .padding([18, 22])
            .max_width(WIDE)
            .style(move |_| palette.invite(lit));
        container(opaque(card)).center(Fill).padding(12).into()
    }
}

/// The row of one of the projects last opened.
fn recent<'a>(row: Row, free: bool, palette: Palette) -> Element<'a, Message> {
    let quiet = |said: String| {
        text(said)
            .size(STATUS)
            .color(palette.quiet)
            .wrapping(Wrapping::None)
    };
    let named = column![
        text(row.name)
            .size(WORDS)
            .font(STRONG)
            .wrapping(Wrapping::None),
        quiet(row.folder),
    ]
    .spacing(1)
    .clip(true)
    .width(Fill);
    let mut said = iced::widget::row![named].spacing(10).align_y(Center);
    if let Some(when) = row.when {
        said = said.push(space::horizontal().width(0)).push(quiet(when));
    }
    button(said)
        .on_press_maybe(free.then_some(Message::File(file::Want::Recent(row.path))))
        .padding([4, 9])
        .width(Fill)
        .style(move |_, status| palette.small(free, status))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_project_last_opened_is_a_row_with_its_name_its_folder_and_how_long_ago() {
        let (a, b) = (
            PathBuf::from("/work/a.part"),
            PathBuf::from("/my parts/b.part"),
        );
        let recent = [b.clone(), a.clone()];
        let now = 1_000_000;
        let rows = rows(&recent, &[(a.clone(), now - 3 * 86_400)], now);
        // They stand in the order they were last opened in.
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].path.clone(), rows[0].name.as_str()), (b, "b.part"));
        assert_eq!(Path::new(&rows[0].folder), Path::new("/my parts"));
        // When one was opened is said only where it is known.
        assert_eq!(rows[0].when, None);
        assert_eq!(rows[1].name, "a.part");
        assert_eq!(rows[1].when.as_deref(), Some("3 days ago"));
        assert!(super::rows(&[], &[(a, now)], now).is_empty());
        // A long folder is said by its end.
        let deep = PathBuf::from(format!("/{}/near/c.part", "far/".repeat(40)));
        let rows = super::rows(&[deep], &[], now);
        assert_eq!(rows[0].folder.chars().count(), FOLDER);
        assert!(rows[0].folder.starts_with('\u{2026}'));
        assert!(Path::new(&rows[0].folder).ends_with("near"));
    }
}
