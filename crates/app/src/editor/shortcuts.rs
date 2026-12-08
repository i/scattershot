use egui::{Key, KeyboardShortcut, Modifiers, Ui};

use super::Editor;
use super::tool::Tool;

pub(super) const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
pub(super) const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
pub(super) const COPY_IMAGE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::C);
pub(super) const EXPORT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
const FIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0);

/// Runs before any widget sees the frame's keys, so export can finish an open
/// text entry rather than the entry swallowing the Enter.
pub(super) fn handle(editor: &mut Editor, ui: &Ui) {
    if ui.input_mut(|input| input.consume_shortcut(&EXPORT)) {
        editor.export();
    }
    // Escape can clear egui focus before these shortcuts see the frame.
    if editor.text_entry.is_some() || ui.text_edit_focused() {
        return;
    }

    // Redo first: undo's pattern also matches with Shift held.
    if ui.input_mut(|input| input.consume_shortcut(&REDO)) {
        editor.redo();
    } else if ui.input_mut(|input| input.consume_shortcut(&UNDO)) {
        editor.undo();
    }
    if ui.input_mut(|input| input.consume_shortcut(&COPY_IMAGE)) {
        editor.copy_image();
    }
    if ui.input_mut(|input| input.consume_shortcut(&FIT)) {
        editor.viewport.refit();
    }

    let delete = ui.input_mut(|input| {
        input.consume_key(Modifiers::NONE, Key::Delete)
            | input.consume_key(Modifiers::NONE, Key::Backspace)
    });
    if delete {
        editor.delete_selection();
    }

    if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        && !editor.cancel_drag()
    {
        if editor.selection.is_some() {
            editor.selection = None;
        } else {
            editor.tool = Tool::Select;
        }
    }

    for tool in Tool::ALL {
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, tool.key())) {
            editor.tool = tool;
        }
    }
}
