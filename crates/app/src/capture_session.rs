use std::io::Write;
use std::path::PathBuf;

use egui::{CentralPanel, Frame, Ui, ViewportBuilder, ViewportCommand, ViewportId};
use scattershot_core::Document;

use crate::capture::{self, Capture, DisplayCapture};
use crate::clipboard::SystemClipboard;
use crate::crop::{Crop, CropOutcome};
use crate::export;
use crate::screenshot::Screenshot;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(target_os = "macos"))]
mod other;

#[cfg(target_os = "macos")]
use macos::{check_activation, configure_event_loop, prepare_windows, restore_editor_policy};

#[cfg(target_os = "macos")]
pub(crate) use macos::focus_window;

#[cfg(not(target_os = "macos"))]
use other::{check_activation, configure_event_loop, prepare_windows, restore_editor_policy};

#[cfg(not(target_os = "macos"))]
pub(crate) use other::focus_window;

pub fn run(out: PathBuf) -> Result<(), String> {
    let capture = capture::grab().map_err(|error| error.to_string())?;
    match select_crop(capture).map_err(|error| error.to_string())? {
        CropOutcome::Edit(screenshot) => {
            restore_editor_policy()?;
            crate::open_editor(screenshot, out, true).map_err(|error| error.to_string())
        }
        CropOutcome::Copy(screenshot) => copy(&screenshot),
        CropOutcome::Cancel => Ok(()),
    }
}

fn select_crop(capture: Capture) -> eframe::Result<CropOutcome> {
    let mut options = eframe::NativeOptions {
        viewport: display_viewport(&capture.displays[0], true),
        ..Default::default()
    };
    configure_event_loop(&mut options);
    let mut outcome = None;
    eframe::run_native(
        "Scattershot Capture",
        options,
        Box::new(|creation| {
            prepare_windows();
            creation
                .egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            Ok(Box::new(CaptureApp {
                crop: Crop::new(capture),
                outcome: &mut outcome,
                opened: false,
                checked_activation: false,
            }))
        }),
    )?;
    Ok(outcome.unwrap_or(CropOutcome::Cancel))
}

fn copy(screenshot: &Screenshot) -> Result<(), String> {
    let document = Document::new(screenshot.width, screenshot.height);
    let annotated = export::render(screenshot, &document);
    let prompt = export::copy_prompt(&document);
    let printed = writeln!(std::io::stdout().lock(), "{prompt}");
    SystemClipboard::new()
        .and_then(|mut clipboard| clipboard.copy(&annotated, &prompt))
        .map_err(|error| format!("could not copy: {error}"))?;
    printed.map_err(|error| format!("could not print prompt: {error}"))
}

fn display_viewport(display: &DisplayCapture, root: bool) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_position([display.origin.x, display.origin.y])
        .with_inner_size([display.size.width, display.size.height])
        .with_clamp_size_to_monitor_size(false)
        .with_decorations(false)
        .with_has_shadow(false)
        .with_resizable(false)
        .with_visible(root)
        .with_active(root)
}

struct CaptureApp<'a> {
    crop: Crop,
    outcome: &'a mut Option<CropOutcome>,
    opened: bool,
    checked_activation: bool,
}

impl CaptureApp<'_> {
    fn display(&mut self, ui: &mut Ui, index: usize) -> Option<CropOutcome> {
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(ui, |ui| self.crop.ui(ui, index));

        self.crop.take_outcome().or_else(|| {
            ui.input(|input| input.viewport().close_requested())
                .then_some(CropOutcome::Cancel)
        })
    }

    fn complete(&mut self, ui: &Ui, outcome: CropOutcome) {
        *self.outcome = Some(outcome);
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
}

impl eframe::App for CaptureApp<'_> {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        if self.outcome.is_some() {
            return;
        }
        if self.opened && !self.checked_activation {
            if focus_window(frame) {
                check_activation();
                self.checked_activation = true;
            } else {
                ui.ctx().request_repaint();
            }
        }

        if let Some(outcome) = self.display(ui, 0) {
            self.complete(ui, outcome);
            return;
        }

        for index in 1..self.crop.displays().len() {
            let viewport = display_viewport(&self.crop.displays()[index], false);
            let outcome = ui.ctx().show_viewport_immediate(
                ViewportId::from_hash_of(("scattershot-display", index)),
                viewport,
                |ui, _| {
                    if !self.opened {
                        prepare_windows();
                        // The first paint should replace the live desktop, not a blank window.
                        ui.ctx().send_viewport_cmd(ViewportCommand::Visible(true));
                    }
                    self.display(ui, index)
                },
            );
            if let Some(outcome) = outcome {
                self.complete(ui, outcome);
                return;
            }
        }
        if !self.opened {
            self.opened = true;
            ui.ctx().request_repaint();
        }
    }
}
