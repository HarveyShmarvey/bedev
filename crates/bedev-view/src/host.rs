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

use crate::caught::{caught, Panicked};
use crate::chrome;
use crate::edit::{Act, Typing};
use crate::file::{self, Came, Dialogs};
use crate::ladder::Maker;
use crate::library;
use crate::remembered::{Bounds, Remembered, Saver};
use crate::timing::{Part, Timing};
use crate::watch::{Faulted, Source, Update, Watching};
use crate::write::Writer;
use crate::{glass, Message, Pace, Show, Window, SIZE, WORDS};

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
    let c = window.palette.pane;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (window.look.theme().dark, [byte(c.r), byte(c.g), byte(c.b)])
}

struct Host {
    pace: Pace,
    show: Show,
    standing: Option<Standing>,
    failed: Option<HostError>,
    /// What wakes the event loop from another thread.
    proxy: EventLoopProxy<Update>,
    /// What writes the project's file, when a project is shown.
    writer: Option<Writer>,
    /// What makes the ladders of the runs that are played.
    maker: Maker,
    /// The watch on the file of the project shown.
    watching: Watching,
    /// How many projects were opened before the one shown.
    count: usize,
    /// The fault of the project shown, until there is a window to say it.
    faulted: Option<Faulted>,
    /// The folder the sidecar is installed in.
    sidecar: std::path::PathBuf,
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
    glass::chrome(&*shown, chrome.0, window.palette.pane);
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
        self.shown.scale_factor() as f32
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

    /// Lays the widgets out, tells them what happened, draws them and
    /// presents the frame.
    fn frame(&mut self) -> Result<(), HostError> {
        if let Some(timing) = &mut self.timing {
            timing.begin();
        }
        let now = Instant::now();
        self.window.set_maximized(self.shown.is_maximized());
        self.window.set_max_hovered(self.zones.max_hovered());
        self.window.update(Message::Frame(now));
        lap(&mut self.timing, Part::Tick);
        self.events
            .push(Event::Window(iced::window::Event::RedrawRequested(now)));

        // Whether Shift is held is known before what was pressed is
        // answered, for a row pressed with it is chosen alongside.
        for event in &self.events {
            if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
                self.window.shift = modifiers.shift();
            }
        }
        let viewport = self.viewport();
        let mut messages = Vec::new();
        let operations = self.window.operations();
        let mut places = std::mem::take(&mut self.window.places);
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
        if self.window.custom_chrome {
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
        if let user_interface::State::Updated {
            mouse_interaction, ..
        } = state
        {
            if mouse_interaction != self.pointer {
                self.pointer = mouse_interaction;
                if let Some(icon) = conversion::mouse_interaction(mouse_interaction) {
                    self.shown.set_cursor(icon);
                }
            }
        }
        let palette = self.window.palette;
        let theme = if self.window.look.theme().dark {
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
        self.window.places = places;
        for message in messages {
            self.window.update(message);
        }
        lap(&mut self.timing, Part::Messages);
        let next_chrome = chrome_key(&self.window);
        if next_chrome != self.chrome {
            self.chrome = next_chrome;
            glass::chrome(&*self.shown, next_chrome.0, self.window.palette.pane);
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
        Ok(())
    }
}

/// The part of the frame being timed is over, if one is.
fn lap(timing: &mut Option<Timing>, part: Part) {
    if let Some(timing) = timing {
        timing.lap(part);
    }
}

/// Does what the window asked for of a file on a thread of its own, and
/// wakes the event loop with what came of it.
fn file_work(
    want: file::Want,
    mut dialogs: Dialogs,
    sidecar: std::path::PathBuf,
    proxy: EventLoopProxy<Update>,
) {
    std::thread::spawn(move || {
        let said = proxy.clone();
        let mut doing = move |doing| {
            // A window that has closed has no use for it.
            let _ = said.send_event(Update::Filing(Some(doing)));
        };
        let came = caught(|| file::carry_out(want, &mut dialogs, &sidecar, &mut doing));
        let _ = proxy.send_event(filed(came));
    });
}

/// What the window is told came of what it asked for of a file, which
/// may have panicked.
fn filed(came: Result<Result<Option<Came>, file::FileError>, Panicked>) -> Update {
    match came {
        Ok(Ok(Some(Came::Opened(opened)))) => Update::Opened(opened),
        Ok(Ok(Some(Came::Picked(step)))) => Update::Picked(step),
        Ok(Ok(Some(Came::Wrote(files)))) => Update::Wrote(files),
        Ok(Ok(Some(Came::Machines(files)))) => Update::Machines(files),
        Ok(Ok(Some(Came::Machine(name)))) => Update::Copied(name),
        Ok(Ok(None)) => Update::Filing(None),
        Ok(Err(why)) => Update::Unopened(Arc::new(why)),
        Err(panicked) => Update::Unopened(Arc::new(file::FileError::Panicked(panicked))),
    }
}

/// Has the sidecar look at a STEP file on a thread of its own, and wakes
/// the event loop with what it saw.
fn look_work(
    look: crate::import::Look,
    sidecar: std::path::PathBuf,
    proxy: EventLoopProxy<Update>,
) {
    std::thread::spawn(move || {
        let looked = caught(|| crate::preview::look(&sidecar, &look.step, look.solid))
            .unwrap_or_else(|panicked| Err(file::FileError::Panicked(panicked)));
        let looked = looked.map(Arc::new).map_err(Arc::new);
        // A window that has closed has no use for it.
        let _ = proxy.send_event(Update::Looked(look.serial, looked));
    });
}

/// Proposes runs on a thread of its own, and wakes the event loop with
/// what came.
fn propose_work(job: crate::proposing::Job, proxy: EventLoopProxy<Update>) {
    std::thread::spawn(move || {
        let came = caught(|| crate::proposing::draft(&job)).unwrap_or_else(|panicked| {
            Err(Arc::new(crate::proposing::Unproposed::Panicked(panicked)))
        });
        // A window that has closed, or dropped the proposal, has no use
        // for it.
        let _ = proxy.send_event(Update::Proposed(job.serial, came));
    });
}

/// Writes the library's file on a thread of its own, and wakes the event
/// loop with what came of it.
fn shelf_work(job: library::Shelving, proxy: EventLoopProxy<Update>) {
    std::thread::spawn(move || {
        let shelved = caught(|| library::shelve(&job))
            .unwrap_or_else(|panicked| Err(library::Unshelved::Panicked(panicked)));
        let shelved = shelved.map(|()| job.done).map_err(Arc::new);
        // A window that has closed has no use for it.
        let _ = proxy.send_event(Update::Shelved(shelved));
    });
}

impl Host {
    /// Watches a project's file and writes to it from now on, in the
    /// place of the one that was shown, and has the window show it.
    fn open(&mut self, opened: file::Opened) {
        self.count += 1;
        self.watch(opened.source.path().to_path_buf());
        let (part, path) = (opened.source.part(), opened.source.path().to_path_buf());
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
                standing.shown.request_redraw();
            }
            None => {
                self.show = Show::Part(part);
                self.faulted = None;
            }
        }
    }

