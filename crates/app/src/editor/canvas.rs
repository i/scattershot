//! Drawing the screenshot and its marks on screen. The vector parts follow
//! the same geometry as the exporter; the text parts are its own sprites.

use egui::{
    Align2, Color32, Context, FontId, Painter, Pos2, Rect, Shape as EguiShape, Stroke, StrokeKind,
    pos2, vec2,
};
use scattershot_core::{Annotation, Color, Point, Shape, arrow_geometry, smooth_stroke};

use super::gesture::{self, ActiveGesture};
use super::guides::{Guide, GuideLines};
use super::image_texture::FULL_UV;
use super::sprites::PlacedSprite;
use super::tool::Tool;
use super::view::View;
use super::{Editor, Selection, layers};

pub(super) const SELECTION_COLOR: Color32 = Color32::from_rgb(10, 132, 255);
pub(super) const HANDLE_RADIUS: f32 = 5.0;

const HALO_WIDTH: f32 = 6.0;

const GUIDE_COLOR: Color32 = Color32::from_rgb(255, 46, 154);

impl Editor {
    pub(super) fn paint(&mut self, ctx: &Context, painter: &Painter, hover: Option<Point>) {
        let view = self.viewport.view();
        let frame = view.rect_to_screen(self.document.frame());
        painter.rect(
            frame,
            0.0,
            Color32::from_gray(24),
            Stroke::new(1.0, Color32::from_white_alpha(50)),
            StrokeKind::Outside,
        );
        let clipped;
        let painter = if self.document.crop().is_some() {
            clipped = painter.with_clip_rect(frame);
            &clipped
        } else {
            painter
        };
        let resizing = match &self.gesture {
            Some(ActiveGesture::Layer(drag)) => drag.resize_original(),
            _ => None,
        };
        let select = self.tool == Tool::Select;
        let mut layer_hover = if select && self.gesture.is_none() {
            hover.filter(|&point| self.document.frame().contains(point))
        } else {
            None
        };
        if let Some(point) = layer_hover
            && self.hit_mark(ctx, point).is_some()
        {
            layer_hover = None;
        }
        let selected_mark = match self.selection {
            Some(Selection::Mark(id)) => Some(id),
            _ => None,
        };
        let sprites = &mut self.sprites;
        self.layer_preview.paint(
            painter,
            view,
            &self.screenshot,
            &self.document,
            resizing,
            &mut |painter, annotation| {
                let sprite = sprites.place(ctx, annotation);
                let selected = selected_mark == Some(annotation.id);
                paint_annotation(painter, &view, annotation, sprite, selected);
            },
        );
        let selection = selected_mark.and_then(|id| {
            let annotation = self.document.get(id)?;
            Some((annotation, self.sprites.place(ctx, annotation)))
        });
        if let Some((annotation, sprite)) = selection {
            if matches!(annotation.shape, Shape::Text { .. }) {
                let bounds = view.rect_to_screen(gesture::bounds(annotation, sprite));
                paint_selection_frame(painter, bounds);
            }
            let handles = if let Some(sprite) = sprite {
                gesture::corner_handles(sprite.rect).collect()
            } else {
                gesture::handles(annotation)
            };
            paint_handles(
                painter,
                handles.into_iter().map(|(_, point)| view.to_screen(point)),
            );
        }
        if select {
            let additive = ctx.input(|input| input.modifiers.shift);
            self.paint_layer_selection(painter, view, layer_hover, additive);
            if self.smart_guides
                && let Some(ActiveGesture::Layer(drag)) = &self.gesture
            {
                paint_guides(painter, view, drag.guides());
            }
            if let Some(ActiveGesture::Marquee { bounds, .. }) = &self.gesture {
                painter.rect(
                    view.rect_to_screen(*bounds),
                    0.0,
                    SELECTION_COLOR.gamma_multiply(0.12),
                    Stroke::new(1.0, SELECTION_COLOR),
                    StrokeKind::Inside,
                );
            }
        }
        if let Some(ActiveGesture::Crop { bounds, .. }) = self.gesture {
            paint_crop(painter, frame, view.rect_to_screen(bounds));
        }
    }

