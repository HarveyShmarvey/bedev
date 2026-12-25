//! The IDE-style application menu: tucked behind a placeholder logo menu
//! button by default, or expanded into a classic inline `File  Edit  View`
//! menu bar in the top strip.

use std::path::{Path, PathBuf};

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, mouse_area, opaque, row, space, text};
use iced::{Center, Element, Fill, Font, Padding};

use crate::edit;
use crate::file;
use crate::hint::{hinted, Side};
use crate::kit::{STATUS, STRONG};
use crate::look;
use crate::panes::{self, Kind};
use crate::proposing;
use crate::topbar::{recent_labels, TOPBAR_HEIGHT};
use crate::views;
use crate::words;
use crate::{adding, Message, Window};

/// Top-level sections of the application menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    File,
    Edit,
    View,
}

impl Section {
    pub const ALL: [Section; 3] = [Section::File, Section::Edit, Section::View];

    pub fn word(self) -> &'static str {
        match self {
            Section::File => words::menu::FILE,
            Section::Edit => words::menu::EDIT,
            Section::View => words::menu::VIEW,
        }
    }

    /// Left offset in logical pixels when opened from the inline menu bar.
    fn bar_offset(self) -> f32 {
        match self {
            Section::File => 38.0,
            Section::Edit => 76.0,
            Section::View => 116.0,
        }
    }
}

/// Which dropdown menu is currently open, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    /// Unified flyout opened from the app logo menu button.
    Main(Section),
    /// Single-section dropdown opened from the inline menu bar.
    Bar(Section),
}

/// Menu interaction messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// Toggle the unified logo menu flyout.
    ToggleMain,
    /// Toggle one inline menu-bar dropdown.
    ToggleBar(Section),
    /// Switch active section while hovering an inline menu-bar item if one is
    /// already open.
    HoverBar(Section),
    /// Switch active section inside the unified flyout.
    Select(Section),
    /// Dismiss any open menu.
    Close,
    /// Restore the default pane arrangement and unhide all panes.
    ResetLayout,
}

/// Width of the left category rail in the unified logo menu flyout.
const RAIL_WIDTH: f32 = 112.0;

/// Width of the action column inside a menu dropdown.
const MENU_WIDTH: f32 = 236.0;

/// Geometric placeholder mark for the future application logo.
/// Styled from the active palette so it stays crisp across all themes and DPIs.
pub fn logo<'a>(palette: crate::palette::Palette) -> Element<'a, Message> {
    let top_bar =
        container(space::horizontal().width(10).height(2)).style(move |_| container::Style {
            background: Some(palette.accent.into()),
            ..container::Style::default()
        });
    let mid_bar =
        container(space::horizontal().width(7).height(2)).style(move |_| container::Style {
            background: Some(palette.text.into()),
            ..container::Style::default()
        });
    let bot_bar =
        container(space::horizontal().width(10).height(2)).style(move |_| container::Style {
            background: Some(palette.text.into()),
            ..container::Style::default()
        });
    container(column![top_bar, mid_bar, bot_bar].spacing(2))
        .padding([3, 3])
        .style(move |_| container::Style {
            background: Some(palette.surface.into()),
            border: iced::border::rounded(crate::palette::SMALL)
                .color(palette.edge)
                .width(1),
            ..container::Style::default()
        })
        .into()
}

fn rule<'a>(palette: crate::palette::Palette) -> Element<'a, Message> {
    container(
        container(space::horizontal().height(1))
            .width(Fill)
            .style(move |_| palette.rule()),
    )
    .width(Fill)
    .padding([3, 4])
    .into()
}

fn menu_item<'a>(
    label: impl Into<String>,
    shortcut: &'a str,
    action: Option<Message>,
    palette: crate::palette::Palette,
) -> Element<'a, Message> {
    let enabled = action.is_some();
    let label = label.into();
    let mut body = row![text(label).size(STATUS).wrapping(Wrapping::None)]
        .spacing(12)
        .align_y(Center)
        .width(Fill);
    body = body.push(space::horizontal());
    if !shortcut.is_empty() {
        body = body.push(
            text(shortcut)
                .size(STATUS)
                .font(Font::MONOSPACE)
                .color(palette.quiet)
                .wrapping(Wrapping::None),
        );
    }
    button(body)
        .on_press_maybe(action.map(|m| Message::MenuRun(Box::new(m))))
        .padding([4, 8])
        .width(Fill)
        .style(move |_, status| palette.menu_item(enabled, status))
        .into()
}

