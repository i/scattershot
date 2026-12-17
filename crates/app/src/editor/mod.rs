//! The screenshot editor: detected layers and annotations, with shared undo
//! history for the gestures that change them.

mod actions;
mod canvas;
mod detection;
#[cfg(target_os = "macos")]
mod eyedropper;
mod gesture;
mod guides;
mod history;
mod image_texture;
mod layer_clipboard;
mod layer_drag;
mod layer_preview;
mod layers;
mod pointer;
mod shortcuts;
mod sprites;
mod text_entry;
mod theme;
mod tool;
mod toolbar;
mod view;

#[cfg(test)]
mod tests;

pub(crate) use self::theme::install_fonts;

pub(crate) use self::view::{FIT_MARGIN, fit_ratio};

use std::sync::Arc;

use egui::{
    Align, CentralPanel, FontId, Frame, Label, Layout, Margin, Panel, RichText, Role, Sense, Ui,
    ViewportCommand, WidgetInfo, vec2,
};
use scattershot_core::{AnnotationId, Color, Document, LayerId, Style};

use self::detection::Detection;
use self::gesture::ActiveGesture;
use self::history::History;
use self::layer_clipboard::LayerClipboard;
use self::layer_preview::LayerPreview;
use self::sprites::Sprites;
use self::text_entry::TextEntry;
use self::tool::{ShapeKind, Tool};
use self::view::Viewport;
use crate::clipboard::SystemClipboard;
use crate::config::{EditorKeys, EditorSettings, SaveSettings};
use crate::screenshot::Screenshot;

pub(crate) use self::shortcuts::is_reserved_shortcut;

const HEADER_HEIGHT: f32 = if cfg!(target_os = "macos") { 28.0 } else { 0.0 };

const STATUS_HEIGHT: f32 = 24.0;

pub(crate) fn minimum_width(screen_limit: f32) -> f32 {
    if screen_limit >= toolbar::INLINE_MIN_WIDTH {
        toolbar::INLINE_MIN_WIDTH
    } else {
        toolbar::WRAP_MIN_WIDTH.min(screen_limit)
    }
}

pub(crate) fn initial_chrome_height(width: f32) -> f32 {
    HEADER_HEIGHT + toolbar::height(width, 0) + STATUS_HEIGHT
}

#[derive(Debug, PartialEq, Eq)]
enum Selection {
    Mark(AnnotationId),
    Layers(Vec<LayerId>),
}

pub struct Editor {
    screenshot: Arc<Screenshot>,
    detection: Detection,
    document: Document,
    history: History,
    save: SaveSettings,
    keys: EditorKeys,
    tool: Tool,
    shape_kind: ShapeKind,
    /// What the next mark is drawn with.
    style: Style,
    recent_colors: Vec<Color>,
    #[cfg(target_os = "macos")]
    color_sample: Option<std::sync::mpsc::Receiver<Option<Color>>>,
    default_size: f32,
    selection: Option<Selection>,
    layer_clipboard: LayerClipboard,
    gesture: Option<ActiveGesture>,
    text_entry: Option<TextEntry>,
    viewport: Viewport,
    layer_preview: LayerPreview,
    sprites: Sprites,
    clipboard: Option<SystemClipboard>,
    #[cfg(test)]
    copied_prompt: Option<String>,
    status: String,
    /// Whether moving or resizing a layer snaps to its neighbours and shows
    /// the guide lines it snapped to.
    smart_guides: bool,
}

impl Editor {
    pub fn new(screenshot: Screenshot, settings: EditorSettings) -> Self {
        let document = Document::new(screenshot.width, screenshot.height);
        let default_size = Style::default_size(document.size());
        let viewport = Viewport::new(document.frame());
        Self {
            screenshot: Arc::new(screenshot),
            detection: Detection::NotStarted,
            document,
            history: History::default(),
            save: settings.save,
            keys: settings.keys,
            tool: Tool::Select,
            shape_kind: ShapeKind::default(),
            style: Style {
                color: Color::rgb(255, 59, 48),
                size: default_size,
            },
            recent_colors: Vec::new(),
            #[cfg(target_os = "macos")]
            color_sample: None,
            default_size,
            selection: None,
            layer_clipboard: LayerClipboard::default(),
            gesture: None,
            text_entry: None,
            viewport,
            layer_preview: LayerPreview::default(),
            sprites: Sprites::default(),
            clipboard: None,
            #[cfg(test)]
            copied_prompt: None,
            status: String::new(),
            smart_guides: true,
        }
    }

