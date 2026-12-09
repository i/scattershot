use crate::{Color, Point, Rect, Size};

/// Unique within a document for its whole life: ids are never reused, so an id
/// held across undo and redo still names the same annotation or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AnnotationId(pub(crate) u64);

/// `size` controls the stroke width and scales text and arrowheads with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub color: Color,
    /// Stroke width in image pixels.
    pub size: f32,
}

impl Style {
    /// A stroke width that reads at a glance whatever the screenshot's
    /// resolution: a 2x capture gets twice the width of a 1x one.
    pub fn default_size(image: Size) -> f32 {
        (image.width.max(image.height) / 400.0)
            .round()
            .clamp(2.0, 8.0)
    }

    pub fn text_px(&self) -> f32 {
        self.size * 6.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Arrow {
        from: Point,
        to: Point,
    },
    Rect {
        rect: Rect,
        filled: bool,
    },
    Ellipse {
        rect: Rect,
        filled: bool,
    },
    /// Free text whose top-left corner sits at `origin`.
    Text {
        origin: Point,
        text: String,
    },
    Stroke {
        points: Vec<Point>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub id: AnnotationId,
    pub style: Style,
    pub shape: Shape,
}

impl Annotation {
    pub fn translate(&mut self, dx: f32, dy: f32) {
        match &mut self.shape {
            Shape::Arrow { from, to } => {
                *from = from.translate(dx, dy);
                *to = to.translate(dx, dy);
            }
            Shape::Rect { rect, .. } | Shape::Ellipse { rect, .. } => {
                *rect = rect.translate(dx, dy);
            }
            Shape::Text { origin, .. } => *origin = origin.translate(dx, dy),
            Shape::Stroke { points } => {
                for point in points {
                    *point = point.translate(dx, dy);
                }
            }
        }
    }
}
