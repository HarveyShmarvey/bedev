//! The window. Holds no state of its own. Nothing in the core may depend on it.

mod glass;
mod solid;
mod viewport;

use std::time::{Duration, Instant};

use iced::widget::{column, container, shader, stack, text};
use iced::{window, Color, Element, Fill, Subscription, Task};

pub use glass::Glass;

/// Why the window could not be opened or kept open.
#[derive(Debug)]
pub struct ViewError(iced::Error);

impl std::fmt::Display for ViewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the window could not run: {}", self.0)
    }
}

impl std::error::Error for ViewError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// How the frames of one second came.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Second {
    frames: u32,
    /// The longest wait between two frames, in milliseconds.
    longest: f32,
}

struct Window {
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
}

impl Window {
    fn open() -> (Self, Task<Message>) {
        let now = Instant::now();
        let window = Self {
            opened: now,
            last: now,
            began: now,
            counting: Second::default(),
            counted: None,
            glass: None,
        };
        let glass = window::latest()
            .and_then(|id| window::run(id, glass::behind))
            .map(Message::Glass);
        (window, glass)
    }

    fn update(&mut self, message: Message) {
        match message {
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
        let pane = container(column![text(frames), text(glass)].spacing(6))
            .padding(14)
            .style(|_| container::Style {
                background: Some(Color::from_rgba(0.10, 0.11, 0.14, 0.55).into()),
                border: iced::border::rounded(10)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.18))
                    .width(1),
                ..container::Style::default()
            });
        stack![
            shader(viewport::Turning { seconds: turned })
                .width(Fill)
                .height(Fill),
            container(pane).padding(18),
        ]
        .into()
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

/// Opens the window and returns when it is closed.
pub fn run(pace: Pace) -> Result<(), ViewError> {
    iced::application(Window::open, Window::update, Window::view)
        .title("bedev")
        .subscription(Window::subscription)
        .transparent(true)
        .style(|_, _| iced::theme::Style {
            background_color: Color::from_rgba(0.04, 0.05, 0.07, 0.35),
            text_color: Color::WHITE,
        })
        .window_size((1100.0, 720.0))
        .settings(iced::Settings {
            vsync: pace == Pace::Display,
            ..iced::Settings::default()
        })
        .run()
        .map_err(ViewError)
}
