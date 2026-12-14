use std::fmt;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod other;

#[cfg(target_os = "linux")]
pub use linux::{COMMAND, SystemClipboard, serve};

#[cfg(target_os = "macos")]
pub use macos::SystemClipboard;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub use other::SystemClipboard;

pub const COPIES_PROMPT: bool = cfg!(any(target_os = "macos", target_os = "linux"));

#[derive(Debug)]
pub struct ClipboardError(String);

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
