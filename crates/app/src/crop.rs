//! The frozen-screen overlay: the user picks the part of the capture to
//! annotate, by clicking a window or detected region, or by dragging.

mod candidates;

mod gesture;

mod overlay;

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

use candidates::{Candidate, Chain, Detection, bounds};
use gesture::DragState;
use overlay::PixelMapping;

/// How the overlay ended.
pub enum CropOutcome {
    /// Open the editor on these pixels.
    Edit(Screenshot),
    /// Copy these pixels straight to the clipboard, without the editor.
    Copy(Screenshot),
    Cancel,
}

/// One crop session across every captured display. At most one display holds
/// a selection at a time.
pub struct Crop {
    capture: Arc<Capture>,
    detection_cancelled: Arc<AtomicBool>,
    views: Vec<DisplayView>,
    selection: Option<Selection>,
    last_hovered: Option<Selection>,
    wheel: DepthWheel,
    outcome: Option<CropOutcome>,
    shortcuts_installed: bool,
}

struct DisplayView {
    detection: Detection,
    texture: Option<TextureHandle>,
    depth: Option<usize>,
    drag: DragState,
    viewport: Option<ViewportId>,
}

#[derive(Clone, Copy)]
struct Selection {
    display: usize,
    candidate: Candidate,
    rect: Rect,
}

#[derive(Clone, Copy)]
enum Action {
    Edit,
    Copy,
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
                depth: None,
                drag: DragState::default(),
                viewport: None,
            })
            .collect();
        Self {
            capture,
            detection_cancelled,
            shortcuts_installed: false,
            views,
            selection: None,
            last_hovered: None,
            wheel: DepthWheel::default(),
            outcome: None,
        }
    }

    /// One overlay window per entry, placed at its origin and size.
    pub fn displays(&self) -> &[DisplayCapture] {
        &self.capture.displays
    }

    /// Draws display `index`'s overlay over the whole of `ui` (its window is
    /// exactly the display's size in points) and handles its input.
    pub fn ui(&mut self, ui: &mut Ui, index: usize) {
        if self.outcome.is_some() {
            return;
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.outcome = Some(CropOutcome::Cancel);
            return;
        }
        if !self.shortcuts_installed {
            overlay::install_shortcut_font(ui.ctx());
            self.shortcuts_installed = true;
        }
        let display = &self.capture.displays[index];
        let view = &mut self.views[index];
        view.viewport = Some(ui.ctx().viewport_id());
        let bounds = bounds(display);
        let overlay = PixelMapping::new(ui, display.scale, bounds);
        let response = ui.interact(
            overlay.screen,
            ui.scope_id().with(("crop", index)),
            Sense::click_and_drag(),
        );
        let layers = view.detection.layers(ui.ctx());
        let hover = response
            .contains_pointer()
            .then(|| ui.input(|i| i.pointer.hover_pos()))
            .flatten()
            .map(|position| overlay.pixel(position))
            .filter(|&point| bounds.contains(point));
        if hover.is_none() {
            self.wheel.leave(index);
        }
        let hovered = hover.map(|point| {
            let chain = Chain::at(display, layers, point);
            let step = self.wheel.step(index, chain, ui);
            let candidate = chain.choose(layers, &mut view.depth, step);
            Selection {
                display: index,
                rect: candidate.rect(display, bounds),
                candidate,
            }
        });
        if hovered.is_some() {
            self.last_hovered = hovered;
        }
        let previous = self.selection;
        let mut local = previous.filter(|selection| selection.display == index);
        let drag = view.drag.update(
            &response,
            &overlay,
            local.map(|selection| selection.rect),
            &display.windows,
            layers,
        );
        if hover.is_some() || drag.active {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if drag.started {
            self.selection = local;
        }
        let mut action = None;
        if let Some(rect) = drag.rect {
            local = Some(Selection {
                display: index,
                rect,
                candidate: Candidate::Region(rect),
            });
            self.selection = local;
        }
        let primary = PointerButton::Primary;
        if drag.rect.is_none() && response.clicked_by(primary) {
            let inside_selection = local.is_some_and(|selection| {
                response
                    .interact_pointer_pos()
                    .is_some_and(|point| selection.rect.contains(overlay.pixel(point)))
            });
            if inside_selection {
                if response.double_clicked_by(primary) {
                    action = Some(Action::Edit);
                }
            } else if hovered.is_some() {
                local = hovered;
                self.selection = local;
            }
        }
        let highlight = local.or(hovered);
        overlay.paint(
            ui,
            &mut view.texture,
            &display.image,
            highlight.map(|hit| hit.rect),
            local.is_some(),
        );
        if let Some(hit) = highlight {
            overlay.label(
                ui,
                hit.rect,
                &hit.candidate.label(display, hit.rect),
                local.is_some() && !drag.active,
            );
        }
        if let Some(selection) = local
            && !drag.active
        {
            action = action.or(overlay.actions(ui, selection.rect));
        }
        if let Some(previous) = previous
            && previous.display != index
            && self
                .selection
                .is_none_or(|selection| selection.display == index)
            && let Some(viewport) = self.views[previous.display].viewport
        {
            ui.ctx().request_repaint_of(viewport);
        }
        if let Some(action) = action.or_else(|| keyboard_action(ui))
            && let Some(target) = self.selection.or(self.last_hovered)
        {
            let image = &self.capture.displays[target.display].image;
            let crop = image.crop(target.rect, image.name.clone());
            self.outcome = Some(match action {
                Action::Edit => CropOutcome::Edit(crop),
                Action::Copy => CropOutcome::Copy(crop),
            });
        }
    }

    /// Set once the user finishes; the caller acts on it and closes every
    /// overlay window.
    pub fn take_outcome(&mut self) -> Option<CropOutcome> {
        self.outcome.take()
    }
}

impl Drop for Crop {
    fn drop(&mut self) {
        self.detection_cancelled.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct DepthWheel {
    chain: Option<(usize, Chain)>,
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
        let chain = Some((display, chain));
        if self.chain != chain {
            self.chain = chain;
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

fn keyboard_action(ui: &Ui) -> Option<Action> {
    ui.input(|input| {
        if input.key_pressed(Key::Enter) {
            Some(Action::Edit)
        } else if input.events.iter().any(|event| match event {
            Event::Copy => true,
            Event::Key {
                key: Key::C,
                pressed: true,
                modifiers,
                ..
            } => modifiers.command,
            _ => false,
        }) {
            Some(Action::Copy)
        } else {
            None
        }
    })
}
