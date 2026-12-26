//! The window. Holds no state of its own. Nothing in the core may depend on it.

mod actions;
mod adding;
mod away;
mod beneath;
mod camera;
mod caught;
mod choosing;
mod chrome;
mod clouds;
mod drawing;
mod edit;
mod facing;
mod facts;
mod file;
mod fixtures;
mod glass;
mod grid;
mod hint;
mod host;
mod import;
mod invite;
mod jobs;
mod kit;
mod ladder;
mod leftover;
mod library;
mod lines;
mod listing;
mod look;
mod measure;
mod menu;
mod misfit;
mod outline;
mod palette;
mod panes;
mod part;
mod play;
mod pool;
mod preview;
mod printed;
mod program;
mod properties;
mod proposing;
mod reload;
mod remembered;
mod report;
mod revolved;
mod scene;
mod short;
mod shortcuts;
mod sight;
mod solid;
mod theme;
mod timeline;
mod timing;
mod todo;
mod topbar;
mod transport;
mod travel;
mod triad;
mod viewport;
mod views;
mod watch;
mod words;
mod write;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bedev_project::{Line, PlanError, ProjectError};
use bedev_stock::StockError;
use iced::advanced::widget::{Id, Operation};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, pane_grid, row, shader, space, stack, text};
use iced::{Center, Element, Fill};

use away::away;
use camera::Toast;
use clouds::Clouds;
use kit::{no_project, said, small, GAP, SMALLEST, STATUS};
use ladder::Ladder;
use look::Look;
use palette::Palette;
use panes::{Arrangement, Kind, Tabs};
use part::Part;
use play::Playhead;
use remembered::Remembered;
use report::{Checked, Mark};
use scene::Shapes;
use transport::LONGEST;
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
    /// What reads and plans the project panicked.
    Panicked(PathBuf, caught::Panicked),
}

