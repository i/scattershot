use egui::{
    Color32, ColorImage, Context, Painter, Rect, TextureFilter, TextureHandle, TextureOptions, pos2,
};
use scattershot_render::Pixmap;

use crate::screenshot::Screenshot;

pub(super) const FULL_UV: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Even one layer may exceed the GPU's largest texture on a full-page capture.
pub(super) struct ImageTexture {
    tiles: Vec<(TextureHandle, Rect)>,
    pub translucent: bool,
}

impl ImageTexture {
    pub fn screenshot(ctx: &Context, screenshot: &Screenshot) -> Self {
        Self::upload(
            ctx,
            screenshot.width,
            screenshot.height,
            &screenshot.rgba,
            ColorImage::from_rgba_unmultiplied,
            TextureOptions {
                // Zoomed in, a designer inspects pixels, so they stay sharp.
                magnification: TextureFilter::Nearest,
                mipmap_mode: Some(TextureFilter::Linear),
                ..TextureOptions::LINEAR
            },
        )
    }

    pub fn layer(ctx: &Context, pixmap: &Pixmap) -> Self {
        let mut texture = Self::upload(
            ctx,
            pixmap.width(),
            pixmap.height(),
            pixmap.data(),
            ColorImage::from_rgba_premultiplied,
            TextureOptions::LINEAR,
        );
        texture.translucent = pixmap.pixels().iter().any(|pixel| pixel.alpha() != 255);
        texture
    }

    fn upload(
        ctx: &Context,
        width: u32,
        height: u32,
        rgba: &[u8],
        color_image: fn([usize; 2], &[u8]) -> ColorImage,
        options: TextureOptions,
    ) -> Self {
        let tile_side = ctx.input(|input| input.max_texture_side) as u32;
        let row_bytes = width as usize * 4;
        let mut tiles = Vec::new();
        let mut tile_pixels = Vec::new();
        for top in (0..height).step_by(tile_side as usize) {
            for left in (0..width).step_by(tile_side as usize) {
                let tile_width = tile_side.min(width - left);
                let tile_height = tile_side.min(height - top);
                let bytes = if tile_width == width {
                    &rgba[top as usize * row_bytes..(top + tile_height) as usize * row_bytes]
                } else {
                    tile_pixels.clear();
                    for row in top..top + tile_height {
                        let start = row as usize * row_bytes + left as usize * 4;
                        tile_pixels
                            .extend_from_slice(&rgba[start..start + tile_width as usize * 4]);
                    }
                    &tile_pixels
                };
                let image = color_image([tile_width as usize, tile_height as usize], bytes);
                let texture = ctx.load_texture("image tile", image, options);
                let relative = |x, y| pos2(x as f32 / width as f32, y as f32 / height as f32);
                let tile = Rect::from_min_max(
                    relative(left, top),
                    relative(left + tile_width, top + tile_height),
                );
                tiles.push((texture, tile));
            }
        }
        Self {
            tiles,
            translucent: false,
        }
    }

    pub fn paint(
        &self,
        painter: &Painter,
        destination: Rect,
        cutouts: impl Iterator<Item = Rect> + Clone,
    ) {
        for (texture, tile) in &self.tiles {
            let rect = Rect::from_min_max(
                destination.lerp_inside(tile.min.to_vec2()),
                destination.lerp_inside(tile.max.to_vec2()),
            );
            let mut cuts = cutouts
                .clone()
                .filter(|cut| rect.intersect(*cut).is_positive());
            let Some(first) = cuts.next() else {
                painter.image(texture.id(), rect, FULL_UV, Color32::WHITE);
                continue;
            };
            let mut visible = vec![rect];
            for cut in std::iter::once(first).chain(cuts) {
                subtract(&mut visible, cut);
            }
            for piece in visible {
                let uv = |point: egui::Pos2| {
                    let offset = point - rect.min;
                    pos2(offset.x / rect.width(), offset.y / rect.height())
                };
                painter.image(
                    texture.id(),
                    piece,
                    Rect::from_min_max(uv(piece.min), uv(piece.max)),
                    Color32::WHITE,
                );
            }
        }
    }
}

pub(super) fn subtract(visible: &mut Vec<Rect>, cut: Rect) {
    // Walking backward leaves any newly split pieces out of this iteration.
    for index in (0..visible.len()).rev() {
        let overlap = visible[index].intersect(cut);
        if !overlap.is_positive() {
            continue;
        }
        let rect = visible.swap_remove(index);
        let pieces = [
            Rect::from_min_max(rect.min, pos2(rect.max.x, overlap.min.y)),
            Rect::from_min_max(pos2(rect.min.x, overlap.max.y), rect.max),
            Rect::from_min_max(
                pos2(rect.min.x, overlap.min.y),
                pos2(overlap.min.x, overlap.max.y),
            ),
            Rect::from_min_max(
                pos2(overlap.max.x, overlap.min.y),
                pos2(rect.max.x, overlap.max.y),
            ),
        ];
        visible.extend(pieces.into_iter().filter(Rect::is_positive));
    }
}
