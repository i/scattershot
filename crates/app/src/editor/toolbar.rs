use std::sync::LazyLock;

use egui::{
    Align2, Color32, Context, FontId, Id, Key, KeyboardShortcut, Popup, PopupCloseBehavior, Pos2,
    Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use egui_phosphor::regular as icon;
use scattershot_core::Color;

use super::Editor;
use super::canvas::color32;
use super::shortcuts::{COPY_AND_FINISH, COPY_PROMPT, REDO, SAVE, UNDO};
use super::theme::{ACCENT, CORNER_RADIUS, icon_font, semibold};
use super::tool::{BrushSize, ShapeKind, Tool};

const CHROME: Color32 = Color32::from_black_alpha(96);

const DIVIDER: Color32 = Color32::from_rgba_premultiplied(54, 54, 54, 54);

const SELECTED: Color32 = Color32::from_rgb(68, 73, 84);

const HOVERED: Color32 = Color32::from_gray(57);

const PRESSED: Color32 = Color32::from_gray(73);

const INK: Color32 = Color32::from_gray(232);

const MUTED: Color32 = Color32::from_gray(184);

const CELL_SIZE: f32 = 28.0;

const EDGE_INSET: f32 = 12.0;

const CAPSULE_PADDING: f32 = 8.0;

const ROW_PADDING: f32 = 6.0;

const ROW_SPACING: f32 = 4.0;

const CONTROL_SPACING: f32 = 2.0;

const COPY_WIDTH: f32 = 66.0;

const CELL_STEP: f32 = CELL_SIZE + CONTROL_SPACING;

const DIVIDER_WIDTH: f32 = 3.0;

const DIVIDER_STEP: f32 = DIVIDER_WIDTH + CONTROL_SPACING;

const TOOLS_SPAN: f32 = Tool::ALL.len() as f32 * CELL_STEP + DIVIDER_STEP;

const COLOR_CONTROLS: usize = if cfg!(target_os = "macos") { 2 } else { 1 };

const STYLES_SPAN: f32 = (COLOR_CONTROLS + BrushSize::ALL.len()) as f32 * CELL_STEP + DIVIDER_STEP;

const ACTIONS_SPAN: f32 = 3.0 * CELL_STEP + COPY_WIDTH + CONTROL_SPACING;

const SHAPE_SPAN: f32 = 2.0 * CELL_STEP;

pub(super) const WRAP_MIN_WIDTH: f32 =
    TOOLS_SPAN + SHAPE_SPAN + DIVIDER_STEP + ACTIONS_SPAN + 2.0 * (EDGE_INSET + CAPSULE_PADDING);

pub(super) const INLINE_MIN_WIDTH: f32 = WRAP_MIN_WIDTH + STYLES_SPAN + DIVIDER_STEP;

const RECENT_COLOR_LIMIT: usize = 5;

const SWATCH_BORDER: Stroke = Stroke {
    width: 1.0,
    color: Color32::from_rgba_premultiplied(53, 53, 53, 53),
};

static COLOR_PICKER_ID: LazyLock<Id> = LazyLock::new(|| Id::unique("editor_color_picker"));

fn style_is_inline(width: f32, recent_colors: usize) -> bool {
    width >= INLINE_MIN_WIDTH + recent_colors as f32 * CELL_STEP
}

pub(super) fn height(width: f32, recent_colors: usize) -> f32 {
    let base_height = CELL_SIZE + 4.0 * ROW_PADDING;
    if style_is_inline(width, recent_colors) {
        base_height
    } else {
        base_height + CELL_SIZE + ROW_SPACING
    }
}

pub(super) fn color_picker_open(ctx: &Context) -> bool {
    Popup::is_id_open(ctx, *COLOR_PICKER_ID)
}

pub(super) fn show(editor: &mut Editor, ui: &mut Ui) {
    let recent = editor.other_recent_colors().count();
    let width = ui.available_width();
    let inline = style_is_inline(width, recent);
    let shapes = matches!(editor.tool, Tool::Outline | Tool::Filled);
    let tools_span = TOOLS_SPAN + if shapes { SHAPE_SPAN } else { 0.0 };
    let styles_span = STYLES_SPAN + recent as f32 * CELL_STEP;
    let primary_span = tools_span + DIVIDER_STEP + ACTIONS_SPAN;
    let capsule_span = if inline {
        primary_span + styles_span + DIVIDER_STEP
    } else {
        primary_span.max(styles_span)
    };
    let capsule_width = (capsule_span - CONTROL_SPACING + 2.0 * CAPSULE_PADDING)
        .min((width - 2.0 * EDGE_INSET).max(1.0));
    let capsule = Rect::from_min_size(
        pos2(
            ui.max_rect().center().x - capsule_width / 2.0,
            ui.cursor().top() + ROW_PADDING,
        ),
        vec2(capsule_width, height(width, recent) - 2.0 * ROW_PADDING),
    );
    ui.painter().rect(
        capsule,
        12.0,
        CHROME,
        Stroke::new(1.0, Color32::from_white_alpha(20)),
        StrokeKind::Inside,
    );
    let mut ui = ui
        .new_child(UiBuilder::new().max_rect(capsule.shrink2(vec2(CAPSULE_PADDING, ROW_PADDING))));
    ui.spacing_mut().item_spacing = vec2(CONTROL_SPACING, ROW_SPACING);
    ui.spacing_mut().interact_size.y = CELL_SIZE;
    ui.horizontal(|ui| {
        show_tool(editor, ui, Tool::Select);
        divider(ui);
        for tool in Tool::ALL {
            if tool != Tool::Select {
                show_tool(editor, ui, tool);
            }
        }
        if shapes {
            shape_toggle(ui, &mut editor.shape_kind);
        }
        if inline {
            divider(ui);
            style_controls(editor, ui);
        }
        divider(ui);
        actions(editor, ui);
    });
    if !inline {
        ui.horizontal(|ui| {
            ui.add_space(((capsule_span - styles_span) / 2.0).max(0.0));
            style_controls(editor, ui);
        });
    }
}

fn show_tool(editor: &mut Editor, ui: &mut Ui, tool: Tool) {
    if tool_button(ui, tool, tool.shortcut(editor.keys), editor.tool == tool).clicked() {
        editor.set_tool(tool);
    }
}

fn style_controls(editor: &mut Editor, ui: &mut Ui) {
    colors(editor, ui);
    divider(ui);
    for (preset, key) in BrushSize::ALL.into_iter().zip(editor.keys.brush_sizes) {
        let size = preset.width(editor.default_size);
        let response = button(
            ui,
            CELL_SIZE,
            Role::Button,
            preset.label,
            Some(editor.style.size == size),
        );
        ui.painter()
            .circle_filled(response.rect.center(), preset.indicator_radius, INK);
        if hotkey_hint(ui, response, key, preset.label).clicked() {
            editor.set_size(size);
        }
    }
}

fn actions(editor: &mut Editor, ui: &mut Ui) {
    let undo = ui.add_enabled_ui(editor.history.can_undo(), |ui| {
        action(ui, "Undo", icon::ARROW_COUNTER_CLOCKWISE, UNDO)
    });
    if undo.inner.clicked() {
        editor.undo();
    }
    let redo = ui.add_enabled_ui(editor.history.can_redo(), |ui| {
        action(ui, "Redo", icon::ARROW_CLOCKWISE, REDO)
    });
    if redo.inner.clicked() {
        editor.redo();
    }
    if action(ui, "Save", icon::FLOPPY_DISK, SAVE).clicked() {
        editor.save();
    }
    if copy_button(ui).clicked() {
        editor.copy();
    }
}

fn button(ui: &mut Ui, width: f32, role: Role, label: &str, selected: Option<bool>) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, CELL_SIZE), Sense::click());
    response.widget_info(|| match selected {
        Some(selected) => WidgetInfo::selected(role, ui.is_enabled(), selected, label),
        None => WidgetInfo::labeled(role, ui.is_enabled(), label),
    });
    let fill = if selected == Some(true) {
        SELECTED
    } else if response.is_pointer_button_down_on() {
        PRESSED
    } else if response.hovered() {
        HOVERED
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CORNER_RADIUS, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CORNER_RADIUS,
            Stroke::new(1.0, ACCENT),
            StrokeKind::Inside,
        );
    }
    response
}

