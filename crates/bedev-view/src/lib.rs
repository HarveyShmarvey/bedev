//! The window. Holds no state of its own. Nothing in the core may depend on it.

mod clouds;
mod drawing;
mod edit;
mod glass;
mod host;
mod lines;
mod look;
mod outline;
mod palette;
mod panes;
mod part;
mod program;
mod properties;
mod remembered;
mod scene;
mod solid;
mod theme;
mod viewport;
mod watch;
mod write;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bedev_project::{Line, PlanError, ProjectError};
use bedev_stock::StockError;
use bedev_verify::VerifyError;
use iced::advanced::widget::{Id, Operation};
use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, pane_grid, row, scrollable, shader, space, stack, text,
};
use iced::{Center, Element, Fill, Font};

use clouds::Clouds;
use look::Look;
use palette::Palette;
use panes::{Arrangement, Kind, Tabs};
use part::Part;
use remembered::Remembered;
use scene::Shapes;
use watch::{LoadError, Source, Unplanned};

pub use glass::Glass;
pub use host::HostError;

/// Why the window could not be opened or kept open.
#[derive(Debug)]
pub enum ViewError {
    /// The event loop failed.
    Host(HostError),
    /// The project's file could not be opened.
    File(PathBuf, std::io::Error),
    /// The project's text does not read.
    Project(PathBuf, ProjectError),
    /// The project's stock could not be made.
    Stock(PathBuf, StockError),
    /// A run of the project could not be planned.
    Plan(PathBuf, PlanError),
    /// The project's paths could not be checked.
    Check(PathBuf, VerifyError),
}

impl std::fmt::Display for ViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ViewError::Host(e) => write!(f, "the window could not run: {e}"),
            ViewError::File(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Project(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Stock(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Plan(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Check(path, e) => write!(f, "{}: {e}", path.display()),
        }
    }
}

impl std::error::Error for ViewError {}

/// How the frames of one second came.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Second {
    frames: u32,
    /// The longest wait between two frames, in milliseconds.
    longest: f32,
}

/// What the window shows.
#[derive(Clone)]
enum Show {
    /// No project: the solid, turning.
    Solids(Arc<Shapes>),
    /// A project.
    Part(Arc<Part>),
}

struct Window {
    show: Show,
    /// Which stage of the part the 3D view shows.
    stage: usize,
    /// Which statement of the part's outline is chosen, if one is.
    chosen: Option<usize>,
    /// True when the chosen statement's lines have yet to be brought into
    /// sight in the text and the program.
    unrevealed: bool,
    /// True when the 3D view shows the part's drawing with the stock.
    drawing: bool,
    /// Where each pane stands, and the tabs of each.
    panes: pane_grid::State<Tabs>,
    /// How the panes of a window on a project were last arranged, while
    /// this window is on none.
    arranged: Option<Arrangement>,
    /// How the window looks, and every colour that gives it.
    look: Look,
    palette: Palette,
    /// The colour of a role half typed in the look pane.
    typing: Option<look::Typing>,
    /// True when what the window remembers has changed since it was last
    /// taken to be written.
    changed: bool,
    /// Why the latest save of the file could not be read or planned, if so.
    fault: Option<Arc<LoadError>>,
    opened: Instant,
    /// When the frame before this one came.
    last: Instant,
    /// When the second being counted began.
    began: Instant,
    counting: Second,
    counted: Option<Second>,
    glass: Option<Glass>,
    /// The text the file holds, when it reads and could not be planned.
    unplanned: Option<Arc<Unplanned>>,
    /// What is kept while the project is changed from the window.
    edits: edit::Edits,
}

#[derive(Debug, Clone)]
enum Message {
    Frame(Instant),
    Glass(Glass),
    /// Choose this statement of the outline.
    Choose(usize),
    /// Choose the statement standing on this line of the text, from one.
    Line(usize),
    /// Choose the run that wrote this line of the program, from one.
    ProgramLine(usize),
    /// Show the part's drawing in the 3D view, or hide it.
    Drawing(bool),
    /// Bring this tab of a pane to the front.
    Tab(pane_grid::Pane, usize),
    /// Split the tab in front of a pane out into a pane of its own.
    SplitOut(pane_grid::Pane),
    /// Change how the window looks.
    Look(look::Act),
    /// A pane was picked up, or put down somewhere.
    Dragged(pane_grid::DragEvent),
    /// A divider between panes was moved.
    Resized(pane_grid::ResizeEvent),
    /// The file changed and planned cleanly.
    Reloaded(Arc<Part>),
    /// The file changed and could not be read or planned.
    Fault(Arc<LoadError>),
    /// The file changed to a text that reads and could not be planned.
    Unplanned(Arc<Unplanned>),
    /// Change the project, or take in a change that was tried.
    Edit(edit::Act),
}

impl Window {
    /// A window on `show`, looking as it is remembered to. A project
    /// opens with its last run chosen, and so with the stock as every run
    /// has left it.
    fn new(show: Show, remembered: Remembered) -> Self {
        let now = Instant::now();
        let project = matches!(show, Show::Part(_));
        // The panes of a window on no project stand as they first do, for
        // most have nothing to show.
        let arrangement = remembered
            .arrangement
            .clone()
            .filter(|_| project)
            .unwrap_or_else(|| Arrangement::first(project));
        let (stage, chosen) = match &show {
            Show::Solids(_) => (0, None),
            Show::Part(part) => {
                let last = part.stages.len().saturating_sub(1);
                let run = |e: &outline::Entry| e.placed.line == Line::Run && e.stage == Some(last);
                (last, part.outline.iter().position(run))
            }
        };
        Self {
            stage,
            chosen,
            unrevealed: true,
            drawing: remembered.drawing,
            panes: arrangement.state(),
            arranged: remembered.arrangement.filter(|_| !project),
            show,
            palette: remembered.look.palette(),
            look: remembered.look,
            typing: None,
            changed: false,
            fault: None,
            opened: now,
            last: now,
            began: now,
            counting: Second::default(),
            counted: None,
            glass: None,
            unplanned: None,
            edits: edit::Edits::default(),
        }
    }

