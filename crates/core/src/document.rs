use std::collections::BTreeMap;

use crate::{Annotation, AnnotationId, Layer, LayerEdit, LayerId, Rect, Shape, Size, Style};

/// What the user did to one screenshot: the marks drawn over it, the edits
/// made to its detected layers, and the copies of layers pasted onto it. The
/// pixels are not held here: the screenshot is immutable input, and every
/// coordinate is one of its pixels.
#[derive(Clone, Debug)]
pub struct Document {
    width: u32,
    height: u32,
    annotations: Vec<Annotation>,
    next_id: u64,
    layers: Vec<Layer>,
    copies: Vec<Layer>,
    next_copy_id: u32,
    edits: BTreeMap<LayerId, LayerEdit>,
}

/// Everything undo restores. Detected layers are not in it: they are
/// detected once and never change.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    annotations: Vec<Annotation>,
    copies: Vec<Layer>,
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
            copies: Vec::new(),
            next_copy_id: 0,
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
            copies: self.copies.clone(),
            edits: self.edits.clone(),
        }
    }

    /// Swaps in an earlier state, as undo and redo do. The id counters are
    /// kept, so an id handed out after the swap is still new.
    pub fn restore(&mut self, snapshot: Snapshot) {
        self.annotations = snapshot.annotations;
        self.copies = snapshot.copies;
        self.edits = snapshot.edits;
    }

    /// Whether the document is in the state `snapshot` recorded.
    pub fn is_at(&self, snapshot: &Snapshot) -> bool {
        self.annotations == snapshot.annotations
            && self.copies == snapshot.copies
            && self.edits == snapshot.edits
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
        self.next_copy_id = layers.len() as u32;
        self.layers = layers;
    }

    /// Detected layers, in id order.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// Pasted copies, in paste order. Each is drawn over every detected layer
    /// and every earlier copy.
    pub fn copies(&self) -> &[Layer] {
        &self.copies
    }

    /// Detected layers, then copies: bottom to top.
    pub fn all_layers(&self) -> impl Iterator<Item = &Layer> {
        self.layers.iter().chain(&self.copies)
    }

    /// A detected layer or a copy.
    pub fn layer(&self, id: LayerId) -> Option<&Layer> {
        self.layers
            .get(id.0 as usize)
            .or_else(|| self.copies.iter().find(|copy| copy.id == id))
    }

    pub fn is_copy(&self, id: LayerId) -> bool {
        id.0 as usize >= self.layers.len()
    }

    /// Pastes a copy of `of` at `target`, carrying its replacement text if it
    /// was retyped. The copy reads the same source pixels as `of`, sits in no
    /// layer and contains none, so it can always be edited.
    pub fn paste(&mut self, of: LayerId, target: Rect) -> LayerId {
        let original = self.layer(of).expect("the copied layer exists");
        let copy = Layer {
            id: LayerId(self.next_copy_id),
            source: original.source,
            kind: original.kind.clone(),
            parent: None,
        };
        let edit = LayerEdit {
            target,
            text: self.edits.get(&of).and_then(|edit| edit.text.clone()),
            removed: false,
        };
        self.next_copy_id += 1;
        let id = copy.id;
        self.copies.push(copy);
        self.set_edit(id, edit);
        id
    }

    /// Deletes a copy outright: unlike a detected layer, it has no original
    /// position to leave empty.
    pub fn remove_copy(&mut self, id: LayerId) {
        assert!(self.is_copy(id), "only copies are deleted outright");
        self.copies.retain(|copy| copy.id != id);
        self.edits.remove(&id);
    }

    pub fn edit(&self, id: LayerId) -> Option<&LayerEdit> {
        self.edits.get(&id)
    }

    /// Every edited layer with its edit: detected layers in id order, then
    /// copies in paste order.
    pub fn edits(&self) -> impl Iterator<Item = (&Layer, &LayerEdit)> {
        self.edits
            .iter()
            .map(|(&id, edit)| (self.layer(id).expect("every edit belongs to a layer"), edit))
    }

    /// Records how `id` should look. An edit that changes nothing is dropped,
    /// so dragging a layer back to where it was leaves no change behind.
    pub fn set_edit(&mut self, id: LayerId, edit: LayerEdit) {
        assert!(self.is_editable(id), "edits never nest: see is_editable");
        assert!(
            !(edit.removed && self.is_copy(id)),
            "copies are deleted with remove_copy"
        );
        let layer = self.layer(id).expect("the edited layer exists");
        if edit.changes(layer) {
            self.edits.insert(id, edit);
        } else {
            self.edits.remove(&id);
        }
    }

    /// Whether `id` may take an edit: no other edited layer may share any of
    /// its pixels. An edit moves a whole block of pixels, so overlapping
    /// edits would move some pixels twice. This goes by area, not by the
    /// layer tree: detection can leave a layer inside another, or crossing
    /// its edge, without making it a child.
    pub fn is_editable(&self, id: LayerId) -> bool {
        self.edits
            .keys()
            .all(|&edited| edited == id || !self.overlaps(id, edited))
    }

    /// The edit that took `id`'s pixels with it: the edited layer that
    /// contains `id`, or one that crosses its edge and so carried off only
    /// part of it. An edited layer inside `id` leaves the rest of `id` in
    /// place, so it does not count. `id` must not be edited itself.
    pub fn carrier(&self, id: LayerId) -> Option<(&Layer, &LayerEdit)> {
        let source = self.layer(id).expect("the layer exists").source;
        self.edits().find(|(edited, _)| {
            self.overlaps(id, edited.id)
                && (edited.source.contains_rect(source) || !source.contains_rect(edited.source))
        })
    }

    /// Whether two layers share pixels, so they cannot both take an edit.
    /// Copies read their pixels without taking them, so they overlap nothing.
    pub fn overlaps(&self, a: LayerId, b: LayerId) -> bool {
        let source = |id| self.layer(id).expect("the layer exists").source;
        !self.is_copy(a) && !self.is_copy(b) && source(a).overlaps(source(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, LayerKind, Point, Rect};

    fn add_mark(document: &mut Document) -> AnnotationId {
        document.add(
            Style {
                color: Color::BLACK,
                size: 2.0,
            },
            Shape::Arrow {
                from: Point::new(1.0, 1.0),
                to: Point::new(8.0, 1.0),
            },
        )
    }

    #[test]
    fn ids_are_not_reused_after_undoing_an_add() {
        let mut document = Document::new(10, 10);
        let before = document.snapshot();
        let undone = add_mark(&mut document);
        document.restore(before);

        assert_ne!(add_mark(&mut document), undone);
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
    fn an_edited_layer_locks_every_layer_whose_pixels_it_overlaps() {
        let mut document = Document::new(100, 100);
        document.set_layers(vec![
            layer(0, None, 10.0, 50.0),
            layer(1, None, 20.0, 30.0),
            layer(2, None, 40.0, 70.0),
            layer(3, None, 50.0, 80.0),
        ]);
        document.set_edit(LayerId(0), moved(&document, 0));

        assert!(
            !document.is_editable(LayerId(1)),
            "inside, outside the tree"
        );
        assert!(!document.is_editable(LayerId(2)), "crossing the edge");
        assert!(document.is_editable(LayerId(3)), "only touching the corner");
        let copy = document.paste(
            LayerId(1),
            Rect::from_corners(Point::new(0.0, 0.0), Point::new(10.0, 10.0)),
        );
        assert!(document.is_editable(copy));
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

    #[test]
    fn a_copy_carries_the_retyped_text_and_stays_editable_inside_an_edited_layer() {
        let mut document = Document::new(100, 100);
        document.set_layers(vec![
            layer(0, None, 0.0, 90.0),
            Layer {
                kind: LayerKind::Text {
                    text: "Save".into(),
                    words: Vec::new(),
                },
                ..layer(1, Some(0), 10.0, 20.0)
            },
        ]);
        let source = document.layer(LayerId(1)).unwrap().source;
        document.set_edit(
            LayerId(1),
            LayerEdit {
                target: source,
                text: Some("Cancel".into()),
                removed: false,
            },
        );

        let copy = document.paste(LayerId(1), source.translate(30.0, 0.0));

        assert_eq!(document.layer(copy).unwrap().source, source);
        assert_eq!(document.layer(copy).unwrap().parent, None);
        assert_eq!(document.edit(copy).unwrap().text.as_deref(), Some("Cancel"));
        // The copy sits in no layer, so editing its original does not lock it.
        assert!(document.is_editable(copy));
        assert_eq!(document.edits().count(), 2);
    }

    #[test]
    fn undoing_a_paste_removes_the_copy_and_its_id_is_not_reused() {
        let mut document = Document::new(100, 100);
        document.set_layers(vec![layer(0, None, 10.0, 20.0)]);
        let source = document.layer(LayerId(0)).unwrap().source;
        let before = document.snapshot();
        let undone = document.paste(LayerId(0), source.translate(40.0, 0.0));
        document.restore(before);

        assert!(document.copies().is_empty());
        assert_eq!(document.edits().count(), 0);
        assert_ne!(
            document.paste(LayerId(0), source.translate(40.0, 0.0)),
            undone
        );
    }

    #[test]
    fn removing_a_copy_deletes_it_and_its_edit() {
        let mut document = Document::new(100, 100);
        document.set_layers(vec![layer(0, None, 10.0, 20.0)]);
        let source = document.layer(LayerId(0)).unwrap().source;
        let copy = document.paste(LayerId(0), source.translate(40.0, 0.0));
        document.remove_copy(copy);

        assert!(document.layer(copy).is_none());
        assert_eq!(document.edits().count(), 0);
    }
}