impl std::fmt::Display for ViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ViewError::Host(e) => write!(f, "the window could not run: {e}"),
            ViewError::File(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Project(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Stock(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Plan(path, e) => write!(f, "{}: {e}", path.display()),
            ViewError::Panicked(path, e) => write!(f, "{}: {e}", path.display()),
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

/// How long the window rests before the strip at its foot says it is
/// asleep.
const DOZES: Duration = Duration::from_secs(2);

/// How long each step of what the strip shows of a window asleep lasts.
const SNORE: Duration = Duration::from_secs(1);

/// How the frames come, and the edge the system puts round them: nothing
/// of the project, nor of how it is looked at.
struct Frame {
    opened: Instant,
    /// When the frame before this one came.
    last: Instant,
    /// When the last frame was asked for, if none was on its way then,
    /// and else when it came.
    since: Instant,
    /// When a frame was asked for after none was on its way, until it
    /// comes.
    asked: Option<Instant>,
    /// When the second being counted began.
    began: Instant,
    counting: Second,
    counted: Option<Second>,
    /// When the window came to rest, while no frame is on its way.
    rested: Option<Instant>,
    /// Which step of being asleep the strip shows, once the window has
    /// rested long enough to be: the first is nothing.
    asleep: Option<u32>,
    glass: Option<Glass>,
    /// True when custom borderless window chrome is active (Windows).
    custom_chrome: bool,
    /// True while the OS window is maximized (switches the maximize/restore icon).
    maximized: bool,
    /// True while the cursor hovers the maximize button under `HTMAXBUTTON`.
    max_hovered: bool,
    /// Pending window caption action to execute in the host.
    chrome_act: Option<chrome::Act>,
    /// Text queued to be written to the OS clipboard by the host.
    pending_copy: Option<String>,
}

impl Frame {
    fn new(now: Instant) -> Self {
        Self {
            opened: now,
            last: now,
            since: now,
            asked: None,
            began: now,
            counting: Second::default(),
            counted: None,
            rested: None,
            asleep: None,
            glass: None,
            custom_chrome: false,
            maximized: false,
            max_hovered: false,
            chrome_act: None,
            pending_copy: None,
        }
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

/// What may stand under the outline's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Under {
    /// The fault in the file.
    Fault,
    /// Why the last change that was no value's was refused.
    Refused,
    /// How much is left standing after the last run.
    Left,
    /// What puts a statement in, and writes the chosen run again.
    Adding,
}

/// What the window has of the project and of what is being done to it:
/// what its text gave through `bedev-project`, what is asked of its files
/// and of the library, and what is on its way into its text. None of it
/// is the project's own: the text is, and this is read from it again.
struct OfProject {
    show: Show,
    /// Why the latest save of the file could not be read or planned, if so.
    fault: Option<Arc<LoadError>>,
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
    /// The ladders of the runs that have been played, the latest last.
    ladders: Vec<Ladder>,
    /// The part's shapes, and after them the blocks of the shown run's
    /// ladder that are handed to the graphics card. Between them stands
    /// the stock coloured, or the finished part in the order of its
    /// surfaces, when one is shown. Nothing while the part's shapes are
    /// all there is to draw from.
    shapes: Option<Arc<Shapes>>,
    /// The stock of a stage being coloured by how far it stands off the
    /// finished part, or coloured, while the leftover is shown.
    leftover: Option<leftover::Colouring>,
    /// The stock coloured that stands among `shapes`, when one does.
    tinted: Option<Arc<leftover::Coloured>>,
    /// How far each surface and hole of the part shown is done, while
    /// the part is shown as its to-do list.
    listed: Option<todo::Listed>,
    /// The finished part being put in the order of its surfaces, or put,
    /// while the part is shown as its to-do list.
    painting: Option<todo::Painting>,
    /// The finished part in that order that stands among `shapes`, when
    /// one does.
    painted: Option<Arc<todo::Faced>>,
    /// The tool that does not fit that stands among `shapes`, when one
    /// does.
    stood: Option<misfit::Standing>,
    /// What is to be done off the thread that draws, and what of it is
    /// still wanted.
    jobs: jobs::Jobs,
    /// What checking says of the part, as far as it is known.
    checked: Option<Arc<Checked>>,
    /// What has yet to be asked for of a file.
    want: Option<file::Want>,
    /// A project that was opened and has yet to be watched and shown.
    opening: Option<Box<file::Opened>>,
    /// How the STEP file that was picked is to be imported, until it is.
    importing: Option<import::Importing>,
    /// What is being done of what was asked for of a file, while it is:
    /// nothing said while the person is asked for a file.
    filing: Option<String>,
    /// True when what was last asked for of a file is to save programs or
    /// sheets.
    saving: bool,
    /// How many projects were opened in the place of the first.
    shown_nth: u64,
    /// Why what was last asked for of a file was not done, or what else
    /// failed that no card or pane says.
    unopened: Option<Arc<file::FileError>>,
    /// The files the setups' programs were last written to, while the
    /// programs are still the ones that were written.
    wrote: Vec<PathBuf>,
    /// Confirmation warning when `save…` is clicked while checks are running
    /// or have findings/touches/leftover.
    save_guard: Option<String>,
    /// What the import the project came from could not say of the model.
    unsaid: Vec<String>,
    /// What the user's library keeps, once its file has been read.
    kept: Option<Arc<library::Kept>>,
    /// What is kept while something is saved to the library.
    shelf: library::Shelf,
    /// Runs asked to be proposed, while they are being proposed or looked
    /// over.
    proposing: Option<proposing::Proposing>,
    /// What `apply` put in, from when its text is written until it is
    /// planned.
    landing: Option<proposing::Landing>,
    /// What is said of what `apply` put in, and the text it is said of.
    landed: Option<(String, String)>,
}

/// How the project is looked at: what is chosen, where the eye is, which
/// panes are open and how the window looks.
struct Looking {
    /// Which stage of the part the 3D view shows.
    stage: usize,
    /// Which statement of the part's outline is chosen, if one is.
    chosen: Option<usize>,
    /// The statements chosen alongside the chosen one, in the order they
    /// were put among them. Empty while none is chosen.
    also: Vec<usize>,
    /// True while Shift is held, so that a row pressed in the outline is
    /// chosen alongside the chosen one.
    shift: bool,
    /// Which sections of the grouped outline are collapsed.
    collapsed: outline::Collapsed,
    /// Active quick-filter query narrowing the Outline pane.
    outline_filter: String,
    /// True when the Outline filter input should receive keyboard focus next frame.
    focus_outline_filter: bool,
    /// True while the Keyboard Shortcuts reference modal is open.
    shortcuts_open: bool,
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
    /// How large the 3D view is, in the window's own pixels, as it was
    /// last drawn.
    sight: iced::Size,
    /// Where the eye was before it went to see the place marked, when it
    /// did.
    went: Option<sight::Went>,
    /// Active smooth transition of the 3D camera, if one is running.
    glide: Option<views::Glide>,
    /// The seconds left before an eye a hand has moved follows a tool
    /// again.
    eye_held: f32,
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
    /// Where along the run of the stage shown the 3D view is looking. A
    /// stage that is no run's has none.
    head: Option<Playhead>,
    /// Which of the speeds a run is played at.
    speed: usize,
    /// The row of what a proposal left out that is looked at, if one is.
    looked: Option<misfit::Looked>,
    /// The pane that was last pressed, if one has been.
    pressed: Option<pane_grid::Pane>,
    /// The place marked in the 3D view, if one is.
    marked: Option<bedev_math::P3>,
    /// The projects last opened, the latest first.
    recent: Vec<PathBuf>,
    /// When each of those was last opened, as far as it is known.
    last_opened: Vec<(PathBuf, u64)>,
    /// True while a file is held over the window to be dropped on it.
    hovering: bool,
    /// How large the window stands and where, as it is remembered.
    bounds: remembered::Bounds,
    /// The lines of what is remembered that another build wrote, and the
    /// version it wrote them as, kept to be written again.
    unknown: (Vec<String>, u32),
    /// Last active playhead G-code line revealed in the Program pane.
    last_program_line: Option<usize>,
    /// True while the timeline along the window's bottom is closed.
    timeline_closed: bool,
    /// True while the strip along the window's bottom does not say how
    /// the frames come.
    frames_hidden: bool,
    /// The run whose block of the timeline the cursor is over.
    timeline_over: Option<usize>,
    /// Currently open top-bar menu dropdown, if any.
    menu: Option<menu::Open>,
}

/// What a press on a surface is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Choosing it.
    Choosing,
    /// Pointing a run at it in the place of the surface it cuts.
    Retargeting(properties::Retarget),
    /// Saying it is the face a new setup should hold up.
    Facing,
}

impl Mode {
    /// The run being pointed at another surface, while one is.
    fn retarget(self) -> Option<properties::Retarget> {
        match self {
            Mode::Retargeting(retarget) => Some(retarget),
            Mode::Choosing | Mode::Facing => None,
        }
    }

    /// True while the face a new setup should hold up is asked for.
    fn facing(self) -> bool {
        self == Mode::Facing
    }

    /// No run is pointed at another surface any longer.
    fn end_retarget(&mut self) {
        self.take_retarget();
    }

    /// The run that was being pointed at another surface, which no
    /// longer is.
    fn take_retarget(&mut self) -> Option<properties::Retarget> {
        let retarget = self.retarget();
        if retarget.is_some() {
            *self = Mode::Choosing;
        }
        retarget
    }

    /// No face is asked for any longer.
    fn end_facing(&mut self) {
        if self.facing() {
            *self = Mode::Choosing;
        }
    }
}

struct Window {
    project: OfProject,
    looking: Looking,
    frame: Frame,
    mode: Mode,
}

#[derive(Debug, Clone)]
enum Message {
    Frame(Instant),
    Glass(Glass),
    /// Choose this statement of the outline.
    Choose(usize),
    /// A row of the outline was pressed: choose its statement, or with
    /// Shift held put it among those chosen alongside the chosen one or
    /// take it from them.
    Row(usize),
    /// Choose the first of these statements of the outline, and the rest
    /// alongside it.
    ChooseAll(Vec<usize>),
    /// Toggle a collapsible section in the outline.
    ToggleGroup(outline::Group),
    /// Expand or collapse every section in the outline.
    SetAllGroups(bool),
    /// Show, bring to front, or hide a pane from the top bar.
    TogglePane(Kind),
    /// Toggle auto-collapsing Properties on empty selection.
    ToggleAutoProperties,
    /// Show or hide how the frames come, in the strip along the window's
    /// bottom.
    ToggleFrames,
    /// Clear the active choice (from empty-viewport click or Escape).
    ClearChoice,
    /// Begin or cancel retargeting a run to another surface.
    Retarget(Option<properties::Retarget>),
    /// Ask for the face a new setup should hold up, or no longer.
    Facing(bool),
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
    /// The part shown, with the finished part put in.
    Finished(Arc<Part>),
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
    /// Put the statement of the part shown that something drawn in the
    /// 3D view is of among those chosen alongside the chosen one, or take it
    /// from them: it was pressed with Shift held.
    Also(usize),
    /// Change the project, or take in a change that was tried.
    Edit(edit::Act),
    /// Say a statement that is to be put into the project, or put it in.
    Add(adding::Act),
    /// Move the playhead, or play.
    Play(play::Act),
    /// Play at the next of the speeds.
    Faster,
    /// The runs of the text the file holds are being planned.
    Planning(watch::Planning),
    /// The setups' programs were written to these files.
    Wrote(Vec<PathBuf>),
    /// The machines' files beside the project, by their names.
    Machines(Vec<String>),
    /// A machine's file stands beside the project under this name.
    Copied(String),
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
    /// Look at a surface or a hole the report says something of: choose
    /// this statement, turn the eye to it, and mark this place on it.
    Surface(usize, Option<bedev_math::P3>),
    /// Bring a kind of pane to the front of the pane it is a tab of.
    Front(Kind),
    /// Window caption action (minimize, maximize/restore, close).
    Chrome(chrome::Act),
    /// Open a project, make one or import one.
    File(file::Want),
    /// A file is held over the window to be dropped on it, or no longer.
    Hovering(bool),
    /// Write the program to a file (prompts if checks are running or found issues).
    SaveProgram,
    /// Write each setup's sheet to a file.
    SaveSheet,
    /// Write the program despite a check warning.
    ConfirmSaveProgram,
    /// Dismiss the program save warning.
    CancelSaveProgram,
    /// A project was opened: its part, its file, and what an import
    /// could not say of it.
    Opened(Arc<Part>, PathBuf, Arc<[String]>),
    /// What was asked for of a file could not be done.
    Unopened(Arc<file::FileError>),
    /// What the library's file keeps now.
    Kept(Arc<library::Kept>),
    /// Save something to the library.
    Shelf(library::Act),
    /// Ask for runs to be proposed, or do something with what came.
    Propose(proposing::Act),
    /// Open or close the timeline, move its bar, or take in what the
    /// cursor is over on it.
    Timeline(timeline::Act),
    /// Open, switch, or close the top-bar application menu.
    Menu(menu::Act),
    /// Dismiss the open menu and run the selected action.
    MenuRun(Box<Message>),
    /// Copy the shown pane's text to the clipboard.
    Copy(Kind),
    /// Update the Outline pane quick-filter query.
    OutlineFilter(String),
    /// Show the Outline pane and focus its quick-filter input (`Ctrl+F`).
    FocusOutlineFilter,
    /// Show or hide the keyboard shortcuts reference overlay (`?` / `F1`).
    Shortcuts(bool),
}

impl Window {
    /// A window on `show`, looking as it is remembered to. A project
    /// opens with its last run chosen, and so with the stock as every run
    /// has left it.
    fn new(show: Show, remembered: Remembered) -> Self {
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
            project: OfProject {
                ladders: Vec::new(),
                shapes: None,
                leftover: None,
                tinted: None,
                listed: None,
                painting: None,
                painted: None,
                stood: None,
                jobs: jobs::Jobs::default(),
                checked: None,
                want: None,
                opening: None,
                importing: None,
                filing: None,
                saving: false,
                shown_nth: 0,
                unopened: None,
                wrote: Vec::new(),
                save_guard: None,
                unsaid: Vec::new(),
                kept: None,
                shelf: library::Shelf::default(),
                proposing: None,
                landing: None,
                landed: None,
                show,
                fault: None,
                planning: None,
                unplanned: None,
                faulty: None,
                edits: edit::Edits::default(),
                adding: None,
            },
            looking: Looking {
                head,
                speed: play::FIRST_SPEED,
                looked: None,
                pressed: None,
                marked: None,
                recent: remembered.recent,
                last_opened: remembered.last_opened,
                hovering: false,
                bounds: remembered.bounds,
                unknown: (remembered.unknown, remembered.version),
                last_program_line: None,
                timeline_closed: remembered.timeline_closed,
                frames_hidden: remembered.frames_hidden,
                timeline_over: None,
                menu: None,
                stage,
                chosen,
                also: Vec::new(),
                shift: false,
                collapsed: outline::Collapsed::default(),
                outline_filter: String::new(),
                focus_outline_filter: false,
                shortcuts_open: false,
                toast: None,
                unrevealed: Kind::LIT.to_vec(),
                places: lines::Places::default(),
                replaced: false,
                aim: views::Aim::default(),
                aim_epoch: 0,
                sight: iced::Size::new(1000.0, 1000.0),
                went: None,
                glide: None,
                eye_held: 0.0,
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
                palette: remembered.look.palette(),
                look: remembered.look,
                typing: None,
                changed: false,
            },
            frame: Frame::new(Instant::now()),
            mode: Mode::Choosing,
        }
    }

    /// Counts the frames and the waits between them from `now` on.
    fn count_from(&mut self, now: Instant) {
        (self.frame.last, self.frame.began) = (now, now);
        self.frame.counting = Second::default();
    }

    /// A frame is asked for at `now`, after none was: the wait for it is
    /// counted from now, since nothing was waited for before. A second
    /// that was being counted and is long over is said first.
    pub(crate) fn woke(&mut self, now: Instant) {
        self.frame.last = now;
        self.frame.asked = Some(now);
        (self.frame.rested, self.frame.asleep) = (None, None);
        if now.duration_since(self.frame.began) >= Duration::from_secs(1) {
            if self.frame.counting.frames > 0 {
                self.say_second();
            }
            self.frame.began = now;
        }
    }

    /// The last frame is shown at `now` and no other is on its way: how
    /// long it took to show, from when it was asked for, is a wait as
    /// one between two frames is.
    pub(crate) fn rested(&mut self, now: Instant) {
        let waited = now.duration_since(self.frame.since).as_secs_f32() * 1000.0;
        self.frame.counting.longest = self.frame.counting.longest.max(waited);
        self.frame.rested = Some(now);
    }

    /// When a window at rest is next to be drawn though nothing happened
    /// to it, so that the strip at its foot shows it asleep, and then the
    /// next step of that. Never while the strip does not say how the
    /// frames come, or while a frame is on its way.
    pub(crate) fn dozes_at(&self) -> Option<Instant> {
        let rested = self.frame.rested.filter(|_| !self.looking.frames_hidden)?;
        let step = self.frame.asleep.map_or(0, |step| step.saturating_add(1));
        Some(rested + DOZES + SNORE * step)
    }

    /// The window is drawn at `now` because it rests, and for nothing
    /// that happened to it: the strip shows how long it has been asleep.
    /// The frame is none of those counted, and no wait is measured to
    /// it. Nothing while a frame is on its way.
    pub(crate) fn dozed(&mut self, now: Instant) {
        let Some(rested) = self.frame.rested else {
            return;
        };
        let slept = now.duration_since(rested).checked_sub(DOZES);
        let steps = slept.map(|slept| slept.as_millis() / SNORE.as_millis());
        self.frame.asleep = steps.map(|steps| u32::try_from(steps).unwrap_or(u32::MAX));
    }

    /// Says how the frames of the second that was counted came, and
    /// begins to count the next.
    fn say_second(&mut self) {
        let second = std::mem::take(&mut self.frame.counting);
        printed::print(format!(
            "frames: {} in the last second, the longest wait {:.1} ms",
            second.frames, second.longest
        ));
        self.frame.counted = Some(second);
    }

    /// True while what the window shows changes with time alone, so that
    /// the next frame differs from this one though nothing happened to
    /// the window: something turns, drifts, plays, glides or fades, the
    /// graphics card is being handed a ladder, or the seconds a proposal
    /// has been waited for are counted.
    pub(crate) fn moving(&self) -> bool {
        let look = &self.looking.look;
        let drifting =
            look.drifting && look.backdrop != look::Backdrop::Solid && look.clouds != Clouds::None;
        let playing = self.looking.head.as_ref().is_some_and(|head| head.playing);
        matches!(self.project.show, Show::Solids(_))
            || drifting
            || playing
            || self.looking.glide.is_some()
            || self.looking.toast.is_some()
            || self.looking.eye_held > 0.0
            || self.handing()
            || self.proposal_awaited()
    }

    /// What the window is called by the system: the project's file by
    /// its own name, and the program's.
    pub(crate) fn title(&self) -> String {
        match self.name() {
            Some(name) => words::window::title(&name),
            None => words::window::TITLE.to_string(),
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

    /// The folder the project's file is in.
    pub(crate) fn folder(&self) -> Option<PathBuf> {
        let part = self.part()?;
        let whole = file::whole(Path::new(&part.name));
        whole.parent().map(Path::to_path_buf)
    }

    /// Default folder for file dialogs: the active project's folder, falling
    /// back to the most recent project's folder.
    pub(crate) fn default_folder(&self) -> Option<PathBuf> {
        self.folder().or_else(|| {
            self.looking
                .recent
                .first()
                .and_then(|path| path.parent().map(Path::to_path_buf))
        })
    }

    /// What the window asked for of a file since this was last asked.
    pub(crate) fn take_want(&mut self) -> Option<file::Want> {
        self.project.want.take()
    }

    pub(crate) fn set_custom_chrome(&mut self, on: bool) {
        self.frame.custom_chrome = on;
    }

    pub(crate) fn set_maximized(&mut self, maximized: bool) {
        self.frame.maximized = maximized;
    }

    pub(crate) fn set_max_hovered(&mut self, hovered: bool) {
        self.frame.max_hovered = hovered;
    }

    pub(crate) fn take_chrome_act(&mut self) -> Option<chrome::Act> {
        self.frame.chrome_act.take()
    }

    pub(crate) fn take_copy(&mut self) -> Option<String> {
        self.frame.pending_copy.take()
    }

    fn copy_pane(&mut self, kind: Kind) {
        let copied = match kind {
            Kind::Text => match (&self.project.faulty, &self.project.unplanned, self.part()) {
                (Some(faulty), _, _) => Some(faulty.text().to_string()),
                (None, Some(unplanned), _) => Some(unplanned.text.text().to_string()),
                (None, None, Some(part)) => Some(part.text.text().to_string()),
                _ => None,
            },
            Kind::Program => self.shown_program().map(|p| p.text.text().to_string()),
            Kind::Sheet => self.shown_sheet().map(|s| s.text.text().to_string()),
            _ => None,
        };
        if let Some(text) = copied.filter(|t| !t.is_empty()) {
            self.frame.pending_copy = Some(text);
            self.show_toast(words::window::copied_to_clipboard(&kind.word()));
        }
    }

    /// The part shown, if a project is.
    fn part(&self) -> Option<&Part> {
        match &self.project.show {
            Show::Part(part) => Some(part),
            Show::Solids(_) => None,
        }
    }

    /// How the finished part is switched, as what makes it is told: on
    /// while the part is shown as its to-do list, whose colours stand on
    /// the finished part's faces.
    pub(crate) fn finished_wanted(&self) -> Option<bool> {
        match self.looking.layers.seen {
            views::Seen::ToDo => Some(true),
            _ => self.looking.layers.finished,
        }
    }

    /// The 3D view's layers as they are shown on the part shown.
    fn shown_layers(&self) -> views::Layers {
        self.looking
            .layers
            .of(self.part().is_some_and(|part| part.runs > 0))
    }

    /// What the window remembers of how it is looked at.
    fn remembered(&self) -> Remembered {
        Remembered {
            look: self.looking.look.clone(),
            // What the part is coloured by is not remembered.
            layers: views::Layers {
                seen: views::Seen::Plain,
                fixtures: true,
                ..self.looking.layers
            },
            nudge: self.looking.nudge,
            saved_views: self.looking.saved_views.clone(),
            hidden: self.looking.hidden,
            timeline_closed: self.looking.timeline_closed,
            frames_hidden: self.looking.frames_hidden,
            auto_properties: self.looking.auto_properties,
            arrangement: match &self.project.show {
                Show::Part(_) => Some(self.looking.layout.clone()),
                Show::Solids(_) => self.looking.arranged.clone(),
            },
            recent: self.looking.recent.clone(),
            last_opened: self.looking.last_opened.clone(),
            bounds: self.looking.bounds,
            unknown: self.looking.unknown.0.clone(),
            version: self.looking.unknown.1,
        }
    }

    /// How large the window stands and where, as it is remembered.
    pub(crate) fn bounds(&self) -> remembered::Bounds {
        self.looking.bounds
    }

    /// Takes in how large the window now stands and where, to be
    /// remembered.
    pub(crate) fn stands(&mut self, bounds: remembered::Bounds) {
        if self.looking.bounds != bounds {
            self.looking.bounds = bounds;
            self.looking.changed = true;
        }
    }

    /// The text that remembers the window, when what it remembers has
    /// changed since this was last asked.
    pub(crate) fn take_remembered(&mut self) -> Option<String> {
        std::mem::take(&mut self.looking.changed).then(|| remembered::write(&self.remembered()))
    }

    /// What is to be done to the widgets before the next frame. A pane that
    /// has come to stand where another was is scrolled to where it was when
    /// it was last in sight. Then, once after each change of what is chosen,
    /// that is brought into sight in the outline, the text and the program,
    /// in each when it is next in front of its pane; and so is why something
    /// was refused.
    fn operations(&mut self) -> Vec<Box<dyn Operation>> {
        let mut operations: Vec<Box<dyn Operation>> = Vec::new();
        if std::mem::take(&mut self.looking.focus_outline_filter) {
            operations.push(Box::new(
                iced::advanced::widget::operation::focusable::focus::<()>(outline::filter_id()),
            ));
        }
        operations.extend(self.keep_typing());
        operations.extend(
            self.project
                .importing
                .as_mut()
                .and_then(|asked| asked.give()),
        );
        operations.extend(self.give_naming());
        if let Some(adding) = &mut self.project.adding {
            operations.extend(adding.operations());
        }
        let front: Vec<Kind> = self
            .looking
            .panes
            .iter()
            .map(|(_, tabs)| tabs.shown())
            .collect();
        if std::mem::take(&mut self.looking.replaced) {
            for kind in &front {
                operations.push(Box::new(self.looking.places.back(scrolled(*kind))));
            }
        }
        let (now, later): (Vec<Kind>, Vec<Kind>) = std::mem::take(&mut self.looking.unrevealed)
            .into_iter()
            .partition(|kind| front.contains(kind));
        self.looking.unrevealed = later;
        for kind in now {
            let lit = match kind {
                Kind::Outline => {
                    if let Some((top, bottom)) = self.looking.chosen.and_then(|chosen| {
                        outline::strip_grouped(self.entries(), self.looking.collapsed, chosen, 1.0)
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
        if active_line != self.looking.last_program_line {
            self.looking.last_program_line = active_line;
            if let Some(line) = active_line {
                if front.contains(&Kind::Program)
                    && self.looking.head.as_ref().is_some_and(|h| !h.ended())
                {
                    operations.push(Box::new(lines::reveal(
                        scrolled(Kind::Program),
                        move |_| Some(lines::strip(line, line)),
                    )));
                }
            }
        }
        if std::mem::take(&mut self.project.edits.refused) {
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
            Message::Row(statement) => self.row(statement),
            Message::ChooseAll(statements) => self.choose_all(&statements),
            Message::ToggleGroup(group) => self.looking.collapsed.toggle(group),
            Message::SetAllGroups(collapsed) => self.looking.collapsed.set_all(collapsed),
            Message::TogglePane(kind) => self.toggle_pane(kind),
            Message::ToggleAutoProperties => {
                self.looking.auto_properties = !self.looking.auto_properties;
                if !self.looking.auto_properties && self.looking.properties_auto_hidden {
                    self.bring_front(Kind::Properties);
                }
                self.looking.changed = true;
            }
            Message::ToggleFrames => {
                self.looking.frames_hidden = !self.looking.frames_hidden;
                self.looking.changed = true;
            }
            Message::ClearChoice => self.clear_choice(),
            Message::Retarget(retarget) => match retarget {
                Some(retarget) => {
                    self.mode = Mode::Retargeting(retarget);
                    self.looking.collapsed.expand(outline::Group::Surfaces);
                }
                None => self.mode.end_retarget(),
            },
            Message::Facing(asked) => self.ask_face(asked),
            Message::Line(line) => {
                // The lines of a text that does not read are no statement's.
                let listed = self.project.faulty.is_none();
                let statement = outline::at_line(self.entries(), line).filter(|_| listed);
                if let Some(statement) = statement {
                    self.choose(statement);
                }
            }
            Message::Pick(statement) => self.pick(statement, false),
            Message::Also(statement) => self.pick(Some(statement), true),
            Message::Bare(part) => self.bare(part),
            Message::Unread(text) => {
                self.project.faulty = Some(text);
                self.looking.unrevealed = Kind::LIT.to_vec();
            }
            Message::ProgramLine(line) => self.program_line(line),
            Message::View(act) => self.camera(act),
            Message::Dragged(pane_grid::DragEvent::Dropped { pane, target }) => {
                self.dropped(pane, target);
            }
            Message::Dragged(_) => {}
            Message::Resized(pane_grid::ResizeEvent { split, ratio }) => {
                self.looking.panes.resize(split, ratio);
                self.looking
                    .layout
                    .sync_from(&self.looking.panes, self.effective_hidden());
                self.looking.changed = true;
            }
            Message::Tab(pane, tab) => {
                if panes::show(&mut self.looking.panes, pane, tab) {
                    self.looking
                        .layout
                        .sync_from(&self.looking.panes, self.effective_hidden());
                    self.looking.replaced = true;
                    self.looking.changed = true;
                }
            }
            Message::SplitOut(pane) => {
                if panes::split_out(&mut self.looking.panes, pane).is_some() {
                    self.looking
                        .layout
                        .sync_from(&self.looking.panes, self.effective_hidden());
                    self.looking.replaced = true;
                    self.looking.changed = true;
                }
            }
            Message::Look(act) => {
                let before = self.looking.look.clone();
                self.looking.typing = self.looking.look.act(act);
                if self.looking.look != before {
                    self.looking.palette = self.looking.look.palette();
                    self.looking.changed = true;
                }
            }
            Message::Reloaded(part) => self.reloaded(part),
            Message::Finished(part) => self.finished(part),
            Message::SaveProgram => self.save_program(),
            Message::SaveSheet => self.save_sheets(),
            Message::ConfirmSaveProgram => self.save_program_now(),
            Message::CancelSaveProgram => self.project.save_guard = None,
            Message::Chrome(act) => self.frame.chrome_act = Some(act),
            Message::File(want) => {
                // One thing is asked for of a file at a time.
                if self.project.filing.is_none() && self.project.want.is_none() {
                    self.project.saving =
                        matches!(want, file::Want::Program { .. } | file::Want::Sheets { .. });
                    self.project.want = Some(want);
                    self.project.filing = Some(String::new());
                    self.project.unopened = None;
                }
            }
            Message::Hovering(over) => self.looking.hovering = over,
            Message::Opened(part, path, unsaid) => self.opened(part, path, &unsaid),
            Message::Picked(step) => {
                self.project.importing = Some(import::Importing::of(step, &mut self.project.jobs));
                // The file is looked at in the 3D view.
                if self.bring_front(Kind::View) {
                    self.looking.changed = true;
                }
            }
            Message::Import(act) => self.import(act),
            Message::Wrote(files) => {
                for file in &files {
                    printed::print(format!("wrote: {}", file.display()));
                }
                self.project.wrote = files;
            }
            Message::Machines(files) => match &mut self.project.adding {
                Some(adding) => adding.files(files),
                None => self.machines_listed(files),
            },
            Message::Copied(name) => match &mut self.project.adding {
                Some(adding) => adding.copied(name),
                None => self.machine_copied(&name),
            },
            Message::Planning(planning) => self.planning_runs(planning),
            Message::Unopened(why) => {
                printed::print(format!("not opened: {why}"));
                // Why a model was not imported is said where it was asked
                // for how.
                if let (file::FileError::Import(..), Some(importing)) =
                    (&*why, &mut self.project.importing)
                {
                    importing.refuse(import::Refused::Import(why));
                    return;
                }
                // A project whose file is gone is offered no longer.
                if let file::FileError::Open(ViewError::File(path, e)) = &*why {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        self.looking.recent.retain(|recent| recent != path);
                        self.looking.changed = true;
                    }
                }
                self.project.unopened = Some(why);
            }
            Message::Fault(fault) => self.file_fault(fault),
            Message::Kept(kept) => self.kept(kept),
            Message::Shelf(act) => self.shelf_act(act),
            Message::Propose(act) => self.propose(act),
            Message::Timeline(act) => self.timeline_act(act),
            Message::Menu(act) => self.menu_act(act),
            Message::MenuRun(inner) => {
                self.looking.menu = None;
                self.update(*inner);
            }
            Message::Copy(kind) => self.copy_pane(kind),
            Message::OutlineFilter(query) => self.looking.outline_filter = query,
            Message::FocusOutlineFilter => {
                if self.part().is_some() {
                    if self.looking.hidden.is(Kind::Outline) {
                        self.toggle_pane(Kind::Outline);
                    } else if self.bring_front(Kind::Outline) {
                        self.looking.changed = true;
                    }
                    self.looking.focus_outline_filter = true;
                }
            }
            Message::Shortcuts(open) => {
                self.looking.shortcuts_open = open;
                if open {
                    self.looking.menu = None;
                }
            }
            Message::Unplanned(unplanned) => {
                self.project.faulty = None;
                self.unplanned(unplanned);
            }
            Message::Edit(act) => self.edit(act),
            Message::Add(act) => self.add(act),
            Message::Play(act) => self.play(act),
            Message::Faster => self.looking.speed = (self.looking.speed + 1) % play::SPEEDS.len(),
            Message::Pressed(pane) => self.looking.pressed = Some(pane),
            Message::Checked(checked) => away(self.project.checked.replace(checked)),
            Message::Mark(mark) => self.mark(mark),
            Message::Surface(statement, at) => self.look_at(statement, at),
            Message::Front(kind) => {
                if self.bring_front(kind) {
                    self.looking.changed = true;
                }
            }
            Message::Glass(glass) => {
                printed::print(format!("glass: {glass}"));
                self.frame.glass = Some(glass);
            }
            Message::Frame(now) => {
                let waited = now.duration_since(self.frame.last).as_secs_f32() * 1000.0;
                self.frame.last = now;
                self.frame.since = self.frame.asked.take().unwrap_or(now);
                let seconds = f64::from(waited) / 1000.0;
                self.played(seconds);
                self.colour();
                self.list();
                self.stand();
                self.glided(seconds.min(LONGEST) as f32);
                self.followed(seconds.min(LONGEST) as f32);
                self.frame.counting.frames += 1;
                self.frame.counting.longest = self.frame.counting.longest.max(waited);
                if now.duration_since(self.frame.began) >= Duration::from_secs(1) {
                    self.say_second();
                    self.frame.began = now;
                }
            }
        }
    }

    /// What stands under the outline's list, top to bottom, of what there
    /// is to say. What puts a statement in stands last, at the pane's
    /// foot, so that it stays where it is as what is said over it comes
    /// and goes, such as what is left standing while checking runs.
    fn under_outline(&self) -> Vec<Under> {
        let said = [
            (
                self.project.fault.is_some() && !self.project.edits.putting_back,
                Under::Fault,
            ),
            (self.project.edits.said.is_some(), Under::Refused),
            (self.left().is_some(), Under::Left),
            (self.adding().is_some(), Under::Adding),
        ];
        said.into_iter()
            .filter_map(|(is, under)| is.then_some(under))
            .collect()
    }

    /// The outline pane: the project's statements, then any fault in the
    /// file, why the last change was refused, what is left standing, and
    /// what puts a statement in.
    fn outline(&self) -> Element<'_, Message> {
        let mut lines = column![].spacing(8);
        lines = match &self.project.show {
            Show::Part(_) => lines.push(outline::view(
                scrolled(Kind::Outline),
                self.entries(),
                self.reports(),
                self.turns(),
                self.looking.chosen,
                &self.looking.also,
                self.looking.collapsed,
                self.mode.retarget(),
                &self.looking.outline_filter,
                self.looking.palette,
            )),
            Show::Solids(_) => lines.push(no_project(self.looking.palette)),
        };
        for under in self.under_outline() {
            lines = lines.push(match under {
                Under::Fault => self
                    .project
                    .fault
                    .as_ref()
                    .map(|f| said(f.to_string(), self.looking.palette)),
                Under::Refused => self
                    .project
                    .edits
                    .said
                    .clone()
                    .map(|why| said(why, self.looking.palette)),
                Under::Left => self.left(),
                Under::Adding => self.adding(),
            });
        }
        lines.into()
    }

    /// What stands under the outline to put a statement in: what is
    /// pressed to say a new one, and to write the chosen run again.
    fn adding(&self) -> Option<Element<'_, Message>> {
        let palette = self.looking.palette;
        self.part()?;
        let small = |word: &'static str, act: Option<Message>, says: &'static str| {
            let can = act.is_some();
            let does = button(text(word).size(STATUS).wrapping(Wrapping::None))
                .on_press_maybe(act)
                .padding([2, 8])
                .style(move |_, status| palette.small(can, status));
            hint::hinted(does, says, hint::Side::Over, palette)
        };
        let run = self.entry().is_some_and(|e| e.placed.line == Line::Run);
        // One is put in at a time.
        let free = self.project.adding.is_none();
        Some(
            row![
                small(
                    words::window::ADD,
                    free.then_some(Message::Add(adding::Act::Open)),
                    words::hint::ADD
                ),
                small(
                    words::window::DUPLICATE,
                    run.then_some(Message::Edit(edit::Act::Duplicate)),
                    words::hint::DUPLICATE
                ),
                small(
                    words::proposing::PROPOSE,
                    Some(Message::Propose(proposing::Act::Ask(
                        bedev_project::Scope::Project
                    ))),
                    words::hint::PROPOSE
                ),
            ]
            .spacing(4)
            .wrap()
            .vertical_spacing(4)
            .into(),
        )
    }

    /// The row at the outline's foot that says how much is left standing
    /// after the last run, once that is known and when anything is. It is
    /// pressed to bring the report to the front.
    fn left(&self) -> Option<Element<'_, Message>> {
        // A project with a run its setup does not reach is refused, and
        // why stands here in its place.
        if self.part()?.runs == 0 || self.unreached().is_some() {
            return None;
        }
        let palette = self.looking.palette;
        let left = self.checked()?.leftover.as_ref().filter(|l| l.cells > 0)?;
        let line = row![
            text(words::window::REST_MATERIAL)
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
            return no_project(self.looking.palette);
        }
        // While the file has a fault nothing more is measured, and what
        // was said of the part shown stays.
        let stale = self.stale(Kind::Report).is_some();
        let checked = if stale { self.found() } else { self.checked() };
        // What is said of each surface is said of the statements listed.
        let grouped = match self.project() {
            Some(project) => report::grouped(self.entries(), project, checked),
            None => report::Grouped::default(),
        };
        let report = report::view(
            checked,
            grouped,
            report::in_air(self.entries(), checked),
            &self.project.unsaid,
            self.looking.marked,
            !stale,
            self.looking.palette,
        );
        // A project with a run its setup does not reach is refused before
        // anything of it is planned or measured: the core's refusal
        // stands over what was said of the part before.
        let Some(refused) = self.unreached() else {
            return report;
        };
        let said = text(refused)
            .color(self.looking.palette.fault)
            .wrapping(Wrapping::WordOrGlyph);
        column![said, report].spacing(8).into()
    }

    /// Why the text the file holds is refused, when it is because a run
    /// of it is in a setup that does not reach what it is pointed at: the
    /// core's refusal, said of the run by what the outline calls it.
    pub(crate) fn unreached(&self) -> Option<String> {
        let watch::LoadError::Plan(fault) = self.project.fault.as_deref()? else {
            return None;
        };
        if !matches!(fault.why, bedev_project::Why::NotReached { .. }) {
            return None;
        }
        let run = self.entries().iter().find(|entry| {
            let placed = &entry.placed;
            placed.line == Line::Run && (placed.first..=placed.last).contains(&fault.line)
        });
        Some(match run {
            Some(run) => edit::named(fault, run),
            None => fault.to_string(),
        })
    }

    /// The slim telemetry strip along the window's bottom: active file work,
    /// saved confirmation, transient notices, and, unless they are hidden,
    /// frame rate and glass status. Nothing while those are hidden and
    /// there is nothing else to say.
    fn strip(&self) -> Option<Element<'_, Message>> {
        let palette = self.looking.palette;
        let mut strip = row![].spacing(14).align_y(Center);
        let mut says = false;
        if let Some(doing) = self
            .project
            .filing
            .as_ref()
            .filter(|doing| !doing.is_empty())
        {
            strip = strip.push(small(doing.clone()));
            says = true;
        }
        if !self.project.wrote.is_empty() {
            let name = |file: &PathBuf| {
                let name = file.file_name().unwrap_or(file.as_os_str());
                name.to_string_lossy().into_owned()
            };
            let names: Vec<String> = self.project.wrote.iter().map(name).collect();
            strip = strip.push(small(words::window::wrote(&report::listed(&names))));
            says = true;
        }
        if let Some(toast) = &self.looking.toast {
            strip = strip.push(small(toast.text.clone()).color(palette.quiet));
        }
        strip = strip.push(space::horizontal());
        if !self.looking.frames_hidden {
            // A window asleep draws no frames to count: it says so, in
            // room that stays as wide as what it says changes.
            let frames = match (self.frame.asleep, self.frame.counted) {
                (Some(step), _) => row![
                    small(words::window::ASLEEP),
                    small(words::window::snoring(step)).width(STATUS * 2.0),
                ]
                .spacing(5)
                .into(),
                (None, Some(second)) => {
                    Element::from(small(words::window::frames_a_second_the_longest_wait(
                        &second.frames,
                        &second.longest,
                    )))
                }
                (None, None) => small(words::window::COUNTING_FRAMES).into(),
            };
            strip = strip.push(frames);
            let glass = match &self.frame.glass {
                Some(Glass::NotHere) => None,
                Some(glass) => Some(glass.to_string()),
                None => Some(words::window::ASKING_FOR_THE_GLASS.to_string()),
            };
            strip = strip.push(glass.map(small));
        }
        (says || !self.looking.frames_hidden).then(|| {
            container(strip)
                .padding([4, 12])
                .width(Fill)
                .clip(true)
                .style(move |_| palette.status())
                .into()
        })
    }

    /// What stands under the timeline: why a file was not opened, how a
    /// STEP file is to be imported, and the strip, while it says how the
    /// frames come. A strip that does not, and has something else to say,
    /// is laid over the window's foot by [`Window::view`], so that nothing
    /// moves when it comes and goes.
    fn status(&self) -> Element<'_, Message> {
        let palette = self.looking.palette;
        // Why a file was not opened is said in full, over the strip.
        let unopened = self.project.unopened.as_ref();
        let said = unopened.map(|why| said(why.to_string(), palette));
        let free = self.project.filing.is_none();
        let importing = self.project.importing.as_ref();
        column![]
            .push(said)
            .push(importing.map(|importing| import::view(importing, free, palette)))
            .push(self.strip().filter(|_| !self.looking.frames_hidden))
            .spacing(GAP)
            .into()
    }

    /// The properties pane: what the chosen statement says, or in its
    /// place the statement being put in.
    fn properties(&self) -> Element<'_, Message> {
        if let Some(adding) = &self.project.adding {
            let around = adding::Around {
                entries: self.entries(),
                chosen: self.looking.chosen,
                kept: self.project.kept.as_deref(),
                project: self.project(),
            };
            return adding::view(adding, around, self.looking.palette);
        }
        if let Some(proposing) = self
            .project
            .proposing
            .as_ref()
            .filter(|_| self.part().is_some())
        {
            return self.proposal_view(proposing);
        }
        if self.part().is_some() && !self.looking.also.is_empty() {
            return properties::several(
                &self.every_chosen(),
                self.entries(),
                self.project(),
                self.looking.palette,
            );
        }
        match self.part() {
            Some(part) => properties::view(properties::Context {
                entries: self.entries(),
                project: self.project(),
                chosen: self.looking.chosen.zip(self.entry()),
                machine: part.machine.as_deref(),
                machine_err: part.program.as_ref().err(),
                retarget: self.mode.retarget(),
                editing: self.project.edits.editing.as_ref(),
                refused: self.project.edits.kept.as_ref(),
                checked: self.said_of(),
                turns: self.turns_of(),
                air: self.air_of(),
                marked: self.looking.marked,
                shelf: self.shelf_section(),
                palette: self.looking.palette,
            }),
            None => no_project(self.looking.palette),
        }
    }

    /// The look pane: how the window looks, to change.
    fn look(&self) -> Element<'_, Message> {
        look::view(
            &self.looking.look,
            self.looking.typing.as_ref(),
            self.looking.palette,
        )
    }

    /// The clouds behind the panes, if there are any.
    fn clouds(&self) -> Option<Element<'_, Message>> {
        if self.looking.look.backdrop == look::Backdrop::Solid
            || self.looking.look.clouds == Clouds::None
        {
            return None;
        }
        let drifted = if self.looking.look.drifting {
            self.frame
                .last
                .duration_since(self.frame.opened)
                .as_secs_f32()
        } else {
            0.0
        };
        let sky = clouds::Sky {
            clouds: self.looking.look.clouds,
            seconds: drifted,
            colours: self.looking.palette.clouds.map(palette::floats),
            most: if self.looking.look.theme().dark {
                0.26
            } else {
                0.30
            },
        };
        Some(shader(sky).width(Fill).height(Fill).into())
    }

    fn view(&self) -> Element<'_, Message> {
        let palette = self.looking.palette;
        let grid = pane_grid(&self.looking.panes, |pane, tabs, _| self.pane(pane, tabs))
            .spacing(GAP)
            .min_size(SMALLEST)
            .on_click(Message::Pressed)
            .on_drag(Message::Dragged)
            .on_resize(6.0, Message::Resized)
            .style(move |_| palette.grid());
        let over: Element<'_, Message> = if self.frame.custom_chrome {
            let under = column![grid].push(self.timeline()).push(self.status());
            let body = container(under.spacing(GAP)).padding(GAP);
            column![self.topbar(), body].into()
        } else {
            let all = column![self.topbar(), grid]
                .push(self.timeline())
                .push(self.status());
            container(all.spacing(GAP)).padding(GAP).into()
        };
        // With how the frames come hidden, what else the strip says lies
        // over the window's foot and takes no room.
        let laid = self
            .strip()
            .filter(|_| self.looking.frames_hidden)
            .map(|strip| {
                container(strip)
                    .padding(GAP)
                    .width(Fill)
                    .height(Fill)
                    .align_y(iced::Bottom)
            });
        let over: Element<'_, Message> = match laid {
            Some(laid) => stack![over, laid].into(),
            None => over,
        };
        let over: Element<'_, Message> = match self.menu_overlay() {
            Some(menu) => stack![over, menu].into(),
            None => over,
        };
        let over: Element<'_, Message> = if self.looking.shortcuts_open {
            stack![over, shortcuts::overlay(self.looking.palette)].into()
        } else {
            over
        };
        match self.clouds() {
            Some(clouds) => stack![clouds, over].into(),
            None => over,
        }
    }
}

