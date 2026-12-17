use crate::{Document, LayerKind, Point, Rect, Shape, change_label};

/// Written feedback, layer changes and drawn marks in rounded screenshot pixels.
#[derive(Debug, PartialEq)]
pub struct Spec {
    pub image: ImageSpec,
    pub text: Vec<TextSpec>,
    pub changes: Vec<ChangeSpec>,
    pub marks: Vec<MarkSpec>,
}

#[derive(Debug, PartialEq)]
pub struct ImageSpec {
    pub width: u32,
    pub height: u32,
    /// The exported frame, in original screenshot pixels, if cropped.
    pub crop: Option<PixelRect>,
}

#[derive(Debug, PartialEq)]
pub struct TextSpec {
    pub origin: PixelPoint,
    pub text: String,
}

#[derive(Debug, PartialEq)]
pub struct ChangeSpec {
    pub label: String,
    pub layer: LayerSpec,
    pub copy: bool,
    /// For a layer changed inside a pasted or moved container: the
    /// container's change, so the change reads relative to it.
    pub within: Option<WithinSpec>,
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
pub struct WithinSpec {
    /// The label of the container's change.
    pub label: String,
    /// Whether the container is a pasted copy, not a moved original.
    pub copy: bool,
    /// Whether the layer left the place it rides in, inside the container.
    pub moved: bool,
}

#[derive(Debug, PartialEq)]
pub enum MarkSpec {
    Arrow { from: PixelPoint, to: PixelPoint },
    Rect { region: PixelRect, filled: bool },
    Ellipse { region: PixelRect, filled: bool },
    Stroke { region: PixelRect },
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
        let mut text = Vec::new();
        let mut marks = Vec::new();
        let crop = document.crop();
        for annotation in document.annotations() {
            if crop.is_some_and(|frame| !mark_in_frame(annotation, frame)) {
                continue;
            }
            match &annotation.shape {
                Shape::Arrow { from, to } => marks.push(MarkSpec::Arrow {
                    from: (*from).into(),
                    to: (*to).into(),
                }),
                Shape::Rect { rect, filled } => marks.push(MarkSpec::Rect {
                    region: (*rect).into(),
                    filled: *filled,
                }),
                Shape::Ellipse { rect, filled } => marks.push(MarkSpec::Ellipse {
                    region: (*rect).into(),
                    filled: *filled,
                }),
                Shape::Stroke { points } => {
                    if let Some(rect) = Rect::enclosing(points) {
                        marks.push(MarkSpec::Stroke {
                            region: rect.into(),
                        });
                    }
                }
                Shape::Text {
                    origin,
                    text: words,
                } => text.push(TextSpec {
                    origin: (*origin).into(),
                    text: words.clone(),
                }),
            }
        }

        let changes: Vec<_> = document.framed_changes().collect();
        let label_of = |id| {
            changes
                .iter()
                .position(|(layer, _)| layer.id == id)
                .map(change_label)
        };
        let changes = changes
            .iter()
            .enumerate()
            .map(|(index, (layer, edit))| {
                let original_text = match &layer.kind {
                    LayerKind::Region => None,
                    LayerKind::Text { text, .. } => Some(text),
                };
                let after = (!edit.removed).then(|| edit.target.into());
                let text = edit
                    .text
                    .as_ref()
                    .filter(|&text| after.is_some() && Some(text) != original_text)
                    .cloned();
                // The nearest container that is itself a change: one that
                // only rode along in a bigger copy is not lettered.
                let mut container = document.container(layer.id);
                let mut within = None;
                while let Some(id) = container {
                    if let Some(label) = label_of(id) {
                        within = Some(WithinSpec {
                            label,
                            copy: document.is_copy(id),
                            moved: document.resting_place(layer.id) != Some(edit.target),
                        });
                        break;
                    }
                    container = document.container(id);
                }
                ChangeSpec {
                    label: change_label(index),
                    layer: LayerSpec {
                        region: layer.source.into(),
                        text: original_text.cloned(),
                    },
                    copy: document.is_copy(layer.id),
                    within,
                    after,
                    text,
                }
            })
            .collect();

        Spec {
            image: ImageSpec {
                width: document.width(),
                height: document.height(),
                crop: crop.map(Into::into),
            },
            text,
            changes,
            marks,
        }
    }
}

fn mark_in_frame(mark: &crate::Annotation, frame: Rect) -> bool {
    let (bounds, margin) = match &mark.shape {
        Shape::Arrow { from, to } => {
            let arrow = crate::arrow_geometry(*from, *to, &mark.style);
            let [tip, left, right] = arrow.head;
            (
                Rect::enclosing(&[*from, tip, left, right]),
                mark.style.size / 2.0,
            )
        }
        Shape::Rect { rect, filled } | Shape::Ellipse { rect, filled } => (
            Some(*rect),
            if *filled { 0.0 } else { mark.style.size / 2.0 },
        ),
        Shape::Stroke { points } => (Rect::enclosing(points), mark.style.size / 2.0),
        Shape::Text { origin, .. } => {
            let origin = crate::text_origin(*origin);
            return frame.contains(origin) && origin.x < frame.max().x && origin.y < frame.max().y;
        }
    };
    bounds.is_some_and(|bounds| frame.overlaps(bounds.expand(margin)))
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
    fn separates_text_from_drawn_marks_and_rounds_coordinates_to_pixels() {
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
            Shape::Rect {
                rect: Rect::from_corners(Point::new(1.0, 2.0), Point::new(4.0, 6.0)),
                filled: false,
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
                    crop: None,
                },
                text: vec![TextSpec {
                    origin: PixelPoint { x: 7, y: 8 },
                    text: "  Move down".to_owned(),
                }],
                changes: vec![],
                marks: vec![
                    MarkSpec::Arrow {
                        from: PixelPoint { x: 10, y: 21 },
                        to: PixelPoint { x: 30, y: 40 },
                    },
                    MarkSpec::Rect {
                        region: PixelRect {
                            x: 1,
                            y: 2,
                            width: 3,
                            height: 4,
                        },
                        filled: false,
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
                    words: Vec::new(),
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
                    within: None,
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
                    within: None,
                    after: None,
                    text: None,
                },
            ],
        );
    }
}
