//! A crop gesture across the frozen displays.

mod candidates;

mod gesture;

mod overlay;

mod snap;

#[cfg(test)]
mod tests;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use egui::{
    CursorIcon, Event, Key, MouseWheelUnit, PointerButton, Sense, TextureHandle, Ui, ViewportId,
};
use scattershot_core::Rect;

use crate::capture::{Capture, DisplayCapture};
use crate::screenshot::Screenshot;

use candidates::{Chain, Detection, bounds, front_window};
use gesture::DragState;
use overlay::PixelMapping;

pub enum CropOutcome {
    Edit(Screenshot),
    Copy(Screenshot),
    Cancel,
}

pub struct Crop {
    capture: Arc<Capture>,
    detection_cancelled: Arc<AtomicBool>,
    views: Vec<DisplayView>,
    window_mode: bool,
    space_held: bool,
    wheel: DepthWheel,
    outcome: Option<CropOutcome>,
}

struct DisplayView {
    detection: Detection,
    texture: Option<TextureHandle>,
    drag: DragState,
    viewport: Option<ViewportId>,
}

impl Crop {
    pub fn new(capture: Capture) -> Self {
        let capture = Arc::new(capture);
        let detection_cancelled = Arc::new(AtomicBool::new(false));
        let views = (0..capture.displays.len())
            .map(|index| DisplayView {
                detection: Detection::start(
                    Arc::clone(&capture),
                    index,
                    Arc::clone(&detection_cancelled),
                ),
                texture: None,
                drag: DragState::default(),
                viewport: None,
            })
            .collect();
        Self {
            capture,
            detection_cancelled,
            views,
            window_mode: false,
            space_held: false,
            wheel: DepthWheel::default(),
            outcome: None,
        }
    }

    pub fn displays(&self) -> &[DisplayCapture] {
        &self.capture.displays
    }

    pub fn ui(&mut self, ui: &mut Ui, index: usize) {
        if self.outcome.is_some() {
            return;
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.outcome = Some(CropOutcome::Cancel);
            return;
        }
        // The key viewport need not be the one receiving the pointer drag.
        let (space_pressed, space_held) = ui.input(|input| {
            input.events.iter().fold(
                (false, self.space_held),
                |(pressed, held), event| match event {
                    Event::Key {
                        key: Key::Space,
                        pressed: down,
                        repeat: false,
                        ..
                    } => (pressed || *down, *down),
                    _ => (pressed, held),
                },
            )
        });
        if space_pressed || self.space_held != space_held {
            self.space_held = space_held;
            let dragging = self.views.iter().any(|view| view.drag.in_progress());
            if space_pressed && !dragging {
                self.window_mode = !self.window_mode;
                self.wheel = DepthWheel::default();
            }
            for viewport in self.views.iter().filter_map(|view| view.viewport) {
                ui.ctx().request_repaint_of(viewport);
            }
        }
        let display = &self.capture.displays[index];
        let view = &mut self.views[index];
        view.viewport = Some(ui.ctx().viewport_id());
        let bounds = bounds(display);
        let mapping = PixelMapping::new(ui, display.scale, bounds);
        mapping.paint_image(ui, &mut view.texture, &display.image);
        let layers = view.detection.layers(ui.ctx());
        let result = if self.window_mode {
            let response = ui.interact(
                mapping.screen,
                ui.scope_id().with(("crop", index)),
                Sense::click(),
            );
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            let pointer = response
                .contains_pointer()
                .then(|| ui.input(|input| input.pointer.hover_pos()))
                .flatten()
                .map(|position| mapping.pixel(position));
            if let Some(point) = pointer.filter(|&point| bounds.contains(point)) {
                let chain = Chain::at(display, layers, point);
                let step = self.wheel.step(index, chain, ui);
                chain
                    .choose(display, layers, &mut self.wheel.depth, step)
                    .and_then(|rect| {
                        mapping.paint_window(ui, rect);
                        response
                            .clicked_by(PointerButton::Primary)
                            .then(|| (rect, control_click(ui)))
                    })
            } else {
                self.wheel.leave(index);
                None
            }
        } else {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            let drag = view.drag.update(
                ui.ctx(),
                &mapping,
                &display.windows,
                layers,
                self.space_held,
            );
            if let Some((rect, cursor)) = drag.preview {
                mapping.paint_drag(ui, rect, cursor);
            } else if drag.released.is_none()
                && let Some(cursor) = ui.input(|input| input.pointer.hover_pos())
                && mapping.screen.contains(cursor)
                && let Some((_, rect)) = front_window(&display.windows, mapping.pixel(cursor))
            {
                mapping.paint_window_outline(ui, rect);
            }
            drag.released
        };
        if let Some((rect, copy)) = result {
            self.finish(index, rect, copy);
        }
    }

    fn finish(&mut self, display: usize, rect: Rect, copy: bool) {
        let image = &self.capture.displays[display].image;
        let crop = image.crop(rect, image.name.clone());
        self.outcome = Some(if copy {
            CropOutcome::Copy(crop)
        } else {
            CropOutcome::Edit(crop)
        });
    }

    pub fn take_outcome(&mut self) -> Option<CropOutcome> {
        self.outcome.take()
    }

    #[cfg(test)]
    pub(crate) fn detected_layers(&mut self, ctx: &egui::Context) -> &[scattershot_core::Layer] {
        self.views[0].detection.layers(ctx)
    }
}

impl Drop for Crop {
    fn drop(&mut self) {
        self.detection_cancelled.store(true, Ordering::Relaxed);
    }
}

fn control_click(ui: &Ui) -> bool {
    ui.input(|input| {
        input
            .events
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::PointerButton {
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers,
                    ..
                } => Some(modifiers.ctrl),
                _ => None,
            })
            .unwrap_or(input.modifiers.ctrl)
    })
}

#[derive(Default)]
struct DepthWheel {
    chain: Option<(usize, Chain)>,
    depth: Option<usize>,
    remainder: f32,
}

impl DepthWheel {
    fn leave(&mut self, display: usize) {
        if self.chain.is_some_and(|(index, _)| index == display) {
            *self = Self::default();
        }
    }

    fn step(&mut self, display: usize, chain: Chain, ui: &Ui) -> isize {
        const POINTS_PER_STEP: f32 = 40.0;
        let current = Some((display, chain));
        if self.chain != current {
            if !self.chain.is_some_and(|(previous_display, previous)| {
                previous_display == display && previous.same_window(chain)
            }) {
                self.depth = None;
            }
            self.chain = current;
            self.remainder = 0.0;
        }
        ui.input(|input| {
            let wheel: f32 = input
                .events
                .iter()
                .filter_map(|event| match event {
                    Event::MouseWheel { unit, delta, .. } => Some(match unit {
                        MouseWheelUnit::Point => delta.y,
                        MouseWheelUnit::Line | MouseWheelUnit::Page => delta.y * POINTS_PER_STEP,
                    }),
                    _ => None,
                })
                .sum();
            self.remainder -= wheel;
            let steps = (self.remainder / POINTS_PER_STEP).trunc() as isize;
            self.remainder -= steps as f32 * POINTS_PER_STEP;
            steps
                .saturating_add(isize::from(input.key_pressed(Key::ArrowDown)))
                .saturating_sub(isize::from(input.key_pressed(Key::ArrowUp)))
        })
    }
}