    fn paint_layer_selection(
        &self,
        painter: &Painter,
        view: View,
        hover: Option<Point>,
        additive: bool,
    ) {
        let preview = self.marquee_preview(additive);
        let selected = preview.as_deref().unwrap_or(self.selected_layers());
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
        for &id in selected {
            let layer = self.document.layer(id).expect("the selected layer exists");
            let rect =
                layers::visible_rect(&self.document, layer).expect("the selected layer is visible");
            let bounds = view.rect_to_screen(rect);
            // Handles mean "drag to resize", which a box still being drawn
            // does not offer yet.
            let resizable = selected.len() == 1 && preview.is_none();
            let handles = (resizable && self.document.is_editable(id)).then_some(rect);
            paint_layer_frame(painter, bounds);
            paint_handles(
                painter,
                handles
                    .into_iter()
                    .flat_map(|rect| rect.corners())
                    .map(|point| view.to_screen(point)),
            );
        }
    }
}

fn paint_crop(painter: &Painter, image: Rect, crop: Rect) {
    for outside in [
        Rect::from_min_max(image.min, pos2(image.right(), crop.top())),
        Rect::from_min_max(pos2(image.left(), crop.bottom()), image.max),
        Rect::from_min_max(pos2(image.left(), crop.top()), crop.left_bottom()),
        Rect::from_min_max(crop.right_top(), pos2(image.right(), crop.bottom())),
    ] {
        painter.rect_filled(outside, 0.0, Color32::from_black_alpha(140));
    }
    painter.rect_stroke(
        crop,
        0.0,
        Stroke::new(1.0, Color32::WHITE),
        StrokeKind::Inside,
    );
}

fn paint_guides(painter: &Painter, view: View, guides: &GuideLines) {
    let stroke = Stroke::new(1.0, GUIDE_COLOR);
    let pixels_per_point = painter.ctx().pixels_per_point();
    for guide in guides.iter().flatten() {
        if let Guide::Alignment(line) = guide {
            paint_guide_segment(
                painter,
                line.map(|point| view.to_screen(point)),
                stroke,
                pixels_per_point,
            );
        }
    }
    // Keep measurement labels legible where an alignment line crosses them.
    for (axis, guide) in guides.iter().enumerate() {
        if let Some(Guide::Spacing(gaps)) = guide {
            for gap in gaps.iter().flatten() {
                paint_gap(painter, view, *gap, axis == 0, stroke, pixels_per_point);
            }
        }
    }
}

fn paint_gap(
    painter: &Painter,
    view: View,
    gap: [Point; 2],
    horizontal: bool,
    stroke: Stroke,
    pixels_per_point: f32,
) {
    let [start, end] = gap.map(|point| view.to_screen(point));
    let tick = if horizontal {
        vec2(0.0, 3.0)
    } else {
        vec2(3.0, 0.0)
    };
    paint_guide_segment(painter, [start, end], stroke, pixels_per_point);
    for at in [start, end] {
        paint_guide_segment(painter, [at - tick, at + tick], stroke, pixels_per_point);
    }

    let label = format!("{:.0}", gap[0].distance(gap[1]));
    let galley = painter.layout_no_wrap(label, FontId::proportional(10.0), GUIDE_COLOR);
    let midpoint = start.lerp(end, 0.5);
    let text_rect = if horizontal {
        Align2::CENTER_BOTTOM.anchor_size(midpoint - vec2(0.0, 4.0), galley.size())
    } else {
        Align2::LEFT_CENTER.anchor_size(midpoint + vec2(4.0, 0.0), galley.size())
    };
    painter.rect_filled(
        text_rect.expand2(vec2(2.0, 0.0)),
        2.0,
        Color32::from_gray(24),
    );
    painter.galley(text_rect.min, galley, GUIDE_COLOR);
}

fn paint_guide_segment(
    painter: &Painter,
    [mut start, mut end]: [Pos2; 2],
    stroke: Stroke,
    pixels_per_point: f32,
) {
    let half_stroke = stroke.width * pixels_per_point * 0.5;
    let align = |point: f32| {
        ((point * pixels_per_point - half_stroke).round() + half_stroke) / pixels_per_point
    };
    if start.x == end.x {
        start.x = align(start.x);
        end.x = start.x;
    } else {
        start.y = align(start.y);
        end.y = start.y;
    }
    painter.line_segment([start, end], stroke);
}

