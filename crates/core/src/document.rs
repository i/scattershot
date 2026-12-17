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
    crop: Option<Rect>,
    /// In creation order, so `AnnotationId`s ascend and can be binary-searched.
    annotations: Vec<Annotation>,
    next_id: u64,
    layers: Vec<Layer>,
    copies: Vec<Layer>,
    next_copy_id: u32,
    edits: BTreeMap<LayerId, LayerEdit>,
    /// Visual order, bottom to top, of every annotation exactly once and of
    /// the layers the user raised. A layer not in it is at the baseline rank
    /// zero, under all of it.
    stack: Vec<Entry>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Mark(AnnotationId),
    Layer(LayerId),
}

/// Everything undo restores. Detected layers are not in it: they are
/// detected once and never change.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    crop: Option<Rect>,
    annotations: Vec<Annotation>,
    copies: Vec<Layer>,
    edits: BTreeMap<LayerId, LayerEdit>,
    stack: Vec<Entry>,
}

impl Document {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            crop: None,
            annotations: Vec::new(),
            next_id: 1,
            layers: Vec::new(),
            copies: Vec::new(),
            next_copy_id: 0,
            edits: BTreeMap::new(),
            stack: Vec::new(),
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

    pub fn crop(&self) -> Option<Rect> {
        self.crop
    }

    /// The visible frame in original screenshot pixels.
    pub fn frame(&self) -> Rect {
        self.crop.unwrap_or_else(|| self.image_bounds())
    }

    /// Sets the visible frame without moving or deleting anything in the screenshot.
    pub fn set_crop(&mut self, frame: Rect) {
        let image = self.image_bounds();
        assert!(
            frame == frame.rounded()
                && image.contains_rect(frame)
                && frame.width() > 0.0
                && frame.height() > 0.0,
            "a crop must contain whole pixels inside the screenshot"
        );
        self.crop = (frame != image).then_some(frame);
    }

    fn image_bounds(&self) -> Rect {
        Rect::from_origin_size(crate::Point::default(), self.size())
    }

