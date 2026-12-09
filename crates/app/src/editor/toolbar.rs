use std::sync::LazyLock;

use egui::{
    Align2, Color32, Context, FontId, Frame, Id, KeyboardShortcut, Margin, PointerButton, Popup,
    PopupCloseBehavior, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, ViewportCommand,
    WidgetInfo, vec2,
};
use egui_phosphor::regular as icon;
use scattershot_core::Color;

use super::Editor;
use super::canvas::color32;
use super::shortcuts::{COPY_AND_FINISH, REDO, SAVE, UNDO};
use super::theme::{ACCENT, CORNER_RADIUS, icon_font, semibold};
use super::tool::{ShapeKind, Tool};

const CHROME: Color32 = Color32::from_rgb(43, 43, 45);

const DIVIDER: Color32 = Color32::from_gray(65);

const SELECTED: Color32 = Color32::from_rgb(68, 73, 84);

const HOVERED: Color32 = Color32::from_gray(57);

const PRESSED: Color32 = Color32::from_gray(73);

const INK: Color32 = Color32::from_gray(214);

const MUTED: Color32 = Color32::from_gray(142);

const CELL_SIZE: f32 = 28.0;

const DEFAULT_ROW_HEIGHT: f32 = 44.0;

const HORIZONTAL_MARGIN: i8 = 8;

const WRAPPED_ROW_BOTTOM_MARGIN: f32 = 6.0;

const CONTROL_SPACING: f32 = 2.0;

const COPY_WIDTH: f32 = 66.0;

const ACTION_GROUP_WIDTH: f32 = 3.0 * CELL_SIZE + COPY_WIDTH + 3.0 * CONTROL_SPACING;

const TRAFFIC_LIGHT_GAP: f32 = if cfg!(target_os = "macos") { 70.0 } else { 0.0 };

const TITLE_WIDTH: f32 = 84.0;

// Leave room for the shape toggle and a full recent palette before putting style controls inline.
const INLINE_STYLE_WIDTH: f32 = 880.0;

const RECENT_COLOR_LIMIT: usize = 5;

const SWATCH_BORDER: Stroke = Stroke {
    width: 1.0,
    color: Color32::from_rgba_premultiplied(53, 53, 53, 53),
};

static COLOR_PICKER_ID: LazyLock<Id> = LazyLock::new(|| Id::unique("editor_color_picker"));

/// Stroke widths on offer, as multiples of the screenshot's default.
const SIZES: [(&str, f32, f32); 3] = [("S", 0.6, 2.0), ("M", 1.0, 3.0), ("L", 1.6, 4.0)];

pub(super) fn frame() -> Frame {
    Frame::new()
        .fill(CHROME)
        .inner_margin(Margin::symmetric(HORIZONTAL_MARGIN, 0))
}

pub(super) fn row_height(ui: &Ui) -> f32 {
    crate::capture_session::editor_titlebar_height(ui)
        .unwrap_or(DEFAULT_ROW_HEIGHT)
        .max(CELL_SIZE)
}

pub(super) fn height(ui: &Ui, row_height: f32) -> f32 {
    let inner_width = ui.available_width() - 2.0 * f32::from(HORIZONTAL_MARGIN);
    if inner_width < INLINE_STYLE_WIDTH {
        // Reserve the second row before painting so the panel doesn't clip it on resize.
        row_height + ui.spacing().item_spacing.y + CELL_SIZE + WRAPPED_ROW_BOTTOM_MARGIN
    } else {
        row_height
    }
}

pub(super) fn color_picker_open(ctx: &Context) -> bool {
    Popup::is_id_open(ctx, *COLOR_PICKER_ID)
}

pub(super) fn show(editor: &mut Editor, ui: &mut Ui, row_height: f32) {
    ui.spacing_mut().item_spacing.x = CONTROL_SPACING;
    ui.spacing_mut().interact_size.y = CELL_SIZE;
    let inline_style = ui.available_width() >= INLINE_STYLE_WIDTH;
    let row_padding = (row_height - CELL_SIZE) / 2.0;
    let traffic_light_gap = TRAFFIC_LIGHT_GAP / ui.ctx().zoom_factor();
    ui.add_space(row_padding);
    ui.horizontal(|ui| {
        ui.add_space(traffic_light_gap);
        title(ui);
        for tool in [Tool::Select, Tool::Layers] {
            show_tool(editor, ui, tool);
        }
        divider(ui);
        for tool in Tool::ALL {
            if !matches!(tool, Tool::Select | Tool::Layers) {
                show_tool(editor, ui, tool);
            }
        }
        if matches!(editor.tool, Tool::Outline | Tool::Filled) {
            shape_toggle(ui, &mut editor.shape_kind);
        }
        if inline_style {
            divider(ui);
            style_controls(editor, ui);
        }
        let empty_width = ui.available_width() - ACTION_GROUP_WIDTH - CONTROL_SPACING;
        if empty_width > 0.0 {
            titlebar_hit_area(ui, empty_width);
        }
        actions(editor, ui);
    });
    if !inline_style {
        ui.add_space(row_padding);
        ui.horizontal(|ui| {
            ui.add_space(traffic_light_gap + TITLE_WIDTH + CONTROL_SPACING);
            style_controls(editor, ui);
        });
    }
}

