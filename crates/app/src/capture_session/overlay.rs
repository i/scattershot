use std::time::{Duration, Instant};

use egui::{
    CentralPanel, Context, CursorIcon, Frame, Ui, ViewportBuilder, ViewportCommand, ViewportId,
};

use super::{CaptureDisplay, platform};
use crate::capture::Capture;
use crate::crop::{Crop, CropOutcome};

pub(super) const CAPTURE_APP_ID: &str = "sh.scattershot.capture";

/// How long after the overlay becomes key its cursor keeps being set. Under a
/// still pointer the window server puts back the previous app's cursor once,
/// about 20 ms after the overlay first sets its own; a later set sticks.
const CURSOR_SETTLE: Duration = Duration::from_millis(250);
const CURSOR_REAPPLY: Duration = Duration::from_millis(50);

pub(super) struct Overlay {
    crop: Crop,
    displays: Vec<DisplayWindow>,
    activated: bool,
    needs_focus: bool,
    focus_deadline: Option<Instant>,
    /// The cursor last set directly, and until when it is set again every
    /// frame. AppKit applies an app's cursor only when the mouse moves, so a
    /// still pointer would otherwise keep the arrow.
    applied_cursor: Option<CursorIcon>,
    cursor_settle_until: Option<Instant>,
}

struct DisplayWindow {
    id: ViewportId,
    title: String,
    viewport: ViewportBuilder,
    painted: bool,
}

impl Overlay {
    pub(super) fn new(capture: Capture, monitors: &[usize], root_primary: bool) -> Self {
        let crop = Crop::new(capture);
        let displays = crop
            .displays()
            .iter()
            .enumerate()
            .map(|(index, display)| {
                let title = format!("Scattershot Capture ({})", index + 1);
                let id = if root_primary && index == 0 {
                    ViewportId::ROOT
                } else {
                    ViewportId::from_hash_of(("scattershot-display", index))
                };
                let viewport = viewport(&title);
                let viewport = if let Some(&monitor) = monitors.get(index) {
                    viewport
                        .with_monitor(monitor)
                        .with_always_on_top()
                        .with_app_id(CAPTURE_APP_ID)
                } else {
                    viewport
                        .with_position([display.origin.x, display.origin.y])
                        .with_inner_size([display.size.width, display.size.height])
                        .with_clamp_size_to_monitor_size(false)
                };
                DisplayWindow {
                    id,
                    viewport,
                    title,
                    painted: false,
                }
            })
            .collect();
        Self {
            crop,
            displays,
            activated: false,
            needs_focus: true,
            focus_deadline: None,
            applied_cursor: None,
            cursor_settle_until: None,
        }
    }

    pub(super) fn open(&mut self, ctx: &Context) {
        if !self.activated {
            // This process received the hotkey. Activate only after the screen has been frozen.
            platform::activate();
            self.activated = true;
        }
        if self.needs_focus {
            // eframe otherwise only runs logic when the root has no visible children.
            repaint_hidden_root(ctx);
        }
    }

    pub(super) fn raise(&mut self) {
        self.needs_focus = true;
        self.applied_cursor = None;
        self.cursor_settle_until = None;
    }

    pub(super) fn ui(&mut self, ui: &mut Ui) -> Option<(CropOutcome, CaptureDisplay)> {
        let first_paint = !self.displays[0].painted;
        if !first_paint {
            self.check_focus(ui.ctx());
        }
        let mut cursor = None;
        for (index, display) in self.displays.iter_mut().enumerate().rev() {
            let mut draw = |ui: &mut Ui| {
                if !display.painted {
                    if display.id != ViewportId::ROOT {
                        platform::prepare_overlay(&display.title);
                        ui.ctx().send_viewport_cmd(ViewportCommand::Visible(true));
                    }
                    display.painted = true;
                }
                let outcome = display_ui(&mut self.crop, ui, index);
                if index == 0 {
                    cursor = Some(ui.ctx().output(|output| output.cursor_icon));
                }
                outcome
            };
            let outcome = if display.id == ViewportId::ROOT {
                draw(ui)
            } else {
                ui.ctx()
                    .show_viewport_immediate(display.id, display.viewport.clone(), |ui, _| draw(ui))
            };
            if let Some(outcome) = outcome {
                let display = &self.crop.displays()[index];
                return Some((
                    outcome,
                    CaptureDisplay {
                        origin: display.origin,
                        scale: display.scale,
                        size: egui::vec2(display.size.width, display.size.height),
                    },
                ));
            }
        }
        if first_paint {
            // Showing a secondary overlay can make it key. Focus display 0 after all are shown.
            ui.ctx().request_repaint();
        }
        // Only a key window's cursor sticks; before that the frontmost app resets it.
        let focused = !self.needs_focus && self.focus_deadline.is_none() && !first_paint;
        if let Some(cursor) = cursor
            && focused
        {
            let settling = *self
                .cursor_settle_until
                .get_or_insert_with(|| Instant::now() + CURSOR_SETTLE)
                > Instant::now();
            if settling || self.applied_cursor != Some(cursor) {
                platform::set_cursor(cursor);
                self.applied_cursor = Some(cursor);
            }
            if settling {
                ui.ctx().request_repaint_after(CURSOR_REAPPLY);
            }
        }
        None
    }

    pub(super) fn hide(&self, ctx: &Context) {
        for display in &self.displays {
            if display.id != ViewportId::ROOT {
                ctx.send_viewport_cmd_to(display.id, ViewportCommand::Visible(false));
            }
        }
        // The next pass must omit the overlays even if hiding them left no visible viewport.
        repaint_hidden_root(ctx);
    }

    fn check_focus(&mut self, ctx: &Context) {
        let primary = &self.displays[0].title;
        if std::mem::take(&mut self.needs_focus) {
            platform::focus_overlay(primary);
            #[cfg(target_os = "linux")]
            if self.displays[0].id != ViewportId::ROOT {
                ctx.send_viewport_cmd_to(self.displays[0].id, ViewportCommand::Focus);
            }
            self.focus_deadline = Some(Instant::now() + Duration::from_millis(250));
        }
        if let Some(deadline) = self.focus_deadline {
            if platform::overlay_is_key(primary) {
                self.focus_deadline = None;
            } else if Instant::now() < deadline {
                // AppKit can report the new key window after returning to its event loop.
                ctx.request_repaint_after(Duration::from_millis(16));
            } else {
                eprintln!(
                    "scattershot: the capture overlay is visible but macOS did not give it keyboard focus"
                );
                self.focus_deadline = None;
            }
        }
    }
}

pub(super) fn repaint_hidden_root(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::RequestPaintWhileHidden);
    ctx.request_repaint();
}

/// The hidden root and every overlay are transparent: until a window has
/// presented its first frame, macOS would otherwise show its background
/// (white) or the clear color (near-black) over the whole display. While
/// transparent, an unpainted overlay shows the live desktop, which looks the
/// same as the frozen one.
pub(super) fn viewport(title: &str) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(title)
        .with_decorations(false)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_transparent(true)
        .with_visible(false)
        .with_active(false)
}

fn display_ui(crop: &mut Crop, ui: &mut Ui, index: usize) -> Option<CropOutcome> {
    CentralPanel::default()
        .frame(Frame::NONE)
        .show(ui, |ui| crop.ui(ui, index));
    crop.take_outcome().or_else(|| {
        ui.input(|input| input.viewport().close_requested())
            .then_some(CropOutcome::Cancel)
    })
}
