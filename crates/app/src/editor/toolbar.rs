use egui::{
    Button, Color32, KeyboardShortcut, Modifiers, Response, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, vec2,
};
use scattershot_core::Color;

use super::Editor;
use super::canvas::{SELECTION_COLOR, color32};
use super::shortcuts::{COPY, COPY_AND_FINISH, REDO, SAVE, UNDO};
use super::tool::Tool;

pub(super) const PALETTE: [(&str, Color); 8] = [
    ("Red", Color::rgb(255, 59, 48)),
    ("Orange", Color::rgb(255, 149, 0)),
    ("Yellow", Color::rgb(255, 204, 0)),
    ("Green", Color::rgb(52, 199, 89)),
    ("Blue", Color::rgb(0, 122, 255)),
    ("Purple", Color::rgb(175, 82, 222)),
    ("Black", Color::BLACK),
    ("White", Color::WHITE),
];

/// Stroke widths on offer, as multiples of the screenshot's default.
const SIZES: [(&str, f32); 3] = [("S", 0.6), ("M", 1.0), ("L", 1.6)];

pub(super) fn show(editor: &mut Editor, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        for tool in Tool::ALL {
            let shortcut = ui
                .ctx()
                .format_shortcut(&KeyboardShortcut::new(Modifiers::NONE, tool.key()));
            if ui
                .selectable_label(editor.tool == tool, tool.label())
                .on_hover_text(shortcut)
                .clicked()
            {
                editor.set_tool(tool);
            }
        }

        ui.separator();
        for (name, color) in PALETTE {
            if swatch(ui, name, color, editor.style.color == color).clicked() {
                editor.set_color(color);
            }
        }

        ui.separator();
        for (label, factor) in SIZES {
            let size = size_for(editor.default_size, factor);
            if ui
                .selectable_label(editor.style.size == size, label)
                .clicked()
            {
                editor.set_size(size);
            }
        }

        ui.separator();
        if ui
            .add_enabled(editor.history.can_undo(), Button::new("Undo"))
            .on_hover_text(ui.ctx().format_shortcut(&UNDO))
            .clicked()
        {
            editor.undo();
        }
        if ui
            .add_enabled(editor.history.can_redo(), Button::new("Redo"))
            .on_hover_text(ui.ctx().format_shortcut(&REDO))
            .clicked()
        {
            editor.redo();
        }

        ui.separator();
        if ui
            .button("Save")
            .on_hover_text(ui.ctx().format_shortcut(&SAVE))
            .clicked()
        {
            editor.save();
        }
        let copy_hint = format!(
            "{} or {}",
            ui.ctx().format_shortcut(&COPY),
            ui.ctx().format_shortcut(&COPY_AND_FINISH)
        );
        if ui.button("Copy").on_hover_text(copy_hint).clicked() {
            editor.copy();
        }
    });
}

pub(super) fn size_for(default_size: f32, factor: f32) -> f32 {
    (default_size * factor).round().max(1.0)
}

fn swatch(ui: &mut Ui, name: &str, color: Color, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
    let painter = ui.painter();
    painter.rect_filled(rect.shrink(3.0), 3.0, color32(color));
    painter.rect_stroke(
        rect.shrink(3.0),
        3.0,
        Stroke::new(1.0, Color32::from_gray(110)),
        StrokeKind::Outside,
    );
    if selected {
        painter.rect_stroke(
            rect,
            4.0,
            Stroke::new(2.0, SELECTION_COLOR),
            StrokeKind::Inside,
        );
    }
    response.on_hover_text(name)
}
