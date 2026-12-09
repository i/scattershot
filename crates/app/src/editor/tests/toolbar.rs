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
