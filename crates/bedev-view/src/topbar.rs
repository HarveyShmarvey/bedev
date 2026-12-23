//! The slim bar along the window's top: the project's name, what opens
//! files, undo and redo, the pane toggles, the verification badge and
//! the caption buttons.

use std::path::{Path, PathBuf};

use crate::hint::{self, hinted, Side};
use iced::widget::text::Wrapping;
use iced::widget::{button, container, responsive, row, space, stack, text, tooltip};
use iced::{Center, Element, Fill, Font};

use bedev_project::Line;

use crate::outline;
use crate::panes::{self, Kind};
use crate::report::Tally;
use crate::{chrome, dot, edit, file, Message, Window, STATUS};

impl Window {
    /// Concise verification summary for the top-bar badge: `(label, faulted, clean)`.
    pub(crate) fn verify_badge(&self) -> Option<(String, bool, bool)> {
        let part = self.part()?;
        if self.fault.is_some() {
            return Some(("fault".to_string(), true, false));
        }
        if let Some((done, of)) = self.planning {
            return Some((format!("planning {done}/{of}"), false, false));
        }
        // A project with no runs yet has nothing wrong with it, and is
        // said to be where it is.
        if let Some(said) = unbegun(self.entries()) {
            return Some((said, false, false));
        }
        if part.bare {
            return Some(("unplanned".to_string(), false, false));
        }
        let checking = || Some(("checking\u{2026}".to_string(), false, false));
        let Some(checked) = self.checked() else {
            return checking();
        };
        let found = match checked.tally() {
            Tally::Failed => return Some(("check failed".to_string(), true, false)),
            Tally::Running => return checking(),
            Tally::Done(found) => found,
        };
        if found.clean() {
            return Some(("clean".to_string(), false, true));
        }
        Some((found.phrases("leftover").join(" \u{b7} "), true, false))
    }

    /// How finely the check the badge speaks of looked. Nothing where the
    /// badge says nothing checking found.
    pub(crate) fn how_fine(&self) -> Option<String> {
        let (_, _, clean) = self.verify_badge()?;
        let checked = self.checked()?;
        let found = matches!(checked.tally(), Tally::Done(found) if clean || !found.clean());
        checked.how_fine().filter(|_| found)
    }

