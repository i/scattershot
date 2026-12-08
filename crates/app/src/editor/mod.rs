//! The annotation editor: one screenshot, the marks drawn over it, and the
//! gestures and shortcuts that make them.

mod actions;
mod canvas;
mod gesture;
mod history;
mod pointer;
mod shortcuts;
mod sprites;
mod text_entry;
mod tool;
mod toolbar;
mod view;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use egui::{Align, CentralPanel, Layout, Panel, Role, Sense, Ui, WidgetInfo};
use scattershot_core::{AnnotationId, Document, Style};

use self::canvas::BaseImage;
use self::gesture::ActiveGesture;
use self::history::History;
use self::sprites::Sprites;
use self::text_entry::TextEntry;
use self::tool::Tool;
use self::view::Viewport;
use crate::clipboard::SystemClipboard;
use crate::screenshot::Screenshot;

pub struct Editor {
    screenshot: Screenshot,
    document: Document,
    history: History,
    save_root: PathBuf,
    tool: Tool,
    /// What the next mark is drawn with.
    style: Style,
    default_size: f32,
    selection: Option<AnnotationId>,
    gesture: Option<ActiveGesture>,
    text_entry: Option<TextEntry>,
    viewport: Viewport,
    /// Uploaded on the first frame, when there is a GPU context to upload to.
    base: Option<BaseImage>,
    sprites: Sprites,
    clipboard: Option<SystemClipboard>,
    status: String,
}

impl Editor {
    pub fn new(screenshot: Screenshot, save_root: PathBuf) -> Self {
        let document = Document::new(screenshot.width, screenshot.height);
        let default_size = Style::default_size(document.size());
        let viewport = Viewport::new(document.size());
        Self {
            screenshot,
            document,
            history: History::default(),
            save_root,
            tool: Tool::Note,
            style: Style {
                color: toolbar::PALETTE[0].1,
                size: default_size,
            },
            default_size,
            selection: None,
            gesture: None,
            text_entry: None,
            viewport,
            base: None,
            sprites: Sprites::default(),
            clipboard: None,
            status: "Click to pin a note, or drag to mark a region.".to_owned(),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        shortcuts::handle(self, ui);
        Panel::top("toolbar").show(ui, |ui| toolbar::show(self, ui));
        Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        CentralPanel::no_frame().show(ui, |ui| self.canvas(ui));
        self.sprites.end_frame();
    }

    fn status_bar(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(&self.status);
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
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Screenshot"));
        let ctx = ui.ctx();
        self.viewport.layout(rect, ctx.pixels_per_point());
        self.viewport.navigate(ui, &response);
        self.handle_pointer(ctx, &response);
        self.paint(ctx, &ui.painter_at(rect), rect);
        if response.hovered() {
            ctx.set_cursor_icon(self.tool.cursor());
        }
        self.show_text_entry(ui);
    }
}
