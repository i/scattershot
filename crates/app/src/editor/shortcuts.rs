use egui::{Event, Key, KeyboardShortcut, Modifiers, Ui};

use super::Editor;
use super::tool::{BrushSize, Tool};

pub(super) const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
pub(super) const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
pub(super) const COPY_AND_FINISH: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
pub(super) const COPY_PROMPT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Enter);
pub(super) const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const COPY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::C);
const PASTE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::V);
const FIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0);

pub(crate) fn is_reserved_shortcut(key: Key) -> bool {
    matches!(
        key,
        Key::Delete | Key::Backspace | Key::Escape | Key::Enter | Key::Tab
    )
}

pub(super) fn close_pressed(ui: &Ui) -> bool {
    ui.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    key: Key::W,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if modifiers.matches_exact(Modifiers::COMMAND)
            )
        })
    })
}

/// Runs before any widget sees the frame's keys, so Copy and Save can finish
/// an open text entry and Cmd+Enter is not handled by the text widget.
pub(super) fn handle(editor: &mut Editor, ui: &Ui) {
    if super::toolbar::color_picker_open(ui.ctx()) {
        return;
    }

    let editing_text = editor.text_entry.is_some() || ui.text_edit_focused();
    if ui.input_mut(|input| input.consume_shortcut(&COPY_PROMPT)) {
        editor.copy_prompt(ui.ctx());
    } else if ui.input_mut(|input| input.consume_shortcut(&COPY_AND_FINISH)) {
        editor.copy();
    }
    if ui.input_mut(|input| input.consume_shortcut(&SAVE)) {
        editor.save();
    }
    // Escape can clear egui focus before these shortcuts see the frame.
    if editing_text {
        return;
    }

    // Only past the text-entry return: while typing, Cmd+V is the text field's
    // own paste. egui-winit may deliver it as a clipboard event, not a key.
    let paste = consume_clipboard_shortcut(ui, &PASTE, |event| matches!(event, Event::Paste(_)));

    // Redo first: undo's pattern also matches with Shift held.
    if ui.input_mut(|input| input.consume_shortcut(&REDO)) {
        editor.redo();
    } else if ui.input_mut(|input| input.consume_shortcut(&UNDO)) {
        editor.undo();
    }
    if consume_clipboard_shortcut(ui, &COPY, |event| matches!(event, Event::Copy))
        && !editor.copy_layers()
    {
        editor.copy();
    }
    if paste {
        let pointer = ui.input(|input| input.pointer.hover_pos());
        let image_pointer = pointer.and_then(|pointer| editor.viewport.image_at(pointer));
        editor.paste_layers(image_pointer);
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
        && (editor.tool == Tool::Crop || !editor.cancel_drag())
    {
        if editor.selection.is_some() {
            editor.selection = None;
            editor.clear_layer_selection_notice();
        } else {
            editor.set_tool(Tool::Select);
        }
    }

    if consume_unmodified_key(ui, editor.keys.guides) {
        editor.toggle_smart_guides();
    }

    for tool in Tool::ALL {
        if consume_unmodified_key(ui, tool.shortcut(editor.keys)) {
            editor.set_tool(tool);
        }
    }

    #[cfg(target_os = "macos")]
    if consume_unmodified_key(ui, editor.keys.eyedropper) {
        editor.sample_color(ui.ctx());
    }

    for (preset, key) in BrushSize::ALL.into_iter().zip(editor.keys.brush_sizes) {
        if consume_unmodified_key(ui, key) {
            editor.set_size(preset.width(editor.default_size));
        }
    }
}

fn consume_unmodified_key(ui: &Ui, key: Key) -> bool {
    ui.input_mut(|input| {
        let Some(index) = input.events.iter().position(|event| {
            matches!(event, Event::Key { key: event_key, pressed: true, modifiers, .. }
                if *event_key == key && modifiers.is_none())
        }) else {
            return false;
        };
        input.events.remove(index);
        true
    })
}

fn consume_clipboard_shortcut(
    ui: &Ui,
    shortcut: &KeyboardShortcut,
    matches_event: impl Fn(&Event) -> bool,
) -> bool {
    ui.input_mut(|input| {
        let event_count = input.events.len();
        input.events.retain(|event| !matches_event(event));
        (event_count != input.events.len()) | input.consume_shortcut(shortcut)
    })
}