    /// The part shown, if a project is.
    fn part(&self) -> Option<&Part> {
        match &self.show {
            Show::Part(part) => Some(part),
            Show::Solids(_) => None,
        }
    }

    /// What the window remembers of how it is looked at.
    fn remembered(&self) -> Remembered {
        Remembered {
            look: self.look.clone(),
            drawing: self.drawing,
            arrangement: match &self.show {
                Show::Part(_) => Arrangement::of(&self.panes),
                Show::Solids(_) => self.arranged.clone(),
            },
        }
    }

    /// The text that remembers the window, when what it remembers has
    /// changed since this was last asked.
    pub(crate) fn take_remembered(&mut self) -> Option<String> {
        std::mem::take(&mut self.changed).then(|| remembered::write(&self.remembered()))
    }

    /// The chosen statement, as the outline lists it.
    fn entry(&self) -> Option<&outline::Entry> {
        self.entries().get(self.chosen?)
    }

    /// Chooses a statement of the outline, and shows its stage if it has
    /// one. A statement the outline does not hold changes nothing.
    fn choose(&mut self, statement: usize) {
        let Some(entry) = self.entries().get(statement) else {
            return;
        };
        if let Some(stage) = entry.stage {
            self.stage = stage;
        }
        self.edits.chose();
        self.chosen = Some(statement);
        self.unrevealed = true;
    }

    /// The lines of the project's text the chosen statement stands on.
    fn lit_text(&self) -> Option<(usize, usize)> {
        self.entry().map(|e| (e.placed.first, e.placed.last))
    }

    /// The lines of the program the chosen run wrote.
    fn lit_program(&self) -> Option<(usize, usize)> {
        // The program shown is not that of a text that could not be planned.
        if self.unplanned.is_some() {
            return None;
        }
        let placed = &self.entry()?.placed;
        let program = self.part()?.program.as_ref().ok()?;
        let lines = program.runs.get(placed.index)?;
        (placed.line == Line::Run).then_some((lines.first, lines.last))
    }

