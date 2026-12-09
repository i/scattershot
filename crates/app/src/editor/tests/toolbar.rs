use egui::accesskit::{Role, Toggled};
use egui::{Shape, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{drag, harness, screen};
use crate::editor::tool::{ShapeKind, Tool};

#[test]
fn toolbar_tool_icons_select_their_tool_and_paint_the_key_on_the_button() {
    let mut harness = harness();
    for tool in Tool::ALL {
        let button = harness.get_by_role_and_label(Role::Button, tool.label());
        button.click();
        harness.run();
        assert_eq!(harness.state().tool, tool);

        let button = harness.get_by_role_and_label(Role::Button, tool.label());
        assert_eq!(button.accesskit_node().toggled(), Some(Toggled::True));
        assert!(
            harness.output().shapes.iter().any(|clipped| {
                matches!(&clipped.shape, Shape::Text(text)
                if button.rect().contains(text.pos) && text.galley.text() == tool.key().name())
            }),
            "missing {} key on the {} button",
            tool.key().name(),
            tool.label()
        );
    }
}

#[test]
fn toolbar_tools_and_stroke_sizes_share_square_cells_with_inset_keys() {
    let mut harness = harness();
    harness.set_size(vec2(1280.0, 860.0)).run();
    let size_cell = harness.get_by_label("M").rect();
    for label in [
        "Scattershot",
        "Color picker",
        "Undo",
        "Redo",
        "Save",
        "Copy",
    ] {
        let cell = harness.get_by_label(label).rect();
        assert_eq!(cell.center().y, size_cell.center().y, "{label} is off-row");
    }
    for tool in Tool::ALL {
        harness.get_by_label(tool.label()).click();
        harness.run();

        let cell = harness.get_by_label(tool.label()).rect();
        assert_eq!(cell.width(), cell.height(), "{tool:?} is not square");
        assert_eq!(cell.size(), size_cell.size(), "{tool:?} differs from M");
        assert_eq!(cell.center().y, size_cell.center().y, "{tool:?} is off-row");

        let key = tool.key().name();
        let key_bounds = harness.output().shapes.iter().find_map(|clipped| {
            let Shape::Text(text) = &clipped.shape else {
                return None;
            };
            (text.galley.text() == key && cell.contains(text.pos))
                .then(|| text.visual_bounding_rect())
        });
        let key_bounds = key_bounds.expect("the tool should paint its hotkey");
        assert!(
            cell.shrink(1.0).contains_rect(key_bounds)
                && key_bounds.min.x > cell.center().x
                && key_bounds.min.y > cell.center().y,
            "{key} is not inset in the bottom-right of {tool:?}: {key_bounds:?} in {cell:?}"
        );
    }
}

#[test]
fn toolbar_marks_layers_selected_when_the_editor_opens() {
    let harness = harness();
    let layers = harness.get_by_role_and_label(Role::Button, "Layers");
    assert_eq!(layers.accesskit_node().toggled(), Some(Toggled::True));
}

#[test]
fn toolbar_exposes_the_shape_toggle_only_for_outline_and_filled() {
    let mut harness = harness();
    assert!(harness.query_by_label("Circle").is_none());

    harness.get_by_label("Outline shape").click();
    harness.run();
    let square = harness.get_by_role_and_label(Role::RadioButton, "Square");
    assert_eq!(square.accesskit_node().toggled(), Some(Toggled::True));
    harness.get_by_label("Circle").click();
    harness.run();
    assert_eq!(harness.state().shape_kind, ShapeKind::Ellipse);
    let circle = harness.get_by_role_and_label(Role::RadioButton, "Circle");
    assert_eq!(circle.accesskit_node().toggled(), Some(Toggled::True));

    harness.get_by_label("Filled shape").click();
    harness.run();
    let circle = harness.get_by_role_and_label(Role::RadioButton, "Circle");
    assert_eq!(circle.accesskit_node().toggled(), Some(Toggled::True));

    harness.get_by_label("Arrow").click();
    harness.run();
    assert!(harness.query_by_label("Circle").is_none());
}

#[test]
fn toolbar_picker_remembers_the_chosen_color_and_a_recent_swatch_restyles_the_mark() {
    let mut harness = harness();
    let initial = harness.state().style.color;
    harness
        .get_by_role_and_label(Role::Button, "Color picker")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::SpinButton, "A")
            .is_none()
    );
    let green = harness
        .get_by_role_and_label(Role::SpinButton, "G")
        .rect()
        .center();
    drag(&mut harness, green, green + vec2(80.0, 0.0));
    let chosen = harness.state().style.color;
    assert_ne!(chosen, initial);
    let recent = format!(
        "Recent color #{:02X}{:02X}{:02X}",
        chosen.r, chosen.g, chosen.b
    );
    harness.get_by_role_and_label(Role::RadioButton, &recent);

    let blue = harness
        .get_by_role_and_label(Role::SpinButton, "B")
        .rect()
        .center();
    drag(&mut harness, blue, blue + vec2(80.0, 0.0));
    let other = harness.state().style.color;
    assert_ne!(other, chosen);
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::SpinButton, "G")
            .is_none()
    );

    harness.get_by_label("Arrow").click();
    harness.run();
    let from = screen(&harness, 50.0, 50.0);
    let to = screen(&harness, 180.0, 120.0);
    drag(&mut harness, from, to);
    assert_eq!(harness.state().document.annotations()[0].style.color, other);
    harness
        .get_by_role_and_label(Role::RadioButton, &recent)
        .click();
    harness.run();
    assert_eq!(harness.state().style.color, chosen);
    assert_eq!(
        harness.state().document.annotations()[0].style.color,
        chosen
    );
}

