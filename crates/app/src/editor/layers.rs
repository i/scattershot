use egui::Modifiers;
use scattershot_core::{Document, Layer, LayerEdit, LayerId, LayerKind, Point, Rect};

use super::layer_drag::LayerDrag;
use super::text_entry::{EntryTarget, TextEntry};
use super::{Editor, Selection};

pub(super) const HINT: &str = "Drag to move, corners to resize (Shift keeps proportions), Shift+click to add, double-click for the parent, Enter to retype, or Delete to remove.";

pub(super) const NESTED_SELECTION: &str =
    "Cannot select a layer together with its parent or descendant.";

impl Editor {
    pub(super) fn selected_layers(&self) -> &[LayerId] {
        match &self.selection {
            Some(Selection::Layers(ids)) => ids,
            _ => &[],
        }
    }

    pub(super) fn selected_layer(&self) -> Option<LayerId> {
        match self.selected_layers() {
            &[id] => Some(id),
            _ => None,
        }
    }

    pub(super) fn click_layer(&mut self, point: Point, modifiers: Modifiers, double: bool) {
        self.clear_layer_selection_notice();
        if modifiers.command {
            self.select_layer(hit(&self.document, point));
        } else if modifiers.shift {
            if let Some(id) = hit(&self.document, point) {
                if let Some(Selection::Layers(ids)) = &mut self.selection
                    && let Some(index) = ids.iter().position(|&selected| selected == id)
                {
                    ids.remove(index);
                    if ids.is_empty() {
                        self.selection = None;
                    }
                } else {
                    self.add_selected_layer(id);
                }
            }
        } else if let Some(id) = self.selected_at(point) {
            if double
                && let Some(parent) = self
                    .document
                    .layer(id)
                    .expect("the selected layer exists")
                    .parent
            {
                self.select_layer(Some(parent));
            }
        } else {
            self.select_layer(hit(&self.document, point));
        }
    }

    pub(super) fn grab_layer(
        &mut self,
        press: Point,
        radius: f32,
        shift: bool,
    ) -> Option<LayerDrag> {
        self.clear_layer_selection_notice();
        if let Some(id) = self.selected_layer()
            && self.document.is_editable(id)
            && let Some(rect) = self.layer_rect(id)
            && let Some(corner) = closest_corner(rect, press, radius)
        {
            return Some(LayerDrag::resize(press, id, rect, corner));
        }

        if shift {
            let id = hit(&self.document, press)?;
            if !self.selected_layers().contains(&id) && !self.add_selected_layer(id) {
                return None;
            }
        } else if self.selected_at(press).is_none() {
            self.select_layer(hit(&self.document, press));
        }

        let ids = self.selected_layers();
        if ids.is_empty() || ids.iter().any(|&id| !self.document.is_editable(id)) {
            return None;
        }
        let rects = ids.iter().map(|&id| {
            (
                id,
                self.layer_rect(id).expect("a selected layer is visible"),
            )
        });
        Some(LayerDrag::move_layers(press, rects))
    }

    pub(super) fn remove_layers(&mut self) {
        self.clear_layer_selection_notice();
        let Some(Selection::Layers(ids)) = &self.selection else {
            return;
        };
        self.history.record(&self.document);
        for &id in ids {
            if self.document.is_editable(id) {
                let mut edit = current_edit(&self.document, id);
                edit.removed = true;
                self.document.set_edit(id, edit);
            }
        }
        self.history.settle(&self.document);
        self.drop_stale_selection();
    }

