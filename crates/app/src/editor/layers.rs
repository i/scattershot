use scattershot_core::{Document, Layer, LayerEdit, LayerId, LayerKind, Point, Rect};

use super::gesture::clamp_to_image;
use super::text_entry::TextEntry;
use super::{Editor, Selection};

pub(super) const HINT: &str = "Drag to move, resize at corners, Alt+click for the parent, double-click to retype, or Delete to remove.";

#[derive(Clone, Copy, Debug)]
pub(super) struct LayerDrag {
    pub id: LayerId,
    pub original: Rect,
    press: Point,
    corner: Option<usize>,
}

impl LayerDrag {
    pub fn update(self, document: &mut Document, pointer: Point) {
        let offset = Point::new(pointer.x - self.press.x, pointer.y - self.press.y).rounded();
        let image = document.size();
        let target = if let Some(index) = self.corner {
            let corners = self.original.corners();
            let anchor = corners[(index + 2) % 4];
            let corner = corners[index];
            let mut moved = clamp_to_image(corner.translate(offset.x, offset.y), image);
            // Layer renderers need at least one pixel per axis. At the anchor,
            // keep that pixel on the side where this drag started.
            if moved.x == anchor.x {
                moved.x += (corner.x - anchor.x).signum();
            }
            if moved.y == anchor.y {
                moved.y += (corner.y - anchor.y).signum();
            }
            Rect::from_corners(anchor, moved)
        } else {
            let min = self.original.min();
            let max = self.original.max();
            self.original.translate(
                offset.x.clamp(-min.x, image.width - max.x),
                offset.y.clamp(-min.y, image.height - max.y),
            )
        };
        let current_target = document.edit(self.id).map_or_else(
            || {
                document
                    .layer(self.id)
                    .expect("the dragged layer exists")
                    .source
            },
            |edit| edit.target,
        );
        if target == current_target {
            return;
        }
        let mut edit = current_edit(document, self.id);
        edit.target = target;
        document.set_edit(self.id, edit);
    }
}

impl Editor {
    pub(super) fn selected_layer(&self) -> Option<LayerId> {
        match self.selection {
            Some(Selection::Layer(id)) => Some(id),
            _ => None,
        }
    }

    pub(super) fn click_layer(&mut self, point: Point, parent: bool, retype: bool) {
        let id = if parent {
            self.selected_layer()
                .filter(|&id| {
                    let layer = self.document.layer(id).expect("the selected layer exists");
                    visible_rect(&self.document, layer).is_some_and(|rect| rect.contains(point))
                })
                .or_else(|| hit(&self.document, point))
                .map(|id| {
                    self.document
                        .layer(id)
                        .expect("the selected layer exists")
                        .parent
                        .unwrap_or(id)
                })
        } else {
            hit(&self.document, point)
        };
        self.selection = id.map(Selection::Layer);
        if retype
            && !parent
            && let Some(id) = id
        {
            self.retype_layer(id);
        }
    }

    pub(super) fn grab_layer(&mut self, press: Point, radius: f32) -> Option<LayerDrag> {
        let selected = self.selected_layer().and_then(|id| {
            let layer = self.document.layer(id).expect("the selected layer exists");
            let rect = visible_rect(&self.document, layer)?;
            let corner = if self.document.is_editable(id) {
                rect.corners()
                    .into_iter()
                    .enumerate()
                    .map(|(index, corner)| (index, corner.distance(press)))
                    .filter(|&(_, distance)| distance <= radius)
                    .min_by(|(_, a), (_, b)| a.total_cmp(b))
                    .map(|(index, _)| index)
            } else {
                None
            };
            // An explicitly selected parent can be grabbed over its children.
            (corner.is_some() || rect.contains(press)).then_some((id, rect, corner))
        });
        let grabbed = selected.or_else(|| {
            let id = hit(&self.document, press)?;
            let layer = self.document.layer(id).expect("the hit layer exists");
            let rect = visible_rect(&self.document, layer).expect("a hit layer is visible");
            Some((id, rect, None))
        });
        self.selection = grabbed.map(|(id, _, _)| Selection::Layer(id));
        let (id, original, corner) = grabbed?;
        self.document.is_editable(id).then_some(LayerDrag {
            id,
            original,
            press,
            corner,
        })
    }

    pub(super) fn remove_layer(&mut self, id: LayerId) {
        if !self.document.is_editable(id) || self.document.edit(id).is_some_and(|edit| edit.removed)
        {
            return;
        }
        self.history.record(&self.document);
        let mut edit = current_edit(&self.document, id);
        edit.removed = true;
        self.document.set_edit(id, edit);
        self.history.settle(&self.document);
    }

    pub(super) fn layer_lock_reason(&self) -> Option<&'static str> {
        let id = self.selected_layer()?;
        let doc = &self.document;
        if doc.is_editable(id) {
            return None;
        }
        let mut parent = doc.layer(id).expect("the selected layer exists").parent;
        while let Some(id) = parent {
            if doc.edit(id).is_some() {
                return Some("This layer cannot be edited: an edited layer contains it.");
            }
            parent = doc.layer(id).expect("the parent exists").parent;
        }
        Some("This layer cannot be edited: an edited layer sits inside it.")
    }

    fn retype_layer(&mut self, id: LayerId) {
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
        self.history.record(&self.document);
        self.text_entry = Some(TextEntry::new(Selection::Layer(id), buffer));
    }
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
