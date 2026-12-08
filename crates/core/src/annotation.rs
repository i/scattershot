use crate::{Color, Point, Rect, Size};

/// Unique within a document for its whole life: ids are never reused, so an id
/// held across undo and redo still names the same annotation or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AnnotationId(pub(crate) u64);

/// Every dimension of a mark (text size, badge radius, arrowhead) derives from
/// `size`, so one control scales a mark as a whole.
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

    pub fn note_text_px(&self) -> f32 {
        self.size * 4.5
    }

    pub fn badge_radius(&self) -> f32 {
        self.size * 3.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Arrow {
        from: Point,
        to: Point,
    },
    Box {
        rect: Rect,
    },
    /// Free text whose top-left corner sits at `origin`.
    Text {
        origin: Point,
        text: String,
    },
    /// A numbered comment for the agent, pinned to a point or a region.
    Note {
        target: NoteTarget,
        comment: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoteTarget {
    Point(Point),
    Region(Rect),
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
            Shape::Box { rect } => *rect = rect.translate(dx, dy),
            Shape::Text { origin, .. } => *origin = origin.translate(dx, dy),
            Shape::Note { target, .. } => {
                *target = match *target {
                    NoteTarget::Point(point) => NoteTarget::Point(point.translate(dx, dy)),
                    NoteTarget::Region(rect) => NoteTarget::Region(rect.translate(dx, dy)),
                }
            }
        }
    }
}
