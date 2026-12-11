use std::collections::HashMap;

use egui::{Context, Painter};
use scattershot_core::{Annotation, Document, Layer, LayerId, Point, Rect, Size, Snapshot};
use scattershot_render::{
    Stamp, after_stamps, background_patch, layer_pixels, render_stamps, retyped_text,
    split_top_marks,
};

use super::image_texture::{ImageTexture, subtract};
use super::view::View;
use crate::screenshot::Screenshot;

struct Retyped {
    text: String,
    size: Size,
    texture: ImageTexture,
}

#[derive(Default)]
struct CachedLayer {
    patch: Option<ImageTexture>,
    original: Option<ImageTexture>,
    replacement: Option<Retyped>,
}

#[derive(Default)]
pub(super) struct LayerPreview {
    base: Option<ImageTexture>,
    base_has_alpha: Option<bool>,
    composited: Option<(Snapshot, ImageTexture)>,
    layers: HashMap<LayerId, CachedLayer>,
}

impl LayerPreview {
    /// Paints the screenshot and layers in stacking order. `paint_mark` draws
    /// one annotation with the painter it is given (possibly clipped).
    pub fn paint(
        &mut self,
        painter: &Painter,
        view: View,
        screenshot: &Screenshot,
        document: &Document,
        resizing: Option<(LayerId, Rect)>,
        paint_mark: &mut dyn FnMut(&Painter, &Annotation),
    ) {
        let ctx = painter.ctx();
        let stamps = after_stamps(document);
        let image = Rect::from_origin_size(Point::default(), document.size());
        let has_layers = stamps
            .iter()
            .any(|stamp| !matches!(stamp, Stamp::Annotation(_)));
        if has_layers
            && (stamps
                .iter()
                .any(|stamp| matches!(stamp, Stamp::Patch { target, .. } if *target == image))
                || *self.base_has_alpha.get_or_insert_with(|| {
                    screenshot
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|pixel| pixel[3] != 255)
                }))
        {
            // Coverage and screenshot alpha are independent. Let the renderer
            // clear covered pixels when the reconstructed backdrop itself is transparent.
            let (prefix, top) = split_top_marks(&stamps);
            if self
                .composited
                .as_ref()
                .is_none_or(|(cached, _)| !document.is_at(cached))
            {
                let pixmap = render_stamps(document, &screenshot.rgba, prefix);
                self.composited = Some((document.snapshot(), ImageTexture::layer(ctx, &pixmap)));
            }
            let (_, texture) = self
                .composited
                .as_ref()
                .expect("the composite texture is cached");
            texture.paint(painter, view.rect_to_screen(image), std::iter::empty());
            for stamp in top {
                if let Stamp::Annotation(annotation) = stamp {
                    paint_mark(painter, annotation);
                }
            }
            return;
        }
        self.composited = None;
        self.layers.retain(|id, _| document.edit(*id).is_some());
        self.prepare(ctx, screenshot, &stamps, resizing);
        self.base
            .get_or_insert_with(|| ImageTexture::screenshot(ctx, screenshot));
        // Only replacement text overwrites destination alpha. Layer cutouts
        // and feathered patches blend over the pixels already on the canvas.
        let cuts: Vec<_> = stamps
            .iter()
            .filter_map(|&stamp| self.cached_stamp(stamp))
            .filter(|(_, _, replaces_alpha)| *replaces_alpha)
            .map(|(rect, _, _)| view.rect_to_screen(rect))
            .collect();
        self.base
            .as_ref()
            .expect("the base texture is cached")
            .paint(painter, view.rect_to_screen(image), cuts.iter().copied());
        let mut later_cuts = cuts.as_slice();
        for &stamp in &stamps {
            if let Stamp::Annotation(annotation) = stamp {
                paint_clipped(painter, later_cuts, |painter| {
                    paint_mark(painter, annotation)
                });
                continue;
            }
            let (rect, texture, replaces_alpha) = self
                .cached_stamp(stamp)
                .expect("every layer stamp is cached");
            if replaces_alpha {
                later_cuts = &later_cuts[1..];
            }
            texture.paint(
                painter,
                view.rect_to_screen(rect),
                later_cuts.iter().copied(),
            );
        }
    }

    fn prepare(
        &mut self,
        ctx: &Context,
        screenshot: &Screenshot,
        stamps: &[Stamp<'_>],
        resizing: Option<(LayerId, Rect)>,
    ) {
        let Screenshot {
            width,
            height,
            rgba,
            ..
        } = screenshot;
        for &stamp in stamps {
            match stamp {
                Stamp::Patch { layer, .. } => {
                    let cached = self.layers.entry(layer.id).or_default();
                    cached.patch.get_or_insert_with(|| {
                        ImageTexture::layer(
                            ctx,
                            &background_patch(*width, *height, rgba, layer.source),
                        )
                    });
                }
                Stamp::Pixels { layer, .. } => {
                    let cached = self.layers.entry(layer.id).or_default();
                    cached.original.get_or_insert_with(|| {
                        ImageTexture::layer(ctx, &layer_pixels(*width, *height, rgba, layer.source))
                    });
                }
                Stamp::Retyped {
                    layer,
                    text,
                    target,
                } => {
                    // Stretch the previous raster during a resize; once settled,
                    // use the exact size that the exported text is fitted to.
                    let raster_target = resizing
                        .filter(|&(id, _)| id == layer.id)
                        .map_or(target, |(_, original)| original);
                    let cached = self.layers.entry(layer.id).or_default();
                    cached.retype(ctx, screenshot, layer, text, raster_target);
                }
                Stamp::Annotation(_) => {}
            }
        }
    }

    fn cached_stamp(&self, stamp: Stamp<'_>) -> Option<(Rect, &ImageTexture, bool)> {
        let cached = |layer: &Layer| &self.layers[&layer.id];
        let (rect, texture) = match stamp {
            Stamp::Patch { layer, target } => (target, cached(layer).patch.as_ref()),
            Stamp::Pixels { layer, target } => (target, cached(layer).original.as_ref()),
            Stamp::Retyped { layer, target, .. } => (
                target,
                cached(layer)
                    .replacement
                    .as_ref()
                    .map(|entry| &entry.texture),
            ),
            Stamp::Annotation(_) => return None,
        };
        let texture = texture.expect("every preview stamp is cached");
        let replaces_alpha = matches!(stamp, Stamp::Retyped { .. }) && texture.translucent;
        Some((rect, texture, replaces_alpha))
    }
}

