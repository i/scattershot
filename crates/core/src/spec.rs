//! The machine-readable half of an export. The annotated image shows what the
//! user meant; this states it in pixels an agent can act on without guessing.

use serde::Serialize;

use crate::{Document, NoteTarget, Point, Rect, Shape};

/// Raised on any change an existing reader could misread.
pub const SPEC_VERSION: u32 = 1;

/// The agent-facing export. New top-level arrays and new `kind` values are
/// additive and do not bump the version; readers should ignore unknown ones.
#[derive(Debug, PartialEq, Serialize)]
pub struct Spec {
    pub version: u32,
    pub image: ImageSpec,
    pub notes: Vec<NoteSpec>,
    /// Arrows, boxes and text: emphasis drawn on the image, with no comment of
    /// their own.
    pub marks: Vec<MarkSpec>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ImageSpec {
    pub width: u32,
    pub height: u32,
    /// File names relative to the spec's own directory.
    pub original: String,
    pub annotated: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct NoteSpec {
    pub number: u32,
    pub target: TargetSpec,
    pub comment: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TargetSpec {
    Point(PixelPoint),
    Region(PixelRect),
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum MarkSpec {
    Arrow { from: PixelPoint, to: PixelPoint },
    Box { region: PixelRect },
    Text { origin: PixelPoint, text: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PixelPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Spec {
    pub fn new(document: &Document, original: &str, annotated: &str) -> Self {
        let mut notes = Vec::new();
        let mut marks = Vec::new();
        for (annotation, number) in document.numbered() {
            match (&annotation.shape, number) {
                (Shape::Note { target, comment }, Some(number)) => notes.push(NoteSpec {
                    number,
                    target: match *target {
                        NoteTarget::Point(point) => TargetSpec::Point(point.into()),
                        NoteTarget::Region(rect) => TargetSpec::Region(rect.into()),
                    },
                    comment: comment.trim().to_owned(),
                }),
                (Shape::Arrow { from, to }, _) => marks.push(MarkSpec::Arrow {
                    from: (*from).into(),
                    to: (*to).into(),
                }),
                (Shape::Box { rect }, _) => marks.push(MarkSpec::Box {
                    region: (*rect).into(),
                }),
                (Shape::Text { origin, text }, _) => marks.push(MarkSpec::Text {
                    origin: (*origin).into(),
                    text: text.clone(),
                }),
                (Shape::Note { .. }, None) => unreachable!("Document::numbered numbers every note"),
            }
        }

        Spec {
            version: SPEC_VERSION,
            image: ImageSpec {
                width: document.width(),
                height: document.height(),
                original: original.to_owned(),
                annotated: annotated.to_owned(),
            },
            notes,
            marks,
        }
    }
}

impl From<Point> for PixelPoint {
    fn from(point: Point) -> Self {
        let point = point.rounded();
        PixelPoint {
            x: point.x as i32,
            y: point.y as i32,
        }
    }
}

impl From<Rect> for PixelRect {
    fn from(rect: Rect) -> Self {
        let min = PixelPoint::from(rect.min());
        let max = PixelPoint::from(rect.max());
        PixelRect {
            x: min.x,
            y: min.y,
            width: (max.x - min.x).unsigned_abs(),
            height: (max.y - min.y).unsigned_abs(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{Color, Style};

    const STYLE: Style = Style {
        color: Color::BLACK,
        size: 2.0,
    };

    #[test]
    fn serializes_notes_and_marks_in_image_pixels() {
        let mut document = Document::new(800, 600);
        document.add(
            STYLE,
            Shape::Arrow {
                from: Point::new(10.2, 20.7),
                to: Point::new(30.0, 40.0),
            },
        );
        document.add(
            STYLE,
            Shape::Note {
                target: NoteTarget::Region(Rect::from_corners(
                    Point::new(120.0, 48.0),
                    Point::new(20.0, 8.0),
                )),
                comment: " Truncated label \n".to_owned(),
            },
        );
        document.add(
            STYLE,
            Shape::Note {
                target: NoteTarget::Point(Point::new(5.0, 6.0)),
                comment: "Gap too wide".to_owned(),
            },
        );
        document.add(
            STYLE,
            Shape::Box {
                rect: Rect::from_corners(Point::new(1.0, 2.0), Point::new(4.0, 6.0)),
            },
        );
        document.add(
            STYLE,
            Shape::Text {
                origin: Point::new(7.0, 8.0),
                text: "  Move down".to_owned(),
            },
        );

        let spec = Spec::new(&document, "original.png", "annotated.png");

        assert_eq!(
            serde_json::to_value(&spec).unwrap(),
            json!({
                "version": 1,
                "image": {
                    "width": 800,
                    "height": 600,
                    "original": "original.png",
                    "annotated": "annotated.png",
                },
                "notes": [
                    {
                        "number": 1,
                        "target": { "kind": "region", "x": 20, "y": 8, "width": 100, "height": 40 },
                        "comment": "Truncated label",
                    },
                    {
                        "number": 2,
                        "target": { "kind": "point", "x": 5, "y": 6 },
                        "comment": "Gap too wide",
                    },
                ],
                "marks": [
                    { "kind": "arrow", "from": { "x": 10, "y": 21 }, "to": { "x": 30, "y": 40 } },
                    { "kind": "box", "region": { "x": 1, "y": 2, "width": 3, "height": 4 } },
                    { "kind": "text", "origin": { "x": 7, "y": 8 }, "text": "  Move down" },
                ],
            })
        );
    }
}
