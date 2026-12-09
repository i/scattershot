use std::ops::Range;

use egui::text::{CCursorRange, LayoutJob, TextFormat};
use egui::text_edit::TextEditState;
use egui::{
    Area, Color32, Event, FontId, Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, Order, Pos2,
    TextBuffer, TextEdit, Ui,
};
use scattershot_core::{AnnotationId, Document, LayerId, LayerKind, Point, Shape, text_origin};
use scattershot_render::{
    TextPlacement, retyped_runs, retyped_text_placement, text_label_placement,
};

use super::canvas::SELECTION_COLOR;
use super::theme::semibold;
use super::{Editor, Selection, layers};
use crate::screenshot::Screenshot;

/// Splits a line of text into consecutive byte ranges, each with the width
/// the canvas draws it at, in screen points.
type LineRuns<'a> = dyn Fn(&str) -> Vec<(Range<usize>, f32)> + 'a;

#[derive(Clone, Copy, Debug, Hash)]
pub(super) enum EntryTarget {
    Mark(AnnotationId),
    Layer(LayerId),
}

/// Typing into a text mark or retyping a detected text layer.
pub(super) struct TextEntry {
    target: EntryTarget,
    pub buffer: String,
    focus_requested: bool,
}

pub(super) enum EntryState {
    Editing,
    Finished,
}

impl TextEntry {
    pub fn new(target: EntryTarget, buffer: String) -> Self {
        Self {
            target,
            buffer,
            focus_requested: false,
        }
    }

    pub fn hint(&self) -> &'static str {
        match self.target {
            EntryTarget::Mark(_) => "Enter to finish, Shift+Enter for a new line",
            // The renderer redraws a layer's text on one line.
            EntryTarget::Layer(_) => "Enter to finish",
        }
    }

    /// Shows the field over the text it edits, its first glyph at `origin`.
    /// For a layer, `runs` splits a line into consecutive byte ranges with
    /// the screen width the canvas gives each, since unchanged words keep
    /// their original glyphs. Enter finishes, as does anything that takes
    /// focus away: Escape, or a click elsewhere. In a mark, Shift+Enter
    /// starts a new line.
    pub fn show(
        &mut self,
        ui: &Ui,
        origin: Pos2,
        font: FontId,
        runs: Option<&LineRuns<'_>>,
    ) -> EntryState {
        let edit_id = Id::unique(("text-entry", self.target));
        let enter_pressed = ui.memory(|memory| memory.has_focus(edit_id))
            && ui.input_mut(|input| {
                // A modifier can be released in the same frame as the key event.
                !input.modifiers.shift
                    && input.events.iter().any(|event| {
                        matches!(
                            event,
                            Event::Key { key: Key::Enter, pressed: true, modifiers, .. }
                                if modifiers.is_none()
                        )
                    })
                    && input.consume_key(Modifiers::NONE, Key::Enter)
            });
        if enter_pressed {
            ui.memory_mut(|memory| memory.surrender_focus(edit_id));
            return EntryState::Finished;
        }

        // The canvas already draws the text the way it will be exported, so
        // the field hides its own glyphs and adds only the caret and selection.
        // Like the export, it never wraps, so the caret stays on the drawn text.
        // Original glyphs are usually wider or narrower than the replacement
        // font, so each run's letters are spaced out to span what is drawn.
        let mut unwrapped = |ui: &Ui, text: &dyn TextBuffer, _wrap_width: f32| {
            let text = text.as_str();
            let format = TextFormat::simple(font.clone(), Color32::TRANSPARENT);
            let Some(runs) = runs else {
                return ui
                    .painter()
                    .layout_job(LayoutJob::single_section(text.to_owned(), format));
            };
            let mut job = LayoutJob::default();
            for (range, width) in runs(text) {
                let piece = &text[range];
                let natural = ui
                    .painter()
                    .layout_no_wrap(piece.to_owned(), font.clone(), Color32::TRANSPARENT)
                    .size()
                    .x;
                // egui spaces out every glyph but the first of the line.
                let spaced = piece
                    .chars()
                    .count()
                    .saturating_sub(usize::from(job.text.is_empty()));
                let mut format = format.clone();
                if spaced > 0 {
                    format.extra_letter_spacing = (width - natural) / spaced as f32;
                }
                job.append(piece, 0.0, format);
            }
            ui.painter().layout_job(job)
        };
        let text_width = unwrapped(ui, &self.buffer, f32::INFINITY).size().x;
        let field = match self.target {
            EntryTarget::Mark(_) => TextEdit::multiline(&mut self.buffer)
                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                .hint_text("Text"),
            EntryTarget::Layer(_) => {
                TextEdit::singleline(&mut self.buffer).hint_text("Replacement text")
            }
        }
        .id(edit_id)
        .font(font.clone())
        .layouter(&mut unwrapped)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .desired_rows(1)
        .desired_width(text_width + 2.0)
        .clip_text(false);

        let response = Area::new(Id::unique("text-entry-area"))
            .order(Order::Foreground)
            .fixed_pos(origin)
            .constrain(false)
            .show(ui.ctx(), |ui| {
                let visuals = ui.visuals_mut();
                visuals.text_cursor.stroke.color = SELECTION_COLOR;
                // The drawn text must show through the selection.
                visuals.selection.bg_fill = SELECTION_COLOR.gamma_multiply(0.35);
                visuals.selection.stroke.color = Color32::TRANSPARENT;
                ui.add(field)
            })
            .inner;

        if !self.focus_requested {
            response.request_focus();
            // Until the text changes, the canvas shows the original glyphs,
            // which rarely line up with the replacement font, so a caret among
            // them would look misplaced. Typing replaces the selection.
            if let EntryTarget::Layer(_) = self.target
                && let Some(mut state) = TextEditState::load(ui.ctx(), edit_id)
            {
                let all = CCursorRange::select_all_str(&self.buffer);
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), edit_id);
            }
            self.focus_requested = true;
            return EntryState::Editing;
        }
        if response.lost_focus() {
            EntryState::Finished
        } else {
            EntryState::Editing
        }
    }
}