fn title(ui: &mut Ui) {
    let response = titlebar_hit_area(ui, TITLE_WIDTH);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, "Scattershot"));
    paint_text(
        ui,
        response.rect.left_center(),
        Align2::LEFT_CENTER,
        "Scattershot",
        FontId::new(14.0, semibold()),
        INK,
    );
}

fn titlebar_hit_area(ui: &mut Ui, width: f32) -> Response {
    let (_, response) = ui.allocate_exact_size(vec2(width, CELL_SIZE), Sense::click_and_drag());
    if response.double_clicked_by(PointerButton::Primary) {
        let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if response.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    response
}

fn show_tool(editor: &mut Editor, ui: &mut Ui, tool: Tool) {
    if tool_button(ui, tool, editor.tool == tool).clicked() {
        editor.set_tool(tool);
    }
}

fn style_controls(editor: &mut Editor, ui: &mut Ui) {
    colors(editor, ui);
    divider(ui);
    for (label, factor, radius) in SIZES {
        let size = size_for(editor.default_size, factor);
        let response = button(
            ui,
            CELL_SIZE,
            Role::Button,
            label,
            Some(editor.style.size == size),
        );
        ui.painter()
            .circle_filled(response.rect.center(), radius, INK);
        if response.clicked() {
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

pub(super) fn size_for(default_size: f32, factor: f32) -> f32 {
    (default_size * factor).round().max(1.0)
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

fn tool_button(ui: &mut Ui, tool: Tool, selected: bool) -> Response {
    let response = button(ui, CELL_SIZE, Role::Button, tool.label(), Some(selected));
    let center = response.rect.center();
    let (glyph, second) = match tool {
        Tool::Select => (icon::SELECTION, None),
        Tool::Text => (icon::TEXT_T, None),
        Tool::Arrow => (icon::ARROW_UP_RIGHT, None),
        Tool::Outline | Tool::Filled => (icon::SQUARE, Some(icon::CIRCLE)),
        Tool::Draw => (icon::PENCIL_SIMPLE, None),
        Tool::Layers => (icon::STACK, None),
    };
    if let Some(second) = second {
        let font = icon_font(11.0, tool == Tool::Filled);
        paint_icon(ui, center - vec2(4.5, 1.0), glyph, font.clone());
        paint_icon(ui, center + vec2(4.5, 1.0), second, font);
    } else {
        paint_icon(ui, center, glyph, icon_font(17.0, false));
    }
    let key = tool.key().name();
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
        ui.label(format!("{}  {key}", tool.label()));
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
    let (rect, _) = ui.allocate_exact_size(vec2(3.0, CELL_SIZE), Sense::hover());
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
    if changed || pending.is_some() {
        // A picker drag is one color choice, not an undo entry for every sampled color.
        if ui.input(|input| input.pointer.primary_down()) {
            ui.data_mut(|data| data.insert_temp(pending_id, color));
        } else {
            ui.data_mut(|data| data.remove::<Color32>(pending_id));
            let chosen = Color::rgb(color.r(), color.g(), color.b());
            if chosen != editor.style.color {
                apply_color(editor, chosen);
            }
        }
    }

    let mut clicked = None;
    for &color in &editor.recent_colors {
        let label = format!(
            "Recent color #{:02X}{:02X}{:02X}",
            color.r, color.g, color.b
        );
        let response = recent_swatch(ui, &label, color32(color), color == editor.style.color);
        if response.on_hover_text(label).clicked() {
            clicked = Some(color);
        }
    }
    if let Some(color) = clicked {
        apply_color(editor, color);
    }
}

fn recent_swatch(ui: &mut Ui, label: &str, color: Color32, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(CELL_SIZE, CELL_SIZE), Sense::click());
    response
        .widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), selected, label));
    let center = rect.center();
    ui.painter().circle(center, 6.5, color, SWATCH_BORDER);
    let ring = if response.has_focus() {
        Some(Stroke::new(2.0, ACCENT))
    } else if selected {
        Some(Stroke::new(1.0, ACCENT))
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

fn apply_color(editor: &mut Editor, color: Color) {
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
            "Copy  {}",
            ui.ctx().format_shortcut(&COPY_AND_FINISH)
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
