use egui::{
    Button, Color32, ColorImage, CornerRadius, Frame, Layout, Pos2, Rect as ScreenRect, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2, pos2, vec2,
};
use scattershot_core::{Point, Rect};

use super::{Action, gesture};
use crate::screenshot::Screenshot;

pub(super) fn install_shortcut_font(ctx: &egui::Context) {
    // The default UI font does not draw the Return and Command symbols.
    ctx.add_font(egui::FontInsert {
        name: "Inter shortcuts".into(),
        data: egui::FontData::from_static(include_bytes!(
            "../../../render/fonts/Inter-SemiBold.ttf"
        )),
        families: vec![egui::InsertFontFamily {
            family: egui::FontFamily::Proportional,
            priority: egui::FontPriority::Lowest,
        }],
    });
}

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

    pub(super) fn paint(
        &self,
        ui: &Ui,
        texture: &mut Option<TextureHandle>,
        image: &Screenshot,
        highlight: Option<Rect>,
        selected: bool,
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
        let painter = ui.painter().with_clip_rect(self.screen);
        painter.image(
            texture.id(),
            self.screen,
            ScreenRect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let dim = Color32::from_black_alpha(102);
        if let Some(highlight) = highlight {
            let rect = self.rect(highlight);
            let ScreenRect { min, max } = self.screen;
            for shaded in [
                ScreenRect::from_min_max(min, pos2(max.x, rect.top())),
                ScreenRect::from_min_max(pos2(min.x, rect.bottom()), max),
                ScreenRect::from_min_max(pos2(min.x, rect.top()), rect.left_bottom()),
                ScreenRect::from_min_max(rect.right_top(), pos2(max.x, rect.bottom())),
            ] {
                painter.rect_filled(shaded, CornerRadius::ZERO, dim);
            }
            let accent = ui.visuals().selection.stroke.color;
            painter.rect_stroke(
                rect,
                CornerRadius::ZERO,
                Stroke::new(2.0, accent),
                StrokeKind::Inside,
            );
            if selected {
                for handle in gesture::handles(highlight) {
                    painter.rect_filled(
                        ScreenRect::from_center_size(self.point(handle.point), Vec2::splat(6.0)),
                        CornerRadius::same(1),
                        accent,
                    );
                }
            }
        } else {
            painter.rect_filled(self.screen, CornerRadius::ZERO, dim);
        }
    }

    pub(super) fn label(&self, ui: &mut Ui, rect: Rect, label: &str, has_actions: bool) {
        let rect = self.rect(rect);
        let margin = 4.0;
        let text = egui::WidgetText::from(egui::RichText::new(label).color(Color32::WHITE));
        let galley = text.into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (self.screen.width() - 2.0 * margin).max(0.0),
            egui::TextStyle::Small,
        );
        let size = galley.size() + Vec2::splat(2.0 * margin);
        let above = rect.top() - size.y - margin;
        let position = pos2(
            (rect.left() + margin).min(self.screen.right() - size.x),
            if above >= self.screen.top() && (!has_actions || self.actions_fit_below(rect)) {
                above
            } else {
                (rect.top() + margin).min(self.screen.bottom() - size.y)
            },
        );
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("crop-label")
                .max_rect(ScreenRect::from_min_size(position, size)),
            |ui| {
                Frame::new()
                    .fill(Color32::from_black_alpha(218))
                    .corner_radius(4)
                    .inner_margin(margin)
                    .show(ui, |ui| ui.add(egui::Label::new(galley)));
            },
        );
    }

    fn actions_fit_below(&self, rect: ScreenRect) -> bool {
        rect.bottom() + 34.0 <= self.screen.bottom()
    }

    pub(super) fn actions(&self, ui: &mut Ui, rect: Rect) -> Option<Action> {
        let rect = self.rect(rect);
        let left = (rect.center().x - 67.0).clamp(
            self.screen.left(),
            (self.screen.right() - 134.0).max(self.screen.left()),
        );
        let top = if self.actions_fit_below(rect) {
            rect.bottom() + 5.0
        } else {
            (rect.top() - 34.0).max(self.screen.top())
        };
        let action_rect = ScreenRect::from_min_size(pos2(left, top), vec2(134.0, 29.0));
        ui.scope_builder(
            UiBuilder::new()
                .id_salt("crop-actions")
                .max_rect(action_rect)
                .layout(Layout::left_to_right(egui::Align::Center)),
            |ui| {
                Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .stroke(Stroke::new(
                        1.0,
                        ui.visuals().widgets.noninteractive.bg_stroke.color,
                    ))
                    .corner_radius(5)
                    .inner_margin(4)
                    .show(ui, |ui| {
                        if ui.add(Button::new("Edit ↵")).clicked() {
                            Some(Action::Edit)
                        } else if ui.add(Button::new("Copy ⌘C")).clicked() {
                            Some(Action::Copy)
                        } else {
                            None
                        }
                    })
                    .inner
            },
        )
        .inner
    }
}
