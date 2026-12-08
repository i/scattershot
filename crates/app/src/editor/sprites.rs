use std::collections::HashMap;

use egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use scattershot_core::{
    Annotation, Color, Point, Rect, Shape, Size, Style, note_layout, text_origin,
};
use scattershot_render::Pixmap;

#[derive(Clone, PartialEq, Eq, Hash)]
enum SpriteKey {
    Text {
        text: String,
        color: Color,
        size_bits: u32,
    },
    NoteLabel {
        comment: String,
        color: Color,
        size_bits: u32,
    },
    Badge {
        number: u32,
        color: Color,
        size_bits: u32,
    },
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
    /// The sprites `annotation` shows, where the exporter will stamp them.
    pub fn place(
        &mut self,
        ctx: &Context,
        annotation: &Annotation,
        number: Option<u32>,
        image: Size,
    ) -> Vec<PlacedSprite> {
        let style = &annotation.style;
        match &annotation.shape {
            Shape::Text { origin, text } => {
                let key = SpriteKey::Text {
                    text: text.clone(),
                    color: style.color,
                    size_bits: style.size.to_bits(),
                };
                self.get(ctx, key, || scattershot_render::text_label(text, style))
                    .map(|(texture, size)| placed(texture, text_origin(*origin), size))
                    .into_iter()
                    .collect()
            }
            Shape::Note { target, comment } => {
                let number = number.expect("Document::numbered numbers every note");
                let label_key = SpriteKey::NoteLabel {
                    comment: comment.clone(),
                    color: style.color,
                    size_bits: style.size.to_bits(),
                };
                let label = self.get(ctx, label_key, || {
                    scattershot_render::note_label(comment, style)
                });
                let (badge_texture, badge_size) = self.badge(ctx, number, style);
                let layout = note_layout(*target, badge_size, label.map(|(_, size)| size), image);
                let mut sprites = vec![placed(badge_texture, layout.badge_origin, badge_size)];
                if let (Some((texture, size)), Some(origin)) = (label, layout.label_origin) {
                    sprites.push(placed(texture, origin, size));
                }
                sprites
            }
            Shape::Arrow { .. } | Shape::Box { .. } => Vec::new(),
        }
    }

    /// Frees the textures nothing placed since the last call.
    pub fn end_frame(&mut self) {
        self.entries
            .retain(|_, entry| std::mem::take(&mut entry.used));
    }

    fn badge(&mut self, ctx: &Context, number: u32, style: &Style) -> (TextureId, Size) {
        let key = SpriteKey::Badge {
            number,
            color: style.color,
            size_bits: style.size.to_bits(),
        };
        self.get(ctx, key, || Some(scattershot_render::badge(number, style)))
            .expect("a badge is never blank")
    }

    fn get(
        &mut self,
        ctx: &Context,
        key: SpriteKey,
        rasterize: impl FnOnce() -> Option<Pixmap>,
    ) -> Option<(TextureId, Size)> {
        let entry = self.entries.entry(key).or_insert_with(|| Entry {
            sprite: rasterize().map(|pixmap| upload(ctx, &pixmap)),
            used: false,
        });
        entry.used = true;
        entry
            .sprite
            .as_ref()
            .map(|(texture, size)| (texture.id(), *size))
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