    /// Starts what writes the file of the project shown.
    fn watch(&mut self, path: std::path::PathBuf) {
        let (count, proxy) = (self.count, self.proxy.clone());
        self.writer = Some(Writer::spawn(path, move |done| {
            // A window that has closed has no use for what was done.
            let done = Update::Done(Arc::new(done));
            let _ = proxy.send_event(Update::Of(count, Box::new(done)));
        }));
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
                if let Err(e) = standing.frame() {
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
                standing.shown.request_redraw();
                self.standing = Some(standing);
            }
            Err(e) => {
                self.failed = Some(e);
                event_loop.exit();
            }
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
        if let Update::Opened(opened) = event {
            self.open(*opened);
            return;
        }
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
        let began = standing.timing.is_some().then(Instant::now);
        let what = event.word();
        match event {
            // Both were taken in above.
            Update::Of(..) | Update::Opened(_) => {}
            Update::Filing(doing) => standing.window.update(Message::Filing(doing)),
            Update::Picked(step) => standing.window.update(Message::Picked(step)),
            Update::Wrote(files) => standing.window.update(Message::Wrote(files)),
            Update::Machines(files) => standing.window.update(Message::Machines(files)),
            Update::Copied(name) => standing.window.update(Message::Copied(name)),
            Update::Planning(planning) => standing.window.update(Message::Planning(planning)),
            Update::Unopened(why) => standing.window.update(Message::Unopened(why)),
            Update::Looked(serial, looked) => {
                standing.window.update(Message::Looked(serial, looked));
            }
            Update::Part(part) => standing.window.update(Message::Reloaded(part)),
            Update::Finished(part) => standing.window.update(Message::Finished(part)),
            Update::Fault(faulted) => standing.window.faulted(faulted),
            Update::Checked(checked) => standing.window.update(Message::Checked(checked)),
            Update::Done(done) => standing.window.update(Message::Edit(Act::Done(done))),
            Update::Made(made) => standing.window.update(Message::Made(made)),
            Update::Kept(kept) => standing.window.update(Message::Kept(kept)),
            Update::Shelved(shelved) => {
                let act = library::Act::Shelved(shelved);
                standing.window.update(Message::Shelf(act));
            }
            Update::Proposed(serial, came) => {
                standing.window.update(Message::Proposed(serial, came));
            }
        }
        if let (Some(timing), Some(began)) = (&mut standing.timing, began) {
            timing.handed(what, began.elapsed());
        }
        standing.shown.request_redraw();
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
                if let Err(e) = standing.frame() {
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
                if let (Some(job), Some(writer)) = (standing.window.take_job(), &self.writer) {
                    writer.send(job);
                }
                if let Some(job) = standing.window.take_asked() {
                    self.maker.send(job);
                }
                if let Some(want) = standing.window.take_want() {
                    // The window names itself only on this thread.
                    let dialogs = Dialogs {
                        over: file::Over::of(&*standing.shown),
                        folder: standing.window.default_folder(),
                    };
                    file_work(want, dialogs, self.sidecar.clone(), self.proxy.clone());
                }
                if let Some(look) = standing.window.take_look() {
                    look_work(look, self.sidecar.clone(), self.proxy.clone());
                }
                if let Some(job) = standing.window.take_shelving() {
                    shelf_work(job, self.proxy.clone());
                }
                if let Some(job) = standing.window.take_proposal() {
                    propose_work(job, self.proxy.clone());
                }
                if let (Some(text), Some(saver)) = (standing.window.take_remembered(), &self.saver)
                {
                    saver.send(text);
                }
                // The finished part is made only while it may be shown.
                self.watching.want(standing.window.finished_wanted());
                // The view turns without being asked, so every frame asks
                // for the next.
                standing.shown.request_redraw();
                if let Some(timing) = &mut standing.timing {
                    timing.end();
                }
                return;
            }
            _ => {}
        }
        if let Some(event) = conversion::window_event(event, standing.scale(), standing.modifiers) {
            standing.events.push(event);
        }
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
    let maker = {
        let proxy = proxy.clone();
        Maker::spawn(move |made| proxy.send_event(Update::Made(Arc::new(made))).is_ok())
    };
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
        writer: None,
        maker,
        watching: Watching::default(),
        count: 0,
        faulted: None,
        sidecar,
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