    /// The slim bar along the window's top: project file crumb, file actions,
    /// disambiguated recent projects, undo/redo, pane toggles, verification
    /// badge, and (on Windows) custom caption buttons. Progressively trims
    /// lower-priority items when the window narrows so caption buttons never
    /// clip.
    pub(crate) fn topbar(&self) -> Element<'_, Message> {
        let palette = self.palette;
        let custom = self.frame.custom_chrome;
        let bar = responsive(move |size| self.topbar_within(size.width));
        container(bar)
            .padding(if custom { [0, 8] } else { [0, 10] })
            .width(Fill)
            .height(TOPBAR_HEIGHT)
            .clip(true)
            .style(move |_| {
                if custom {
                    palette.chrome_bar()
                } else {
                    palette.status()
                }
            })
            .into()
    }

    /// Contents of [`Window::topbar`] laid out for an inner width of `width`
    /// logical pixels.
    pub(crate) fn topbar_within(&self, width: f32) -> Element<'_, Message> {
        let palette = self.palette;
        let has_project = self.part().is_some();
        let fit = TopbarFit::for_width(width, self.frame.custom_chrome, has_project);
        let small = |said: String| text(said).size(STATUS).wrapping(Wrapping::None);
        let name = self.name().unwrap_or_else(|| "no project".to_string());
        let name_color = if has_project {
            palette.text
        } else {
            palette.quiet
        };
        let mut left = row![
            container(small(name).font(Font::MONOSPACE).color(name_color))
                .id(chrome::title_id())
                .padding([3, 4])
        ]
        .spacing(10)
        .align_y(Center);
        if self.fault.is_some() {
            left = left.push(dot(palette.fault, true, palette));
        }
        if fit.file_actions || fit.recents > 0 {
            left = left.push(self.files(fit.file_actions, fit.recents));
        }
        if has_project && fit.history {
            let can_undo = self.edits.can_undo();
            let can_redo = self.edits.can_redo();
            let undo = button(text("undo").size(STATUS).wrapping(Wrapping::None))
                .on_press(Message::Edit(edit::Act::Undo))
                .padding([1, 7])
                .style(move |_, status| palette.small(can_undo, status));
            let redo = button(text("redo").size(STATUS).wrapping(Wrapping::None))
                .on_press(Message::Edit(edit::Act::Redo))
                .padding([1, 7])
                .style(move |_, status| palette.small(can_redo, status));
            let history = row![
                hinted(undo, hint::UNDO, Side::Under, palette),
                hinted(redo, hint::REDO, Side::Under, palette),
            ]
            .spacing(4)
            .align_y(Center);
            left = left.push(history);
        }
        left = left.push(
            container(space::horizontal().height(24))
                .id(chrome::drag_id())
                .width(Fill),
        );

        let mut right = row![].spacing(8).align_y(Center);
        if fit.panes {
            let eff_hidden = self.effective_hidden();
            let kinds: &[Kind] = if has_project {
                &Kind::TOGGLEABLE
            } else {
                &[Kind::Outline, Kind::Look]
            };
            let mut toggles = row![].spacing(4).align_y(Center);
            for &kind in kinds {
                let hidden = eff_hidden.is(kind);
                let shown = !hidden && panes::is_shown(&self.panes, kind);
                let toggle = button(text(kind.word()).size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::TogglePane(kind))
                    .padding([1, 7])
                    .style(move |_, status| {
                        if shown {
                            palette.switch(true, status)
                        } else {
                            palette.small(!hidden, status)
                        }
                    });
                toggles = toggles.push(hinted(toggle, hint::PANE, Side::Under, palette));
            }
            // The timeline is opened and closed beside the panes.
            if has_project {
                let open = self.timeline_open();
                let toggle = button(
                    text(crate::timeline::WORD)
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                )
                .on_press(Message::Timeline(crate::timeline::Act::Toggle))
                .padding([1, 7])
                .style(move |_, status| palette.switch(open, status));
                toggles = toggles.push(hinted(toggle, hint::TIMELINE, Side::Under, palette));
            }
            // And so is how the frames come, in the strip along the
            // window's bottom.
            let frames = !self.frames_hidden;
            let toggle = button(
                text(crate::remembered::FRAMES)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::ToggleFrames)
            .padding([1, 7])
            .style(move |_, status| palette.switch(frames, status));
            toggles = toggles.push(hinted(toggle, hint::FRAMES, Side::Under, palette));
            right = right.push(toggles);
        }
        if fit.badge {
            if let Some((badge, faulted, clean)) = self.verify_badge() {
                let label = text(badge)
                    .size(STATUS)
                    .color(if faulted {
                        palette.fault
                    } else if clean {
                        palette.accent
                    } else {
                        palette.quiet
                    })
                    .wrapping(Wrapping::None);
                let badge = button(label)
                    .on_press(Message::Front(Kind::Report))
                    .padding([1, 8])
                    .style(move |_, status| {
                        if clean {
                            palette.switch(true, status)
                        } else {
                            palette.small(true, status)
                        }
                    });
                // Under the pointer it says how finely the check looked.
                right = right.push(match self.how_fine() {
                    Some(looked) => Element::from(
                        tooltip(
                            badge,
                            container(text(looked).size(STATUS).wrapping(Wrapping::None))
                                .padding([3, 8])
                                .style(move |_| palette.tooltip()),
                            tooltip::Position::Bottom,
                        )
                        .gap(4),
                    ),
                    None => badge.into(),
                });
            }
        }
        if self.frame.custom_chrome {
            right = right.push(self.caption_buttons());
        }
        // Left cluster clips inside `Fill` so long filenames never push the
        // right controls or caption buttons off-screen.
        row![container(left).width(Fill).clip(true), right]
            .spacing(8)
            .height(Fill)
            .align_y(Center)
            .into()
    }

    /// Geometric minimize, maximize/restore, and close buttons for custom
    /// borderless chrome on Windows.
    pub(crate) fn caption_buttons(&self) -> Element<'_, Message> {
        let palette = self.palette;
        let line_color = iced::Color {
            a: 0.85,
            ..palette.text
        };
        let min_icon =
            container(space::horizontal().width(10).height(1)).style(move |_| container::Style {
                background: Some(line_color.into()),
                ..container::Style::default()
            });
        let max_icon: Element<'_, Message> = if self.frame.maximized {
            let back = container(space::horizontal().width(7).height(7)).style(move |_| {
                container::Style {
                    border: iced::border::rounded(1).color(line_color).width(1),
                    ..container::Style::default()
                }
            });
            let front = container(space::horizontal().width(7).height(7)).style(move |_| {
                container::Style {
                    background: Some(
                        iced::Color {
                            a: 1.0,
                            ..palette.pane
                        }
                        .into(),
                    ),
                    border: iced::border::rounded(1).color(line_color).width(1),
                    ..container::Style::default()
                }
            });
            stack![
                container(back).padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 2.0,
                    left: 2.0,
                }),
                container(front).padding(iced::Padding {
                    top: 2.0,
                    right: 2.0,
                    bottom: 0.0,
                    left: 0.0,
                }),
            ]
            .into()
        } else {
            container(space::horizontal().width(9).height(9))
                .style(move |_| container::Style {
                    border: iced::border::rounded(1).color(line_color).width(1),
                    ..container::Style::default()
                })
                .into()
        };
        let max_hovered = self.frame.max_hovered;
        let min_btn = button(container(min_icon).center(Fill))
            .on_press(Message::Chrome(chrome::Act::Minimize))
            .width(34)
            .height(24)
            .padding(0)
            .style(move |_, status| palette.caption(false, false, status));
        let max_btn = container(
            button(container(max_icon).center(Fill))
                .on_press(Message::Chrome(chrome::Act::Maximize))
                .width(34)
                .height(24)
                .padding(0)
                .style(move |_, status| palette.caption(false, max_hovered, status)),
        )
        .id(chrome::max_id());
        let close_btn =
            button(container(text("\u{d7}").size(15).wrapping(Wrapping::None)).center(Fill))
                .on_press(Message::Chrome(chrome::Act::Close))
                .width(34)
                .height(24)
                .padding(0)
                .style(move |_, status| palette.caption(true, false, status));
        row![min_btn, max_btn, close_btn]
            .spacing(2)
            .align_y(Center)
            .into()
    }

    /// What is pressed to open a project, make one or import one, and up to
    /// `max_recents` of the projects last opened other than the one shown,
    /// disambiguating matching filenames by parent folder.
    pub(crate) fn files(&self, actions: bool, max_recents: usize) -> Element<'_, Message> {
        let palette = self.palette;
        // Nothing more is asked for while something is.
        let free = self.filing.is_none();
        let asks = |word: String, want: file::Want| {
            button(text(word).size(STATUS).wrapping(Wrapping::None))
                .on_press_maybe(free.then_some(Message::File(want)))
                .padding([1, 7])
                .style(move |_, status| palette.small(free, status))
        };
        let mut all = row![].spacing(4).align_y(Center);
        if actions {
            all = all
                .push(asks("open\u{2026}".to_string(), file::Want::Open))
                .push(asks("new\u{2026}".to_string(), file::Want::New))
                .push(asks("import STEP\u{2026}".to_string(), file::Want::Model));
        }
        if max_recents > 0 {
            let shown = self.part().map(|part| file::whole(Path::new(&part.name)));
            let others: Vec<&PathBuf> = self
                .recent
                .iter()
                .filter(|path| Some(*path) != shown.as_ref())
                .take(max_recents)
                .collect();
            let path_refs: Vec<&Path> = others.iter().map(|p| p.as_path()).collect();
            for (path, label) in others.into_iter().zip(recent_labels(&path_refs)) {
                all = all.push(asks(label, file::Want::Recent(path.clone())));
            }
        }
        all.into()
    }
}

