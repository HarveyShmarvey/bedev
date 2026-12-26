//! This crate's own event loop: it makes the window and the surface itself,
//! and hands Iced each frame to lay the widgets out and draw them.

use std::sync::Arc;
use std::time::Instant;

use iced::advanced::renderer::Style;
use iced::mouse::Cursor;
use iced::{keyboard, wgpu, Event, Font, Pixels, Size, Theme};
use iced_wgpu::graphics::{Shell, Viewport};
use iced_wgpu::{Engine, Renderer};
use iced_winit::conversion;
use iced_winit::runtime::user_interface::{self, UserInterface};
use iced_winit::winit;
use iced_winit::Clipboard;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window as Shown, WindowId};

use crate::chrome;
use crate::edit::Typing;
use crate::file::{self, Dialogs, Files};
use crate::jobs::{Answer, Hand, Runner};
use crate::kit::WORDS;
use crate::library;
use crate::remembered::{Bounds, Remembered, Saver};
use crate::timing::{Part, Timing};
use crate::watch::{Faulted, Source, Update, Watching};
use crate::{glass, Message, Pace, Show, Window, SIZE};

/// How many bytes of the graphics card's memory are taken at a time.
const BLOCK: u64 = 64 << 20;

/// Why this crate's event loop could not run the window.
#[derive(Debug)]
pub enum HostError {
    /// The system gave no event loop, or the loop failed.
    Loop(winit::error::EventLoopError),
    /// The system refused to make the window.
    Window(winit::error::OsError),
    /// The window gave nothing to draw on.
    Surface(wgpu::CreateSurfaceError),
    /// No graphics adapter can draw on the window.
    Adapter(wgpu::RequestAdapterError),
    /// The adapter refused to be used.
    Device(wgpu::RequestDeviceError),
    /// The adapter offers the window no format to draw in.
    Format,
    /// The window's surface was lost and could not be made again.
    Frame(wgpu::SurfaceError),
}

impl std::fmt::Display for HostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HostError::Loop(e) => write!(f, "the event loop failed: {e}"),
            HostError::Window(e) => write!(f, "the system made no window: {e}"),
            HostError::Surface(e) => write!(f, "the window gave no surface: {e}"),
            HostError::Adapter(e) => write!(f, "no graphics adapter for the window: {e}"),
            HostError::Device(e) => write!(f, "the graphics adapter refused: {e}"),
            HostError::Format => write!(f, "the graphics adapter offers the window no format"),
            HostError::Frame(e) => write!(f, "the window's surface gave no frame: {e}"),
        }
    }
}

impl std::error::Error for HostError {}

/// The window once it stands, with everything that draws on it.
struct Standing {
    shown: Arc<Shown>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    drawn: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    clipboard: Clipboard,
    cache: user_interface::Cache,
    /// What has happened to the window since the last frame.
    events: Vec<Event>,
    cursor: Cursor,
    /// What the cursor last looked like, as the widgets asked.
    pointer: iced::mouse::Interaction,
    modifiers: ModifiersState,
    /// Last native titlebar theme state synced via [`glass::chrome`].
    chrome: (bool, [u8; 3]),
    /// Hit-test zones shared with the Win32 custom-chrome subclass.
    zones: Arc<chrome::HitZones>,
    /// True once the room the glyphs are drawn from has been made large.
    grown: bool,
    window: Window,
    /// How the window stood before it last began to move or change its
    /// size, and when it last did either: what a window that is then
    /// found maximized goes back to.
    steady: (Bounds, Instant),
    /// Where the time of the frames goes, while the environment asks.
    timing: Option<Timing>,
    /// True while no frame is on its way: the last one drawn showed
    /// everything, and nothing has happened since.
    resting: bool,
    /// The time a widget asked for a frame at, while the window rests
    /// until then.
    due: Option<Instant>,
    /// True when the frame asked for is to show a window at rest asleep,
    /// and nothing that happened to it.
    dozing: bool,
}

/// When the frame after one is to come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// At once: what is shown has changed, or changes with time.
    Now,
    /// At a time a widget asked for, if nothing happens before.
    At(Instant),
    /// When something happens.
    Wait,
}

