//! The window. Holds no state of its own. Nothing in the core may depend on it.

mod adding;
mod chrome;
mod clouds;
mod drawing;
mod edit;
mod file;
mod glass;
mod host;
mod import;
mod kinds;
mod ladder;
mod lines;
mod look;
mod measure;
mod outline;
mod palette;
mod panes;
mod part;
mod play;
mod program;
mod properties;
mod remembered;
mod report;
mod revolved;
mod scene;
mod solid;
mod theme;
mod viewport;
mod views;
mod watch;
mod write;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bedev_project::{Line, PlanError, ProjectError};
use bedev_stock::StockError;
use iced::advanced::widget::{Id, Operation};
use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, pane_grid, responsive, row, scrollable, shader, slider, space,
    stack, text,
};
use iced::{Center, Element, Fill, Font};

use clouds::Clouds;
use ladder::Ladder;
use look::Look;
use palette::Palette;
use panes::{Arrangement, Kind, Tabs};
use part::Part;
use play::Playhead;
use remembered::Remembered;
use report::{Checked, Mark};
use scene::Shapes;
use watch::{Faulted, LoadError, Source, Unplanned};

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
}

impl std::fmt::Display for ViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ViewError::Host(e) => write!(f, "the window could not run: {e}"),
            ViewError::File(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Project(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Stock(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Plan(path, e) => write!(f, "{}: {e}", path.display()),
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

/// Duration a viewport toast stays at full opacity, in seconds.
const TOAST_HOLD: f32 = 1.0;

/// Duration a viewport toast takes to fade out, in seconds.
const TOAST_FADE: f32 = 0.6;

/// A brief informational pill flashed over the 3D viewport.
#[derive(Debug, Clone, PartialEq)]
struct Toast {
    text: String,
    elapsed: f32,
}

impl Toast {
    fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            elapsed: 0.0,
        }
    }

    /// Current opacity in `[0, 1]`: full during [`TOAST_HOLD`], then smooth
    /// quadratic ease-out over [`TOAST_FADE`].
    fn alpha(&self) -> f32 {
        if self.elapsed <= TOAST_HOLD {
            1.0
        } else {
            let u = ((self.elapsed - TOAST_HOLD) / TOAST_FADE).clamp(0.0, 1.0);
            (1.0 - u) * (1.0 - u)
        }
    }

    /// Advances the toast by `dt` seconds. Returns true once fully faded.
    fn step(&mut self, dt: f32) -> bool {
        self.elapsed += dt.max(0.0);
        self.elapsed >= TOAST_HOLD + TOAST_FADE
    }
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
    /// Which sections of the grouped outline are collapsed.
    collapsed: outline::Collapsed,
    /// Active surface retarget mode for a run, if one is in progress.
    retarget: Option<properties::Retarget>,
    /// Brief fading notice flashed over the 3D viewport (e.g. "nothing to undo").
    toast: Option<Toast>,
    /// The kinds of pane the chosen statement has yet to be brought into
    /// sight in. One that is behind another waits until it is in front.
    unrevealed: Vec<Kind>,
    /// How far what each pane shows is scrolled.
    places: lines::Places,
    /// True when a pane has come to stand where another was, and what is
    /// in sight has yet to be scrolled to where it was.
    replaced: bool,
    /// Where the 3D eye looks from, and how many times the window has set it
    /// directly (presets, normal, saved views, nudges).
    aim: views::Aim,
    aim_epoch: u64,
    /// Active smooth transition of the 3D camera, if one is running.
    glide: Option<views::Glide>,
    /// Camera orbit nudge increment, in degrees.
    nudge: f32,
    /// Half-typed nudge increment while being edited in the views overlay.
    nudge_draft: Option<String>,
    /// Which layers of the 3D view are shown.
    layers: views::Layers,
    /// Custom camera views named and saved by the user.
    saved_views: Vec<views::Saved>,
    /// True when the Views & Layers overlay is open over the 3D view.
    views_open: bool,
    /// Name being typed for a custom view to save.
    view_draft: String,
    /// Drawing item currently under the cursor in the 3D view.
    hovered: Option<views::Hover>,
    /// Where each visible pane stands, and the tabs of each.
    panes: pane_grid::State<Tabs>,
    /// The full arrangement including hidden panes, kept in sync with `panes`.
    layout: Arrangement,
    /// Which non-view panes are hidden by the user.
    hidden: panes::Hidden,
    /// When true, Properties auto-collapses when nothing is chosen and
    /// re-opens when a statement is selected.
    auto_properties: bool,
    /// True while Properties is temporarily hidden due to empty selection.
    properties_auto_hidden: bool,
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
    /// How many runs of the text the file holds are planned, and of how
    /// many, while they are being planned.
    planning: Option<(usize, usize)>,
    /// The text the file holds, when it reads and is not planned: it is
    /// being planned, or could not be.
    unplanned: Option<Arc<Unplanned>>,
    /// The text the file holds, when it does not read.
    faulty: Option<Arc<lines::Numbered>>,
    /// What is kept while the project is changed from the window.
    edits: edit::Edits,
    /// The statement being put into the project, until it is.
    adding: Option<adding::Adding>,
    /// Where along the run of the stage shown the 3D view is looking. A
    /// stage that is no run's has none.
    head: Option<Playhead>,
    /// Which of the speeds a run is played at.
    speed: usize,
    /// The ladders of the runs that have been played, the latest last.
    ladders: Vec<Ladder>,
    /// The part's shapes, and after them the blocks of the shown run's
    /// ladder that are handed to the graphics card. Nothing while the
    /// part's shapes are all there is to draw from.
    shapes: Option<Arc<Shapes>>,
    /// A ladder that has yet to be asked for.
    asked: Option<ladder::Job>,
    /// The pane that was last pressed, if one has been.
    pressed: Option<pane_grid::Pane>,
    /// What checking says of the part, as far as it is known.
    checked: Option<Arc<Checked>>,
    /// The place marked in the 3D view, if one is.
    marked: Option<bedev_math::P3>,
    /// The projects last opened, the latest first.
    recent: Vec<PathBuf>,
    /// What has yet to be asked for of a file.
    want: Option<file::Want>,
    /// How the STEP file that was picked is to be imported, until it is.
    importing: Option<import::Importing>,
    /// What is being done of what was asked for of a file, while it is:
    /// nothing said while the person is asked for a file.
    filing: Option<String>,
    /// Why what was last asked for of a file was not done.
    unopened: Option<Arc<file::FileError>>,
    /// The file the program was last written to, while the program is still
    /// the one that was written.
    wrote: Option<PathBuf>,
    /// Confirmation warning when `save…` is clicked while checks are running
    /// or have findings/touches/leftover.
    save_guard: Option<String>,
    /// Last active playhead G-code line revealed in the Program pane.
    last_program_line: Option<usize>,
    /// True when custom borderless window chrome is active (Windows).
    custom_chrome: bool,
    /// True while the OS window is maximized (switches the maximize/restore icon).
    maximized: bool,
    /// True while the cursor hovers the maximize button under `HTMAXBUTTON`.
    max_hovered: bool,
    /// Pending window caption action to execute in the host.
    chrome_act: Option<chrome::Act>,
    /// What the import the project came from could not say of the model.
    unsaid: Vec<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Frame(Instant),
    Glass(Glass),
    /// Choose this statement of the outline.
    Choose(usize),
    /// Toggle a collapsible section in the outline.
    ToggleGroup(outline::Group),
    /// Expand or collapse every section in the outline.
    SetAllGroups(bool),
    /// Show, bring to front, or hide a pane from the top bar.
    TogglePane(Kind),
    /// Toggle auto-collapsing Properties on empty selection.
    ToggleAutoProperties,
    /// Clear the active choice (from empty-viewport click or Escape).
    ClearChoice,
    /// Begin or cancel retargeting a run to another surface.
    Retarget(Option<properties::Retarget>),
    /// Choose the statement standing on this line of the text, from one.
    Line(usize),
    /// Choose the run that wrote this line of the program, from one.
    ProgramLine(usize),
    /// Camera movement, named/saved views, layer toggles and 3D hover.
    View(views::Act),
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
    /// The file changed to a text that does not read.
    Unread(Arc<lines::Numbered>),
    /// The part of a text that reads, with nothing planned, for a project
    /// no text of which has been planned.
    Bare(Arc<Part>),
    /// Choose the statement of the part shown that something drawn in the
    /// 3D view is of, or `None` when empty background is clicked.
    Pick(Option<usize>),
    /// Change the project, or take in a change that was tried.
    Edit(edit::Act),
    /// Say a statement that is to be put into the project, or put it in.
    Add(adding::Act),
    /// Move the playhead, or play.
    Play(play::Act),
    /// Play at the next of the speeds.
    Faster,
    /// A rung of a run's ladder was made, or could not be.
    Made(Arc<ladder::Made>),
    /// The runs of the text the file holds are being planned.
    Planning(watch::Planning),
    /// The program was written to this file.
    Wrote(PathBuf),
    /// This STEP file was picked to be imported.
    Picked(PathBuf),
    /// Say how the STEP file that was picked is to be imported, or import
    /// it.
    Import(import::Act),
    /// A pane was pressed.
    Pressed(pane_grid::Pane),
    /// More of what checking says of a part is known.
    Checked(Arc<Checked>),
    /// Show where something was found.
    Mark(Mark),
    /// Bring a kind of pane to the front of the pane it is a tab of.
    Front(Kind),
    /// Window caption action (minimize, maximize/restore, close).
    Chrome(chrome::Act),
    /// Open a project, make one or import one.
    File(file::Want),
    /// Write the program to a file (prompts if checks are running or found issues).
    SaveProgram,
    /// Write the program despite a check warning.
    ConfirmSaveProgram,
    /// Dismiss the program save warning.
    CancelSaveProgram,
    /// What was asked for of a file is being done, or came to nothing.
    Filing(Option<String>),
    /// A project was opened: its part, its file, and what an import
    /// could not say of it.
    Opened(Arc<Part>, PathBuf, Arc<[String]>),
    /// What was asked for of a file could not be done.
    Unopened(Arc<file::FileError>),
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
            Show::Part(part) => Self::last_of(part),
        };
        let head = match &show {
            Show::Solids(_) => None,
            Show::Part(part) => Self::head_of(part, stage),
        };
        let hidden = remembered.hidden;
        let auto_properties = remembered.auto_properties;
        let properties_auto_hidden =
            project && auto_properties && chosen.is_none() && !hidden.is(Kind::Properties);
        let mut eff_hidden = hidden;
        if properties_auto_hidden {
            eff_hidden.set(Kind::Properties, true);
        }
        let visible = arrangement
            .visible(eff_hidden)
            .unwrap_or_else(|| arrangement.clone());
        Self {
            head,
            speed: play::FIRST_SPEED,
            ladders: Vec::new(),
            shapes: None,
            asked: None,
            pressed: None,
            checked: None,
            marked: None,
            recent: remembered.recent,
            want: None,
            importing: None,
            filing: None,
            unopened: None,
            wrote: None,
            save_guard: None,
            last_program_line: None,
            custom_chrome: false,
            maximized: false,
            max_hovered: false,
            chrome_act: None,
            unsaid: Vec::new(),
            stage,
            chosen,
            collapsed: outline::Collapsed::default(),
            retarget: None,
            toast: None,
            unrevealed: Kind::LIT.to_vec(),
            places: lines::Places::default(),
            replaced: false,
            aim: views::Aim::default(),
            aim_epoch: 0,
            glide: None,
            nudge: remembered.nudge,
            nudge_draft: None,
            layers: remembered.layers,
            saved_views: remembered.saved_views,
            views_open: false,
            view_draft: String::new(),
            hovered: None,
            panes: visible.state(),
            layout: arrangement,
            hidden,
            auto_properties,
            properties_auto_hidden,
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
            planning: None,
            unplanned: None,
            faulty: None,
            edits: edit::Edits::default(),
            adding: None,
        }
    }

    /// Takes in a fault in the project's file, with what of the file
    /// there is to show.
    pub(crate) fn faulted(&mut self, faulted: Faulted) {
        if let Some(part) = faulted.bare {
            self.update(Message::Bare(part));
        }
        if let Some(read) = faulted.read {
            self.update(Message::Unplanned(read));
        }
        self.update(Message::Fault(faulted.why));
        if let Some(text) = faulted.unread {
            self.update(Message::Unread(text));
        }
    }

    /// Counts the frames and the waits between them from `now` on.
    fn count_from(&mut self, now: Instant) {
        (self.last, self.began) = (now, now);
        self.counting = Second::default();
    }

    /// What a kind of pane says over what it shows while the file has a
    /// fault, or its runs are being planned, when what it shows is not what
    /// the file holds.
    fn stale(&self, kind: Kind) -> Option<Cow<'static, str>> {
        if let Some((done, of)) = self.planning {
            let planned = matches!(kind, Kind::View | Kind::Program | Kind::Report);
            return planned.then(|| format!("planning the runs: {done} of {of}").into());
        }
        let fault = self.fault.as_deref()?;
        let part = self.part()?;
        // The statements shown are not those of the text the file holds.
        let unread = matches!(fault, LoadError::Project(_) | LoadError::File(_));
        let said = match kind {
            Kind::Look => false,
            Kind::Outline | Kind::Properties => unread,
            // A text that does not read is shown as the file holds it.
            Kind::Text => unread && self.faulty.is_none(),
            Kind::View | Kind::Report => true,
            // A part with nothing planned has no program, and says so.
            Kind::Program => !part.bare,
        };
        let never = part.bare && !unread;
        said.then_some(if never { UNPLANNED } else { STALE }.into())
    }

    /// The statement chosen, as the part shown lists it: while the text
    /// listed could not be planned, the part is of another.
    fn chosen_drawn(&self) -> Option<usize> {
        match (&self.unplanned, self.part()) {
            (Some(unplanned), Some(part)) => {
                outline::again(&unplanned.outline, self.chosen?, &part.outline)
            }
            _ => self.chosen,
        }
    }

    /// A part's last stage, and the run that left it, if a run did.
    fn last_of(part: &Part) -> (usize, Option<usize>) {
        let last = part.stages.len().saturating_sub(1);
        let run = |e: &outline::Entry| e.placed.line == Line::Run && e.stage == Some(last);
        (last, part.outline.iter().position(run))
    }

    /// Shows a project that was opened in the place of what was shown.
    /// What was chosen, played, changed and found is of the project that
    /// is gone, and goes with it; how the window is looked at stays.
    fn opened(&mut self, part: Arc<Part>, path: PathBuf, unsaid: &[String]) {
        println!("opened: {}", part.name);
        // A window that was on no project takes the panes of one that is.
        if matches!(self.show, Show::Solids(_)) {
            let arrangement = self.arranged.take();
            self.layout = arrangement.unwrap_or_else(|| Arrangement::first(true));
        }
        (self.stage, self.chosen) = Self::last_of(&part);
        self.properties_auto_hidden =
            self.auto_properties && self.chosen.is_none() && !self.hidden.is(Kind::Properties);
        self.rebuild_panes();
        self.collapsed = outline::Collapsed::default();
        self.retarget = None;
        self.toast = None;
        self.head = Self::head_of(&part, self.stage);
        self.show = Show::Part(part);
        self.ladders.clear();
        self.shapes = None;
        self.asked = None;
        self.checked = None;
        self.marked = None;
        self.fault = None;
        self.planning = None;
        self.wrote = None;
        self.save_guard = None;
        self.last_program_line = None;
        self.unplanned = None;
        self.faulty = None;
        self.edits = edit::Edits::default();
        self.adding = None;
        self.unrevealed = Kind::LIT.to_vec();
        self.places = lines::Places::default();
        self.replaced = true;
        self.filing = None;
        self.importing = None;
        self.unopened = None;
        self.hovered = None;
        self.unsaid = unsaid.to_vec();
        remembered::note(&mut self.recent, path);
        self.changed = true;
        // What an import could not say is what the person reads first.
        if !self.unsaid.is_empty() {
            self.bring_front(Kind::Report);
        }
    }

    /// Combined hidden flags: user-hidden panes plus auto-collapsed Properties.
    fn effective_hidden(&self) -> panes::Hidden {
        let mut eff = self.hidden;
        if self.properties_auto_hidden {
            eff.set(Kind::Properties, true);
        }
        eff
    }

    /// Rebuilds the visible `pane_grid` from `self.layout` and hidden state.
    fn rebuild_panes(&mut self) {
        let eff = self.effective_hidden();
        let visible = self
            .layout
            .visible(eff)
            .unwrap_or_else(|| Arrangement::first(self.part().is_some()));
        self.panes = visible.state();
        self.pressed = None;
        self.replaced = true;
    }

    /// Ensures `kind` is visible and brought to the front of its tab group.
    /// Returns true when anything changed.
    fn bring_front(&mut self, kind: Kind) -> bool {
        let was_auto = kind == Kind::Properties && self.properties_auto_hidden;
        let was_hidden = self.hidden.is(kind);
        if was_hidden || was_auto {
            self.layout.sync_from(&self.panes, self.effective_hidden());
            self.hidden.set(kind, false);
            if kind == Kind::Properties {
                self.properties_auto_hidden = false;
            }
            self.layout.set_front(kind);
            self.rebuild_panes();
            self.unrevealed = Kind::LIT.to_vec();
            return true;
        }
        if panes::front(&mut self.panes, kind) {
            self.layout.sync_from(&self.panes, self.effective_hidden());
            self.replaced = true;
            return true;
        }
        false
    }

    /// Three-state top-bar pane toggle:
    /// - hidden -> unhide and bring to front
    /// - behind a sibling tab -> bring to front
    /// - visible in front -> hide
    fn toggle_pane(&mut self, kind: Kind) {
        if kind == Kind::View {
            return;
        }
        if self.effective_hidden().is(kind) {
            self.bring_front(kind);
            self.changed = true;
        } else if !panes::is_shown(&self.panes, kind) {
            if self.bring_front(kind) {
                self.changed = true;
            }
        } else {
            self.layout.sync_from(&self.panes, self.effective_hidden());
            self.hidden.set(kind, true);
            if kind == Kind::Properties {
                self.properties_auto_hidden = false;
            }
            self.rebuild_panes();
            self.changed = true;
        }
    }

    /// Clears the chosen statement (empty-3D click or Escape) and
    /// auto-collapses Properties when `auto_properties` is enabled.
    fn clear_choice(&mut self) {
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

    /// What the window is called by the system: the project's file by
    /// its own name, and the program's.
    pub(crate) fn title(&self) -> String {
        match self.name() {
            Some(name) => format!("{name} \u{2014} bedev"),
            None => "bedev".to_string(),
        }
    }

    /// The project's file by its own name, without the folders it is in.
    fn name(&self) -> Option<String> {
        let part = self.part()?;
        let name = Path::new(&part.name).file_name();
        Some(name.map_or_else(
            || part.name.clone(),
            |name| name.to_string_lossy().into_owned(),
        ))
    }

    /// Default folder for file dialogs: the active project's folder, falling
    /// back to the most recent project's folder.
    pub(crate) fn default_folder(&self) -> Option<PathBuf> {
        self.part()
            .and_then(|part| {
                file::whole(Path::new(&part.name))
                    .parent()
                    .map(Path::to_path_buf)
            })
            .or_else(|| {
                self.recent
                    .first()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
            })
    }

    /// What the window asked for of a file since this was last asked.
    pub(crate) fn take_want(&mut self) -> Option<file::Want> {
        self.want.take()
    }

    pub(crate) fn set_custom_chrome(&mut self, on: bool) {
        self.custom_chrome = on;
    }

    pub(crate) fn set_maximized(&mut self, maximized: bool) {
        self.maximized = maximized;
    }

    pub(crate) fn set_max_hovered(&mut self, hovered: bool) {
        self.max_hovered = hovered;
    }

    pub(crate) fn take_chrome_act(&mut self) -> Option<chrome::Act> {
        self.chrome_act.take()
    }

    /// The part shown, if a project is.
    fn part(&self) -> Option<&Part> {
        match &self.show {
            Show::Part(part) => Some(part),
            Show::Solids(_) => None,
        }
    }

    /// A playhead at the end of a stage's run, if the stage is a run's.
    fn head_of(part: &Part, stage: usize) -> Option<Playhead> {
        let played = part.stages.get(stage)?.played.clone()?;
        Some(Playhead::at_end(played))
    }

    /// The ladder of the run the playhead is on, if any of it is asked
    /// for.
    fn ladder(&self) -> Option<&Ladder> {
        let of = &self.head.as_ref()?.of;
        self.ladders
            .iter()
            .find(|ladder| Arc::ptr_eq(&ladder.of, of))
    }

    /// How many of the shown ladder's blocks are handed to the graphics
    /// card.
    fn handed(&self) -> usize {
        match (&self.shapes, self.part()) {
            (Some(shapes), Some(part)) => shapes.0.len().saturating_sub(part.shapes.0.len()),
            _ => 0,
        }
    }

    /// Hands the graphics card the part's shapes and the first `held`
    /// blocks of the shown run's ladder.
    fn hand(&mut self, held: usize) {
        let blocks = self.ladder().map_or(&[][..], |ladder| &ladder.blocks);
        let blocks = &blocks[..held.min(blocks.len())];
        self.shapes = match self.part() {
            Some(part) if !blocks.is_empty() => {
                let all = part.shapes.0.iter().chain(blocks).cloned();
                Some(Arc::new(Shapes(all.collect())))
            }
            _ => None,
        };
    }

    /// Looks at the stage's run from its end, as it was left, which is
    /// how a run is first looked at.
    fn rewind(&mut self) {
        self.head = self.part().and_then(|part| Self::head_of(part, self.stage));
        self.hand(0);
    }

    /// Moves the playhead of the stage's run. The first time a run is
    /// played its ladder is asked for.
    fn play(&mut self, act: play::Act) {
        let Some(head) = &mut self.head else {
            return;
        };
        head.act(act);
        self.want();
    }

    /// Asks for the ladder of the run the playhead is on, once the
    /// playhead is anywhere but the run's end, where the stock is the one
    /// the run left.
    fn want(&mut self) {
        let Some(head) = self.head.as_ref().filter(|head| !head.ended()) else {
            return;
        };
        let of = head.of.clone();
        if self.ladders.iter().any(|l| Arc::ptr_eq(&l.of, &of)) {
            return;
        }
        // The ladders of a few runs are kept, and the oldest let go.
        if self.ladders.len() >= LADDERS {
            self.ladders.remove(0);
        }
        let ladder = Ladder::of(of);
        self.asked = Some(ladder.job());
        self.ladders.push(ladder);
    }

    /// The ladder that has been asked for since this was last taken.
    pub(crate) fn take_asked(&mut self) -> Option<ladder::Job> {
        self.asked.take()
    }

    /// A frame has come `waited` seconds after the one before: what is
    /// playing moves on, and a few more of the shown ladder's blocks are
    /// handed to the graphics card.
    fn played(&mut self, waited: f64) {
        if let Some(head) = &mut self.head {
            // A frame that was long in coming does not throw the tool
            // ahead.
            head.pass(waited.min(LONGEST) * play::SPEEDS[self.speed]);
        }
        let held = self.handed();
        let more = self.ladder().map_or(0, |ladder| ladder.admit(held, HANDED));
        if more > 0 {
            self.hand(held + more);
        }
    }

    /// True when the 3D view is the pane that was last pressed, or none
    /// has been yet.
    pub(crate) fn view_pressed(&self) -> bool {
        match self.pressed {
            Some(pane) => self.panes.get(pane).map(Tabs::shown) == Some(Kind::View),
            None => true,
        }
    }

    /// What the window remembers of how it is looked at.
    fn remembered(&self) -> Remembered {
        Remembered {
            look: self.look.clone(),
            layers: self.layers,
            nudge: self.nudge,
            saved_views: self.saved_views.clone(),
            hidden: self.hidden,
            auto_properties: self.auto_properties,
            arrangement: match &self.show {
                Show::Part(_) => Some(self.layout.clone()),
                Show::Solids(_) => self.arranged.clone(),
            },
            recent: self.recent.clone(),
        }
    }

    /// The camera aim we are at, or heading toward if a transition is running.
    fn target_aim(&self) -> views::Aim {
        self.glide.map_or(self.aim, |glide| glide.to)
    }

    /// Starts a smooth ease-out transition to `to` over `duration` seconds.
    fn glide_to(&mut self, to: views::Aim, duration: f32) {
        self.hovered = None;
        if self.aim == to {
            self.glide = None;
            return;
        }
        self.glide = Some(views::Glide::to(self.aim, to, duration));
    }

    /// Flashes a brief informational toast over the 3D viewport.
    pub(crate) fn show_toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast::new(text));
    }

    /// Advances any active camera transition by `dt` seconds.
    fn glided(&mut self, dt: f32) {
        if let Some(toast) = &mut self.toast {
            if toast.step(dt) {
                self.toast = None;
            }
        }
        let Some(mut glide) = self.glide else {
            return;
        };
        let (aim, done) = glide.step(dt);
        self.aim = aim;
        self.aim_epoch = self.aim_epoch.wrapping_add(1);
        self.glide = (!done).then_some(glide);
    }

    /// The tool/surface normal for the chosen statement (or the active
    /// playhead), transformed into the currently shown stage's held frame.
    fn normal_direction(&self) -> Option<[f32; 3]> {
        let part = self.part()?;
        let stage = part.stages.get(self.stage);
        let part_dir = self
            .chosen_drawn()
            .and_then(|chosen| {
                let entry = part.outline.get(chosen)?;
                if entry.stage == Some(self.stage) {
                    if let Some(pose) = self.head.as_ref().and_then(|h| h.of.pose(h.at)) {
                        return Some([pose.axis.x as f32, pose.axis.y as f32, pose.axis.z as f32]);
                    }
                }
                part.normals.get(chosen).copied().flatten()
            })
            .or_else(|| {
                self.head
                    .as_ref()
                    .and_then(|h| h.of.pose(h.at))
                    .map(|p| [p.axis.x as f32, p.axis.y as f32, p.axis.z as f32])
            })?;
        let held = stage.map_or(part::PLACED, |s| s.held);
        Some(std::array::from_fn(|row| {
            (0..3).map(|k| held[k][row] * part_dir[k]).sum()
        }))
    }

    /// What the hover tooltip says for a hovered drawing item.
    fn hover_label(&self, hover: views::Hover) -> Option<String> {
        let part = self.part()?;
        let item = part.drawing.items.get(hover.item)?;
        let entry = part.outline.get(item.statement)?;
        let kind = outline::word(entry.placed.line);
        Some(match entry.label.as_deref().filter(|s| !s.is_empty()) {
            Some(label) => format!("{kind} {label}"),
            None => kind.to_string(),
        })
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

    /// What checking says of the part shown, if any of it is known.
    /// Nothing while the text shown could not be planned.
    fn checked(&self) -> Option<&Checked> {
        self.found().filter(|_| self.unplanned.is_none())
    }

    /// What checking says of the part shown, if any of it is known,
    /// whether or not the text listed is the part's.
    fn found(&self) -> Option<&Checked> {
        let Show::Part(part) = &self.show else {
            return None;
        };
        let checked = self.checked.as_deref()?;
        Arc::ptr_eq(&checked.of, part).then_some(checked)
    }

    /// What checking says of each run of the part shown, as far as it is
    /// known.
    fn reports(&self) -> &[bedev_project::RunReport] {
        self.checked().map_or(&[], |checked| &checked.runs)
    }

    /// What checking says of the chosen statement's run, as far as it is
    /// known, when the statement is a run that is planned.
    fn said_of(&self) -> Option<&bedev_project::RunReport> {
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
    fn mark(&mut self, mark: Mark) {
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
    fn choose(&mut self, statement: usize) {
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
        let line = entry.placed.line;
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
        self.collapsed.expand(outline::Group::of(line));
        self.edits.chose();
        self.chosen = Some(statement);
        if self.properties_auto_hidden {
            self.bring_front(Kind::Properties);
        }
        self.unrevealed = Kind::LIT.to_vec();
    }

    /// The lines of the text shown that are lit: the ones the chosen
    /// statement stands on, or in a text that does not read the line the
    /// fault is on.
    fn lit_text(&self) -> Option<(usize, usize)> {
        if self.faulty.is_some() {
            return match self.fault.as_deref() {
                Some(LoadError::Project(fault)) => Some((fault.line, fault.line)),
                _ => None,
            };
        }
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

    /// The 1-based line of the program corresponding to the current playhead
    /// step on the active stage's run.
    fn active_program_line(&self) -> Option<usize> {
        if self.unplanned.is_some() {
            return None;
        }
        let head = self.head.as_ref()?;
        let part = self.part()?;
        let program = part.program.as_ref().ok()?;
        let run = part
            .outline
            .iter()
            .find_map(|e| (e.stage == Some(self.stage)).then(|| e.run()).flatten())?;
        let max_step = head.of.path.steps.len().checked_sub(1)?;
        let step = (head.at.floor() as usize).min(max_step);
        program.runs.get(run)?.line_of(step)
    }

    /// Warning message when saving G-code should ask for confirmation first
    /// (checks still running, failed, or reported findings/touches/leftover).
    fn save_warning(&self) -> Option<String> {
        let Some(checked) = self.checked() else {
            return Some("checks are still running".to_string());
        };
        if checked.failed.is_some() {
            return Some("checking failed".to_string());
        }
        let done = checked.leftover.is_some()
            && checked
                .runs
                .iter()
                .all(|r| r.findings.is_some() && r.body.is_some());
        if !done {
            return Some("checks are still running".to_string());
        }
        let findings: usize = checked
            .runs
            .iter()
            .filter_map(|r| r.findings.as_ref().map(Vec::len))
            .sum();
        let touches: usize = checked
            .runs
            .iter()
            .filter_map(|r| r.body.as_ref().map(|b| b.touches.len()))
            .sum();
        let leftover = checked.leftover.as_ref().is_some_and(|l| l.cells > 0);
        if findings == 0 && touches == 0 && !leftover {
            return None;
        }
        let mut parts = Vec::new();
        if findings > 0 {
            parts.push(if findings == 1 {
                "1 finding".to_string()
            } else {
                format!("{findings} findings")
            });
        }
        if touches > 0 {
            parts.push(if touches == 1 {
                "1 touch".to_string()
            } else {
                format!("{touches} touches")
            });
        }
        if leftover {
            parts.push("material left standing".to_string());
        }
        Some(parts.join(", "))
    }

    /// Starts writing the current program to disk when fresh.
    fn save_program_now(&mut self) {
        self.save_guard = None;
        let fresh = self.stale(Kind::Program).is_none();
        let want = self.part().filter(|_| fresh).and_then(|part| {
            Some(file::Want::Program {
                project: PathBuf::from(&part.name),
                program: part.program.as_ref().ok()?.text.text().to_string(),
            })
        });
        if let Some(want) = want {
            self.update(Message::File(want));
        }
    }

    /// What is to be done to the widgets before the next frame. A pane that
    /// has come to stand where another was is scrolled to where it was when
    /// it was last in sight. Then, once after each change of what is chosen,
    /// that is brought into sight in the outline, the text and the program,
    /// in each when it is next in front of its pane; and so is why something
    /// was refused.
    fn operations(&mut self) -> Vec<Box<dyn Operation>> {
        let mut operations: Vec<Box<dyn Operation>> = Vec::new();
        operations.extend(self.keep_typing());
        operations.extend(self.importing.as_mut().and_then(|asked| asked.give()));
        if let Some(adding) = &mut self.adding {
            operations.extend(adding.operations());
        }
        let front: Vec<Kind> = self.panes.iter().map(|(_, tabs)| tabs.shown()).collect();
        if std::mem::take(&mut self.replaced) {
            for kind in &front {
                operations.push(Box::new(self.places.back(scrolled(*kind))));
            }
        }
        let (now, later): (Vec<Kind>, Vec<Kind>) = std::mem::take(&mut self.unrevealed)
            .into_iter()
            .partition(|kind| front.contains(kind));
        self.unrevealed = later;
        for kind in now {
            let lit = match kind {
                Kind::Outline => {
                    if let Some((top, bottom)) = self.chosen.and_then(|chosen| {
                        outline::strip_grouped(self.entries(), self.collapsed, chosen, 1.0)
                    }) {
                        operations.push(Box::new(lines::reveal(scrolled(kind), move |high| {
                            Some((top * high, bottom * high))
                        })));
                    }
                    continue;
                }
                Kind::Text => self.lit_text(),
                Kind::Program => self.lit_program(),
                _ => None,
            };
            if let Some((first, last)) = lit {
                operations.push(Box::new(lines::reveal(scrolled(kind), move |_| {
                    Some(lines::strip(first, last))
                })));
            }
        }
        let active_line = self.active_program_line();
        if active_line != self.last_program_line {
            self.last_program_line = active_line;
            if let Some(line) = active_line {
                if front.contains(&Kind::Program) && self.head.as_ref().is_some_and(|h| !h.ended())
                {
                    operations.push(Box::new(lines::reveal(
                        scrolled(Kind::Program),
                        move |_| Some(lines::strip(line, line)),
                    )));
                }
            }
        }
        if std::mem::take(&mut self.edits.refused) {
            let within = || scrolled(Kind::Properties);
            let strip = Arc::new(Mutex::new(None));
            let found = strip.clone();
            let find = lines::find(within(), properties::refusal(), strip);
            operations.push(Box::new(find));
            operations.push(Box::new(lines::reveal(within(), move |_| {
                found.lock().ok().and_then(|strip| *strip)
            })));
        }
        operations
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Choose(statement) => self.choose(statement),
            Message::ToggleGroup(group) => self.collapsed.toggle(group),
            Message::SetAllGroups(collapsed) => self.collapsed.set_all(collapsed),
            Message::TogglePane(kind) => self.toggle_pane(kind),
            Message::ToggleAutoProperties => {
                self.auto_properties = !self.auto_properties;
                if !self.auto_properties && self.properties_auto_hidden {
                    self.bring_front(Kind::Properties);
                }
                self.changed = true;
            }
            Message::ClearChoice => self.clear_choice(),
            Message::Retarget(retarget) => {
                self.retarget = retarget;
                if retarget.is_some() {
                    self.collapsed.expand(outline::Group::Surfaces);
                }
            }
            Message::Line(line) => {
                // The lines of a text that does not read are no statement's.
                let listed = self.faulty.is_none();
                let statement = outline::at_line(self.entries(), line).filter(|_| listed);
                if let Some(statement) = statement {
                    self.choose(statement);
                }
            }
            Message::Pick(statement) => match statement {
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
            },
            Message::Bare(part) => {
                if matches!(self.show, Show::Part(_)) {
                    self.show = Show::Part(part);
                    self.stage = 0;
                    self.head = None;
                    self.ladders.clear();
                    self.shapes = None;
                    self.asked = None;
                    self.checked = None;
                    self.marked = None;
                }
            }
            Message::Unread(text) => {
                self.faulty = Some(text);
                self.unrevealed = Kind::LIT.to_vec();
            }
            Message::ProgramLine(line) => {
                let planned = self.part().filter(|_| self.unplanned.is_none());
                let hit = planned.and_then(|part| {
                    let program = part.program.as_ref().ok()?;
                    let (run, step) = match program.step_at(line) {
                        Some((run, step)) => (run, Some(step)),
                        None => (program.run_at(line)?, None),
                    };
                    let statement = outline::run(&part.outline, run)?;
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
            Message::View(act) => match act {
                views::Act::Panel(open) => {
                    self.views_open = open;
                    if open {
                        self.hovered = None;
                    } else {
                        self.nudge_draft = None;
                    }
                }
                views::Act::Preset(preset) => self.glide_to(preset.aim(), views::VIEW_GLIDE),
                views::Act::Normal => {
                    if let Some(aim) = self.normal_direction().and_then(views::Aim::along) {
                        self.glide_to(aim, views::VIEW_GLIDE);
                    }
                }
                views::Act::Nudge(dir) => {
                    let target = self.target_aim().nudged(dir, self.nudge);
                    self.glide_to(target, views::NUDGE_GLIDE);
                }
                views::Act::NudgeTyped(typed) => {
                    if let Some(deg) = views::parse_nudge(&typed) {
                        if (self.nudge - deg).abs() > 1e-4 {
                            self.nudge = deg;
                            self.changed = true;
                        }
                    }
                    self.nudge_draft = Some(typed);
                }
                views::Act::Moved(aim) => {
                    self.aim = aim;
                    self.glide = None;
                    self.hovered = None;
                }
                views::Act::Layer(layer) => {
                    self.layers.toggle(layer);
                    if layer == views::Layer::Drawing && !self.layers.drawing {
                        self.hovered = None;
                    }
                    self.changed = true;
                }
                views::Act::Typed(typed) => self.view_draft = typed,
                views::Act::Save => {
                    if self.saved_views.len() < views::MAX_SAVED {
                        let name = views::clean_name(&self.view_draft, &self.saved_views);
                        self.saved_views.push(views::Saved {
                            name,
                            aim: self.target_aim(),
                        });
                        self.view_draft.clear();
                        self.changed = true;
                    }
                }
                views::Act::Apply(index) => {
                    if let Some(saved) = self.saved_views.get(index) {
                        self.glide_to(saved.aim, views::VIEW_GLIDE);
                    }
                }
                views::Act::Remove(index) => {
                    if index < self.saved_views.len() {
                        self.saved_views.remove(index);
                        self.changed = true;
                    }
                }
                views::Act::Hover(hover) => self.hovered = hover,
            },
            Message::Dragged(pane_grid::DragEvent::Dropped { pane, target }) => {
                match target {
                    // A pane put down on the middle of another is merged
                    // into it, and on its edge stands beside it.
                    pane_grid::Target::Pane(onto, pane_grid::Region::Center) => {
                        panes::merge(&mut self.panes, pane, onto);
                    }
                    _ => self.panes.drop(pane, target),
                }
                self.layout.sync_from(&self.panes, self.effective_hidden());
                self.replaced = true;
                self.changed = true;
            }
            Message::Dragged(_) => {}
            Message::Resized(pane_grid::ResizeEvent { split, ratio }) => {
                self.panes.resize(split, ratio);
                self.layout.sync_from(&self.panes, self.effective_hidden());
                self.changed = true;
            }
            Message::Tab(pane, tab) => {
                if panes::show(&mut self.panes, pane, tab) {
                    self.layout.sync_from(&self.panes, self.effective_hidden());
                    self.replaced = true;
                    self.changed = true;
                }
            }
            Message::SplitOut(pane) => {
                if panes::split_out(&mut self.panes, pane).is_some() {
                    self.layout.sync_from(&self.panes, self.effective_hidden());
                    self.replaced = true;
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
                self.faulty = None;
                self.planning = None;
                self.wrote = None;
                self.save_guard = None;
                self.last_program_line = None;
                self.hovered = None;
                self.retarget = None;
                if matches!(self.show, Show::Part(_)) {
                    let was_bare = self.part().is_some_and(|part| part.bare);
                    self.stage = self.stage.min(part.stages.len().saturating_sub(1));
                    // What was marked was found on the part that is gone.
                    self.marked = None;
                    self.read_again(part.text.text(), &part.outline);
                    // A run chosen while nothing was planned is looked at
                    // now that it is.
                    if self.unplanned.take().is_some() {
                        let chosen = self.chosen.and_then(|at| part.outline.get(at));
                        if let Some(stage) = chosen.and_then(|entry| entry.stage) {
                            self.stage = stage;
                        }
                    }
                    // A part with nothing planned had no stage to look at:
                    // planned, it is looked at by the run chosen, or with
                    // none chosen as a part just opened is.
                    if was_bare {
                        let chosen = self.chosen.and_then(|at| part.outline.get(at));
                        match chosen.and_then(|entry| entry.stage) {
                            Some(stage) => self.stage = stage,
                            None if self.chosen.is_none() => {
                                (self.stage, self.chosen) = Self::last_of(&part);
                            }
                            None => {}
                        }
                    }
                    // The playhead stays on a run whose path is what it
                    // was, and the ladders of the runs that are what they
                    // were are kept.
                    let played = part.stages.get(self.stage).and_then(|s| s.played.as_ref());
                    self.head = match (&self.head, played) {
                        (Some(head), Some(played)) => Some(head.again(played)),
                        (None, Some(played)) => Some(Playhead::at_end(played.clone())),
                        (_, None) => None,
                    };
                    self.ladders.retain(|ladder| {
                        let mut runs = part.stages.iter().filter_map(|s| s.played.as_ref());
                        runs.any(|played| Arc::ptr_eq(played, &ladder.of))
                    });
                    let held = self.handed();
                    self.show = Show::Part(part);
                    self.hand(held);
                    // A playhead that stays where it was, on a run whose
                    // stock is no longer what it was, has no ladder yet.
                    self.want();
                    self.unrevealed = Kind::LIT.to_vec();
                }
            }
            Message::SaveProgram => {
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
            Message::ConfirmSaveProgram => self.save_program_now(),
            Message::CancelSaveProgram => self.save_guard = None,
            Message::Chrome(act) => self.chrome_act = Some(act),
            Message::File(want) => {
                // One thing is asked for of a file at a time.
                if self.filing.is_none() && self.want.is_none() {
                    self.want = Some(want);
                    self.filing = Some(String::new());
                    self.unopened = None;
                }
            }
            Message::Filing(doing) => self.filing = doing,
            Message::Opened(part, path, unsaid) => self.opened(part, path, &unsaid),
            Message::Picked(step) => {
                self.filing = None;
                self.importing = Some(import::Importing::of(step));
            }
            Message::Import(act) => self.import(act),
            Message::Wrote(path) => {
                println!("wrote: {}", path.display());
                self.filing = None;
                self.wrote = Some(path);
            }
            Message::Planning(planning) => {
                self.planning = Some((planning.done, planning.of));
                self.fault = None;
                self.faulty = None;
                self.wrote = None;
                if self.held() != Some(planning.read.text.text()) {
                    self.unplanned(planning.read);
                }
            }
            Message::Unopened(why) => {
                println!("not opened: {why}");
                self.filing = None;
                // Why a model was not imported is said where it was asked
                // for how.
                if let (file::FileError::Import(..), Some(importing)) = (&*why, &mut self.importing)
                {
                    importing.refuse(import::Refused::Import(why));
                    return;
                }
                // A project whose file is gone is offered no longer.
                if let file::FileError::Open(ViewError::File(path, e)) = &*why {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        self.recent.retain(|recent| recent != path);
                        self.changed = true;
                    }
                }
                self.unopened = Some(why);
            }
            Message::Fault(fault) => {
                println!("fault: {fault}");
                self.planning = None;
                self.faulty = None;
                if matches!(*fault, LoadError::Project(_)) {
                    self.unread();
                }
                self.fault = Some(fault);
            }
            Message::Unplanned(unplanned) => {
                self.faulty = None;
                self.unplanned(unplanned);
            }
            Message::Edit(act) => self.edit(act),
            Message::Add(act) => self.add(act),
            Message::Play(act) => self.play(act),
            Message::Faster => self.speed = (self.speed + 1) % play::SPEEDS.len(),
            Message::Made(made) => {
                if let Some(ladder) = self
                    .ladders
                    .iter_mut()
                    .find(|l| Arc::ptr_eq(&l.of, &made.of))
                {
                    ladder.take(&made);
                }
            }
            Message::Pressed(pane) => self.pressed = Some(pane),
            Message::Checked(checked) => self.checked = Some(checked),
            Message::Mark(mark) => self.mark(mark),
            Message::Front(kind) => {
                if self.bring_front(kind) {
                    self.changed = true;
                }
            }
            Message::Glass(glass) => {
                println!("glass: {glass}");
                self.glass = Some(glass);
            }
            Message::Frame(now) => {
                let waited = now.duration_since(self.last).as_secs_f32() * 1000.0;
                self.last = now;
                let seconds = f64::from(waited) / 1000.0;
                self.played(seconds);
                self.glided(seconds.min(LONGEST) as f32);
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
    /// file, why the last change was refused, or a quiet notice.
    fn outline(&self) -> Element<'_, Message> {
        let mut lines = column![].spacing(8);
        lines = match &self.show {
            Show::Part(_) => lines.push(outline::view(
                scrolled(Kind::Outline),
                self.entries(),
                self.reports(),
                self.chosen,
                self.collapsed,
                self.retarget.as_ref().map(|r| r.kinds),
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
        lines.push(self.adding()).push(self.left()).into()
    }

    /// What stands under the outline to put a statement in: what is
    /// pressed to say a new one, and to write the chosen run again.
    fn adding(&self) -> Option<Element<'_, Message>> {
        let palette = self.palette;
        self.part()?;
        let small = |word: &'static str, act: Option<Message>| {
            let can = act.is_some();
            button(text(word).size(STATUS).wrapping(Wrapping::None))
                .on_press_maybe(act)
                .padding([2, 8])
                .style(move |_, status| palette.small(can, status))
        };
        let run = self.entry().is_some_and(|e| e.placed.line == Line::Run);
        // One is put in at a time.
        let free = self.adding.is_none();
        Some(
            row![
                small("add", free.then_some(Message::Add(adding::Act::Open))),
                small(
                    "duplicate",
                    run.then_some(Message::Edit(edit::Act::Duplicate))
                ),
            ]
            .spacing(4)
            .into(),
        )
    }

    /// The row at the outline's foot that says how much is left standing
    /// after the last run, once that is known and when anything is. It is
    /// pressed to bring the report to the front.
    fn left(&self) -> Option<Element<'_, Message>> {
        let palette = self.palette;
        let left = self.checked()?.leftover.as_ref().filter(|l| l.cells > 0)?;
        let line = row![
            text("left standing")
                .color(palette.quiet)
                .wrapping(Wrapping::None),
            text(report::volume(left)).wrapping(Wrapping::None),
        ]
        .spacing(8);
        Some(
            button(line)
                .on_press(Message::Front(Kind::Report))
                .padding([4, 10])
                .width(Fill)
                .clip(true)
                .style(move |_, status| palette.row(false, status))
                .into(),
        )
    }

    /// The report pane: what is left standing, and what an import could
    /// not say.
    fn report(&self) -> Element<'_, Message> {
        if self.part().is_none() {
            return no_project(self.palette);
        }
        // While the file has a fault nothing more is measured, and what
        // was said of the part shown stays.
        let stale = self.stale(Kind::Report).is_some();
        let checked = if stale { self.found() } else { self.checked() };
        report::view(checked, &self.unsaid, self.marked, !stale, self.palette)
    }

    /// Concise verification summary for the top-bar badge: `(label, faulted, clean)`.
    fn verify_badge(&self) -> Option<(String, bool, bool)> {
        let part = self.part()?;
        if self.fault.is_some() {
            return Some(("fault".to_string(), true, false));
        }
        if let Some((done, of)) = self.planning {
            return Some((format!("planning {done}/{of}"), false, false));
        }
        if part.bare {
            return Some(("unplanned".to_string(), false, false));
        }
        let Some(checked) = self.checked() else {
            return Some(("checking\u{2026}".to_string(), false, false));
        };
        if checked.failed.is_some() {
            return Some(("check failed".to_string(), true, false));
        }
        let done = checked.leftover.is_some()
            && checked
                .runs
                .iter()
                .all(|r| r.findings.is_some() && r.body.is_some());
        if !done {
            return Some(("checking\u{2026}".to_string(), false, false));
        }
        let findings: usize = checked
            .runs
            .iter()
            .filter_map(|r| r.findings.as_ref().map(Vec::len))
            .sum();
        let touches: usize = checked
            .runs
            .iter()
            .filter_map(|r| r.body.as_ref().map(|b| b.touches.len()))
            .sum();
        let leftover = checked.leftover.as_ref().is_some_and(|l| l.cells > 0);
        if findings == 0 && touches == 0 && !leftover {
            return Some(("clean".to_string(), false, true));
        }
        let mut parts = Vec::new();
        if findings > 0 {
            parts.push(if findings == 1 {
                "1 finding".to_string()
            } else {
                format!("{findings} findings")
            });
        }
        if touches > 0 {
            parts.push(if touches == 1 {
                "1 touch".to_string()
            } else {
                format!("{touches} touches")
            });
        }
        if leftover {
            parts.push("leftover".to_string());
        }
        Some((parts.join(" \u{b7} "), true, false))
    }

    /// The slim bar along the window's top: project file crumb, file actions,
    /// disambiguated recent projects, undo/redo, pane toggles, verification
    /// badge, and (on Windows) custom caption buttons. Progressively trims
    /// lower-priority items when the window narrows so caption buttons never
    /// clip.
    fn topbar(&self) -> Element<'_, Message> {
        let palette = self.palette;
        let custom = self.custom_chrome;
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
    fn topbar_within(&self, width: f32) -> Element<'_, Message> {
        let palette = self.palette;
        let has_project = self.part().is_some();
        let fit = TopbarFit::for_width(width, self.custom_chrome, has_project);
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
            let history = row![
                button(text("undo").size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::Edit(edit::Act::Undo))
                    .padding([1, 7])
                    .style(move |_, status| palette.small(can_undo, status)),
                button(text("redo").size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::Edit(edit::Act::Redo))
                    .padding([1, 7])
                    .style(move |_, status| palette.small(can_redo, status)),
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
                toggles = toggles.push(
                    button(text(kind.word()).size(STATUS).wrapping(Wrapping::None))
                        .on_press(Message::TogglePane(kind))
                        .padding([1, 7])
                        .style(move |_, status| {
                            if shown {
                                palette.switch(true, status)
                            } else {
                                palette.small(!hidden, status)
                            }
                        }),
                );
            }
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
                right = right.push(
                    button(label)
                        .on_press(Message::Front(Kind::Report))
                        .padding([1, 8])
                        .style(move |_, status| {
                            if clean {
                                palette.switch(true, status)
                            } else {
                                palette.small(true, status)
                            }
                        }),
                );
            }
        }
        if self.custom_chrome {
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
    fn caption_buttons(&self) -> Element<'_, Message> {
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
        let max_icon: Element<'_, Message> = if self.maximized {
            let back = container(space::horizontal().width(7).height(7)).style(move |_| {
                container::Style {
                    border: iced::border::rounded(1).color(line_color).width(1),
                    ..container::Style::default()
                }
            });
            let front = container(space::horizontal().width(7).height(7)).style(move |_| {
                container::Style {
                    background: Some(palette.pane.into()),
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
        let max_hovered = self.max_hovered;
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

    /// The slim telemetry strip along the window's bottom: active file work,
    /// saved confirmation, transient notices, frame rate and glass status.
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
        let mut strip = row![].spacing(14).align_y(Center);
        if let Some(doing) = self.filing.as_ref().filter(|doing| !doing.is_empty()) {
            strip = strip.push(small(doing.clone()));
        }
        if let Some(name) = self.wrote.as_ref().and_then(|path| path.file_name()) {
            strip = strip.push(small(format!("wrote {}", name.to_string_lossy())));
        }
        if let Some(toast) = &self.toast {
            strip = strip.push(small(toast.text.clone()).color(palette.quiet));
        }
        strip = strip
            .push(space::horizontal())
            .push(small(frames))
            .push(small(glass));
        let strip = container(strip)
            .padding([4, 12])
            .width(Fill)
            .clip(true)
            .style(move |_| palette.status());
        // Why a file was not opened is said in full, over the strip.
        let said = self.unopened.as_ref().map(|why| self.said(why.to_string()));
        let free = self.filing.is_none();
        let importing = self.importing.as_ref();
        column![]
            .push(said)
            .push(importing.map(|importing| import::view(importing, free, palette)))
            .push(strip)
            .spacing(GAP)
            .into()
    }

    /// What is pressed to open a project, make one or import one, and up to
    /// `max_recents` of the projects last opened other than the one shown,
    /// disambiguating matching filenames by parent folder.
    fn files(&self, actions: bool, max_recents: usize) -> Element<'_, Message> {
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

    /// The properties pane: what the chosen statement says, or in its
    /// place the statement being put in.
    fn properties(&self) -> Element<'_, Message> {
        if let Some(adding) = &self.adding {
            return adding::view(adding, self.entries(), self.chosen, self.palette);
        }
        match self.part() {
            Some(part) => properties::view(properties::Context {
                entries: self.entries(),
                chosen: self.chosen.zip(self.entry()),
                machine: part.machine.as_deref(),
                machine_err: part.program.as_ref().err(),
                retarget: self.retarget,
                editing: self.edits.editing.as_ref(),
                refused: self.edits.kept.as_ref(),
                checked: self.said_of(),
                marked: self.marked,
                palette: self.palette,
            }),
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

    /// The program pane: the project's program with G-code syntax coloring,
    /// the chosen run's lines lit, the active playhead step highlighted, and
    /// any save-guard warning when saving while checks are pending or faulted.
    fn program(&self) -> Element<'_, Message> {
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
        let body: Element<'_, Message> = match &part.program {
            Ok(program) => lines::view(
                scrolled(Kind::Program),
                &program.text,
                self.lit_program(),
                self.active_program_line(),
                lines::Syntax::Gcode,
                palette,
                |line| program.run_at(line).is_some(),
                Message::ProgramLine,
            ),
            Err(why) => column![
                text(why.to_string())
                    .color(palette.fault)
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
            Show::Part(part) => {
                let view = shader(part::Showing {
                    part,
                    shapes: self.shapes.as_ref().unwrap_or(&part.shapes),
                    stage: self.stage,
                    head: self.head.as_ref(),
                    ladder: self.ladder(),
                    chosen: self.chosen_drawn(),
                    aim: self.aim,
                    aim_epoch: self.aim_epoch,
                    layers: self.layers,
                    marked: self.marked,
                    palette: self.palette,
                    choose: Message::Pick,
                    view: Message::View,
                })
                .width(Fill)
                .height(Fill);
                let tip = self.hovered.and_then(|hover| {
                    let label = self.hover_label(hover)?;
                    Some(views::tooltip(label, hover, self.palette))
                });
                let card = self.views_open.then(|| {
                    views::overlay(
                        self.layers,
                        &self.saved_views,
                        &self.view_draft,
                        self.nudge,
                        self.nudge_draft.as_deref(),
                        self.normal_direction().is_some(),
                        self.palette,
                    )
                });
                let banner = self.retarget.map(|retarget| {
                    let palette = self.palette;
                    let kinds = retarget.kinds.join(" / ");
                    let bar = row![
                        text(format!(
                            "click a {kinds} surface to retarget `{}`",
                            retarget.field
                        ))
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                        button(text("cancel").size(STATUS).wrapping(Wrapping::None))
                            .on_press(Message::Retarget(None))
                            .padding([1, 7])
                            .style(move |_, status| palette.small(true, status)),
                    ]
                    .spacing(8)
                    .align_y(Center);
                    container(
                        container(bar)
                            .padding([5, 10])
                            .style(move |_| palette.card()),
                    )
                    .padding(10)
                    .width(Fill)
                    .align_x(Center)
                });
                let toast = self.toast.as_ref().map(|toast| {
                    let palette = self.palette;
                    let alpha = toast.alpha();
                    container(
                        container(text(&toast.text).size(STATUS).wrapping(Wrapping::None))
                            .padding([4, 10])
                            .style(move |_| palette.toast(alpha)),
                    )
                    .padding(12)
                    .width(Fill)
                    .height(Fill)
                    .align_x(Center)
                    .align_y(iced::Bottom)
                });
                let mut scene = stack![view];
                if let Some(banner) = banner {
                    scene = scene.push(banner);
                }
                if let Some(toast) = toast {
                    scene = scene.push(toast);
                }
                if let Some(tip) = tip {
                    scene = scene.push(tip);
                }
                if let Some(card) = card {
                    scene = scene.push(card);
                }
                // The view is the first of the two whether there is a
                // transport or not, so the eye stays where it is.
                column![scene].push(self.transport()).into()
            }
        }
    }

    /// What plays the stage's run, under the 3D view: nothing for a stage
    /// that is no run's.
    fn transport(&self) -> Option<Element<'_, Message>> {
        let head = self.head.as_ref()?;
        let palette = self.palette;
        let small = |word: &'static str, act: play::Act| {
            button(
                text(word)
                    .size(STATUS)
                    .font(Font::MONOSPACE)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::Play(act))
            .padding([2, 7])
            .style(move |_, status| palette.small(true, status))
        };
        let toggle = if head.playing { "pause" } else { "play" };
        let toggle = button(
            text(toggle)
                .size(STATUS)
                .width(38)
                .align_x(Center)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::Play(play::Act::Toggle))
        .padding([2, 7])
        .style(move |_, status| palette.switch(head.playing, status));
        let whole = head.of.whole();
        let bar = slider(0.0..=whole, head.of.seconds(head.at), |seconds| {
            Message::Play(play::Act::Seek(seconds))
        })
        .step((whole / 2000.0).max(1e-6))
        .height(14)
        .style(move |_, status| palette.bar(status));
        let speed = button(
            text(format!("{}\u{d7}", play::SPEEDS[self.speed]))
                .size(STATUS)
                .width(24)
                .align_x(Center)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::Faster)
        .padding([2, 7])
        .style(move |_, status| palette.small(true, status));
        let keys = row![
            small("|<", play::Act::Jump { end: false }),
            small("<", play::Act::Step { on: false }),
            toggle,
            small(">", play::Act::Step { on: true }),
            small(">|", play::Act::Jump { end: true }),
        ]
        .spacing(3);

        // The step the tool is at or has last passed, counted from one,
        // the time gone of the run's whole time, and the live tool pose.
        let steps = head.of.path.steps.len();
        let pose = head
            .of
            .pose(head.at)
            .map(|pose| format!("    {}", play::pose_readout(pose)))
            .unwrap_or_default();
        let said = format!(
            "step {} of {}    {} of {}{pose}",
            report::step(head.at.floor() as usize).min(steps),
            steps,
            play::clock(head.of.seconds(head.at)),
            play::clock(whole),
        );
        // While the ladder is being made the stock may stand behind the
        // tool, and the transport says so.
        let making = match self.ladder() {
            Some(ladder) if ladder.failed.is_some() => "the stock could not be cut through",
            Some(ladder) if ladder.left > 0 => "cutting the stock\u{2026}",
            _ => "",
        };
        let quiet = |said: String| {
            text(said)
                .size(STATUS)
                .font(Font::MONOSPACE)
                .color(palette.quiet)
                .wrapping(Wrapping::None)
        };
        let strip = column![
            row![keys, bar, speed].spacing(8).align_y(Center),
            row![quiet(said), space::horizontal(), quiet(making.to_string())].spacing(8),
        ]
        .spacing(3);
        Some(
            container(strip)
                .padding([5, 8])
                .width(Fill)
                .clip(true)
                .style(move |_| palette.status())
                .into(),
        )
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
    /// it shows, with its setup when there are several, and whether it shows
    /// the drawing; for the program what writes it to a file; and for a pane with
    /// several tabs what splits the one in front out.
    fn controls(&self, pane: pane_grid::Pane, tabs: &Tabs) -> Element<'_, Message> {
        let palette = self.palette;
        let mut controls = row![].spacing(8).align_y(Center);
        if let (Kind::View, Show::Part(part)) = (tabs.shown(), &self.show) {
            // The view says which stage it shows, since the statement
            // chosen in the outline need not be the one that set it.
            if let Some(stage) = part.stages.get(self.stage) {
                let said = match &stage.setup {
                    Some(setup) => format!("{setup}: {}", stage.label),
                    None => stage.label.clone(),
                };
                controls = controls.push(
                    text(said)
                        .size(STATUS)
                        .color(palette.quiet)
                        .wrapping(Wrapping::None),
                );
            }
            let shown = self.layers.drawing;
            let word = row![
                dot(palette.accent, shown, palette),
                text("drawing").size(STATUS).wrapping(Wrapping::None)
            ]
            .spacing(6)
            .align_y(Center);
            controls = controls.push(
                button(word)
                    .on_press(Message::View(views::Act::Layer(views::Layer::Drawing)))
                    .padding([2, 8])
                    .style(move |_, status| palette.switch(shown, status)),
            );
            let open = self.views_open;
            controls = controls.push(
                button(text("views").size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::View(views::Act::Panel(!open)))
                    .padding([2, 8])
                    .style(move |_, status| palette.switch(open, status)),
            );
        }
        if tabs.shown() == Kind::Properties && self.part().is_some() {
            let auto = self.auto_properties;
            controls = controls.push(
                button(text("auto").size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::ToggleAutoProperties)
                    .padding([2, 8])
                    .style(move |_, status| palette.switch(auto, status)),
            );
        }
        if let (Kind::Program, Some(program)) = (tabs.shown(), self.part().map(|p| &p.program)) {
            // A program that is not the one of the text the file holds is
            // not written.
            let can = program.is_ok() && self.stale(Kind::Program).is_none();
            let can = can && self.filing.is_none();
            controls = controls.push(
                button(text("save\u{2026}").size(STATUS).wrapping(Wrapping::None))
                    .on_press_maybe(can.then_some(Message::SaveProgram))
                    .padding([2, 8])
                    .style(move |_, status| palette.small(can, status)),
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
            Kind::Report => self.report(),
            Kind::View => self.view_3d(),
        };
        // What is not what the file holds says so: over the 3D view, and
        // under what any other pane shows, which would lose its place if
        // it were moved down the pane. A pane is built alike with
        // the note and without it, so that what it shows keeps its place
        // when a fault comes and goes.
        let note = |around: [u16; 2]| -> Element<'_, Message> {
            let stale = self.stale(kind);
            // That the runs are being planned is no fault.
            let colour = match self.planning {
                Some(_) => palette.quiet,
                None => palette.fault,
            };
            let shown = stale.is_some();
            let said = text(stale.unwrap_or_default())
                .size(STATUS)
                .color(colour)
                .wrapping(Wrapping::WordOrGlyph);
            // With nothing to say it is there and takes no room.
            if shown {
                container(said).padding(around)
            } else {
                container(said).height(0).clip(true)
            }
            .into()
        };
        let body: Element<'_, Message> = if kind == Kind::View {
            stack![body, note([6, 10])].into()
        } else {
            column![body, note([2, 0])].into()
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
            .on_click(Message::Pressed)
            .on_drag(Message::Dragged)
            .on_resize(GAP, Message::Resized)
            .style(move |_| palette.grid());
        let over: Element<'_, Message> = if self.custom_chrome {
            let body = container(column![grid, self.status()].spacing(GAP)).padding(GAP);
            column![self.topbar(), body].into()
        } else {
            container(column![self.topbar(), grid, self.status()].spacing(GAP))
                .padding(GAP)
                .into()
        };
        match self.clouds() {
            Some(clouds) => stack![clouds, over].into(),
            None => over,
        }
    }
}

/// Height of the slim top bar in logical pixels.
const TOPBAR_HEIGHT: f32 = 32.0;

/// Which optional top-bar clusters fit at a given inner width while keeping
/// the file crumb, drag handle, and caption buttons unclipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TopbarFit {
    recents: usize,
    file_actions: bool,
    history: bool,
    panes: bool,
    badge: bool,
}

impl TopbarFit {
    fn for_width(width: f32, custom_chrome: bool, has_project: bool) -> Self {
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
            recents: if avail >= 1140.0 {
                RECENT_SHOWN
            } else if avail >= 980.0 {
                1
            } else {
                0
            },
            history: avail >= 860.0,
            file_actions: avail >= 760.0,
            panes: avail >= 560.0,
            badge: avail >= 300.0,
        }
    }
}

/// Display labels for recent project paths: bare filename when unique among
/// the shown paths, or `parent/filename` when two share the same filename.
fn recent_labels(paths: &[&Path]) -> Vec<String> {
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

/// What a pane says over what it shows of the project as it was before
/// the fault the file now has.
const STALE: &str = "as it was before the fault";

/// What a pane says over what it shows of a project none of whose texts
/// has been planned.
const UNPLANNED: &str = "the runs are not planned";

/// The size of the words the window's own text is written in, when
/// nothing says otherwise.
pub(crate) const WORDS: f32 = 13.0;

/// The size of the lines that say how the window itself is doing, and of
/// what stands at the right of a pane's top.
const STATUS: f32 = 11.0;

/// How many of the projects last opened the strip at the window's foot
/// offers.
const RECENT_SHOWN: usize = 3;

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

/// How many runs' ladders are kept at once.
const LADDERS: usize = 4;

/// The most bytes of a ladder's blocks handed to the graphics card in one
/// frame.
const HANDED: usize = 2 << 20;

/// The longest a frame is taken to have waited, in seconds, when what is
/// playing is moved on by it.
const LONGEST: f64 = 0.1;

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
pub fn run(
    pace: Pace,
    project: Option<&Path>,
    fresh: bool,
    sidecar: &Path,
) -> Result<(), ViewError> {
    let (show, source) = match project {
        Some(path) => {
            let source = Source::open(&file::whole(path))?;
            (Show::Part(source.part()), Some(source))
        }
        None => (
            Show::Solids(Arc::new(Shapes(vec![Arc::new(solid::shape())]))),
            None,
        ),
    };
    let place = remembered::place();
    let mut remembered = match &place {
        Some(file) if !fresh => remembered::load(file),
        _ => Remembered::default(),
    };
    let saver = place.map(remembered::Saver::spawn);
    // A project opened with the window is one of the last opened.
    if let Some(source) = &source {
        remembered::note(&mut remembered.recent, source.path().to_path_buf());
        if let Some(saver) = &saver {
            saver.send(remembered::write(&remembered));
        }
    }
    host::run(pace, show, source, remembered, saver, sidecar.to_path_buf()).map_err(ViewError::Host)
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
            machine: None,
            shapes: Arc::new(Shapes(Vec::new())),
            stages: (0..=runs)
                .map(|i| Stage {
                    label: format!("stage {i}"),
                    ..Stage::default()
                })
                .collect(),
            drawing: drawing::Drawing::default(),
            normals: vec![None; outline.len()],
            outline,
            centre: [0.0; 3],
            reach: 1.0,
            hold: 1.0,
            tools: Vec::new(),
            segment: 0,
            marker: 0,
            bare: false,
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
        assert!(window.layers.drawing);
        window.update(Message::View(views::Act::Layer(views::Layer::Drawing)));
        assert!(!window.layers.drawing);
        assert_eq!((window.stage, window.chosen), (2, Some(3)));
        window.update(Message::View(views::Act::Layer(views::Layer::Drawing)));
        assert!(window.layers.drawing);
    }

    #[test]
    fn views_presets_normal_layers_and_saved_views_update_the_window() {
        let mut part = unshared(fake_part("a.part", 1));
        part.normals[2] = Some([0.0, -0.5, 0.8660254]);
        let mut window = opened(Show::Part(Arc::new(part)));

        // Presets start a smooth glide and arrive at the target once ticked.
        let epoch0 = window.aim_epoch;
        window.update(Message::View(views::Act::Preset(views::Preset::Top)));
        assert!(window.glide.is_some());
        window.glided(0.05);
        assert_ne!(window.aim_epoch, epoch0);
        assert_ne!(window.aim, views::Preset::Top.aim());
        window.glided(1.0);
        assert!(window.glide.is_none());
        assert_eq!(window.aim, views::Preset::Top.aim());

        // Normal glides straight down the chosen statement's normal.
        window.update(Message::View(views::Act::Normal));
        let expected = views::Aim::along([0.0, -0.5, 0.8660254]).unwrap();
        assert_eq!(window.target_aim(), expected);
        window.glided(1.0);
        assert_eq!(window.aim, expected);

        // Chained nudges step from the glide target, and mouse movement cancels glide.
        window.update(Message::View(views::Act::NudgeTyped("10".to_string())));
        assert_eq!(window.nudge, 10.0);
        window.update(Message::View(views::Act::Nudge(views::Nudge::Left)));
        window.update(Message::View(views::Act::Nudge(views::Nudge::Left)));
        let nudged_target = expected.nudged(views::Nudge::Left, 20.0);
        assert!((window.target_aim().around - nudged_target.around).abs() < 1e-5);
        window.update(Message::View(views::Act::Moved(expected)));
        assert!(window.glide.is_none());
        assert_eq!(window.aim, expected);

        // Saving, modifying, re-applying, and removing a custom view.
        window.update(Message::View(views::Act::Typed("Bevel".to_string())));
        window.update(Message::View(views::Act::Save));
        assert_eq!(window.saved_views.len(), 1);
        assert_eq!(window.saved_views[0].name, "Bevel");
        assert!(window.view_draft.is_empty());

        window.update(Message::View(views::Act::Preset(views::Preset::Front)));
        window.glided(1.0);
        assert_eq!(window.aim, views::Preset::Front.aim());
        window.update(Message::View(views::Act::Apply(0)));
        window.glided(1.0);
        assert_eq!(window.aim, expected);

        window.update(Message::View(views::Act::Remove(0)));
        assert!(window.saved_views.is_empty());

        // Independent layer toggles mark remembered state dirty.
        let _ = window.take_remembered();
        window.update(Message::View(views::Act::Layer(views::Layer::Stock)));
        assert!(!window.layers.stock);
        assert!(window.layers.path && window.layers.tool && window.layers.drawing);
        assert!(window.take_remembered().is_some());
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
            steps: Vec::new(),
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

        // A pane that is put down elsewhere has lost where it was scrolled,
        // and what is in front of each pane is scrolled back to it.
        let panes: Vec<_> = window.panes.iter().map(|(pane, _)| *pane).collect();
        window.update(Message::Dragged(pane_grid::DragEvent::Dropped {
            pane: panes[0],
            target: pane_grid::Target::Pane(
                panes[1],
                pane_grid::Region::Edge(pane_grid::Edge::Top),
            ),
        }));
        assert_eq!(window.operations().len(), window.panes.len());
        assert!(window.operations().is_empty());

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
                Kind::Report,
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
        assert_eq!(window.operations().len(), 4);

        // The text's tab pressed brings it to the front, and each pane is
        // scrolled to where it was.
        window.update(Message::Tab(text, 0));
        assert_eq!(window.panes.get(text).map(Tabs::shown), Some(Kind::Text));
        assert_eq!(window.operations().len(), 4);

        // Lines chosen while the program is behind are brought into sight
        // in it when it comes to the front.
        window.update(Message::Choose(2));
        assert_eq!(window.operations().len(), 2);
        assert_eq!(window.unrevealed, [Kind::Program]);
        window.update(Message::Tab(text, 1));
        assert_eq!(window.operations().len(), 4 + 1);
        assert!(window.unrevealed.is_empty());
        window.update(Message::Tab(text, 0));
        window.update(Message::Choose(3));
        window.operations();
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
        // A pane with one tab stays as it is.
        window.update(Message::SplitOut(holding(&window, Kind::Text)));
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
        first.update(Message::View(views::Act::Layer(views::Layer::Drawing)));
        first.update(Message::View(views::Act::Typed("Top close".to_string())));
        first.update(Message::View(views::Act::Save));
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
        assert!(!again.layers.drawing);
        assert_eq!(again.saved_views.len(), 1);
        assert_eq!(again.saved_views[0].name, "Top close");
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

    /// A part like [`fake_part`]'s whose runs can be played, each the
    /// run [`play::tests::run`] gives, with one shape of its own.
    fn playable(name: &str, runs: usize) -> Arc<Part> {
        let mut part = unshared(fake_part(name, runs));
        for stage in part.stages.iter_mut().skip(1) {
            stage.played = Some(play::tests::run());
        }
        part.shapes = Arc::new(Shapes(vec![Arc::new(solid::shape())]));
        Arc::new(part)
    }

    fn head(window: &Window) -> (f64, bool) {
        let head = window.head.as_ref().expect("the stage is a run's");
        (head.at, head.playing)
    }

    /// A rung of the ladder of the run a window's playhead is on, with
    /// one block of its own.
    fn rung(window: &Window, at: f64, block: u32, left: usize) -> Message {
        let of = window
            .head
            .as_ref()
            .expect("the stage is a run's")
            .of
            .clone();
        Message::Made(Arc::new(ladder::Made {
            of,
            rung: Ok(ladder::Rung {
                at,
                new: vec![Arc::new(solid::shape())],
                blocks: vec![block],
                left,
            }),
        }))
    }

    #[test]
    fn a_run_is_looked_at_from_its_end_until_it_is_played() {
        let mut window = opened(Show::Part(playable("a.part", 2)));
        // As it opens, the last run is as it was left, and nothing is
        // asked for.
        assert_eq!(head(&window), (5.0, false));
        assert!(window.take_asked().is_none());

        // Played, it begins again, and its ladder is asked for once.
        window.update(Message::Play(play::Act::Toggle));
        assert_eq!(head(&window), (0.0, true));
        assert!(window.take_asked().is_some());
        window.played(0.25);
        let (at, playing) = head(&window);
        assert!(at > 0.0 && at < 5.0 && playing);
        window.update(Message::Play(play::Act::Toggle));
        window.update(Message::Play(play::Act::Toggle));
        assert!(window.take_asked().is_none());

        // The speed it plays at is the next of a few, round and round.
        let first = window.speed;
        window.update(Message::Faster);
        assert_eq!(window.speed, first + 1);
        for _ in 1..play::SPEEDS.len() {
            window.update(Message::Faster);
        }
        assert_eq!(window.speed, first);
        let before = head(&window).0;
        window.played(0.01);
        let slow = head(&window).0 - before;
        window.update(Message::Faster);
        window.played(0.01);
        assert!(head(&window).0 - before - slow > slow * 1.5);

        // A frame that was long in coming moves it no more than a short
        // wait would.
        window.update(Message::Play(play::Act::Jump { end: false }));
        window.update(Message::Play(play::Act::Toggle));
        window.played(30.0);
        assert!(head(&window).0 < 5.0 && head(&window).1);

        // Past the end it stops at the end, and stays on its run.
        for _ in 0..200 {
            window.played(0.1);
        }
        assert_eq!(head(&window), (5.0, false));
        assert_eq!((window.stage, window.chosen), (2, Some(3)));

        // Another run chosen is looked at from its end, stopped. Choosing
        // what has no stage leaves the playhead, and the blank has none.
        window.update(Message::Play(play::Act::Seek(3.0)));
        window.update(Message::Play(play::Act::Toggle));
        window.update(Message::Choose(1));
        assert!(head(&window).0 < 5.0 && head(&window).1);
        window.update(Message::Choose(3));
        assert!(head(&window).1);
        window.update(Message::Choose(2));
        assert_eq!(head(&window), (5.0, false));
        assert!(shown(&window).stages[1].plays(window.head.as_ref().unwrap()));
        window.update(Message::Choose(0));
        assert!(window.head.is_none());
        window.update(Message::Play(play::Act::Toggle));
        assert!(window.head.is_none() && window.take_asked().is_none());

        let mut none = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
        none.update(Message::Play(play::Act::Toggle));
        none.played(1.0);
        assert!(none.head.is_none());
    }

    #[test]
    fn a_ladder_is_handed_to_the_graphics_card_as_it_is_made() {
        let mut window = opened(Show::Part(playable("a.part", 1)));
        let part = shown(&window).clone();
        // A rung of a ladder that was not asked for is nobody's.
        window.update(rung(&window, 1.0, 0, 3));
        assert!(window.ladders.is_empty() && window.shapes.is_none());

        window.update(Message::Play(play::Act::Seek(5.0)));
        assert!(window
            .ladder()
            .is_some_and(|ladder| ladder.rungs.is_empty()));
        window.update(rung(&window, 1.0, 0, 3));
        window.update(rung(&window, 2.0, 1, 2));
        // Its blocks stand after the part's shapes once a frame has come.
        assert_eq!(window.handed(), 0);
        window.played(0.0);
        assert_eq!(window.handed(), 2);
        let shapes = window.shapes.clone().expect("the ladder's blocks are held");
        assert_eq!(shapes.0.len(), part.shapes.0.len() + 2);
        assert!(Arc::ptr_eq(&shapes.0[0], &part.shapes.0[0]));
        // With nothing new, the shapes are the ones they were.
        window.played(0.0);
        assert!(Arc::ptr_eq(&shapes, window.shapes.as_ref().unwrap()));

        // The blank has no ladder to show, and the run's is there again
        // when the run is.
        window.update(Message::Choose(0));
        assert!(window.shapes.is_none());
        window.update(Message::Choose(2));
        window.update(Message::Play(play::Act::Seek(5.0)));
        assert!(window.take_asked().is_some() && window.take_asked().is_none());
        window.played(0.0);
        assert_eq!((window.handed(), window.ladders.len()), (2, 1));
    }

    #[test]
    fn reload_keeps_the_playhead_and_the_ladder_of_a_run_that_is_what_it_was() {
        let first = playable("a.part", 2);
        let mut window = opened(Show::Part(first.clone()));
        window.update(Message::Play(play::Act::Seek(5.0)));
        window.update(Message::Play(play::Act::Toggle));
        let job = window.take_asked().expect("the run's ladder is asked for");
        window.update(rung(&window, 1.0, 0, 3));
        window.played(0.0);
        let was = head(&window);
        assert_eq!(window.handed(), 1);

        // The second run is the run it was: the playhead stays, playing,
        // and so does what is made of the ladder.
        let mut same = unshared(playable("a.part", 2));
        same.stages[2].played = first.stages[2].played.clone();
        window.update(Message::Reloaded(Arc::new(same)));
        assert_eq!(head(&window), was);
        assert_eq!((window.ladders.len(), window.handed()), (1, 1));
        assert!(window.take_asked().is_none());
        assert!(!job.dropped.load(std::sync::atomic::Ordering::Relaxed));

        // A run of the same path over another stock keeps the playhead
        // where it is, and its ladder is made anew.
        window.update(Message::Reloaded(playable("a.part", 2)));
        assert_eq!(head(&window), was);
        assert!(job.dropped.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!((window.ladders.len(), window.handed()), (1, 0));
        assert!(window.take_asked().is_some());

        // A run whose path changed is looked at from its end, stopped.
        let mut other = unshared(playable("a.part", 2));
        let mut steps = play::tests::run().path.steps.clone();
        steps.truncate(4);
        other.stages[2].played = Some(play::tests::played(steps));
        window.update(Message::Reloaded(Arc::new(other)));
        assert_eq!(head(&window), (3.0, false));
        assert!(window.ladders.is_empty() && window.shapes.is_none());

        // With the run gone, the stage shown is the run before's, looked
        // at from its end.
        window.update(Message::Play(play::Act::Jump { end: false }));
        window.update(Message::Reloaded(playable("a.part", 1)));
        assert_eq!(window.stage, 1);
        assert_eq!(head(&window), (5.0, false));
    }

    #[test]
    fn the_keys_that_play_are_heard_when_the_3d_view_was_last_pressed() {
        use iced::keyboard::{key::Named, Key, Modifiers};
        let mut window = opened(Show::Part(playable("a.part", 2)));
        let plays = |window: &Window, named: Named| match window.key(
            &Key::Named(named),
            Modifiers::empty(),
            false,
        ) {
            Some(Message::Play(act)) => Some(act),
            _ => None,
        };
        let all = [
            (Named::Space, play::Act::Toggle),
            (Named::ArrowLeft, play::Act::Step { on: false }),
            (Named::ArrowRight, play::Act::Step { on: true }),
            (Named::Home, play::Act::Jump { end: false }),
            (Named::End, play::Act::Jump { end: true }),
        ];
        // Before any pane is pressed, and once the 3D view is.
        for pressed in [None, Some(holding(&window, Kind::View))] {
            window.pressed = pressed;
            for (named, act) in all {
                assert_eq!(plays(&window, named), Some(act));
            }
        }
        // The keys that choose are still the keys that choose.
        let up = window.key(&Key::Named(Named::ArrowUp), Modifiers::empty(), false);
        assert!(matches!(up, Some(Message::Choose(2))));
        // With a modifier held they are not the keys that play.
        for held in [Modifiers::ALT, Modifiers::CTRL, Modifiers::SHIFT] {
            let key = window.key(&Key::Named(Named::Space), held, false);
            assert!(key.is_none(), "{held:?}");
        }
        // A key a widget took is the widget's.
        assert!(window
            .key(&Key::Named(Named::Space), Modifiers::empty(), true)
            .is_none());

        // Another pane pressed, they say nothing, until the view is
        // pressed again.
        window.update(Message::Pressed(holding(&window, Kind::Text)));
        for (named, _) in all {
            assert_eq!(plays(&window, named), None);
        }
        window.update(Message::Pressed(holding(&window, Kind::View)));
        assert_eq!(plays(&window, Named::Space), Some(play::Act::Toggle));

        // A stage that is no run's has nothing to play.
        window.update(Message::Choose(0));
        for (named, _) in all {
            assert_eq!(plays(&window, named), None);
        }
    }

    fn checked(of: &Arc<Part>, runs: Vec<bedev_project::RunReport>) -> Message {
        Message::Checked(Arc::new(Checked {
            of: of.clone(),
            runs,
            leftover: None,
            failed: None,
        }))
    }

    #[test]
    fn what_checking_says_is_shown_of_the_part_it_is_said_of() {
        use bedev_project::RunReport;
        let part = playable("a.part", 2);
        let mut window = opened(Show::Part(part.clone()));
        // Until anything is known, nothing is said of a run, and of what
        // is no run there is nothing to say.
        let unknown = RunReport::default();
        assert!(window.checked().is_none() && window.reports().is_empty());
        assert_eq!(window.said_of(), Some(&unknown));
        window.update(Message::Choose(1));
        assert_eq!(window.said_of(), None);

        let found = RunReport {
            findings: Some(vec![Finding::Grew {
                at: P3::new(1.0, 2.0, 3.0),
            }]),
            ..RunReport::default()
        };
        window.update(checked(&part, vec![unknown.clone(), found.clone()]));
        assert_eq!(window.reports().len(), 2);
        window.update(Message::Choose(3));
        assert_eq!(window.said_of(), Some(&found));
        window.update(Message::Choose(2));
        assert_eq!(window.said_of(), Some(&unknown));

        // What is said of another part is not said of this one: not of a
        // part that is not shown, and not once the file is read again.
        let other = playable("b.part", 2);
        window.update(checked(&other, vec![found.clone(), found.clone()]));
        assert!(window.checked().is_none());
        window.update(checked(&part, vec![found.clone(), found.clone()]));
        assert_eq!(window.said_of(), Some(&found));
        window.update(Message::Reloaded(playable("a.part", 2)));
        assert!(window.checked().is_none());
        assert_eq!(window.said_of(), Some(&unknown));

        // Nor of a text that could not be planned, whose runs have no
        // stage.
        let part = shown(&window).clone();
        window.update(checked(&part, vec![found.clone(), found.clone()]));
        assert!(window.checked().is_some());
        let text = "units mm\nstock Box(w=60, l=60, h=20, x=0, y=0, z=0)\n";
        window.update(Message::Unplanned(Arc::new(
            Unplanned::of(text).expect("the text reads"),
        )));
        assert!(window.checked().is_none());
    }

    #[test]
    fn pressing_what_was_found_shows_its_run_its_step_and_its_place() {
        let mut window = opened(Show::Part(playable("a.part", 2)));
        let place = P3::new(1.0, 2.0, 3.0);
        assert_eq!((window.stage, window.chosen), (2, Some(3)));

        // Found on the first run at its third step: the run is chosen and
        // looked at from that step, stopped, and the place is marked.
        window.update(Message::Mark(Mark {
            statement: Some(2),
            step: Some(2),
            at: Some(place),
        }));
        assert_eq!((window.stage, window.chosen), (1, Some(2)));
        assert_eq!(head(&window), (2.0, false));
        assert_eq!(window.marked, Some(place));
        // Its ladder is asked for, since the stock there is not the one
        // the run left.
        assert!(window.take_asked().is_some());

        // A step alone moves the playhead and leaves what is marked, and
        // a step past the path's end is its end.
        window.update(Message::Mark(Mark {
            statement: Some(2),
            step: Some(99),
            at: None,
        }));
        assert_eq!(head(&window), (5.0, false));
        assert_eq!(window.marked, Some(place));

        // A place on no run is marked where the window is looking, and
        // pressed again it is marked no longer.
        let other = P3::new(7.0, 8.0, 9.0);
        window.update(Message::Mark(Mark::place(other)));
        assert_eq!(window.marked, Some(other));
        assert_eq!((window.stage, window.chosen), (1, Some(2)));
        window.update(Message::Mark(Mark::place(other)));
        assert_eq!(window.marked, None);

        // What is marked was found on the part that was read, so it goes
        // when the file is read again.
        window.update(Message::Mark(Mark::place(other)));
        window.update(Message::Reloaded(playable("a.part", 2)));
        assert_eq!(window.marked, None);

        // A run whose stage is not the one shown is shown.
        window.update(Message::Choose(3));
        window.update(Message::Choose(1));
        window.stage = 1;
        window.chosen = Some(3);
        window.update(Message::Mark(Mark {
            statement: Some(3),
            step: Some(1),
            at: None,
        }));
        assert_eq!((window.stage, head(&window)), (2, (1.0, false)));
    }

    #[test]
    fn a_project_opened_is_shown_in_the_place_of_the_one_that_was() {
        let mut window = opened(Show::Part(fake_part("a.part", 2)));
        window.operations();
        let look = window.look.clone();
        window.update(Message::Choose(1));
        window.update(Message::Edit(edit::Act::Open(edit::Spot::NewField)));
        window.update(Message::Mark(Mark::place(P3::new(1.0, 2.0, 3.0))));
        window.update(Message::SplitOut(holding(&window, Kind::Text)));
        let panes = Arrangement::of(&window.panes);
        assert!(window.edits.editing.is_some() && window.marked.is_some());
        let _ = window.take_remembered();

        let path = PathBuf::from("/work/b.part");
        let said: Arc<[String]> = Arc::new([]);
        let part = fake_part("/work/b.part", 1);
        window.update(Message::Opened(part.clone(), path.clone(), said));
        assert!(Arc::ptr_eq(shown(&window), &part));
        // Its last run is chosen, as when a window opens on it.
        assert_eq!((window.stage, window.chosen), (1, Some(2)));
        assert!(window.edits.editing.is_none() && window.marked.is_none());
        assert!(window.checked.is_none() && window.head.is_none());
        assert_eq!(window.title(), "b.part \u{2014} bedev");
        // How the window is looked at stays, and the project is the
        // first of the ones last opened.
        assert_eq!(window.look, look);
        assert_eq!(Arrangement::of(&window.panes), panes);
        assert_eq!(window.recent, std::slice::from_ref(&path));
        let text = window.take_remembered().unwrap();
        assert!(text.contains("recent /work/b.part\n"), "{text}");

        // What an import could not say brings the report to the front.
        let said: Arc<[String]> = Arc::new(["a face is not flat".to_string()]);
        let other = PathBuf::from("/work/c.part");
        let part = fake_part("/work/c.part", 0);
        window.update(Message::Opened(part, other.clone(), said));
        let pane = holding(&window, Kind::Report);
        assert_eq!(window.panes.get(pane).map(Tabs::shown), Some(Kind::Report));
        assert_eq!(window.unsaid, ["a face is not flat"]);
        assert_eq!(window.recent, [other, path]);
    }

    #[test]
    fn a_window_on_no_project_takes_a_projects_panes_when_one_is_opened() {
        let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
        assert_eq!(window.title(), "bedev");
        let said: Arc<[String]> = Arc::new([]);
        let path = PathBuf::from("/work/b.part");
        window.update(Message::Opened(fake_part("/work/b.part", 1), path, said));
        assert_eq!(
            Arrangement::of(&window.panes),
            Arrangement::first(true).whole()
        );
        assert_eq!((window.stage, window.chosen), (1, Some(2)));
    }

    #[test]
    fn one_thing_is_asked_for_of_a_file_at_a_time_and_what_went_wrong_is_kept() {
        let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
        window.update(Message::File(file::Want::Open));
        assert_eq!(window.take_want(), Some(file::Want::Open));
        // While the person is asked, nothing more is.
        window.update(Message::File(file::Want::New));
        assert_eq!(window.take_want(), None);
        window.update(Message::Filing(Some("opening a.part\u{2026}".to_string())));
        assert_eq!(window.filing.as_deref(), Some("opening a.part\u{2026}"));

        let gone = std::io::Error::from(std::io::ErrorKind::NotFound);
        let why = file::FileError::Write(PathBuf::from("a.part"), gone);
        window.update(Message::Unopened(Arc::new(why)));
        assert!(window.filing.is_none() && window.unopened.is_some());
        // What is asked for next takes what went wrong away, and a dialog
        // closed without a file leaves the window free to ask again.
        window.update(Message::File(file::Want::Model));
        assert!(window.unopened.is_none());
        assert_eq!(window.take_want(), Some(file::Want::Model));
        window.update(Message::Filing(None));
        window.update(Message::File(file::Want::New));
        assert_eq!(window.take_want(), Some(file::Want::New));
    }

    #[test]
    fn a_project_whose_file_is_gone_is_offered_no_longer() {
        let (gone, kept) = (PathBuf::from("/work/a.part"), PathBuf::from("/work/b.part"));
        let mut window = opened(Show::Solids(Arc::new(Shapes(Vec::new()))));
        window.recent = vec![gone.clone(), kept.clone()];
        let failed = |path: &PathBuf, kind: std::io::ErrorKind| {
            let why = ViewError::File(path.clone(), std::io::Error::from(kind));
            Message::Unopened(Arc::new(file::FileError::Open(why)))
        };
        // One that is there and could not be read may be read yet.
        window.update(failed(&kept, std::io::ErrorKind::PermissionDenied));
        assert_eq!(window.recent, [gone.clone(), kept.clone()]);
        window.update(failed(&gone, std::io::ErrorKind::NotFound));
        assert_eq!(window.recent, [kept]);
        assert!(window.take_remembered().is_some());
    }

    #[test]
    fn while_runs_are_planned_the_window_says_so_and_saves_no_program() {
        let mut window = opened(Show::Part(programmed("a.part", 2)));
        // While checks have not completed, SaveProgram asks for confirmation first.
        window.update(Message::SaveProgram);
        assert!(window.save_guard.is_some());
        assert_eq!(window.take_want(), None);
        window.update(Message::ConfirmSaveProgram);
        assert!(window.save_guard.is_none());
        assert!(matches!(
            window.take_want(),
            Some(file::Want::Program { .. })
        ));
        window.update(Message::Wrote(PathBuf::from("a.nc")));
        assert!(window.filing.is_none() && window.wrote.is_some());

        let text = "units mm\nstock Box(w=10, l=10, h=10, x=0, y=0, z=0)\n";
        let read = Arc::new(watch::Unplanned::of(text).unwrap());
        window.update(Message::Planning(watch::Planning {
            read,
            done: 1,
            of: 3,
        }));
        // The statements are the new text's already.
        assert_eq!(window.entries().len(), 2);
        assert!(window.wrote.is_none());
        for kind in Kind::ALL {
            let said = matches!(kind, Kind::View | Kind::Program | Kind::Report);
            assert_eq!(window.stale(kind).is_some(), said, "{}", kind.word());
        }
        window.update(Message::SaveProgram);
        assert_eq!(window.take_want(), None);

        window.update(Message::Reloaded(programmed("a.part", 2)));
        assert!(Kind::ALL.iter().all(|kind| window.stale(*kind).is_none()));
    }

    #[test]
    fn the_report_is_brought_to_the_front_of_the_pane_it_is_a_tab_of() {
        let mut window = opened(Show::Part(fake_part("a.part", 1)));
        window.operations();
        let pane = holding(&window, Kind::Report);
        assert_eq!(window.panes.get(pane).map(Tabs::shown), Some(Kind::Program));
        window.update(Message::Front(Kind::Report));
        assert_eq!(window.panes.get(pane).map(Tabs::shown), Some(Kind::Report));
        assert!(window.take_remembered().is_some());
        // In front already, nothing changes.
        window.update(Message::Front(Kind::Report));
        assert!(window.take_remembered().is_none());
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
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb, entry=plunge, stepdown=5,
           feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    #[test]
    fn a_run_is_listed_with_its_stage_and_what_its_stage_is_called() {
        let project = bedev_project::Project::read(TEXT).unwrap();
        let stage = |label: &str| Stage {
            label: label.to_string(),
            ..Stage::default()
        };
        let stages = [stage("blank"), stage("Face Deck"), stage("Pocket Pit")];
        let outline = outline::entries(&project, &stages);

        assert_eq!(outline.len(), project.statements.len());
        let runs: Vec<_> = outline
            .iter()
            .filter(|e| e.placed.line == Line::Run)
            .map(|e| (e.placed.first, e.label.as_deref(), e.stage, e.run()))
            .collect();
        assert_eq!(
            runs,
            [
                (2, Some("Face Deck"), Some(1), Some(0)),
                (17, Some("Pocket Pit"), Some(2), Some(1)),
            ]
        );
        // Only the stock shows a stage besides, and nothing else is a run.
        for entry in outline.iter().filter(|e| e.placed.line != Line::Run) {
            assert_eq!(entry.run(), None);
            assert_eq!(entry.stage.is_some(), entry.placed.line == Line::Stock);
        }
        // The runs of a text that is not planned have no stage, and
        // nothing is said of them.
        for entry in outline::unplanned(&project) {
            assert_eq!((entry.stage, entry.run()), (None, None));
        }
    }

    #[test]
    fn choosing_geometry_auto_expands_the_collapsed_section() {
        let project = bedev_project::Project::read(TEXT).unwrap();
        let outline = outline::unplanned(&project);
        let curve = outline
            .iter()
            .position(|e| e.placed.line == Line::Curve)
            .unwrap();
        let part = Arc::new(Part {
            text: Numbered::of(TEXT.to_string()),
            normals: vec![None; outline.len()],
            outline,
            ..unshared(fake_part("a.part", 2))
        });
        let mut window = opened(Show::Part(part));
        assert!(window.collapsed.is(outline::Group::Geometry));

        // Toggling a group collapses/expands it directly.
        window.update(Message::ToggleGroup(outline::Group::Surfaces));
        assert!(window.collapsed.is(outline::Group::Surfaces));
        window.update(Message::ToggleGroup(outline::Group::Surfaces));
        assert!(!window.collapsed.is(outline::Group::Surfaces));

        // Picking or choosing a curve auto-expands Geometry.
        window.update(Message::Pick(Some(curve)));
        assert!(!window.collapsed.is(outline::Group::Geometry));
        assert_eq!(window.chosen, Some(curve));
    }

    #[test]
    fn retargeting_a_run_rewrites_its_target_field_and_escape_cancels() {
        let project = bedev_project::Project::read(TEXT).unwrap();
        let outline = outline::unplanned(&project);
        let face = outline
            .iter()
            .position(|e| e.placed.kind.as_ref().is_some_and(|k| k.text == "Face"))
            .unwrap();
        let pit = outline
            .iter()
            .position(|e| e.placed.name.as_deref() == Some("Pit"))
            .unwrap();
        let tool = outline
            .iter()
            .position(|e| e.placed.line == Line::Tool)
            .unwrap();
        let part = Arc::new(Part {
            text: Numbered::of(TEXT.to_string()),
            normals: vec![None; outline.len()],
            outline,
            ..unshared(fake_part("a.part", 2))
        });
        let mut window = opened(Show::Part(part));
        window.update(Message::Choose(face));

        let retarget = properties::Retarget {
            run: face,
            field: "on",
            kinds: &["Region"],
        };
        // Starting retarget auto-expands Surfaces and Escape cancels it.
        window.update(Message::ToggleGroup(outline::Group::Surfaces));
        window.update(Message::Retarget(Some(retarget)));
        assert!(!window.collapsed.is(outline::Group::Surfaces));
        let esc = window.key(
            &iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
            iced::keyboard::Modifiers::empty(),
            false,
        );
        assert!(matches!(esc, Some(Message::Retarget(None))));
        window.update(Message::Retarget(None));
        assert!(window.retarget.is_none());

        // Clicking a compatible surface emits Change::Set on the run and keeps the run chosen.
        window.update(Message::Retarget(Some(retarget)));
        window.update(Message::Pick(Some(pit)));
        assert!(window.retarget.is_none());
        assert_eq!(window.chosen, Some(face));
        let job = window.take_job().expect("retarget asked for a Set edit");
        assert_eq!(
            job.change,
            edit::Change::Set {
                statement: face,
                spot: edit::Spot::Field("on".to_string()),
                value: "Pit".to_string(),
            }
        );

        // Clicking an incompatible statement cancels retarget and selects that statement.
        window.update(Message::Retarget(Some(retarget)));
        window.update(Message::Choose(tool));
        assert!(window.retarget.is_none());
        assert_eq!(window.chosen, Some(tool));
        assert!(window.take_job().is_none());
    }

    #[test]
    fn add_run_for_surface_or_circle_seeds_target_field() {
        let project = bedev_project::Project::read(TEXT).unwrap();
        let outline = outline::unplanned(&project);
        let part = Arc::new(Part {
            text: Numbered::of(TEXT.to_string()),
            normals: vec![None; outline.len()],
            outline,
            ..unshared(fake_part("a.part", 2))
        });
        let mut window = opened(Show::Part(part));

        // Region opens a narrowed chooser (Face / Pocket) and seeds `on`/`floor` when picked.
        window.update(Message::Add(adding::Act::RunFor {
            target: "Deck".to_string(),
            line: Line::Surface,
            kind: "Region".to_string(),
        }));
        assert!(window.adding.is_some());
        window.update(Message::Add(adding::Act::Abandon));
        assert!(window.adding.is_none());

        // Circle jumps straight into Drill filling with `holes` pre-filled.
        window.update(Message::Add(adding::Act::RunFor {
            target: "H1".to_string(),
            line: Line::Curve,
            kind: "Circle".to_string(),
        }));
        assert!(window.adding.is_some());

        // Picking an optional field chip keeps Spot::NewField open and fills `name=`.
        window.update(Message::Add(adding::Act::Abandon));
        let tool = window
            .entries()
            .iter()
            .position(|e| e.placed.line == Line::Tool)
            .unwrap();
        window.update(Message::Choose(tool));
        window.update(Message::Edit(edit::Act::Open(edit::Spot::NewField)));
        window.update(Message::Edit(edit::Act::PickField("flute_len")));
        assert_eq!(
            window.edits.editing.as_ref().map(|e| e.typed.as_str()),
            Some("flute_len=")
        );
    }

    #[test]
    fn outline_expand_collapse_all_and_viewport_toast_fade_cleanly() {
        let project = bedev_project::Project::read(TEXT).unwrap();
        let outline = outline::unplanned(&project);
        let part = Arc::new(Part {
            text: Numbered::of(TEXT.to_string()),
            normals: vec![None; outline.len()],
            outline,
            ..unshared(fake_part("a.part", 2))
        });
        let mut window = opened(Show::Part(part));

        window.update(Message::SetAllGroups(true));
        assert!(outline::visible(window.entries(), window.collapsed).is_empty());
        window.update(Message::SetAllGroups(false));
        assert_eq!(
            outline::visible(window.entries(), window.collapsed).len(),
            window.entries().len()
        );

        // Undo when empty flashes a toast that holds then fades out cleanly.
        assert!(!window.edits.can_undo());
        window.update(Message::Edit(edit::Act::Undo));
        let toast = window.toast.as_ref().expect("toast created");
        assert_eq!(toast.text, "nothing to undo");
        assert_eq!(toast.alpha(), 1.0);

        window.glided(TOAST_HOLD * 0.5);
        assert_eq!(window.toast.as_ref().unwrap().alpha(), 1.0);
        window.glided(TOAST_HOLD * 0.5 + TOAST_FADE * 0.5);
        let mid_alpha = window.toast.as_ref().unwrap().alpha();
        assert!(mid_alpha > 0.0 && mid_alpha < 1.0);
        window.glided(TOAST_FADE);
        assert!(window.toast.is_none());
    }

    #[test]
    fn recent_labels_disambiguate_matching_filenames_by_parent_folder() {
        let p1 = PathBuf::from("/work/alpha/new.part");
        let p2 = PathBuf::from("/work/beta/new.part");
        let p3 = PathBuf::from("/work/gamma/plate.part");
        assert_eq!(
            recent_labels(&[p1.as_path(), p2.as_path(), p3.as_path()]),
            ["alpha/new.part", "beta/new.part", "plate.part"]
        );
    }

    #[test]
    fn top_bar_pane_toggles_and_auto_collapsing_properties_work_cleanly() {
        let mut window = opened(Show::Part(fake_part("a.part", 2)));
        assert!(panes::is_shown(&window.panes, Kind::Text));
        assert!(!window.hidden.is(Kind::Text));

        // Clicking a visible front pane hides it cleanly.
        window.update(Message::TogglePane(Kind::Text));
        assert!(window.hidden.is(Kind::Text));
        assert!(!panes::is_shown(&window.panes, Kind::Text));

        // Clicking a hidden pane restores it and brings it to front.
        window.update(Message::TogglePane(Kind::Text));
        assert!(!window.hidden.is(Kind::Text));
        assert!(panes::is_shown(&window.panes, Kind::Text));

        // Clicking a pane tucked behind a sibling tab brings it to front first,
        // then hides it on the next click.
        assert!(!panes::is_shown(&window.panes, Kind::Report));
        window.update(Message::TogglePane(Kind::Report));
        assert!(panes::is_shown(&window.panes, Kind::Report));
        window.update(Message::TogglePane(Kind::Report));
        assert!(window.hidden.is(Kind::Report));

        // Empty-3D click clears selection and auto-collapses Properties without
        // marking Properties permanently hidden in remembered settings.
        assert!(window.auto_properties);
        assert!(panes::is_shown(&window.panes, Kind::Properties));
        window.update(Message::Pick(None));
        assert_eq!(window.chosen, None);
        assert!(window.properties_auto_hidden);
        assert!(!window.hidden.is(Kind::Properties));
        assert!(!panes::is_shown(&window.panes, Kind::Properties));

        // Choosing a statement restores Properties automatically.
        window.update(Message::Choose(2));
        assert!(!window.properties_auto_hidden);
        assert!(panes::is_shown(&window.panes, Kind::Properties));

        // Turning auto_properties off keeps Properties open when clearing choice.
        window.update(Message::ToggleAutoProperties);
        assert!(!window.auto_properties);
        window.update(Message::ClearChoice);
        assert_eq!(window.chosen, None);
        assert!(!window.properties_auto_hidden);
        assert!(panes::is_shown(&window.panes, Kind::Properties));
    }

    #[test]
    fn verify_badge_reports_checking_clean_and_findings() {
        let mut window = opened(Show::Part(fake_part("a.part", 1)));
        assert_eq!(
            window.verify_badge(),
            Some(("checking\u{2026}".to_string(), false, false))
        );

        let part = shown(&window).clone();
        let clean = Arc::new(Checked {
            of: part.clone(),
            runs: vec![bedev_project::RunReport {
                findings: Some(Vec::new()),
                engagement: None,
                body: Some(bedev_verify::BodyChecked {
                    touches: Vec::new(),
                    unjudged: Vec::new(),
                }),
            }],
            leftover: Some(bedev_verify::Leftover {
                cells: 0,
                volume: 0.0,
                deepest: None,
                places: Vec::new(),
                unprobed: 0,
            }),
            failed: None,
        });
        window.update(Message::Checked(clean));
        assert_eq!(
            window.verify_badge(),
            Some(("clean".to_string(), false, true))
        );

        let dirty = Arc::new(Checked {
            of: part,
            runs: vec![bedev_project::RunReport {
                findings: Some(vec![Finding::Grew { at: P3::ORIGIN }]),
                engagement: None,
                body: Some(bedev_verify::BodyChecked {
                    touches: Vec::new(),
                    unjudged: Vec::new(),
                }),
            }],
            leftover: Some(bedev_verify::Leftover {
                cells: 4,
                volume: 1.5,
                deepest: None,
                places: Vec::new(),
                unprobed: 0,
            }),
            failed: None,
        });
        window.update(Message::Checked(dirty));
        assert_eq!(
            window.verify_badge(),
            Some(("1 finding \u{b7} leftover".to_string(), true, false))
        );
    }

    #[test]
    fn topbar_progressively_trims_optional_controls_as_window_narrows() {
        let wide = TopbarFit::for_width(1320.0, true, true);
        assert_eq!(
            wide,
            TopbarFit {
                recents: RECENT_SHOWN,
                file_actions: true,
                history: true,
                panes: true,
                badge: true,
            }
        );

        let default_w = TopbarFit::for_width(1100.0, true, true);
        assert_eq!(default_w.recents, 1);
        assert!(default_w.file_actions && default_w.history && default_w.panes && default_w.badge);

        let compact = TopbarFit::for_width(720.0, true, true);
        assert_eq!(compact.recents, 0);
        assert!(!compact.history && !compact.file_actions);
        assert!(compact.panes && compact.badge);

        let tiny = TopbarFit::for_width(360.0, true, true);
        assert_eq!(
            tiny,
            TopbarFit {
                recents: 0,
                file_actions: false,
                history: false,
                panes: false,
                badge: false,
            }
        );
    }

    #[test]
    fn clicking_a_gcode_move_snaps_the_playhead_and_active_line_follows_playback() {
        let run = play::tests::run();
        let mut part = unshared(programmed("a.part", 1));
        part.stages[1].played = Some(run.clone());
        if let Ok(program) = &mut part.program {
            // Map each of the 6 steps onto G-code lines 6..=11.
            program.runs[0].steps = vec![6, 7, 8, 9, 10, 11];
        }
        let mut window = opened(Show::Part(Arc::new(part)));
        // Opened at end of run -> step 5 -> line 11.
        assert_eq!(window.active_program_line(), Some(11));

        // Clicking line 8 snaps the playhead directly to step 2.
        window.update(Message::ProgramLine(8));
        assert_eq!(window.head.as_ref().map(|h| h.at), Some(2.0));
        assert_eq!(window.active_program_line(), Some(8));

        // Stepping forward moves the active G-code line along with the playhead.
        window.update(Message::Play(play::Act::Step { on: true }));
        assert_eq!(window.active_program_line(), Some(9));
    }

    #[test]
    fn save_program_saves_immediately_when_clean_and_guards_when_findings_exist() {
        let mut window = opened(Show::Part(programmed("a.part", 1)));
        let part = shown(&window).clone();

        // Clean check -> SaveProgram proceeds immediately without a guard.
        let clean = Arc::new(Checked {
            of: part.clone(),
            runs: vec![bedev_project::RunReport {
                findings: Some(Vec::new()),
                engagement: None,
                body: Some(bedev_verify::BodyChecked {
                    touches: Vec::new(),
                    unjudged: Vec::new(),
                }),
            }],
            leftover: Some(bedev_verify::Leftover {
                cells: 0,
                volume: 0.0,
                deepest: None,
                places: Vec::new(),
                unprobed: 0,
            }),
            failed: None,
        });
        window.update(Message::Checked(clean));
        window.update(Message::SaveProgram);
        assert!(window.save_guard.is_none());
        assert!(matches!(
            window.take_want(),
            Some(file::Want::Program { .. })
        ));
        window.update(Message::Wrote(PathBuf::from("a.nc")));

        // Check with findings -> SaveProgram raises guard; Cancel dismisses it.
        let dirty = Arc::new(Checked {
            of: part,
            runs: vec![bedev_project::RunReport {
                findings: Some(vec![Finding::Grew { at: P3::ORIGIN }]),
                engagement: None,
                body: Some(bedev_verify::BodyChecked {
                    touches: Vec::new(),
                    unjudged: Vec::new(),
                }),
            }],
            leftover: Some(bedev_verify::Leftover {
                cells: 0,
                volume: 0.0,
                deepest: None,
                places: Vec::new(),
                unprobed: 0,
            }),
            failed: None,
        });
        window.update(Message::Checked(dirty));
        window.update(Message::SaveProgram);
        assert_eq!(window.save_guard.as_deref(), Some("1 finding"));
        assert_eq!(window.take_want(), None);
        window.update(Message::CancelSaveProgram);
        assert!(window.save_guard.is_none());
    }
}