/// What the top bar says of a project with no runs: that it has none,
/// and how many surfaces and holes are uncut. Nothing for a project with
/// a run.
pub(crate) fn unbegun(entries: &[outline::Entry]) -> Option<String> {
    if entries.iter().any(|e| e.placed.line == Line::Run) {
        return None;
    }
    let (cut, of) = outline::cut(entries);
    Some(match of - cut {
        0 => "0 runs".to_string(),
        uncut => format!("0 runs \u{b7} {uncut} {}", outline::UNCUT),
    })
}

/// Height of the slim top bar in logical pixels.
pub(crate) const TOPBAR_HEIGHT: f32 = 32.0;

/// The room the sheet's toggle takes among the panes' toggles.
const SHEET_TOGGLE: f32 = 46.0;

/// Which optional top-bar clusters fit at a given inner width while keeping
/// the file crumb, drag handle, and caption buttons unclipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TopbarFit {
    pub(crate) recents: usize,
    pub(crate) file_actions: bool,
    pub(crate) history: bool,
    pub(crate) panes: bool,
    pub(crate) badge: bool,
}

impl TopbarFit {
    pub(crate) fn for_width(width: f32, custom_chrome: bool, has_project: bool) -> Self {
        let avail = width - if custom_chrome { 116.0 } else { 0.0 };
        if !has_project {
            return Self {
                recents: if avail >= 760.0 {
                    RECENT_SHOWN
                } else if avail >= 600.0 {
                    1
                } else {
                    0
                },
                file_actions: avail >= 440.0,
                history: false,
                panes: avail >= 300.0,
                badge: false,
            };
        }
        Self {
            recents: if avail >= 1140.0 + SHEET_TOGGLE {
                RECENT_SHOWN
            } else if avail >= 980.0 + SHEET_TOGGLE {
                1
            } else {
                0
            },
            history: avail >= 860.0 + SHEET_TOGGLE,
            file_actions: avail >= 760.0 + SHEET_TOGGLE,
            panes: avail >= 560.0 + SHEET_TOGGLE,
            badge: avail >= 300.0,
        }
    }
}

