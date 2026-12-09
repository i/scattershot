mod spacing;

use std::ops::RangeInclusive;

use scattershot_core::{Document, Layer, LayerId, Point, Rect};

use super::layers::visible_rect;
use spacing::Neighbors;

pub(super) type GuideLines = [Option<Guide>; 2];

#[derive(Debug)]
pub(super) enum Guide {
    Alignment([Point; 2]),
    Spacing([Option<[Point; 2]>; 2]),
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

impl Axis {
    fn across(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }

    fn span(self, rect: Rect) -> [f32; 2] {
        match self {
            Self::X => [rect.min().x, rect.max().x],
            Self::Y => [rect.min().y, rect.max().y],
        }
    }

    fn point(self, along: f32, across: f32) -> Point {
        match self {
            Self::X => Point::new(along, across),
            Self::Y => Point::new(across, along),
        }
    }
}

#[derive(Debug)]
pub(super) struct Candidates {
    boundary: Rect,
    container: bool,
    siblings: Vec<Rect>,
}

impl Candidates {
    pub(super) fn capture(
        document: &Document,
        first: (LayerId, Rect),
        others: &[(LayerId, Rect)],
    ) -> Self {
        let dragged = |id| id == first.0 || others.iter().any(|&(other, _)| other == id);
        let scope = |(id, rect): (LayerId, Rect)| {
            if document.is_copy(id) {
                document
                    .all_layers()
                    .filter(|layer| !in_drag(document, layer, dragged))
                    .filter_map(|layer| Some((layer.id, visible_rect(document, layer)?)))
                    // A copy made by dragging starts on its original, which
                    // would otherwise contain it.
                    .filter(|(_, candidate)| {
                        candidate.contains(center(rect)) && area(*candidate) > area(rect)
                    })
                    .min_by(|(_, a), (_, b)| area(*a).total_cmp(&area(*b)))
                    .map(|(id, _)| id)
            } else {
                document.layer(id).expect("the dragged layer exists").parent
            }
        };
        let mut parent = scope(first);
        if others.iter().any(|&layer| scope(layer) != parent) {
            parent = None;
        }
        let container = parent.and_then(|id| visible_rect(document, document.layer(id)?));
        let siblings = document
            .all_layers()
            .filter(|layer| Some(layer.id) != parent)
            .filter(|layer| layer.parent == parent || document.is_copy(layer.id))
            .filter(|layer| !in_drag(document, layer, dragged))
            .filter_map(|layer| {
                let rect = visible_rect(document, layer)?;
                (!document.is_copy(layer.id)
                    || container.is_none_or(|container| container.contains(center(rect))))
                .then_some(rect)
            })
            .collect();
        Self {
            boundary: container
                .unwrap_or_else(|| Rect::from_origin_size(Point::default(), document.size())),
            container: container.is_some(),
            siblings,
        }
    }