impl Editor {
    pub(super) fn add_text(&mut self, origin: Point) {
        self.history.record(&self.document);
        let id = self.document.add(
            self.style,
            Shape::Text {
                origin,
                text: String::new(),
            },
        );
        self.selection = Some(Selection::Mark(id));
        self.text_entry = Some(TextEntry::new(EntryTarget::Mark(id), String::new()));
    }

    pub(super) fn edit_text(&mut self, id: AnnotationId) {
        let annotation = self.document.get(id).expect("the selected mark exists");
        let Shape::Text { text, .. } = &annotation.shape else {
            return;
        };
        self.history.record(&self.document);
        self.selection = Some(Selection::Mark(id));
        self.text_entry = Some(TextEntry::new(EntryTarget::Mark(id), text.clone()));
    }

    pub(super) fn show_text_entry(&mut self, ui: &Ui) {
        let Some(entry) = &mut self.text_entry else {
            return;
        };
        let target = entry.target;
        let (top_left, placement) = text_placement(&self.document, &self.screenshot, target);
        let view = self.viewport.view();
        let origin = view.to_screen(top_left.translate(placement.offset.x, placement.offset.y));
        let font = FontId::new(view.length_to_screen(placement.em), semibold());
        let layer_line = match target {
            EntryTarget::Layer(id) => {
                let layer = self.document.layer(id).expect("the text layer exists");
                layers::visible_rect(&self.document, layer).map(|rect| (layer, rect))
            }
            EntryTarget::Mark(_) => None,
        };
        let runs = layer_line.map(|(layer, rect)| {
            move |text: &str| {
                retyped_runs(layer, text, rect, placement.em)
                    .into_iter()
                    .map(|run| (run.text, view.length_to_screen(run.right - run.left)))
                    .collect::<Vec<_>>()
            }
        });
        let runs = runs.as_ref().map(|runs| runs as &LineRuns<'_>);

        match entry.show(ui, origin, font, runs) {
            EntryState::Editing => apply_text(&mut self.document, target, &entry.buffer),
            EntryState::Finished => {
                self.finish_text_entry();
                ui.ctx().request_repaint();
            }
        }
    }

    pub(super) fn finish_text_entry(&mut self) {
        let Some(entry) = self.text_entry.take() else {
            return;
        };
        apply_text(&mut self.document, entry.target, &entry.buffer);
        if let EntryTarget::Mark(id) = entry.target
            && entry.buffer.trim().is_empty()
        {
            self.document.remove(id);
            self.selection = None;
        }
        self.history.settle(&self.document);
    }
}

/// The top-left corner of the sprite or patch that draws the target's text,
/// and where the text sits inside it. Image pixels.
fn text_placement(
    document: &Document,
    screenshot: &Screenshot,
    target: EntryTarget,
) -> (Point, TextPlacement) {
    match target {
        EntryTarget::Mark(id) => {
            let annotation = document.get(id).expect("the mark being edited exists");
            let Shape::Text { origin, .. } = &annotation.shape else {
                unreachable!("only text marks take an entry");
            };
            (
                text_origin(*origin),
                text_label_placement(&annotation.style),
            )
        }
        EntryTarget::Layer(id) => {
            let layer = document.layer(id).expect("the text layer exists");
            let target = layers::visible_rect(document, layer).expect("the text layer is visible");
            let placement = retyped_text_placement(
                screenshot.width,
                screenshot.height,
                &screenshot.rgba,
                layer,
                target,
            );
            (target.min(), placement)
        }
    }
}

/// Puts the typed text into the document as it is typed, so the canvas shows
/// what an export would.
fn apply_text(document: &mut Document, target: EntryTarget, buffer: &str) {
    match target {
        EntryTarget::Mark(id) => {
            let annotation = document.get_mut(id).expect("the mark being edited exists");
            let Shape::Text { text, .. } = &mut annotation.shape else {
                unreachable!("only text marks take an entry");
            };
            if *text != buffer {
                buffer.clone_into(text);
            }
        }
        EntryTarget::Layer(id) => {
            let LayerKind::Text { text, .. } =
                &document.layer(id).expect("the text layer exists").kind
            else {
                unreachable!("only text layers take an entry");
            };
            let replacement = (buffer != text).then_some(buffer);
            if document.edit(id).and_then(|edit| edit.text.as_deref()) == replacement {
                return;
            }
            let mut edit = layers::current_edit(document, id);
            edit.text = replacement.map(str::to_owned);
            document.set_edit(id, edit);
        }
    }
}