fn tool_button(ui: &mut Ui, tool: Tool, key: Key, selected: bool) -> Response {
    let response = button(ui, CELL_SIZE, Role::Button, tool.label(), Some(selected));
    let center = response.rect.center();
    let (glyph, second) = match tool {
        Tool::Select => (icon::SELECTION, None),
        Tool::Text => (icon::TEXT_T, None),
        Tool::Arrow => (icon::ARROW_UP_RIGHT, None),
        Tool::Outline | Tool::Filled => (icon::SQUARE, Some(icon::CIRCLE)),
        Tool::Draw => (icon::PENCIL_SIMPLE, None),
        Tool::Crop => (icon::CROP, None),
    };
    if let Some(second) = second {
        let font = icon_font(11.0, tool == Tool::Filled);
        paint_icon(ui, center - vec2(4.5, 1.0), glyph, font.clone());
        paint_icon(ui, center + vec2(4.5, 1.0), second, font);
    } else {
        paint_icon(ui, center, glyph, icon_font(17.0, false));
    }
    hotkey_hint(ui, response, key, tool.label())
}

fn hotkey_hint(ui: &Ui, response: Response, key: Key, label: &str) -> Response {
    let key = key.name();
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_keyboard_shortcut(key);
    });
    paint_text(
        ui,
        response.rect.right_bottom() - vec2(3.0, 2.5),
        Align2::RIGHT_BOTTOM,
        key,
        FontId::proportional(7.5),
        MUTED,
    );
    response.on_hover_ui(|ui| {
        ui.label(format!("{label}  {key}"));
    })
}

