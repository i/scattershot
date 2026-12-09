use egui::Modifiers;
use scattershot_core::{Layer, Point, Rect};

use crate::capture::WindowFrame;

use super::overlay::PixelMapping;

const SNAP_DISTANCE: f32 = 8.0;

pub(super) struct Snap<'a> {
    distance: f32,
    bounds: Rect,
    windows: &'a [WindowFrame],
    layers: &'a [Layer],
}

impl<'a> Snap<'a> {
    pub(super) fn new(
        mapping: &PixelMapping,
        modifiers: Modifiers,
        windows: &'a [WindowFrame],
        layers: &'a [Layer],
    ) -> Self {
        Self {
            distance: if modifiers.mac_cmd || (modifiers.command && !modifiers.ctrl) {
                0.0
            } else {
                SNAP_DISTANCE * mapping.scale
            },
            bounds: mapping.bounds,
            windows,
            layers,
        }
    }

    fn edges(&self, axis: fn(Point) -> f32) -> impl Iterator<Item = f32> {
        std::iter::once(self.bounds)
            .chain(self.windows.iter().map(|window| window.rect))
            .chain(self.layers.iter().map(|layer| layer.source))
            .flat_map(move |rect| [axis(rect.min()), axis(rect.max())])
    }

    fn offset(&self, positions: &[f32], axis: fn(Point) -> f32) -> f32 {
        if self.distance == 0.0 {
            return 0.0;
        }
        self.edges(axis)
            .flat_map(|edge| positions.iter().map(move |position| edge - position))
            .filter(|delta| delta.abs() <= self.distance)
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(0.0)
    }

    pub(super) fn move_rect(&self, rect: Rect, delta: Point) -> Rect {
        let min = rect.min().translate(delta.x, delta.y);
        let max = rect.max().translate(delta.x, delta.y);
        let left = (min.x + self.offset(&[min.x, max.x], |p| p.x))
            .round()
            .clamp(0.0, self.bounds.width() - rect.width());
        let top = (min.y + self.offset(&[min.y, max.y], |p| p.y))
            .round()
            .clamp(0.0, self.bounds.height() - rect.height());
        let origin = Point::new(left, top);
        Rect::from_corners(origin, origin.translate(rect.width(), rect.height()))
    }

    pub(super) fn draw(
        &self,
        start: Point,
        pointer: Point,
        centered: bool,
        aspect: Option<f32>,
    ) -> Rect {
        let anchor = if centered {
            start
        } else {
            start.translate(
                self.offset(&[start.x], |p| p.x),
                self.offset(&[start.y], |p| p.y),
            )
        };
        let anchor = Point::new(
            anchor.x.round().clamp(0.0, self.bounds.width()),
            anchor.y.round().clamp(0.0, self.bounds.height()),
        );
        let horizontal = Axis::new(anchor.x, pointer.x, self.bounds.width(), centered);
        let vertical = Axis::new(anchor.y, pointer.y, self.bounds.height(), centered);
        let x_edges = |edge| horizontal.extents(edge);
        let y_edges = |edge| vertical.extents(edge);
        let (width, height) = if let Some(ratio) = aspect {
            // Snap along the constraint so a nearby edge can't break the locked ratio.
            let limit = (horizontal.room / ratio).min(vertical.room);
            let size = (horizontal.extent / ratio).max(vertical.extent);
            let snapped = self.snap_extent(
                size,
                limit,
                self.edges(|p| p.x)
                    .flat_map(x_edges)
                    .map(|width| width / ratio)
                    .chain(self.edges(|p| p.y).flat_map(y_edges)),
                self.distance / ratio.max(1.0),
            );
            (snapped * ratio, snapped)
        } else {
            (
                self.snap_extent(
                    horizontal.extent,
                    horizontal.room,
                    self.edges(|p| p.x).flat_map(x_edges),
                    self.distance,
                ),
                self.snap_extent(
                    vertical.extent,
                    vertical.room,
                    self.edges(|p| p.y).flat_map(y_edges),
                    self.distance,
                ),
            )
        };
        let (left, right) = horizontal.endpoints(width);
        let (top, bottom) = vertical.endpoints(height);
        Rect::from_corners(Point::new(left, top), Point::new(right, bottom))
    }

    fn snap_extent(
        &self,
        desired: f32,
        room: f32,
        possible: impl Iterator<Item = f32>,
        tolerance: f32,
    ) -> f32 {
        let extent = desired.clamp(0.0, room);
        if tolerance == 0.0 {
            return extent;
        }
        possible
            .filter(|&extent| (1.0..=room).contains(&extent))
            .filter(|candidate| (candidate - extent).abs() <= tolerance)
            .min_by(|a, b| (a - extent).abs().total_cmp(&(b - extent).abs()))
            .unwrap_or(extent)
    }
}

struct Axis {
    anchor: f32,
    extent: f32,
    direction: f32,
    room: f32,
    limit: f32,
    centered: bool,
}

impl Axis {
    fn new(anchor: f32, pointer: f32, limit: f32, centered: bool) -> Self {
        let delta = pointer - anchor;
        let direction = if delta < 0.0 { -1.0 } else { 1.0 };
        let room = if centered {
            anchor.min(limit - anchor)
        } else if direction < 0.0 {
            anchor
        } else {
            limit - anchor
        };
        Self {
            anchor,
            extent: delta.abs(),
            direction,
            room,
            limit,
            centered,
        }
    }

    fn extents(&self, edge: f32) -> [f32; 1] {
        let delta = edge - self.anchor;
        [if self.centered {
            delta.abs()
        } else {
            delta * self.direction
        }]
    }

    fn endpoints(&self, extent: f32) -> (f32, f32) {
        let (from, to) = if self.centered {
            (self.anchor - extent, self.anchor + extent)
        } else {
            (self.anchor, self.anchor + extent * self.direction)
        };
        let from = from.round();
        let mut to = to.round().clamp(0.0, self.limit);
        if to == from {
            to = if from == self.limit || (from > 0.0 && self.direction < 0.0) {
                from - 1.0
            } else {
                from + 1.0
            };
        }
        (from, to)
    }
}