/// The name the scrolling contents of a pane go by, for a pane of a kind
/// whose contents are scrolled to.
fn scrolled(kind: Kind) -> Id {
    Id::new(kind.token())
}

/// What a new frame waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// The display: one frame to each refresh of it.
    Display,
    /// Nothing: frames come as fast as they can be drawn.
    Free,
}

/// How large the window first stands, in the units its widgets are laid
/// out in.
const SIZE: (f32, f32) = (1100.0, 720.0);

/// Opens the window and returns when it is closed. With a project's file
/// the window shows its outline, stock and paths, the last run's first, and
/// follows saves to that file; with none it shows two solids turning.
///
/// The window looks as it is remembered to and its panes stand where they
/// were left, unless `fresh`, when it opens as it first did, and what is
/// remembered is neither read nor written.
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
    let (mut remembered, saver) = remembered::open(remembered::place(), fresh);
    // A project opened with the window is one of the last opened.
    if let Some(source) = &source {
        remembered::noted(
            &mut remembered.recent,
            &mut remembered.last_opened,
            source.path().to_path_buf(),
            remembered::now(),
        );
        if let Some(saver) = &saver {
            saver.send(remembered::write(&remembered));
        }
    }
    host::run(pace, show, source, remembered, saver, sidecar.to_path_buf()).map_err(ViewError::Host)
}

#[cfg(test)]
mod tests;
