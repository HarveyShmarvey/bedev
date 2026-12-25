//! Custom borderless window chrome on Windows: drops the OS titlebar while
//! preserving native Windows 11 rounded corners, drop shadow, Aero Snap,
//! resize borders, and Snap Layouts on the maximize button. On other platforms
//! the window keeps its native decorations.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};

use iced::advanced::widget::{Id, Operation};
use iced::Rectangle;

/// Caption actions from the custom top bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Minimize,
    Maximize,
    Close,
}

/// Widget id of the draggable file-name crumb on the left of the top bar.
pub fn title_id() -> Id {
    Id::new("chrome-title")
}

/// Widget id of the draggable empty strip in the middle of the top bar.
pub fn drag_id() -> Id {
    Id::new("chrome-drag")
}

/// Widget id of the maximize/restore caption button (triggers Win11 Snap
/// Layouts via `HTMAXBUTTON`).
pub fn max_id() -> Id {
    Id::new("chrome-max")
}

/// An axis-aligned rectangle in physical client pixels.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BoxPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl BoxPx {
    pub fn from_logical(rect: Rectangle, scale: f32) -> Self {
        Self {
            left: (rect.x * scale).floor() as i32,
            top: (rect.y * scale).floor() as i32,
            right: ((rect.x + rect.width) * scale).ceil() as i32,
            bottom: ((rect.y + rect.height) * scale).ceil() as i32,
        }
    }

    #[cfg(any(windows, test))]
    pub fn contains(self, x: i32, y: i32) -> bool {
        self.right > self.left
            && self.bottom > self.top
            && x >= self.left
            && x < self.right
            && y >= self.top
            && y < self.bottom
    }
}

/// Lock-free atomic rectangle updated after each layout and read inside
/// `WM_NCHITTEST`.
#[derive(Debug, Default)]
struct AtomicBox {
    left: AtomicI32,
    top: AtomicI32,
    right: AtomicI32,
    bottom: AtomicI32,
}

impl AtomicBox {
    fn store(&self, b: BoxPx) {
        self.left.store(b.left, Ordering::Relaxed);
        self.top.store(b.top, Ordering::Relaxed);
        self.right.store(b.right, Ordering::Relaxed);
        self.bottom.store(b.bottom, Ordering::Relaxed);
    }

    #[cfg(windows)]
    fn load(&self) -> BoxPx {
        BoxPx {
            left: self.left.load(Ordering::Relaxed),
            top: self.top.load(Ordering::Relaxed),
            right: self.right.load(Ordering::Relaxed),
            bottom: self.bottom.load(Ordering::Relaxed),
        }
    }
}

/// Shared hit-test zones between the Iced layout pass and the Win32 window
/// subclass.
#[derive(Debug, Default)]
pub struct HitZones {
    title: AtomicBox,
    drag: AtomicBox,
    max_btn: AtomicBox,
    max_hovered: AtomicBool,
    #[cfg(windows)]
    max_pressed: AtomicBool,
    /// What asks for a frame when the pointer comes onto the maximize
    /// button or leaves it, which the window is told of in no other way.
    hovering: Hovering,
}

/// What is called when the pointer comes onto the maximize button or
/// leaves it, once it is said.
#[derive(Default)]
struct Hovering(OnceLock<Box<dyn Fn() + Send + Sync>>);

impl std::fmt::Debug for Hovering {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.get().is_some() {
            "Hovering(said)"
        } else {
            "Hovering(not said)"
        })
    }
}

impl HitZones {
    pub fn update(&self, title: BoxPx, drag: BoxPx, max_btn: BoxPx) {
        self.title.store(title);
        self.drag.store(drag);
        self.max_btn.store(max_btn);
    }

    pub fn max_hovered(&self) -> bool {
        self.max_hovered.load(Ordering::Relaxed)
    }

    /// Has `wake` called whenever the pointer comes onto the maximize
    /// button or leaves it. The first said stands.
    pub fn on_hover(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.hovering.0.set(Box::new(wake));
    }

    #[cfg(windows)]
    fn set_max_hovered(&self, hovered: bool) {
        if self.max_hovered.swap(hovered, Ordering::Relaxed) != hovered {
            if let Some(wake) = self.hovering.0.get() {
                wake();
            }
        }
    }

    #[cfg(windows)]
    fn set_max_pressed(&self, pressed: bool) {
        self.max_pressed.store(pressed, Ordering::Relaxed);
    }

    #[cfg(windows)]
    fn take_max_pressed(&self) -> bool {
        self.max_pressed.swap(false, Ordering::Relaxed)
    }

    #[cfg(windows)]
    fn snapshot(&self) -> (BoxPx, BoxPx, BoxPx) {
        (self.title.load(), self.drag.load(), self.max_btn.load())
    }
}

