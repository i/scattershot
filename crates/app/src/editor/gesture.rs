//! Pointer gestures on marks: what a drag grabs, and what it does to the mark
//! as the pointer moves.

use scattershot_core::{
    Annotation, AnnotationId, Document, NoteTarget, Point, Rect, Shape, Size, distance_to_segment,
};

use super::layers::LayerDrag;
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
    },
    ArrowEnd {
        id: AnnotationId,
        end: ArrowEnd,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ActiveGesture {
    Mark {
        gesture: Gesture,
        /// The drag is drawing a new mark, rather than changing an existing one.
        creating: bool,
    },
    Layer(LayerDrag),
}

impl ActiveGesture {
    pub fn update(&mut self, document: &mut Document, pointer: Point) {
        match self {
            Self::Mark { gesture, .. } => gesture.update(document, pointer),
            Self::Layer(drag) => drag.update(document, pointer),
        }
    }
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
            | Gesture::ArrowEnd { id, .. } => id,
        }
    }

    pub fn grab(annotation: &Annotation, handle: Handle) -> Self {
        match (handle, annotation_rect(annotation)) {
            (Handle::Corner(corner), Some(rect)) => Gesture::Resize {
                id: annotation.id,
                anchor: rect.corners()[(corner + 2) % 4],
            },
            (Handle::ArrowEnd(end), _) => Gesture::ArrowEnd {
                id: annotation.id,
                end,
            },
            (Handle::Corner(_), None) => unreachable!("only rectangles have corner handles"),
        }
    }

    pub fn update(&mut self, document: &mut Document, pointer: Point) {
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
            Gesture::Resize { anchor, .. } => {
                let resized = Rect::from_corners(*anchor, clamp_to_image(pointer, image));
                match &mut annotation.shape {
                    Shape::Box { rect }
                    | Shape::Note {
                        target: NoteTarget::Region(rect),
                        ..
                    } => *rect = resized,
                    _ => {}
                }
            }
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

pub(super) fn clamp_to_image(point: Point, image: Size) -> Point {
    Point::new(
        point.x.clamp(0.0, image.width),
        point.y.clamp(0.0, image.height),
    )
}

/// The points a selected mark can be reshaped by.
pub(super) fn handles(annotation: &Annotation) -> Vec<(Handle, Point)> {
    match (&annotation.shape, annotation_rect(annotation)) {
        (Shape::Arrow { from, to }, _) => vec![
            (Handle::ArrowEnd(ArrowEnd::From), *from),
            (Handle::ArrowEnd(ArrowEnd::To), *to),
        ],
        (_, Some(rect)) => rect
            .corners()
            .into_iter()
            .enumerate()
            .map(|(index, corner)| (Handle::Corner(index), corner))
            .collect(),
        (_, None) => Vec::new(),
    }
}

/// Whether a freshly drawn mark is too small to have been meant: a click that
/// wandered past the drag threshold rather than a deliberate drag.
pub(super) fn is_accidental(annotation: &Annotation) -> bool {
    let minimum = annotation.style.size * 3.0;
    match &annotation.shape {
        Shape::Arrow { from, to } => from.distance(*to) < minimum,
        _ => annotation_rect(annotation)
            .is_some_and(|rect| rect.width() < minimum || rect.height() < minimum),
    }
}

/// Whether `point` is on the mark, within `tolerance` image pixels of its
/// visible parts. The inside of a box does not count, so marks drawn inside
/// one stay reachable.
pub(super) fn hits(
    annotation: &Annotation,
    sprites: &[PlacedSprite],
    point: Point,
    tolerance: f32,
) -> bool {
    let reach = annotation.style.size / 2.0 + tolerance;
    let on_sprite = sprites
        .iter()
        .any(|sprite| sprite.rect.expand(tolerance).contains(point));
    match &annotation.shape {
        Shape::Arrow { from, to } => distance_to_segment(point, *from, *to) <= reach,
        _ => {
            on_sprite
                || annotation_rect(annotation)
                    .is_some_and(|rect| rect.distance_to_outline(point) <= reach)
        }
    }
}

/// The area a mark covers on the image, for the selection outline.
pub(super) fn bounds(annotation: &Annotation, sprites: &[PlacedSprite]) -> Rect {
    let shape_bounds = shape_bounds(&annotation.shape);
    sprites
        .iter()
        .fold(shape_bounds, |bounds, sprite| bounds.union(sprite.rect))
}

/// Bounds of the image coordinates stored in the document, independent of the sprites.
fn shape_bounds(shape: &Shape) -> Rect {
    match shape {
        Shape::Arrow { from, to } => Rect::from_corners(*from, *to),
        Shape::Box { rect } => *rect,
        Shape::Text { origin, .. } => Rect::from_corners(*origin, *origin),
        Shape::Note { target, .. } => match *target {
            NoteTarget::Point(point) => Rect::from_corners(point, point),
            NoteTarget::Region(rect) => rect,
        },
    }
}

fn annotation_rect(annotation: &Annotation) -> Option<Rect> {
    match &annotation.shape {
        Shape::Box { rect }
        | Shape::Note {
            target: NoteTarget::Region(rect),
            ..
        } => Some(*rect),
        _ => None,
    }
}
