use egui::{Event, Modifiers, PointerButton, Response};
use scattershot_core::{Layer, Point, Rect};

use crate::capture::WindowFrame;

use super::overlay::PixelMapping;

const SNAP_DISTANCE: f32 = 8.0;
const HANDLE_RADIUS: f32 = 5.0;

#[derive(Default)]
pub(super) struct DragState {
    gesture: Option<Gesture>,
    active: bool,
}

#[derive(Default)]
pub(super) struct DragUpdate {
    pub(super) started: bool,
    pub(super) rect: Option<Rect>,
    pub(super) active: bool,
}

impl DragState {
    pub(super) fn update(
        &mut self,
        response: &Response,
        overlay: &PixelMapping,
        selection: Option<Rect>,
        windows: &[WindowFrame],
        layers: &[Layer],
    ) -> DragUpdate {
        let primary = PointerButton::Primary;
        let (start, position, down, modifiers) = response.ctx.input(|input| {
            let pointer = &input.pointer;
            let start = if response.is_pointer_button_down_on() && pointer.button_pressed(primary) {
                pointer.press_origin()
            } else {
                None
            };
            let modifiers = input
                .events
                .iter()
                .rev()
                .find_map(|event| match event {
                    Event::PointerButton {
                        button: PointerButton::Primary,
                        modifiers,
                        ..
                    } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or(input.modifiers);
            (
                start,
                pointer.interact_pos(),
                pointer.button_down(primary),
                modifiers,
            )
        });
        let mut update = DragUpdate::default();
        if let Some(start) = start {
            self.gesture = Some(Gesture::new(overlay.pixel(start), selection, overlay.scale));
            self.active = false;
            update.started = true;
        }
        if let Some(gesture) = &self.gesture
            && let Some(position) = position
        {
            let point = overlay.pixel(position);
            let threshold = response
                .ctx
                .options(|options| options.input_options.max_click_dist);
            // A fast drag can reach its final position in the release event itself.
            self.active |= gesture.start.distance(point) > threshold * overlay.scale;
            if self.active {
                update.rect = Some(gesture.update(point, modifiers, overlay, windows, layers));
            }
        }
        if !down {
            *self = Self::default();
        }
        update.active = self.active;
        update
    }
}

#[derive(Clone, Copy)]
pub(super) struct Handle {
    pub(super) point: Point,
    opposite: Point,
    horizontal: bool,
    vertical: bool,
}

pub(super) fn handles(rect: Rect) -> [Handle; 8] {
    let [top_left, top_right, bottom_right, bottom_left] = rect.corners();
    let center = Point::new(
        top_left.x + rect.width() / 2.0,
        top_left.y + rect.height() / 2.0,
    );
    let top = Point::new(center.x, top_left.y);
    let bottom = Point::new(center.x, bottom_right.y);
    let left = Point::new(top_left.x, center.y);
    let right = Point::new(bottom_right.x, center.y);
    [
        (top_left, bottom_right, true, true),
        (top_right, bottom_left, true, true),
        (bottom_right, top_left, true, true),
        (bottom_left, top_right, true, true),
        (top, bottom, false, true),
        (right, left, true, false),
        (bottom, top, false, true),
        (left, right, true, false),
    ]
    .map(|(point, opposite, horizontal, vertical)| Handle {
        point,
        opposite,
        horizontal,
        vertical,
    })
}

struct Gesture {
    start: Point,
    mode: Mode,
}

enum Mode {
    Draw,
    Move(Rect),
    Resize(Rect, Handle),
}

impl Gesture {
    fn new(start: Point, selection: Option<Rect>, scale: f32) -> Self {
        let mode = selection.map_or(Mode::Draw, |rect| {
            let handle = handles(rect)
                .into_iter()
                .min_by(|a, b| a.point.distance(start).total_cmp(&b.point.distance(start)))
                .filter(|handle| handle.point.distance(start) <= HANDLE_RADIUS * scale);
            if let Some(handle) = handle {
                Mode::Resize(rect, handle)
            } else if rect.contains(start) {
                Mode::Move(rect)
            } else {
                Mode::Draw
            }
        });
        Self { start, mode }
    }

    fn update(
        &self,
        pointer: Point,
        modifiers: Modifiers,
        overlay: &PixelMapping,
        windows: &[WindowFrame],
        layers: &[Layer],
    ) -> Rect {
        let bounds = overlay.bounds;
        let snap = Snap {
            distance: if modifiers.command {
                0.0
            } else {
                SNAP_DISTANCE * overlay.scale
            },
            bounds,
            windows,
            layers,
        };
        let delta = Point::new(pointer.x - self.start.x, pointer.y - self.start.y);
        match self.mode {
            Mode::Draw => {
                let anchor = snap.point(self.start);
                let corner = snap.point(pointer);
                from_points(anchor, corner, bounds)
            }
            Mode::Move(rect) => snap.move_rect(rect, delta),
            Mode::Resize(rect, handle) => {
                let position = handle.point.translate(delta.x, delta.y);
                if modifiers.shift && handle.horizontal && handle.vertical {
                    snap.aspect_rect(rect, handle, position)
                } else {
                    let corner = snap.point(position);
                    let anchor = Point::new(
                        if handle.horizontal {
                            handle.opposite.x
                        } else {
                            rect.min().x
                        },
                        if handle.vertical {
                            handle.opposite.y
                        } else {
                            rect.min().y
                        },
                    );
                    let corner = Point::new(
                        if handle.horizontal {
                            corner.x
                        } else {
                            rect.max().x
                        },
                        if handle.vertical {
                            corner.y
                        } else {
                            rect.max().y
                        },
                    );
                    from_points(anchor, corner, bounds)
                }
            }
        }
    }
}

struct Snap<'a> {
    distance: f32,
    bounds: Rect,
    windows: &'a [WindowFrame],
    layers: &'a [Layer],
}

impl Snap<'_> {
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

