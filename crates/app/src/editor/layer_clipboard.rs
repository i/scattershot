use scattershot_core::{LayerId, Point, Rect};

use super::gesture::ActiveGesture;
use super::layer_drag::LayerDrag;
use super::layers::{hit, visible_rect};
use super::tool::Tool;
use super::{Editor, Selection};

const PASTE_OFFSET: f32 = 16.0;

#[derive(Default)]
pub(super) struct LayerClipboard {
    entries: Vec<(LayerId, Rect)>,
    last_paste_offset: Point,
}

impl Editor {
    /// Starts a drag that moves fresh copies and leaves the originals in
    /// place: copies of the whole selection when the press is on it,
    /// otherwise of the smallest layer there. `None` when no layer is there.
    pub(super) fn grab_copies(&mut self, press: Point) -> Option<ActiveGesture> {
        let rect = |id| {
            let layer = self.document.layer(id).expect("a picked layer exists");
            visible_rect(&self.document, layer).expect("a picked layer is visible")
        };
        let on_selection = self
            .selected_layers()
            .iter()
            .any(|&id| rect(id).contains(press));
        let mut picked: Vec<_> = if on_selection {
            self.selected_layers()
                .iter()
                .map(|&id| (id, rect(id)))
                .collect()
        } else {
            let id = hit(&self.document, press)?;
            vec![(id, rect(id))]
        };
        // Copies stack in the order made, so keep the originals' order.
        picked.sort_unstable_by_key(|&(id, _)| (self.document.layer_rank(id), id));

        self.clear_layer_selection_notice();
        self.history.record(&self.document);
        let copies: Vec<_> = picked
            .into_iter()
            .map(|(id, rect)| (self.document.paste(id, rect), rect))
            .collect();
        self.selection = Some(Selection::Layers(
            copies.iter().map(|&(id, _)| id).collect(),
        ));
        Some(ActiveGesture::Layer(LayerDrag::move_copies(
            press,
            copies.into_iter(),
        )))
    }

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
        clipboard
            .entries
            .sort_unstable_by_key(|&(id, _)| (self.document.layer_rank(id), id));
        clipboard.last_paste_offset = Point::default();
        self.status = match clipboard.entries.len() {
            1 => "Copied 1 layer. ⌘V pastes it.".into(),
            count => format!("Copied {count} layers. ⌘V pastes them."),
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

        let pointer = pointer.or_else(|| {
            let frame = self.document.crop()?;
            Some(
                frame
                    .min()
                    .translate(frame.width() / 2.0, frame.height() / 2.0),
            )
        });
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
        self.set_tool(Tool::Select);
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
