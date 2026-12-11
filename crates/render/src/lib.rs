//! Rasterizes annotations and layer edits over a screenshot.
//!
//! The editor draws every piece of text through the same sprites this crate
//! makes for an export, so the text the user positions is the text the agent
//! sees, glyph for glyph.

mod comparison;
mod composite;
mod element_mask;
mod fill;
mod layers;
mod patch;
mod pixels;
mod retype;
mod sprite;
mod text;

pub use comparison::{CHANGE_COLOR, output};
pub use composite::composite;
pub use layers::{Stamp, after, after_stamps, layer_pixels, render_stamps, split_top_marks};
pub use patch::background_patch;
pub use retype::{RetypedRun, retyped_runs, retyped_text, retyped_text_placement};
pub use sprite::{text_label, text_label_placement, text_label_size};
pub use text::{TextFace, TextPlacement};
pub use tiny_skia::Pixmap;