fn check_item<'a>(
    label: &'a str,
    checked: bool,
    shortcut: &'a str,
    action: Message,
    palette: crate::palette::Palette,
) -> Element<'a, Message> {
    let mark = if checked { "\u{2713}" } else { " " };
    let mut body = row![
        text(mark)
            .size(STATUS)
            .font(Font::MONOSPACE)
            .color(if checked {
                palette.accent
            } else {
                palette.quiet
            })
            .width(14)
            .wrapping(Wrapping::None),
        text(label).size(STATUS).wrapping(Wrapping::None),
    ]
    .spacing(4)
    .align_y(Center)
    .width(Fill);
    body = body.push(space::horizontal());
    if !shortcut.is_empty() {
        body = body.push(
            text(shortcut)
                .size(STATUS)
                .font(Font::MONOSPACE)
                .color(palette.quiet)
                .wrapping(Wrapping::None),
        );
    }
    button(body)
        .on_press(Message::MenuRun(Box::new(action)))
        .padding([4, 8])
        .width(Fill)
        .style(move |_, status| palette.menu_item(true, status))
        .into()
}

fn section_heading<'a>(word: &'a str, palette: crate::palette::Palette) -> Element<'a, Message> {
    container(
        text(word.to_uppercase())
            .size(STATUS)
            .color(palette.quiet)
            .wrapping(Wrapping::None),
    )
    .padding([3, 8])
    .into()
}

impl Window {
    /// Updates menu open/close state or runs layout reset.
    pub(crate) fn menu_act(&mut self, act: Act) {
        match act {
            Act::ToggleMain => {
                self.looking.menu = match self.looking.menu {
                    Some(Open::Main(_)) => None,
                    _ => Some(Open::Main(Section::File)),
                };
            }
            Act::ToggleBar(section) => {
                self.looking.menu = match self.looking.menu {
                    Some(Open::Bar(open)) if open == section => None,
                    _ => Some(Open::Bar(section)),
                };
            }
            Act::HoverBar(section) => {
                if matches!(self.looking.menu, Some(Open::Bar(_))) {
                    self.looking.menu = Some(Open::Bar(section));
                }
            }
            Act::Select(section) => {
                self.looking.menu = Some(Open::Main(section));
            }
            Act::Close => self.looking.menu = None,
            Act::ResetLayout => {
                self.looking.menu = None;
                self.reset_layout();
            }
        }
    }

    /// Restores the default pane arrangement and unhides all panes.
    pub(crate) fn reset_layout(&mut self) {
        let project = self.part().is_some();
        self.looking.layout = panes::Arrangement::first(project);
        self.looking.hidden = panes::Hidden::default();
        self.looking.properties_auto_hidden =
            project && self.looking.auto_properties && self.looking.chosen.is_none();
        self.looking.timeline_closed = false;
        self.rebuild_panes();
        self.looking.unrevealed = Kind::LIT.to_vec();
        self.looking.changed = true;
        self.show_toast(words::menu::LAYOUT_RESET);
    }

    /// Leftmost top-bar menu controls: either the placeholder app logo button
    /// (IDE mode) or the logo plus inline `File  Edit  View` triggers.
    pub(crate) fn menu_triggers(&self) -> Element<'_, Message> {
        let palette = self.looking.palette;
        let main_open = matches!(self.looking.menu, Some(Open::Main(_)));
        if !self.looking.look.menu_bar {
            let content = row![
                logo(palette),
                text(words::menu::OPEN_MARK)
                    .size(STATUS)
                    .color(if main_open {
                        palette.text
                    } else {
                        palette.quiet
                    })
                    .wrapping(Wrapping::None),
            ]
            .spacing(4)
            .align_y(Center);
            let trigger = button(content)
                .on_press(Message::Menu(Act::ToggleMain))
                .padding([2, 6])
                .style(move |_, status| palette.menu_trigger(main_open, status));
            return hinted(trigger, words::hint::MENU, Side::Under, palette);
        }