/// Iced widget operation that reads the physical client-pixel bounds of the
/// draggable top-bar regions and the maximize button.
#[derive(Debug)]
pub struct Measure {
    scale: f32,
    pub title: BoxPx,
    pub drag: BoxPx,
    pub max_btn: BoxPx,
}

impl Measure {
    pub fn new(scale: f32) -> Self {
        Self {
            scale,
            title: BoxPx::default(),
            drag: BoxPx::default(),
            max_btn: BoxPx::default(),
        }
    }
}

impl Operation for Measure {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        let Some(id) = id else {
            return;
        };
        if *id == title_id() {
            self.title = BoxPx::from_logical(bounds, self.scale);
        } else if *id == drag_id() {
            self.drag = BoxPx::from_logical(bounds, self.scale);
        } else if *id == max_id() {
            self.max_btn = BoxPx::from_logical(bounds, self.scale);
        }
    }
}

/// Logical hit-test result for a cursor position inside the window's client
/// area.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Client,
    Caption,
    MaxButton,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Pure hit-test classifier shared by the Win32 `WM_NCHITTEST` handler and
/// cross-platform unit tests.
#[cfg(any(windows, test))]
#[allow(clippy::too_many_arguments)]
pub fn hit_test(
    cx: i32,
    cy: i32,
    width: i32,
    height: i32,
    maximized: bool,
    border: i32,
    title: BoxPx,
    drag: BoxPx,
    max_btn: BoxPx,
) -> Hit {
    if !maximized && border > 0 {
        let top_border = (border / 2).max(4);
        let left = cx < border;
        let right = cx >= width - border;
        let top = cy < top_border;
        let bottom = cy >= height - border;
        match (left, right, top, bottom) {
            (true, _, true, _) => return Hit::TopLeft,
            (_, true, true, _) => return Hit::TopRight,
            (true, _, _, true) => return Hit::BottomLeft,
            (_, true, _, true) => return Hit::BottomRight,
            (true, _, _, _) => return Hit::Left,
            (_, true, _, _) => return Hit::Right,
            (_, _, true, _) => return Hit::Top,
            (_, _, _, true) => return Hit::Bottom,
            _ => {}
        }
    }
    if max_btn.contains(cx, cy) {
        return Hit::MaxButton;
    }
    if title.contains(cx, cy) || drag.contains(cx, cy) {
        return Hit::Caption;
    }
    Hit::Client
}

/// Installs the Win32 borderless custom-chrome subclass on `window`.
/// Returns `true` when custom chrome is active (Windows only).
#[cfg(windows)]
pub fn install(window: &dyn iced::window::Window, zones: Arc<HitZones>) -> bool {
    use iced::window::raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
    use windows_sys::Win32::UI::Controls::MARGINS;
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    };

    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else {
        return false;
    };
    let hwnd = handle.hwnd.get() as _;
    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    let data = Box::into_raw(Box::new(zones)) as usize;
    // SAFETY: `hwnd` is a live window handle owned by this thread, `subclass_proc`
    // reclaims `data` on `WM_NCDESTROY`, and `margins` is a valid stack struct.
    let ok = unsafe {
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, data) != 0
    };
    if !ok {
        // SAFETY: `SetWindowSubclass` did not take ownership of `data`.
        unsafe {
            drop(Box::from_raw(data as *mut Arc<HitZones>));
        }
        return false;
    }
    // Trigger an immediate `WM_NCCALCSIZE` so the OS titlebar disappears before
    // the window is made visible.
    // SAFETY: `hwnd` is a live window handle on the UI thread.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    true
}

/// No-op on non-Windows platforms: keeps native window decorations.
#[cfg(not(windows))]
pub fn install(_window: &dyn iced::window::Window, _zones: Arc<HitZones>) -> bool {
    false
}

#[cfg(windows)]
const SUBCLASS_ID: usize = 0xB3D3_0001;

