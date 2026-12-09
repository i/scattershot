use scattershot_core::{Document, LayerId, Point, Rect, Size};

use super::gesture::{aspect_rect, clamp_to_image, corner_room};
use super::guides::{GuideLines, Probe, Snaps, alignment_points};
use super::layers::current_edit;

#[derive(Debug)]
pub(super) struct LayerDrag {
    press: Point,
    kind: DragKind,
    guides: GuideLines,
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
            guides: [None; 2],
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
            guides: [None; 2],
        }
    }

    pub(super) fn resize_original(&self) -> Option<(LayerId, Rect)> {
        match self.kind {
            DragKind::Resize { id, original, .. } => Some((id, original)),
            DragKind::Move { .. } => None,
        }
    }

    pub(super) fn guides(&self) -> &GuideLines {
        &self.guides
    }

    pub(super) fn update(
        &mut self,
        document: &mut Document,
        pointer: Point,
        keep_aspect: bool,
        snap_threshold: Option<f32>,
    ) {
        let offset = Point::new(pointer.x - self.press.x, pointer.y - self.press.y);
        match &self.kind {
            DragKind::Move {
                first,
                others,
                bounds,
            } => {
                let layers = || std::iter::once(first).chain(others);
                let (offset, guides) =
                    move_target(document, *bounds, offset, snap_threshold, |id| {
                        layers().any(|&(dragged, _)| dragged == id)
                    });
                for &(id, original) in layers() {
                    set_target(document, id, original.translate(offset.x, offset.y));
                }
                self.guides = guides;
            }
            DragKind::Resize {
                id,
                original,
                corner,
            } => {
                let (target, guides) = resize_target(
                    document,
                    *id,
                    *original,
                    *corner,
                    offset.rounded(),
                    keep_aspect,
                    snap_threshold,
                );
                set_target(document, *id, target);
                self.guides = guides;
            }
        }
    }
}

fn move_target(
    document: &Document,
    bounds: Rect,
    offset: Point,
    threshold: Option<f32>,
    dragged: impl Fn(LayerId) -> bool,
) -> (Point, GuideLines) {
    let image = document.size();
    let min = bounds.min();
    let max = bounds.max();
    let left = -min.x;
    let right = image.width - max.x;
    let top = -min.y;
    let bottom = image.height - max.y;
    let mut dx = offset.x.clamp(left, right);
    let mut dy = offset.y.clamp(top, bottom);
    let mut snaps = Snaps::default();
    if let Some(threshold) = threshold {
        let probes = [
            Probe {
                positions: &alignment_points(min.x + dx, max.x + dx),
                offsets: (left - dx)..=(right - dx),
            },
            Probe {
                positions: &alignment_points(min.y + dy, max.y + dy),
                offsets: (top - dy)..=(bottom - dy),
            },
        ];
        snaps = Snaps::find(
            document,
            bounds.translate(dx, dy),
            probes,
            threshold,
            dragged,
        );
        if let Some(snap) = &snaps.x {
            dx += snap.offset;
        }
        if let Some(snap) = &snaps.y {
            dy += snap.offset;
        }
    }
    dx = dx.round().clamp(left, right);
    dy = dy.round().clamp(top, bottom);
    (Point::new(dx, dy), snaps.lines(bounds.translate(dx, dy)))
}

fn resize_target(
    document: &Document,
    id: LayerId,
    original: Rect,
    corner: usize,
    offset: Point,
    keep_aspect: bool,
    threshold: Option<f32>,
) -> (Rect, GuideLines) {
    let image = document.size();
    let corners = original.corners();
    let anchor = corners[(corner + 2) % 4];
    let corner = corners[corner];
    let mut moved = clamp_to_image(corner.translate(offset.x, offset.y), image);
    // The renderer needs a nonempty target. If the corner lands
    // on an anchor axis, keep that axis on the original side.
    if moved.x == anchor.x {
        moved.x += (corner.x - anchor.x).clamp(-1.0, 1.0);
    }
    if moved.y == anchor.y {
        moved.y += (corner.y - anchor.y).clamp(-1.0, 1.0);
    }
    let size = Size::new(original.width(), original.height());
    let target = if keep_aspect {
        aspect_rect(anchor, moved, size, image)
    } else {
        Rect::from_corners(anchor, moved)
    };
    let Some(threshold) = threshold else {
        return (target, [None; 2]);
    };

    let direction = Point::new((moved.x - anchor.x).signum(), (moved.y - anchor.y).signum());
    let mut room = corner_room(anchor, direction, image);
    let mut minimum = Size::new(1.0, 1.0);
    let ratio = size.width / size.height;
    if keep_aspect {
        // Reject snaps that would hit the other image edge after constraining
        // the ratio; clamping afterward could break the chosen alignment.
        room = Size::new(
            room.width.min(room.height * ratio),
            room.height.min(room.width / ratio),
        );
        minimum = Size::new(1.0_f32.max(ratio), 1.0_f32.max(ratio.recip()));
    }
    let dragged_corner = Point::new(
        if direction.x < 0.0 {
            target.min().x
        } else {
            target.max().x
        },
        if direction.y < 0.0 {
            target.min().y
        } else {
            target.max().y
        },
    );
    let probes = [
        corner_probe(
            &dragged_corner.x,
            anchor.x,
            direction.x,
            minimum.width,
            room.width,
        ),
        corner_probe(
            &dragged_corner.y,
            anchor.y,
            direction.y,
            minimum.height,
            room.height,
        ),
    ];
    let mut snaps = Snaps::find(document, target, probes, threshold, |layer| layer == id);
    let mut snapped_corner = dragged_corner;
    if keep_aspect {
        if let (Some(x), Some(y)) = (&snaps.x, &snaps.y) {
            if x.offset.abs() <= y.offset.abs() {
                snaps.y = None;
            } else {
                snaps.x = None;
            }
        }
        if let Some(x) = &snaps.x {
            snapped_corner.x = x.line;
            snapped_corner.y = anchor.y + (x.line - anchor.x).abs() / ratio * direction.y;
        } else if let Some(y) = &snaps.y {
            snapped_corner.y = y.line;
            snapped_corner.x = anchor.x + (y.line - anchor.y).abs() * ratio * direction.x;
        }
    } else {
        if let Some(x) = &snaps.x {
            snapped_corner.x = x.line;
        }
        if let Some(y) = &snaps.y {
            snapped_corner.y = y.line;
        }
    }
    let target = Rect::from_corners(anchor, clamp_to_image(snapped_corner, image));
    (target, snaps.lines(target))
}

fn corner_probe(position: &f32, anchor: f32, direction: f32, minimum: f32, room: f32) -> Probe<'_> {
    let anchor_offset = anchor - position;
    let offsets = if direction < 0.0 {
        (anchor_offset - room)..=(anchor_offset - minimum)
    } else {
        (anchor_offset + minimum)..=(anchor_offset + room)
    };
    Probe {
        positions: std::slice::from_ref(position),
        offsets,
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
