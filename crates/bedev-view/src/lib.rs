//! The window. Holds no state of its own. Nothing in the core may depend on it.

mod glass;
mod host;
mod outline;
mod palette;
mod panes;
mod part;
mod scene;
mod solid;
mod viewport;
mod watch;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bedev_project::{Line, PlanError, ProjectError};
use bedev_stock::StockError;
use bedev_verify::VerifyError;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, pane_grid, row, shader, space, text};
use iced::{Element, Fill};

use palette::Palette;
use panes::Kind;
use part::Part;
use scene::Shapes;
use watch::{LoadError, Source};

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
    /// Where each pane stands.
    panes: pane_grid::State<Kind>,
    palette: Palette,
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
}

#[derive(Debug, Clone)]
enum Message {
    Frame(Instant),
    Glass(Glass),
    /// Choose this statement of the outline.
    Choose(usize),
    /// A pane was picked up, or put down somewhere.
    Dragged(pane_grid::DragEvent),
    /// A divider between panes was moved.
    Resized(pane_grid::ResizeEvent),
    /// The file changed and planned cleanly.
    Reloaded(Arc<Part>),
    /// The file changed and could not be read or planned.
    Fault(Arc<LoadError>),
}

impl Window {
    /// A window on `show`. A project opens with its last run chosen, and
    /// so with the stock as every run has left it.
    fn new(show: Show) -> Self {
        let now = Instant::now();
        let (stage, chosen) = match &show {
            Show::Solids(_) => (0, None),
            Show::Part(part) => {
                let last = part.stages.len().saturating_sub(1);
                let run = |e: &outline::Entry| e.placed.line == Line::Run && e.stage == Some(last);
                (last, part.outline.iter().position(run))
            }
        };
        Self {
            show,
            stage,
            chosen,
            panes: panes::first(),
            palette: Palette::default(),
            fault: None,
            opened: now,
            last: now,
            began: now,
            counting: Second::default(),
            counted: None,
            glass: None,
        }
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Choose(statement) => {
                let Show::Part(part) = &self.show else {
                    return;
                };
                let Some(entry) = part.outline.get(statement) else {
                    return;
                };
                self.chosen = Some(statement);
                if let Some(stage) = entry.stage {
                    self.stage = stage;
                }
            }
            Message::Dragged(pane_grid::DragEvent::Dropped { pane, target }) => {
                self.panes.drop(pane, target);
            }
            Message::Dragged(_) => {}
            Message::Resized(pane_grid::ResizeEvent { split, ratio }) => {
                self.panes.resize(split, ratio);
            }
            Message::Reloaded(part) => {
                println!("reloaded: {}", part.name);
                self.fault = None;
                if let Show::Part(shown) = &mut self.show {
                    self.chosen = self
                        .chosen
                        .and_then(|chosen| outline::again(&shown.outline, chosen, &part.outline));
                    self.stage = self.stage.min(part.stages.len().saturating_sub(1));
                    *shown = part;
                }
            }
            Message::Fault(fault) => {
                println!("fault: {fault}");
                self.fault = Some(fault);
            }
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

    /// The outline pane: the project's file and statements, then any fault
    /// in the file, then how the window itself is doing.
    fn outline(&self) -> Element<'_, Message> {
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
        let mut lines = column![].spacing(6);
        match &self.show {
            Show::Part(part) => {
                lines = lines
                    .push(text(part.name.as_str()).wrapping(Wrapping::WordOrGlyph))
                    .push(outline::view(&part.outline, self.chosen, self.palette));
            }
            Show::Solids(_) => lines = lines.push(space::vertical()),
        }
        if let Some(fault) = &self.fault {
            lines = lines.push(
                text(fault.to_string())
                    .color(self.palette.fault)
                    .wrapping(Wrapping::WordOrGlyph),
            );
        }
        lines
            .push(text(frames).size(STATUS))
            .push(text(glass).size(STATUS))
            .into()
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
                palette: self.palette,
            })
            .width(Fill)
            .height(Fill)
            .into(),
        }
    }

    /// One pane of a kind: its word at the top, which it is dragged by,
    /// and its contents under it.
    fn pane(&self, kind: Kind) -> pane_grid::Content<'_, Message> {
        let palette = self.palette;
        let mut title = row![text(kind.word()).wrapping(Wrapping::None)].spacing(12);
        let (body, on_glass) = match kind {
            Kind::Outline => (self.outline(), true),
            Kind::View => {
                // The view says which stage it shows, since the statement
                // chosen in the outline need not be the one that set it.
                if let Show::Part(part) = &self.show {
                    if let Some(stage) = part.stages.get(self.stage) {
                        title = title.push(text(stage.label.as_str()).wrapping(Wrapping::None));
                    }
                }
                (self.view_3d(), false)
            }
        };
        let bar = pane_grid::TitleBar::new(title).padding([8, 14]);
        if on_glass {
            pane_grid::Content::new(container(body).padding(iced::Padding {
                top: 0.0,
                right: 14.0,
                bottom: 14.0,
                left: 14.0,
            }))
            .title_bar(bar)
            .style(move |_| palette.glass())
        } else {
            // Nothing stands between the 3D view and the glass but its
            // top, which is what the pane is dragged by.
            pane_grid::Content::new(body).title_bar(bar.style(move |_| palette.glass()))
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let palette = self.palette;
        let grid = pane_grid(&self.panes, |_, kind, _| self.pane(*kind))
            .spacing(GAP)
            .min_size(SMALLEST)
            .on_drag(Message::Dragged)
            .on_resize(GAP, Message::Resized)
            .style(move |_| palette.grid());
        container(grid).padding(GAP).into()
    }
}

