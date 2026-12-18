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
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::ModifiersState;
use winit::window::{Window as Shown, WindowId};

use crate::edit::Act;
use crate::ladder::Maker;
use crate::remembered::{Remembered, Saver};
use crate::watch::{Source, Update};
use crate::write::Writer;
use crate::{glass, Message, Pace, Show, Window, SIZE, WORDS};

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
    window: Window,
}

struct Host {
    pace: Pace,
    show: Show,
    standing: Option<Standing>,
    failed: Option<HostError>,
    /// What writes the project's file, when a project is shown.
    writer: Option<Writer>,
    /// What makes the ladders of the runs that are played, when a project
    /// is shown.
    maker: Option<Maker>,
    /// How the window is remembered to look, until it stands.
    remembered: Remembered,
    /// What writes the file the window remembers in, when there is one.
    saver: Option<Saver>,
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
    let attributes = Shown::default_attributes()
        .with_title("bedev")
        .with_inner_size(winit::dpi::LogicalSize::new(SIZE.0, SIZE.1))
        .with_transparent(true);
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
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .map_err(HostError::Device)?;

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
    println!(
        "surface: {:?}, {format:?}, {alpha_mode:?}",
        adapter.get_info().backend
    );

    let engine = Engine::new(
        &adapter,
        device.clone(),
        queue,
        format,
        None,
        Shell::headless(),
    );
    let mut window = Window::new(show, remembered);
    window.update(Message::Glass(glass::behind(&*shown)));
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
        window,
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

    /// The part of the surface the widgets are laid out on: all of it.
    fn viewport(&self) -> Viewport {
        Viewport::with_physical_size(Size::new(self.drawn.width, self.drawn.height), self.scale())
    }

    /// Lays the widgets out, tells them what happened, draws them and
    /// presents the frame.
    fn frame(&mut self) -> Result<(), HostError> {
        let now = Instant::now();
        self.window.update(Message::Frame(now));
        self.events
            .push(Event::Window(iced::window::Event::RedrawRequested(now)));

        let viewport = self.viewport();
        let mut messages = Vec::new();
        let operations = self.window.operations();
        let mut interface = UserInterface::build(
            self.window.view(),
            viewport.logical_size(),
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        for mut operation in operations {
            interface.operate(&self.renderer, operation.as_mut());
        }
        let (state, statuses) = interface.update(
            &self.events,
            self.cursor,
            &mut self.renderer,
            &mut self.clipboard,
            &mut messages,
        );
        // A key is the window's own to answer, after the widgets.
        for (event, status) in self.events.iter().zip(&statuses) {
            if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event {
                let captured = *status == iced::event::Status::Captured;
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
        self.cache = interface.into_cache();
        for message in messages {
            self.window.update(message);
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
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.renderer
            .present(Some(palette.behind), self.drawn.format, &view, &viewport);
        frame.present();
        Ok(())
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
            Ok(standing) => {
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
        let Some(standing) = &mut self.standing else {
            if let (Update::Part(part), Show::Part(shown)) = (event, &mut self.show) {
                *shown = part;
            }
            return;
        };
        match event {
            Update::Part(part) => standing.window.update(Message::Reloaded(part)),
            Update::Fault(fault, read) => {
                if let Some(unplanned) = read {
                    standing.window.update(Message::Unplanned(unplanned));
                }
                standing.window.update(Message::Fault(fault));
            }
            Update::Checked(checked) => standing.window.update(Message::Checked(checked)),
            Update::Done(done) => standing.window.update(Message::Edit(Act::Done(done))),
            Update::Made(made) => standing.window.update(Message::Made(made)),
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
                standing.drawn.width = size.width.max(1);
                standing.drawn.height = size.height.max(1);
                standing
                    .surface
                    .configure(&standing.device, &standing.drawn);
            }
            WindowEvent::ModifiersChanged(modifiers) => standing.modifiers = modifiers.state(),
            WindowEvent::CursorMoved { position, .. } => {
                standing.cursor =
                    Cursor::Available(conversion::cursor_position(*position, standing.scale()));
            }
            WindowEvent::CursorLeft { .. } => standing.cursor = Cursor::Unavailable,
            WindowEvent::RedrawRequested => {
                if let Err(e) = standing.frame() {
                    self.failed = Some(e);
                    event_loop.exit();
                    return;
                }
                if let (Some(job), Some(writer)) = (standing.window.take_job(), &self.writer) {
                    writer.send(job);
                }
                if let (Some(job), Some(maker)) = (standing.window.take_asked(), &self.maker) {
                    maker.send(job);
                }
                if let (Some(text), Some(saver)) = (standing.window.take_remembered(), &self.saver)
                {
                    saver.send(text);
                }
                // The view turns without being asked, so every frame asks
                // for the next.
                standing.shown.request_redraw();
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
/// remember whenever that changes.
pub(crate) fn run(
    pace: Pace,
    show: Show,
    source: Option<Source>,
    remembered: Remembered,
    saver: Option<Saver>,
) -> Result<(), HostError> {
    let event_loop = EventLoop::<Update>::with_user_event()
        .build()
        .map_err(HostError::Loop)?;
    let proxy = event_loop.create_proxy();
    let writer = source.as_ref().map(|source| {
        let proxy = proxy.clone();
        Writer::spawn(source.path().to_path_buf(), move |done| {
            // A window that has closed has no use for what was done.
            let _ = proxy.send_event(Update::Done(Arc::new(done)));
        })
    });
    let maker = source.as_ref().map(|_| {
        let proxy = proxy.clone();
        Maker::spawn(move |made| proxy.send_event(Update::Made(Arc::new(made))).is_ok())
    });
    let _guard = source.map(|source| source.spawn(move |update| proxy.send_event(update).is_ok()));
    let mut host = Host {
        pace,
        show,
        standing: None,
        failed: None,
        writer,
        maker,
        remembered,
        saver,
    };
    event_loop.run_app(&mut host).map_err(HostError::Loop)?;
    host.failed.map_or(Ok(()), Err)
}