    fn point(&self, point: Point) -> Point {
        point.translate(
            self.offset(&[point.x], |p| p.x),
            self.offset(&[point.y], |p| p.y),
        )
    }

    fn move_rect(&self, rect: Rect, delta: Point) -> Rect {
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

    fn aspect_rect(&self, rect: Rect, handle: Handle, corner: Point) -> Rect {
        let anchor = handle.opposite;
        let direction = |position: f32, anchor: f32, original: f32| {
            if position == anchor {
                (original - anchor).signum()
            } else {
                (position - anchor).signum()
            }
        };
        let x = direction(corner.x, anchor.x, handle.point.x) * rect.width();
        let y = direction(corner.y, anchor.y, handle.point.y) * rect.height();
        let room_x = if x < 0.0 {
            -anchor.x
        } else {
            self.bounds.width() - anchor.x
        };
        let room_y = if y < 0.0 {
            -anchor.y
        } else {
            self.bounds.height() - anchor.y
        };
        let limit = (room_x / x).min(room_y / y).max(0.0);
        let minimum = (1.0 / x.abs().min(y.abs())).min(limit);
        let factor = ((corner.x - anchor.x) / x)
            .max((corner.y - anchor.y) / y)
            .clamp(minimum, limit);
        // Snap along the aspect-ratio constraint, not independently on each axis.
        let snapped = if self.distance == 0.0 {
            factor
        } else {
            let tolerance = self.distance / x.abs().max(y.abs());
            self.edges(|p| p.x)
                .map(|edge| (edge - anchor.x) / x)
                .chain(self.edges(|p| p.y).map(|edge| (edge - anchor.y) / y))
                .filter(|&candidate| (minimum..=limit).contains(&candidate))
                .filter(|&candidate| (candidate - factor).abs() <= tolerance)
                .min_by(|a, b| (a - factor).abs().total_cmp(&(b - factor).abs()))
                .unwrap_or(factor)
        };
        from_points(
            anchor,
            anchor.translate(x * snapped, y * snapped),
            self.bounds,
        )
    }
}

fn from_points(anchor: Point, corner: Point, bounds: Rect) -> Rect {
    fn axis(from: f32, to: f32, limit: f32) -> (f32, f32) {
        let anchor = from.round().clamp(0.0, limit);
        let mut corner = to.round().clamp(0.0, limit);
        if corner == anchor {
            corner = if anchor == limit || (anchor > 0.0 && to < from) {
                anchor - 1.0
            } else {
                anchor + 1.0
            };
        }
        (anchor, corner)
    }

    let (x0, x1) = axis(anchor.x, corner.x, bounds.width());
    let (y0, y1) = axis(anchor.y, corner.y, bounds.height());
    Rect::from_corners(Point::new(x0, y0), Point::new(x1, y1))
}
