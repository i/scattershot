//! Pointer gestures on marks: what a drag grabs, and what it does to the mark
//! as the pointer moves.

use egui::Modifiers;
use scattershot_core::{
    Annotation, AnnotationId, Document, Point, Rect, Shape, Size, Style, distance_to_segment,
    smooth_stroke, text_origin,
};

use super::layer_drag::LayerDrag;
use super::sprites::PlacedSprite;

#[derive(Clone, Copy, Debug)]
pub(super) enum Gesture {
    Move {
        id: AnnotationId,
        last: Point,
    },
    /// The rectangle spans `anchor`, the corner that stays put, to the pointer.
    Resize {
        id: AnnotationId,
        anchor: Point,
        original: Rect,
    },
    DrawShape {
        id: AnnotationId,
        anchor: Point,
    },
    DrawStroke {
        id: AnnotationId,
        spacing: f32,
    },
    ResizeText {
        id: AnnotationId,
        resize: TextResize,
    },
    ArrowEnd {
        id: AnnotationId,
        end: ArrowEnd,
    },
}

#[derive(Debug)]
pub(super) enum ActiveGesture {
    Mark {
        gesture: Gesture,
        /// The drag is drawing a new mark, rather than changing an existing one.
        creating: bool,
    },
    Layer(LayerDrag),
    Marquee {
        anchor: Point,
        bounds: Rect,
    },
    Crop {
        anchor: Point,
        bounds: Rect,
    },
}

impl ActiveGesture {
    pub fn update(
        &mut self,
        document: &mut Document,
        pointer: Point,
        modifiers: Modifiers,
        snap_threshold: Option<f32>,
    ) {
        match self {
            Self::Mark { gesture, .. } => gesture.update(document, pointer, modifiers),
            Self::Layer(drag) => drag.update(document, pointer, modifiers.shift, snap_threshold),
            Self::Marquee { anchor, bounds } => {
                *bounds = Rect::from_corners(*anchor, clamp_to_frame(pointer, document.frame()));
            }
            Self::Crop { anchor, bounds } => {
                *bounds = Rect::from_corners(
                    *anchor,
                    clamp_to_frame(pointer, document.frame()).rounded(),
                );
            }
        }
    }
}

