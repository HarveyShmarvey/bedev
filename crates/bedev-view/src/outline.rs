//! The outline: every statement of a project in one list, to choose from.

use bedev_project::{Line, Placed, Project, RunReport, TurnTouch};
use iced::advanced::widget::Id;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, scrollable, space, text, text_input};
use iced::{Center, Element, Fill};

use crate::edit::Act;
use crate::facts::{self, Told};
use crate::palette::Palette;
use crate::part::Stage;
use crate::properties::Retarget;
use crate::words;
use crate::Message;

/// Sections of the project outline, in CAM order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Units, machine and blank stock.
    Machine = 0,
    Tools = 1,
    Setups = 2,
    Surfaces = 3,
    Runs = 4,
    /// Drawing frames and curves (collapsed by default to keep large imports clean).
    Geometry = 5,
}

impl Group {
    pub const ALL: [Group; 6] = [
        Group::Machine,
        Group::Tools,
        Group::Setups,
        Group::Surfaces,
        Group::Runs,
        Group::Geometry,
    ];

    pub fn of(line: Line) -> Self {
        match line {
            Line::Units | Line::Machine | Line::Stock => Group::Machine,
            Line::Holder | Line::Tool => Group::Tools,
            Line::Setup | Line::Fixture => Group::Setups,
            Line::Surface => Group::Surfaces,
            Line::Run => Group::Runs,
            Line::Frame | Line::Curve => Group::Geometry,
        }
    }

    /// The section a statement is listed in: a hole among the surfaces,
    /// as what a run may be pointed at, and every other statement by its
    /// kind of line.
    pub fn listing(entry: &Entry) -> Self {
        if entry.told.is_hole() {
            Group::Surfaces
        } else {
            Group::of(entry.placed.line)
        }
    }

    pub fn heading(self) -> &'static str {
        match self {
            Group::Machine => words::outline::MACHINE_STOCK,
            Group::Tools => words::outline::TOOLS,
            Group::Setups => words::outline::SETUPS,
            Group::Surfaces => words::outline::SURFACES,
            Group::Runs => words::outline::RUNS,
            Group::Geometry => words::outline::GEOMETRY,
        }
    }
}

/// Which outline sections are collapsed. `Geometry` starts collapsed so
/// large imported parts stay scannable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Collapsed([bool; 6]);

impl Default for Collapsed {
    fn default() -> Self {
        let mut flags = [false; 6];
        flags[Group::Geometry as usize] = true;
        Self(flags)
    }
}

impl Collapsed {
    pub fn is(self, group: Group) -> bool {
        self.0[group as usize]
    }

    pub fn toggle(&mut self, group: Group) {
        self.0[group as usize] = !self.0[group as usize];
    }

    pub fn expand(&mut self, group: Group) {
        self.0[group as usize] = false;
    }

    pub fn set_all(&mut self, collapsed: bool) {
        self.0 = [collapsed; 6];
    }

    /// True when at least one non-empty group in `entries` is collapsed.
    pub fn any_collapsed(self, entries: &[Entry]) -> bool {
        Group::ALL
            .into_iter()
            .any(|group| self.is(group) && entries.iter().any(|e| Group::listing(e) == group))
    }

    /// True when at least one non-empty group in `entries` is expanded.
    pub fn any_expanded(self, entries: &[Entry]) -> bool {
        Group::ALL
            .into_iter()
            .any(|group| !self.is(group) && entries.iter().any(|e| Group::listing(e) == group))
    }
}

/// One statement as the outline lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The statement, and the lines it stands on.
    pub placed: Placed,
    /// What the outline calls it, after its kind's word: its name, or for a
    /// run what its stage is called. Nothing for a statement with neither.
    pub label: Option<String>,
    /// The stage that choosing the statement shows: the blank for the stock
    /// and its own for a run. Nothing for any other statement.
    pub stage: Option<usize>,
    /// What is told of it beyond what it is written with.
    pub told: Told,
}

impl Entry {
    /// Which of the project's runs the statement is, when it is a run
    /// that is planned.
    pub fn run(&self) -> Option<usize> {
        (self.placed.line == Line::Run && self.stage.is_some()).then_some(self.placed.index)
    }

    /// What a tool is: its kind and its diameter, as they are written. A
    /// tool with no diameter of its own is its kind alone.
    pub fn tool(&self) -> Option<String> {
        let placed = &self.placed;
        let kind = placed.kind.as_ref().filter(|_| placed.line == Line::Tool)?;
        let dia = placed.fields.iter().find(|field| field.name == "dia");
        Some(match dia {
            Some(dia) => format!("{} {}", kind.text, dia.value.text),
            None => kind.text.clone(),
        })
    }

    /// Quiet kind tag shown beside a surface, curve or fixture row, in
    /// the shop's word for it (`Region`, `Walls`, `Loop`, `Circle`, `Box`,
    /// `Cylinder`).
    pub fn kind_tag(&self) -> Option<&str> {
        let placed = &self.placed;
        if matches!(placed.line, Line::Surface | Line::Curve | Line::Fixture) {
            placed.kind.as_ref().map(|k| words::shop::kind(&k.text))
        } else {
            None
        }
    }

    /// True for a curve that says the plane it is drawn in and nothing
    /// more: what it draws is rows, and it has none.
    pub fn lacks_rows(&self) -> bool {
        let placed = &self.placed;
        placed.line == Line::Curve && placed.rows.is_empty() && placed.fields.len() < 2
    }

    /// The setup a run names.
    fn setup(&self) -> Option<&str> {
        let mut fields = self.placed.fields.iter();
        let setup = fields.find(|field| field.name == "setup")?;
        (self.placed.line == Line::Run).then_some(setup.value.text.as_str())
    }
}

