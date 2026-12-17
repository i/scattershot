use std::sync::mpsc;

use egui::accesskit::{Role, Toggled};
use egui::{Key, Shape, vec2};
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::{click, drag, harness, harness_with_settings, screen, type_text};
use crate::config::EditorSettings;
use crate::editor::Detection;
use crate::editor::detection::DetectedLayers;
use crate::editor::tool::{ShapeKind, Tool};

#[test]
fn clicking_each_toolbar_tool_selects_it() {
    let mut harness = harness();
    for tool in Tool::ALL {
        let button = harness.get_by_role_and_label(Role::Button, tool.label());
        button.click();
        harness.run();
        assert_eq!(harness.state().tool, tool);

        let button = harness.get_by_role_and_label(Role::Button, tool.label());
        assert_eq!(button.accesskit_node().toggled(), Some(Toggled::True));
    }
}

#[test]
fn remapped_keys_drive_the_editor_and_appear_on_the_toolbar() {
    let mut settings = EditorSettings::for_test(std::env::temp_dir());
    settings.keys.arrow = Key::Q;
    settings.keys.guides = Key::J;
    settings.keys.select = Key::K;
    settings.keys.crop = Key::B;
    settings.keys.brush_sizes[0] = Key::C;
    let mut harness = harness_with_settings(Vec::new(), None, settings);

    harness.key_press(Key::A);
    harness.run();
    assert_eq!(harness.state().tool, Tool::Select);
    harness.key_press(Key::Q);
    harness.run();
    assert_eq!(harness.state().tool, Tool::Arrow);
    let button = harness.get_by_role_and_label(Role::Button, "Arrow");
    assert!(harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, Shape::Text(text)
            if button.rect().contains(text.pos) && text.galley.text() == "Q")
    }));

    harness.key_press(Key::G);
    harness.run();
    assert!(harness.state().smart_guides);
    harness.key_press(Key::J);
    harness.run();
    assert!(!harness.state().smart_guides);

    let (send, receive) = mpsc::channel();
    harness.state_mut().detection = Detection::Finding(receive);
    assert!(
        send.send(DetectedLayers {
            layers: Vec::new(),
            notice: None
        })
        .is_ok()
    );
    harness.run();
    assert_eq!(
        harness.state().status,
        "Found 0 layers. Press K to edit the screenshot."
    );
    harness.key_press(Key::V);
    harness.run();
    assert_eq!(harness.state().tool, Tool::Arrow);
    harness.key_press(Key::K);
    harness.run();
    assert_eq!(harness.state().tool, Tool::Select);

    harness.key_press(Key::Num1);
    harness.run();
    assert_eq!(
        harness.get_by_label("M").accesskit_node().toggled(),
        Some(Toggled::True)
    );
    harness.key_press(Key::C);
    harness.run();
    let small = harness.get_by_label("S");
    assert_eq!(small.accesskit_node().toggled(), Some(Toggled::True));
    assert_key_hint(&harness, small.rect(), "C");

    harness.key_press(Key::B);
    harness.run();
    let crop = harness.get_by_role_and_label(Role::Button, "Crop");
    assert_eq!(crop.accesskit_node().toggled(), Some(Toggled::True));
    assert_key_hint(&harness, crop.rect(), "B");
}

#[test]
fn toolbar_tools_and_stroke_sizes_share_square_cells_with_inset_keys() {
    let mut harness = harness();
    harness.set_size(vec2(1280.0, 860.0)).run();
    let size_cell = harness.get_by_label("M").rect();
    for label in ["Color picker", "Undo", "Redo", "Save", "Copy"] {
        let cell = harness.get_by_label(label).rect();
        assert_eq!(cell.center().y, size_cell.center().y, "{label} is off-row");
    }

    #[cfg(target_os = "macos")]
    assert_eyedropper_beside_swatch(&harness);
    for tool in Tool::ALL {
        harness.get_by_label(tool.label()).click();
        harness.run();

        let cell = harness.get_by_label(tool.label()).rect();
        assert_eq!(cell.width(), cell.height(), "{tool:?} is not square");
        assert_eq!(cell.size(), size_cell.size(), "{tool:?} differs from M");
        assert_eq!(cell.center().y, size_cell.center().y, "{tool:?} is off-row");

        let key = tool.shortcut(harness.state().keys).name();
        assert_key_hint(&harness, cell, key);
    }
}

