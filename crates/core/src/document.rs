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

    /// Pastes a copy of `of` at `target`, together with copies of the layers
    /// inside it, so a pasted card keeps labels that can be retyped. Each
    /// copy carries its original's replacement text, reads the same source
    /// pixels as its original, and can always be edited. Returns the copy of
    /// `of`; the other copies sit in it, or in each other, as their
    /// originals do, and ride along when it moves (see `set_edit`).
    pub fn paste(&mut self, of: LayerId, target: Rect) -> LayerId {
        // A copy's contents are where its copies put them; a detected
        // layer's are where detection found them.
        let copying_a_copy = self.is_copy(of);
        let position = |document: &Self, id| {
            if copying_a_copy {
                document.placement(id)
            } else {
                document.layer(id).expect("the copied layer exists").source
            }
        };
        let contents = self.contents(of);
        let top = self.paste_one(of, None, target);
        let mut pasted = vec![(of, top)];
        for (inner, container) in contents {
            let new_container = pasted
                .iter()
                .find(|&&(original, _)| original == container)
                .map(|&(_, copy)| copy)
                .expect("containers are pasted before their contents");
            let at = carried(
                position(self, inner),
                self.layer(inner).expect("the copied layer exists").source,
                self.layer(container).expect("the container exists").source,
                position(self, container),
                self.placement(new_container),
            );
            let copy = self.paste_one(inner, Some(new_container), at);
            pasted.push((inner, copy));
        }
        top
    }

    /// The layers inside `of`, each with the layer it sits in: `of` or an
    /// earlier entry. Containers come before their contents.
    fn contents(&self, of: LayerId) -> Vec<(LayerId, LayerId)> {
        if self.is_copy(of) {
            return self
                .copies
                .iter()
                .filter(|copy| self.copy_contains(of, copy.id))
                .map(|copy| (copy.id, copy.parent.expect("a copy inside another has one")))
                .collect();
        }
        let source = self.layers[of.0 as usize].source;
        let area = |layer: &Layer| layer.source.width() * layer.source.height();
        let mut inside: Vec<&Layer> = self
            .layers
            .iter()
            .filter(|layer| layer.id != of && source.contains_rect(layer.source))
            .collect();
        inside.sort_by(|a, b| area(b).total_cmp(&area(a)).then(a.id.cmp(&b.id)));
        inside
            .iter()
            .enumerate()
            .map(|(index, layer)| {
                // Larger layers come first, so the last one that contains
                // `layer` is the smallest.
                let container = inside[..index]
                    .iter()
                    .rfind(|outer| outer.source.contains_rect(layer.source))
                    .map_or(of, |outer| outer.id);
                (layer.id, container)
            })
            .collect()
    }

    fn paste_one(&mut self, of: LayerId, container: Option<LayerId>, target: Rect) -> LayerId {
        let original = self.layer(of).expect("the copied layer exists");
        let copy = Layer {
            id: LayerId(self.next_copy_id),
            source: original.source,
            kind: original.kind.clone(),
            parent: container,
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

    /// Deletes a pasted copy outright, with what is inside it: unlike a
    /// detected layer, it has no original position to leave empty.
    pub fn remove_copy(&mut self, id: LayerId) {
        assert!(self.is_copy(id), "only copies are deleted outright");
        let removed: Vec<LayerId> = self
            .copies
            .iter()
            .filter(|copy| copy.id == id || self.copy_contains(id, copy.id))
            .map(|copy| copy.id)
            .collect();
        self.copies.retain(|copy| !removed.contains(&copy.id));
        for id in removed {
            self.edits.remove(&id);
        }
    }

    /// The copy that copy `id` was pasted in, if it came with a container.
    pub fn container(&self, id: LayerId) -> Option<LayerId> {
        if self.is_copy(id) {
            self.layer(id).expect("the layer exists").parent
        } else {
            None
        }
    }

    /// Whether copy `inner` was pasted inside copy `outer`, at any depth.
    pub fn copy_contains(&self, outer: LayerId, inner: LayerId) -> bool {
        let mut current = self.container(inner);
        while let Some(container) = current {
            if container == outer {
                return true;
            }
            current = self.container(container);
        }
        false
    }

    /// Where a layer's pixels are drawn, removed or not: its edit's target,
    /// or its source when unedited.
    pub fn placement(&self, id: LayerId) -> Rect {
        self.edits.get(&id).map_or_else(
            || self.layer(id).expect("the layer exists").source,
            |edit| edit.target,
        )
    }

    /// Where a copy pasted in a container sits until it is moved on its
    /// own: where its original sits in the container's original.
    pub fn resting_place(&self, id: LayerId) -> Option<Rect> {
        let container = self.container(id)?;
        let source = self.layer(container).expect("the container exists").source;
        let layer = self.layer(id).expect("the layer exists");
        Some(
            layer
                .source
                .project(source, self.placement(container))
                .rounded(),
        )
    }

    /// The edits the user made, in `edits` order: copies that came inside a
    /// pasted container and still sit in it unchanged are left out, since
    /// the container's copy already shows them.
    pub fn changes(&self) -> impl Iterator<Item = (&Layer, &LayerEdit)> {
        self.edits().filter(|(layer, edit)| {
            edit.removed
                || edit.retypes(layer)
                || self
                    .resting_place(layer.id)
                    .is_none_or(|rest| rest != edit.target)
        })
    }

    /// Records how `id` should look. An edit that changes nothing is dropped,
    /// so dragging a layer back to where it was leaves no change behind.
    /// Moving a copy carries the copies pasted inside it.
    pub fn set_edit(&mut self, id: LayerId, edit: LayerEdit) {
        assert!(self.is_editable(id), "edits never nest: see is_editable");
        assert!(
            !(edit.removed && self.is_copy(id) && self.container(id).is_none()),
            "pasted copies are deleted with remove_copy"
        );
        let before = self.placement(id);
        let layer = self.layer(id).expect("the edited layer exists");
        if edit.changes(layer) {
            self.edits.insert(id, edit);
        } else {
            self.edits.remove(&id);
        }
        if self.is_copy(id) {
            self.carry_contents(id, before);
        }
    }

    fn carry_contents(&mut self, id: LayerId, before: Rect) {
        let after = self.placement(id);
        if after == before {
            return;
        }
        let source = self.layer(id).expect("the copy exists").source;
        let inside: Vec<LayerId> = self
            .copies
            .iter()
            .filter(|copy| copy.parent == Some(id))
            .map(|copy| copy.id)
            .collect();
        for inner in inside {
            let mut edit = self.edits.get(&inner).cloned().unwrap_or_else(|| {
                LayerEdit::unchanged(self.layer(inner).expect("the copy exists"))
            });
            let inner_source = self.layer(inner).expect("the copy exists").source;
            edit.target = carried(edit.target, inner_source, source, before, after);
            self.set_edit(inner, edit);
        }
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

/// Where a layer at `at` goes when the layer it sits in moves from `from` to
/// `to`. `source` and `container_source` are where the two are in the
/// screenshot. A layer still where the container's source puts it keeps
/// exactly that place, so moving or resizing the container again and again
/// cannot drift it by rounding.
fn carried(at: Rect, source: Rect, container_source: Rect, from: Rect, to: Rect) -> Rect {
    let resting = source.project(container_source, from).rounded();
    if at == resting {
        source.project(container_source, to)
    } else {
        at.project(from, to)
    }
    .rounded()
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

    fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        Rect::from_corners(Point::new(left, top), Point::new(right, bottom))
    }

    /// A card at (10, 10)-(50, 50) holding a title and, inside a badge, a
    /// figure.
    fn card() -> Document {
        let text = |id, parent, source, words: &str| Layer {
            id: LayerId(id),
            source,
            kind: LayerKind::Text {
                text: words.into(),
                words: Vec::new(),
            },
            parent: Some(LayerId(parent)),
        };
        let mut document = Document::new(200, 100);
        document.set_layers(vec![
            layer(0, None, 10.0, 50.0),
            text(1, 0, rect(14.0, 14.0, 30.0, 20.0), "Total"),
            Layer {
                source: rect(14.0, 30.0, 46.0, 46.0),
                ..layer(2, Some(0), 0.0, 0.0)
            },
            text(3, 2, rect(18.0, 34.0, 40.0, 42.0), "1,234"),
        ]);
        document
    }

    #[test]
    fn pasting_a_container_copies_what_is_inside_and_keeps_its_nesting() {
        let mut document = card();
        let card = document.paste(LayerId(0), rect(110.0, 10.0, 150.0, 50.0));

        let title = copy_of(&document, 1);
        let badge = copy_of(&document, 2);
        let figure = copy_of(&document, 3);
        assert_eq!(document.copies().len(), 4);
        assert_eq!(document.container(title), Some(card));
        assert_eq!(document.container(badge), Some(card));
        assert_eq!(document.container(figure), Some(badge));
        assert_eq!(document.placement(title), rect(114.0, 14.0, 130.0, 20.0));
        assert_eq!(document.placement(figure), rect(118.0, 34.0, 140.0, 42.0));
        assert!(
            document.copies()[0].id == card
                && document.copies().iter().position(|copy| copy.id == badge)
                    < document.copies().iter().position(|copy| copy.id == figure),
            "containers are drawn first, under what is in them"
        );
    }

    #[test]
    fn moving_a_copied_container_carries_its_contents_without_drifting() {
        let mut document = card();
        let card = document.paste(LayerId(0), rect(110.0, 10.0, 150.0, 50.0));
        let title = copy_of(&document, 1);
        // A resize drag sets a new size on every frame.
        for width in [43.0, 47.0, 52.0, 58.0, 61.0, 40.0] {
            document.set_edit(
                card,
                LayerEdit {
                    target: rect(110.0, 10.0, 110.0 + width, 50.0),
                    text: None,
                    removed: false,
                },
            );
        }
        assert_eq!(document.placement(title), rect(114.0, 14.0, 130.0, 20.0));

        let nudged = rect(116.0, 15.0, 132.0, 21.0);
        document.set_edit(
            title,
            LayerEdit {
                target: nudged,
                text: None,
                removed: false,
            },
        );
        document.set_edit(
            card,
            LayerEdit {
                target: rect(130.0, 40.0, 170.0, 80.0),
                text: None,
                removed: false,
            },
        );
        assert_eq!(document.placement(title), nudged.translate(20.0, 30.0));
    }

    #[test]
    fn removing_a_pasted_container_removes_its_contents() {
        let mut document = card();
        let card = document.paste(LayerId(0), rect(110.0, 10.0, 150.0, 50.0));
        document.remove_copy(card);

        assert!(document.copies().is_empty());
        assert_eq!(document.edits().count(), 0);
    }

    #[test]
    fn changes_leave_out_contents_that_only_ride_along() {
        let mut document = card();
        let card = document.paste(LayerId(0), rect(110.0, 10.0, 150.0, 50.0));
        let (title, badge, figure) = (
            copy_of(&document, 1),
            copy_of(&document, 2),
            copy_of(&document, 3),
        );
        let retyped = LayerEdit {
            text: Some("Churn".into()),
            ..document.edit(title).unwrap().clone()
        };
        document.set_edit(title, retyped);
        let removed = LayerEdit {
            removed: true,
            ..document.edit(figure).unwrap().clone()
        };
        document.set_edit(figure, removed);

        let changed: Vec<_> = document.changes().map(|(layer, _)| layer.id).collect();
        assert_eq!(changed, [card, figure, title], "in paste order");
        assert_eq!(document.container(figure), Some(badge));
        assert_eq!(
            document.resting_place(figure),
            Some(rect(118.0, 34.0, 140.0, 42.0))
        );
    }

    /// The copy pasted from detected layer `original`.
    fn copy_of(document: &Document, original: u32) -> LayerId {
        let source = document.layer(LayerId(original)).unwrap().source;
        document
            .copies()
            .iter()
            .find(|copy| copy.source == source)
            .expect("the layer was copied")
            .id
    }
}
