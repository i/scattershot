use std::fmt;

#[cfg(target_os = "macos")]
mod helper;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod other;

#[cfg(target_os = "macos")]
pub use helper::{COMMAND, recognize_text, serve};

#[cfg(target_os = "linux")]
pub use linux::recognize_text;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub use other::recognize_text;

/// Whether `recognize_text` is a real recognizer here. On Linux it needs the
/// optional `tesseract` executable and reports its absence as an error.
pub const RECOGNIZES_TEXT: bool = cfg!(any(target_os = "macos", target_os = "linux"));

#[derive(Debug)]
pub struct OcrError(String);

impl fmt::Display for OcrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
