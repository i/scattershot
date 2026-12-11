use scattershot_core::{Annotation, Document, Layer, Rect};
use tiny_skia::{BlendMode, FilterQuality, Pixmap, PixmapPaint, Transform};

use crate::composite::draw_annotation;
use crate::element_mask;
use crate::fill::Background;
use crate::patch::Patch;
use crate::pixels::{Screenshot, size};
use crate::retype;

/// Crops a layer with transparent pixels outside its element's footprint.
pub fn layer_pixels(width: u32, height: u32, rgba: &[u8], source: Rect) -> Pixmap {
    cutout(Screenshot::new(width, height, rgba), source)
}

#[derive(Clone, Copy, Debug)]
pub enum Stamp<'a> {
    /// The background behind `layer`'s element, drawn at `target`: its
    /// source for a detected layer, or where a copy sat in a pasted card.
    Patch {
        layer: &'a Layer,
        target: Rect,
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
    /// A mark drawn over everything stamped before it.
    Annotation(&'a Annotation),
}

/// Source patches for changed detected layers that ride in nothing, then
/// every edit (detected layers, then copies) from the lowest rank up, with
/// annotations interleaved by rank: changed layers are drawn, and each drawn
/// layer is followed by patches where the layers riding in it no longer sit,
/// before any of those is drawn. A layer rides at the rank of the layer it
/// rides in, so patches never erase a layer drawn above its container.
pub fn after_stamps(document: &Document) -> Vec<Stamp<'_>> {
    ordered(document, true)
}

/// The stamps of `after_stamps`, with annotations only when `with_marks`.
fn ordered(document: &Document, with_marks: bool) -> Vec<Stamp<'_>> {
    let mut stamps: Vec<_> = document
        .changes()
        .filter(|(layer, _)| !document.is_copy(layer.id) && document.container(layer.id).is_none())
        .map(|(layer, _)| Stamp::Patch {
            layer,
            target: layer.source,
        })
        .collect();
    let mut groups = Vec::new();
    for (layer, edit) in document.edits() {
        let mut group = Vec::new();
        if document.is_change(layer, edit) && !edit.removed {
            let target = edit.target;
            group.push(match edit.text.as_deref() {
                Some(text) => Stamp::Retyped {
                    layer,
                    text,
                    target,
                },
                None => Stamp::Pixels { layer, target },
            });
        }
        if document.visible_place(layer.id).is_some() {
            group.extend(document.edits().filter_map(|(inner, inner_edit)| {
                if document.container(inner.id) != Some(layer.id) {
                    return None;
                }
                let rest = document.resting_place(inner.id)?;
                (inner_edit.removed || inner_edit.target != rest).then_some(Stamp::Patch {
                    layer: inner,
                    target: rest,
                })
            }));
        }
        groups.push((document.layer_rank(layer.id), group));
    }
    if document.has_raised_layers() {
        groups.sort_by_key(|&(rank, _)| rank);
    }
    let mut marks = document.stacked_marks().filter(|_| with_marks).peekable();
    for (rank, group) in groups {
        while let Some((_, annotation)) = marks.next_if(|&(mark, _)| mark < rank) {
            stamps.push(Stamp::Annotation(annotation));
        }
        stamps.extend(group);
    }
    stamps.extend(marks.map(|(_, annotation)| Stamp::Annotation(annotation)));
    stamps
}

/// Splits off the run of annotations at the end of `stamps`: what lies over
/// every layer drawn.
pub fn split_top_marks<'s, 'a>(stamps: &'s [Stamp<'a>]) -> (&'s [Stamp<'a>], &'s [Stamp<'a>]) {
    let cut = stamps
        .iter()
        .rposition(|stamp| !matches!(stamp, Stamp::Annotation(_)))
        .map_or(0, |last| last + 1);
    stamps.split_at(cut)
}

/// Applies layer edits without annotations or markers. Stamps read from the
/// original screenshot, including when layers are swapped.
pub fn after(document: &Document, rgba: &[u8]) -> Pixmap {
    render_stamps(document, rgba, &ordered(document, false))
}

/// Draws `stamps`, in order, over the screenshot. Stamps read from the
/// original screenshot, including when layers are swapped.
pub fn render_stamps(document: &Document, rgba: &[u8], stamps: &[Stamp<'_>]) -> Pixmap {
    let image = Screenshot::new(document.width(), document.height(), rgba);
    let mut pixmap = image.pixmap();
    draw_stamps(&mut pixmap, image, stamps);
    pixmap
}

/// Draws `stamps` over `pixmap`, reading layer pixels from `image`.
pub(crate) fn draw_stamps(pixmap: &mut Pixmap, image: Screenshot<'_>, stamps: &[Stamp<'_>]) {
    for &stamp in stamps {
        match stamp {
            Stamp::Patch { layer, target } if target == layer.source => {
                Patch::new(image, layer.source).apply(pixmap, layer.source)
            }
            Stamp::Patch { layer, target } => stamp_pixels(
                pixmap,
                &Patch::new(image, layer.source).cut_out(),
                target,
                BlendMode::SourceOver,
            ),
            Stamp::Pixels { layer, target } => stamp_pixels(
                pixmap,
                &cutout(image, layer.source),
                target,
                BlendMode::SourceOver,
            ),
            Stamp::Retyped {
                layer,
                text,
                target,
            } => stamp_pixels(
                pixmap,
                &retype::draw(image, layer, text, target),
                target,
                BlendMode::Source,
            ),
            Stamp::Annotation(annotation) => draw_annotation(pixmap, annotation),
        }
    }
}

fn cutout(image: Screenshot<'_>, source: Rect) -> Pixmap {
    let (width, height) = size(source);
    let background = Background::sample_ring(image, source);
    let mut sprite = image.crop(source.min().x as u32, source.min().y as u32, width, height);
    if let Some(coverage) = element_mask::coverage(image, source, &background) {
        element_mask::cut_out(&mut sprite, &coverage);
    }
    sprite
}

fn stamp_pixels(pixmap: &mut Pixmap, content: &Pixmap, target: Rect, blend_mode: BlendMode) {
    let (width, height) = size(target);
    let origin = target.min();
    let (x, y, transform, quality) = if width == content.width() && height == content.height() {
        (
            origin.x as i32,
            origin.y as i32,
            Transform::identity(),
            FilterQuality::Nearest,
        )
    } else {
        // Scaling must affect the sprite, not its destination offset.
        let transform = Transform::from_scale(
            width as f32 / content.width() as f32,
            height as f32 / content.height() as f32,
        )
        .post_translate(origin.x, origin.y);
        (0, 0, transform, FilterQuality::Bilinear)
    };
    pixmap.draw_pixmap(
        x,
        y,
        content.as_ref(),
        &PixmapPaint {
            blend_mode,
            quality,
            ..PixmapPaint::default()
        },
        transform,
        None,
    );
}