/// The word a statement of each kind begins with.
pub fn word(line: Line) -> &'static str {
    match line {
        Line::Units => words::outline::UNITS,
        Line::Machine => words::outline::MACHINE,
        Line::Stock => words::outline::STOCK,
        Line::Holder => words::outline::HOLDER,
        Line::Tool => words::outline::TOOL,
        Line::Setup => words::outline::SETUP,
        Line::Fixture => words::outline::FIXTURE,
        Line::Frame => words::outline::FRAME,
        Line::Curve => words::outline::CURVE,
        Line::Surface => words::outline::SURFACE,
        Line::Run => words::outline::RUN,
    }
}

/// The outline of a project, in the order its statements are written.
/// `stages` holds the blank and then a stage for each run.
pub fn entries(project: &Project, stages: &[Stage]) -> Vec<Entry> {
    let mut runs = 0;
    project
        .statements
        .iter()
        .map(|placed| {
            let mut entry = Entry {
                placed: placed.clone(),
                label: placed.name.clone(),
                stage: None,
                told: Told::default(),
            };
            match placed.line {
                Line::Stock => entry.stage = Some(0),
                Line::Run => {
                    // Statements of one kind are read in the order they are
                    // written, so this is the run its place among them names.
                    let stage = runs + 1;
                    entry.label = stages.get(stage).map(|s| s.label.clone());
                    entry.stage = Some(stage);
                    runs += 1;
                }
                _ => {}
            }
            entry
        })
        .collect()
}

/// The outline of a project that is not planned: no statement has a stage
/// to show, and a run is called what its stage
/// would be.
pub fn unplanned(project: &Project) -> Vec<Entry> {
    project
        .statements
        .iter()
        .map(|placed| {
            let run = (placed.line == Line::Run)
                .then(|| project.runs.get(placed.index))
                .flatten();
            let label = match run {
                Some(run) => Some(format!(
                    "{} {}",
                    run.cut.word(),
                    project.cut_names(&run.cut)
                )),
                None => placed.name.clone(),
            };
            Entry {
                placed: placed.clone(),
                label,
                stage: None,
                told: Told::default(),
            }
        })
        .collect()
}

/// Where the statement chosen in `old` stands in `new`: the statement of
/// its kind with its name, or for a kind with no names the one as far down
/// its kind. Nothing when `new` has no such statement.
pub fn again(old: &[Entry], chosen: usize, new: &[Entry]) -> Option<usize> {
    let was = &old.get(chosen)?.placed;
    let of_kind = |entries: &[Entry], upto: usize| {
        entries[..upto]
            .iter()
            .filter(|e| e.placed.line == was.line)
            .count()
    };
    match &was.name {
        Some(_) => new
            .iter()
            .position(|e| e.placed.line == was.line && e.placed.name == was.name),
        None => {
            let nth = of_kind(old, chosen);
            new.iter()
                .enumerate()
                .filter(|(_, e)| e.placed.line == was.line)
                .nth(nth)
                .map(|(at, _)| at)
        }
    }
}

/// Which statement stands on a line of the project's text, from one.
/// Nothing for a line between statements.
pub fn at_line(entries: &[Entry], line: usize) -> Option<usize> {
    let at = entries.partition_point(|e| e.placed.last < line);
    entries
        .get(at)
        .filter(|e| e.placed.first <= line)
        .map(|_| at)
}

/// Which statement is the one at this place among those of its kind of
/// line.
pub fn nth(entries: &[Entry], line: Line, nth: usize) -> Option<usize> {
    entries
        .iter()
        .position(|e| e.placed.line == line && e.placed.index == nth)
}

/// True for a kind of line whose statements a person puts in order, one
/// place up or down among the others of the kind: the runs, the order
/// they cut in, and the setups and tools, the order they are listed in.
pub fn moves(line: Line) -> bool {
    matches!(line, Line::Run | Line::Setup | Line::Tool)
}

/// One row of the grouped outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// A section's heading, pressed to open or close it.
    Section(Group),
    /// Over the surfaces and holes that stand by this setup, by its place
    /// among the project's setups, or over those no setup reaches.
    Reached(Option<usize>),
    /// A statement, by its place in the outline.
    Statement(usize),
    /// What opens the library's tools, at the foot of the tools.
    Kept,
    /// What asks for the face a new setup should hold up, at the foot of
    /// the setups.
    Facing,
}

/// Widget ID of the Outline quick filter input, focused by `Ctrl+F`.
pub fn filter_id() -> Id {
    Id::new("outline-filter")
}

/// True when `entry` matches every whitespace-separated token in `query`
/// (case-insensitive) against its statement word, name, tool, kind, setup,
/// or uncut status.
pub fn matches(entry: &Entry, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    let kind_word = word(entry.placed.line);
    let label = entry.label.as_deref().unwrap_or("");
    let tool = entry.tool();
    let tool = tool.as_deref().unwrap_or("");
    let kind_tag = entry.kind_tag().unwrap_or("");
    // What is typed to find a kind may be the file's word for it or the
    // shop's.
    let kind_written = entry.placed.kind.as_ref().map_or("", |k| k.text.as_str());
    let setup = entry.setup().unwrap_or("");
    let uncut = entry.told.runs == Some(0);
    let contains = |haystack: &str, needle: &str| {
        haystack
            .to_ascii_lowercase()
            .contains(&needle.to_ascii_lowercase())
    };
    query.split_whitespace().all(|token| {
        contains(kind_word, token)
            || contains(label, token)
            || contains(tool, token)
            || contains(kind_tag, token)
            || contains(kind_written, token)
            || contains(setup, token)
            || (uncut && contains(words::outline::UNCUT, token))
    })
}

/// The rows of the grouped outline, in the order they stand: each
/// section with statements, under its heading, and its statements unless
/// it is closed. The surfaces and holes stand by a setup, as
/// [`Told::setup`] says, in the setups' order and then those none
/// reaches, each under a row that says which, where the machine says
/// which setups reach them. Within each the statements stand as they
/// are written, but that a fixture stands under the setup it is of. The
/// tools' section stands with no tools too, and at its foot what opens
/// the library's. At the foot of the setups stands what
/// makes one from a face.
pub fn rows(entries: &[Entry], collapsed: Collapsed) -> Vec<Row> {
    rows_filtered(entries, collapsed, "")
}

