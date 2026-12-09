use std::collections::HashMap;

use egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use scattershot_core::{Annotation, Color, Point, Rect, Shape, Size, text_origin};
use scattershot_render::Pixmap;

#[derive(Clone, PartialEq, Eq, Hash)]
struct SpriteKey {
    text: String,
    color: Color,
    size_bits: u32,
}

struct Entry {
    /// `None` for blank text, which has nothing to draw.
    sprite: Option<(TextureHandle, Size)>,
    used: bool,
}

/// A sprite placed in image pixels.
#[derive(Clone, Copy)]
pub(super) struct PlacedSprite {
    pub texture: TextureId,
    pub rect: Rect,
}

/// Textures for the text of marks, rasterized by the exporter's own code and
/// keyed by what they show. Typing re-rasterizes one label a keystroke;
/// everything else is reused across frames.
#[derive(Default)]
pub(super) struct Sprites {
    entries: HashMap<SpriteKey, Entry>,
}

impl Sprites {
    /// Where the exporter will stamp this mark's text in image pixels.
    pub fn place(&mut self, ctx: &Context, annotation: &Annotation) -> Option<PlacedSprite> {
        let Shape::Text { origin, text } = &annotation.shape else {
            return None;
        };
        let style = &annotation.style;
        let key = SpriteKey {
            text: text.clone(),
            color: style.color,
            size_bits: style.size.to_bits(),
        };
        let entry = self.entries.entry(key).or_insert_with(|| Entry {
            sprite: scattershot_render::text_label(text, style).map(|pixmap| upload(ctx, &pixmap)),
            used: false,
        });
        entry.used = true;
        entry
            .sprite
            .as_ref()
            .map(|(texture, size)| placed(texture.id(), text_origin(*origin), *size))
    }

    /// Frees textures not placed this frame.
    pub fn end_frame(&mut self) {
        self.entries
            .retain(|_, entry| std::mem::take(&mut entry.used));
    }
}

/// Callers pass a top-left origin on whole image pixels to match the export.
fn placed(texture: TextureId, origin: Point, size: Size) -> PlacedSprite {
    PlacedSprite {
        texture,
        rect: Rect::from_origin_size(origin, size),
    }
}

fn upload(ctx: &Context, pixmap: &Pixmap) -> (TextureHandle, Size) {
    let image = ColorImage::from_rgba_premultiplied(
        [pixmap.width() as usize, pixmap.height() as usize],
        pixmap.data(),
    );
    let texture = ctx.load_texture("sprite", image, TextureOptions::LINEAR);
    (
        texture,
        Size::new(pixmap.width() as f32, pixmap.height() as f32),
    )
}
