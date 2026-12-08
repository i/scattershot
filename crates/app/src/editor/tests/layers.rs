use egui::{Event, Key, Modifiers, PointerButton};
use egui_kittest::{Harness, kittest::Queryable as _};
use scattershot_core::{Layer, LayerId, LayerKind, Point, Rect};

use super::{Editor, Selection, click, drag, harness_with_layers, screen, type_text};

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect::from_corners(Point::new(left, top), Point::new(right, bottom))
}

fn region() -> Layer {
    Layer {
        id: LayerId(0),
        source: rect(40.0, 30.0, 120.0, 90.0),
        kind: LayerKind::Region,
        parent: None,
    }
}

fn child(kind: LayerKind) -> Layer {
    Layer {
        id: LayerId(1),
        source: rect(60.0, 50.0, 95.0, 70.0),
        kind,
        parent: Some(LayerId(0)),
    }
}

fn harness(layers: Vec<Layer>) -> Harness<'static, Editor> {
    let mut harness = harness_with_layers(layers);
    harness.key_press(Key::L);
    harness.run();
    harness
}

fn drag_pixels(harness: &mut Harness<'_, Editor>, from: (f32, f32), to: (f32, f32)) {
    let (start, end) = (screen(harness, from.0, from.1), screen(harness, to.0, to.1));
    drag(harness, start, end);
}

fn alt_click(harness: &mut Harness<'_, Editor>, x: f32, y: f32) {
    let pos = screen(harness, x, y);
    harness.hover_at(pos);
    for pressed in [true, false] {
        harness.event_modifiers(
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::ALT,
            },
            Modifiers::ALT,
        );
        harness.run();
    }
}

#[test]
fn dragging_a_layer_moves_its_pixels() {
    let mut harness = harness(vec![region()]);
    drag_pixels(&mut harness, (80.0, 60.0), (140.0, 80.0));

    let edit = harness.state().document.edit(LayerId(0)).unwrap();
    assert_eq!(edit.target, rect(100.0, 50.0, 180.0, 110.0));
}

#[test]
fn swapping_layers_keeps_both_contents_visible_in_the_preview() {
    let first = region();
    let second = Layer {
        id: LayerId(1),
        source: first.source.translate(160.0, 0.0),
        ..first.clone()
    };
    let (first_source, second_source) = (first.source, second.source);
    let mut harness = harness(vec![first, second]);

    drag_pixels(&mut harness, (80.0, 60.0), (80.0, 140.0));
    let first_pixels = preview_texture_at(&harness, 80.0, 140.0);
    drag_pixels(&mut harness, (240.0, 60.0), (80.0, 60.0));
    let second_pixels = preview_texture_at(&harness, 80.0, 60.0);
    drag_pixels(&mut harness, (80.0, 140.0), (240.0, 60.0));

    let document = &harness.state().document;
    assert_eq!(document.edit(LayerId(0)).unwrap().target, second_source);
    assert_eq!(document.edit(LayerId(1)).unwrap().target, first_source);
    assert_eq!(preview_texture_at(&harness, 80.0, 60.0), second_pixels);
    assert_eq!(preview_texture_at(&harness, 240.0, 60.0), first_pixels);
}

fn preview_texture_at(harness: &Harness<'_, Editor>, x: f32, y: f32) -> egui::TextureId {
    let point = screen(harness, x, y);
    harness
        .output()
        .shapes
        .iter()
        .rev()
        .find_map(|clipped| {
            let egui::Shape::Mesh(mesh) = &clipped.shape else {
                return None;
            };
            (clipped.clip_rect.contains(point) && mesh.calc_bounds().contains(point))
                .then_some(mesh.texture_id)
        })
        .expect("the screenshot preview paints an image here")
}

#[test]
fn dragging_a_layer_corner_resizes_around_the_opposite_corner() {
    let mut harness = harness(vec![region()]);
    click(&mut harness, 80.0, 60.0);
    drag_pixels(&mut harness, (120.0, 90.0), (170.0, 140.0));

    let edit = harness.state().document.edit(LayerId(0)).unwrap();
    assert_eq!(edit.target, rect(40.0, 30.0, 170.0, 140.0));
}

#[test]
fn delete_removes_the_selected_layer() {
    let mut harness = harness(vec![region()]);
    click(&mut harness, 80.0, 60.0);
    harness.key_press(Key::Delete);
    harness.run();

    assert!(harness.state().document.edit(LayerId(0)).unwrap().removed);
}

#[test]
fn double_click_retypes_a_text_layer_with_its_current_text() {
    let mut layer = region();
    layer.kind = LayerKind::Text {
        text: "Original".into(),
    };
    let mut harness = harness(vec![layer]);
    click(&mut harness, 80.0, 60.0);
    click(&mut harness, 80.0, 60.0);
    assert_eq!(
        harness.state().text_entry.as_ref().unwrap().buffer,
        "Original"
    );

    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    type_text(&mut harness, "Replacement");
    harness.key_press(Key::Enter);
    harness.run();

    let edit = harness.state().document.edit(LayerId(0)).unwrap();
    assert_eq!(edit.text.as_deref(), Some("Replacement"));
    assert!(harness.state().text_entry.is_none());

    harness.run_steps(20);
    click(&mut harness, 80.0, 60.0);
    click(&mut harness, 80.0, 60.0);
    assert_eq!(
        harness.state().text_entry.as_ref().unwrap().buffer,
        "Replacement"
    );
}

