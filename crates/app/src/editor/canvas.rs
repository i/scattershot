//! Drawing the screenshot and its marks on screen. The vector parts follow
//! the same geometry as the exporter; the text parts are its own sprites.

use egui::{Color32, Context, Painter, Rect, Shape as EguiShape, Stroke, StrokeKind};
use scattershot_core::{Annotation, Color, Point, Shape, arrow_geometry, smooth_stroke};

use super::gesture::{self, ActiveGesture};
use super::guides::GuideLines;
use super::image_texture::FULL_UV;
use super::sprites::PlacedSprite;
use super::tool::Tool;
use super::view::View;
use super::{Editor, Selection, layers};

pub(super) const SELECTION_COLOR: Color32 = Color32::from_rgb(10, 132, 255);
pub(super) const HANDLE_RADIUS: f32 = 5.0;

const CANVAS_BACKGROUND: Color32 = Color32::from_gray(38);

const GUIDE_COLOR: Color32 = Color32::from_rgb(255, 46, 154);

impl Editor {
    pub(super) fn paint(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        rect: Rect,
        hover: Option<Point>,
    ) {
        let view = self.viewport.view();
        painter.rect_filled(rect, 0.0, CANVAS_BACKGROUND);
        let resizing = match &self.gesture {
            Some(ActiveGesture::Layer(drag)) => drag.resize_original(),
            _ => None,
        };
        self.layer_preview.paint(
            ctx,
            painter,
            view,
            &self.screenshot,
            &self.document,
            resizing,
        );

        let mut selection = None;
        for annotation in self.document.annotations() {
            let sprite = self.sprites.place(ctx, annotation);
            paint_annotation(painter, &view, annotation, sprite);
            if self.selection == Some(Selection::Mark(annotation.id)) {
                let bounds = view.rect_to_screen(gesture::bounds(annotation, sprite));
                let handles = if let Some(sprite) = sprite {
                    gesture::corner_handles(sprite.rect).collect()
                } else {
                    gesture::handles(annotation)
                };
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
        if self.tool == Tool::Layers {
            self.paint_layer_selection(painter, view, hover);
            if self.smart_guides
                && let Some(ActiveGesture::Layer(drag)) = &self.gesture
            {
                paint_guides(painter, view, drag.guides());
            }
        }
    }

    fn paint_layer_selection(&self, painter: &Painter, view: View, hover: Option<Point>) {
        let selected = self.selected_layers();
        if let Some(id) = hover.and_then(|point| layers::hit(&self.document, point))
            && !selected.contains(&id)
        {
            let layer = self.document.layer(id).expect("the hovered layer exists");
            let rect =
                layers::visible_rect(&self.document, layer).expect("the hovered layer is visible");
            painter.rect_stroke(
                view.rect_to_screen(rect),
                0.0,
                Stroke::new(1.0, SELECTION_COLOR),
                StrokeKind::Middle,
            );
        }
        let mut group_bounds = Rect::NOTHING;
        for &id in selected {
            let layer = self.document.layer(id).expect("the selected layer exists");
            let rect =
                layers::visible_rect(&self.document, layer).expect("the selected layer is visible");
            let bounds = view.rect_to_screen(rect);
            group_bounds = group_bounds.union(bounds);
            let handles = (selected.len() == 1 && self.document.is_editable(id)).then_some(rect);
            paint_selection(
                painter,
                bounds,
                handles
                    .into_iter()
                    .flat_map(|rect| rect.corners())
                    .map(|point| view.to_screen(point)),
            );
        }
        if selected.len() > 1 {
            paint_selection(painter, group_bounds, std::iter::empty());
        }
    }
}

fn paint_guides(painter: &Painter, view: View, guides: &GuideLines) {
    let stroke = Stroke::new(1.0, GUIDE_COLOR);
    let pixels_per_point = painter.ctx().pixels_per_point();
    let half_stroke = stroke.width * pixels_per_point * 0.5;
    let align = |point: f32| {
        ((point * pixels_per_point - half_stroke).round() + half_stroke) / pixels_per_point
    };
    for line in guides.iter().flatten() {
        let [mut start, mut end] = line.map(|point| view.to_screen(point));
        if start.x == end.x {
            start.x = align(start.x);
            end.x = start.x;
        } else {
            start.y = align(start.y);
            end.y = start.y;
        }
        painter.line_segment([start, end], stroke);
    }
}

fn paint_annotation(
    painter: &Painter,
    view: &View,
    annotation: &Annotation,
    sprite: Option<PlacedSprite>,
) {
    let style = &annotation.style;
    let color = match annotation.shape {
        Shape::Rect { .. } | Shape::Ellipse { .. } => style.color.with_alpha(255),
        _ => style.color,
    };
    let color = color32(color);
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
        Shape::Rect { rect, filled } => {
            let bounds = view.rect_to_screen(*rect);
            if *filled {
                painter.rect_filled(bounds, 0.0, color);
            } else {
                painter.rect_stroke(bounds, 0.0, stroke, StrokeKind::Middle);
            }
        }
        Shape::Ellipse { rect, filled } => {
            let bounds = view.rect_to_screen(*rect);
            let radius = bounds.size() / 2.0;
            painter.add(if *filled {
                EguiShape::ellipse_filled(bounds.center(), radius, color)
            } else {
                EguiShape::ellipse_stroke(bounds.center(), radius, stroke)
            });
        }
        Shape::Stroke { points } => {
            if let [first, .., last] = points.as_slice() {
                painter.add(EguiShape::line(
                    smooth_stroke(points)
                        .map(|point| view.to_screen(point))
                        .collect(),
                    stroke,
                ));
                painter.circle_filled(view.to_screen(*first), stroke.width / 2.0, color);
                painter.circle_filled(view.to_screen(*last), stroke.width / 2.0, color);
            }
        }
        Shape::Text { .. } => {}
    }

    if let Some(sprite) = sprite {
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
