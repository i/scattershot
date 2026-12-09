use scattershot_core::{Document, LayerId, Point, Rect, Size};

use super::gesture::{aspect_rect, clamp_to_image};
use super::layers::current_edit;

#[derive(Debug)]
pub(super) struct LayerDrag {
    press: Point,
    kind: DragKind,
}

#[derive(Debug)]
enum DragKind {
    Move {
        first: (LayerId, Rect),
        others: Vec<(LayerId, Rect)>,
        bounds: Rect,
    },
    Resize {
        id: LayerId,
        original: Rect,
        corner: usize,
    },
}

impl LayerDrag {
    pub(super) fn move_layers(
        press: Point,
        mut layers: impl Iterator<Item = (LayerId, Rect)>,
    ) -> Self {
        let first = layers.next().expect("a drag moves at least one layer");
        let others: Vec<_> = layers.collect();
        let bounds = others
            .iter()
            .fold(first.1, |bounds, &(_, rect)| bounds.union(rect));
        Self {
            press,
            kind: DragKind::Move {
                first,
                others,
                bounds,
            },
        }
    }

    pub(super) fn resize(press: Point, id: LayerId, original: Rect, corner: usize) -> Self {
        Self {
            press,
            kind: DragKind::Resize {
                id,
                original,
                corner,
            },
        }
    }

    pub(super) fn resize_original(&self) -> Option<(LayerId, Rect)> {
        match self.kind {
            DragKind::Resize { id, original, .. } => Some((id, original)),
            DragKind::Move { .. } => None,
        }
    }

    pub(super) fn update(&self, document: &mut Document, pointer: Point, keep_aspect: bool) {
        let offset = Point::new(pointer.x - self.press.x, pointer.y - self.press.y).rounded();
        let image = document.size();
        match &self.kind {
            DragKind::Move {
                first,
                others,
                bounds,
            } => {
                let min = bounds.min();
                let max = bounds.max();
                let dx = offset.x.clamp(-min.x, image.width - max.x);
                let dy = offset.y.clamp(-min.y, image.height - max.y);
                for &(id, original) in std::iter::once(first).chain(others) {
                    set_target(document, id, original.translate(dx, dy));
                }
            }
            DragKind::Resize {
                id,
                original,
                corner,
            } => {
                let corners = original.corners();
                let anchor = corners[(corner + 2) % 4];
                let corner = corners[*corner];
                let mut moved = clamp_to_image(corner.translate(offset.x, offset.y), image);
                // The renderer needs a nonempty target. If the corner lands
                // on an anchor axis, keep that axis on the original side.
                if moved.x == anchor.x {
                    moved.x += (corner.x - anchor.x).clamp(-1.0, 1.0);
                }
                if moved.y == anchor.y {
                    moved.y += (corner.y - anchor.y).clamp(-1.0, 1.0);
                }
                let target = if keep_aspect {
                    let size = Size::new(original.width(), original.height());
                    aspect_rect(anchor, moved, size, image)
                } else {
                    Rect::from_corners(anchor, moved)
                };
                set_target(document, *id, target);
            }
        }
    }
}

fn set_target(document: &mut Document, id: LayerId, target: Rect) {
    let layer = document.layer(id).expect("the dragged layer exists");
    if document.edit(id).map_or(layer.source, |edit| edit.target) != target {
        let mut edit = current_edit(document, id);
        edit.target = target;
        document.set_edit(id, edit);
    }
}
