//! Freezing every display at the moment of the hotkey, together with where
//! each window was, so the crop overlay can show exactly that instant.

use std::fmt;

use scattershot_core::{Point, Rect, Size};

use crate::screenshot::Screenshot;

#[cfg(target_os = "linux")]
pub(crate) mod linux;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod other;

#[cfg(any(target_os = "macos", test))]
mod window_frames;

#[cfg(target_os = "macos")]
pub use macos::{grab, request_permission};

#[cfg(target_os = "linux")]
pub use linux::grab;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub use other::grab;

/// Every display, frozen at one instant.
pub struct Capture {
    /// The display under the pointer becomes the root overlay viewport, so
    /// it is the first key window and receives keyboard input.
    pub displays: Vec<DisplayCapture>,
}

pub struct DisplayCapture {
    /// The display's top-left corner on the desktop, in points, with the
    /// origin at the main display's top-left corner. Where its overlay
    /// window goes.
    pub origin: Point,
    /// The display's size in points: the overlay window's size.
    pub size: Size,
    /// Image pixels per point.
    pub scale: f32,
    /// The display's captured pixels, cursor excluded.
    pub image: Screenshot,
    /// Ordinary application windows on this display, front to back, in
    /// image pixels and clipped to the image. Windows hidden behind others
    /// are kept: the frontmost window containing a point is the one shown.
    pub windows: Vec<WindowFrame>,
    /// Native output name used to place the fullscreen overlay.
    #[cfg(target_os = "linux")]
    pub output: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowFrame {
    pub rect: Rect,
    /// The owning application's name, e.g. "Safari".
    pub app: String,
    /// Empty when the window has no title or the system withheld it.
    pub title: String,
}

#[derive(Debug)]
pub enum CaptureError {
    /// Screen Recording permission is missing. The system prompt has been
    /// requested; the user must grant it and run the capture again.
    #[cfg(target_os = "macos")]
    PermissionDenied,
    /// This platform has no capture backend yet.
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    Unsupported,
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "linux")),
        expect(dead_code, reason = "only macOS and Linux have capture backends")
    )]
    Failed(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(target_os = "macos")]
            Self::PermissionDenied => f.write_str(
                "Screen Recording permission is needed. Allow it in System Settings > \
                 Privacy & Security > Screen Recording, then capture again.",
            ),
            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            Self::Unsupported => f.write_str("capturing the screen isn't supported here yet"),
            Self::Failed(reason) => write!(f, "capturing the screen failed: {reason}"),
        }
    }
}

impl std::error::Error for CaptureError {}
