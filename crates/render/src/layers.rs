use scattershot_core::{Document, Layer, Rect};
use tiny_skia::{BlendMode, FilterQuality, Pixmap, PixmapPaint, Transform};

use crate::fill::Background;
use crate::pixels::{Screenshot, copy_pixels, size};
use crate::retype;

/// Crops the source's whole pixels and converts them from straight RGBA.
pub fn layer_pixels(width: u32, height: u32, rgba: &[u8], source: Rect) -> Pixmap {
    crop(Screenshot::new(width, height, rgba), source)
}

#[derive(Clone, Copy, Debug)]
pub enum Stamp<'a> {
    Patch {
        layer: &'a Layer,
    },
    Pixels {
        layer: &'a Layer,
        target: Rect,
    },
    Retyped {
        layer: &'a Layer,
        text: &'a str,
        target: Rect,
    },
}

/// Detected source patches, then surviving contents in document edit order
/// (detected layers, then copies). Patches must not erase moved contents.
pub fn after_stamps(document: &Document) -> Vec<Stamp<'_>> {
    let edits = document.edits();
    let mut stamps = Vec::with_capacity(edits.size_hint().0 * 2);
    stamps.extend(
        edits
            .take_while(|(layer, _)| !document.is_copy(layer.id))
            .map(|(layer, _)| Stamp::Patch { layer }),
    );
    stamps.extend(
        document
            .edits()
            .filter(|(_, edit)| !edit.removed)
            .map(|(layer, edit)| {
                let target = edit.target;
                match edit.text.as_deref() {
                    Some(text) => Stamp::Retyped {
                        layer,
                        text,
                        target,
                    },
                    None => Stamp::Pixels { layer, target },
                }
            }),
    );
    stamps
}

/// Applies layer edits without annotations or markers. Stamps read from the
/// original screenshot, including when layers are swapped.
pub fn after(document: &Document, rgba: &[u8]) -> Pixmap {
    let image = Screenshot::new(document.width(), document.height(), rgba);
    let mut pixmap = image.pixmap();
    for stamp in after_stamps(document) {
        let (pixels, target) = match stamp {
            Stamp::Patch { layer } => {
                let source = layer.source;
                let (width, height) = size(source);
                let background = Background::sample_ring(image, source);
                (background.rasterize(width, height), source)
            }
            Stamp::Pixels { layer, target } => (crop(image, layer.source), target),
            Stamp::Retyped {
                layer,
                text,
                target,
            } => (retype::draw(image, layer.source, text, target), target),
        };
        replace(&mut pixmap, &pixels, target);
    }
    pixmap
}

fn crop(image: Screenshot<'_>, source: Rect) -> Pixmap {
    let (width, height) = size(source);
    image.crop(source.min().x as u32, source.min().y as u32, width, height)
}

fn replace(pixmap: &mut Pixmap, content: &Pixmap, target: Rect) {
    let (width, height) = size(target);
    let origin = target.min();
    if width == content.width() && height == content.height() {
        copy_pixels(pixmap, content, origin.x as i32, origin.y as i32);
        return;
    }
    // Scaling must affect the sprite, not its destination offset.
    let transform = Transform::from_scale(
        width as f32 / content.width() as f32,
        height as f32 / content.height() as f32,
    )
    .post_translate(origin.x, origin.y);
    pixmap.draw_pixmap(
        0,
        0,
        content.as_ref(),
        &PixmapPaint {
            blend_mode: BlendMode::Source,
            quality: FilterQuality::Bilinear,
            ..PixmapPaint::default()
        },
        transform,
        None,
    );
}