/// How long a window is still moving or changing its size after it last did
/// either. On its way to being maximized a window is, for a moment, as
/// large as the screen and not yet maximized.
const SETTLES: std::time::Duration = std::time::Duration::from_millis(500);

/// The size, in physical pixels, of the letter that makes the room the
/// glyphs are drawn from large. A capital I this size is taller than half of
/// 1024 pixels and shorter than all of them, and narrow, so it is quickly
/// drawn and the room grows to 1024 pixels square.
const GROWING_LETTER: f32 = 900.0;

/// The room the glyphs of all text are drawn from starts small, and grows
/// by doubling when a glyph does not fit. Each time it grows it draws again
/// every glyph it holds, which takes many frames' time once a project's text
/// is shown. One large letter, drawn unseen in the first frame, before the
/// window is shown, makes it grow while it holds little. The letter is
/// given up as soon as its room is wanted for glyphs that are shown.
fn grow_glyph_room(renderer: &mut Renderer, scale: f32) {
    use iced::advanced::text::{self, Renderer as _};
    let size = GROWING_LETTER / scale;
    renderer.fill_text(
        text::Text {
            content: "I".to_string(),
            bounds: Size::new(f32::INFINITY, size),
            size: Pixels(size),
            line_height: text::LineHeight::Absolute(Pixels(size)),
            font: Font::default(),
            align_x: text::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Basic,
            wrapping: text::Wrapping::None,
        },
        iced::Point::ORIGIN,
        iced::Color::TRANSPARENT,
        iced::Rectangle::new(iced::Point::ORIGIN, Size::new(1.0, 1.0)),
    );
}

fn chrome_key(window: &Window) -> (bool, [u8; 3]) {
    let c = window.looking.palette.pane;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        window.looking.look.theme().dark,
        [byte(c.r), byte(c.g), byte(c.b)],
    )
}

/// What a job gave wakes the event loop.
impl Hand for EventLoopProxy<Update> {
    fn hand(&self, answer: Answer) -> bool {
        self.send_event(Update::Answer(answer)).is_ok()
    }
}

struct Host {
    pace: Pace,
    show: Show,
    standing: Option<Standing>,
    failed: Option<HostError>,
    /// What wakes the event loop from another thread.
    proxy: EventLoopProxy<Update>,
    /// What does the window's work off this thread.
    runner: Runner<EventLoopProxy<Update>>,
    /// The project's file, when a project is shown.
    path: Option<std::path::PathBuf>,
    /// The watch on the file of the project shown.
    watching: Watching,
    /// How many projects were opened before the one shown.
    count: usize,
    /// The fault of the project shown, until there is a window to say it.
    faulted: Option<Faulted>,
    /// How the window is remembered to look, until it stands.
    remembered: Remembered,
    /// What writes the file the window remembers in, when there is one.
    saver: Option<Saver>,
    /// What reads the library's file, when the system names a place for
    /// it.
    _library: Option<library::Watch>,
    /// What the library keeps, until there is a window to say it.
    kept: Option<Arc<library::Kept>>,
}

/// The graphics the window is drawn with. On Windows this is the one that
/// can present a see-through picture to a window with no surface of the
/// system's own under it.
fn instance() -> wgpu::Instance {
    let mut asked = wgpu::InstanceDescriptor::default();
    if cfg!(windows) {
        asked.backends = wgpu::Backends::DX12;
        asked.backend_options.dx12.presentation_system =
            wgpu::wgt::Dx12SwapchainKind::DxgiFromVisual;
    }
    wgpu::Instance::new(&asked)
}

