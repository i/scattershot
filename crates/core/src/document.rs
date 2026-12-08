use std::collections::BTreeMap;

use crate::{Annotation, AnnotationId, Layer, LayerEdit, LayerId, Shape, Size, Style};

/// What the user did to one screenshot: the marks drawn over it and the edits
/// made to its detected layers. The pixels are not held here: the screenshot
/// is immutable input, and every coordinate is one of its pixels.
#[derive(Clone, Debug)]
pub struct Document {
    width: u32,
    height: u32,
    annotations: Vec<Annotation>,
    next_id: u64,
    layers: Vec<Layer>,
    edits: BTreeMap<LayerId, LayerEdit>,
}

/// Everything undo restores. Layers are not in it: they are detected once and
/// never change.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    annotations: Vec<Annotation>,
    edits: BTreeMap<LayerId, LayerEdit>,
}

impl Document {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            annotations: Vec::new(),
            next_id: 1,
            layers: Vec::new(),
            edits: BTreeMap::new(),
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn size(&self) -> Size {
        Size::new(self.width as f32, self.height as f32)
    }

    /// In drawing order: later annotations are drawn over earlier ones.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    pub fn add(&mut self, style: Style, shape: Shape) -> AnnotationId {
        let id = AnnotationId(self.next_id);
        self.next_id += 1;
        self.annotations.push(Annotation { id, style, shape });
        id
    }

    pub fn get(&self, id: AnnotationId) -> Option<&Annotation> {
        self.annotations
            .iter()
            .find(|annotation| annotation.id == id)
    }

    pub fn get_mut(&mut self, id: AnnotationId) -> Option<&mut Annotation> {
        self.annotations
            .iter_mut()
            .find(|annotation| annotation.id == id)
    }

    pub fn remove(&mut self, id: AnnotationId) {
        self.annotations.retain(|annotation| annotation.id != id);
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            annotations: self.annotations.clone(),
            edits: self.edits.clone(),
        }
    }

    /// Swaps in an earlier state, as undo and redo do. The id counter is kept,
    /// so an id handed out after the swap is still new.
    pub fn restore(&mut self, snapshot: Snapshot) {
        self.annotations = snapshot.annotations;
        self.edits = snapshot.edits;
    }

    /// Whether the document is in the state `snapshot` recorded.
    pub fn is_at(&self, snapshot: &Snapshot) -> bool {
        self.annotations == snapshot.annotations && self.edits == snapshot.edits
    }

    /// Each annotation with its note number. Notes are numbered from 1 in
    /// drawing order, so deleting one renumbers those after it.
    pub fn numbered(&self) -> impl Iterator<Item = (&Annotation, Option<u32>)> {
        let mut notes_seen = 0;
        self.annotations.iter().map(move |annotation| {
            let number = match annotation.shape {
                Shape::Note { .. } => {
                    notes_seen += 1;
                    Some(notes_seen)
                }
                _ => None,
            };
            (annotation, number)
        })
    }

    /// Detection finishes after the editor opens, so the layers arrive once,
    /// some time after the document is made.
    ///
    /// Each layer's id must be its index, and a parent must come before its
    /// children.
    pub fn set_layers(&mut self, layers: Vec<Layer>) {
        assert!(self.layers.is_empty(), "layers are detected once");
        for (index, layer) in layers.iter().enumerate() {
            assert_eq!(layer.id.0 as usize, index, "a layer's id is its index");
            assert!(
                layer.parent.is_none_or(|parent| parent.0 < layer.id.0),
                "a parent comes before its children"
            );
        }
        self.layers = layers;
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn layer(&self, id: LayerId) -> Option<&Layer> {
        self.layers.get(id.0 as usize)
    }

    pub fn edit(&self, id: LayerId) -> Option<&LayerEdit> {
        self.edits.get(&id)
    }

    /// Every edited layer with its edit, in layer order.
    pub fn edits(&self) -> impl Iterator<Item = (&Layer, &LayerEdit)> {
        self.edits
            .iter()
            .map(|(id, edit)| (&self.layers[id.0 as usize], edit))
    }

    /// Records how `id` should look. An edit that changes nothing is dropped,
    /// so dragging a layer back to where it was leaves no change behind.
    pub fn set_edit(&mut self, id: LayerId, edit: LayerEdit) {
        assert!(self.is_editable(id), "edits never nest: see is_editable");
        if edit.changes(&self.layers[id.0 as usize]) {
            self.edits.insert(id, edit);
        } else {
            self.edits.remove(&id);
        }
    }

    /// Whether `id` may take an edit: no layer it contains or sits in may
    /// already be edited. An edit moves a whole block of pixels, so nested
    /// edits would compose ambiguously.
    pub fn is_editable(&self, id: LayerId) -> bool {
        self.edits.keys().all(|&edited| {
            edited == id || !(self.contains(id, edited) || self.contains(edited, id))
        })
    }

    /// Whether `inner` is a descendant of `outer`.
    fn contains(&self, outer: LayerId, inner: LayerId) -> bool {
        let mut current = self.layers[inner.0 as usize].parent;
        while let Some(parent) = current {
            if parent == outer {
                return true;
            }
            current = self.layers[parent.0 as usize].parent;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, LayerKind, NoteTarget, Point, Rect};

    fn note(document: &mut Document) -> AnnotationId {
        document.add(
            Style {
                color: Color::BLACK,
                size: 2.0,
            },
            Shape::Note {
                target: NoteTarget::Point(Point::new(1.0, 1.0)),
                comment: String::new(),
            },
        )
    }

    #[test]
    fn deleting_a_note_renumbers_the_later_ones() {
        let mut document = Document::new(10, 10);
        let first = note(&mut document);
        let second = note(&mut document);
        document.remove(first);

        let numbers: Vec<_> = document
            .numbered()
            .map(|(annotation, number)| (annotation.id, number))
            .collect();
        assert_eq!(numbers, vec![(second, Some(1))]);
    }

    #[test]
    fn ids_are_not_reused_after_undoing_an_add() {
        let mut document = Document::new(10, 10);
        let before = document.snapshot();
        let undone = note(&mut document);
        document.restore(before);

        assert_ne!(note(&mut document), undone);
    }

    fn layer(id: u32, parent: Option<u32>, min: f32, max: f32) -> Layer {
        Layer {
            id: LayerId(id),
            source: Rect::from_corners(Point::new(min, min), Point::new(max, max)),
            kind: LayerKind::Region,
            parent: parent.map(LayerId),
        }
    }

    fn moved(document: &Document, id: u32) -> LayerEdit {
        let source = document.layer(LayerId(id)).unwrap().source;
        LayerEdit {
            target: source.translate(1.0, 0.0),
            text: None,
            removed: false,
        }
    }

    #[test]
    fn an_edited_layer_locks_its_ancestors_and_descendants_but_not_siblings() {
        let mut document = Document::new(100, 100);
        document.set_layers(vec![
            layer(0, None, 0.0, 90.0),
            layer(1, Some(0), 10.0, 40.0),
            layer(2, Some(1), 20.0, 30.0),
            layer(3, Some(0), 50.0, 80.0),
        ]);
        document.set_edit(LayerId(1), moved(&document, 1));

        assert!(document.is_editable(LayerId(1)));
        assert!(!document.is_editable(LayerId(0)));
        assert!(!document.is_editable(LayerId(2)));
        assert!(document.is_editable(LayerId(3)));
    }

    #[test]
    fn moving_a_layer_back_to_its_source_leaves_no_edit() {
        let mut document = Document::new(100, 100);
        document.set_layers(vec![layer(0, None, 10.0, 20.0)]);
        document.set_edit(LayerId(0), moved(&document, 0));
        let back = LayerEdit::unchanged(document.layer(LayerId(0)).unwrap());
        document.set_edit(LayerId(0), back);

        assert_eq!(document.edits().count(), 0);
    }
}
