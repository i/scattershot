use std::fmt;

#[cfg(target_os = "macos")]
mod helper;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(target_os = "macos"))]
mod other;

#[cfg(target_os = "macos")]
pub use helper::{COMMAND, recognize_text, serve};

#[cfg(not(target_os = "macos"))]
pub use other::recognize_text;

pub const RECOGNIZES_TEXT: bool = cfg!(target_os = "macos");

#[derive(Debug)]
pub struct OcrError(String);

impl fmt::Display for OcrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