fn assert_key_hint(
    harness: &egui_kittest::Harness<'_, crate::editor::Editor>,
    cell: egui::Rect,
    key: &str,
) {
    let key_bounds = harness.output().shapes.iter().find_map(|clipped| {
        let Shape::Text(text) = &clipped.shape else {
            return None;
        };
        (text.galley.text() == key && cell.contains(text.pos)).then(|| text.visual_bounding_rect())
    });
    let key_bounds = key_bounds.expect("the button should paint its hotkey");
    assert!(
        cell.shrink(1.0).contains_rect(key_bounds)
            && key_bounds.min.x > cell.center().x
            && key_bounds.min.y > cell.center().y,
        "{key} is not inset in the bottom-right of {cell:?}"
    );
}

#[test]
fn number_keys_resize_the_selected_stroke_and_choose_the_next_brush_size() {
    let mut harness = harness();
    harness.key_press(Key::D);
    harness.run();
    let from = screen(&harness, 50.0, 50.0);
    let to = screen(&harness, 180.0, 120.0);
    drag(&mut harness, from, to);
    let sizes = [(Key::Num1, "S"), (Key::Num2, "M"), (Key::Num3, "L")].map(|(key, label)| {
        harness.key_press(key);
        harness.run();
        let button = harness.get_by_role_and_label(Role::Button, label);
        assert_eq!(button.accesskit_node().toggled(), Some(Toggled::True));
        assert_key_hint(&harness, button.rect(), key.name());
        harness.state().document.annotations()[0].style.size
    });
    assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2]);

    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::Num1);
    harness.run();
    let from = screen(&harness, 65.0, 100.0);
    let to = screen(&harness, 185.0, 130.0);
    drag(&mut harness, from, to);
    assert_eq!(
        harness.state().document.annotations()[1].style.size,
        sizes[2]
    );
}

#[test]
fn tool_and_brush_size_keys_leave_inline_text_entry_alone() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 100.0, 80.0);
    for (key, text) in [
        (Key::E, "e"),
        (Key::C, "c"),
        (Key::Num1, "1"),
        (Key::Num2, "2"),
        (Key::Num3, "3"),
    ] {
        harness.key_press(key);
        type_text(&mut harness, text);
    }
    harness.key_press(Key::Enter);
    harness.run();

    let [mark] = harness.state().document.annotations() else {
        panic!("expected one text mark");
    };
    assert!(matches!(&mark.shape, scattershot_core::Shape::Text { text, .. } if text == "ec123"));
    assert_eq!(mark.style.size, harness.state().default_size);
}

#[test]
fn clicking_a_tool_in_the_body_does_not_use_the_header() {
    let mut harness = harness();
    let arrow = harness.get_by_label("Arrow").rect();
    let canvas = harness.get_by_label("Screenshot").rect();
    let header_inset = if cfg!(target_os = "macos") {
        36.0
    } else {
        16.0
    };
    assert!(arrow.top() >= harness.ctx.content_rect().top() + header_inset);
    assert!(arrow.bottom() < canvas.top());

    harness.get_by_label("Arrow").click();
    harness.run();
    assert_eq!(harness.state().tool, Tool::Arrow);
}

#[test]
fn toolbar_marks_select_active_when_the_editor_opens() {
    let harness = harness();
    let select = harness.get_by_role_and_label(Role::Button, "Select");
    assert_eq!(select.accesskit_node().toggled(), Some(Toggled::True));
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Layers")
            .is_none()
    );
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
fn toolbar_hides_the_active_color_but_keeps_other_recent_swatches() {
    let mut harness = harness();
    let width = crate::editor::minimum_width(f32::INFINITY) + 16.0;
    harness.set_size(vec2(width, 600.0)).run();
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
    assert!(harness.query_by_label(&recent).is_none());
    assert_eq!(
        harness.get_by_label("Color picker").rect().center().y,
        harness.get_by_label("Copy").rect().center().y
    );

    let blue = harness
        .get_by_role_and_label(Role::SpinButton, "B")
        .rect()
        .center();
    drag(&mut harness, blue, blue + vec2(80.0, 0.0));
    let other = harness.state().style.color;
    assert_ne!(other, chosen);
    let other_recent = format!(
        "Recent color #{:02X}{:02X}{:02X}",
        other.r, other.g, other.b
    );
    assert!(harness.query_by_label(&other_recent).is_none());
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
    harness.get_by_label(&recent).click();
    harness.run();
    assert_eq!(harness.state().style.color, chosen);
    assert!(harness.query_by_label(&recent).is_none());
    harness.get_by_label(&other_recent);
    assert_eq!(
        harness.state().document.annotations()[0].style.color,
        chosen
    );
}