#[test]
fn alt_click_walks_outward_from_the_smallest_layer() {
    let mut grandchild = child(LayerKind::Region);
    grandchild.id = LayerId(2);
    grandchild.parent = Some(LayerId(1));
    grandchild.source = rect(65.0, 52.0, 90.0, 68.0);
    let mut harness = harness(vec![region(), child(LayerKind::Region), grandchild]);
    click(&mut harness, 80.0, 60.0);
    assert_eq!(
        harness.state().selection,
        Some(Selection::Layer(LayerId(2)))
    );

    alt_click(&mut harness, 80.0, 60.0);
    assert_eq!(
        harness.state().selection,
        Some(Selection::Layer(LayerId(1)))
    );
    alt_click(&mut harness, 80.0, 60.0);
    assert_eq!(
        harness.state().selection,
        Some(Selection::Layer(LayerId(0)))
    );
}

#[test]
fn alt_click_on_an_unrelated_layer_selects_the_parent_under_the_pointer() {
    let mut other_parent = region();
    other_parent.id = LayerId(2);
    other_parent.source = other_parent.source.translate(180.0, 0.0);
    let mut other_child = child(LayerKind::Region);
    other_child.id = LayerId(3);
    other_child.parent = Some(other_parent.id);
    other_child.source = other_child.source.translate(180.0, 0.0);
    let mut harness = harness(vec![
        region(),
        child(LayerKind::Region),
        other_parent,
        other_child,
    ]);
    click(&mut harness, 80.0, 60.0);

    alt_click(&mut harness, 260.0, 60.0);

    assert_eq!(
        harness.state().selection,
        Some(Selection::Layer(LayerId(2)))
    );
}

#[test]
fn a_child_of_an_edited_layer_cannot_be_changed() {
    let child = child(LayerKind::Text {
        text: "Locked".into(),
    });
    let mut harness = harness(vec![region(), child]);
    drag_pixels(&mut harness, (50.0, 60.0), (150.0, 60.0));
    let before = harness.state().document.snapshot();

    click(&mut harness, 175.0, 60.0);
    click(&mut harness, 175.0, 60.0);
    assert_eq!(
        harness.state().selection,
        Some(Selection::Layer(LayerId(1)))
    );
    assert!(harness.state().text_entry.is_none());
    harness.get_by_label("This layer cannot be edited: an edited layer contains it.");

    drag_pixels(&mut harness, (175.0, 60.0), (200.0, 80.0));
    harness.key_press(Key::Delete);
    harness.run();
    assert!(harness.state().document.is_at(&before));
}

#[test]
fn a_parent_of_an_edited_layer_cannot_be_changed() {
    let mut harness = harness(vec![region(), child(LayerKind::Region)]);
    drag_pixels(&mut harness, (75.0, 60.0), (85.0, 60.0));
    let before = harness.state().document.snapshot();

    alt_click(&mut harness, 85.0, 60.0);
    harness.key_press(Key::Backspace);
    harness.run();
    harness.get_by_label("This layer cannot be edited: an edited layer sits inside it.");
    assert!(harness.state().document.is_at(&before));
}

#[test]
fn undo_restores_the_layer_before_the_drag() {
    let mut harness = harness(vec![region()]);
    drag_pixels(&mut harness, (80.0, 60.0), (140.0, 80.0));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();

    assert!(harness.state().document.edit(LayerId(0)).is_none());
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert_eq!(
        harness.state().document.edit(LayerId(0)).unwrap().target,
        rect(100.0, 50.0, 180.0, 110.0)
    );
}

#[test]
fn dragging_a_layer_past_the_image_edges_keeps_its_size_inside() {
    let mut harness = harness(vec![region()]);
    drag_pixels(&mut harness, (80.0, 60.0), (450.0, -50.0));

    let edit = harness.state().document.edit(LayerId(0)).unwrap();
    assert_eq!(edit.target, rect(320.0, 0.0, 400.0, 60.0));
}

#[test]
fn resizing_a_layer_past_the_image_edges_clamps_the_dragged_corner() {
    let mut harness = harness(vec![region()]);
    click(&mut harness, 80.0, 60.0);
    drag_pixels(&mut harness, (120.0, 90.0), (450.0, 250.0));

    let edit = harness.state().document.edit(LayerId(0)).unwrap();
    assert_eq!(edit.target, rect(40.0, 30.0, 400.0, 200.0));
}

#[test]
fn dragging_an_edited_layer_through_its_source_keeps_following_the_pointer() {
    let mut harness = harness(vec![region()]);
    drag_pixels(&mut harness, (80.0, 60.0), (140.0, 60.0));
    let moved = screen(&harness, 140.0, 60.0);
    let original = screen(&harness, 80.0, 60.0);
    harness.hover_at(moved);
    harness.drag_at(moved);
    harness.run();
    harness.hover_at(original);
    harness.run();
    assert!(harness.state().document.edit(LayerId(0)).is_none());

    harness.hover_at(moved);
    harness.run();
    harness.drop_at(moved);
    harness.run();
    assert_eq!(
        harness.state().document.edit(LayerId(0)).unwrap().target,
        rect(100.0, 30.0, 180.0, 90.0)
    );
}
