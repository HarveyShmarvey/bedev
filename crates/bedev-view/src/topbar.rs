//! The slim bar along the window's top: the project's name, what opens
//! files, undo and redo, the pane toggles, the verification badge and
//! the caption buttons.

use std::path::Path;

use crate::hint::{hinted, Side};
use crate::kit::small;
use crate::words;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, responsive, row, space, stack, text, tooltip};
use iced::{Center, Element, Fill, Font};

use bedev_project::Line;

use crate::kit::{dot, STATUS};
use crate::outline;
use crate::panes::{self, Kind};
use crate::program::Program;
use crate::report::Tally;
use crate::{chrome, edit, Message, Window};

impl Window {
    /// Concise verification summary for the top-bar badge: `(label, faulted, clean)`.
    pub(crate) fn verify_badge(&self) -> Option<(String, bool, bool)> {
        let part = self.part()?;
        if self.project.fault.is_some() {
            return Some((words::topbar::FAULT.to_string(), true, false));
        }
        if let Some((done, of)) = self.project.planning {
            return Some((words::topbar::planning(&done, &of), false, false));
        }
        // A project with no runs yet has nothing wrong with it, and is
        // said to be where it is.
        if let Some(said) = unbegun(self.entries()) {
            return Some((said, false, false));
        }
        if part.bare {
            return Some((words::topbar::UNPLANNED.to_string(), false, false));
        }
        let checking = || Some((words::topbar::CHECKING.to_string(), false, false));
        let Some(checked) = self.checked() else {
            return checking();
        };
        let found = match checked.tally() {
            Tally::Failed => return Some((words::topbar::CHECK_FAILED.to_string(), true, false)),
            Tally::Running => return checking(),
            Tally::Done(found) => found,
        };
        if found.clean() {
            // A program warned of aloud, or one whose turns are not
            // judged, is not said to be clean.
            let warned = part.program.as_ref().ok().and_then(Program::unclean);
            return Some(match warned {
                Some(loud) => (words::topbar::DIRTY.to_string(), loud, false),
                None => (words::topbar::CLEAN.to_string(), false, true),
            });
        }
        Some((
            found.phrases(words::topbar::LEFTOVER).join(" \u{b7} "),
            true,
            false,
        ))
    }

    /// How finely the check the badge speaks of looked. Nothing where the
    /// badge says nothing checking found.
    pub(crate) fn how_fine(&self) -> Option<String> {
        let (said, _, clean) = self.verify_badge()?;
        let checked = self.checked()?;
        let done = clean || said == words::topbar::DIRTY;
        let found = matches!(checked.tally(), Tally::Done(found) if done || !found.clean());
        checked.how_fine().filter(|_| found)
    }

