//! Rasterizes annotations over a screenshot.
//!
//! The editor draws every piece of text through the same sprites this crate
//! makes for an export, so the text the user positions is the text the agent
//! sees, glyph for glyph.

mod composite;
mod sprite;
mod text;

pub use composite::composite;
pub use sprite::{badge, note_label, text_label};
pub use tiny_skia::Pixmap;