/// Like [`rows`], narrowed to statements matching `filter`. When `filter`
/// is non-empty, collapsed sections auto-expand to reveal matching items
/// and sections with no matches are omitted.
pub fn rows_filtered(entries: &[Entry], collapsed: Collapsed, filter: &str) -> Vec<Row> {
    let filtering = !filter.trim().is_empty();
    let mut rows = Vec::with_capacity(entries.len() + Group::ALL.len() + 1);
    for group in Group::ALL {
        let mut members: Vec<usize> = (0..entries.len())
            .filter(|&at| {
                Group::listing(&entries[at]) == group
                    && (!filtering || matches(&entries[at], filter))
            })
            .collect();
        let tools = group == Group::Tools;
        if members.is_empty() && (!tools || filtering) {
            continue;
        }
        rows.push(Row::Section(group));
        if !filtering && collapsed.is(group) {
            continue;
        }
        if tools {
            rows.extend(members.into_iter().map(Row::Statement));
            if !filtering {
                rows.push(Row::Kept);
            }
            continue;
        }
        if group == Group::Setups {
            // Each setup has its fixtures under it. One whose setup is
            // not told stands after them all.
            let setup_of = |at: usize| match entries[at].placed.line {
                Line::Fixture => entries[at].told.holds_in.unwrap_or(usize::MAX),
                _ => entries[at].placed.index,
            };
            members.sort_by_key(|&at| (setup_of(at), entries[at].placed.line == Line::Fixture));
            rows.extend(members.into_iter().map(Row::Statement));
            if !filtering {
                rows.push(Row::Facing);
            }
            continue;
        }
        let reached = |at: usize| entries[at].told.setup();
        let known = group == Group::Surfaces && members.iter().any(|&at| reached(at).is_some());
        if !known {
            rows.extend(members.into_iter().map(Row::Statement));
            continue;
        }
        // Those that none reaches, or where it is not known, stand last.
        let key = |at: usize| reached(at).flatten().unwrap_or(usize::MAX);
        members.sort_by_key(|&at| key(at));
        let mut under = None;
        for at in members {
            let setup = reached(at).flatten();
            if under != Some(setup) {
                rows.push(Row::Reached(setup));
                under = Some(setup);
            }
            rows.push(Row::Statement(at));
        }
    }
    rows
}

/// Statement indices visible in the grouped outline, in display order.
#[cfg(test)]
pub fn visible(entries: &[Entry], collapsed: Collapsed) -> Vec<usize> {
    visible_filtered(entries, collapsed, "")
}

/// Statement indices visible in the grouped outline under `filter`.
pub fn visible_filtered(entries: &[Entry], collapsed: Collapsed, filter: &str) -> Vec<usize> {
    let rows = rows_filtered(entries, collapsed, filter).into_iter();
    rows.filter_map(|row| match row {
        Row::Statement(at) => Some(at),
        _ => None,
    })
    .collect()
}

/// How many of the surfaces and holes of these statements runs are
/// pointed at, and how many there are.
pub fn cut<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> (usize, usize) {
    let told = entries.into_iter().filter_map(|entry| entry.told.runs);
    told.fold((0, 0), |(cut, of), runs| {
        (cut + usize::from(runs > 0), of + 1)
    })
}

/// What a surface's or a hole's row says of the runs pointed at it.
pub fn runs_said(runs: usize) -> String {
    match runs {
        0 => words::outline::UNCUT.to_string(),
        n => facts::counted(n, words::outline::RUN, words::outline::RUNS),
    }
}

/// The strip of the grouped list that `at` stands on, given total content
/// height `high`. Nothing when `at` is inside a collapsed group.
pub fn strip_grouped(
    entries: &[Entry],
    collapsed: Collapsed,
    target: usize,
    high: f32,
) -> Option<(f32, f32)> {
    const SECTION_WEIGHT: f32 = 0.85;
    const REACHED_WEIGHT: f32 = 0.7;
    let mut total = 0.0_f32;
    let mut found: Option<f32> = None;
    for row in rows(entries, collapsed) {
        match row {
            Row::Section(_) | Row::Kept | Row::Facing => total += SECTION_WEIGHT,
            Row::Reached(_) => total += REACHED_WEIGHT,
            Row::Statement(at) => {
                if at == target {
                    found = Some(total);
                }
                total += 1.0;
            }
        }
    }
    let start = found?;
    let unit = high / total.max(1.0);
    Some((start * unit, (start + 1.0) * unit))
}

/// The strip of the list the row of the statement `at` stands on, of
/// `count` rows that are together `high`: how far down its top and its
/// bottom are.
#[cfg(test)]
pub fn strip(at: usize, count: usize, high: f32) -> (f32, f32) {
    // Every row but the last has the gap to the next one under it.
    let pitch = (high + GAP) / count.max(1) as f32;
    (at as f32 * pitch, (at + 1) as f32 * pitch - GAP)
}

/// The size of the number of the line a statement begins on.
const NUMBER: f32 = 12.0;

/// How far in from its setup's row a fixture's row begins.
const UNDER: f32 = 8.0;

/// The gap between two rows of the list.
pub const GAP: f32 = 2.0;

/// The bar a pane's contents are scrolled by.
pub fn bar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new()
        .width(6)
        .scroller_width(6)
        .spacing(6)
}