    /// The slim bar along the window's top: app logo menu button (or inline
    /// File/Edit/View menu bar), project file crumb, undo/redo, pane toggles,
    /// verification badge, and (on Windows) flush full-height caption buttons.
    /// Progressively trims lower-priority items when the window narrows so the
    /// menu, file crumb, and caption buttons never clip.
    pub(crate) fn topbar(&self) -> Element<'_, Message> {
        let palette = self.looking.palette;
        let custom = self.frame.custom_chrome;
        let bar = responsive(move |size| self.topbar_within(size.width));
        container(bar)
            .padding(if custom {
                iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 0.0,
                    left: 6.0,
                }
            } else {
                iced::Padding {
                    top: 0.0,
                    right: 8.0,
                    bottom: 0.0,
                    left: 6.0,
                }
            })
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
        let palette = self.looking.palette;
        let has_project = self.part().is_some();
        let fit = TopbarFit::for_width(
            width,
            self.frame.custom_chrome,
            has_project,
            self.looking.look.menu_bar,
        );
        let sep =
            || container(space::vertical().width(1).height(14)).style(move |_| palette.rule());
        let name = self
            .name()
            .unwrap_or_else(|| words::topbar::NO_PROJECT.to_string());
        let name_color = if has_project {
            palette.text
        } else {
            palette.quiet
        };
        let mut left = row![
            self.menu_triggers(),
            sep(),
            container(small(name).font(Font::MONOSPACE).color(name_color))
                .id(chrome::title_id())
                .padding([3, 4]),
        ]
        .spacing(6)
        .align_y(Center);
        if self.project.fault.is_some() {
            left = left.push(dot(palette.fault, true, palette));
        }
        if has_project && fit.history {
            let can_undo = self.project.edits.can_undo();
            let can_redo = self.project.edits.can_redo();
            let undo = button(
                text(words::topbar::UNDO)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::Edit(edit::Act::Undo))
            .padding([2, 7])
            .style(move |_, status| palette.small(can_undo, status));
            let redo = button(
                text(words::topbar::REDO)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::Edit(edit::Act::Redo))
            .padding([2, 7])
            .style(move |_, status| palette.small(can_redo, status));
            let history = row![
                sep(),
                hinted(undo, words::hint::UNDO, Side::Under, palette),
                hinted(redo, words::hint::REDO, Side::Under, palette),
            ]
            .spacing(4)
            .align_y(Center);
            left = left.push(history);
        }
        left = left.push(
            container(space::horizontal().height(TOPBAR_HEIGHT))
                .id(chrome::drag_id())
                .width(Fill),
        );

        let mut right = row![].spacing(6).align_y(Center);
        if fit.panes {
            let eff_hidden = self.effective_hidden();
            let kinds: &[Kind] = if has_project {
                &Kind::TOGGLEABLE
            } else {
                &[Kind::Outline, Kind::Look]
            };
            let mut toggles = row![].spacing(3).align_y(Center);
            for &kind in kinds {
                let hidden = eff_hidden.is(kind);
                let shown = !hidden && panes::is_shown(&self.looking.panes, kind);
                let toggle = button(text(kind.word()).size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::TogglePane(kind))
                    .padding([2, 7])
                    .style(move |_, status| {
                        if shown {
                            palette.switch(true, status)
                        } else {
                            palette.small(!hidden, status)
                        }
                    });
                toggles = toggles.push(hinted(toggle, words::hint::PANE, Side::Under, palette));
            }
            // The timeline is opened and closed beside the panes.
            if has_project {
                let open = self.timeline_open();
                let toggle = button(
                    text(words::timeline::WORD)
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                )
                .on_press(Message::Timeline(crate::timeline::Act::Toggle))
                .padding([2, 7])
                .style(move |_, status| palette.switch(open, status));
                toggles = toggles.push(hinted(toggle, words::hint::TIMELINE, Side::Under, palette));
            }
            right = right.push(toggles);
        }
        if fit.badge {
            if let Some((badge, faulted, clean)) = self.verify_badge() {
                if fit.panes {
                    right = right.push(sep());
                }
                let label = text(badge)
                    .size(STATUS)
                    .color(if faulted {
                        palette.fault
                    } else if clean {
                        palette.ok
                    } else {
                        palette.quiet
                    })
                    .wrapping(Wrapping::None);
                let badge = button(label)
                    .on_press(Message::Front(Kind::Report))
                    .padding([2, 8])
                    .style(move |_, status| {
                        if clean {
                            palette.status_ok(status)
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
            .spacing(6)
            .height(Fill)
            .align_y(Center)
            .into()
    }

    /// Flush full-height geometric minimize, maximize/restore, and close
    /// buttons for custom borderless chrome on Windows.
    pub(crate) fn caption_buttons(&self) -> Element<'_, Message> {
        let palette = self.looking.palette;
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
            .width(CAPTION_WIDTH)
            .height(TOPBAR_HEIGHT)
            .padding(0)
            .style(move |_, status| palette.caption(false, false, status));
        let max_btn = container(
            button(container(max_icon).center(Fill))
                .on_press(Message::Chrome(chrome::Act::Maximize))
                .width(CAPTION_WIDTH)
                .height(TOPBAR_HEIGHT)
                .padding(0)
                .style(move |_, status| palette.caption(false, max_hovered, status)),
        )
        .id(chrome::max_id());
        let close_btn = button(
            container(text(words::topbar::CLOSE).size(16).wrapping(Wrapping::None)).center(Fill),
        )
        .on_press(Message::Chrome(chrome::Act::Close))
        .width(CAPTION_WIDTH)
        .height(TOPBAR_HEIGHT)
        .padding(0)
        .style(move |_, status| palette.caption(true, false, status));
        row![min_btn, max_btn, close_btn]
            .spacing(0)
            .align_y(Center)
            .into()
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
        0 => words::topbar::NO_RUNS.to_string(),
        uncut => words::topbar::no_runs_uncut(&uncut, &(words::outline::UNCUT)),
    })
}

/// Height of the slim top bar in logical pixels.
pub(crate) const TOPBAR_HEIGHT: f32 = 32.0;

/// Width of one flush Windows 11 caption button in logical pixels.
const CAPTION_WIDTH: f32 = 44.0;

/// Which optional top-bar clusters fit at a given inner width while keeping
/// the menu trigger, file crumb, drag handle, and caption buttons unclipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TopbarFit {
    pub(crate) history: bool,
    pub(crate) panes: bool,
    pub(crate) badge: bool,
}

impl TopbarFit {
    pub(crate) fn for_width(
        width: f32,
        custom_chrome: bool,
        has_project: bool,
        menu_bar: bool,
    ) -> Self {
        let chrome_w = if custom_chrome {
            3.0 * CAPTION_WIDTH
        } else {
            0.0
        };
        let menu_w = if menu_bar { 116.0 } else { 0.0 };
        let avail = width - chrome_w - menu_w;
        if !has_project {
            return Self {
                history: false,
                panes: avail >= 320.0,
                badge: false,
            };
        }
        Self {
            history: avail >= 760.0,
            panes: avail >= 620.0,
            badge: avail >= 280.0,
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
