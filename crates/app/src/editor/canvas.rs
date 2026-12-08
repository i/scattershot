//! Drawing the screenshot and its marks on screen. The vector parts follow
//! the same geometry as the exporter; the text parts are its own sprites.

use egui::{
    Color32, ColorImage, Context, Painter, Rect, Shape as EguiShape, Stroke, StrokeKind,
    TextureFilter, TextureHandle, TextureOptions, pos2,
};
use scattershot_core::{Annotation, Color, NoteTarget, Point, Shape, arrow_geometry};

use super::Editor;
use super::gesture;
use super::sprites::PlacedSprite;
use super::view::View;
use crate::screenshot::Screenshot;

pub(super) const SELECTION_COLOR: Color32 = Color32::from_rgb(10, 132, 255);
pub(super) const HANDLE_RADIUS: f32 = 5.0;

const CANVAS_BACKGROUND: Color32 = Color32::from_gray(38);
const FULL_UV: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

impl Editor {
    pub(super) fn paint(&mut self, ctx: &Context, painter: &Painter, rect: Rect) {
        let view = self.viewport.view();
        painter.rect_filled(rect, 0.0, CANVAS_BACKGROUND);
        self.base
            .get_or_insert_with(|| BaseImage::upload(ctx, &self.screenshot))
            .paint(painter, &view);

        let image = self.document.size();
        let mut selection = None;
        for (annotation, number) in self.document.numbered() {
            let sprites = self.sprites.place(ctx, annotation, number, image);
            paint_annotation(painter, &view, annotation, &sprites);
            if self.selection == Some(annotation.id) {
                let bounds = view.rect_to_screen(gesture::bounds(annotation, &sprites));
                let handles = gesture::handles(annotation);
                selection = Some((bounds, handles));
            }
        }
        if let Some((bounds, handles)) = selection {
            paint_selection(
                painter,
                bounds,
                handles.into_iter().map(|(_, point)| view.to_screen(point)),
            );
        }
    }
}

/// The screenshot as textures, tiled because one may exceed the GPU's
/// largest texture: a scrolled full-page capture is often taller than 8192.
pub(super) struct BaseImage {
    tiles: Vec<(TextureHandle, scattershot_core::Rect)>,
}

impl BaseImage {
    pub fn upload(ctx: &Context, screenshot: &Screenshot) -> Self {
        let tile_side = ctx.input(|input| input.max_texture_side) as u32;
        let options = TextureOptions {
            // Zoomed in, a designer inspects pixels, so they stay sharp.
            magnification: TextureFilter::Nearest,
            minification: TextureFilter::Linear,
            mipmap_mode: Some(TextureFilter::Linear),
            ..TextureOptions::LINEAR
        };

        let mut tiles = Vec::new();
        for top in (0..screenshot.height).step_by(tile_side as usize) {
            for left in (0..screenshot.width).step_by(tile_side as usize) {
                let width = tile_side.min(screenshot.width - left);
                let height = tile_side.min(screenshot.height - top);
                let image = ColorImage::from_rgba_unmultiplied(
                    [width as usize, height as usize],
                    &tile_pixels(screenshot, left, top, width, height),
                );
                let texture = ctx.load_texture(format!("screenshot-{left}-{top}"), image, options);
                let origin = Point::new(left as f32, top as f32);
                let corner = Point::new((left + width) as f32, (top + height) as f32);
                tiles.push((
                    texture,
                    scattershot_core::Rect::from_corners(origin, corner),
                ));
            }
        }
        Self { tiles }
    }

    pub fn paint(&self, painter: &Painter, view: &View) {
        for (texture, rect) in &self.tiles {
            painter.image(
                texture.id(),
                view.rect_to_screen(*rect),
                FULL_UV,
                Color32::WHITE,
            );
        }
    }
}

fn tile_pixels(screenshot: &Screenshot, left: u32, top: u32, width: u32, height: u32) -> Vec<u8> {
    let row_bytes = screenshot.width as usize * 4;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for row in top..top + height {
        let start = row as usize * row_bytes + left as usize * 4;
        pixels.extend_from_slice(&screenshot.rgba[start..start + width as usize * 4]);
    }
    pixels
}

fn paint_annotation(
    painter: &Painter,
    view: &View,
    annotation: &Annotation,
    sprites: &[PlacedSprite],
) {
    let style = &annotation.style;
    let color = color32(style.color);
    let stroke = Stroke::new(view.length_to_screen(style.size), color);
    match &annotation.shape {
        Shape::Arrow { from, to } => {
            let geometry = arrow_geometry(*from, *to, style);
            let tail = view.to_screen(*from);
            painter.line_segment([tail, view.to_screen(geometry.shaft_end)], stroke);
            // The exporter strokes the shaft with a round cap; egui's segments
            // are butt-ended, so the cap is drawn as a disc.
            painter.circle_filled(tail, stroke.width / 2.0, color);
            painter.add(EguiShape::convex_polygon(
                geometry
                    .head
                    .iter()
                    .map(|point| view.to_screen(*point))
                    .collect(),
                color,
                Stroke::NONE,
            ));
        }
        Shape::Box { rect } => {
            painter.rect_stroke(view.rect_to_screen(*rect), 0.0, stroke, StrokeKind::Middle);
        }
        Shape::Note {
            target: NoteTarget::Region(rect),
            ..
        } => {
            painter.rect_stroke(view.rect_to_screen(*rect), 0.0, stroke, StrokeKind::Middle);
        }
        Shape::Note { .. } | Shape::Text { .. } => {}
    }

    for sprite in sprites {
        painter.image(
            sprite.texture,
            view.rect_to_screen(sprite.rect),
            FULL_UV,
            Color32::WHITE,
        );
    }
}

fn paint_selection(painter: &Painter, bounds: Rect, handles: impl Iterator<Item = egui::Pos2>) {
    painter.rect_stroke(
        bounds.expand(4.0),
        2.0,
        Stroke::new(1.0, SELECTION_COLOR),
        StrokeKind::Outside,
    );
    for handle in handles {
        painter.circle_filled(handle, HANDLE_RADIUS, Color32::WHITE);
        painter.circle_stroke(handle, HANDLE_RADIUS, Stroke::new(1.5, SELECTION_COLOR));
    }
}

pub(super) fn color32(color: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}