#[test]
fn dragging_empty_titlebar_space_requests_a_window_move_but_dragging_a_tool_does_not() {
    let mut harness = harness();
    harness.set_size(vec2(1280.0, 860.0)).run();
    let from = empty_titlebar_point(&harness);
    harness.hover_at(from);
    harness.drag_at(from);
    harness.step();
    let to = from + vec2(0.0, 10.0);
    harness.hover_at(to);
    harness.step();
    assert!(
        harness.output().viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::StartDrag)
    );
    harness.drop_at(to);
    harness.run();

    let tool = harness.get_by_label("Arrow").rect().center();
    harness.hover_at(tool);
    harness.drag_at(tool);
    harness.step();
    harness.hover_at(tool + vec2(0.0, 10.0));
    harness.step();
    assert!(
        !harness.output().viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::StartDrag)
    );
}

#[test]
fn double_clicking_empty_titlebar_space_toggles_window_zoom() {
    for maximized in [false, true] {
        let mut harness = harness();
        harness.set_size(vec2(1280.0, 860.0)).run();
        let at = empty_titlebar_point(&harness);
        harness
            .input_mut()
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .maximized = Some(maximized);
        for _ in 0..2 {
            harness.hover_at(at);
            harness.drag_at(at);
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            harness.step();
        }
        assert!(
            harness.output().viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Maximized(!maximized))
        );
    }
}

fn empty_titlebar_point(harness: &egui_kittest::Harness<'_, crate::editor::Editor>) -> egui::Pos2 {
    let size = harness.get_by_label("L").rect();
    let undo = harness.get_by_label("Undo").rect();
    egui::pos2((size.right() + undo.left()) / 2.0, size.center().y)
}

#[test]
fn resizing_editor_to_minimum_width_keeps_the_color_picker_visible() {
    let mut harness = harness();
    harness.set_size(vec2(1280.0, 860.0)).run();
    harness.get_by_label("Outline shape").click();
    harness.run();
    harness.set_size(vec2(640.0, 860.0)).run();

    let copy = harness.get_by_label("Copy").rect();
    let well = harness.get_by_label("Color picker").rect();
    assert!(!copy.intersects(well));
    let color = crate::editor::canvas::color32(harness.state().style.color);
    assert!(harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, Shape::Rect(shape)
            if shape.fill == color && well.contains_rect(shape.rect)
                && clipped.clip_rect.contains_rect(shape.rect))
    }));
}
