use std::collections::HashMap;

use egui::{Context, Painter};
use scattershot_core::{Document, Layer, LayerId, Point, Rect, Size, Snapshot};
use scattershot_render::{
    Stamp, after, after_stamps, background_patch, layer_pixels, retyped_text,
};

use super::image_texture::ImageTexture;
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
    pub fn paint(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        view: View,
        screenshot: &Screenshot,
        document: &Document,
        resizing: Option<(LayerId, Rect)>,
    ) {
        let stamps = after_stamps(document);
        let image = Rect::from_origin_size(Point::default(), document.size());
        if !stamps.is_empty()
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
            if self
                .composited
                .as_ref()
                .is_none_or(|(cached, _)| !document.is_at(cached))
            {
                let pixmap = after(document, &screenshot.rgba);
                self.composited = Some((document.snapshot(), ImageTexture::layer(ctx, &pixmap)));
            }
            let (_, texture) = self
                .composited
                .as_ref()
                .expect("the composite texture is cached");
            texture.paint(painter, view.rect_to_screen(image), std::iter::empty());
            return;
        }
        self.composited = None;
        self.layers.retain(|id, _| document.edit(*id).is_some());
        self.prepare(ctx, screenshot, &stamps, resizing);
        self.base
            .get_or_insert_with(|| ImageTexture::screenshot(ctx, screenshot));
        let textures = || stamps.iter().map(|&stamp| self.cached_stamp(stamp));
        // Only replacement text overwrites destination alpha. Layer cutouts
        // and feathered patches blend over the pixels already on the canvas.
        let cuts: Vec<_> = textures()
            .filter(|(_, _, replaces_alpha)| *replaces_alpha)
            .map(|(rect, _, _)| view.rect_to_screen(rect))
            .collect();
        self.base
            .as_ref()
            .expect("the base texture is cached")
            .paint(painter, view.rect_to_screen(image), cuts.iter().copied());
        let mut later_cuts = cuts.as_slice();
        for (rect, texture, replaces_alpha) in textures() {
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
            }
        }
    }

    fn cached_stamp(&self, stamp: Stamp<'_>) -> (Rect, &ImageTexture, bool) {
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
        };
        let texture = texture.expect("every preview stamp is cached");
        let replaces_alpha = matches!(stamp, Stamp::Retyped { .. }) && texture.translucent;
        (rect, texture, replaces_alpha)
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