    /// In creation order. Visual order is `stacked_marks`.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    /// Annotations bottom to top with their visual ranks: positive and
    /// ascending, shared with `layer_rank`.
    pub fn stacked_marks(&self) -> impl DoubleEndedIterator<Item = (usize, &Annotation)> {
        self.stack
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| match *entry {
                Entry::Mark(id) => self.get(id).map(|annotation| (index + 1, annotation)),
                Entry::Layer(_) => None,
            })
    }

    pub fn add(&mut self, style: Style, shape: Shape) -> AnnotationId {
        let id = AnnotationId(self.next_id);
        self.next_id += 1;
        self.annotations.push(Annotation { id, style, shape });
        self.stack.push(Entry::Mark(id));
        id
    }

    fn index_of(&self, id: AnnotationId) -> Option<usize> {
        self.annotations
            .binary_search_by_key(&id.0, |annotation| annotation.id.0)
            .ok()
    }

    pub fn get(&self, id: AnnotationId) -> Option<&Annotation> {
        self.index_of(id).map(|index| &self.annotations[index])
    }

    pub fn get_mut(&mut self, id: AnnotationId) -> Option<&mut Annotation> {
        let index = self.index_of(id)?;
        Some(&mut self.annotations[index])
    }

    pub fn remove(&mut self, id: AnnotationId) {
        if let Some(index) = self.index_of(id) {
            self.annotations.remove(index);
            self.stack.retain(|&entry| entry != Entry::Mark(id));
        }
    }

    /// Moves annotation `id` above everything else.
    pub fn raise_mark(&mut self, id: AnnotationId) {
        if self.index_of(id).is_none() || self.stack.last() == Some(&Entry::Mark(id)) {
            return;
        }
        self.stack.retain(|&entry| entry != Entry::Mark(id));
        self.stack.push(Entry::Mark(id));
    }

    /// Whether any layer holds a rank, edited or not.
    pub fn has_raised_layers(&self) -> bool {
        self.stack.len() > self.annotations.len()
    }

    /// The visual rank of a layer's pixels: zero unless the layer, or a layer
    /// it rides in, was raised and is edited. A raised layer that has no edit
    /// shows nothing of its own, so its rank does not count.
    pub fn layer_rank(&self, id: LayerId) -> usize {
        if !self.has_raised_layers() {
            return 0;
        }
        let mut rank = 0;
        let mut current = Some(id);
        while let Some(layer) = current {
            if self.edits.contains_key(&layer)
                && let Some(position) = self.stack.iter().position(|&e| e == Entry::Layer(layer))
            {
                rank = rank.max(position + 1);
            }
            current = self.container(layer);
        }
        rank
    }

    /// Moves layers above everything else, keeping the order they had. Layers
    /// riding in a raised layer follow it without being listed.
    pub fn raise_layers(&mut self, ids: impl Iterator<Item = LayerId>) {
        let mut group: Vec<LayerId> = ids.filter(|&id| self.layer(id).is_some()).collect();
        group.sort_by_key(|&id| (self.layer_rank(id), id));
        group.dedup();
        self.stack
            .retain(|entry| !matches!(entry, Entry::Layer(id) if group.contains(id)));
        self.stack.extend(group.into_iter().map(Entry::Layer));
    }

    /// Forgets the rank of every layer without an edit: raising one reserves
    /// its place before its first edit, and a drag that edits nothing leaves
    /// the reservation behind.
    pub fn prune_layer_order(&mut self) {
        let edits = &self.edits;
        self.stack
            .retain(|entry| !matches!(entry, Entry::Layer(id) if !edits.contains_key(id)));
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            crop: self.crop,
            annotations: self.annotations.clone(),
            copies: self.copies.clone(),
            edits: self.edits.clone(),
            stack: self.stack.clone(),
        }
    }

    /// Swaps in an earlier state, as undo and redo do. The id counters are
    /// kept, so an id handed out after the swap is still new.
    pub fn restore(&mut self, snapshot: Snapshot) {
        self.crop = snapshot.crop;
        self.annotations = snapshot.annotations;
        self.copies = snapshot.copies;
        self.edits = snapshot.edits;
        self.stack = snapshot.stack;
    }

    /// Whether the document is in the state `snapshot` recorded.
    pub fn is_at(&self, snapshot: &Snapshot) -> bool {
        self.crop == snapshot.crop
            && self.annotations == snapshot.annotations
            && self.copies == snapshot.copies
            && self.edits == snapshot.edits
            && self.stack == snapshot.stack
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
                self.placement(inner),
                self.layer(inner).expect("the copied layer exists").source,
                self.layer(container).expect("the container exists").source,
                self.placement(container),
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
        self.stack
            .retain(|entry| !matches!(entry, Entry::Layer(layer) if removed.contains(layer)));
        for id in removed {
            self.edits.remove(&id);
        }
    }

    /// The layer `id` rides in: the copy it was pasted in, or, for a
    /// detected layer, the smallest edited layer whose pixels contain it.
    pub fn container(&self, id: LayerId) -> Option<LayerId> {
        if self.is_copy(id) {
            self.layer(id).expect("the layer exists").parent
        } else {
            self.enclosing_edit(id, None)
        }
    }

    /// The smallest edited detected layer containing detected layer `id`,
    /// counting `also` as edited.
    fn enclosing_edit(&self, id: LayerId, also: Option<LayerId>) -> Option<LayerId> {
        let source = self.layer(id).expect("the layer exists").source;
        let area = |rect: Rect| rect.width() * rect.height();
        self.edits
            .keys()
            .copied()
            .chain(also)
            .filter(|&outer| outer != id && !self.is_copy(outer))
            .map(|outer| (outer, self.layer(outer).expect("the layer exists").source))
            // Of two layers with the same pixels, the earlier one holds
            // the other, so neither ends up inside itself.
            .filter(|&(outer, rect)| rect.contains_rect(source) && (rect != source || outer < id))
            .min_by(|(a, a_rect), (b, b_rect)| {
                area(*a_rect).total_cmp(&area(*b_rect)).then(b.cmp(a))
            })
            .map(|(outer, _)| outer)
    }

    /// Whether copy `inner` was pasted inside copy `outer`, at any depth.
    pub fn copy_contains(&self, outer: LayerId, inner: LayerId) -> bool {
        if !self.is_copy(inner) {
            return false;
        }
        let mut current = self.container(inner);
        while let Some(container) = current {
            if container == outer {
                return true;
            }
            current = self.container(container);
        }
        false
    }

    /// Where a layer's pixels are drawn, removed or not: its edit's target;
    /// when unedited, where the layer it rides in put it, or its source.
    pub fn placement(&self, id: LayerId) -> Rect {
        match self.edits.get(&id) {
            Some(edit) => edit.target,
            None => self
                .resting_place(id)
                .unwrap_or_else(|| self.layer(id).expect("the layer exists").source),
        }
    }

    /// Where a layer sits in the layer it rides in until it is moved on its
    /// own: where its source sits in that layer's source.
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

    /// The edits the user made, in `edits` order: layers that ride in an
    /// edited layer and still sit in it unchanged are left out, since that
    /// layer already shows them.
    pub fn changes(&self) -> impl Iterator<Item = (&Layer, &LayerEdit)> {
        self.edits()
            .filter(|(layer, edit)| self.is_change(layer, edit))
    }

    /// Changes with a visible source or destination in the exported frame,
    /// in the same order as the comparison chips and written feedback.
    pub fn framed_changes(&self) -> impl Iterator<Item = (&Layer, &LayerEdit)> {
        self.changes().filter(|(layer, edit)| {
            self.crop.is_none_or(|frame| {
                frame.overlaps(layer.source) || (!edit.removed && frame.overlaps(edit.target))
            })
        })
    }

    /// Whether `edit` changes `layer` by itself, not only by riding along.
    pub fn is_change(&self, layer: &Layer, edit: &LayerEdit) -> bool {
        edit.removed
            || edit.retypes(layer)
            || self
                .resting_place(layer.id)
                .is_none_or(|rest| rest != edit.target)
    }

    /// Where a layer shows now, or `None` when it is removed, rides in a
    /// layer that is gone, or lost part of its pixels to an edited layer
    /// crossing its edge.
    pub fn visible_place(&self, id: LayerId) -> Option<Rect> {
        let layer = self.layer(id).expect("the layer exists");
        if let Some(edit) = self.edits.get(&id)
            && self.is_change(layer, edit)
        {
            return (!edit.removed).then_some(edit.target);
        }
        let crossed = self.changes().any(|(edited, _)| {
            edited.id != id && self.overlaps(id, edited.id) && !self.nested(id, edited.id)
        });
        if crossed {
            return None;
        }
        match self.container(id) {
            Some(container) => {
                self.visible_place(container)?;
                self.resting_place(id)
            }
            None => Some(layer.source),
        }
    }

    /// Records how `id` should look. An edit that changes nothing is dropped,
    /// so dragging a layer back to where it was leaves no change behind.
    /// Moving a layer carries the edited layers riding in it.
    pub fn set_edit(&mut self, id: LayerId, edit: LayerEdit) {
        assert!(self.is_editable(id), "edits cross: see is_editable");
        assert!(
            !(edit.removed && self.is_copy(id) && self.container(id).is_none()),
            "pasted copies are deleted with remove_copy"
        );
        let before = self.placement(id);
        let riders = self.riders(id);
        let layer = self.layer(id).expect("the edited layer exists");
        if edit.changes(layer) {
            self.edits.insert(id, edit);
        } else {
            self.edits.remove(&id);
        }
        self.carry(id, riders, before);
    }

    /// The layers riding in `id` that have edits to carry: copies pasted in
    /// it, or edited detected layers it would be the container of once
    /// edited.
    fn riders(&self, id: LayerId) -> Vec<LayerId> {
        if self.is_copy(id) {
            return self
                .copies
                .iter()
                .filter(|copy| copy.parent == Some(id))
                .map(|copy| copy.id)
                .collect();
        }
        self.edits
            .keys()
            .copied()
            .filter(|&inner| {
                !self.is_copy(inner) && self.enclosing_edit(inner, Some(id)) == Some(id)
            })
            .collect()
    }

    fn carry(&mut self, id: LayerId, riders: Vec<LayerId>, before: Rect) {
        let after = self.placement(id);
        if after == before {
            return;
        }
        let source = self.layer(id).expect("the container exists").source;
        for inner in riders {
            let mut edit = self.edits.get(&inner).cloned().unwrap_or_else(|| {
                LayerEdit::unchanged(self.layer(inner).expect("the rider exists"))
            });
            let inner_source = self.layer(inner).expect("the rider exists").source;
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

    /// Whether `id` may take an edit: no other edited layer may cross its
    /// edge. An edit moves a whole block of pixels; a layer inside an edited
    /// one rides along and is edited relative to it, but a crossing edit
    /// would move some pixels twice. This goes by area, not by the layer
    /// tree: detection can leave a layer inside another, or crossing its
    /// edge, without making it a child.
    pub fn is_editable(&self, id: LayerId) -> bool {
        self.edits
            .keys()
            .all(|&edited| edited == id || !self.overlaps(id, edited) || self.nested(id, edited))
    }

    /// Whether one layer's pixels contain the other's.
    fn nested(&self, a: LayerId, b: LayerId) -> bool {
        let source = |id| self.layer(id).expect("the layer exists").source;
        source(a).contains_rect(source(b)) || source(b).contains_rect(source(a))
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
    fn layers_inside_or_around_an_edited_layer_can_still_be_edited() {
        let mut document = Document::new(100, 100);
        document.set_layers(vec![
            layer(0, None, 0.0, 90.0),
            layer(1, Some(0), 10.0, 40.0),
            layer(2, Some(1), 20.0, 30.0),
            layer(3, Some(0), 50.0, 80.0),
        ]);
        document.set_edit(LayerId(1), moved(&document, 1));

        for id in 0..4 {
            assert!(document.is_editable(LayerId(id)), "layer {id}");
        }
    }

    #[test]
    fn an_edited_layer_locks_only_layers_crossing_its_edge() {
        let mut document = Document::new(100, 100);
        document.set_layers(vec![
            layer(0, None, 10.0, 50.0),
            layer(1, None, 20.0, 30.0),
            layer(2, None, 40.0, 70.0),
            layer(3, None, 50.0, 80.0),
        ]);
        document.set_edit(LayerId(0), moved(&document, 0));

        assert!(document.is_editable(LayerId(1)), "inside, outside the tree");
        assert!(!document.is_editable(LayerId(2)), "crossing the edge");
        assert!(document.is_editable(LayerId(3)), "only touching the corner");
        let copy = document.paste(
            LayerId(1),
            Rect::from_corners(Point::new(0.0, 0.0), Point::new(10.0, 10.0)),
        );
        assert!(document.is_editable(copy));
    }

    #[test]
    fn a_layer_inside_a_moved_layer_is_edited_where_it_rides_and_keeps_riding() {
        let mut document = Document::new(200, 100);
        document.set_layers(vec![layer(0, None, 10.0, 50.0), layer(1, None, 20.0, 30.0)]);
        let card = |left: f32| LayerEdit {
            target: rect(left, 10.0, left + 40.0, 50.0),
            text: None,
            removed: false,
        };
        document.set_edit(LayerId(0), card(110.0));
        assert_eq!(
            document.placement(LayerId(1)),
            rect(120.0, 20.0, 130.0, 30.0)
        );
        assert_eq!(document.container(LayerId(1)), Some(LayerId(0)));
        assert_eq!(document.changes().count(), 1);

        let label = LayerEdit {
            target: rect(125.0, 20.0, 135.0, 30.0),
            text: None,
            removed: false,
        };
        document.set_edit(LayerId(1), label);
        document.set_edit(LayerId(0), card(60.0));

        assert_eq!(
            document.edit(LayerId(1)).unwrap().target,
            rect(75.0, 20.0, 85.0, 30.0)
        );
        assert_eq!(document.changes().count(), 2);
    }

    #[test]
    fn moving_a_layer_carries_a_layer_edited_inside_it_before() {
        let mut document = Document::new(200, 100);
        document.set_layers(vec![layer(0, None, 10.0, 50.0), layer(1, None, 20.0, 30.0)]);
        let retyped = LayerEdit {
            text: Some("New".into()),
            ..LayerEdit::unchanged(document.layer(LayerId(1)).unwrap())
        };
        document.set_edit(LayerId(1), retyped);
        assert!(document.is_editable(LayerId(0)));
        document.set_edit(LayerId(0), moved(&document, 0));

        assert_eq!(
            document.edit(LayerId(1)).unwrap().target,
            rect(21.0, 20.0, 31.0, 30.0)
        );
        document.set_edit(
            LayerId(0),
            LayerEdit::unchanged(document.layer(LayerId(0)).unwrap()),
        );
        assert_eq!(
            document.edit(LayerId(1)).unwrap().target,
            rect(20.0, 20.0, 30.0, 30.0)
        );
    }

    #[test]
    fn a_layer_inside_a_removed_layer_is_gone_unless_it_was_moved_out() {
        let mut document = Document::new(200, 100);
        document.set_layers(vec![
            layer(0, None, 10.0, 50.0),
            layer(1, None, 20.0, 30.0),
            layer(2, None, 35.0, 45.0),
        ]);
        let moved_out = LayerEdit {
            target: rect(120.0, 20.0, 130.0, 30.0),
            text: None,
            removed: false,
        };
        document.set_edit(LayerId(1), moved_out);
        let removed = LayerEdit {
            removed: true,
            ..LayerEdit::unchanged(document.layer(LayerId(0)).unwrap())
        };
        document.set_edit(LayerId(0), removed);

        assert_eq!(document.visible_place(LayerId(0)), None);
        assert_eq!(
            document.visible_place(LayerId(1)),
            Some(rect(120.0, 20.0, 130.0, 30.0))
        );
        assert_eq!(document.visible_place(LayerId(2)), None);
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