fn shape_toggle(ui: &mut Ui, kind: &mut ShapeKind) {
    let backdrop = ui.painter().add(egui::Shape::Noop);
    let mut bounds = Rect::NOTHING;
    for (label, glyph, value) in [
        ("Square", icon::SQUARE, ShapeKind::Rect),
        ("Circle", icon::CIRCLE, ShapeKind::Ellipse),
    ] {
        let response = button(
            ui,
            CELL_SIZE,
            Role::RadioButton,
            label,
            Some(*kind == value),
        );
        bounds = bounds.union(response.rect);
        paint_icon(ui, response.rect.center(), glyph, icon_font(15.0, false));
        if response.on_hover_text(label).clicked() {
            *kind = value;
        }
    }
    ui.painter().set(
        backdrop,
        egui::Shape::rect_filled(bounds, CORNER_RADIUS, Color32::from_gray(37)),
    );
}

fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(DIVIDER_WIDTH, CELL_SIZE), Sense::hover());
    let center = rect.center();
    ui.painter().vline(
        center.x,
        center.y - 9.0..=center.y + 9.0,
        Stroke::new(1.0, DIVIDER),
    );
}

fn colors(editor: &mut Editor, ui: &mut Ui) {
    let well = button(ui, CELL_SIZE, Role::Button, "Color picker", None);
    let pending_id = COLOR_PICKER_ID.with("pending color");
    let pending = ui.data(|data| data.get_temp::<Color32>(pending_id));
    let mut color = pending.unwrap_or_else(|| color32(editor.style.color));
    swatch(
        ui,
        Rect::from_center_size(well.rect.center(), vec2(14.0, 14.0)),
        color,
    );
    let mut changed = false;
    Popup::menu(&well)
        .id(*COLOR_PICKER_ID)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().slider_width = 260.0;
            changed = egui::color_picker::color_picker_color32(
                ui,
                &mut color,
                egui::color_picker::Alpha::Opaque,
            );
        });
    well.on_hover_text("Color picker");
    let mut choice = None;
    if changed || pending.is_some() {
        // A picker drag is one color choice, not an undo entry for every sampled color.
        if ui.input(|input| input.pointer.primary_down()) {
            ui.data_mut(|data| data.insert_temp(pending_id, color));
        } else {
            ui.data_mut(|data| data.remove::<Color32>(pending_id));
            let chosen = Color::rgb(color.r(), color.g(), color.b());
            if chosen != editor.style.color {
                choice = Some(chosen);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let eyedropper = button(ui, CELL_SIZE, Role::Button, "Eyedropper", None);
        paint_icon(
            ui,
            eyedropper.rect.center(),
            icon::EYEDROPPER,
            icon_font(17.0, false),
        );
        if hotkey_hint(
            ui,
            eyedropper,
            editor.keys.eyedropper,
            "Sample a color from the screen",
        )
        .clicked()
        {
            editor.sample_color(ui.ctx());
        }
    }

    for color in editor.other_recent_colors() {
        let label = format!(
            "Recent color #{:02X}{:02X}{:02X}",
            color.r, color.g, color.b
        );
        let response = recent_swatch(ui, &label, color32(color));
        if response.on_hover_text(label).clicked() {
            choice = Some(color);
        }
    }
    if let Some(color) = choice {
        apply_color(editor, color);
        ui.ctx().request_repaint();
    }
}

fn recent_swatch(ui: &mut Ui, label: &str, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(CELL_SIZE, CELL_SIZE), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let center = rect.center();
    ui.painter().circle(center, 6.5, color, SWATCH_BORDER);
    let ring = if response.has_focus() {
        Some(Stroke::new(2.0, ACCENT))
    } else if response.hovered() {
        Some(Stroke::new(1.0, MUTED))
    } else {
        None
    };
    if let Some(ring) = ring {
        ui.painter().circle_stroke(center, 8.5, ring);
    }
    response
}

fn swatch(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter()
        .rect(rect, 4.0, color, SWATCH_BORDER, StrokeKind::Inside);
}

pub(super) fn apply_color(editor: &mut Editor, color: Color) {
    editor.set_color(color);
    editor.recent_colors.retain(|&recent| recent != color);
    if editor.recent_colors.len() == RECENT_COLOR_LIMIT {
        editor.recent_colors.pop();
    }
    editor.recent_colors.insert(0, color);
}

fn action(ui: &mut Ui, label: &str, glyph: &str, shortcut: KeyboardShortcut) -> Response {
    let response = button(ui, CELL_SIZE, Role::Button, label, None);
    paint_icon(ui, response.rect.center(), glyph, icon_font(17.0, false));
    response.on_hover_ui(|ui| {
        ui.label(format!("{label}  {}", ui.ctx().format_shortcut(&shortcut)));
    })
}

fn copy_button(ui: &mut Ui) -> Response {
    let response = button(ui, COPY_WIDTH, Role::Button, "Copy", None);
    if !response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.shrink2(vec2(1.0, 2.0)),
            CORNER_RADIUS,
            Stroke::new(1.0, Color32::from_gray(105)),
            StrokeKind::Inside,
        );
    }
    paint_text(
        ui,
        response.rect.center(),
        Align2::CENTER_CENTER,
        "Copy",
        FontId::new(13.0, semibold()),
        INK,
    );
    response.on_hover_ui(|ui| {
        ui.label(format!(
            "Copy image  {}",
            ui.ctx().format_shortcut(&COPY_AND_FINISH)
        ));
        ui.label(format!(
            "Copy list of changes as text  {}",
            ui.ctx().format_shortcut(&COPY_PROMPT)
        ));
    })
}

fn paint_icon(ui: &Ui, at: Pos2, glyph: &str, font: FontId) {
    paint_text(ui, at, Align2::CENTER_CENTER, glyph, font, INK);
}

fn paint_text(ui: &Ui, at: Pos2, align: Align2, text: &str, font: FontId, color: Color32) {
    // Font metrics center the line box, not the ink. Align the ink to the grid.
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(text.into(), font, color);
    let bounds = galley.mesh_bounds;
    let origin = align.anchor_size(at, bounds.size()).min - bounds.min.to_vec2();
    painter.galley(origin, galley, color);
}
