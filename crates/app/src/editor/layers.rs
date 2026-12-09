use egui::Modifiers;
use scattershot_core::{Document, Layer, LayerEdit, LayerId, LayerKind, Point, Rect};

use crate::config::CopyModifier;

use super::gesture::{ActiveGesture, clamp_to_image};
use super::layer_drag::LayerDrag;
use super::text_entry::{EntryTarget, TextEntry};
use super::{Editor, Selection};

pub(super) const OVERLAPPING_SELECTION: &str =
    "Cannot select layers that overlap: moving both would move some pixels twice.";

impl Editor {
    /// The Select tool's status-bar hint, naming the configured copy-drag
    /// modifier.
    pub(super) fn select_hint(&self) -> &'static str {
        match self.keys.copy_drag {
            CopyModifier::Command => {
                "Drag to move or box-select · Shift to add · ⌘-drag or ⌘C/V to copy · Double-click text to edit · Delete to remove"
            }
            CopyModifier::Option => {
                "Drag to move or box-select · Shift to add · ⌥-drag or ⌘C/V to copy · Double-click text to edit · Delete to remove"
            }
        }
    }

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
                } else if !self.add_selected_layer(id) {
                    OVERLAPPING_SELECTION.clone_into(&mut self.status);
                }
            }
        } else {
            match self.target_at(point) {
                Some(id) if self.selected_layers().contains(&id) => {
                    if !double {
                        return;
                    }
                    let layer = self.document.layer(id).expect("the selected layer exists");
                    if matches!(layer.kind, LayerKind::Text { .. }) {
                        self.retype_layer();
                    } else if let Some(parent) = layer.parent {
                        self.select_layer(Some(parent));
                    }
                }
                id => self.select_layer(id),
            }
        }
    }

    pub(super) fn grab_layer_or_marquee(
        &mut self,
        press: Point,
        radius: f32,
        shift: bool,
    ) -> Option<ActiveGesture> {
        self.clear_layer_selection_notice();
        if let Some(id) = self.selected_layer()
            && self.document.is_editable(id)
            && let Some(rect) = self.layer_rect(id)
            && let Some(corner) = closest_corner(rect, press, radius)
        {
            let drag = LayerDrag::resize(press, id, rect, corner);
            return Some(ActiveGesture::Layer(drag));
        }

        let target = self.target_at(press);
        let selected = target.is_some_and(|id| self.selected_layers().contains(&id));
        if !selected {
            let Some(id) = target.filter(|&id| {
                !self
                    .document
                    .all_layers()
                    .any(|layer| layer.parent == Some(id))
            }) else {
                let anchor = clamp_to_image(press, self.document.size());
                return Some(ActiveGesture::Marquee {
                    anchor,
                    bounds: Rect::from_corners(anchor, anchor),
                });
            };
            if shift {
                if !self.add_selected_layer(id) {
                    OVERLAPPING_SELECTION.clone_into(&mut self.status);
                    return None;
                }
            } else {
                self.select_layer(Some(id));
            }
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
        Some(ActiveGesture::Layer(LayerDrag::move_layers(press, rects)))
    }

    /// What the box being dragged would select if released now, or `None`
    /// when no box is being dragged. The canvas draws it as the selection.
    pub(super) fn marquee_preview(&self, additive: bool) -> Option<Vec<LayerId>> {
        let Some(ActiveGesture::Marquee { bounds, anchor }) = self.gesture else {
            return None;
        };
        Some(self.marquee_selection(bounds, anchor, additive))
    }

    pub(super) fn select_in_marquee(&mut self, bounds: Rect, anchor: Point, additive: bool) {
        let ids = self.marquee_selection(bounds, anchor, additive);
        if !ids.is_empty() {
            self.selection = Some(Selection::Layers(ids));
        } else if !additive {
            self.selection = None;
        }
    }

    /// Every editable layer the box touches, outermost first, apart from the
    /// containers the drag started in: dragging inside a card picks its
    /// contents, not the card. With `additive`, they follow the current
    /// selection. A layer sharing pixels with one already picked is skipped.
    fn marquee_selection(&self, bounds: Rect, anchor: Point, additive: bool) -> Vec<LayerId> {
        let mut ids = if additive {
            self.selected_layers().to_vec()
        } else {
            Vec::new()
        };
        let mut candidates: Vec<_> = self
            .document
            .all_layers()
            .filter(|layer| {
                !ids.contains(&layer.id)
                    && visible_rect(&self.document, layer)
                        .is_some_and(|rect| bounds.overlaps(rect) && !rect.contains(anchor))
                    && self.document.is_editable(layer.id)
            })
            .map(|layer| (layer.id, layer.source.width() * layer.source.height()))
            .collect();
        // Detection may omit a parent link; prioritize the enclosing source by area.
        candidates.sort_unstable_by(|(a, area_a), (b, area_b)| {
            area_b.total_cmp(area_a).then_with(|| a.0.cmp(&b.0))
        });
        for (id, _) in candidates {
            if !ids
                .iter()
                .any(|&other| move_together(&self.document, other, id))
            {
                ids.push(id);
            }
        }
        ids
    }

    pub(super) fn remove_layers(&mut self) {
        self.clear_layer_selection_notice();
        let Some(Selection::Layers(ids)) = &self.selection else {
            return;
        };
        self.history.record(&self.document);
        for &id in ids {
            if self.document.is_copy(id) && self.document.container(id).is_none() {
                self.document.remove_copy(id);
            } else if self.document.is_editable(id) {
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
        match doc.carrier(id) {
            Some((carrier, _)) if carrier.source.contains_rect(doc.layer(id)?.source) => {
                Some("This layer cannot be edited: an edited layer contains it.")
            }
            Some(_) => Some("This layer cannot be edited: an edited layer overlaps it."),
            None => Some("This layer cannot be edited: an edited layer sits inside it."),
        }
    }

    pub(super) fn retype_layer(&mut self) {
        let Some(id) = self.selected_layer() else {
            return;
        };
        if !self.document.is_editable(id) {
            return;
        }
        let layer = self.document.layer(id).expect("the selected layer exists");
        let LayerKind::Text { text, .. } = &layer.kind else {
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
        if self.status == OVERLAPPING_SELECTION {
            self.detection
                .notice()
                .unwrap_or(self.select_hint())
                .clone_into(&mut self.status);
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
        if self
            .selected_layers()
            .iter()
            .any(|&other| move_together(&self.document, other, id))
        {
            return false;
        }
        if let Some(Selection::Layers(ids)) = &mut self.selection {
            ids.push(id);
        } else {
            self.select_layer(Some(id));
        }
        true
    }

    fn target_at(&self, point: Point) -> Option<LayerId> {
        let selected = self.selected_at(point);
        if selected.is_some() && self.document.copies().is_empty() {
            return selected;
        }
        let target = hit(&self.document, point);
        if target.is_some_and(|id| self.document.is_copy(id)) {
            target
        } else {
            selected.or(target)
        }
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
    let mut top_copy = None;
    let mut smallest_detected = None;
    for layer in document.all_layers() {
        let Some(rect) = visible_rect(document, layer).filter(|rect| rect.contains(point)) else {
            continue;
        };
        if document.is_copy(layer.id) {
            top_copy = Some(layer.id);
        } else {
            let area = rect.width() * rect.height();
            if smallest_detected.is_none_or(|(_, smallest)| area <= smallest) {
                smallest_detected = Some((layer.id, area));
            }
        }
    }
    top_copy.or_else(|| smallest_detected.map(|(id, _)| id))
}

pub(super) fn visible_rect(document: &Document, layer: &Layer) -> Option<Rect> {
    if let Some(edit) = document.edit(layer.id) {
        return (!edit.removed).then_some(edit.target);
    }
    let Some((carrier, edit)) = document.carrier(layer.id) else {
        return Some(layer.source);
    };
    // A layer whose pixels went partly with the carrier no longer shows
    // as one piece anywhere, so it is gone until the carrier is undone.
    if edit.removed || !carrier.source.contains_rect(layer.source) {
        return None;
    }
    let project = |point: Point| {
        let source = carrier.source;
        let target = edit.target;
        target.min().translate(
            (point.x - source.min().x) * target.width() / source.width(),
            (point.y - source.min().y) * target.height() / source.height(),
        )
    };
    Some(Rect::from_corners(
        project(layer.source.min()),
        project(layer.source.max()),
    ))
}

/// Whether moving both layers would move some pixels twice: they share
/// pixels, or one is a copy that came inside the other and rides on it.
fn move_together(document: &Document, a: LayerId, b: LayerId) -> bool {
    document.overlaps(a, b) || document.copy_contains(a, b) || document.copy_contains(b, a)
}
