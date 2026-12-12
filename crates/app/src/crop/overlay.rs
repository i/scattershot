use egui::{
    Color32, ColorImage, FontId, Pos2, Rect as ScreenRect, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};
use scattershot_core::{Point, Rect};

use crate::screenshot::Screenshot;

pub(super) struct PixelMapping {
    pub(super) screen: ScreenRect,
    pub(super) scale: f32,
    pub(super) bounds: Rect,
}

impl PixelMapping {
    pub(super) fn new(ui: &Ui, scale: f32, bounds: Rect) -> Self {
        let origin = ui.max_rect().min;
        let size = vec2(bounds.width(), bounds.height()) / scale;
        Self {
            screen: ScreenRect::from_min_size(origin, size),
            scale,
            bounds,
        }
    }

    pub(super) fn pixel(&self, point: Pos2) -> Point {
        let local = (point - self.screen.min) * self.scale;
        Point::new(local.x, local.y)
    }

    fn point(&self, pixel: Point) -> Pos2 {
        self.screen.min + vec2(pixel.x, pixel.y) / self.scale
    }

    fn rect(&self, pixels: Rect) -> ScreenRect {
        ScreenRect::from_min_max(self.point(pixels.min()), self.point(pixels.max()))
    }

    pub(super) fn paint_image(
        &self,
        ui: &Ui,
        texture: &mut Option<TextureHandle>,
        image: &Screenshot,
    ) {
        let texture = texture.get_or_insert_with(|| {
            ui.ctx().load_texture(
                &image.name,
                ColorImage::from_rgba_unmultiplied(
                    [image.width as usize, image.height as usize],
                    &image.rgba,
                ),
                TextureOptions::NEAREST,
            )
        });
        ui.painter().with_clip_rect(self.screen).image(
            texture.id(),
            self.screen,
            ScreenRect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    pub(super) fn paint_window(&self, ui: &Ui, rect: Rect) {
        ui.painter().with_clip_rect(self.screen).rect_filled(
            self.rect(rect),
            0,
            Color32::from_rgba_unmultiplied(100, 145, 205, 55),
        );
    }

    pub(super) fn paint_window_outline(&self, ui: &Ui, rect: Rect) {
        ui.painter().with_clip_rect(self.screen).rect_stroke(
            self.rect(rect),
            0,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(100, 145, 205, 200)),
            StrokeKind::Inside,
        );
    }

    pub(super) fn paint_drag(&self, ui: &Ui, rect: Rect, cursor: Pos2) {
        let painter = ui.painter().with_clip_rect(self.screen);
        let pixel = 1.0 / self.scale;
        painter.rect(
            self.rect(rect),
            0,
            Color32::from_rgba_unmultiplied(128, 128, 128, 72),
            Stroke::new(pixel, Color32::from_white_alpha(230)),
            StrokeKind::Inside,
        );
        let readout = format!("{} × {}", rect.width(), rect.height());
        let text = painter.layout_no_wrap(readout, FontId::monospace(12.0), Color32::WHITE);
        let size = text.size() + vec2(8.0, 4.0);
        let label = ScreenRect::from_min_size(
            pos2(
                (cursor.x + 12.0)
                    .min(self.screen.right() - size.x)
                    .max(self.screen.left()),
                (cursor.y + 12.0)
                    .min(self.screen.bottom() - size.y)
                    .max(self.screen.top()),
            ),
            size,
        );
        painter.rect_filled(label, 3, Color32::from_black_alpha(180));
        painter.galley(label.min + vec2(4.0, 2.0), text, Color32::WHITE);
    }
}
