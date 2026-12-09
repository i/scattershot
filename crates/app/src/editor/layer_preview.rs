use std::collections::HashMap;

use egui::{Context, Painter};
use scattershot_core::{Document, Layer, LayerId, Point, Rect, Size};
use scattershot_render::{Stamp, after_stamps, background_patch, layer_pixels, retyped_text};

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
        self.layers.retain(|id, _| document.edit(*id).is_some());
        self.prepare(ctx, screenshot, &stamps, resizing);
        self.base
            .get_or_insert_with(|| ImageTexture::screenshot(ctx, screenshot));
        let textures = || stamps.iter().map(|&stamp| self.cached_stamp(stamp));
        // Export replaces pixels rather than blending over them. Where a
        // later stamp is translucent, don't paint any earlier pixels behind it.
        let cuts: Vec<_> = textures()
            .filter(|(_, texture)| texture.translucent)
            .map(|(rect, _)| view.rect_to_screen(rect))
            .collect();
        let image = Rect::from_origin_size(Point::default(), document.size());
        self.base
            .as_ref()
            .expect("the base texture is cached")
            .paint(painter, view.rect_to_screen(image), cuts.iter().copied());
        let mut later_cuts = cuts.as_slice();
        for (rect, texture) in textures() {
            if texture.translucent {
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
                Stamp::Patch { layer } => {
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

    fn cached_stamp(&self, stamp: Stamp<'_>) -> (Rect, &ImageTexture) {
        let cached = |layer: &Layer| &self.layers[&layer.id];
        let (rect, texture) = match stamp {
            Stamp::Patch { layer } => (layer.source, cached(layer).patch.as_ref()),
            Stamp::Pixels { layer, target } => (target, cached(layer).original.as_ref()),
            Stamp::Retyped { layer, target, .. } => (
                target,
                cached(layer)
                    .replacement
                    .as_ref()
                    .map(|entry| &entry.texture),
            ),
        };
        (rect, texture.expect("every preview stamp is cached"))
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
