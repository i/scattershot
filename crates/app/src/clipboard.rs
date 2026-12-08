use std::fmt;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(target_os = "macos"))]
mod other;

#[cfg(target_os = "macos")]
pub use macos::SystemClipboard;

#[cfg(not(target_os = "macos"))]
pub use other::SystemClipboard;

pub const COPIES_PROMPT: bool = cfg!(target_os = "macos");

#[derive(Debug)]
pub struct ClipboardError(String);

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
