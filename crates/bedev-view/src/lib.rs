//! The window. Holds no state of its own. Nothing in the core may depend on it.

mod glass;
mod host;
mod part;
mod scene;
mod solid;
mod viewport;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bedev_project::{PlanError, Project, ProjectError};
use bedev_stock::StockError;
use iced::widget::{button, column, container, shader, stack, text};
use iced::{window, Color, Element, Fill, Subscription, Task};

use part::Part;
use scene::Shapes;

pub use glass::Glass;
pub use host::HostError;

/// Why the window could not be opened or kept open.
#[derive(Debug)]
pub enum ViewError {
    /// Iced's own event loop failed.
    Iced(iced::Error),
    /// This crate's event loop failed.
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
            ViewError::Iced(e) => write!(f, "the window could not run: {e}"),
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

/// What the 3D view shows.
#[derive(Clone)]
enum Show {
    /// No project: the solid, turning.
    Solids(Arc<Shapes>),
    /// A project, and which of its stages.
    Part(Arc<Part>, usize),
}

/// Reads a project's file and plans its runs.
fn open(path: &Path) -> Result<Part, ViewError> {
    let at = || path.to_path_buf();
    let text = std::fs::read_to_string(path).map_err(|e| ViewError::File(at(), e))?;
    let project = Project::read(&text).map_err(|e| ViewError::Project(at(), e))?;
    let blank = project.stock().map_err(|e| ViewError::Stock(at(), e))?;
    let planned = project.plan().map_err(|e| ViewError::Plan(at(), e))?;
    let name = path.display().to_string();
    Ok(Part::of(name, &project, &blank, &planned))
}

struct Window {
    show: Show,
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
    /// Show this stage of the part.
    Stage(usize),
}

impl Window {
    fn new(show: Show) -> Self {
        let now = Instant::now();
        Self {
            show,
            opened: now,
            last: now,
            began: now,
            counting: Second::default(),
            counted: None,
            glass: None,
        }
    }

    fn open(show: Show) -> (Self, Task<Message>) {
        let window = Self::new(show);
        let glass = window::latest()
            .and_then(|id| window::run(id, glass::behind))
            .map(Message::Glass);
        (window, glass)
    }

    fn update(&mut self, message: Message) {
        match message {
            Message::Stage(stage) => {
                if let Show::Part(_, shown) = &mut self.show {
                    *shown = stage;
                }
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

    fn view(&self) -> Element<'_, Message> {
        let turned = self.last.duration_since(self.opened).as_secs_f32();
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
        if let Show::Part(part, shown) = &self.show {
            lines = lines.push(text(part.name.as_str()));
            for (stage, each) in part.stages.iter().enumerate() {
                let chosen = stage == *shown;
                lines = lines.push(
                    button(text(each.label.as_str()))
                        .on_press(Message::Stage(stage))
                        .padding([4, 10])
                        .style(move |_, status| {
                            let lit = match (chosen, status) {
                                (true, _) => 0.30,
                                (false, button::Status::Hovered) => 0.16,
                                (false, _) => 0.06,
                            };
                            button::Style {
                                background: Some(Color::from_rgba(1.0, 1.0, 1.0, lit).into()),
                                text_color: Color::WHITE,
                                border: iced::border::rounded(6),
                                ..button::Style::default()
                            }
                        }),
                );
            }
        }
        let pane = container(lines.push(text(frames)).push(text(glass)))
            .padding(14)
            .style(|_| container::Style {
                background: Some(Color::from_rgba(0.10, 0.11, 0.14, 0.55).into()),
                border: iced::border::rounded(10)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.18))
                    .width(1),
                ..container::Style::default()
            });
        let view: Element<'_, Message> = match &self.show {
            Show::Solids(shapes) => shader(viewport::Turning {
                shapes: shapes.clone(),
                seconds: turned,
            })
            .width(Fill)
            .height(Fill)
            .into(),
            Show::Part(part, stage) => shader(part::Showing {
                part,
                stage: *stage,
            })
            .width(Fill)
            .height(Fill)
            .into(),
        };
        stack![view, container(pane).padding(18)].into()
    }

    fn subscription(&self) -> Subscription<Message> {
        window::frames().map(Message::Frame)
    }
}

/// What a new frame waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// The display: one frame to each refresh of it.
    Display,
    /// Nothing: frames come as fast as they can be drawn.
    Free,
}

/// Whose event loop runs the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loop {
    /// Iced's, which makes the window and its surface as Iced chooses.
    Iced,
    /// This crate's, which makes both itself and hands Iced the frames.
    Own,
}

/// The colours the window is drawn in: what is behind everything, and text.
const STYLE: iced::theme::Style = iced::theme::Style {
    background_color: Color::from_rgba(0.04, 0.05, 0.07, 0.35),
    text_color: Color::WHITE,
};

const SIZE: (f32, f32) = (1100.0, 720.0);

/// Opens the window and returns when it is closed. With a project's file
/// the window shows its stock and paths, the last run's first; with none it
/// shows two solids turning.
pub fn run(pace: Pace, by: Loop, project: Option<&Path>) -> Result<(), ViewError> {
    let show = match project {
        Some(path) => {
            let part = open(path)?;
            let last = part.stages.len() - 1;
            Show::Part(Arc::new(part), last)
        }
        None => Show::Solids(Arc::new(Shapes(vec![solid::shape()]))),
    };
    if by == Loop::Own {
        return host::run(pace, show).map_err(ViewError::Host);
    }
    iced::application(
        move || Window::open(show.clone()),
        Window::update,
        Window::view,
    )
    .title("bedev")
    .subscription(Window::subscription)
    .transparent(true)
    .style(|_, _| STYLE)
    .window_size(SIZE)
    .settings(iced::Settings {
        vsync: pace == Pace::Display,
        ..iced::Settings::default()
    })
    .run()
    .map_err(ViewError::Iced)
}