fn stand(
    event_loop: &ActiveEventLoop,
    pace: Pace,
    show: Show,
    remembered: Remembered,
) -> Result<Standing, HostError> {
    // The window stands as large as it is remembered to, and where it
    // was if it would be seen there.
    let bounds = remembered.bounds;
    let size = bounds
        .size
        .map_or(SIZE, |[wide, high]| (wide as f32, high as f32));
    let mut attributes = Shown::default_attributes()
        .with_title("bedev")
        .with_inner_size(winit::dpi::LogicalSize::new(size.0, size.1))
        .with_min_inner_size(winit::dpi::LogicalSize::new(360.0, 260.0))
        .with_transparent(true)
        .with_visible(false);
    let screens: Vec<([i32; 2], [u32; 2], f64)> = event_loop
        .available_monitors()
        .map(|screen| {
            let (at, size) = (screen.position(), screen.size());
            (
                [at.x, at.y],
                [size.width, size.height],
                screen.scale_factor(),
            )
        })
        .collect();
    // How many pixels it is across is known once it is made: the least it
    // may be on any screen is asked to be seen.
    let least = screens.iter().map(|screen| screen.2).fold(1.0, f64::min);
    let across = [
        (f64::from(size.0) * least) as u32,
        (f64::from(size.1) * least) as u32,
    ];
    let screens: Vec<_> = screens.iter().map(|screen| (screen.0, screen.1)).collect();
    if let Some([x, y]) = bounds.seen(across, &screens) {
        attributes = attributes.with_position(winit::dpi::PhysicalPosition::new(x, y));
    }
    #[cfg(windows)]
    let attributes = {
        use winit::platform::windows::WindowAttributesExtWindows;
        attributes.with_no_redirection_bitmap(true)
    };
    let shown = Arc::new(
        event_loop
            .create_window(attributes)
            .map_err(HostError::Window)?,
    );
    let zones = Arc::new(chrome::HitZones::default());
    // The pointer over the maximize button is the system's to say, and
    // the button is drawn lit in the frame asked for here.
    let lit = Arc::downgrade(&shown);
    zones.on_hover(move || {
        if let Some(shown) = lit.upgrade() {
            shown.request_redraw();
        }
    });
    let custom_chrome = chrome::install(&*shown, zones.clone());
    // A window whose top bar is its own is as large inside as the system
    // made it outside, so larger than was asked by the system's edges: it
    // is asked to be that much smaller, to stand as large as it did. It is
    // maximized only then, so that it goes back to that size.
    if let Some([wide, high]) = bounds.size {
        let asked = winit::dpi::LogicalSize::new(f64::from(wide), f64::from(high));
        let asked: winit::dpi::PhysicalSize<u32> = asked.to_physical(shown.scale_factor());
        let has = shown.inner_size();
        let less = |asked: u32, has: u32| (2 * asked).saturating_sub(has).max(1);
        if has != asked {
            let fitted = winit::dpi::PhysicalSize::new(
                less(asked.width, has.width),
                less(asked.height, has.height),
            );
            let _ = shown.request_inner_size(fitted);
        }
    }
    if bounds.maximized {
        shown.set_maximized(true);
    }

    let instance = instance();
    let surface = instance
        .create_surface(shown.clone())
        .map_err(HostError::Surface)?;
    use iced::futures::executor::block_on;
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .map_err(HostError::Adapter)?;
    // Taking a large block of memory holds up the frame that takes it, and
    // so does taking many small ones.
    let asked = wgpu::DeviceDescriptor {
        memory_hints: wgpu::MemoryHints::Manual {
            suballocated_device_memory_block_size: BLOCK..BLOCK,
        },
        ..wgpu::DeviceDescriptor::default()
    };
    let (device, queue) = block_on(adapter.request_device(&asked)).map_err(HostError::Device)?;

    let offered = surface.get_capabilities(&adapter);
    let format = offered
        .formats
        .iter()
        .copied()
        .find(wgpu::TextureFormat::is_srgb)
        .or(offered.formats.first().copied())
        .ok_or(HostError::Format)?;
    // The colours handed to the surface are already multiplied by their
    // cover, so that is the only see-through mode that shows them right.
    let alpha_mode = if offered
        .alpha_modes
        .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
    {
        wgpu::CompositeAlphaMode::PreMultiplied
    } else {
        wgpu::CompositeAlphaMode::Auto
    };
    let size = shown.inner_size();
    let drawn = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: match pace {
            Pace::Display => wgpu::PresentMode::AutoVsync,
            Pace::Free => wgpu::PresentMode::AutoNoVsync,
        },
        desired_maximum_frame_latency: 2,
        alpha_mode,
        view_formats: vec![],
    };
    surface.configure(&device, &drawn);
    crate::printed::print(format!(
        "surface: {:?}, {format:?}, {alpha_mode:?}",
        adapter.get_info().backend
    ));

    let engine = Engine::new(
        &adapter,
        device.clone(),
        queue,
        format,
        None,
        Shell::headless(),
    );
    let mut window = Window::new(show, remembered);
    window.set_custom_chrome(custom_chrome);
    window.set_maximized(shown.is_maximized());
    window.update(Message::Glass(glass::behind(&*shown)));
    let chrome = chrome_key(&window);
    glass::chrome(&*shown, chrome.0, window.looking.palette.pane);
    shown.set_title(&window.title());
    let mut standing = Standing {
        clipboard: Clipboard::connect(shown.clone()),
        shown,
        surface,
        device,
        drawn,
        renderer: Renderer::new(engine, Font::default(), Pixels(WORDS)),
        cache: user_interface::Cache::new(),
        events: Vec::new(),
        cursor: Cursor::Unavailable,
        pointer: iced::mouse::Interaction::default(),
        modifiers: ModifiersState::empty(),
        chrome,
        zones,
        grown: false,
        steady: (window.bounds(), Instant::now()),
        window,
        timing: Timing::asked(),
        resting: false,
        due: None,
        dozing: false,
    };
    // A grid of panes keeps what its panes hold only from the second time
    // it is built. The widgets are built once here, so that what the first
    // frame does to them, such as scrolling a text, stays done.
    let built = UserInterface::build(
        standing.window.view(),
        standing.viewport().logical_size(),
        user_interface::Cache::new(),
        &mut standing.renderer,
    );
    standing.cache = built.into_cache();
    Ok(standing)
}