    /// What is to be done to the widgets before the next frame: once after
    /// each change of what is chosen, it is brought into sight in the
    /// outline, the text and the program.
    fn operations(&mut self) -> Vec<Box<dyn Operation>> {
        let mut operations: Vec<Box<dyn Operation>> = Vec::new();
        operations.extend(self.keep_typing());
        if !std::mem::take(&mut self.unrevealed) {
            return operations;
        }
        if let Some(chosen) = self.chosen {
            let count = self.entries().len();
            operations.push(Box::new(lines::reveal(
                scrolled(Kind::Outline),
                move |high| outline::strip(chosen, count, high),
            )));
        }
        let lit = [
            (Kind::Text, self.lit_text()),
            (Kind::Program, self.lit_program()),
        ];
        for (kind, lit) in lit {
            if let Some((first, last)) = lit {
                operations.push(Box::new(lines::reveal(scrolled(kind), move |_| {
                    lines::strip(first, last)
                })));
            }
        }
        operations
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Choose(statement) => self.choose(statement),
            Message::Line(line) => {
                if let Some(statement) = outline::at_line(self.entries(), line) {
                    self.choose(statement);
                }
            }
            Message::ProgramLine(line) => {
                let planned = self.part().filter(|_| self.unplanned.is_none());
                let wrote = planned.and_then(|part| {
                    let run = part.program.as_ref().ok()?.run_at(line)?;
                    outline::run(&part.outline, run)
                });
                if let Some(statement) = wrote {
                    self.choose(statement);
                }
            }
            Message::Drawing(shown) => {
                self.drawing = shown;
                self.changed = true;
            }
            Message::Dragged(pane_grid::DragEvent::Dropped { pane, target }) => {
                match target {
                    // A pane put down on the middle of another is merged
                    // into it, and on its edge stands beside it.
                    pane_grid::Target::Pane(onto, pane_grid::Region::Center) => {
                        panes::merge(&mut self.panes, pane, onto);
                    }
                    _ => self.panes.drop(pane, target),
                }
                // A pane put down elsewhere is scrolled to its top again.
                self.unrevealed = true;
                self.changed = true;
            }
            Message::Dragged(_) => {}
            Message::Resized(pane_grid::ResizeEvent { split, ratio }) => {
                self.panes.resize(split, ratio);
                self.changed = true;
            }
            Message::Tab(pane, tab) => {
                if panes::show(&mut self.panes, pane, tab) {
                    // A pane that comes to the front is scrolled to its top.
                    self.unrevealed = true;
                    self.changed = true;
                }
            }
            Message::SplitOut(pane) => {
                if panes::split_out(&mut self.panes, pane).is_some() {
                    self.unrevealed = true;
                    self.changed = true;
                }
            }
            Message::Look(act) => {
                let before = self.look.clone();
                self.typing = self.look.act(act);
                if self.look != before {
                    self.palette = self.look.palette();
                    self.changed = true;
                }
            }
            Message::Reloaded(part) => {
                println!("reloaded: {}", part.name);
                self.fault = None;
                if matches!(self.show, Show::Part(_)) {
                    self.stage = self.stage.min(part.stages.len().saturating_sub(1));
                    self.read_again(part.text.text(), &part.outline);
                    self.unplanned = None;
                    self.show = Show::Part(part);
                    self.unrevealed = true;
                }
            }
            Message::Fault(fault) => {
                println!("fault: {fault}");
                if matches!(*fault, LoadError::Project(_)) {
                    self.unread();
                }
                self.fault = Some(fault);
            }
            Message::Unplanned(unplanned) => self.unplanned(unplanned),
            Message::Edit(act) => self.edit(act),
            Message::Glass(glass) => {
                println!("glass: {glass}");
                self.glass = Some(glass);
            }
            Message::Frame(now) => {
                let waited = now.duration_since(self.last).as_secs_f32() * 1000.0;
                self.last = now;
                self.counting.frames += 1;
                self.counting.longest = self.counting.longest.max(waited);
                if now.duration_since(self.began) >= Duration::from_secs(1) {
                    let second = std::mem::take(&mut self.counting);
                    println!(
                        "frames: {} in the last second, the longest wait {:.1} ms",
                        second.frames, second.longest
                    );
                    self.counted = Some(second);
                    self.began = now;
                }
            }
        }
    }

    /// What says a fault, or why a change was refused.
    fn said(&self, what: String) -> Element<'_, Message> {
        let palette = self.palette;
        container(text(what).wrapping(Wrapping::WordOrGlyph))
            .padding([6, 10])
            .width(Fill)
            .style(move |_| palette.faulted())
            .into()
    }

    /// The outline pane: the project's statements, then any fault in the
    /// file and why the last change was refused.
    fn outline(&self) -> Element<'_, Message> {
        let mut lines = column![].spacing(8);
        lines = match &self.show {
            Show::Part(_) => lines.push(outline::view(
                scrolled(Kind::Outline),
                self.entries(),
                self.chosen,
                self.palette,
            )),
            Show::Solids(_) => lines.push(no_project(self.palette)),
        };
        if let Some(fault) = &self.fault {
            lines = lines.push(self.said(fault.to_string()));
        }
        if let Some(said) = &self.edits.said {
            lines = lines.push(self.said(said.clone()));
        }
        lines.into()
    }

    /// The strip along the window's bottom: the project's file, a mark
    /// when it has a fault, and how the window itself is doing.
    fn status(&self) -> Element<'_, Message> {
        let palette = self.palette;
        let frames = match self.counted {
            Some(second) => format!(
                "{} frames a second, the longest wait {:.1} ms",
                second.frames, second.longest
            ),
            None => "counting frames".to_string(),
        };
        let glass = match &self.glass {
            Some(glass) => glass.to_string(),
            None => "asking for the glass".to_string(),
        };
        let small = |said: String| text(said).size(STATUS).wrapping(Wrapping::None);
        // The file goes by its own name here, without the folders it is in.
        let name = match &self.show {
            Show::Part(part) => Path::new(&part.name).file_name().map_or_else(
                || part.name.clone(),
                |name| name.to_string_lossy().into_owned(),
            ),
            Show::Solids(_) => "no project".to_string(),
        };
        let mut strip = row![small(name).font(Font::MONOSPACE).color(palette.text)]
            .spacing(14)
            .align_y(Center);
        if self.fault.is_some() {
            strip = strip.push(dot(palette.fault, true, palette));
        }
        strip = strip
            .push(space::horizontal())
            .push(small(frames))
            .push(small(glass));
        container(strip)
            .padding([4, 12])
            .width(Fill)
            .clip(true)
            .style(move |_| palette.status())
            .into()
    }

    /// The properties pane: what the chosen statement says.
    fn properties(&self) -> Element<'_, Message> {
        match self.part() {
            Some(_) => properties::view(self.entry(), self.edits.editing.as_ref(), self.palette),
            None => no_project(self.palette),
        }
    }

    /// The look pane: how the window looks, to change.
    fn look(&self) -> Element<'_, Message> {
        look::view(&self.look, self.typing.as_ref(), self.palette)
    }

    /// The text pane: the project's text as it was read, the chosen
    /// statement's lines lit.
    fn text(&self) -> Element<'_, Message> {
        let Some(part) = self.part() else {
            return no_project(self.palette);
        };
        let text = match &self.unplanned {
            Some(unplanned) => &unplanned.text,
            None => &part.text,
        };
        lines::view(
            scrolled(Kind::Text),
            text,
            self.lit_text(),
            self.palette,
            |line| outline::at_line(self.entries(), line).is_some(),
            Message::Line,
        )
    }

    /// The program pane: the project's program, the chosen run's lines
    /// lit, or why there is no program.
    fn program(&self) -> Element<'_, Message> {
        let Some(part) = self.part() else {
            return no_project(self.palette);
        };
        match &part.program {
            Ok(program) => lines::view(
                scrolled(Kind::Program),
                &program.text,
                self.lit_program(),
                self.palette,
                |line| program.run_at(line).is_some(),
                Message::ProgramLine,
            ),
            Err(why) => column![
                text(why.to_string())
                    .color(self.palette.fault)
                    .wrapping(Wrapping::WordOrGlyph),
                space::vertical()
            ]
            .into(),
        }
    }

    /// The 3D view pane.
    fn view_3d(&self) -> Element<'_, Message> {
        match &self.show {
            Show::Solids(shapes) => shader(viewport::Turning {
                shapes: shapes.clone(),
                seconds: self.last.duration_since(self.opened).as_secs_f32(),
                colours: self.palette.solids.map(palette::floats),
            })
            .width(Fill)
            .height(Fill)
            .into(),
            Show::Part(part) => shader(part::Showing {
                part,
                stage: self.stage,
                chosen: self.chosen,
                drawing: self.drawing,
                palette: self.palette,
                choose: Message::Choose,
            })
            .width(Fill)
            .height(Fill)
            .into(),
        }
    }

    /// The tabs at a pane's top, one to each kind of pane merged into it.
    /// One is pressed to bring its pane to the front. Among several, the
    /// one in front has a line under it.
    fn tabs(&self, pane: pane_grid::Pane, tabs: &Tabs) -> Element<'_, Message> {
        let palette = self.palette;
        let several = tabs.kinds.len() > 1;
        let mut strip = row![].spacing(2);
        for (at, kind) in tabs.kinds.iter().enumerate() {
            let front = *kind == tabs.shown();
            let word = text(kind.word().to_uppercase())
                .size(TAB)
                .font(STRONG)
                .wrapping(Wrapping::None);
            // The line lies along the bottom of the tab, as wide as its word.
            let line = container(
                container(space::horizontal().height(2))
                    .style(move |_| palette.under_tab(front && several)),
            )
            .padding([0, 8])
            .height(Fill)
            .align_y(iced::Bottom);
            strip = strip.push(stack![
                button(word)
                    .on_press(Message::Tab(pane, at))
                    .padding([6, 8])
                    .style(move |_, status| palette.tab(front, status)),
                line,
            ]);
        }
        // A pane too narrow for its tabs shows as many as it has room
        // for, and the rest are scrolled to.
        let unseen = scrollable::Scrollbar::new().width(0).scroller_width(0);
        scrollable(strip)
            .direction(scrollable::Direction::Horizontal(unseen))
            .into()
    }

    /// What stands at the right of a pane's top: for the 3D view the stage
    /// it shows and whether it shows the drawing, and for a pane with
    /// several tabs what splits the one in front out.
    fn controls(&self, pane: pane_grid::Pane, tabs: &Tabs) -> Element<'_, Message> {
        let palette = self.palette;
        let mut controls = row![].spacing(8).align_y(Center);
        if let (Kind::View, Show::Part(part)) = (tabs.shown(), &self.show) {
            // The view says which stage it shows, since the statement
            // chosen in the outline need not be the one that set it.
            if let Some(stage) = part.stages.get(self.stage) {
                controls = controls.push(
                    text(stage.label.as_str())
                        .size(STATUS)
                        .color(palette.quiet)
                        .wrapping(Wrapping::None),
                );
            }
            let shown = self.drawing;
            let word = row![
                dot(palette.accent, shown, palette),
                text("drawing").size(STATUS).wrapping(Wrapping::None)
            ]
            .spacing(6)
            .align_y(Center);
            controls = controls.push(
                button(word)
                    .on_press(Message::Drawing(!shown))
                    .padding([2, 8])
                    .style(move |_, status| palette.switch(shown, status)),
            );
        }
        if tabs.kinds.len() > 1 {
            controls = controls.push(
                button(text("split out").size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::SplitOut(pane))
                    .padding([2, 8])
                    .style(move |_, status| palette.small(true, status)),
            );
        }
        controls.into()
    }

    /// One pane of the grid: its tabs at the top, which it is dragged by
    /// the rest of, and under them the contents of the kind in front.
    fn pane(&self, pane: pane_grid::Pane, tabs: &Tabs) -> pane_grid::Content<'_, Message> {
        let palette = self.palette;
        let kind = tabs.shown();
        let body = match kind {
            Kind::Outline => self.outline(),
            Kind::Properties => self.properties(),
            Kind::Text => self.text(),
            Kind::Program => self.program(),
            Kind::Look => self.look(),
            Kind::View => self.view_3d(),
        };
        // A pane too narrow for both keeps its tabs and not what stands
        // at their right.
        let bar = pane_grid::TitleBar::new(self.tabs(pane, tabs))
            .controls(pane_grid::Controls::dynamic(
                self.controls(pane, tabs),
                space::horizontal().width(0),
            ))
            .always_show_controls()
            .padding([3, 6]);
        if kind == Kind::View {
            // Nothing stands between the 3D view and the glass but its
            // top, which is what the pane is dragged by.
            pane_grid::Content::new(body).title_bar(bar.style(move |_| palette.glass()))
        } else {
            pane_grid::Content::new(container(body).padding(iced::Padding {
                top: 4.0,
                right: INSIDE,
                bottom: INSIDE,
                left: INSIDE,
            }))
            .title_bar(bar)
            .style(move |_| palette.glass())
        }
    }

    /// The clouds behind the panes, if there are any.
    fn clouds(&self) -> Option<Element<'_, Message>> {
        if self.look.clouds == Clouds::None {
            return None;
        }
        let drifted = if self.look.drifting {
            self.last.duration_since(self.opened).as_secs_f32()
        } else {
            0.0
        };
        let sky = clouds::Sky {
            clouds: self.look.clouds,
            seconds: drifted,
            colours: self.palette.clouds.map(palette::floats),
            most: if self.look.theme().dark { 0.26 } else { 0.30 },
        };
        Some(shader(sky).width(Fill).height(Fill).into())
    }

    fn view(&self) -> Element<'_, Message> {
        let palette = self.palette;
        let grid = pane_grid(&self.panes, |pane, tabs, _| self.pane(pane, tabs))
            .spacing(GAP)
            .min_size(SMALLEST)
            .on_drag(Message::Dragged)
            .on_resize(GAP, Message::Resized)
            .style(move |_| palette.grid());
        let over = container(column![grid, self.status()].spacing(GAP)).padding(GAP);
        match self.clouds() {
            Some(clouds) => stack![clouds, over].into(),
            None => over.into(),
        }
    }
}

