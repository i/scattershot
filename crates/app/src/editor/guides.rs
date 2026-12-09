use std::ops::RangeInclusive;

use scattershot_core::{Document, Layer, LayerId, Point, Rect};

use super::layers::visible_rect;

pub(super) type GuideLines = [Option<[Point; 2]>; 2];

pub(super) fn alignment_points(min: f32, max: f32) -> [f32; 3] {
    [min, min.midpoint(max), max]
}

pub(super) struct Probe<'a> {
    pub(super) positions: &'a [f32],
    pub(super) offsets: RangeInclusive<f32>,
}

#[derive(Default)]
pub(super) struct Snaps {
    pub(super) x: Option<Snap>,
    pub(super) y: Option<Snap>,
}

impl Snaps {
    pub(super) fn find(
        document: &Document,
        moving: Rect,
        probes: [Probe<'_>; 2],
        threshold: f32,
        dragged: impl Fn(LayerId) -> bool,
    ) -> Self {
        let moving_center = center(moving);
        let container = document
            .all_layers()
            .filter(|layer| !dragged(layer.id))
            .filter_map(|layer| Some((layer, visible_rect(document, layer)?)))
            .filter(|(layer, rect)| {
                rect.contains(moving_center) && !descends_from_drag(document, layer, &dragged)
            })
            .min_by(|(_, a), (_, b)| (a.width() * a.height()).total_cmp(&(b.width() * b.height())));

        let mut snaps = Self::default();
        if let Some((_, rect)) = container {
            snaps.consider(rect, true, &probes, threshold);
        } else {
            // Image alignment should not turn every guide into a canvas-wide line.
            let image = Rect::from_origin_size(Point::default(), document.size());
            snaps.consider(image, false, &probes, threshold);
        }

        for layer in document.all_layers().filter(|layer| !dragged(layer.id)) {
            let candidate = match container {
                Some((parent, _)) => layer.parent == Some(parent.id) || document.is_copy(layer.id),
                None => layer.parent.is_none(),
            };
            if !candidate || container.is_some_and(|(parent, _)| layer.id == parent.id) {
                continue;
            }
            let Some(rect) = visible_rect(document, layer) else {
                continue;
            };
            if let Some((_, container_rect)) = container
                && document.is_copy(layer.id)
                && !container_rect.contains(center(rect))
            {
                continue;
            }
            snaps.consider(rect, true, &probes, threshold);
        }
        snaps
    }

    fn consider(&mut self, rect: Rect, extend: bool, probes: &[Probe<'_>; 2], threshold: f32) {
        let min = rect.min();
        let max = rect.max();
        for line in alignment_points(min.x, max.x) {
            consider_line(
                &mut self.x,
                line,
                extend.then_some([min.y, max.y]),
                &probes[0],
                threshold,
            );
        }
        for line in alignment_points(min.y, max.y) {
            consider_line(
                &mut self.y,
                line,
                extend.then_some([min.x, max.x]),
                &probes[1],
                threshold,
            );
        }
    }

    pub(super) fn lines(self, moving: Rect) -> GuideLines {
        let min = moving.min();
        let max = moving.max();
        [
            self.x.map(|snap| {
                let [start, end] = snap.span([min.y, max.y]);
                [Point::new(snap.line, start), Point::new(snap.line, end)]
            }),
            self.y.map(|snap| {
                let [start, end] = snap.span([min.x, max.x]);
                [Point::new(start, snap.line), Point::new(end, snap.line)]
            }),
        ]
    }
}

pub(super) struct Snap {
    pub(super) line: f32,
    pub(super) offset: f32,
    extent: Option<[f32; 2]>,
}

impl Snap {
    fn span(&self, [start, end]: [f32; 2]) -> [f32; 2] {
        self.extent.map_or([start, end], |[first, last]| {
            [start.min(first), end.max(last)]
        })
    }
}

fn consider_line(
    best: &mut Option<Snap>,
    line: f32,
    extent: Option<[f32; 2]>,
    probe: &Probe<'_>,
    threshold: f32,
) {
    // Find the closest moving edge or center to this candidate before merging
    // extents: several layers can share the same winning line.
    let Some(offset) = probe
        .positions
        .iter()
        .map(|position| line - position)
        .filter(|offset| offset.abs() <= threshold && probe.offsets.contains(offset))
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
    else {
        return;
    };
    if let Some(snap) = best {
        if snap.line == line {
            if let Some(extent) = extent {
                snap.extent = Some(snap.span(extent));
            }
            return;
        }
        if snap.offset.abs() <= offset.abs() {
            return;
        }
    }
    *best = Some(Snap {
        line,
        offset,
        extent,
    });
}

fn center(rect: Rect) -> Point {
    let min = rect.min();
    let max = rect.max();
    Point::new(min.x.midpoint(max.x), min.y.midpoint(max.y))
}

fn descends_from_drag(
    document: &Document,
    layer: &Layer,
    dragged: &impl Fn(LayerId) -> bool,
) -> bool {
    let mut parent = layer.parent;
    while let Some(id) = parent {
        if dragged(id) {
            return true;
        }
        parent = document.layer(id).expect("the parent exists").parent;
    }
    false
}
