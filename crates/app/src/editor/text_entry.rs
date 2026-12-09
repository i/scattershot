use egui::{
    Area, Context, Event, Frame, Id, Key, KeyboardShortcut, Modifiers, Order, Pos2, Rect, TextEdit,
    Ui, vec2,
};
use scattershot_core::{AnnotationId, Document, LayerId, LayerKind, Shape};

use super::{Editor, Selection, gesture, layers};

#[derive(Clone, Copy, Debug, Hash)]
pub(super) enum EntryTarget {
    Mark(AnnotationId),
    Layer(LayerId),
}

/// Typing into a text mark, a note's comment, or a detected text layer.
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

    /// Shows the box with its top-left corner at `position`. Enter finishes,
    /// as does anything that takes focus away: Escape, or a click elsewhere.
    /// Shift+Enter starts a new line.
    pub fn show(&mut self, ui: &Ui, position: Pos2, hint: &str) -> EntryState {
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

        let response = Area::new(Id::unique("text-entry-area"))
            .order(Order::Foreground)
            .fixed_pos(position)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style())
                    .show(ui, |ui| {
                        let response = ui.add(
                            TextEdit::multiline(&mut self.buffer)
                                .id(edit_id)
                                .hint_text(hint)
                                .desired_rows(2)
                                .desired_width(280.0)
                                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                        );
                        ui.weak("Enter to finish, Shift+Enter for a new line");
                        response
                    })
                    .inner
            })
            .inner;

        if !self.focus_requested {
            response.request_focus();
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
    pub(super) fn add_with_entry(&mut self, shape: Shape) {
        self.history.record(&self.document);
        let id = self.document.add(self.style, shape);
        self.selection = Some(Selection::Mark(id));
        self.text_entry = Some(TextEntry::new(EntryTarget::Mark(id), String::new()));
    }

    pub(super) fn edit_text(&mut self, id: AnnotationId) {
        let annotation = self.document.get(id).expect("the selected mark exists");
        let buffer = match &annotation.shape {
            Shape::Text { text, .. } => text.clone(),
            Shape::Note { comment, .. } => comment.clone(),
            Shape::Arrow { .. } | Shape::Box { .. } => return,
        };
        self.history.record(&self.document);
        self.selection = Some(Selection::Mark(id));
        self.text_entry = Some(TextEntry::new(EntryTarget::Mark(id), buffer));
    }

    pub(super) fn show_text_entry(&mut self, ui: &Ui) {
        let Some(target) = self.text_entry.as_ref().map(|entry| entry.target) else {
            return;
        };
        let (bounds, hint) = match target {
            EntryTarget::Mark(id) => {
                let bounds = self.screen_bounds(ui.ctx(), id);
                let annotation = self.document.get(id).expect("the mark being edited exists");
                let hint = match annotation.shape {
                    Shape::Note { .. } => "Comment for the agent",
                    _ => "Text",
                };
                (bounds, hint)
            }
            EntryTarget::Layer(id) => {
                let layer = self.document.layer(id).expect("the text layer exists");
                let bounds =
                    layers::visible_rect(&self.document, layer).expect("the text layer is visible");
                (
                    self.viewport.view().rect_to_screen(bounds),
                    "Replacement text",
                )
            }
        };

        let entry = self.text_entry.as_mut().expect("checked above");
        match entry.show(ui, bounds.left_bottom() + vec2(0.0, 8.0), hint) {
            EntryState::Editing => {
                if let EntryTarget::Mark(id) = target {
                    let entry = self.text_entry.as_ref().expect("the entry is open");
                    apply_mark_text(&mut self.document, id, &entry.buffer);
                }
            }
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
        match entry.target {
            EntryTarget::Mark(id) => {
                apply_mark_text(&mut self.document, id, &entry.buffer);
                let blank_text = matches!(
                    self.document.get(id).map(|annotation| &annotation.shape),
                    Some(Shape::Text { text, .. }) if text.trim().is_empty()
                );
                if blank_text {
                    self.document.remove(id);
                    self.selection = None;
                }
            }
            EntryTarget::Layer(id) => {
                let layer = self.document.layer(id).expect("the text layer exists");
                let LayerKind::Text { text } = &layer.kind else {
                    unreachable!("only text layers take an entry");
                };
                let mut edit = layers::current_edit(&self.document, id);
                edit.text = (entry.buffer != *text).then_some(entry.buffer);
                self.document.set_edit(id, edit);
            }
        }
        self.history.settle(&self.document);
    }

    fn screen_bounds(&mut self, ctx: &Context, id: AnnotationId) -> Rect {
        let view = self.viewport.view();
        let image = self.document.size();
        let (annotation, number) = self
            .document
            .numbered()
            .find(|(annotation, _)| annotation.id == id)
            .expect("the mark being edited exists");
        let sprites = self.sprites.place(ctx, annotation, number, image);
        view.rect_to_screen(gesture::bounds(annotation, &sprites))
    }
}

fn apply_mark_text(document: &mut Document, id: AnnotationId, buffer: &str) {
    let annotation = document.get_mut(id).expect("the mark being edited exists");
    let (Shape::Text { text: current, .. }
    | Shape::Note {
        comment: current, ..
    }) = &mut annotation.shape
    else {
        unreachable!("only text and notes take an entry");
    };
    if *current != buffer {
        buffer.clone_into(current);
    }
}