/// A small round mark: filled when `on`, and a ring otherwise.
fn dot<'a>(colour: iced::Color, on: bool, palette: Palette) -> Element<'a, Message> {
    container(iced::widget::Space::new().width(7).height(7))
        .style(move |_| container::Style {
            background: on.then_some(colour.into()),
            border: iced::border::rounded(4)
                .color(if on { colour } else { palette.quiet })
                .width(1),
            ..container::Style::default()
        })
        .into()
}

/// What a pane that shows something of a project says when there is none.
fn no_project<'a>(palette: Palette) -> Element<'a, Message> {
    column![text("no project").color(palette.quiet), space::vertical()].into()
}

/// The name the scrolling contents of a pane go by, for a pane of a kind
/// whose contents are scrolled to.
fn scrolled(kind: Kind) -> Id {
    Id::new(kind.word())
}

/// The size of the words the window's own text is written in, when
/// nothing says otherwise.
pub(crate) const WORDS: f32 = 13.0;

/// The size of the lines that say how the window itself is doing, and of
/// what stands at the right of a pane's top.
const STATUS: f32 = 11.0;

/// The size of a tab's word, and the letters it is written in.
const TAB: f32 = 11.0;
pub(crate) const STRONG: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..Font::DEFAULT
};

/// The width of the gap between two panes, and round them all.
const GAP: f32 = 8.0;