        let mut bar = row![].spacing(2).align_y(Center);
        let logo_btn = button(logo(palette))
            .on_press(Message::Menu(Act::ToggleMain))
            .padding([2, 4])
            .style(move |_, status| palette.menu_trigger(main_open, status));
        bar = bar.push(hinted(logo_btn, words::hint::MENU, Side::Under, palette));
        for section in Section::ALL {
            let open = self.looking.menu == Some(Open::Bar(section));
            let trigger = button(text(section.word()).size(STATUS).wrapping(Wrapping::None))
                .on_press(Message::Menu(Act::ToggleBar(section)))
                .padding([2, 8])
                .style(move |_, status| palette.menu_trigger(open, status));
            bar = bar.push(mouse_area(trigger).on_enter(Message::Menu(Act::HoverBar(section))));
        }
        bar.into()
    }

    /// Actions inside one menu section (`File`, `Edit`, or `View`).
    fn section_items(&self, section: Section) -> Element<'_, Message> {
        let palette = self.looking.palette;
        let has_project = self.part().is_some();
        let free = self.project.filing.is_none();
        match section {
            Section::File => {
                let mut col = column![
                    menu_item(
                        words::menu::OPEN,
                        words::menu::CTRL_O,
                        free.then_some(Message::File(file::Want::Open)),
                        palette,
                    ),
                    menu_item(
                        words::menu::NEW,
                        words::menu::CTRL_N,
                        free.then_some(Message::File(file::Want::New)),
                        palette,
                    ),
                    menu_item(
                        words::menu::IMPORT_STEP,
                        "",
                        free.then_some(Message::File(file::Want::Model)),
                        palette,
                    ),
                ]
                .spacing(2);

                let can_save_program = self
                    .part()
                    .is_some_and(|p| p.program.is_ok() && self.stale(Kind::Program).is_none())
                    && free;
                let can_save_sheet = self.sheets_to_write().is_some() && free;
                col = col
                    .push(rule(palette))
                    .push(menu_item(
                        words::menu::SAVE_PROGRAM,
                        words::menu::CTRL_S,
                        can_save_program.then_some(Message::SaveProgram),
                        palette,
                    ))
                    .push(menu_item(
                        words::menu::SAVE_SHEET,
                        "",
                        can_save_sheet.then_some(Message::SaveSheet),
                        palette,
                    ));

                let shown = self.part().map(|part| file::whole(Path::new(&part.name)));
                let others: Vec<&PathBuf> = self
                    .looking
                    .recent
                    .iter()
                    .filter(|path| Some(*path) != shown.as_ref())
                    .take(5)
                    .collect();
                if !others.is_empty() {
                    col = col
                        .push(rule(palette))
                        .push(section_heading(words::menu::RECENT, palette));
                    let path_refs: Vec<&Path> = others.iter().map(|p| p.as_path()).collect();
                    for (path, label) in others.into_iter().zip(recent_labels(&path_refs)) {
                        col = col.push(menu_item(
                            label,
                            "",
                            free.then_some(Message::File(file::Want::Recent(path.clone()))),
                            palette,
                        ));
                    }
                }
                col.into()
            }
            Section::Edit => {
                let can_undo = has_project && self.project.edits.can_undo();
                let can_redo = has_project && self.project.edits.can_redo();
                let can_add = has_project && self.project.adding.is_none();
                let can_dup = has_project
                    && self
                        .entry()
                        .is_some_and(|e| e.placed.line == bedev_project::Line::Run);
                let can_remove = has_project && self.looking.chosen.is_some();
                column![
                    menu_item(
                        words::menu::UNDO,
                        words::menu::CTRL_Z,
                        can_undo.then_some(Message::Edit(edit::Act::Undo)),
                        palette,
                    ),
                    menu_item(
                        words::menu::REDO,
                        words::menu::CTRL_Y,
                        can_redo.then_some(Message::Edit(edit::Act::Redo)),
                        palette,
                    ),
                    rule(palette),
                    menu_item(
                        words::menu::ADD_STATEMENT,
                        words::menu::ADD_KEY,
                        can_add.then_some(Message::Add(adding::Act::Open)),
                        palette,
                    ),
                    menu_item(
                        words::menu::DUPLICATE_RUN,
                        words::menu::CTRL_D,
                        can_dup.then_some(Message::Edit(edit::Act::Duplicate)),
                        palette,
                    ),
                    menu_item(
                        words::menu::REMOVE_SELECTED,
                        words::menu::DEL,
                        can_remove.then_some(Message::Edit(edit::Act::Remove)),
                        palette,
                    ),
                    rule(palette),
                    menu_item(
                        words::menu::FILTER_OUTLINE,
                        words::menu::CTRL_F,
                        has_project.then_some(Message::FocusOutlineFilter),
                        palette,
                    ),
                    menu_item(
                        words::menu::PROPOSE_RUNS,
                        "",
                        has_project.then_some(Message::Propose(proposing::Act::Ask(
                            bedev_project::Scope::Project,
                        ))),
                        palette,
                    ),
                ]
                .spacing(2)
                .into()
            }
            Section::View => {
                let eff_hidden = self.effective_hidden();
                let kinds: &[Kind] = if has_project {
                    &Kind::TOGGLEABLE
                } else {
                    &[Kind::Outline, Kind::Look]
                };
                let next_theme = (self.looking.look.theme + 1) % crate::theme::THEMES.len();
                let theme_name = crate::theme::THEMES
                    .get(self.looking.look.theme)
                    .map_or(words::menu::THEME, |t| t.name);
                let mut surface_row = row![
                    text(words::menu::SURFACE)
                        .size(STATUS)
                        .color(palette.quiet)
                        .wrapping(Wrapping::None),
                    space::horizontal(),
                ]
                .spacing(4)
                .align_y(Center);
                for backdrop in look::Backdrop::ALL {
                    let on = self.looking.look.backdrop == backdrop;
                    surface_row = surface_row.push(
                        button(text(backdrop.word()).size(STATUS).wrapping(Wrapping::None))
                            .on_press(Message::Look(look::Act::Backdrop(backdrop)))
                            .padding([1, 6])
                            .style(move |_, status| palette.switch(on, status)),
                    );
                }
                let mut scale_row = row![
                    text(words::menu::SCALE)
                        .size(STATUS)
                        .color(palette.quiet)
                        .wrapping(Wrapping::None),
                    space::horizontal(),
                ]
                .spacing(3)
                .align_y(Center);
                for scale in look::Scale::ALL {
                    let on = self.looking.look.scale == scale;
                    scale_row = scale_row.push(
                        button(text(scale.word()).size(STATUS).wrapping(Wrapping::None))
                            .on_press(Message::Look(look::Act::Scale(scale)))
                            .padding([1, 5])
                            .style(move |_, status| palette.switch(on, status)),
                    );
                }

                let mut col = column![
                    check_item(
                        words::menu::SHOW_MENU_BAR,
                        self.looking.look.menu_bar,
                        "",
                        Message::Look(look::Act::MenuBar(!self.looking.look.menu_bar)),
                        palette,
                    ),
                    check_item(
                        words::menu::REFERENCE_GRID,
                        self.looking.layers.grid,
                        "",
                        Message::View(views::Act::Layer(views::Layer::Grid)),
                        palette,
                    ),
                    check_item(
                        words::menu::FRAME_TIMING,
                        !self.looking.frames_hidden,
                        "",
                        Message::ToggleFrames,
                        palette,
                    ),
                    rule(palette),
                    section_heading(words::menu::DISPLAY, palette),
                    container(surface_row).padding([2, 8]),
                    container(scale_row).padding([2, 8]),
                    menu_item(
                        words::menu::theme_named(&theme_name),
                        words::menu::NEXT,
                        Some(Message::Look(look::Act::Theme(next_theme))),
                        palette,
                    ),
                    rule(palette),
                    section_heading(words::menu::PANES, palette),
                ]
                .spacing(2);
                for &kind in kinds {
                    let shown = !eff_hidden.is(kind) && panes::is_shown(&self.looking.panes, kind);
                    col = col.push(check_item(
                        kind.word(),
                        shown,
                        "",
                        Message::TogglePane(kind),
                        palette,
                    ));
                }
                if has_project {
                    col = col.push(check_item(
                        words::timeline::WORD,
                        self.timeline_open(),
                        "",
                        Message::Timeline(crate::timeline::Act::Toggle),
                        palette,
                    ));
                    let presets = [
                        views::Preset::Iso,
                        views::Preset::Top,
                        views::Preset::Front,
                        views::Preset::Right,
                    ];
                    let mut cam_row = row![].spacing(3).align_y(Center);
                    for preset in presets {
                        cam_row = cam_row.push(
                            button(text(preset.word()).size(STATUS).wrapping(Wrapping::None))
                                .on_press(Message::MenuRun(Box::new(Message::View(
                                    views::Act::Preset(preset),
                                ))))
                                .padding([2, 6])
                                .style(move |_, status| palette.small(true, status)),
                        );
                    }
                    cam_row = cam_row.push(
                        button(text(words::menu::FIT).size(STATUS).wrapping(Wrapping::None))
                            .on_press(Message::MenuRun(Box::new(Message::View(views::Act::Fit))))
                            .padding([2, 6])
                            .style(move |_, status| palette.small(true, status)),
                    );
                    col = col
                        .push(rule(palette))
                        .push(section_heading(words::menu::CAMERA, palette))
                        .push(container(cam_row).padding([2, 8]));
                }
                col = col
                    .push(rule(palette))
                    .push(menu_item(
                        words::menu::VIEWS_LAYERS,
                        "",
                        has_project
                            .then_some(Message::View(views::Act::Panel(!self.looking.views_open))),
                        palette,
                    ))
                    .push(menu_item(
                        words::menu::RESET_LAYOUT,
                        "",
                        Some(Message::Menu(Act::ResetLayout)),
                        palette,
                    ))
                    .push(menu_item(
                        words::menu::KEYBOARD_SHORTCUTS,
                        "?",
                        Some(Message::Shortcuts(true)),
                        palette,
                    ));
                col.into()
            }
        }
    }

    /// Floating menu dropdown overlay rendered above the pane grid when open.
    pub(crate) fn menu_overlay(&self) -> Option<Element<'_, Message>> {
        let open = self.looking.menu?;
        let palette = self.looking.palette;
        let (panel, left_offset): (Element<'_, Message>, f32) = match open {
            Open::Main(active) => {
                let mut rail = column![].spacing(2).width(RAIL_WIDTH);
                for section in Section::ALL {
                    let selected = section == active;
                    let label = row![
                        text(section.word())
                            .size(STATUS)
                            .font(if selected { STRONG } else { Font::DEFAULT })
                            .wrapping(Wrapping::None),
                        space::horizontal(),
                        text(words::menu::NEXT_MARK)
                            .size(STATUS)
                            .color(if selected {
                                palette.accent
                            } else {
                                palette.quiet
                            })
                            .wrapping(Wrapping::None),
                    ]
                    .align_y(Center);
                    let item = button(label)
                        .on_press(Message::Menu(Act::Select(section)))
                        .padding([4, 8])
                        .width(Fill)
                        .style(move |_, status| {
                            if selected {
                                palette.switch(true, status)
                            } else {
                                palette.menu_item(true, status)
                            }
                        });
                    rail =
                        rail.push(mouse_area(item).on_enter(Message::Menu(Act::Select(section))));
                }
                rail = rail
                    .push(rule(palette))
                    .push(check_item(
                        words::menu::MENU_BAR,
                        self.looking.look.menu_bar,
                        "",
                        Message::Look(look::Act::MenuBar(!self.looking.look.menu_bar)),
                        palette,
                    ))
                    .push(menu_item(
                        words::menu::SHORTCUTS,
                        words::menu::SHORTCUTS_KEY,
                        Some(Message::Shortcuts(true)),
                        palette,
                    ));
                let divider = container(space::vertical().width(1).height(Fill))
                    .style(move |_| palette.rule());
                let items = container(self.section_items(active)).width(MENU_WIDTH);
                let body = row![rail, divider, items].spacing(6);
                let card = container(body).padding(6).style(move |_| palette.menu());
                (
                    opaque(card),
                    if self.frame.custom_chrome { 6.0 } else { 10.0 },
                )
            }
            Open::Bar(section) => {
                let items = container(self.section_items(section)).width(MENU_WIDTH);
                let card = container(items).padding(6).style(move |_| palette.menu());
                let base = if self.frame.custom_chrome { 0.0 } else { 4.0 };
                (opaque(card), base + section.bar_offset())
            }
        };
        let top_offset = TOPBAR_HEIGHT + if self.frame.custom_chrome { 2.0 } else { 6.0 };
        let dismiss = mouse_area(space::horizontal().width(Fill).height(Fill))
            .on_press(Message::Menu(Act::Close));
        let positioned = container(panel).padding(Padding {
            top: top_offset,
            right: 8.0,
            bottom: 8.0,
            left: left_offset,
        });
        Some(iced::widget::stack![dismiss, positioned].into())
    }
}