impl Standing {
    fn scale(&self) -> f32 {
        self.shown.scale_factor() as f32 * self.window.looking.look.scale.factor()
    }

    /// Has the window remember how large it stands and where. Maximized,
    /// it remembers that, and how it stood before; made small, nothing
    /// new.
    fn stands(&mut self) {
        if self.shown.is_minimized() == Some(true) {
            return;
        }
        let was = self.window.bounds();
        let now = Instant::now();
        let moving = now.duration_since(self.steady.1) < SETTLES;
        let bounds = if self.shown.is_maximized() {
            let before = if moving { self.steady.0 } else { was };
            Bounds {
                maximized: true,
                ..before
            }
        } else {
            if !moving && !was.maximized {
                self.steady.0 = was;
            }
            self.steady.1 = now;
            let size = self.shown.inner_size();
            let size: winit::dpi::LogicalSize<f64> = size.to_logical(self.shown.scale_factor());
            let place = self.shown.outer_position().ok();
            Bounds {
                size: Some([size.width.round() as u32, size.height.round() as u32])
                    .filter(|[wide, high]| *wide > 0 && *high > 0)
                    .or(was.size),
                place: place.map(|at| [at.x, at.y]).or(was.place),
                maximized: false,
            }
        };
        self.window.stands(bounds);
    }

    /// The part of the surface the widgets are laid out on: all of it.
    fn viewport(&self) -> Viewport {
        Viewport::with_physical_size(Size::new(self.drawn.width, self.drawn.height), self.scale())
    }

    /// Asks for a frame, because something happened at `now` that it may
    /// show. One asked for while none was on its way is waited for from
    /// now.
    fn ask(&mut self, now: Instant) {
        self.woke(now);
        self.shown.request_redraw();
    }

    /// No frame is on its way after the one just shown. A window that
    /// rested already, and was drawn asleep, rests on.
    fn rest(&mut self) {
        if !std::mem::replace(&mut self.resting, true) {
            self.window.rested(Instant::now());
        }
    }

    /// Asks for a frame that shows the window asleep. It rests on: the
    /// frame is not one that anything is waited for.
    fn doze(&mut self) {
        self.dozing = true;
        self.shown.request_redraw();
    }

    /// A frame is on its way from `now`, if none was.
    fn woke(&mut self, now: Instant) {
        if std::mem::take(&mut self.resting) {
            self.window.woke(now);
            if let Some(timing) = &mut self.timing {
                timing.woke(now);
            }
        }
    }