/// The size of the lines that say how the window itself is doing.
const STATUS: f32 = 12.0;

/// The width of the gap between two panes, and round them all.
const GAP: f32 = 10.0;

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
pub fn run(pace: Pace, project: Option<&Path>) -> Result<(), ViewError> {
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
    host::run(pace, show, source).map_err(ViewError::Host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_math::P3;
    use bedev_project::{Fault, Placed, ProjectError};
    use bedev_verify::Finding;
    use outline::Entry;
    use part::Stage;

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
    /// blank and for each run.
    fn fake_part(name: &str, runs: usize) -> Arc<Part> {
        let mut outline = vec![
            entry(Line::Stock, None, Some(0)),
            entry(Line::Tool, Some("T1"), None),
        ];
        outline.extend((0..runs).map(|run| entry(Line::Run, None, Some(run + 1))));
        Arc::new(Part {
            name: name.to_string(),
            shapes: Arc::new(Shapes(Vec::new())),
            stages: (0..=runs)
                .map(|i| Stage {
                    label: format!("stage {i}"),
                    drawn: Vec::new(),
                })
                .collect(),
            outline,
            centre: [0.0; 3],
            reach: 1.0,
        })
    }

    fn shown(window: &Window) -> &Arc<Part> {
        match &window.show {
            Show::Part(part) => part,
            Show::Solids(_) => panic!("the window shows no part"),
        }
    }

    #[test]
    fn a_project_opens_on_its_last_run() {
        let window = Window::new(Show::Part(fake_part("a.part", 2)));
        assert_eq!((window.stage, window.chosen), (2, Some(3)));

        let none = Window::new(Show::Part(fake_part("a.part", 0)));
        assert_eq!((none.stage, none.chosen), (0, None));
    }

    #[test]
    fn choosing_a_run_shows_its_stage_and_the_stock_shows_the_blank() {
        let mut window = Window::new(Show::Part(fake_part("a.part", 2)));

        window.update(Message::Choose(2));
        assert_eq!((window.stage, window.chosen), (1, Some(2)));

        window.update(Message::Choose(0));
        assert_eq!((window.stage, window.chosen), (0, Some(0)));

        window.update(Message::Choose(3));
        assert_eq!((window.stage, window.chosen), (2, Some(3)));
    }

    #[test]
    fn choosing_anything_else_leaves_the_stage() {
        let mut window = Window::new(Show::Part(fake_part("a.part", 2)));
        window.update(Message::Choose(2));

        window.update(Message::Choose(1));
        assert_eq!((window.stage, window.chosen), (1, Some(1)));

        // A statement the outline does not hold is not chosen.
        window.update(Message::Choose(9));
        assert_eq!((window.stage, window.chosen), (1, Some(1)));
    }

    #[test]
    fn with_no_project_nothing_is_chosen() {
        let mut window = Window::new(Show::Solids(Arc::new(Shapes(Vec::new()))));
        window.update(Message::Choose(0));
        assert_eq!((window.stage, window.chosen), (0, None));
    }

    #[test]
    fn reload_keeps_stage_clamps_when_fewer_and_clears_fault() {
        let initial = fake_part("a.part", 2);
        let mut window = Window::new(Show::Part(initial.clone()));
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
        let mut window = Window::new(Show::Part(fake_part("a.part", 2)));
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

    const TEXT: &str = "units mm
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0,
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
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb,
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