#[cfg(windows)]
unsafe extern "system" fn subclass_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    _uidsubclass: usize,
    dwrefdata: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, IsZoomed, ShowWindow, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION,
        HTCLIENT, HTLEFT, HTMAXBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, NCCALCSIZE_PARAMS,
        SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYSIZEFRAME, SW_MAXIMIZE, SW_RESTORE, WM_NCCALCSIZE,
        WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE,
        WM_NCMOUSEMOVE,
    };

    let zones = &*(dwrefdata as *const Arc<HitZones>);
    match msg {
        WM_NCCALCSIZE if wparam != 0 => {
            if IsZoomed(hwnd) != 0 {
                let dpi = GetDpiForWindow(hwnd).max(96);
                let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                let fx = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad;
                let fy = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad;
                let params = &mut *(lparam as *mut NCCALCSIZE_PARAMS);
                params.rgrc[0].left += fx;
                params.rgrc[0].right -= fx;
                params.rgrc[0].top += fy;
                params.rgrc[0].bottom -= fy;
            }
            0
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam as i16) as i32,
                y: ((lparam >> 16) as i16) as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut cr = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let _ = GetClientRect(hwnd, &mut cr);
            let dpi = GetDpiForWindow(hwnd).max(96);
            let border = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            let (title, drag, max_btn) = zones.snapshot();
            let hit = hit_test(
                pt.x,
                pt.y,
                cr.right - cr.left,
                cr.bottom - cr.top,
                IsZoomed(hwnd) != 0,
                border,
                title,
                drag,
                max_btn,
            );
            if hit != Hit::MaxButton {
                zones.set_max_hovered(false);
            }
            let code = match hit {
                Hit::Client => HTCLIENT,
                Hit::Caption => HTCAPTION,
                Hit::MaxButton => HTMAXBUTTON,
                Hit::Left => HTLEFT,
                Hit::Right => HTRIGHT,
                Hit::Top => HTTOP,
                Hit::Bottom => HTBOTTOM,
                Hit::TopLeft => HTTOPLEFT,
                Hit::TopRight => HTTOPRIGHT,
                Hit::BottomLeft => HTBOTTOMLEFT,
                Hit::BottomRight => HTBOTTOMRIGHT,
            };
            code as isize
        }
        WM_NCMOUSEMOVE => {
            if wparam as u32 == HTMAXBUTTON {
                zones.set_max_hovered(true);
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            } else {
                zones.set_max_hovered(false);
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCMOUSELEAVE => {
            zones.set_max_hovered(false);
            zones.set_max_pressed(false);
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCLBUTTONDOWN if wparam as u32 == HTMAXBUTTON => {
            zones.set_max_pressed(true);
            0
        }
        WM_NCLBUTTONUP if wparam as u32 == HTMAXBUTTON => {
            if zones.take_max_pressed() {
                let cmd = if IsZoomed(hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                };
                let _ = ShowWindow(hwnd, cmd);
            }
            0
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
            let res = DefSubclassProc(hwnd, msg, wparam, lparam);
            drop(Box::from_raw(dwrefdata as *mut Arc<HitZones>));
            res
        }
        _ => DefSubclassProc(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_classifies_resize_edges_caption_max_button_and_client() {
        let title = BoxPx {
            left: 10,
            top: 4,
            right: 140,
            bottom: 30,
        };
        let drag = BoxPx {
            left: 420,
            top: 4,
            right: 760,
            bottom: 30,
        };
        let max_btn = BoxPx {
            left: 1020,
            top: 0,
            right: 1060,
            bottom: 32,
        };
        let test = |x, y, max| hit_test(x, y, 1100, 720, max, 8, title, drag, max_btn);

        // Resize borders when restored.
        assert_eq!(test(0, 0, false), Hit::TopLeft);
        assert_eq!(test(1099, 0, false), Hit::TopRight);
        assert_eq!(test(0, 719, false), Hit::BottomLeft);
        assert_eq!(test(1099, 719, false), Hit::BottomRight);
        assert_eq!(test(3, 300, false), Hit::Left);
        assert_eq!(test(1096, 300, false), Hit::Right);
        assert_eq!(test(500, 2, false), Hit::Top);
        assert_eq!(test(500, 715, false), Hit::Bottom);

        // Maximized disables resize edges so corner buttons stay clickable.
        assert_eq!(test(1040, 1, true), Hit::MaxButton);
        assert_eq!(test(1098, 1, true), Hit::Client);

        // Caption drag zones, maximize button (Snap Layouts), and normal buttons.
        assert_eq!(test(50, 16, false), Hit::Caption);
        assert_eq!(test(550, 16, false), Hit::Caption);
        assert_eq!(test(1040, 16, false), Hit::MaxButton);
        assert_eq!(test(250, 16, false), Hit::Client);
        assert_eq!(test(1080, 16, false), Hit::Client);
        assert_eq!(test(550, 400, false), Hit::Client);
    }

    #[test]
    fn box_px_scales_logical_rect_cleanly() {
        let rect = Rectangle {
            x: 10.2,
            y: 4.5,
            width: 40.0,
            height: 24.0,
        };
        let px = BoxPx::from_logical(rect, 1.5);
        assert_eq!(
            px,
            BoxPx {
                left: 15,
                top: 6,
                right: 76,
                bottom: 43,
            }
        );
        assert!(px.contains(15, 6));
        assert!(px.contains(75, 42));
        assert!(!px.contains(76, 42));
    }
}