    /// Lays the widgets out, tells them what happened, draws them and
    /// presents the frame. Says when the next is to come: at once while
    /// this one heard or changed anything, or the window moves by itself.
    /// A frame that `dozes` shows a window at rest asleep, and is not
    /// counted among its frames.
    fn frame(&mut self, dozes: bool) -> Result<Next, HostError> {
        if let Some(timing) = &mut self.timing {
            timing.begin();
        }
        let now = Instant::now();
        // What happened is shown by this frame, and what it changed by
        // the next.
        let mut next = if self.events.is_empty() {
            Next::Wait
        } else {
            Next::Now
        };
        self.window.set_maximized(self.shown.is_maximized());
        self.window.set_max_hovered(self.zones.max_hovered());
        match dozes {
            true => self.window.dozed(now),
            false => self.window.update(Message::Frame(now)),
        }
        lap(&mut self.timing, Part::Tick);
        self.events
            .push(Event::Window(iced::window::Event::RedrawRequested(now)));

        // Whether Shift is held is known before what was pressed is
        // answered, for a row pressed with it is chosen alongside.
        for event in &self.events {
            if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
                self.window.looking.shift = modifiers.shift();
            }
        }
        let viewport = self.viewport();
        let mut messages = Vec::new();
        let operations = self.window.operations();
        let mut places = std::mem::take(&mut self.window.looking.places);
        let mut interface = UserInterface::build(
            self.window.view(),
            viewport.logical_size(),
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        lap(&mut self.timing, Part::Build);
        for mut operation in operations {
            interface.operate(&self.renderer, operation.as_mut());
        }
        interface.operate(&self.renderer, &mut places);
        if self.window.frame.custom_chrome {
            let mut measure = chrome::Measure::new(self.scale());
            interface.operate(&self.renderer, &mut measure);
            self.zones
                .update(measure.title, measure.drag, measure.max_btn);
        }
        // Whether something is typed in is asked before the widgets hear
        // what happened, for a key goes to whatever had the keyboard.
        let mut typing = Typing::default();
        interface.operate(&self.renderer, &mut typing);
        lap(&mut self.timing, Part::Operate);
        let (state, statuses) = interface.update(
            &self.events,
            self.cursor,
            &mut self.renderer,
            &mut self.clipboard,
            &mut messages,
        );
        lap(&mut self.timing, Part::Widgets);
        // A key is the window's own to answer, after the widgets.
        for (event, status) in self.events.iter().zip(&statuses) {
            if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event {
                let captured = typing.any || *status == iced::event::Status::Captured;
                messages.extend(self.window.key(key, *modifiers, captured));
            }
        }
        self.events.clear();
        match state {
            user_interface::State::Updated {
                mouse_interaction,
                redraw_request,
                ..
            } => {
                if mouse_interaction != self.pointer {
                    self.pointer = mouse_interaction;
                    if let Some(icon) = conversion::mouse_interaction(mouse_interaction) {
                        self.shown.set_cursor(icon);
                    }
                }
                match redraw_request {
                    iced::window::RedrawRequest::NextFrame => next = Next::Now,
                    iced::window::RedrawRequest::At(at) if next == Next::Wait => {
                        next = Next::At(at);
                    }
                    iced::window::RedrawRequest::At(_) | iced::window::RedrawRequest::Wait => {}
                }
            }
            user_interface::State::Outdated => next = Next::Now,
        }
        if !messages.is_empty() {
            next = Next::Now;
        }
        let palette = self.window.looking.palette;
        let theme = if self.window.looking.look.theme().dark {
            Theme::Dark
        } else {
            Theme::Light
        };
        interface.draw(
            &mut self.renderer,
            &theme,
            &Style {
                text_color: palette.text,
            },
            self.cursor,
        );
        if !self.grown {
            let scale = self.scale();
            grow_glyph_room(&mut self.renderer, scale);
            self.grown = true;
        }
        self.cache = interface.into_cache();
        lap(&mut self.timing, Part::Draw);
        self.window.looking.places = places;
        for message in messages {
            self.window.update(message);
        }
        if let Some(copied) = self.window.take_copy() {
            self.clipboard
                .write(iced::advanced::clipboard::Kind::Standard, copied);
        }
        lap(&mut self.timing, Part::Messages);
        let next_chrome = chrome_key(&self.window);
        if next_chrome != self.chrome {
            self.chrome = next_chrome;
            glass::chrome(
                &*self.shown,
                next_chrome.0,
                self.window.looking.palette.pane,
            );
        }

        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.drawn);
                self.surface
                    .get_current_texture()
                    .map_err(HostError::Frame)?
            }
            Err(e) => return Err(HostError::Frame(e)),
        };
        lap(&mut self.timing, Part::Acquire);
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer
            .present(Some(palette.behind), self.drawn.format, &view, &viewport);
        lap(&mut self.timing, Part::Render);
        frame.present();
        lap(&mut self.timing, Part::Present);
        // The graphics card is handed a large part's shapes a piece to a
        // frame, and a window that moves by itself shows it in the next.
        if crate::viewport::take_unsent() || self.window.moving() {
            next = Next::Now;
        }
        Ok(next)
    }

    /// Has the next frame come when `next` says. Returns what the event
    /// loop is to wait for: while the window rests, the sooner of the
    /// time a widget asked for and the time it is next drawn asleep. A
    /// frame that `dozed` leaves a time a widget asked for before it as
    /// it was.
    fn await_next(&mut self, next: Next, dozed: bool) -> winit::event_loop::ControlFlow {
        let kept = self.due.take().filter(|_| dozed);
        let due = match next {
            Next::Now => {
                // A frame that showed the window asleep and changed
                // something has woken it.
                self.woke(Instant::now());
                self.shown.request_redraw();
                return winit::event_loop::ControlFlow::Wait;
            }
            Next::At(at) => Some(kept.map_or(at, |kept| kept.min(at))),
            Next::Wait => kept,
        };
        self.rest();
        self.due = due;
        let dozes = self.window.dozes_at();
        match due.into_iter().chain(dozes).min() {
            Some(at) => winit::event_loop::ControlFlow::WaitUntil(at),
            None => winit::event_loop::ControlFlow::Wait,
        }
    }

    /// The time the event loop waited for has come at `now`: the time a
    /// widget asked for a frame at, which wakes the window, or else the
    /// time a window at rest is drawn asleep.
    fn timed(&mut self, now: Instant) {
        let asked = self.due.is_some_and(|at| at <= now);
        if self.resting && !asked {
            self.doze();
        } else {
            self.due = None;
            self.ask(now);
        }
    }
}

