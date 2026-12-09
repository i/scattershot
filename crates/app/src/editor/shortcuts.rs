use egui::{Event, Key, KeyboardShortcut, Modifiers, Ui};

use super::Editor;
use super::tool::Tool;

pub(super) const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
pub(super) const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
pub(super) const COPY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::C);
pub(super) const COPY_AND_FINISH: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
pub(super) const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const FIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0);

/// Runs before any widget sees the frame's keys, so Copy and Save can finish
/// an open text entry and Cmd+Enter is not handled by the text widget.
pub(super) fn handle(editor: &mut Editor, ui: &Ui) {
    if ui.input_mut(|input| input.consume_shortcut(&COPY_AND_FINISH)) {
        editor.copy();
    }
    if ui.input_mut(|input| input.consume_shortcut(&SAVE)) {
        editor.save();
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
    let copy = ui.input_mut(|input| {
        // egui-winit emits Copy instead of a key event for Cmd+C.
        let event_count = input.events.len();
        input.events.retain(|event| !matches!(event, Event::Copy));
        (event_count != input.events.len()) | input.consume_shortcut(&COPY)
    });
    if copy {
        editor.copy();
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

    if editor.tool == Tool::Layers
        && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
    {
        editor.retype_layer();
    }

    if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        && !editor.cancel_drag()
    {
        if editor.selection.is_some() {
            editor.selection = None;
            editor.clear_layer_selection_notice();
        } else {
            editor.set_tool(Tool::Select);
        }
    }

    for tool in Tool::ALL {
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, tool.key())) {
            editor.set_tool(tool);
        }
    }
}
