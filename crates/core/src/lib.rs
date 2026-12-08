//! The annotation document and what it exports, independent of any UI or platform.
//!
//! Every coordinate is in pixels of the screenshot being annotated, origin top-left.

mod annotation;
mod color;
mod document;
mod geometry;
mod layer;
mod layout;
mod prompt;
mod spec;

pub use annotation::{Annotation, AnnotationId, NoteTarget, Shape, Style};
pub use color::Color;
pub use document::{Document, Snapshot};
pub use geometry::{Point, Rect, Size, distance_to_segment};
pub use layer::{Layer, LayerEdit, LayerId, LayerKind, change_label};
pub use layout::{ArrowGeometry, NoteLayout, arrow_geometry, note_layout, text_origin};
pub use prompt::{SavedFiles, prompt_markdown};
pub use spec::{
    ChangeSpec, ImageSpec, LayerSpec, MarkSpec, NoteSpec, PixelPoint, PixelRect, Spec, TargetSpec,
};