    pub(super) fn layer_lock_reason(&self) -> Option<&'static str> {
        let doc = &self.document;
        let id = self
            .selected_layers()
            .iter()
            .copied()
            .find(|&id| !doc.is_editable(id))?;
        let mut parent = doc.layer(id).expect("the selected layer exists").parent;
        while let Some(id) = parent {
            if doc.edit(id).is_some() {
                return Some("This layer cannot be edited: an edited layer contains it.");
            }
            parent = doc.layer(id).expect("the parent exists").parent;
        }
        Some("This layer cannot be edited: an edited layer sits inside it.")
    }

    pub(super) fn retype_layer(&mut self) {
        let Some(id) = self.selected_layer() else {
            return;
        };
        if !self.document.is_editable(id) {
            return;
        }
        let layer = self.document.layer(id).expect("the selected layer exists");
        let LayerKind::Text { text } = &layer.kind else {
            return;
        };
        let buffer = self
            .document
            .edit(id)
            .and_then(|edit| edit.text.as_ref())
            .unwrap_or(text)
            .clone();
        self.finish_drag();
        self.history.record(&self.document);
        self.text_entry = Some(TextEntry::new(EntryTarget::Layer(id), buffer));
    }

    pub(super) fn clear_layer_selection_notice(&mut self) {
        if self.status == NESTED_SELECTION {
            HINT.clone_into(&mut self.status);
        }
    }

    fn select_layer(&mut self, id: Option<LayerId>) {
        match (&mut self.selection, id) {
            (Some(Selection::Layers(ids)), Some(id)) => {
                ids.clear();
                ids.push(id);
            }
            (_, Some(id)) => self.selection = Some(Selection::Layers(vec![id])),
            (_, None) => self.selection = None,
        }
    }

    fn add_selected_layer(&mut self, id: LayerId) -> bool {
        if self.selected_layers().iter().any(|&other| {
            is_ancestor(&self.document, other, id) || is_ancestor(&self.document, id, other)
        }) {
            NESTED_SELECTION.clone_into(&mut self.status);
            return false;
        }
        if let Some(Selection::Layers(ids)) = &mut self.selection {
            ids.push(id);
        } else {
            self.select_layer(Some(id));
        }
        true
    }

    fn selected_at(&self, point: Point) -> Option<LayerId> {
        self.selected_layers()
            .iter()
            .rev()
            .copied()
            .find(|&id| self.layer_rect(id).is_some_and(|rect| rect.contains(point)))
    }

    fn layer_rect(&self, id: LayerId) -> Option<Rect> {
        visible_rect(
            &self.document,
            self.document.layer(id).expect("the selected layer exists"),
        )
    }
}

fn is_ancestor(document: &Document, ancestor: LayerId, mut id: LayerId) -> bool {
    while let Some(parent) = document.layer(id).expect("the layer exists").parent {
        if parent == ancestor {
            return true;
        }
        id = parent;
    }
    false
}

fn closest_corner(rect: Rect, press: Point, radius: f32) -> Option<usize> {
    rect.corners()
        .into_iter()
        .enumerate()
        .map(|(index, corner)| (index, corner.distance(press)))
        .filter(|&(_, distance)| distance <= radius)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(index, _)| index)
}

pub(super) fn current_edit(document: &Document, id: LayerId) -> LayerEdit {
    document
        .edit(id)
        .cloned()
        .unwrap_or_else(|| LayerEdit::unchanged(document.layer(id).expect("the layer exists")))
}

pub(super) fn hit(document: &Document, point: Point) -> Option<LayerId> {
    document
        .layers()
        .iter()
        .rev()
        .filter_map(|layer| {
            let rect = visible_rect(document, layer)?;
            rect.contains(point)
                .then_some((layer.id, rect.width() * rect.height()))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(id, _)| id)
}

pub(super) fn visible_rect(document: &Document, layer: &Layer) -> Option<Rect> {
    if let Some(edit) = document.edit(layer.id) {
        return (!edit.removed).then_some(edit.target);
    }
    let mut parent = layer.parent;
    while let Some(id) = parent {
        let ancestor = document.layer(id).expect("the parent exists");
        if let Some(edit) = document.edit(id) {
            // An edited ancestor carries its descendants as part of its pixels.
            let project = |point: Point| {
                let source = ancestor.source;
                let target = edit.target;
                target.min().translate(
                    (point.x - source.min().x) * target.width() / source.width(),
                    (point.y - source.min().y) * target.height() / source.height(),
                )
            };
            return (!edit.removed).then(|| {
                Rect::from_corners(project(layer.source.min()), project(layer.source.max()))
            });
        }
        parent = ancestor.parent;
    }
    Some(layer.source)
}