    pub(super) fn find(
        &self,
        moving: Rect,
        [x, y]: [Probe<'_>; 2],
        threshold: f32,
        previous: Snaps,
    ) -> Snaps {
        Snaps {
            x: self.snap(Axis::X, moving, &x, threshold, previous.x),
            y: self.snap(Axis::Y, moving, &y, threshold, previous.y),
        }
    }

    fn snap(
        &self,
        axis: Axis,
        moving: Rect,
        probe: &Probe<'_>,
        threshold: f32,
        previous: Option<Snap>,
    ) -> Option<Snap> {
        let mut choice = Choice::new(threshold, previous);
        let across = axis.across().span(moving);
        for rect in std::iter::once(self.boundary).chain(self.siblings.iter().copied()) {
            let [min, max] = axis.span(rect);
            let [start, end] = axis.across().span(rect);
            let gap = (start - across[1]).max(across[0] - end).max(0.0);
            for (target, line) in alignment_points(min, max).into_iter().enumerate() {
                for (moving, &position) in probe.positions.iter().enumerate() {
                    let offset = probe.alignment_offset(line, position);
                    if probe.offsets.contains(&offset) {
                        choice.consider(
                            Snap {
                                kind: SnapKind::Alignment { line, moving },
                                offset,
                                centers: u8::from(target == 1) + u8::from(moving == 1),
                                gap,
                            },
                            offset.abs(),
                        );
                    }
                }
            }
        }
        if let Some(motion) = probe.motion {
            let original = [probe.positions[0], probe.positions[2]];
            let nearest = Neighbors::nearest(&self.siblings, moving, axis);
            let held = previous.and_then(|snap| match snap.kind {
                SnapKind::Spacing(neighbors) => Some(neighbors),
                SnapKind::Alignment { .. } => None,
            });
            for neighbors in nearest
                .into_iter()
                .chain(held.filter(|held| Some(*held) != nearest))
            {
                if let Some((offset, difference)) =
                    neighbors.offset(&self.siblings, moving, axis, motion, original)
                    && probe.offsets.contains(&offset)
                {
                    choice.consider(
                        Snap {
                            kind: SnapKind::Spacing(neighbors),
                            offset,
                            centers: 0,
                            gap: 0.0,
                        },
                        difference,
                    );
                }
            }
        }
        choice.finish()
    }

    pub(super) fn guides(&self, snaps: Snaps, moving: Rect) -> GuideLines {
        [
            snaps.x.map(|snap| self.guide(snap, moving, Axis::X)),
            snaps.y.map(|snap| self.guide(snap, moving, Axis::Y)),
        ]
    }

    fn guide(&self, snap: Snap, moving: Rect, axis: Axis) -> Guide {
        match snap.kind {
            SnapKind::Alignment { line, .. } => {
                let across = axis.across();
                let [mut start, mut end] = across.span(moving);
                for rect in self
                    .siblings
                    .iter()
                    .copied()
                    .chain(self.container.then_some(self.boundary))
                {
                    let [min, max] = axis.span(rect);
                    if alignment_points(min, max).contains(&line) {
                        let [first, last] = across.span(rect);
                        start = start.min(first);
                        end = end.max(last);
                    }
                }
                Guide::Alignment([axis.point(line, start), axis.point(line, end)])
            }
            SnapKind::Spacing(neighbors) => {
                Guide::Spacing(neighbors.measurements(&self.siblings, moving, axis))
            }
        }
    }
}

pub(super) fn alignment_points(min: f32, max: f32) -> [f32; 3] {
    [min, min.midpoint(max), max]
}

pub(super) struct Probe<'a> {
    // For moves, positions are measured at the drag start so the quantized
    // destination doesn't pick up rounding noise from the current pointer.
    pub(super) positions: &'a [f32],
    pub(super) offsets: RangeInclusive<f32>,
    pub(super) motion: Option<f32>,
}

impl Probe<'_> {
    fn alignment_offset(&self, line: f32, position: f32) -> f32 {
        let delta = line - position;
        self.motion.map_or(delta, |motion| {
            // Quantize the absolute translation, not the correction to this
            // frame's pointer. Half-pixel centers settle on the lower pixel.
            (delta - 0.5).ceil() - motion
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Snaps {
    pub(super) x: Option<Snap>,
    pub(super) y: Option<Snap>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Snap {
    kind: SnapKind,
    pub(super) offset: f32,
    centers: u8,
    gap: f32,
}

impl Snap {
    fn closer_than(self, other: Self) -> bool {
        self.offset
            .abs()
            .total_cmp(&other.offset.abs())
            .then_with(|| self.kind.is_spacing().cmp(&other.kind.is_spacing()))
            .then_with(|| self.centers.cmp(&other.centers))
            .then_with(|| self.gap.total_cmp(&other.gap))
            .is_lt()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SnapKind {
    Alignment { line: f32, moving: usize },
    Spacing(Neighbors),
}

impl SnapKind {
    fn is_spacing(self) -> bool {
        matches!(self, Self::Spacing(_))
    }
}

struct Choice {
    threshold: f32,
    previous: Option<Snap>,
    best: Option<Snap>,
    held: Option<Snap>,
}

impl Choice {
    fn new(threshold: f32, previous: Option<Snap>) -> Self {
        Self {
            threshold,
            previous,
            best: None,
            held: None,
        }
    }

    fn consider(&mut self, snap: Snap, distance: f32) {
        if distance <= self.threshold * 1.5
            && self
                .previous
                .is_some_and(|previous| previous.kind == snap.kind)
            && self.held.is_none_or(|held| snap.closer_than(held))
        {
            self.held = Some(snap);
        }
        if distance <= self.threshold && self.best.is_none_or(|best| snap.closer_than(best)) {
            self.best = Some(snap);
        }
    }

    fn finish(self) -> Option<Snap> {
        match (self.best, self.held) {
            (Some(best), Some(held))
                if best.offset.abs() + self.threshold / 3.0 < held.offset.abs() =>
            {
                Some(best)
            }
            (_, Some(held)) => Some(held),
            (best, None) => best,
        }
    }
}

fn center(rect: Rect) -> Point {
    let min = rect.min();
    let max = rect.max();
    Point::new(min.x.midpoint(max.x), min.y.midpoint(max.y))
}

fn in_drag<'a>(
    document: &'a Document,
    mut layer: &'a Layer,
    dragged: impl Fn(LayerId) -> bool,
) -> bool {
    loop {
        if dragged(layer.id) {
            return true;
        }
        let Some(parent) = layer.parent else {
            return false;
        };
        layer = document.layer(parent).expect("the parent exists");
    }
}

fn area(rect: Rect) -> f32 {
    rect.width() * rect.height()
}
