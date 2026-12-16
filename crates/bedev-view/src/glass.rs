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
