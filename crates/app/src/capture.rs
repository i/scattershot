//! Freezing every display at the moment of the hotkey, together with where
//! each window was, so the crop overlay can show exactly that instant.

use std::fmt;

use scattershot_core::{Point, Rect, Size};

use crate::screenshot::Screenshot;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(target_os = "macos"))]
mod other;

#[cfg(any(target_os = "macos", test))]
mod window_frames;

#[cfg(target_os = "macos")]
pub use macos::{grab, request_permission};

#[cfg(not(target_os = "macos"))]
pub use other::{grab, request_permission};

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
    /// The display's pixels, at full resolution, cursor excluded.
    pub image: Screenshot,
    /// Ordinary application windows on this display, front to back, in
    /// image pixels and clipped to the image. Windows hidden behind others
    /// are kept: the frontmost window containing a point is the one shown.
    pub windows: Vec<WindowFrame>,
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
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "only the macOS backend checks permission")
    )]
    PermissionDenied,
    /// This platform has no capture backend yet.
    #[cfg(not(target_os = "macos"))]
    Unsupported,
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "only the macOS backend can fail mid-capture")
    )]
    Failed(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied => f.write_str(
                "Screen Recording permission is needed. Allow it in System Settings > \
                 Privacy & Security > Screen Recording, then capture again.",
            ),
            #[cfg(not(target_os = "macos"))]
            Self::Unsupported => f.write_str("capturing the screen isn't supported here yet"),
            Self::Failed(reason) => write!(f, "capturing the screen failed: {reason}"),
        }
    }
}
