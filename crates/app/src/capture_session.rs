mod overlay;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "macos")]
#[path = "capture_session/macos.rs"]
mod platform;

#[cfg(not(target_os = "macos"))]
#[path = "capture_session/other.rs"]
mod platform;

#[cfg(test)]
mod tests;

use std::io::Write;
use std::sync::Arc;

use egui::{Context, IconData, Pos2, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId, vec2};
use scattershot_core::{Document, Point};

use crate::capture::{self, Capture, CaptureError};
use crate::clipboard::SystemClipboard;
use crate::config::{EditorSettings, SaveSettings};
use crate::crop::CropOutcome;
use crate::editor::{self, Editor};
use crate::export;
use crate::screenshot::Screenshot;

use overlay::{Overlay, repaint_hidden_root};

pub fn run(settings: EditorSettings) -> Result<(), String> {
    let capture = capture::grab().map_err(|error| error.to_string())?;
    #[cfg(target_os = "linux")]
    if capture::linux::is_wayland() {
        return linux::run_wayland(capture, settings);
    }

    let mut result = Ok(());
    eframe::run_native(
        "Scattershot",
        options(true),
        Box::new(|creation| {
            configure_context(&creation.egui_ctx);
            Ok(Box::new(OneShot {
                initial_capture: Some(capture),
                session: Session::new(settings, Some(creation)),
                result: &mut result,
            }))
        }),
    )
    .map_err(|error| error.to_string())?;
    result
}

/// Transparent windows must not show a black rectangle before their first paint.
pub(crate) const TRANSPARENT: [f32; 4] = [0.0; 4];

/// The Dock and app-switcher icon. eframe applies the root viewport's icon to
/// the whole app, so outside the bundle it would otherwise show egui's logo.
/// `tools/app-icon.py` draws it along with the bundle's `.icns`.
///
/// Inside `Scattershot.app` macOS already shows the bundle's `.icns`. Setting
/// the icon again would make AppKit keep an 8 MB Dock-sized copy for the life
/// of the daemon, so there it is empty, which eframe takes as "leave it".
pub(crate) fn app_icon() -> Arc<IconData> {
    if runs_from_app_bundle() {
        return Arc::new(IconData::default());
    }
    let png = include_bytes!("../assets/icon.png");
    Arc::new(eframe::icon_data::from_png_bytes(png).expect("the bundled icon is a PNG"))
}

/// Whether this executable sits in `Contents/MacOS` of a bundle that has an
/// icon. `scattershot` run through the Homebrew symlink counts too, since it
/// resolves to the binary inside the app.
fn runs_from_app_bundle() -> bool {
    std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .is_ok_and(|exe| {
            exe.ancestors()
                .nth(2)
                .is_some_and(|contents| contents.join("Resources/AppIcon.icns").is_file())
        })
}

