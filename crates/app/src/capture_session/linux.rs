use egui::{Ui, Vec2, ViewportCommand};
use winit::window::{Fullscreen, Window};

use scattershot_core::Size;

use super::{
    Capture, CaptureError, CropOutcome, Editor, EditorSettings, Overlay, TRANSPARENT, app_icon,
    configure_context, copy, editor_window_size, overlay,
};

pub(super) fn match_monitors(
    mut capture: Capture,
    root: &Window,
    wayland: bool,
) -> Result<(Capture, Vec<usize>), CaptureError> {
    let monitors: Vec<_> = root.available_monitors().collect();
    let names: Vec<_> = monitors.iter().map(|monitor| monitor.name()).collect();
    let mut targets = Vec::with_capacity(capture.displays.len());
    for display in &mut capture.displays {
        let target = display
            .output
            .as_deref()
            .and_then(|output| names.iter().position(|name| name.as_deref() == Some(output)))
            .or_else(|| (!wayland && monitors.len() == 1).then_some(0))
            .ok_or_else(|| {
                let output = display.output.as_deref().unwrap_or("the captured display");
                CaptureError::Failed(format!("cannot place the overlay on {output}; capture again after the display layout settles"))
            })?;
        if !wayland {
            // X11 capture coordinates are physical pixels; winit's UI sizes are logical.
            let scale = monitors[target].scale_factor() as f32;
            display.scale = scale;
            display.size = Size::new(display.size.width / scale, display.size.height / scale);
        }
        targets.push(target);
    }
    Ok((capture, targets))
}

pub(super) fn run_wayland(capture: Capture, settings: EditorSettings) -> Result<(), String> {
    // Wayland toplevels cannot be hidden. Use the root for the first overlay and
    // turn that same window into the editor after capture.
    let title = "Scattershot Capture (1)";
    let options = eframe::NativeOptions {
        viewport: overlay::viewport(title)
            .with_app_id(overlay::CAPTURE_APP_ID)
            .with_icon(app_icon())
            .with_visible(true)
            .with_active(true)
            .with_fullscreen(true),
        ..Default::default()
    };
    let mut result = Ok(());
    eframe::run_native(
        title,
        options,
        Box::new(|creation| {
            configure_context(&creation.egui_ctx);
            let root = creation.winit_window().ok_or("no Wayland window")?;
            let (capture, targets) = match_monitors(capture, root, true)?;
            root.set_fullscreen(Some(Fullscreen::Borderless(
                root.available_monitors().nth(targets[0]),
            )));
            Ok(Box::new(WaylandCapture {
                overlay: Some(Overlay::new(capture, &targets, true)),
                editor: None,
                editor_size: None,
                settings,
                result: &mut result,
            }))
        }),
    )
    .map_err(|error| error.to_string())?;
    result
}

struct WaylandCapture<'a> {
    overlay: Option<Overlay>,
    editor: Option<Editor>,
    editor_size: Option<Vec2>,
    settings: EditorSettings,
    result: &'a mut Result<(), String>,
}

impl eframe::App for WaylandCapture<'_> {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        TRANSPARENT
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx();
        if let Some(editor) = &mut self.editor {
            // Fullscreen Wayland surfaces ignore resize requests until unfullscreened.
            if ui.input(|input| input.viewport().fullscreen == Some(false))
                && let Some(size) = self.editor_size.take()
            {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            }
            editor.ui(ui);
            return;
        }
        let Some(overlay) = &mut self.overlay else {
            return;
        };
        let Some((outcome, display)) = overlay.ui(ui) else {
            return;
        };
        let ctx = ui.ctx();
        overlay.hide(ctx);
        self.overlay = None;
        match outcome {
            CropOutcome::Edit(screenshot) => {
                let image = egui::vec2(screenshot.width as f32, screenshot.height as f32);
                let (size, minimum, _) = editor_window_size(image, display.scale, display.size);
                ctx.send_viewport_cmd(ViewportCommand::Title(format!(
                    "Scattershot - {}",
                    screenshot.name
                )));
                ctx.send_viewport_cmd(ViewportCommand::Resizable(true));
                ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
                ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(minimum));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
                self.editor_size = Some(size);
                self.editor = Some(Editor::new(screenshot, self.settings.clone()));
            }
            CropOutcome::Copy(screenshot) => {
                *self.result = copy(&screenshot, &self.settings.save);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            CropOutcome::Cancel => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }
}