/// Display labels for recent project paths: bare filename when unique among
/// the shown paths, or `parent/filename` when two share the same filename.
pub(crate) fn recent_labels(paths: &[&Path]) -> Vec<String> {
    let names: Vec<String> = paths
        .iter()
        .map(|p| {
            p.file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let name = &names[i];
            let dup = names
                .iter()
                .enumerate()
                .any(|(j, other)| i != j && other.eq_ignore_ascii_case(name));
            if dup {
                if let Some(parent) = p
                    .parent()
                    .and_then(|dir| dir.file_name())
                    .map(|s| s.to_string_lossy())
                {
                    return format!("{parent}/{name}");
                }
            }
            name.clone()
        })
        .collect()
}

/// How many of the projects last opened the strip at the window's foot
/// offers.
pub(crate) const RECENT_SHOWN: usize = 3;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts;
    use bedev_project::Project;

    #[test]
    fn a_project_with_no_runs_says_so_and_how_much_is_uncut() {
        let text = "units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=6)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck, 5 5, 55 5, 55 55, 5 55)
surface Top Region(loop=Rim)
surface Walls Extrude(loop=Rim, low=-5, high=0, side=outside)
";
        let told = |text: &str| {
            let project = Project::read(text).unwrap();
            let mut entries = outline::unplanned(&project);
            facts::tell(&mut entries, &project, None);
            entries
        };
        assert_eq!(
            unbegun(&told(text)).as_deref(),
            Some("0 runs \u{b7} 2 uncut")
        );
        let bare = "units mm\nstock Box(w=60, l=60, h=20, x=0, y=0, z=0)\n";
        assert_eq!(unbegun(&told(bare)).as_deref(), Some("0 runs"));
        let face = format!(
            "{text}run Face(setup=Top, tool=T1, on=Top, stepover=3, stepdown=1, feed=800, \
             plunge=300, lift=5, spindle=3000, coolant=on)\n"
        );
        assert_eq!(unbegun(&told(&face)), None);
    }
}
