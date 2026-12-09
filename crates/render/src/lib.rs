//! Rasterizes annotations and layer edits over a screenshot.
//!
//! The editor draws every piece of text through the same sprites this crate
//! makes for an export, so the text the user positions is the text the agent
//! sees, glyph for glyph.

mod comparison;
mod composite;
mod fill;
mod layers;
mod pixels;
mod retype;
mod sprite;
mod text;

pub use comparison::{CHANGE_COLOR, output};
pub use composite::composite;
pub use fill::background_patch;
pub use layers::{Stamp, after, after_stamps, layer_pixels};
pub use retype::retyped_text;
pub use sprite::{badge, note_label, text_label, text_label_size};
pub use tiny_skia::Pixmap;