/// The part of the frame being timed is over, if one is.
fn lap(timing: &mut Option<Timing>, part: Part) {
    if let Some(timing) = timing {
        timing.lap(part);
    }
}

impl Host {
    /// Watches a project's file and writes to it from now on, in the
    /// place of the one that was shown, and has the window show it.
    fn open(&mut self, opened: file::Opened) {
        self.count += 1;
        let (part, path) = (opened.source.part(), opened.source.path().to_path_buf());
        self.path = Some(path.clone());
        let (count, proxy) = (self.count, self.proxy.clone());
        self.watching.switch(opened.source, move |update| {
            let of = Update::Of(count, Box::new(update));
            proxy.send_event(of).is_ok()
        });
        match &mut self.standing {
            Some(standing) => {
                let unsaid = opened.unsaid.into();
                standing.window.update(Message::Opened(part, path, unsaid));
                standing.shown.set_title(&standing.window.title());
                standing.ask(Instant::now());
            }
            None => {
                self.show = Show::Part(part);
                self.faulted = None;
            }
        }
    }
}

impl ApplicationHandler<Update> for Host {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.standing.is_some() {
            return;
        }
        match stand(
            event_loop,
            self.pace,
            self.show.clone(),
            self.remembered.clone(),
        ) {
            Ok(mut standing) => {
                if let Some(faulted) = self.faulted.take() {
                    standing.window.faulted(faulted);
                }
                if let Some(kept) = self.kept.take() {
                    standing.window.update(Message::Kept(kept));
                }
                // The first frame makes everything that draws, which takes
                // longer than a frame may. The window is shown once it is
                // drawn, and not empty before.
                if let Err(e) = standing.frame(false) {
                    self.failed = Some(e);
                    event_loop.exit();
                    return;
                }
                if let Some(act) = standing.window.take_chrome_act() {
                    match act {
                        chrome::Act::Minimize => standing.shown.set_minimized(true),
                        chrome::Act::Maximize => {
                            standing.shown.set_maximized(!standing.shown.is_maximized());
                        }
                        chrome::Act::Close => {
                            event_loop.exit();
                            return;
                        }
                    }
                }
                standing.shown.set_visible(true);
                let now = Instant::now();
                standing.window.count_from(now);
                if let Some(timing) = &mut standing.timing {
                    timing.count_from(now);
                }
                // The frame after the first shows what the first did.
                standing.shown.request_redraw();
                self.standing = Some(standing);
            }
            Err(e) => {
                self.failed = Some(e);
                event_loop.exit();
            }
        }
    }

    /// The time a widget asked for a frame at has come.
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: winit::event::StartCause) {
        if let (winit::event::StartCause::ResumeTimeReached { .. }, Some(standing)) =
            (cause, &mut self.standing)
        {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
            standing.timed(Instant::now());
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: Update) {
        // What is of a project no longer shown is nothing to the window.
        let event = match event {
            Update::Of(count, event) if count == self.count => *event,
            // It may hold a whole part, let go of off this thread.
            Update::Of(..) => return crate::away::away(event),
            event => event,
        };
        let Some(standing) = &mut self.standing else {
            match (event, &mut self.show) {
                (Update::Kept(kept), _) => self.kept = Some(kept),
                (Update::Part(part), Show::Part(shown)) => {
                    *shown = part;
                    self.faulted = None;
                }
                (Update::Finished(part), Show::Part(shown)) if part.finishes(shown) => {
                    *shown = part;
                }
                (Update::Fault(faulted), Show::Part(shown)) => {
                    if let Some(bare) = &faulted.bare {
                        *shown = bare.clone();
                    }
                    self.faulted = Some(faulted);
                }
                _ => {}
            }
            return;
        };
        // What is handed over may change what is shown.
        let now = Instant::now();
        standing.ask(now);
        let began = standing.timing.is_some().then_some(now);
        let what = event.word();
        match event {
            // It was taken in above.
            Update::Of(..) => {}
            Update::Answer(answer) => standing.window.answer(answer),
            Update::Planning(planning) => standing.window.update(Message::Planning(planning)),
            Update::Unopened(why) => standing.window.update(Message::Unopened(why)),
            Update::Part(part) => standing.window.update(Message::Reloaded(part)),
            Update::Finished(part) => standing.window.update(Message::Finished(part)),
            Update::Fault(faulted) => standing.window.faulted(faulted),
            Update::Checked(checked) => standing.window.update(Message::Checked(checked)),
            Update::Kept(kept) => standing.window.update(Message::Kept(kept)),
        }
        if let (Some(timing), Some(began)) = (&mut standing.timing, began) {
            timing.handed(what, began.elapsed());
        }
        // A project that was opened is watched from here.
        if let Some(opened) = standing.window.project.opening.take() {
            self.open(*opened);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(standing) = &mut self.standing else {
            return;
        };
        match &event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(size) => {
                let began = standing.timing.is_some().then(Instant::now);
                standing.drawn.width = size.width.max(1);
                standing.drawn.height = size.height.max(1);
                standing
                    .surface
                    .configure(&standing.device, &standing.drawn);
                if let (Some(timing), Some(began)) = (&mut standing.timing, began) {
                    timing.handed("resized", began.elapsed());
                }
                standing.stands();
            }
            WindowEvent::Moved(_) => standing.stands(),
            WindowEvent::ModifiersChanged(modifiers) => standing.modifiers = modifiers.state(),
            WindowEvent::CursorMoved { position, .. } => {
                standing.cursor =
                    Cursor::Available(conversion::cursor_position(*position, standing.scale()));
            }
            WindowEvent::CursorLeft { .. } => standing.cursor = Cursor::Unavailable,
            WindowEvent::HoveredFile(_) => standing.window.update(Message::Hovering(true)),
            WindowEvent::HoveredFileCancelled => {
                standing.window.update(Message::Hovering(false));
            }
            // Of files dropped together the first is taken in: one thing
            // is asked for of a file at a time.
            WindowEvent::DroppedFile(path) => {
                standing.window.update(Message::Hovering(false));
                let want = file::Want::Dropped(path.clone());
                standing.window.update(Message::File(want));
            }
            WindowEvent::RedrawRequested => {
                // A frame the system asked for by itself is waited for
                // from now. One that shows a window still at rest
                // asleep is waited for by nothing.
                let now = Instant::now();
                let dozes = std::mem::take(&mut standing.dozing) && standing.resting;
                match (dozes, &mut standing.timing) {
                    (false, _) => standing.woke(now),
                    (true, Some(timing)) => timing.woke(now),
                    (true, None) => {}
                }
                let mut next = match standing.frame(dozes) {
                    Ok(next) => next,
                    Err(e) => {
                        self.failed = Some(e);
                        event_loop.exit();
                        return;
                    }
                };
                if let Some(act) = standing.window.take_chrome_act() {
                    match act {
                        chrome::Act::Minimize => standing.shown.set_minimized(true),
                        chrome::Act::Maximize => {
                            standing.shown.set_maximized(!standing.shown.is_maximized());
                        }
                        chrome::Act::Close => {
                            event_loop.exit();
                            return;
                        }
                    }
                }
                // What a job needs that the window does not have is put
                // to it here.
                if let (Some(job), Some(path)) = (standing.window.take_job(), &self.path) {
                    standing.window.write(path, job);
                    next = Next::Now;
                }
                if let Some(want) = standing.window.take_want() {
                    // The window names itself only on this thread.
                    let dialogs = Dialogs {
                        over: file::Over::of(&*standing.shown),
                        folder: standing.window.default_folder(),
                    };
                    standing.window.project.jobs.ask(Files { want, dialogs });
                }
                for asked in standing.window.project.jobs.asked() {
                    self.runner.begin(asked);
                }
                if let (Some(text), Some(saver)) = (standing.window.take_remembered(), &self.saver)
                {
                    saver.send(text);
                }
                // The finished part is made only while it may be shown.
                self.watching.want(standing.window.finished_wanted());
                // A frame is drawn only when it would differ from the one
                // before.
                event_loop.set_control_flow(standing.await_next(next, dozes));
                if let Some(timing) = &mut standing.timing {
                    timing.end();
                    if standing.resting && !dozes {
                        timing.rest();
                    }
                }
                return;
            }
            _ => {}
        }
        if let Some(event) = conversion::window_event(event, standing.scale(), standing.modifiers) {
            standing.events.push(event);
        }
        // Whatever happens to the window may change what it shows.
        standing.ask(Instant::now());
    }
}

