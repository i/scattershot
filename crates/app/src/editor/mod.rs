//! The screenshot editor: detected layers and annotations, with shared undo
//! history for the gestures that change them.

mod actions;
mod canvas;
mod detection;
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

use std::path::PathBuf;
use std::sync::Arc;

use egui::{
    Align, CentralPanel, FontId, Frame, Layout, Margin, Panel, Role, Sense, Ui, WidgetInfo,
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
use crate::screenshot::Screenshot;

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
    save_root: PathBuf,
    tool: Tool,
    shape_kind: ShapeKind,
    /// What the next mark is drawn with.
    style: Style,
    recent_colors: Vec<Color>,
    default_size: f32,
    selection: Option<Selection>,
    layer_clipboard: LayerClipboard,
    gesture: Option<ActiveGesture>,
    text_entry: Option<TextEntry>,
    viewport: Viewport,
    layer_preview: LayerPreview,
    sprites: Sprites,
    clipboard: Option<SystemClipboard>,
    status: String,
    /// Whether moving or resizing a layer snaps to its neighbours and shows
    /// the guide lines it snapped to. G toggles it.
    smart_guides: bool,
}

impl Editor {
    pub fn new(screenshot: Screenshot, save_root: PathBuf) -> Self {
        let document = Document::new(screenshot.width, screenshot.height);
        let default_size = Style::default_size(document.size());
        let viewport = Viewport::new(document.size());
        Self {
            screenshot: Arc::new(screenshot),
            detection: Detection::NotStarted,
            document,
            history: History::default(),
            save_root,
            tool: Tool::Layers,
            shape_kind: ShapeKind::default(),
            style: Style {
                color: Color::rgb(255, 59, 48),
                size: default_size,
            },
            recent_colors: Vec::new(),
            default_size,
            selection: None,
            layer_clipboard: LayerClipboard::default(),
            gesture: None,
            text_entry: None,
            viewport,
            layer_preview: LayerPreview::default(),
            sprites: Sprites::default(),
            clipboard: None,
            status: String::new(),
            smart_guides: true,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let layer_hint = (self.tool == Tool::Layers).then_some(layers::HINT);
        if let Some(status) =
            self.detection
                .poll(ui.ctx(), &self.screenshot, &mut self.document, layer_hint)
        {
            self.status = status;
        }
        shortcuts::handle(self, ui);
        let row_height = toolbar::row_height(ui);
        Panel::top("toolbar")
            .exact_size(toolbar::height(ui, row_height))
            .frame(toolbar::frame())
            .show(ui, |ui| toolbar::show(self, ui, row_height));
        Panel::bottom("status")
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(theme::SURROUND)
                    .inner_margin(Margin::symmetric(10, 5)),
            )
            .show(ui, |ui| self.status_bar(ui));
        CentralPanel::no_frame().show(ui, |ui| self.canvas(ui));
        self.sprites.end_frame();
    }

    fn status_bar(&self, ui: &mut Ui) {
        ui.style_mut().override_font_id = Some(FontId::proportional(11.0));
        ui.horizontal(|ui| {
            let lock_reason = (self.status != layers::OVERLAPPING_SELECTION)
                .then(|| self.layer_lock_reason())
                .flatten();
            if self.status == layers::HINT {
                ui.weak(lock_reason.unwrap_or(&self.status));
            } else {
                ui.weak(&self.status);
                if let Some(reason) = lock_reason {
                    ui.weak(reason);
                }
            }
            if let Some(notice) = self
                .detection
                .notice()
                .filter(|&notice| notice != self.status)
            {
                ui.weak(notice);
            }
            if let Some(zoom) = self.viewport.zoom_percent(ui.ctx().pixels_per_point()) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.weak(format!(
                        "{} x {} px   {zoom:.0}%",
                        self.document.width(),
                        self.document.height()
                    ));
                });
            }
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
        self.viewport.layout(rect, ctx.pixels_per_point());
        self.viewport.navigate(ui, &response);
        self.handle_pointer(ctx, &response);
        let hover = response
            .hover_pos()
            .map(|pointer| self.viewport.view().to_image(pointer));
        self.paint(ctx, &ui.painter_at(rect), rect, hover);
        if response.hovered() {
            ctx.set_cursor_icon(self.tool.cursor());
        }
        self.show_text_entry(ui);
    }
}