/// What a run's row says was found on it: how many findings, and how
/// many touches, which are the times the tool above its flutes went into
/// material along its path and the `turns`, the times a turn of the part
/// that is the run's took a tool into a fixture. Nothing when there is
/// none of them, and nothing of what is not checked yet.
pub fn mark(report: &RunReport, turns: usize) -> Option<String> {
    let found = report.findings.as_ref().map_or(0, Vec::len);
    let touches = turns + report.body.as_ref().map_or(0, |body| body.touches.len());
    let counted = |count: usize, one: &str, many: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let said: Vec<String> = [
        counted(found, words::outline::FINDING, words::outline::FINDINGS),
        counted(touches, words::outline::TOUCH, words::outline::TOUCHES),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!said.is_empty()).then(|| said.join(", "))
}

/// A small button beside the chosen statement that does one thing to it,
/// or nothing when it cannot, and says what under the pointer.
fn doing<'a>(
    word: &'a str,
    act: Option<Act>,
    says: &'a str,
    palette: Palette,
) -> Element<'a, Message> {
    let can = act.is_some();
    let does = button(text(word).wrapping(Wrapping::None))
        .on_press_maybe(act.map(Message::Edit))
        .padding([3, 6])
        .style(move |_, status| palette.small(can, status));
    crate::hint::hinted(does, says, crate::hint::Side::Under, palette)
}

/// A section's heading, pressed to open or close it: its word, and how
/// many statements it has, or for the surfaces how many of those runs
/// may be pointed at are cut.
fn section<'a>(
    group: Group,
    entries: &[Entry],
    collapsed: Collapsed,
    palette: Palette,
) -> Element<'a, Message> {
    let arrow = if collapsed.is(group) {
        words::outline::SHUT
    } else {
        words::outline::OPEN
    };
    let members = || entries.iter().filter(|e| Group::listing(e) == group);
    let counted = match cut(members()) {
        (cut, of) if group == Group::Surfaces && of > 0 => words::outline::cut_of(&cut, &of),
        _ => members().count().to_string(),
    };
    let header = row![
        text(arrow)
            .size(NUMBER)
            .color(palette.accent)
            .wrapping(Wrapping::None),
        text(group.heading().to_uppercase())
            .size(NUMBER)
            .font(crate::kit::STRONG)
            .color(palette.text)
            .wrapping(Wrapping::None),
        space::horizontal(),
        text(counted)
            .size(NUMBER)
            .color(palette.quiet)
            .wrapping(Wrapping::None),
    ]
    .spacing(6)
    .align_y(Center);
    button(header)
        .on_press(Message::ToggleGroup(group))
        .padding([3, 8])
        .width(Fill)
        .style(move |_, status| palette.section_header(status))
        .into()
}

/// What stands over the surfaces and holes that a setup is the first to
/// reach, or that none reaches. A setup's offers to propose runs for what
/// it reaches while anything under it is uncut.
fn reached<'a>(setup: Option<usize>, entries: &[Entry], palette: Palette) -> Element<'a, Message> {
    let named = setup.and_then(|setup| {
        let at = nth(entries, Line::Setup, setup)?;
        entries[at].placed.name.clone()
    });
    let has_uncut = setup.is_some_and(|setup| {
        entries.iter().any(|e| {
            Group::listing(e) == Group::Surfaces
                && e.told.setup().flatten() == Some(setup)
                && e.told.runs == Some(0)
        })
    });
    let said = match (setup, &named) {
        (Some(_), named) => format!(
            "{} {}",
            word(Line::Setup),
            named.clone().unwrap_or_default()
        ),
        (None, _) => words::outline::NONE_REACHES.to_string(),
    };
    let mut line = row![container(
        text(said)
            .size(NUMBER)
            .color(palette.quiet)
            .wrapping(Wrapping::None),
    )
    .width(Fill)
    .clip(true)]
    .spacing(6)
    .align_y(Center);
    if let Some(named) = named.filter(|_| has_uncut) {
        line = line.push(propose_for(named, palette));
    }
    container(line).padding([2, 10]).into()
}

/// What asks for runs to be proposed for what a setup, by its name, is
/// the first to reach.
fn propose_for<'a>(setup: String, palette: Palette) -> Element<'a, Message> {
    let asks = crate::proposing::Act::Ask(bedev_project::Scope::Setup(setup));
    button(
        text(words::proposing::PROPOSE)
            .size(NUMBER)
            .wrapping(Wrapping::None),
    )
    .on_press(Message::Propose(asks))
    .padding([1, 7])
    .style(move |_, status| palette.small(true, status))
    .into()
}