fn paint_annotation(
    painter: &Painter,
    view: &View,
    annotation: &Annotation,
    sprite: Option<PlacedSprite>,
    selected: bool,
) {
    let style = &annotation.style;
    let color = match annotation.shape {
        Shape::Rect { .. } | Shape::Ellipse { .. } => style.color.with_alpha(255),
        _ => style.color,
    };
    let color = color32(color);
    let stroke = Stroke::new(view.length_to_screen(style.size), color);
    let halo = selected.then(|| {
        Stroke::new(
            stroke.width + HALO_WIDTH,
            SELECTION_COLOR.gamma_multiply(0.5),
        )
    });
    match &annotation.shape {
        Shape::Arrow { from, to } => {
            let geometry = arrow_geometry(*from, *to, style);
            let shaft = [*from, geometry.shaft_end].map(|point| view.to_screen(point));
            let head = geometry.head.map(|point| view.to_screen(point));
            if let Some(halo) = halo {
                paint_arrow_shaft(painter, shaft, halo);
                painter.add(EguiShape::convex_polygon(
                    head.to_vec(),
                    halo.color,
                    Stroke::new(HALO_WIDTH, halo.color),
                ));
            }
            paint_arrow_shaft(painter, shaft, stroke);
            painter.add(EguiShape::convex_polygon(
                head.to_vec(),
                color,
                Stroke::NONE,
            ));
        }
        Shape::Rect { rect, filled } => {
            let bounds = view.rect_to_screen(*rect);
            if let Some(halo) = halo {
                let (outline, kind) = if *filled {
                    (
                        Stroke::new(HALO_WIDTH / 2.0, halo.color),
                        StrokeKind::Outside,
                    )
                } else {
                    (halo, StrokeKind::Middle)
                };
                painter.rect_stroke(bounds, 0.0, outline, kind);
            }
            if *filled {
                painter.rect_filled(bounds, 0.0, color);
            } else {
                painter.rect_stroke(bounds, 0.0, stroke, StrokeKind::Middle);
            }
        }
        Shape::Ellipse { rect, filled } => {
            let bounds = view.rect_to_screen(*rect);
            let radius = bounds.size() / 2.0;
            if let Some(halo) = halo {
                let outline = if *filled {
                    Stroke::new(HALO_WIDTH, halo.color)
                } else {
                    halo
                };
                painter.add(EguiShape::ellipse_stroke(bounds.center(), radius, outline));
            }
            painter.add(if *filled {
                EguiShape::ellipse_filled(bounds.center(), radius, color)
            } else {
                EguiShape::ellipse_stroke(bounds.center(), radius, stroke)
            });
        }
        Shape::Stroke { points } => {
            if let [first, .., last] = points.as_slice() {
                let path: Vec<_> = smooth_stroke(points)
                    .map(|point| view.to_screen(point))
                    .collect();
                let caps = [*first, *last].map(|point| view.to_screen(point));
                if let Some(halo) = halo {
                    paint_freehand(painter, path.clone(), caps, halo);
                }
                paint_freehand(painter, path, caps, stroke);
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

fn paint_arrow_shaft(painter: &Painter, shaft: [Pos2; 2], stroke: Stroke) {
    painter.line_segment(shaft, stroke);
    // The exporter rounds the tail, but egui's segments are butt-ended.
    painter.circle_filled(shaft[0], stroke.width / 2.0, stroke.color);
}

fn paint_freehand(painter: &Painter, path: Vec<Pos2>, caps: [Pos2; 2], stroke: Stroke) {
    painter.add(EguiShape::line(path, stroke));
    for cap in caps {
        painter.circle_filled(cap, stroke.width / 2.0, stroke.color);
    }
}

/// Outlines a selected layer just inside its edges. Interface elements often
/// sit a point or two apart, so a frame drawn outside one would cross into
/// its selected neighbour's.
fn paint_layer_frame(painter: &Painter, bounds: Rect) {
    painter.rect_stroke(
        bounds,
        0.0,
        Stroke::new(2.0, SELECTION_COLOR),
        StrokeKind::Inside,
    );
}

fn paint_selection_frame(painter: &Painter, bounds: Rect) {
    painter.rect_stroke(
        bounds.expand(4.0),
        2.0,
        Stroke::new(1.0, SELECTION_COLOR),
        StrokeKind::Outside,
    );
}

fn paint_handles(painter: &Painter, handles: impl Iterator<Item = Pos2>) {
    for handle in handles {
        painter.circle_filled(handle, HANDLE_RADIUS, Color32::WHITE);
        painter.circle_stroke(handle, HANDLE_RADIUS, Stroke::new(1.5, SELECTION_COLOR));
    }
}

pub(super) fn color32(color: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}
