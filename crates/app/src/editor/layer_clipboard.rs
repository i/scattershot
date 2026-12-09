use scattershot_core::{LayerId, Point, Rect};

use super::layers::visible_rect;
use super::tool::Tool;
use super::{Editor, Selection};

const PASTE_OFFSET: f32 = 16.0;

#[derive(Default)]
pub(super) struct LayerClipboard {
    entries: Vec<(LayerId, Rect)>,
    last_paste_offset: Point,
}

impl Editor {
    pub(super) fn copy_layers(&mut self) -> bool {
        let Some(Selection::Layers(ids)) = &self.selection else {
            return false;
        };
        let clipboard = &mut self.layer_clipboard;
        clipboard.entries.clear();
        clipboard.entries.extend(ids.iter().map(|&id| {
            let layer = self.document.layer(id).expect("the selected layer exists");
            let rect = visible_rect(&self.document, layer).expect("the selected layer is visible");
            (id, rect)
        }));
        // Layer IDs follow the document's stacking order, not the order clicked.
        clipboard.entries.sort_unstable_by_key(|&(id, _)| id);
        clipboard.last_paste_offset = Point::default();
        self.status = match clipboard.entries.len() {
            1 => "Copied 1 layer. Cmd+V pastes it.".into(),
            count => format!("Copied {count} layers. Cmd+V pastes them."),
        };
        true
    }

    pub(super) fn paste_layers(&mut self, pointer: Option<Point>) {
        let clipboard = &self.layer_clipboard;
        let Some(bounds) = clipboard
            .entries
            .iter()
            .filter(|&&(id, _)| self.document.layer(id).is_some())
            .map(|&(_, rect)| rect)
            .reduce(Rect::union)
        else {
            return;
        };

        let offset = match pointer {
            Some(at) => at.translate(
                -bounds.min().x - bounds.width() / 2.0,
                -bounds.min().y - bounds.height() / 2.0,
            ),
            None => clipboard
                .last_paste_offset
                .translate(PASTE_OFFSET, PASTE_OFFSET),
        };
        let image = self.document.size();
        let min = bounds.min().rounded();
        let max = bounds.max().rounded();
        let offset = Point::new(
            offset.x.round().clamp(-min.x, image.width - max.x),
            offset.y.round().clamp(-min.y, image.height - max.y),
        );

        self.finish_drag();
        self.set_tool(Tool::Layers);
        self.history.record(&self.document);
        let mut pasted = Vec::with_capacity(self.layer_clipboard.entries.len());
        for &(id, rect) in &self.layer_clipboard.entries {
            if self.document.layer(id).is_some() {
                // Round before translating so repeated pastes keep the same sizes.
                let target = Rect::from_corners(rect.min().rounded(), rect.max().rounded())
                    .translate(offset.x, offset.y);
                pasted.push(self.document.paste(id, target));
            }
        }
        self.history.settle(&self.document);
        self.layer_clipboard.last_paste_offset = offset;
        self.selection = Some(Selection::Layers(pasted));
    }
}
