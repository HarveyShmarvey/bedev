//! The blurred desktop behind the window, where the system can give it.

use iced::window::Window;

/// What the system answered when asked to blur what is behind the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Glass {
    /// The system took the request.
    Given,
    /// The system refused, with its own result code.
    Refused(i32),
    /// The window has no handle of the kind the request is made on.
    NoHandle,
    /// This system has no such request.
    NotHere,
}

impl std::fmt::Display for Glass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Glass::Given => write!(f, "the system blurs what is behind the window"),
            Glass::Refused(code) => {
                write!(f, "the system refused the blur, with result {code:#010x}")
            }
            Glass::NoHandle => write!(f, "the window gave no handle to ask for the blur on"),
            Glass::NotHere => write!(f, "this system has no blur to ask for"),
        }
    }
}

/// Asks the system to blur what is behind `window`.
#[cfg(windows)]
pub fn behind(window: &dyn Window) -> Glass {
    use iced::window::raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
        DWM_SYSTEMBACKDROP_TYPE,
    };

    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else {
        return Glass::NoHandle;
    };
    let backdrop: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW;
    // SAFETY: the handle is of the live window this callback was given, and
    // the value is the four bytes the attribute is documented to read.
    let result = unsafe {
        DwmSetWindowAttribute(
            handle.hwnd.get() as _,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            std::ptr::from_ref(&backdrop).cast(),
            std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
    };
    if result == 0 {
        Glass::Given
    } else {
        Glass::Refused(result)
    }
}

/// Asks the system to blur what is behind `window`.
#[cfg(not(windows))]
pub fn behind(_window: &dyn Window) -> Glass {
    Glass::NotHere
}

/// Syncs the native Windows titlebar dark/light mode and caption colour to the
/// active theme. No-op on other platforms.
#[cfg(windows)]
pub fn chrome(window: &dyn Window, dark: bool, caption: iced::Color) {
    use iced::window::raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };

    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else {
        return;
    };
    let hwnd = handle.hwnd.get() as _;
    let dark_mode: i32 = i32::from(dark);
    let to_byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u32;
    let colorref: u32 = to_byte(caption.r) | (to_byte(caption.g) << 8) | (to_byte(caption.b) << 16);
    // SAFETY: `hwnd` is a live window handle and both attributes read 4-byte scalars.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            std::ptr::from_ref(&dark_mode).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            std::ptr::from_ref(&colorref).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

/// Syncs the native Windows titlebar dark/light mode and caption colour to the
/// active theme. No-op on other platforms.
#[cfg(not(windows))]
pub fn chrome(_window: &dyn Window, _dark: bool, _caption: iced::Color) {}