/// The grouped, collapsible list of a project's statements, each a row that
/// chooses it, or with Shift held chooses it alongside the chosen one.
/// The rows of `also`, chosen alongside the chosen one, are lit as it is.
/// `retarget`, when present, highlights what an active run retarget may
/// pick. `turns` is where the turns of the part take a tool into a
/// fixture, each counted on the row of the run it is of.
#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    id: Id,
    entries: &'a [Entry],
    reports: &[RunReport],
    turns: &[TurnTouch],
    chosen: Option<usize>,
    also: &[usize],
    collapsed: Collapsed,
    retarget: Option<Retarget>,
    filter: &'a str,
    palette: Palette,
) -> Element<'a, Message> {
    let count = |line: Line| entries.iter().filter(|e| e.placed.line == line).count();
    let several = count(Line::Setup) > 1;
    let filtering = !filter.trim().is_empty();
    let can_expand = !filtering && collapsed.any_collapsed(entries);
    let can_collapse = !filtering && collapsed.any_expanded(entries);
    let filter_box = text_input(words::outline::FILTER_CTRL_F, filter)
        .id(filter_id())
        .on_input(Message::OutlineFilter)
        .size(NUMBER)
        .padding([2, 6])
        .width(Fill)
        .style(move |_, status| palette.input(false, status));
    let mut controls = row![filter_box].spacing(4).align_y(Center);
    if !filter.is_empty() {
        let clear = button(
            text(words::outline::TAKE)
                .size(NUMBER)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::OutlineFilter(String::new()))
        .padding([1, 6])
        .style(move |_, status| palette.small(true, status));
        controls = controls.push(crate::hint::hinted(
            clear,
            words::hint::CLEAR_FILTER,
            crate::hint::Side::Under,
            palette,
        ));
    }
    let expand = button(
        text(words::outline::EXPAND_ALL)
            .size(NUMBER)
            .wrapping(Wrapping::None),
    )
    .on_press_maybe(can_expand.then_some(Message::SetAllGroups(false)))
    .padding([1, 7])
    .style(move |_, status| palette.small(can_expand, status));
    let collapse = button(
        text(words::outline::COLLAPSE_ALL)
            .size(NUMBER)
            .wrapping(Wrapping::None),
    )
    .on_press_maybe(can_collapse.then_some(Message::SetAllGroups(true)))
    .padding([1, 7])
    .style(move |_, status| palette.small(can_collapse, status));
    controls = controls
        .push(crate::hint::hinted(
            expand,
            words::hint::EXPAND_ALL,
            crate::hint::Side::Under,
            palette,
        ))
        .push(crate::hint::hinted(
            collapse,
            words::hint::COLLAPSE_ALL,
            crate::hint::Side::Under,
            palette,
        ));

    let mut rows = column![].spacing(GAP);
    let mut first_group = true;
    let listed = self::rows_filtered(entries, collapsed, filter);
    if filtering && listed.is_empty() {
        rows = rows.push(
            container(
                text(words::outline::NO_MATCHING_STATEMENTS)
                    .size(NUMBER)
                    .color(palette.quiet)
                    .wrapping(Wrapping::None),
            )
            .padding([8, 8]),
        );
    }
    for at in listed {
        let at = match at {
            Row::Section(group) => {
                if !first_group {
                    rows = rows.push(space::vertical().height(6));
                }
                first_group = false;
                rows = rows.push(section(group, entries, collapsed, palette));
                continue;
            }
            Row::Reached(setup) => {
                rows = rows.push(reached(setup, entries, palette));
                continue;
            }
            Row::Facing => {
                let word = text(words::facing::FROM_FACE)
                    .size(NUMBER)
                    .wrapping(Wrapping::None);
                let asks = button(word)
                    .on_press(Message::Facing(true))
                    .padding([1, 7])
                    .style(move |_, status| palette.small(true, status));
                rows = rows.push(container(asks).padding([1, 10]));
                continue;
            }
            Row::Kept => {
                let opens = Message::Add(crate::adding::Act::Kept);
                let word = text(words::adding::FROM_LIBRARY)
                    .size(NUMBER)
                    .wrapping(Wrapping::None);
                let opens = button(word)
                    .on_press(opens)
                    .padding([1, 7])
                    .style(move |_, status| palette.small(true, status));
                rows = rows.push(container(opens).padding([1, 10]));
                continue;
            }
            Row::Statement(at) => at,
        };
        let entry = &entries[at];
        let is_chosen = chosen == Some(at);
        let lit = is_chosen || also.contains(&at);
        let is_candidate = retarget.is_some_and(|retarget| retarget.accepts(entry));
        // What stands beside a statement's name is quiet, but on the
        // chosen row, where everything is read.
        let beside = if lit { palette.text } else { palette.quiet };
        // A row keeps to one line, and a pane too narrow for it cuts it off.
        let mut line = row![].spacing(6).align_y(Center);
        // A fixture stands in from the setup it is under.
        if entry.placed.line == Line::Fixture {
            line = line.push(space::horizontal().width(UNDER));
        }
        line = line.push(
            text(word(entry.placed.line))
                .color(beside)
                .wrapping(Wrapping::None),
        );
        // A name too long for the row is cut off, and not what stands at
        // the row's right.
        let label = text(entry.label.as_deref().unwrap_or("")).wrapping(Wrapping::None);
        let mut name = row![label].spacing(6);
        if let Some(tool) = entry.tool() {
            name = name.push(text(tool).color(beside).wrapping(Wrapping::None));
        } else if let Some(kind) = entry.kind_tag().filter(|_| !is_chosen) {
            name = name.push(
                text(kind)
                    .size(NUMBER)
                    .color(beside)
                    .wrapping(Wrapping::None),
            );
        }
        line = line.push(container(name).width(Fill).clip(true));
        // What the turns touch is known before anything is checked.
        let found = entry.run().and_then(|run| {
            let turns = turns.iter().filter(|touch| touch.run == run).count();
            mark(reports.get(run).unwrap_or(&RunReport::default()), turns)
        });
        if let Some(mark) = found {
            line = line.push(text(mark).color(palette.fault).wrapping(Wrapping::None));
        }
        // A run its setup does not reach cannot be written.
        if entry.told.reached == Some(false) {
            let mark = text(words::facts::UNREACHED).color(palette.fault);
            line = line.push(mark.wrapping(Wrapping::None));
        }
        if let Some(runs) = entry.told.runs {
            let said = text(runs_said(runs)).size(NUMBER).color(beside);
            line = line.push(said.wrapping(Wrapping::None));
        }
        // The chosen row has its action buttons beside it and its lines lit
        // in Text, so drop the trailing line number there to keep the name legible.
        if let Some(setup) = entry.setup().filter(|_| several && !lit) {
            let setup = text(setup).size(NUMBER).color(beside);
            line = line.push(setup.wrapping(Wrapping::None));
        }
        if !is_chosen {
            line = line.push(
                text(entry.placed.first)
                    .size(NUMBER)
                    .font(iced::Font::MONOSPACE)
                    .color(beside)
                    .wrapping(Wrapping::None),
            );
        }
        let chooses = button(line)
            .on_press(Message::Row(at))
            .padding([4, 8])
            .width(Fill)
            .clip(true)
            .style(move |_, status| {
                if is_candidate && !is_chosen {
                    palette.switch(true, status)
                } else {
                    palette.outline_row(lit, status)
                }
            });
        if is_chosen {
            let mut line = row![chooses].spacing(3);
            if moves(entry.placed.line) {
                let nth = entry.placed.index;
                let up = (nth > 0).then_some(Act::Move { down: false });
                let alike = count(entry.placed.line);
                let down = (nth + 1 < alike).then_some(Act::Move { down: true });
                line = line
                    .push(doing(words::outline::UP, up, words::hint::UP, palette))
                    .push(doing(
                        words::outline::DOWN,
                        down,
                        words::hint::DOWN,
                        palette,
                    ));
            }
            let setup = entry
                .placed
                .name
                .clone()
                .filter(|_| entry.placed.line == Line::Setup);
            if let Some(setup) = setup {
                line = line.push(propose_for(setup, palette));
            }
            let remove = button(text(words::outline::TAKE).wrapping(Wrapping::None))
                .on_press(Message::Edit(Act::Remove))
                .padding([3, 6])
                .style(move |_, status| palette.danger(true, status));
            let remove =
                crate::hint::hinted(remove, words::hint::TAKE, crate::hint::Side::Under, palette);
            rows = rows.push(line.push(remove));
        } else {
            rows = rows.push(chooses);
        }
    }
    let list = scrollable(rows)
        .id(id)
        .direction(scrollable::Direction::Vertical(bar()))
        .style(move |_, status| palette.scroll(status))
        .height(Fill);
    column![controls, list].spacing(6).height(Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(line: Line, name: Option<&str>) -> Entry {
        Entry {
            placed: Placed {
                line,
                name: name.map(str::to_string),
                first: 1,
                last: 1,
                index: 0,
                kind: None,
                value: None,
                fields: Vec::new(),
                rows: Vec::new(),
            },
            label: name.map(str::to_string),
            stage: None,
            told: Told::default(),
        }
    }

    #[test]
    fn a_fixture_is_listed_under_the_setup_it_is_of() {
        let text = "units mm
stock Box(w=100, l=60, h=20, x=0, y=0, z=-20)
tool T1 Endmill(flute_len=20, dia=10.0)
setup Top(offset=G54, sits=0 0 0)
setup Back(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)
fixture Stop Cylinder(setup=Back, dia=12, h=20, base=-12 30 40, axis=0 0 1)
fixture Jaw Box(setup=Top, w=150, l=30, h=40, x=-25, y=-30, z=-48)
fixture Clamp Box(setup=Back, w=20, l=20, h=10, x=120, y=0, z=40)
";
        let project = Project::read(text).unwrap();
        let mut listed = unplanned(&project);
        facts::tell(&mut listed, &project, None);
        let rows = rows(&listed, Collapsed::default());
        let from = rows
            .iter()
            .position(|row| *row == Row::Section(Group::Setups))
            .unwrap();
        let said: Vec<String> = rows[from + 1..]
            .iter()
            .map_while(|row| match row {
                Row::Statement(at) => {
                    let entry = &listed[*at];
                    let name = entry.label.clone().unwrap_or_default();
                    Some(format!("{} {name}", word(entry.placed.line)))
                }
                _ => None,
            })
            .collect();
        let stands = [
            "setup Top",
            "fixture Jaw",
            "setup Back",
            "fixture Stop",
            "fixture Clamp",
        ];
        assert_eq!(said, stands);
        assert_eq!(rows[from + 1 + stands.len()], Row::Facing);
        let jaw = nth(&listed, Line::Fixture, 1).unwrap();
        assert_eq!(listed[jaw].kind_tag(), Some("Box"));
    }

    #[test]
    fn a_runs_mark_counts_its_findings_and_its_touches() {
        use bedev_math::P3;
        use bedev_verify::{BodyChecked, BodyPart, Finding, Touch, Touched};
        let at = P3::new(1.0, 2.0, 3.0);
        let touch = Touch {
            step: 3,
            part: BodyPart::Shank,
            into: Touched::Stock,
            at,
            depth: 0.5,
        };
        let report = |found: Option<usize>, touches: Option<usize>| RunReport {
            findings: found.map(|count| vec![Finding::Grew { at }; count]),
            engagement: None,
            body: touches.map(|count| BodyChecked {
                touches: vec![touch; count],
                unjudged: vec![BodyPart::Holder],
            }),
        };
        let said = |found, touches| mark(&report(found, touches), 0);
        // What is not checked yet, and what was checked and found
        // nothing, say nothing.
        assert_eq!(said(None, None), None);
        assert_eq!(said(Some(0), Some(0)), None);
        assert_eq!(said(Some(1), None).as_deref(), Some("1 finding"));
        assert_eq!(said(Some(3), Some(0)).as_deref(), Some("3 findings"));
        assert_eq!(said(None, Some(1)).as_deref(), Some("1 touch"));
        assert_eq!(
            said(Some(2), Some(5)).as_deref(),
            Some("2 findings, 5 touches")
        );
        // A turn that takes a tool into a fixture is a touch, said
        // before the run is checked and counted with the rest after.
        let turned = |found, touches| mark(&report(found, touches), 1);
        assert_eq!(turned(None, None).as_deref(), Some("1 touch"));
        assert_eq!(turned(Some(0), Some(1)).as_deref(), Some("2 touches"));
    }

    fn standing(line: Line, first: usize, last: usize, index: usize) -> Entry {
        let mut entry = entry(line, None);
        entry.placed.first = first;
        entry.placed.last = last;
        entry.placed.index = index;
        entry
    }

    #[test]
    fn a_tools_row_says_its_kind_and_its_diameter_as_they_are_written() {
        let text = "units mm
stock Box(w=10, l=10, h=10, x=0, y=0, z=0)
tool T5 Endmill(flute_len=20, dia=10.0)
tool T6 CornerRounder(radius=1.0, effective_dia=4.0, gauge_z=2.0, dia=6.0, pilot=3.9)
setup Top(offset=G54, sits=0 0 0)
";
        let listed = unplanned(&Project::read(text).unwrap());
        let said: Vec<_> = listed.iter().map(Entry::tool).collect();
        let tools = ["Endmill 10.0", "CornerRounder 6.0"].map(|said| Some(said.to_string()));
        assert_eq!(said[2..4], tools);
        assert!(said[..2].iter().chain(&said[4..]).all(Option::is_none));
    }

    #[test]
    fn a_line_is_the_statement_standing_on_it() {
        let entries = [
            standing(Line::Units, 2, 2, 0),
            standing(Line::Run, 4, 6, 0),
            standing(Line::Tool, 7, 7, 0),
            standing(Line::Run, 10, 11, 1),
        ];
        let found: Vec<_> = (0..=12).map(|line| at_line(&entries, line)).collect();
        assert_eq!(
            found,
            [
                None,
                None,
                Some(0),
                None,
                Some(1),
                Some(1),
                Some(1),
                Some(2),
                None,
                None,
                Some(3),
                Some(3),
                None
            ]
        );
        assert_eq!(at_line(&[], 1), None);
    }

    #[test]
    fn rows_stand_one_under_another_with_gaps_between() {
        // Three rows of 30 with two gaps between them.
        let high = 3.0 * 30.0 + 2.0 * GAP;
        assert_eq!(strip(0, 3, high), (0.0, 30.0));
        assert_eq!(strip(1, 3, high), (30.0 + GAP, 60.0 + GAP));
        assert_eq!(strip(2, 3, high), (60.0 + 2.0 * GAP, 90.0 + 2.0 * GAP));
    }

    #[test]
    fn a_statement_is_the_one_at_its_place_among_those_of_its_line() {
        let entries = [
            standing(Line::Run, 1, 1, 0),
            standing(Line::Tool, 2, 2, 0),
            standing(Line::Tool, 3, 3, 1),
            standing(Line::Run, 4, 4, 1),
        ];
        assert_eq!(nth(&entries, Line::Run, 0), Some(0));
        assert_eq!(nth(&entries, Line::Run, 1), Some(3));
        assert_eq!(nth(&entries, Line::Run, 2), None);
        assert_eq!(nth(&entries, Line::Tool, 1), Some(2));
        assert_eq!(nth(&entries, Line::Setup, 0), None);
    }

    #[test]
    fn a_named_statement_is_found_again_by_its_kind_and_name() {
        let old = [
            entry(Line::Tool, Some("T1")),
            entry(Line::Setup, Some("Top")),
        ];
        let new = [
            entry(Line::Units, None),
            entry(Line::Surface, Some("Top")),
            entry(Line::Setup, Some("Top")),
        ];
        assert_eq!(again(&old, 1, &new), Some(2));
        assert_eq!(again(&old, 0, &new), None);
        assert_eq!(again(&old, 5, &new), None);
    }

    #[test]
    fn a_run_is_found_again_by_how_far_down_the_runs_it_is() {
        let old = [
            entry(Line::Run, None),
            entry(Line::Stock, None),
            entry(Line::Run, None),
        ];
        let new = [
            entry(Line::Stock, None),
            entry(Line::Run, None),
            entry(Line::Tool, Some("T1")),
            entry(Line::Run, None),
        ];
        assert_eq!(again(&old, 2, &new), Some(3));
        assert_eq!(again(&old, 1, &new), Some(0));
        assert_eq!(again(&old, 2, &new[..2]), None);
    }

    #[test]
    fn grouped_outline_orders_by_cam_section_and_hides_collapsed_geometry() {
        let entries = [
            entry(Line::Frame, Some("Top")),
            entry(Line::Run, Some("Face Deck")),
            entry(Line::Stock, None),
            entry(Line::Surface, Some("Deck")),
            entry(Line::Tool, Some("T1")),
            entry(Line::Curve, Some("Rim")),
            entry(Line::Setup, Some("S1")),
        ];
        // Geometry (frame, curve) starts collapsed by default.
        let mut collapsed = Collapsed::default();
        assert_eq!(visible(&entries, collapsed), [2, 4, 6, 3, 1]);
        assert_eq!(strip_grouped(&entries, collapsed, 0, 100.0), None);
        assert!(strip_grouped(&entries, collapsed, 1, 100.0).is_some());

        collapsed.expand(Group::Geometry);
        assert_eq!(visible(&entries, collapsed), [2, 4, 6, 3, 1, 0, 5]);
        assert!(!collapsed.any_collapsed(&entries));
        assert!(collapsed.any_expanded(&entries));
        let (top, bottom) = strip_grouped(&entries, collapsed, 0, 100.0).unwrap();
        assert!(bottom > top);

        collapsed.set_all(true);
        assert!(visible(&entries, collapsed).is_empty());
        assert!(collapsed.any_collapsed(&entries));
        assert!(!collapsed.any_expanded(&entries));

        collapsed.set_all(false);
        assert_eq!(visible(&entries, collapsed).len(), entries.len());
        assert!(!collapsed.any_collapsed(&entries));
        assert!(collapsed.any_expanded(&entries));
    }
    #[test]
    fn the_tools_stand_with_none_over_what_opens_the_librarys() {
        let bare = [entry(Line::Units, None), entry(Line::Stock, None)];
        let collapsed = Collapsed::default();
        let rows = rows(&bare, collapsed);
        let tools = rows
            .iter()
            .position(|row| *row == Row::Section(Group::Tools));
        assert_eq!(rows[tools.unwrap() + 1], Row::Kept);
        let tooled = [entry(Line::Stock, None), entry(Line::Tool, Some("T1"))];
        let rows = self::rows(&tooled, collapsed);
        let tools = rows
            .iter()
            .position(|row| *row == Row::Section(Group::Tools));
        assert_eq!(rows[tools.unwrap() + 1..], [Row::Statement(1), Row::Kept]);
        // A closed section shows nothing under it.
        let mut shut = collapsed;
        shut.toggle(Group::Tools);
        assert!(!self::rows(&tooled, shut).contains(&Row::Kept));
    }

    /// The statements of an oracle case, with what can be told of them by
    /// its machine.
    fn case(name: &str) -> Vec<Entry> {
        let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases");
        let file = cases.join(name);
        let text = std::fs::read_to_string(&file).unwrap();
        let project = Project::read(&text).unwrap();
        let machine = crate::program::load_machine(&file, &project).unwrap();
        let mut entries = unplanned(&project);
        facts::tell(&mut entries, &project, Some(&machine));
        entries
    }

    #[test]
    fn surfaces_stand_by_the_first_setup_that_reaches_them() {
        let entries = case("cad_demo_three.part");
        let open = Collapsed::default();
        let rows = rows(&entries, open);
        let surfaces = rows
            .iter()
            .position(|row| *row == Row::Section(Group::Surfaces))
            .unwrap();
        let mut under = None;
        let mut reached = Vec::new();
        for row in &rows[surfaces + 1..] {
            match *row {
                Row::Section(_) | Row::Kept | Row::Facing => break,
                Row::Reached(setup) => {
                    reached.push(setup);
                    under = Some(setup);
                }
                Row::Statement(at) => {
                    let told = &entries[at].told;
                    assert_eq!(Some(told.setup().unwrap()), under);
                    assert_eq!(Group::listing(&entries[at]), Group::Surfaces);
                }
            }
        }
        // Each setup stands once, in the setups' order, and none last.
        let mut sorted = reached.clone();
        sorted.sort_by_key(|setup| setup.unwrap_or(usize::MAX));
        sorted.dedup();
        assert_eq!(reached, sorted);
        assert!(reached.len() >= 2, "{reached:?}");
        // Up and Down go through the rows as they stand.
        let listed: Vec<usize> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Statement(at) => Some(*at),
                _ => None,
            })
            .collect();
        assert_eq!(visible(&entries, open), listed);
        assert_eq!(
            listed.len(),
            entries.len() - count(&entries, Group::Geometry)
        );
        // Every surface of the case is cut.
        let surfaces = entries.iter().filter(|e| e.placed.line == Line::Surface);
        assert_eq!(cut(&entries), (6, surfaces.count()));
        // A section closed has no rows under its heading.
        let mut shut = open;
        shut.toggle(Group::Surfaces);
        let rows = self::rows(&entries, shut);
        assert!(!rows.iter().any(|row| matches!(row, Row::Reached(_))));
        let at = rows
            .iter()
            .position(|row| *row == Row::Section(Group::Surfaces));
        assert_eq!(rows[at.unwrap() + 1], Row::Section(Group::Runs));
        let chosen = entries.iter().position(|e| e.placed.line == Line::Surface);
        assert_eq!(strip_grouped(&entries, shut, chosen.unwrap(), 1.0), None);
    }

    fn count(entries: &[Entry], group: Group) -> usize {
        entries
            .iter()
            .filter(|e| Group::listing(e) == group)
            .count()
    }

    #[test]
    fn holes_stand_with_the_surfaces_and_are_said_to_be_cut_or_not() {
        let text = "units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T2 Drill(dia=5, point=118, flute_len=30)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck, 5 5, 55 5, 55 55, 5 55)
curve One Circle(frame=Deck, centre=15 15, dia=5)
curve Two Circle(frame=Deck, centre=45 15, dia=5)
curve Post Circle(frame=Deck, centre=30 40, dia=8)
surface Face1 Region(loop=Rim, less=Post)
surface TwoWalls Extrude(loop=Two, low=-8, high=0, side=inside)
run Drill(setup=Top, tool=T2, holes=One, depth=8, feed=100, lift=5, spindle=2000,
          coolant=on)
";
        let project = Project::read(text).unwrap();
        let mut entries = unplanned(&project);
        facts::tell(&mut entries, &project, None);
        let at = |name: &str| {
            let named = entries
                .iter()
                .position(|e| e.placed.name.as_deref() == Some(name));
            named.unwrap()
        };
        assert_eq!(Group::listing(&entries[at("One")]), Group::Surfaces);
        assert_eq!(Group::listing(&entries[at("Two")]), Group::Surfaces);
        assert_eq!(Group::listing(&entries[at("Post")]), Group::Geometry);
        assert_eq!(Group::listing(&entries[at("Rim")]), Group::Geometry);
        // Without the machine, which setups reach them is not known, and
        // they stand as they are written.
        let rows = rows(&entries, Collapsed::default());
        assert!(!rows.iter().any(|row| matches!(row, Row::Reached(_))));
        let surfaces: Vec<usize> = ["One", "Two", "Face1", "TwoWalls"].map(at).to_vec();
        let shown = visible(&entries, Collapsed::default());
        let first = shown.iter().position(|s| *s == surfaces[0]).unwrap();
        assert_eq!(shown[first..first + 4], surfaces);
        assert_eq!(cut(&entries), (1, 4));
        let said: Vec<String> = surfaces
            .iter()
            .map(|&at| runs_said(entries[at].told.runs.unwrap()))
            .collect();
        assert_eq!(
            said,
            [
                "1 run",
                words::outline::UNCUT,
                words::outline::UNCUT,
                words::outline::UNCUT
            ]
        );
        assert_eq!(runs_said(3), "3 runs");
        // Walls are tagged by the shop's word, and found by it or by the
        // file's, in any case.
        let walls = &entries[at("TwoWalls")];
        assert_eq!(walls.kind_tag(), Some("Walls"));
        for typed in ["walls", "Walls", "WALLS", "extrude", "Extrude"] {
            assert!(matches(walls, typed), "{typed}");
            assert!(!matches(&entries[at("Face1")], typed), "{typed}");
        }
    }
}
