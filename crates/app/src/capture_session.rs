mod overlay;

#[cfg(target_os = "macos")]
#[path = "capture_session/macos.rs"]
mod platform;

#[cfg(not(target_os = "macos"))]
#[path = "capture_session/other.rs"]
mod platform;

#[cfg(test)]
mod tests;

use std::io::Write;
use std::path::PathBuf;

use egui::{Context, Ui, ViewportBuilder, ViewportCommand, ViewportId};
use scattershot_core::Document;

use crate::capture::{self, Capture, CaptureError};
use crate::clipboard::SystemClipboard;
use crate::crop::CropOutcome;
use crate::editor::Editor;
use crate::export;
use crate::screenshot::Screenshot;

use overlay::{Overlay, repaint_hidden_root};

pub fn run(out: PathBuf) -> Result<(), String> {
    let capture = capture::grab().map_err(|error| error.to_string())?;
    let mut result = Ok(());
    eframe::run_native(
        "Scattershot",
        options(true),
        Box::new(|creation| {
            configure_context(&creation.egui_ctx);
            Ok(Box::new(OneShot {
                initial_capture: Some(capture),
                session: Session::new(out),
                result: &mut result,
            }))
        }),
    )
    .map_err(|error| error.to_string())?;
    result
}

/// What every window is cleared to before egui paints it. eframe's default
/// is a translucent near-black, which shows as a black square or screen
/// wherever a transparent window has not drawn yet. Editors cover their
/// whole window, so they are unaffected.
pub(crate) const TRANSPARENT: [f32; 4] = [0.0; 4];

pub(crate) fn options(activate_on_launch: bool) -> eframe::NativeOptions {
    let mut options = eframe::NativeOptions {
        viewport: overlay::viewport("Scattershot").with_inner_size([64.0, 64.0]),
        ..Default::default()
    };
    platform::configure_event_loop(&mut options, activate_on_launch);
    options
}

pub(crate) fn configure_context(ctx: &Context) {
    crate::editor::install_fonts(ctx);
    // Canvas zoom belongs to the editor; egui zoom would also change the crop's pixel mapping.
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
}

pub(crate) fn editor_viewport(title: &str) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(title)
        .with_inner_size([1280.0, 860.0])
        .with_min_inner_size([640.0, 400.0])
        .with_fullsize_content_view(true)
        .with_title_shown(false)
        .with_titlebar_shown(false)
        .with_titlebar_buttons_shown(true)
}

pub(crate) fn editor_titlebar_height(ui: &Ui) -> Option<f32> {
    let (native_height, installed_toolbar) = ui.input(|input| {
        input
            .viewport()
            .title
            .as_deref()
            .and_then(platform::editor_titlebar_height)
    })?;
    if installed_toolbar {
        // AppKit can finish updating its layout rect after this paint.
        ui.ctx().request_repaint();
    }
    (native_height > 0.0).then(|| native_height / ui.ctx().zoom_factor())
}

struct OneShot<'a> {
    initial_capture: Option<Capture>,
    session: Session,
    result: &'a mut Result<(), String>,
}

impl eframe::App for OneShot<'_> {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        TRANSPARENT
    }

    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if let Some(capture) = self.initial_capture.take() {
            *self.result = self
                .session
                .start(|| Ok(capture))
                .map_err(|error| error.to_string());
        }
        self.session.logic(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if let Err(error) = self.session.ui(ui) {
            *self.result = Err(error);
        }
        if self.session.overlay.is_none() && self.session.editors.is_empty() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

pub(crate) struct Session {
    overlay: Option<Overlay>,
    editors: Vec<EditorWindow>,
    save_root: PathBuf,
    next_editor: u64,
    regular_policy: bool,
}

impl Session {
    pub(crate) fn new(save_root: PathBuf) -> Self {
        Self {
            overlay: None,
            editors: Vec::new(),
            save_root,
            next_editor: 0,
            regular_policy: false,
        }
    }

    pub(crate) fn start(
        &mut self,
        grab: impl FnOnce() -> Result<Capture, CaptureError>,
    ) -> Result<(), CaptureError> {
        if let Some(overlay) = &mut self.overlay {
            overlay.raise();
        } else {
            self.overlay = Some(Overlay::new(grab()?));
        }
        Ok(())
    }

    pub(crate) fn logic(&mut self, ctx: &Context) {
        if let Some(overlay) = &mut self.overlay {
            overlay.open(ctx);
        }
    }

    pub(crate) fn ui(&mut self, ui: &mut Ui) -> Result<(), String> {
        let mut result = Ok(());
        if let Some(overlay) = &mut self.overlay
            && let Some(outcome) = overlay.ui(ui)
        {
            overlay.hide(ui.ctx());
            result = self.finish(outcome);
        }
        if !self.editors.is_empty() {
            result = result.and(self.update_policy(true));
            let open_editors = self.editors.len();
            self.editors.retain_mut(|editor| editor.show(ui.ctx()));
            if self.editors.len() != open_editors {
                repaint_hidden_root(ui.ctx());
            }
        }
        if self.editors.is_empty() {
            result = result.and(self.update_policy(false));
        }
        result
    }

    fn finish(&mut self, outcome: CropOutcome) -> Result<(), String> {
        self.overlay = None;
        match outcome {
            CropOutcome::Edit(screenshot) => {
                let id = ViewportId::from_hash_of(("scattershot-editor", self.next_editor));
                self.next_editor += 1;
                self.editors
                    .push(EditorWindow::new(id, screenshot, self.save_root.clone()));
                Ok(())
            }
            CropOutcome::Copy(screenshot) => copy(&screenshot),
            CropOutcome::Cancel => Ok(()),
        }
    }

    fn update_policy(&mut self, regular: bool) -> Result<(), String> {
        if self.regular_policy != regular {
            self.regular_policy = regular;
            platform::set_regular_policy(regular)?;
        }
        Ok(())
    }
}

struct EditorWindow {
    id: ViewportId,
    viewport: ViewportBuilder,
    editor: Editor,
}

impl EditorWindow {
    fn new(id: ViewportId, screenshot: Screenshot, save_root: PathBuf) -> Self {
        let viewport = editor_viewport(&format!("Scattershot - {}", screenshot.name));
        Self {
            id,
            viewport,
            editor: Editor::new(screenshot, save_root),
        }
    }

    fn show(&mut self, ctx: &Context) -> bool {
        ctx.show_viewport_immediate(self.id, self.viewport.clone(), |ui, _| {
            if ui.input(|input| input.viewport().close_requested()) {
                return false;
            }
            self.editor.ui(ui);
            true
        })
    }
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
