use egui::{Context, Event, Modifiers, PointerButton, Pos2};
use scattershot_core::{Layer, Point, Rect};

use crate::capture::WindowFrame;

use super::candidates::front_window;
use super::overlay::PixelMapping;
use super::snap::Snap;

#[derive(Default)]
pub(super) struct DragState {
    gesture: Option<Gesture>,
}

#[derive(Default)]
pub(super) struct DragUpdate {
    pub(super) preview: Option<(Rect, Pos2)>,
    pub(super) released: Option<(Rect, bool)>,
}

impl DragState {
    pub(super) fn in_progress(&self) -> bool {
        self.gesture.is_some()
    }

    pub(super) fn update(
        &mut self,
        ctx: &Context,
        mapping: &PixelMapping,
        windows: &[WindowFrame],
        layers: &[Layer],
        space: bool,
    ) -> DragUpdate {
        let (start, position, release, modifiers, down) = ctx.input(|input| {
            let mut start = None;
            let mut release = None;
            for event in &input.events {
                if let Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers,
                } = *event
                {
                    if pressed {
                        start = mapping.screen.contains(pos).then_some(pos);
                        release = None;
                    } else {
                        release = Some((pos, modifiers));
                    }
                }
            }
            (
                start,
                input.pointer.interact_pos(),
                release,
                input.modifiers,
                input.pointer.primary_down(),
            )
        });
        if let Some(start) = start {
            let start = mapping.pixel(start);
            self.gesture = Some(Gesture {
                start,
                last_pointer: start,
                rect: None,
                pointer_offset: Point::default(),
                aspect: None,
                movement: None,
            });
        }
        let Some(gesture) = &mut self.gesture else {
            return DragUpdate::default();
        };
        let threshold = ctx.options(|options| options.input_options.max_click_dist);
        let (cursor, modifiers) = match (release, position) {
            (Some(release), _) => release,
            (None, Some(position)) => (position, modifiers),
            (None, None) => return DragUpdate::default(),
        };
        let point = mapping.pixel(cursor);
        let mut update = DragUpdate::default();
        if gesture.rect.is_some() || gesture.start.distance(point) > threshold * mapping.scale {
            let snap = Snap::new(mapping, modifiers, windows, layers);
            let rect = gesture.update(point, modifiers, space, &snap);
            if release.is_some() {
                update.released = Some((rect, modifiers.ctrl));
            } else {
                update.preview = Some((rect, cursor));
            }
        } else if release.is_some()
            && mapping.screen.contains(cursor)
            && ctx.input(|input| input.pointer.button_clicked(PointerButton::Primary))
        {
            update.released = front_window(windows, point).map(|(_, rect)| (rect, modifiers.ctrl));
        }
        if release.is_some() || !down {
            self.gesture = None;
        }
        update
    }
}

struct Gesture {
    start: Point,
    last_pointer: Point,
    pointer_offset: Point,
    rect: Option<Rect>,
    aspect: Option<f32>,
    movement: Option<Movement>,
}

struct Movement {
    rect: Rect,
    pointer: Point,
    applied: Point,
}

impl Gesture {
    fn update(
        &mut self,
        pointer: Point,
        modifiers: Modifiers,
        space: bool,
        snap: &Snap<'_>,
    ) -> Rect {
        let aspect = if modifiers.shift {
            Some(
                self.aspect
                    .unwrap_or_else(|| self.rect.map_or(1.0, |rect| rect.width() / rect.height())),
            )
        } else {
            None
        };
        let rect = if let Some(rect) = self.rect.filter(|_| space) {
            let movement = self.movement.get_or_insert(Movement {
                rect,
                pointer: self.last_pointer,
                applied: Point::default(),
            });
            let moved = snap.move_rect(movement.rect, delta(pointer, movement.pointer));
            movement.applied = delta(moved.min(), movement.rect.min());
            moved
        } else {
            if let Some(movement) = self.movement.take() {
                // Resume resizing with both the anchor and pointer translated by
                // the applied motion, even when the selection hit a screen edge.
                self.start = self.start.translate(movement.applied.x, movement.applied.y);
                let unapplied = delta(movement.applied, delta(self.last_pointer, movement.pointer));
                self.pointer_offset = self.pointer_offset.translate(unapplied.x, unapplied.y);
            }
            let corner = pointer.translate(self.pointer_offset.x, self.pointer_offset.y);
            snap.draw(self.start, corner, modifiers.alt, aspect)
        };
        self.last_pointer = pointer;
        self.rect = Some(rect);
        self.aspect = aspect;
        rect
    }
}

fn delta(to: Point, from: Point) -> Point {
    Point::new(to.x - from.x, to.y - from.y)
}