/// Runs `paint` over the clip area minus later replacement text, so marks
/// beneath an alpha-replacing stamp are erased there like the exporter does.
fn paint_clipped(painter: &Painter, cuts: &[egui::Rect], mut paint: impl FnMut(&Painter)) {
    let clip = painter.clip_rect();
    let mut cuts = cuts
        .iter()
        .filter(|cut| clip.intersect(**cut).is_positive());
    let Some(&first) = cuts.next() else {
        paint(painter);
        return;
    };
    let mut visible = vec![clip];
    for &cut in std::iter::once(&first).chain(cuts) {
        subtract(&mut visible, cut);
    }
    for piece in visible {
        paint(&painter.with_clip_rect(piece));
    }
}

impl CachedLayer {
    fn retype(
        &mut self,
        ctx: &Context,
        screenshot: &Screenshot,
        layer: &Layer,
        text: &str,
        target: Rect,
    ) {
        let size = Size::new(target.width(), target.height());
        if self
            .replacement
            .as_ref()
            .is_none_or(|cached| cached.text != text || cached.size != size)
        {
            let Screenshot {
                width,
                height,
                rgba,
                ..
            } = screenshot;
            let pixmap = retyped_text(*width, *height, rgba, layer, text, target);
            self.replacement = Some(Retyped {
                text: text.into(),
                size,
                texture: ImageTexture::layer(ctx, &pixmap),
            });
        }
    }
}