pub(super) fn clamp_to_frame(point: Point, frame: Rect) -> Point {
    Point::new(
        point.x.clamp(frame.min().x, frame.max().x),
        point.y.clamp(frame.min().y, frame.max().y),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArrowEnd {
    From,
    To,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    ArrowEnd(ArrowEnd),
    /// An index into `Rect::corners`.
    Corner(usize),
}

impl Gesture {
    pub fn id(self) -> AnnotationId {
        match self {
            Gesture::Move { id, .. }
            | Gesture::Resize { id, .. }
            | Gesture::DrawShape { id, .. }
            | Gesture::DrawStroke { id, .. }
            | Gesture::ResizeText { id, .. }
            | Gesture::ArrowEnd { id, .. } => id,
        }
    }

    pub fn grab(annotation: &Annotation, handle: Handle) -> Self {
        let id = annotation.id;
        match handle {
            Handle::ArrowEnd(end) => Gesture::ArrowEnd { id, end },
            Handle::Corner(corner) => {
                let rect = corner_rect(annotation).expect("corner handles have bounds");
                let corners = rect.corners();
                let anchor = corners[(corner + 2) % 4];
                if let Shape::Text { text, .. } = &annotation.shape {
                    Gesture::ResizeText {
                        id,
                        resize: TextResize {
                            anchor,
                            direction: corner_direction(anchor, corners[corner]),
                            original_size: Size::new(rect.width(), rect.height()),
                            original_style_size: annotation.style.size,
                            minimum_size: text_size(text, annotation.style, MIN_TEXT_SIZE),
                        },
                    }
                } else {
                    Gesture::Resize {
                        id,
                        anchor,
                        original: rect,
                    }
                }
            }
        }
    }

    pub fn update(&mut self, document: &mut Document, pointer: Point, modifiers: Modifiers) {
        let image = document.size();
        let annotation = document
            .get_mut(self.id())
            .expect("the dragged mark exists");
        match self {
            Gesture::Move { last, .. } => {
                let bounds = shape_bounds(&annotation.shape);
                let min = bounds.min();
                let max = bounds.max();
                let dx = (pointer.x - last.x).clamp(-min.x, image.width - max.x);
                let dy = (pointer.y - last.y).clamp(-min.y, image.height - max.y);
                annotation.translate(dx, dy);
                // Keep the original grab offset when the pointer goes past an edge.
                *last = last.translate(dx, dy);
            }
            Gesture::Resize {
                anchor, original, ..
            } => {
                let resized = if modifiers.shift {
                    aspect_rect(
                        *anchor,
                        pointer,
                        Size::new(original.width(), original.height()),
                        image,
                    )
                } else {
                    Rect::from_corners(*anchor, clamp_to_image(pointer, image))
                };
                resize_shape(&mut annotation.shape, resized);
            }
            Gesture::DrawShape { anchor, .. } => {
                let resized = drawn_rect(*anchor, pointer, image, modifiers);
                resize_shape(&mut annotation.shape, resized);
            }
            Gesture::DrawStroke { spacing, .. } => {
                let Shape::Stroke { points } = &mut annotation.shape else {
                    unreachable!("a freehand gesture has a stroke");
                };
                let point = clamp_to_image(pointer, image);
                if points
                    .last()
                    .is_some_and(|last| last.distance(point) >= *spacing)
                {
                    points.push(point);
                }
            }
            Gesture::ResizeText { resize, .. } => resize.update(annotation, pointer, image),
            Gesture::ArrowEnd { end, .. } => {
                if let Shape::Arrow { from, to } = &mut annotation.shape {
                    let pointer = clamp_to_image(pointer, image);
                    match end {
                        ArrowEnd::From => *from = pointer,
                        ArrowEnd::To => *to = pointer,
                    }
                }
            }
        }
    }
}

fn resize_shape(shape: &mut Shape, bounds: Rect) {
    match shape {
        Shape::Rect { rect, .. } | Shape::Ellipse { rect, .. } => *rect = bounds,
        _ => unreachable!("only rectangles and ellipses resize their bounds"),
    }
}

fn drawn_rect(anchor: Point, pointer: Point, image: Size, modifiers: Modifiers) -> Rect {
    if modifiers.alt {
        let room_x = anchor.x.min(image.width - anchor.x);
        let room_y = anchor.y.min(image.height - anchor.y);
        let dx = (pointer.x - anchor.x).abs();
        let dy = (pointer.y - anchor.y).abs();
        let (dx, dy) = if modifiers.shift {
            let radius = dx.max(dy).min(room_x).min(room_y);
            (radius, radius)
        } else {
            (dx.min(room_x), dy.min(room_y))
        };
        Rect::from_corners(anchor.translate(-dx, -dy), anchor.translate(dx, dy))
    } else if modifiers.shift {
        aspect_rect(anchor, pointer, Size::new(1.0, 1.0), image)
    } else {
        Rect::from_corners(anchor, clamp_to_image(pointer, image))
    }
}

const MIN_TEXT_SIZE: f32 = 1.2;

#[derive(Clone, Copy, Debug)]
pub(super) struct TextResize {
    anchor: Point,
    direction: Point,
    original_size: Size,
    original_style_size: f32,
    minimum_size: Size,
}

impl TextResize {
    fn update(self, annotation: &mut Annotation, pointer: Point, image: Size) {
        let Shape::Text { origin, text } = &mut annotation.shape else {
            unreachable!("only text marks resize their text");
        };
        let scale = corner_scale(self.anchor, pointer, self.direction, self.original_size);
        let requested = (self.original_style_size * scale).max(MIN_TEXT_SIZE);
        let anchor = text_anchor(self.anchor, self.direction, self.minimum_size, image);
        let room = corner_room(anchor, self.direction, image);
        let (style_size, size) =
            fit_text(text, annotation.style, requested, room, self.minimum_size);
        *origin = Point::new(
            if self.direction.x < 0.0 {
                anchor.x - size.width
            } else {
                anchor.x
            },
            if self.direction.y < 0.0 {
                anchor.y - size.height
            } else {
                anchor.y
            },
        );
        annotation.style.size = style_size;
    }
}

fn text_anchor(anchor: Point, direction: Point, minimum: Size, image: Size) -> Point {
    // A label can already be clipped before the drag. Move its opposite
    // corner only if necessary to make room for at least the minimum size.
    fn fit_axis(anchor: f32, direction: f32, span: f32, minimum: f32) -> f32 {
        let minimum = minimum.min(span);
        if direction < 0.0 {
            anchor.clamp(minimum, span)
        } else {
            anchor.clamp(0.0, span - minimum)
        }
    }

    Point::new(
        fit_axis(anchor.x, direction.x, image.width, minimum.width),
        fit_axis(anchor.y, direction.y, image.height, minimum.height),
    )
}

fn text_size(text: &str, mut style: Style, size: f32) -> Size {
    style.size = size;
    scattershot_render::text_label_size(text, &style).expect("resizable text is not blank")
}

fn fit_text(text: &str, style: Style, requested: f32, room: Size, minimum: Size) -> (f32, Size) {
    let fit_scale = |size: Size| (room.width / size.width).min(room.height / size.height);
    let requested_size = if requested == MIN_TEXT_SIZE {
        minimum
    } else {
        text_size(text, style, requested)
    };
    let scale = fit_scale(requested_size);
    if scale >= 1.0 {
        return (requested, requested_size);
    }

    // Scale the rounded size to leave enough room for the label's next ceil.
    let fitted = (requested * scale).next_down();
    if fitted <= MIN_TEXT_SIZE && fit_scale(minimum) >= 1.0 {
        return (MIN_TEXT_SIZE, minimum);
    }
    (fitted, text_size(text, style, fitted))
}

pub(super) fn aspect_rect(anchor: Point, pointer: Point, original_size: Size, image: Size) -> Rect {
    if original_size.width == 0.0 || original_size.height == 0.0 {
        return Rect::from_corners(anchor, clamp_to_image(pointer, image));
    }

    let direction = corner_direction(anchor, pointer);
    let room = corner_room(anchor, direction, image);
    let scale = corner_scale(anchor, pointer, direction, original_size)
        .min(room.width / original_size.width)
        .min(room.height / original_size.height);
    let corner = anchor.translate(
        scale * original_size.width * direction.x,
        scale * original_size.height * direction.y,
    );
    Rect::from_corners(anchor, clamp_to_image(corner, image))
}

fn corner_direction(anchor: Point, corner: Point) -> Point {
    Point::new(
        (corner.x - anchor.x).signum(),
        (corner.y - anchor.y).signum(),
    )
}

fn corner_scale(anchor: Point, pointer: Point, direction: Point, original: Size) -> f32 {
    let width = (pointer.x - anchor.x) * direction.x;
    let height = (pointer.y - anchor.y) * direction.y;
    (width / original.width).max(height / original.height)
}

pub(super) fn corner_room(anchor: Point, direction: Point, image: Size) -> Size {
    Size::new(
        if direction.x < 0.0 {
            anchor.x
        } else {
            image.width - anchor.x
        },
        if direction.y < 0.0 {
            anchor.y
        } else {
            image.height - anchor.y
        },
    )
}

pub(super) fn clamp_to_image(point: Point, image: Size) -> Point {
    Point::new(
        point.x.clamp(0.0, image.width),
        point.y.clamp(0.0, image.height),
    )
}

/// The points a selected mark can be reshaped by.
pub(super) fn handles(annotation: &Annotation) -> Vec<(Handle, Point)> {
    match &annotation.shape {
        Shape::Arrow { from, to } => vec![
            (Handle::ArrowEnd(ArrowEnd::From), *from),
            (Handle::ArrowEnd(ArrowEnd::To), *to),
        ],
        _ => corner_rect(annotation).map_or_else(Vec::new, |rect| corner_handles(rect).collect()),
    }
}

pub(super) fn corner_handles(rect: Rect) -> impl Iterator<Item = (Handle, Point)> {
    rect.corners()
        .into_iter()
        .enumerate()
        .map(|(index, corner)| (Handle::Corner(index), corner))
}

/// Whether a freshly drawn mark is too small to have been meant: a click that
/// wandered past the drag threshold rather than a deliberate drag.
pub(super) fn is_accidental(annotation: &Annotation, minimum_stroke_extent: f32) -> bool {
    let minimum = annotation.style.size * 3.0;
    match &annotation.shape {
        Shape::Arrow { from, to } => from.distance(*to) < minimum,
        Shape::Rect { rect, .. } | Shape::Ellipse { rect, .. } => {
            rect.width() < minimum || rect.height() < minimum
        }
        Shape::Stroke { points } => {
            let bounds = Rect::enclosing(points).expect("the stroke starts with a point");
            bounds.min().distance(bounds.max()) < minimum.max(minimum_stroke_extent)
        }
        Shape::Text { .. } => false,
    }
}

/// Whether `point` is within `tolerance` image pixels of the visible mark.
pub(super) fn hits(
    annotation: &Annotation,
    sprite: Option<PlacedSprite>,
    point: Point,
    tolerance: f32,
) -> bool {
    let reach = annotation.style.size / 2.0 + tolerance;
    match &annotation.shape {
        Shape::Arrow { from, to } => distance_to_segment(point, *from, *to) <= reach,
        Shape::Rect { rect, filled } => {
            (*filled && rect.contains(point))
                || rect.distance_to_outline(point) <= if *filled { tolerance } else { reach }
        }
        Shape::Ellipse { rect, filled: true } => ellipse_contains(*rect, point, tolerance),
        Shape::Ellipse {
            rect,
            filled: false,
        } => ellipse_contains(*rect, point, reach) && !ellipse_contains(*rect, point, -reach),
        Shape::Stroke { points } => {
            let mut path = smooth_stroke(points);
            let Some(mut last) = path.next() else {
                return false;
            };
            path.any(|next| {
                let distance = distance_to_segment(point, last, next);
                last = next;
                distance <= reach
            })
        }
        Shape::Text { .. } => {
            sprite.is_some_and(|sprite| sprite.rect.expand(tolerance).contains(point))
        }
    }
}

fn ellipse_contains(rect: Rect, point: Point, outset: f32) -> bool {
    let radius_x = rect.width() / 2.0 + outset;
    let radius_y = rect.height() / 2.0 + outset;
    if radius_x <= 0.0 || radius_y <= 0.0 {
        return false;
    }
    let x = (point.x - rect.min().x.midpoint(rect.max().x)) / radius_x;
    let y = (point.y - rect.min().y.midpoint(rect.max().y)) / radius_y;
    x * x + y * y <= 1.0
}

/// The area a mark covers on the image, for the selection outline.
pub(super) fn bounds(annotation: &Annotation, sprite: Option<PlacedSprite>) -> Rect {
    sprite.map_or_else(|| shape_bounds(&annotation.shape), |sprite| sprite.rect)
}

/// Bounds of the image coordinates stored in the document, independent of the sprites.
fn shape_bounds(shape: &Shape) -> Rect {
    match shape {
        Shape::Arrow { from, to } => Rect::from_corners(*from, *to),
        Shape::Rect { rect, .. } | Shape::Ellipse { rect, .. } => *rect,
        Shape::Text { origin, .. } => Rect::from_corners(*origin, *origin),
        Shape::Stroke { points } => Rect::enclosing(points).expect("strokes start with a point"),
    }
}

fn corner_rect(annotation: &Annotation) -> Option<Rect> {
    match &annotation.shape {
        Shape::Text { origin, text } => {
            scattershot_render::text_label_size(text, &annotation.style)
                .map(|size| Rect::from_origin_size(text_origin(*origin), size))
        }
        Shape::Rect { rect, .. } | Shape::Ellipse { rect, .. } => Some(*rect),
        _ => None,
    }
}