/// How far a pane's contents stand inside it.
const INSIDE: f32 = 10.0;

/// The least width and height a pane is resized to.
const SMALLEST: f32 = 120.0;

/// What a new frame waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// The display: one frame to each refresh of it.
    Display,
    /// Nothing: frames come as fast as they can be drawn.
    Free,
}

const SIZE: (f32, f32) = (1100.0, 720.0);

/// Opens the window and returns when it is closed. With a project's file
/// the window shows its outline, stock and paths, the last run's first, and
/// follows saves to that file; with none it shows two solids turning.
///
/// The window looks as it is remembered to and its panes stand where they
/// were left, unless `fresh`, when it opens as it first did.
pub fn run(pace: Pace, project: Option<&Path>, fresh: bool) -> Result<(), ViewError> {
    let (show, source) = match project {
        Some(path) => {
            let source = Source::open(path)?;
            (Show::Part(source.part()), Some(source))
        }
        None => (
            Show::Solids(Arc::new(Shapes(vec![Arc::new(solid::shape())]))),
            None,
        ),
    };
    let place = remembered::place();
    let remembered = match &place {
        Some(file) if !fresh => remembered::load(file),
        _ => Remembered::default(),
    };
    let saver = place.map(remembered::Saver::spawn);
    host::run(pace, show, source, remembered, saver).map_err(ViewError::Host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_math::P3;
    use bedev_project::{Fault, Placed, ProjectError};
    use bedev_verify::Finding;
    use lines::Numbered;
    use outline::Entry;
    use part::Stage;
    use program::{NoProgram, Program};

    fn entry(line: Line, name: Option<&str>, stage: Option<usize>) -> Entry {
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
            stage,
            found: Vec::new(),
        }
    }

    /// A part with a stock, a tool, then `runs` runs, and a stage for the
    /// blank and for each run. The stock stands on line 1 of its text and
    /// the tool on line 2; each run stands on two lines with a line that is
    /// no statement's before it, the first run on lines 4 and 5.
    fn fake_part(name: &str, runs: usize) -> Arc<Part> {
        let mut outline = vec![
            entry(Line::Stock, None, Some(0)),
            entry(Line::Tool, Some("T1"), None),
        ];
        outline[1].placed.first = 2;
        outline[1].placed.last = 2;
        outline.extend((0..runs).map(|run| {
            let mut entry = entry(Line::Run, None, Some(run + 1));
            entry.placed.index = run;
            entry.placed.first = 4 + 3 * run;
            entry.placed.last = 5 + 3 * run;
            entry
        }));
        Arc::new(Part {
            name: name.to_string(),
            text: Numbered::default(),
            program: Err(NoProgram::Machine),
            shapes: Arc::new(Shapes(Vec::new())),
            stages: (0..=runs)
                .map(|i| Stage {
                    label: format!("stage {i}"),
                    drawn: Vec::new(),
                })
                .collect(),
            drawing: drawing::Drawing::default(),
            outline,
            centre: [0.0; 3],
            reach: 1.0,
        })
    }

    fn opened(show: Show) -> Window {
        Window::new(show, Remembered::default())
    }

    fn shown(window: &Window) -> &Arc<Part> {
        match &window.show {
            Show::Part(part) => part,
            Show::Solids(_) => panic!("the window shows no part"),
        }
    }

    #[test]
    fn a_project_opens_on_its_last_run() {
        let window = opened(Show::Part(fake_part("a.part", 2)));
        assert_eq!((window.stage, window.chosen), (2, Some(3)));

        let none = opened(Show::Part(fake_part("a.part", 0)));
        assert_eq!((none.stage, none.chosen), (0, None));
    }

    #[test]
    fn choosing_a_run_shows_its_stage_and_the_stock_shows_the_blank() {
        let mut window = opened(Show::Part(fake_part("a.part", 2)));

        window.update(Message::Choose(2));
        assert_eq!((window.stage, window.chosen), (1, Some(2)));

        window.update(Message::Choose(0));
        assert_eq!((window.stage, window.chosen), (0, Some(0)));

        window.update(Message::Choose(3));
        assert_eq!((window.stage, window.chosen), (2, Some(3)));
    }

    #[test]
    fn choosing_anything_else_leaves_the_stage() {
        let mut window = opened(Show::Part(fake_part("a.part", 2)));
        window.update(Message::Choose(2));

        window.update(Message::Choose(1));
        assert_eq!((window.stage, window.chosen), (1, Some(1)));

        // A statement the outline does not hold is not chosen.
        window.update(Message::Choose(9));
        assert_eq!((window.stage, window.chosen), (1, Some(1)));
    }

    #[test]
    fn with_no_project_nothing_is_chosen() {
        let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
        window.update(Message::Choose(0));
        assert_eq!((window.stage, window.chosen), (0, None));
    }

    #[test]
    fn the_drawing_is_shown_until_it_is_hidden_and_hiding_it_chooses_nothing() {
        let mut window = opened(Show::Part(fake_part("a.part", 2)));
        assert!(window.drawing);
        window.update(Message::Drawing(false));
        assert!(!window.drawing);
        assert_eq!((window.stage, window.chosen), (2, Some(3)));
        window.update(Message::Drawing(true));
        assert!(window.drawing);
    }

    #[test]
    fn reload_keeps_stage_clamps_when_fewer_and_clears_fault() {
        let initial = fake_part("a.part", 2);
        let mut window = opened(Show::Part(initial.clone()));
        window.update(Message::Choose(2));

        // A fault records the message and leaves the shown part untouched.
        let err = Arc::new(LoadError::Project(ProjectError {
            line: 7,
            fault: Fault::Missing("lift"),
        }));
        window.update(Message::Fault(err));
        assert!(window.fault.is_some());
        assert!(Arc::ptr_eq(shown(&window), &initial));
        assert_eq!(window.stage, 1);

        // Reloading with the same stage count keeps stage 1 and clears the fault.
        let same = fake_part("a.part", 2);
        window.update(Message::Reloaded(same.clone()));
        assert!(window.fault.is_none());
        assert!(Arc::ptr_eq(shown(&window), &same));
        assert_eq!((window.stage, window.chosen), (1, Some(2)));

        // Moving to stage 2 then reloading with only 2 stages clamps to
        // stage 1, and the second run, which is gone, is no longer chosen.
        window.update(Message::Choose(3));
        let shorter = fake_part("a.part", 1);
        window.update(Message::Reloaded(shorter.clone()));
        assert!(Arc::ptr_eq(shown(&window), &shorter));
        assert_eq!((window.stage, window.chosen), (1, None));
    }

    #[test]
    fn reload_keeps_the_chosen_statement_where_it_now_stands() {
        let mut window = opened(Show::Part(fake_part("a.part", 2)));
        window.update(Message::Choose(1));

        // A statement written above the tool moves it down the outline.
        let mut moved = fake_part("a.part", 2).outline.clone();
        moved.insert(0, entry(Line::Units, None, None));
        let part = Arc::new(Part {
            outline: moved,
            ..unshared(fake_part("a.part", 2))
        });
        window.update(Message::Reloaded(part));
        assert_eq!((window.stage, window.chosen), (2, Some(2)));

        // The tool renamed is a statement the outline no longer holds.
        let mut renamed = fake_part("a.part", 2).outline.clone();
        renamed[1] = entry(Line::Tool, Some("T2"), None);
        let part = Arc::new(Part {
            outline: renamed,
            ..unshared(fake_part("a.part", 2))
        });
        window.update(Message::Reloaded(part));
        assert_eq!((window.stage, window.chosen), (2, None));
    }

    fn unshared(part: Arc<Part>) -> Part {
        Arc::try_unwrap(part).expect("the part is held once")
    }

    /// A part like [`fake_part`]'s with a program: two lines of the
    /// machine's own, then ten lines for each run, then two more of the
    /// machine's.
    fn programmed(name: &str, runs: usize) -> Arc<Part> {
        let wrote = (0..runs).map(|run| bedev_project::Lines {
            first: 3 + 10 * run,
            last: 12 + 10 * run,
        });
        Arc::new(Part {
            program: Ok(Program {
                text: Numbered::default(),
                runs: wrote.collect(),
            }),
            ..unshared(fake_part(name, runs))
        })
    }

    #[test]
    fn pressing_a_line_of_the_text_chooses_the_statement_standing_on_it() {
        let mut window = opened(Show::Part(fake_part("a.part", 2)));
        assert_eq!(window.lit_text(), Some((7, 8)));

        // Either line of the first run chooses it and shows its stage.
        for line in [4, 5] {
            window.update(Message::Choose(0));
            window.update(Message::Line(line));
            assert_eq!((window.stage, window.chosen), (1, Some(2)));
            assert_eq!(window.lit_text(), Some((4, 5)));
        }

        // The tool's line chooses the tool and leaves the stage.
        window.update(Message::Line(2));
        assert_eq!((window.stage, window.chosen), (1, Some(1)));
        assert_eq!(window.lit_text(), Some((2, 2)));

        // A line that is no statement's, between statements or past the
        // end of the text, chooses nothing and changes nothing.
        for line in [0, 3, 6, 9, 100] {
            window.update(Message::Line(line));
            assert_eq!((window.stage, window.chosen), (1, Some(1)));
        }

        window.update(Message::Line(1));
        assert_eq!((window.stage, window.chosen), (0, Some(0)));
    }

    #[test]
    fn pressing_a_line_of_the_program_chooses_the_run_that_wrote_it() {
        let mut window = opened(Show::Part(programmed("a.part", 2)));
        assert_eq!(window.lit_program(), Some((13, 22)));

        // The first and last lines a run wrote choose it.
        for (line, stage, chosen) in [(3, 1, 2), (12, 1, 2), (13, 2, 3), (22, 2, 3)] {
            window.update(Message::Choose(1));
            window.update(Message::ProgramLine(line));
            assert_eq!((window.stage, window.chosen), (stage, Some(chosen)));
        }
        assert_eq!(window.lit_text(), Some((7, 8)));
        assert_eq!(window.lit_program(), Some((13, 22)));

        // The machine's own lines, and lines the program does not have,
        // choose nothing and change nothing.
        window.update(Message::ProgramLine(4));
        for line in [0, 1, 2, 23, 24, 100] {
            window.update(Message::ProgramLine(line));
            assert_eq!((window.stage, window.chosen), (1, Some(2)));
        }

        // Only a run lights lines of the program.
        window.update(Message::Choose(1));
        assert_eq!(window.lit_program(), None);
        window.update(Message::Choose(0));
        assert_eq!(window.lit_program(), None);
    }

    #[test]
    fn a_part_with_no_program_lights_and_chooses_nothing_by_it() {
        let mut window = opened(Show::Part(fake_part("a.part", 2)));
        assert_eq!(window.lit_program(), None);
        window.update(Message::ProgramLine(5));
        assert_eq!((window.stage, window.chosen), (2, Some(3)));

        let mut none = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
        none.update(Message::Line(1));
        none.update(Message::ProgramLine(1));
        assert_eq!((none.stage, none.chosen), (0, None));
        assert_eq!((none.lit_text(), none.lit_program()), (None, None));
    }

    #[test]
    fn the_chosen_lines_are_brought_into_sight_once_after_each_choice() {
        let mut window = opened(Show::Part(programmed("a.part", 2)));
        // A window opens with its last run to show in the outline and in
        // both texts.
        assert_eq!(window.operations().len(), 3);
        assert!(window.operations().is_empty());

        // The tool stands in the text and wrote nothing of the program.
        window.update(Message::Line(2));
        assert_eq!(window.operations().len(), 2);
        assert!(window.operations().is_empty());

        // A press that chooses nothing brings nothing into sight.
        window.update(Message::Line(3));
        assert!(window.operations().is_empty());

        window.update(Message::ProgramLine(3));
        assert_eq!(window.operations().len(), 3);

        // A pane that is put down elsewhere has lost where it was scrolled.
        let panes: Vec<_> = window.panes.iter().map(|(pane, _)| *pane).collect();
        window.update(Message::Dragged(pane_grid::DragEvent::Dropped {
            pane: panes[0],
            target: pane_grid::Target::Pane(
                panes[1],
                pane_grid::Region::Edge(pane_grid::Edge::Top),
            ),
        }));
        assert_eq!(window.operations().len(), 3);

        // The lines may stand elsewhere once the file is read again.
        window.update(Message::Reloaded(programmed("a.part", 2)));
        assert_eq!(window.operations().len(), 3);
        assert!(window.operations().is_empty());
    }

    #[test]
    fn reload_keeps_the_chosen_run_and_lights_where_it_now_stands() {
        let mut window = opened(Show::Part(programmed("a.part", 2)));
        window.update(Message::ProgramLine(5));
        assert_eq!((window.stage, window.chosen), (1, Some(2)));

        // A line written at the top of the text moves every statement down
        // it, and a longer first line of the program every run down that.
        let mut part = unshared(programmed("a.part", 2));
        for entry in &mut part.outline {
            entry.placed.first += 1;
            entry.placed.last += 1;
        }
        if let Ok(program) = &mut part.program {
            for run in &mut program.runs {
                run.first += 4;
                run.last += 4;
            }
        }
        window.update(Message::Reloaded(Arc::new(part)));
        assert_eq!((window.stage, window.chosen), (1, Some(2)));
        assert_eq!(window.lit_text(), Some((5, 6)));
        assert_eq!(window.lit_program(), Some((7, 16)));
    }

    /// Every kind of pane a window holds, in the order of their words.
    fn kinds(window: &Window) -> Vec<Kind> {
        let tabs = window.panes.iter().flat_map(|(_, tabs)| tabs.kinds.clone());
        let mut kinds: Vec<Kind> = tabs.collect();
        kinds.sort_by_key(|kind| kind.word());
        kinds
    }

    #[test]
    fn a_window_opens_the_panes_that_have_something_to_show() {
        let project = opened(Show::Part(fake_part("a.part", 1)));
        assert_eq!(
            kinds(&project),
            [
                Kind::View,
                Kind::Look,
                Kind::Outline,
                Kind::Program,
                Kind::Properties,
                Kind::Text
            ]
        );
        let none = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
        assert_eq!(kinds(&none), [Kind::View, Kind::Look, Kind::Outline]);
    }

    /// The pane of a window that holds a kind.
    fn holding(window: &Window, kind: Kind) -> pane_grid::Pane {
        let found = window
            .panes
            .iter()
            .find(|(_, tabs)| tabs.kinds.contains(&kind));
        *found.expect("the kind is in the window").0
    }

    fn dropped(pane: pane_grid::Pane, onto: pane_grid::Pane, region: pane_grid::Region) -> Message {
        Message::Dragged(pane_grid::DragEvent::Dropped {
            pane,
            target: pane_grid::Target::Pane(onto, region),
        })
    }

    #[test]
    fn panes_are_merged_shown_and_split_out_and_what_is_chosen_stays() {
        let mut window = opened(Show::Part(programmed("a.part", 2)));
        window.operations();
        let (text, program) = (
            holding(&window, Kind::Text),
            holding(&window, Kind::Program),
        );

        // Dropped on the middle of the text, the program is a tab of its
        // pane and in front.
        window.update(dropped(program, text, pane_grid::Region::Center));
        assert_eq!(window.panes.len(), 4);
        assert_eq!(window.panes.get(text).map(Tabs::shown), Some(Kind::Program));
        assert_eq!(window.operations().len(), 3);

        // The text's tab pressed brings it to the front, and what comes
        // to the front has the chosen lines brought into sight.
        window.update(Message::Tab(text, 0));
        assert_eq!(window.panes.get(text).map(Tabs::shown), Some(Kind::Text));
        assert_eq!(window.operations().len(), 3);
        window.update(Message::Tab(text, 0));
        assert!(window.operations().is_empty());

        // Split out, the text is a pane of its own again.
        window.update(Message::SplitOut(text));
        assert_eq!(window.panes.len(), 5);
        assert_eq!(kinds(&window).len(), Kind::ALL.len());
        assert_ne!(
            holding(&window, Kind::Text),
            holding(&window, Kind::Program)
        );
        window.update(Message::SplitOut(text));
        assert_eq!(window.panes.len(), 5);

        // Dropped on an edge, a pane stands beside the other.
        let (text, program) = (
            holding(&window, Kind::Text),
            holding(&window, Kind::Program),
        );
        let edge = pane_grid::Region::Edge(pane_grid::Edge::Left);
        window.update(dropped(program, text, edge));
        assert_eq!(window.panes.len(), 5);
        assert_eq!((window.stage, window.chosen), (2, Some(3)));
    }

    #[test]
    fn a_window_opens_as_it_is_remembered_and_remembers_what_changes() {
        let mut first = opened(Show::Part(fake_part("a.part", 2)));
        // Nothing has changed, so there is nothing to write.
        assert_eq!(first.take_remembered(), None);
        first.update(Message::Choose(1));
        assert_eq!(first.take_remembered(), None);

        let (text, look) = (holding(&first, Kind::Text), holding(&first, Kind::Look));
        first.update(dropped(look, text, pane_grid::Region::Center));
        first.update(Message::Look(look::Act::Theme(6)));
        first.update(Message::Look(look::Act::Clouds(Clouds::Glows)));
        first.update(Message::Look(look::Act::Typed(
            palette::Role::Fault,
            "#00ff00".to_string(),
        )));
        first.update(Message::Drawing(false));
        let written = first.take_remembered().expect("the window has changed");
        assert_eq!(first.take_remembered(), None);
        // A colour typed again as it stands changes nothing.
        first.update(Message::Look(look::Act::Typed(
            palette::Role::Fault,
            "#00ff00".to_string(),
        )));
        assert_eq!(first.take_remembered(), None);

        let remembered = remembered::read(&written).expect("what is written reads");
        let again = Window::new(Show::Part(fake_part("b.part", 1)), remembered.clone());
        assert_eq!(Arrangement::of(&again.panes), Arrangement::of(&first.panes));
        assert_eq!(again.look, first.look);
        assert_eq!(again.palette, first.palette);
        assert_eq!(again.palette.fault, iced::Color::from_rgb8(0, 255, 0));
        assert!(!again.drawing);
        assert_eq!(again.remembered(), remembered);

        // A window on no project looks as remembered, opens its panes as
        // it first does, and keeps the arrangement it does not show.
        let mut none = Window::new(
            Show::Solids(Arc::new(Shapes(Vec::new()))),
            remembered.clone(),
        );
        assert_eq!(kinds(&none), [Kind::View, Kind::Look, Kind::Outline]);
        assert_eq!(none.palette, first.palette);
        none.update(Message::Look(look::Act::Drift(false)));
        let kept = remembered::read(&none.take_remembered().expect("the look has changed"));
        let kept = kept.expect("what is written reads");
        assert_eq!(kept.arrangement, remembered.arrangement);
        assert!(!kept.look.drifting);
    }

    const TEXT: &str = "units mm
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Skim(origin=0 0 -2, normal=0 0 1, u=1 0 0)
curve Outer Loop(frame=Skim
    0 0
    60 0
    60 60
    0 60
)
surface Deck Region(loop=Outer)
frame Floor(origin=0 0 -5, normal=0 0 1, u=1 0 0)
surface Pit Region(loop=Outer)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb, stepdown=5,
           feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    #[test]
    fn findings_are_marked_on_the_run_they_were_found_on() {
        let project = bedev_project::Project::read(TEXT).unwrap();
        let stage = |label: &str| Stage {
            label: label.to_string(),
            drawn: Vec::new(),
        };
        let stages = [stage("blank"), stage("Face Deck"), stage("Pocket Pit")];
        let grew = Finding::Grew {
            at: P3::new(1.0, 2.0, 3.0),
        };
        let found = [Vec::new(), vec![grew, grew]];
        let outline = outline::entries(&project, &stages, &found);

        assert_eq!(outline.len(), project.statements.len());
        let runs: Vec<_> = outline
            .iter()
            .filter(|e| e.placed.line == Line::Run)
            .map(|e| (e.placed.first, e.label.as_deref(), e.stage, e.found.len()))
            .collect();
        assert_eq!(
            runs,
            [
                (2, Some("Face Deck"), Some(1), 0),
                (17, Some("Pocket Pit"), Some(2), 2),
            ]
        );
        // Nothing is found on a statement that is not a run, and only the
        // stock shows a stage besides.
        for entry in outline.iter().filter(|e| e.placed.line != Line::Run) {
            assert!(entry.found.is_empty());
            assert_eq!(entry.stage.is_some(), entry.placed.line == Line::Stock);
        }
    }
}
