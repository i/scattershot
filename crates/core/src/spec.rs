use crate::{Document, LayerKind, NoteTarget, Point, Rect, Shape, change_label};

/// Notes, layer changes and marks rounded to screenshot pixels for the feedback prompt.
#[derive(Debug, PartialEq)]
pub struct Spec {
    pub image: ImageSpec,
    pub notes: Vec<NoteSpec>,
    pub changes: Vec<ChangeSpec>,
    /// Arrows, boxes and text: emphasis drawn on the image, with no comment of
    /// their own.
    pub marks: Vec<MarkSpec>,
}

#[derive(Debug, PartialEq)]
pub struct ImageSpec {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, PartialEq)]
pub struct NoteSpec {
    pub number: u32,
    pub target: TargetSpec,
    pub comment: String,
}

#[derive(Debug, PartialEq)]
pub enum TargetSpec {
    Point(PixelPoint),
    Region(PixelRect),
}

#[derive(Debug, PartialEq)]
pub struct ChangeSpec {
    pub label: String,
    pub layer: LayerSpec,
    pub copy: bool,
    /// The layer's position and size in the after image, or `None` if removed.
    pub after: Option<PixelRect>,
    /// Replacement text, if the layer was retyped and is still visible.
    pub text: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct LayerSpec {
    pub region: PixelRect,
    /// The original recognized text, if this was a text layer.
    pub text: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum MarkSpec {
    Arrow { from: PixelPoint, to: PixelPoint },
    Box { region: PixelRect },
    Text { origin: PixelPoint, text: String },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Spec {
    pub fn new(document: &Document) -> Self {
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

        let changes = document
            .edits()
            .enumerate()
            .map(|(index, (layer, edit))| {
                let original_text = match &layer.kind {
                    LayerKind::Region => None,
                    LayerKind::Text { text } => Some(text),
                };
                let after = (!edit.removed).then(|| edit.target.into());
                let text = edit
                    .text
                    .as_ref()
                    .filter(|&text| after.is_some() && Some(text) != original_text)
                    .cloned();
                ChangeSpec {
                    label: change_label(index),
                    layer: LayerSpec {
                        region: layer.source.into(),
                        text: original_text.cloned(),
                    },
                    copy: document.is_copy(layer.id),
                    after,
                    text,
                }
            })
            .collect();

        Spec {
            image: ImageSpec {
                width: document.width(),
                height: document.height(),
            },
            notes,
            changes,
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
    use super::*;
    use crate::{Color, Layer, LayerEdit, LayerId, Style};

    const STYLE: Style = Style {
        color: Color::BLACK,
        size: 2.0,
    };

    #[test]
    fn numbers_notes_and_rounds_coordinates_to_image_pixels() {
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

        let spec = Spec::new(&document);

        assert_eq!(
            spec,
            Spec {
                image: ImageSpec {
                    width: 800,
                    height: 600,
                },
                notes: vec![
                    NoteSpec {
                        number: 1,
                        target: TargetSpec::Region(PixelRect {
                            x: 20,
                            y: 8,
                            width: 100,
                            height: 40,
                        }),
                        comment: "Truncated label".to_owned(),
                    },
                    NoteSpec {
                        number: 2,
                        target: TargetSpec::Point(PixelPoint { x: 5, y: 6 }),
                        comment: "Gap too wide".to_owned(),
                    },
                ],
                changes: vec![],
                marks: vec![
                    MarkSpec::Arrow {
                        from: PixelPoint { x: 10, y: 21 },
                        to: PixelPoint { x: 30, y: 40 },
                    },
                    MarkSpec::Box {
                        region: PixelRect {
                            x: 1,
                            y: 2,
                            width: 3,
                            height: 4,
                        },
                    },
                    MarkSpec::Text {
                        origin: PixelPoint { x: 7, y: 8 },
                        text: "  Move down".to_owned(),
                    },
                ],
            }
        );
    }

    #[test]
    fn changes_follow_layer_order_and_skip_unchanged_layers() {
        let mut document = Document::new(100, 100);
        let first = Rect::from_corners(Point::new(12.0, 8.0), Point::new(42.0, 24.0));
        let untouched = Rect::from_corners(Point::new(10.0, 28.0), Point::new(48.0, 32.0));
        let last = Rect::from_corners(Point::new(10.0, 36.0), Point::new(48.0, 60.0));
        let target = Rect::from_corners(Point::new(15.0, 8.0), Point::new(45.0, 24.0));
        document.set_layers(vec![
            Layer {
                id: LayerId(0),
                source: first,
                kind: LayerKind::Text {
                    text: "Before".to_owned(),
                },
                parent: None,
            },
            Layer {
                id: LayerId(1),
                source: untouched,
                kind: LayerKind::Region,
                parent: None,
            },
            Layer {
                id: LayerId(2),
                source: last,
                kind: LayerKind::Region,
                parent: None,
            },
        ]);
        document.set_edit(
            LayerId(2),
            LayerEdit {
                target: last,
                text: None,
                removed: true,
            },
        );
        document.set_edit(
            LayerId(0),
            LayerEdit {
                target,
                text: Some("After".to_owned()),
                removed: false,
            },
        );

        assert_eq!(
            Spec::new(&document).changes,
            [
                ChangeSpec {
                    label: "A".to_owned(),
                    layer: LayerSpec {
                        region: PixelRect {
                            x: 12,
                            y: 8,
                            width: 30,
                            height: 16,
                        },
                        text: Some("Before".to_owned()),
                    },
                    copy: false,
                    after: Some(PixelRect {
                        x: 15,
                        y: 8,
                        width: 30,
                        height: 16,
                    }),
                    text: Some("After".to_owned()),
                },
                ChangeSpec {
                    label: "B".to_owned(),
                    layer: LayerSpec {
                        region: PixelRect {
                            x: 10,
                            y: 36,
                            width: 38,
                            height: 24,
                        },
                        text: None,
                    },
                    copy: false,
                    after: None,
                    text: None,
                },
            ],
        );
    }
}