pub(crate) fn options(activate_on_launch: bool) -> eframe::NativeOptions {
    let mut options = eframe::NativeOptions {
        viewport: overlay::viewport("Scattershot")
            .with_inner_size([64.0, 64.0])
            .with_icon(app_icon()),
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

#[derive(Clone, Copy)]
struct CaptureDisplay {
    origin: Point,
    scale: f32,
    size: Vec2,
}

struct EditorScreen {
    origin: Pos2,
    visible_size: Vec2,
    scale: f32,
}

pub(crate) fn editor_window_size(
    image_px: Vec2,
    scale: f32,
    visible_size: Vec2,
) -> (Vec2, Vec2, f32) {
    let limit = (visible_size * 0.9).floor();
    let minimum = vec2(editor::minimum_width(limit.x), 240.0_f32.min(limit.y));
    let chrome = vec2(0.0, editor::initial_chrome_height(minimum.x));
    let image_points = image_px / scale;
    let zoom = editor::fit_ratio(image_points, limit - chrome);
    let size = (image_points * zoom + Vec2::splat(2.0 * editor::FIT_MARGIN) + chrome)
        .ceil()
        .max(minimum)
        .min(limit);
    (size, minimum, zoom)
}

pub(crate) fn file_editor_viewport(title: &str, screenshot: &Screenshot) -> ViewportBuilder {
    editor_viewport(title, screenshot, None)
}

fn editor_viewport(
    title: &str,
    screenshot: &Screenshot,
    display: Option<CaptureDisplay>,
) -> ViewportBuilder {
    let screen = platform::editor_screen(display.map(|display| display.origin));
    let scale = display.map_or_else(
        || screen.as_ref().map_or(1.0, |screen| screen.scale),
        |display| display.scale,
    );
    let visible_size = screen.as_ref().map_or_else(
        || display.map_or(vec2(1440.0, 960.0), |display| display.size),
        |screen| screen.visible_size,
    );
    let (size, minimum, _) = editor_window_size(
        vec2(screenshot.width as f32, screenshot.height as f32),
        scale,
        visible_size,
    );
    let mut builder = ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_min_inner_size(minimum)
        .with_transparent(cfg!(target_os = "macos"))
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_titlebar_buttons_shown(true);
    if let Some(screen) = screen {
        builder = builder.with_position(screen.origin + (screen.visible_size - size) / 2.0);
    }
    builder
}

pub(crate) fn prepare_editor(ui: &Ui) {
    ui.input(|input| {
        if let Some(title) = input.viewport().title.as_deref() {
            platform::prepare_editor(title);
        }
    });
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
    settings: EditorSettings,
    #[cfg(target_os = "linux")]
    root_window: Option<Arc<winit::window::Window>>,
    next_editor: u64,
    regular_policy: bool,
    /// Loaded at the first capture that plays it.
    capture_sound: Option<platform::CaptureSound>,
}

impl Session {
    pub(crate) fn new(
        settings: EditorSettings,
        _creation: Option<&eframe::CreationContext<'_>>,
    ) -> Self {
        Self {
            overlay: None,
            editors: Vec::new(),
            settings,
            #[cfg(target_os = "linux")]
            root_window: _creation
                .and_then(eframe::CreationContext::winit_window)
                .cloned(),
            next_editor: 0,
            regular_policy: false,
            capture_sound: None,
        }
    }

    pub(crate) fn update_settings(&mut self, settings: EditorSettings) {
        self.settings = settings;
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn save_directory(&self) -> &std::path::Path {
        &self.settings.save.directory
    }

    pub(crate) fn start(
        &mut self,
        grab: impl FnOnce() -> Result<Capture, CaptureError>,
    ) -> Result<(), CaptureError> {
        if let Some(overlay) = &mut self.overlay {
            overlay.raise();
        } else {
            let capture = grab()?;
            #[cfg(target_os = "linux")]
            let (capture, monitors) = if let Some(root) = &self.root_window {
                linux::match_monitors(capture, root, false)?
            } else {
                (capture, Vec::new())
            };
            #[cfg(not(target_os = "linux"))]
            let monitors = [];
            self.overlay = Some(Overlay::new(capture, &monitors, false));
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
            && let Some((outcome, display)) = overlay.ui(ui)
        {
            overlay.hide(ui.ctx());
            result = self.finish(outcome, display);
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

    fn finish(&mut self, outcome: CropOutcome, display: CaptureDisplay) -> Result<(), String> {
        self.overlay = None;
        if !matches!(outcome, CropOutcome::Cancel) && self.settings.capture_sound {
            self.play_capture_sound();
        }
        match outcome {
            CropOutcome::Edit(screenshot) => {
                let id = ViewportId::from_hash_of(("scattershot-editor", self.next_editor));
                self.next_editor += 1;
                self.editors.push(EditorWindow::new(
                    id,
                    screenshot,
                    self.settings.clone(),
                    display,
                ));
                Ok(())
            }
            CropOutcome::Copy(screenshot) => copy(&screenshot, &self.settings.save),
            CropOutcome::Cancel => Ok(()),
        }
    }

    fn play_capture_sound(&mut self) {
        if self.capture_sound.is_none() {
            self.capture_sound = platform::CaptureSound::load();
        }
        if let Some(sound) = &self.capture_sound {
            sound.play();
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
    fn new(
        id: ViewportId,
        screenshot: Screenshot,
        settings: EditorSettings,
        display: CaptureDisplay,
    ) -> Self {
        let viewport = editor_viewport(
            &format!("Scattershot - {}", screenshot.name),
            &screenshot,
            Some(display),
        );
        Self {
            id,
            viewport,
            editor: Editor::new(screenshot, settings),
        }
    }

    fn show(&mut self, ctx: &Context) -> bool {
        ctx.show_viewport_immediate(self.id, self.viewport.clone(), |ui, _| {
            if ui.input(|input| input.viewport().close_requested()) {
                return false;
            }
            prepare_editor(ui);
            self.editor.ui(ui);
            true
        })
    }
}

fn copy(screenshot: &Screenshot, save: &SaveSettings) -> Result<(), String> {
    let document = Document::new(screenshot.width, screenshot.height);
    let annotated = export::render(screenshot, &document);
    let saved = save
        .auto
        .then(|| export::save(&annotated, &document, &save.directory));
    let prompt = match saved {
        Some(Ok(saved)) => {
            eprintln!("scattershot: Saved to {}", saved.image.display());
            saved.prompt
        }
        Some(Err(error)) => {
            eprintln!("scattershot: Save failed: {error}");
            export::copy_prompt(&document)
        }
        None => export::copy_prompt(&document),
    };
    let printed = writeln!(std::io::stdout().lock(), "{prompt}");
    SystemClipboard::new()
        .and_then(|mut clipboard| clipboard.copy(&annotated, &prompt))
        .map_err(|error| format!("could not copy: {error}"))?;
    printed.map_err(|error| format!("could not print prompt: {error}"))
}