#[cfg(target_os = "macos")]
#[test]
fn eyedropper_restyles_the_selected_mark_once_and_cancel_leaves_it_alone() {
    let mut harness = harness();
    harness.get_by_label("Arrow").click();
    harness.run();
    let from = screen(&harness, 50.0, 50.0);
    let to = screen(&harness, 180.0, 120.0);
    drag(&mut harness, from, to);
    let original = harness.state().document.annotations()[0].style.color;

    let (sender, receiver) = mpsc::channel();
    harness.state_mut().color_sample = Some(receiver);
    sender.send(None).unwrap();
    harness.run();
    assert_eq!(
        harness.state().document.annotations()[0].style.color,
        original
    );
    assert!(harness.state().recent_colors.is_empty());

    let sampled = scattershot_core::Color::rgb(20, 137, 214);
    let (sender, receiver) = mpsc::channel();
    harness.state_mut().color_sample = Some(receiver);
    sender.send(Some(sampled)).unwrap();
    harness.run();
    assert_eq!(
        harness.state().document.annotations()[0].style.color,
        sampled
    );
    assert_eq!(harness.state().style.color, sampled);
    assert!(harness.query_by_label("Recent color #1489D6").is_none());

    harness.get_by_label("Undo").click();
    harness.run();
    assert_eq!(
        harness.state().document.annotations()[0].style.color,
        original
    );
}

#[test]
#[cfg(target_os = "macos")]
fn dragging_empty_titlebar_space_requests_a_window_move_but_dragging_a_tool_does_not() {
    let mut harness = harness();
    harness.set_size(vec2(1280.0, 860.0)).run();
    let from = harness.ctx.content_rect().center_top() + vec2(0.0, 18.0);
    harness.hover_at(from);
    harness.drag_at(from);
    harness.step();
    assert!(
        harness.output().viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::StartDrag)
    );
    harness.drop_at(from);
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
fn resizing_editor_to_minimum_width_keeps_the_color_picker_visible() {
    let mut harness = harness();
    harness.set_size(vec2(1280.0, 860.0)).run();
    harness.get_by_label("Outline shape").click();
    harness.run();
    let width = crate::editor::minimum_width(560.0) + 16.0;
    harness.set_size(vec2(width, 500.0)).run();

    let copy = harness.get_by_label("Copy").rect();
    let well = harness.get_by_label("Color picker").rect();
    assert!(well.top() >= copy.bottom());
    #[cfg(target_os = "macos")]
    assert_eyedropper_beside_swatch(&harness);
    let color = crate::editor::canvas::color32(harness.state().style.color);
    assert!(harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, Shape::Rect(shape)
            if shape.fill == color && well.contains_rect(shape.rect)
                && clipped.clip_rect.contains_rect(shape.rect))
    }));
}

#[cfg(target_os = "macos")]
fn assert_eyedropper_beside_swatch(harness: &egui_kittest::Harness<'_, crate::editor::Editor>) {
    let well = harness
        .get_by_role_and_label(Role::Button, "Color picker")
        .rect();
    let eyedropper = harness.get_by_role_and_label(Role::Button, "Eyedropper");
    let eyedropper = eyedropper.rect();
    assert_key_hint(harness, eyedropper, "E");
    assert_eq!(eyedropper.size(), well.size());
    assert_eq!(eyedropper.center().y, well.center().y);
    assert!((0.0..=4.0).contains(&(eyedropper.left() - well.right())));
    assert!(harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, Shape::Text(glyph)
            if glyph.galley.text() == egui_phosphor::regular::EYEDROPPER
                && eyedropper.contains_rect(glyph.visual_bounding_rect())
                && clipped.clip_rect.contains_rect(glyph.visual_bounding_rect()))
    }));
}