    fn other_recent_colors(&self) -> impl Iterator<Item = Color> + '_ {
        self.recent_colors
            .iter()
            .copied()
            .filter(|&color| color != self.style.color)
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        if shortcuts::close_pressed(ui) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        let select_hint = (self.tool == Tool::Select).then(|| self.select_hint());
        if let Some(status) = self.detection.poll(
            ui.ctx(),
            &self.screenshot,
            &mut self.document,
            select_hint,
            self.keys.select,
        ) {
            self.status = status;
        }

        #[cfg(target_os = "macos")]
        if let Some(color) = eyedropper::poll(&mut self.color_sample) {
            toolbar::apply_color(self, color);
        }

        shortcuts::handle(self, ui);
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, theme::SURROUND);
        if HEADER_HEIGHT > 0.0 {
            Panel::top("header")
                .exact_size(HEADER_HEIGHT)
                .show_separator_line(false)
                .frame(Frame::NONE)
                .show(ui, |ui| {
                    // The title is native; forward drags that land on full-size content.
                    if ui
                        .allocate_response(vec2(ui.available_width(), HEADER_HEIGHT), Sense::drag())
                        .drag_started()
                    {
                        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                });
        }
        Panel::top("toolbar")
            .exact_size(toolbar::height(
                ui.available_width(),
                self.other_recent_colors().count(),
            ))
            .show_separator_line(false)
            .frame(Frame::NONE)
            .show(ui, |ui| toolbar::show(self, ui));
        Panel::bottom("status")
            .exact_size(STATUS_HEIGHT)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin::symmetric(10, 0)))
            .show(ui, |ui| self.status_bar(ui));
        CentralPanel::no_frame().show(ui, |ui| self.canvas(ui));
        self.sprites.end_frame();
    }

    fn status_bar(&self, ui: &mut Ui) {
        ui.style_mut().override_font_id = Some(FontId::proportional(11.0));
        ui.spacing_mut().interact_size.y = STATUS_HEIGHT;
        // The size readout is laid out first so the messages get only the
        // space left of it; in a narrow window they truncate rather than
        // run under it.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(zoom) = self.viewport.zoom_percent(ui.ctx().pixels_per_point()) {
                let frame = self.document.frame();
                ui.weak(format!(
                    "{} x {} px   {zoom:.0}%",
                    frame.width(),
                    frame.height()
                ));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let mut message = |text: &str| {
                    ui.add(Label::new(RichText::new(text).weak()).truncate());
                };
                // The inline field has no room for its own instructions.
                if let Some(entry) = &self.text_entry {
                    message(entry.hint());
                    return;
                }
                if self.tool == Tool::Crop {
                    message("Drag to crop · Esc to cancel");
                    return;
                }
                let lock_reason = (self.status != layers::OVERLAPPING_SELECTION)
                    .then(|| self.layer_lock_reason())
                    .flatten();
                if self.status == self.select_hint() {
                    message(lock_reason.unwrap_or(&self.status));
                } else {
                    message(&self.status);
                    if let Some(reason) = lock_reason {
                        message(reason);
                    }
                }
                if let Some(notice) = self
                    .detection
                    .notice()
                    .filter(|&notice| notice != self.status)
                {
                    message(notice);
                }
            });
        });
    }

    fn canvas(&mut self, ui: &mut Ui) {
        let sense = if self.tool == Tool::Draw {
            // Pointer samples matter even before a normal click becomes a drag.
            Sense::drag()
        } else {
            Sense::click_and_drag()
        };
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), sense);
        response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Screenshot"));
        let ctx = ui.ctx();
        let frame = self.document.frame();
        self.viewport.layout(rect, ctx.pixels_per_point(), frame);
        self.viewport.navigate(ui, &response);
        self.handle_pointer(ctx, &response);
        let cropped = self.document.frame();
        if cropped != frame {
            self.viewport.layout(rect, ctx.pixels_per_point(), cropped);
        }
        let hover = response
            .hover_pos()
            .map(|pointer| self.viewport.view().to_image(pointer));
        self.paint(ctx, &ui.painter_at(rect), hover);
        if response.hovered() {
            ctx.set_cursor_icon(self.tool.cursor());
        }
        self.show_text_entry(ui);
    }
}

#[cfg(test)]
impl Editor {
    pub(crate) fn image_to_screen(&self, point: scattershot_core::Point) -> egui::Pos2 {
        self.viewport.view().to_screen(point)
    }

    pub(crate) fn export_parts(&self) -> (&Screenshot, &Document) {
        (&self.screenshot, &self.document)
    }
}