/// Opens the window and returns when it is closed. When `source` is given,
/// a background thread watches its file and wakes the event loop on changes.
/// The window looks as `remembered`, and `saver` is handed what it is to
/// remember whenever that changes. `sidecar` is the folder the sidecar
/// that imports is installed in.
pub(crate) fn run(
    pace: Pace,
    show: Show,
    source: Option<Source>,
    remembered: Remembered,
    saver: Option<Saver>,
    sidecar: std::path::PathBuf,
) -> Result<(), HostError> {
    let event_loop = EventLoop::<Update>::with_user_event()
        .build()
        .map_err(HostError::Loop)?;
    let proxy = event_loop.create_proxy();
    let runner = Runner::new(sidecar, proxy.clone());
    // The library is read off the thread that draws, as it is now and
    // whenever its file changes.
    let watched = bedev_project::library_place().map(|place| {
        let proxy = proxy.clone();
        library::Watch::spawn(place, move |kept| {
            proxy.send_event(Update::Kept(kept)).is_ok()
        })
    });
    let mut host = Host {
        pace,
        show,
        standing: None,
        failed: None,
        proxy,
        runner,
        path: None,
        watching: Watching::default(),
        count: 0,
        faulted: None,
        remembered,
        saver,
        _library: watched,
        kept: None,
    };
    if let Some(source) = source {
        host.open(file::Opened {
            source,
            unsaid: Vec::new(),
        });
    }
    let ran = event_loop.run_app(&mut host);
    crate::printed::finish();
    ran.map_err(HostError::Loop)?;
    host.failed.map_or(Ok(()), Err)
}
