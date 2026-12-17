//! The window. Holds no state of its own. Nothing in the core may depend on it.

mod glass;
mod host;
mod part;
mod scene;
mod solid;
mod viewport;
mod watch;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bedev_project::{PlanError, ProjectError};
use bedev_stock::StockError;
use iced::widget::{button, column, container, shader, stack, text};
use iced::{Color, Element, Fill};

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

/// What the 3D view shows.
#[derive(Clone)]
enum Show {
    /// No project: the solid, turning.
    Solids(Arc<Shapes>),
    /// A project, and which of its stages.
    Part(Arc<Part>, usize),
}

/// The colour of a file fault shown in the pane.
const FAULT: Color = Color::from_rgb(1.0, 0.55, 0.50);

struct Window {
    show: Show,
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
    /// Show this stage of the part.
    Stage(usize),
    /// The file changed and planned cleanly.
    Reloaded(Arc<Part>),
    /// The file changed and could not be read or planned.
    Fault(Arc<LoadError>),
}

impl Window {
    fn new(show: Show) -> Self {
        let now = Instant::now();
        Self {
            show,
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
            Message::Stage(stage) => {
                if let Show::Part(_, shown) = &mut self.show {
                    *shown = stage;
                }
            }
            Message::Reloaded(part) => {
                println!("reloaded: {}", part.name);
                self.fault = None;
                if let Show::Part(shown_part, shown) = &mut self.show {
                    *shown = (*shown).min(part.stages.len().saturating_sub(1));
                    *shown_part = part;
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
        if let Some(fault) = &self.fault {
            lines = lines.push(container(text(fault.to_string()).color(FAULT)).max_width(360));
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
}

/// What a new frame waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// The display: one frame to each refresh of it.
    Display,
    /// Nothing: frames come as fast as they can be drawn.
    Free,
}

/// The colours the window is drawn in: what is behind everything, and text.
const STYLE: iced::theme::Style = iced::theme::Style {
    background_color: Color::from_rgba(0.04, 0.05, 0.07, 0.35),
    text_color: Color::WHITE,
};

const SIZE: (f32, f32) = (1100.0, 720.0);

/// Opens the window and returns when it is closed. With a project's file
/// the window shows its stock and paths, the last run's first, and follows
/// saves to that file; with none it shows two solids turning.
pub fn run(pace: Pace, project: Option<&Path>) -> Result<(), ViewError> {
    let (show, source) = match project {
        Some(path) => {
            let source = Source::open(path)?;
            let part = source.part();
            let last = part.stages.len().saturating_sub(1);
            (Show::Part(part, last), Some(source))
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
    use bedev_project::{Fault, ProjectError};
    use part::Stage;

    fn fake_part(name: &str, stages: usize) -> Arc<Part> {
        Arc::new(Part {
            name: name.to_string(),
            shapes: Arc::new(Shapes(Vec::new())),
            stages: (0..stages)
                .map(|i| Stage {
                    label: format!("stage {i}"),
                    drawn: Vec::new(),
                })
                .collect(),
            centre: [0.0; 3],
            reach: 1.0,
        })
    }

    #[test]
    fn reload_keeps_stage_clamps_when_fewer_and_clears_fault() {
        let initial = fake_part("a.part", 3);
        let mut window = Window::new(Show::Part(initial.clone(), 1));

        // A fault records the message and leaves the shown part untouched.
        let err = Arc::new(LoadError::Project(ProjectError {
            line: 7,
            fault: Fault::Missing("lift"),
        }));
        window.update(Message::Fault(err));
        assert!(window.fault.is_some());
        assert!(matches!(&window.show, Show::Part(p, 1) if Arc::ptr_eq(p, &initial)));

        // Reloading with the same stage count keeps stage 1 and clears the fault.
        let same = fake_part("a.part", 3);
        window.update(Message::Reloaded(same.clone()));
        assert!(window.fault.is_none());
        assert!(matches!(&window.show, Show::Part(p, 1) if Arc::ptr_eq(p, &same)));

        // Moving to stage 2 then reloading with only 2 stages clamps to stage 1.
        window.update(Message::Stage(2));
        let shorter = fake_part("a.part", 2);
        window.update(Message::Reloaded(shorter.clone()));
        assert!(matches!(&window.show, Show::Part(p, 1) if Arc::ptr_eq(p, &shorter)));
    }
}
