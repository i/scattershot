use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, StrokeKind};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use scattershot_core::{Layer, LayerId, LayerKind, Point, Rect};

use super::super::canvas::SELECTION_COLOR;
use super::super::tool::Tool;
use super::{
    Editor, Selection, click, command_drag, drag, harness_with_layers as harness,
    harness_with_screenshot, harness_with_settings, modifier_drag, screen, type_text,
};
use crate::config::{CopyModifier, EditorSettings};
use crate::screenshot::Screenshot;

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

fn drag_pixels(harness: &mut Harness<'_, Editor>, from: (f32, f32), to: (f32, f32)) {
    let (start, end) = (screen(harness, from.0, from.1), screen(harness, to.0, to.1));
    drag(harness, start, end);
}

fn modified_click(harness: &mut Harness<'_, Editor>, x: f32, y: f32, modifiers: Modifiers) {
    let pos = screen(harness, x, y);
    harness.hover_at(pos);
    for pressed in [true, false] {
        pointer_button(harness, pos, pressed, modifiers);
    }
}

fn pointer_button(
    harness: &mut Harness<'_, Editor>,
    pos: egui::Pos2,
    pressed: bool,
    modifiers: Modifiers,
) {
    harness.event_modifiers(
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        },
        modifiers,
    );
    harness.run();
}

fn double_click(harness: &mut Harness<'_, Editor>, x: f32, y: f32) {
    harness.run_steps(20);
    click(harness, x, y);
    click(harness, x, y);
}

fn nested_layers() -> Vec<Layer> {
    let grandchild = Layer {
        id: LayerId(2),
        parent: Some(LayerId(1)),
        source: rect(65.0, 52.0, 90.0, 68.0),
        kind: LayerKind::Region,
    };
    vec![region(), child(LayerKind::Region), grandchild]
}

fn sibling_layers() -> Vec<Layer> {
    let first = region();
    let second = Layer {
        id: LayerId(1),
        source: first.source.translate(160.0, 0.0),
        ..first.clone()
    };
    vec![first, second]
}

fn select_siblings(harness: &mut Harness<'_, Editor>) {
    click(harness, 80.0, 60.0);
    modified_click(harness, 240.0, 60.0, Modifiers::SHIFT);
}

fn command_key(harness: &mut Harness<'_, Editor>, key: Key) {
    harness.key_press_modifiers(Modifiers::COMMAND, key);
    harness.run();
}

fn paste_at(harness: &mut Harness<'_, Editor>, x: f32, y: f32) {
    harness.hover_at(screen(harness, x, y));
    command_key(harness, Key::V);
}

#[test]
fn select_picks_a_mark_above_a_layer_and_the_layer_where_it_is_uncovered() {
    let mut harness = harness(vec![region()]);
    harness.key_press(Key::F);
    harness.run();
    drag_pixels(&mut harness, (55.0, 45.0), (95.0, 75.0));
    let mark = harness.state().document.annotations()[0].id;
    harness.key_press(Key::V);
    harness.run();

    click(&mut harness, 110.0, 80.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(0)));

    click(&mut harness, 75.0, 60.0);
    assert!(matches!(
        harness.state().selection,
        Some(Selection::Mark(id)) if id == mark
    ));
}

#[test]
fn dragging_over_a_rectangle_raises_the_layer_until_the_rectangle_is_dragged() {
    let green = [70, 180, 100, 255];
    let mut pixels = vec![[255; 4]; 400 * 200];
    for row in pixels.as_chunks_mut::<400>().0.iter_mut().skip(30).take(60) {
        row[40..120].fill(green);
    }
    let screenshot = Screenshot {
        name: "a green button".into(),
        width: 400,
        height: 200,
        rgba: pixels.into_flattened(),
    };
    let mut harness = harness_with_screenshot(
        screenshot,
        vec![region()],
        None,
        EditorSettings::for_test(std::env::temp_dir()),
    );
    harness.key_press(Key::G);
    harness.key_press(Key::F);
    harness.run();
    drag_pixels(&mut harness, (140.0, 35.0), (245.0, 90.0));
    let mark = harness.state().document.annotations()[0].id;
    harness.key_press(Key::V);
    harness.run();

    let start = screen(&harness, 80.0, 60.0);
    let end = screen(&harness, 175.0, 60.0);
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
    harness.hover_at(end);
    harness.run();
    assert!(layer_covers_rectangle_at_overlap(&harness));
    harness.drop_at(end);
    harness.run();
    assert!(layer_covers_rectangle_at_overlap(&harness));
    assert_eq!(exported_overlap(&harness), green);

    click(&mut harness, 230.0, 60.0);
    assert_eq!(harness.state().selection, Some(Selection::Mark(mark)));
    assert!(layer_covers_rectangle_at_overlap(&harness));
    click(&mut harness, 175.0, 60.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(0)));

    drag_pixels(&mut harness, (230.0, 60.0), (240.0, 70.0));
    assert!(!layer_covers_rectangle_at_overlap(&harness));
    assert_eq!(exported_overlap(&harness), [255, 59, 48, 255]);
    command_key(&mut harness, Key::Z);
    assert!(layer_covers_rectangle_at_overlap(&harness));
    assert_eq!(exported_overlap(&harness), green);
    command_key(&mut harness, Key::Z);
    assert!(harness.state().document.edit(LayerId(0)).is_none());
    assert!(!layer_covers_rectangle_at_overlap(&harness));
}

#[test]
fn picking_overlapping_moved_layers_follows_the_last_drag_until_undo() {
    let mut harness = harness(sibling_layers());
    harness.key_press(Key::G);
    harness.run();
    drag_pixels(&mut harness, (240.0, 60.0), (180.0, 60.0));
    drag_pixels(&mut harness, (80.0, 60.0), (165.0, 60.0));

    click(&mut harness, 300.0, 150.0);
    click(&mut harness, 190.0, 60.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(0)));

    command_key(&mut harness, Key::Z);
    click(&mut harness, 190.0, 60.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(1)));
}

fn layer_covers_rectangle_at_overlap(harness: &Harness<'_, Editor>) -> bool {
    let point = screen(harness, 175.0, 60.0);
    harness
        .output()
        .shapes
        .iter()
        .rev()
        .filter(|clipped| clipped.clip_rect.contains(point))
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) if mesh.calc_bounds().contains(point) => Some(true),
            egui::Shape::Rect(rect)
                if rect.fill == egui::Color32::from_rgb(255, 59, 48)
                    && rect.rect.contains(point) =>
            {
                Some(false)
            }
            _ => None,
        })
        .expect("the layer or the rectangle is visible at the overlap")
}

fn exported_overlap(harness: &Harness<'_, Editor>) -> [u8; 4] {
    let editor = harness.state();
    let screenshot = &editor.screenshot;
    let export = scattershot_render::output(&editor.document, &screenshot.rgba);
    let pixel = export
        .pixel(175, export.height() - screenshot.height + 60)
        .unwrap();
    [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
}

fn marquee_layers() -> Vec<Layer> {
    vec![
        Layer {
            source: rect(20.0, 20.0, 200.0, 160.0),
            ..region()
        },
        child(LayerKind::Region),
        Layer {
            id: LayerId(2),
            source: rect(110.0, 50.0, 142.0, 70.0),
            ..child(LayerKind::Region)
        },
        Layer {
            id: LayerId(3),
            source: rect(240.0, 50.0, 275.0, 70.0),
            ..region()
        },
    ]
}

#[test]
fn dragging_from_inside_an_unselected_container_marquees_its_children_without_moving_them() {
    let mut harness = harness(marquee_layers());
    let before = harness.state().document.snapshot();
    drag_pixels(&mut harness, (40.0, 40.0), (160.0, 85.0));

    assert_eq!(harness.state().selected_layers(), &[LayerId(1), LayerId(2)]);
    assert!(harness.state().document.is_at(&before));
    assert!(!harness.state().history.can_undo());
}

#[test]
fn marquee_selects_a_layer_it_only_partly_covers() {
    let mut harness = harness(marquee_layers());
    drag_pixels(&mut harness, (40.0, 40.0), (120.0, 85.0));

    assert_eq!(harness.state().selected_layers(), &[LayerId(1), LayerId(2)]);
}

#[test]
fn marquee_started_outside_a_container_selects_the_container_it_crosses() {
    let mut harness = harness(marquee_layers());
    drag_pixels(&mut harness, (230.0, 10.0), (150.0, 100.0));

    assert_eq!(harness.state().selected_layers(), &[LayerId(0)]);
}

#[test]
fn a_box_shows_what_it_selects_before_it_is_released() {
    let mut harness = harness(marquee_layers());
    let start = screen(&harness, 40.0, 40.0);
    let end = screen(&harness, 120.0, 85.0);
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
    harness.hover_at(end);
    harness.run();

    assert_eq!(
        harness.state().marquee_preview(false),
        Some(vec![LayerId(1), LayerId(2)])
    );
    assert!(harness.state().selection.is_none());

    harness.drop_at(end);
    harness.run();
    assert_eq!(harness.state().marquee_preview(false), None);
    assert_eq!(harness.state().selected_layers(), &[LayerId(1), LayerId(2)]);
}

#[test]
fn shift_marquee_adds_layers_to_the_current_selection() {
    let mut harness = harness(marquee_layers());
    click(&mut harness, 255.0, 60.0);
    let start = screen(&harness, 40.0, 40.0);
    let end = screen(&harness, 160.0, 85.0);
    harness.hover_at(start);
    pointer_button(&mut harness, start, true, Modifiers::SHIFT);
    harness.event_modifiers(Event::PointerMoved(end), Modifiers::SHIFT);
    harness.run();
    pointer_button(&mut harness, end, false, Modifiers::SHIFT);

    assert_eq!(
        harness.state().selected_layers(),
        &[LayerId(3), LayerId(1), LayerId(2)]
    );
}

#[test]
fn dragging_on_a_selected_container_moves_it_even_from_over_a_child() {
    let mut harness = harness(marquee_layers());
    click(&mut harness, 40.0, 40.0);
    drag_pixels(&mut harness, (75.0, 60.0), (95.0, 80.0));

    let edit = harness.state().document.edit(LayerId(0)).unwrap();
    assert_eq!(edit.target, rect(40.0, 40.0, 220.0, 180.0));
}

#[test]
fn marquee_keeps_the_outermost_layer_even_when_detection_did_not_link_its_child() {
    let inner = region();
    let outer = Layer {
        id: LayerId(1),
        source: rect(35.0, 25.0, 130.0, 95.0),
        ..region()
    };
    let mut harness = harness(vec![inner, outer]);
    drag_pixels(&mut harness, (30.0, 20.0), (140.0, 100.0));

    assert_eq!(harness.state().selected_layer(), Some(LayerId(1)));
}

#[test]
fn empty_marquee_clears_the_selection_only_without_shift() {
    let mut harness = harness(marquee_layers());
    click(&mut harness, 255.0, 60.0);
    let start = screen(&harness, 40.0, 100.0);
    let end = screen(&harness, 100.0, 135.0);
    harness.hover_at(start);
    pointer_button(&mut harness, start, true, Modifiers::SHIFT);
    harness.event_modifiers(Event::PointerMoved(end), Modifiers::SHIFT);
    harness.run();
    pointer_button(&mut harness, end, false, Modifiers::SHIFT);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(3)));

    drag(&mut harness, start, end);
    assert!(harness.state().selection.is_none());
}

#[test]
fn pasting_selected_layers_centers_the_group_and_is_one_undo_step() {
    let mut harness = harness(sibling_layers());
    select_siblings(&mut harness);
    assert_eq!(harness.state().selected_layers(), [LayerId(0), LayerId(1)]);
    harness.event(Event::Copy);
    harness.run();
    assert_eq!(harness.state().status, "Copied 2 layers. ⌘V pastes them.");

    paste_at(&mut harness, 240.0, 115.0);
    let editor = harness.state();
    let [first, second] = editor.document.copies() else {
        panic!("both selected layers should be pasted");
    };
    let pasted = [first.id, second.id];
    assert_eq!(editor.selected_layers(), pasted);
    assert_eq!(
        editor.document.edit(first.id).unwrap().target,
        rect(120.0, 85.0, 200.0, 145.0)
    );
    assert_eq!(
        editor.document.edit(second.id).unwrap().target,
        rect(280.0, 85.0, 360.0, 145.0)
    );

    command_key(&mut harness, Key::Z);
    assert!(harness.state().document.copies().is_empty());
    assert!(harness.state().selected_layers().is_empty());

    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert!(
        pasted
            .iter()
            .all(|&id| harness.state().document.layer(id).is_some())
    );
}

#[test]
fn pasting_without_a_pointer_offsets_from_the_last_paste_until_the_image_edge() {
    let mut layer = region();
    layer.source = rect(300.0, 100.0, 375.0, 175.0);
    let mut harness = harness(vec![layer]);
    click(&mut harness, 330.0, 130.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(0)));
    command_key(&mut harness, Key::C);
    harness.key_press(Key::A);
    harness.run();
    harness.event(Event::PointerGone);
    harness.run();

    command_key(&mut harness, Key::V);
    assert_eq!(harness.state().tool, Tool::Select);
    harness.event(Event::Paste("System clipboard contents".into()));
    harness.run();

    let doc = &harness.state().document;
    let [first, second] = doc.copies() else {
        panic!("each paste should create a copy");
    };
    assert_eq!(
        doc.edit(first.id).unwrap().target,
        rect(316.0, 116.0, 391.0, 191.0)
    );
    assert_eq!(
        doc.edit(second.id).unwrap().target,
        rect(325.0, 125.0, 400.0, 200.0)
    );
}

#[test]
fn dragging_a_pasted_copy_moves_it_without_editing_the_original() {
    let mut harness = harness(vec![region()]);
    // Snapping is not under test here.
    harness.key_press(Key::G);
    harness.run();
    let copy = harness
        .state_mut()
        .document
        .paste(LayerId(0), rect(140.0, 60.0, 220.0, 120.0));

    drag_pixels(&mut harness, (180.0, 90.0), (209.0, 112.0));

    let doc = &harness.state().document;
    assert_eq!(
        doc.edit(copy).unwrap().target,
        rect(169.0, 82.0, 249.0, 142.0)
    );
    assert!(doc.edit(LayerId(0)).is_none());
}

#[test]
fn delete_removes_a_copy_outright_in_a_mixed_selection() {
    let mut harness = harness(vec![region()]);
    let copy = harness
        .state_mut()
        .document
        .paste(LayerId(0), rect(180.0, 30.0, 260.0, 90.0));
    click(&mut harness, 220.0, 60.0);
    modified_click(&mut harness, 80.0, 60.0, Modifiers::SHIFT);

    harness.key_press(Key::Delete);
    harness.run();

    let doc = &harness.state().document;
    assert!(doc.layer(copy).is_none());
    assert!(doc.edit(LayerId(0)).unwrap().removed);

    command_key(&mut harness, Key::Z);
    let doc = &harness.state().document;
    assert!(doc.layer(copy).is_some());
    assert!(doc.edit(LayerId(0)).is_none());
}

#[test]
fn retyping_a_text_copy_changes_only_the_copy_and_pastes_text_into_the_entry() {
    let mut layer = region();
    layer.kind = LayerKind::Text {
        text: "Original".into(),
        words: Vec::new(),
    };
    let mut harness = harness(vec![layer]);
    click(&mut harness, 80.0, 60.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(0)));
    command_key(&mut harness, Key::C);
    paste_at(&mut harness, 260.0, 130.0);
    let copy = harness.state().selected_layer().unwrap();

    double_click(&mut harness, 260.0, 130.0);
    harness.event(Event::Paste("Pasted".into()));
    harness.run();
    // While typing, Cmd+V is the text field's paste, not a layer paste.
    assert!(
        harness
            .state()
            .text_entry
            .as_ref()
            .unwrap()
            .buffer
            .contains("Pasted")
    );
    assert_eq!(harness.state().document.copies().len(), 1);

    command_key(&mut harness, Key::A);
    type_text(&mut harness, "Replacement");
    harness.key_press(Key::Enter);
    harness.run();
    let doc = &harness.state().document;
    assert_eq!(doc.edit(copy).unwrap().text.as_deref(), Some("Replacement"));
    assert!(doc.edit(LayerId(0)).is_none());
}

#[test]
fn shift_click_adds_and_toggles_sibling_layers() {
    let mut harness = harness(sibling_layers());
    select_siblings(&mut harness);
    assert_eq!(harness.state().selected_layers(), &[LayerId(0), LayerId(1)]);

    modified_click(&mut harness, 80.0, 60.0, Modifiers::SHIFT);
    assert_eq!(harness.state().selected_layers(), &[LayerId(1)]);
}

#[test]
fn dragging_one_selected_layer_moves_both_and_undo_restores_both() {
    let mut harness = harness(sibling_layers());
    select_siblings(&mut harness);
    drag_pixels(&mut harness, (80.0, 60.0), (350.0, 80.0));

    let document = &harness.state().document;
    assert_eq!(
        document.edit(LayerId(0)).unwrap().target,
        rect(160.0, 50.0, 240.0, 110.0)
    );
    assert_eq!(
        document.edit(LayerId(1)).unwrap().target,
        rect(320.0, 50.0, 400.0, 110.0)
    );
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    let document = &harness.state().document;
    assert!(document.edit(LayerId(0)).is_none());
    assert!(document.edit(LayerId(1)).is_none());
}

#[test]
fn shift_drag_adds_a_sibling_and_moves_both() {
    let mut harness = harness(sibling_layers());
    click(&mut harness, 80.0, 60.0);
    let start = screen(&harness, 240.0, 60.0);
    let end = screen(&harness, 260.0, 80.0);
    harness.hover_at(start);
    pointer_button(&mut harness, start, true, Modifiers::SHIFT);
    harness.event_modifiers(Event::PointerMoved(end), Modifiers::SHIFT);
    harness.run();
    pointer_button(&mut harness, end, false, Modifiers::SHIFT);

    let document = &harness.state().document;
    assert_eq!(
        document.edit(LayerId(0)).unwrap().target,
        rect(60.0, 50.0, 140.0, 110.0)
    );
    assert_eq!(
        document.edit(LayerId(1)).unwrap().target,
        rect(220.0, 50.0, 300.0, 110.0)
    );
}

#[test]
fn delete_removes_both_selected_layers_as_one_undo_step() {
    let mut harness = harness(sibling_layers());
    select_siblings(&mut harness);
    harness.key_press(Key::Delete);
    harness.run();
    assert!(harness.state().document.edit(LayerId(0)).unwrap().removed);
    assert!(harness.state().document.edit(LayerId(1)).unwrap().removed);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    let document = &harness.state().document;
    assert!(document.edit(LayerId(0)).is_none());
    assert!(document.edit(LayerId(1)).is_none());
}

#[test]
fn shift_click_refuses_a_layer_overlapping_a_selected_one() {
    let mut harness = harness(vec![region(), child(LayerKind::Region)]);
    click(&mut harness, 50.0, 60.0);
    modified_click(&mut harness, 80.0, 60.0, Modifiers::SHIFT);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(0)));
    harness.get_by_label(
        "Cannot select layers that overlap: moving both would move some pixels twice.",
    );
}

#[test]
fn dragging_a_leaf_layer_moves_its_pixels() {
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
fn double_clicking_a_text_layer_retypes_it_with_its_current_text() {
    let mut layer = region();
    layer.kind = LayerKind::Text {
        text: "Original".into(),
        words: Vec::new(),
    };
    let mut harness = harness(vec![layer]);
    double_click(&mut harness, 80.0, 60.0);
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
    double_click(&mut harness, 80.0, 60.0);
    assert_eq!(
        harness.state().text_entry.as_ref().unwrap().buffer,
        "Replacement"
    );
}

#[test]
fn double_click_climbs_two_parents_and_stays_at_the_top() {
    let mut harness = harness(nested_layers());
    click(&mut harness, 80.0, 60.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(2)));

    for id in [LayerId(1), LayerId(0), LayerId(0)] {
        double_click(&mut harness, 80.0, 60.0);
        assert_eq!(harness.state().selected_layer(), Some(id));
    }
}

#[test]
fn a_single_click_inside_the_widened_selection_keeps_it() {
    let mut harness = harness(nested_layers());
    click(&mut harness, 50.0, 60.0);
    click(&mut harness, 80.0, 60.0);

    assert_eq!(harness.state().selected_layer(), Some(LayerId(0)));
}

#[test]
fn command_click_selects_the_smallest_layer_in_a_widened_selection() {
    let mut harness = harness(nested_layers());
    double_click(&mut harness, 80.0, 60.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(1)));
    modified_click(&mut harness, 80.0, 60.0, Modifiers::COMMAND);

    assert_eq!(harness.state().selected_layer(), Some(LayerId(2)));
}

#[test]
fn a_child_of_a_moved_layer_can_be_retyped_and_moved_where_it_now_is() {
    let child = child(LayerKind::Text {
        text: "Label".into(),
        words: Vec::new(),
    });
    let mut harness = harness(vec![region(), child]);
    // Snapping is not under test here.
    harness.key_press(Key::G);
    harness.run();
    click(&mut harness, 50.0, 60.0);
    drag_pixels(&mut harness, (50.0, 60.0), (150.0, 60.0));

    modified_click(&mut harness, 175.0, 60.0, Modifiers::COMMAND);
    double_click(&mut harness, 175.0, 60.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(1)));
    type_text(&mut harness, "New");
    harness.key_press(Key::Enter);
    harness.run();
    let edit = harness.state().document.edit(LayerId(1)).cloned().unwrap();
    assert_eq!(edit.text.as_deref(), Some("New"));
    assert_eq!(edit.target.min(), Point::new(160.0, 50.0));

    drag_pixels(&mut harness, (175.0, 60.0), (175.0, 75.0));
    let target = harness.state().document.edit(LayerId(1)).unwrap().target;
    assert_eq!(target.min(), Point::new(160.0, 65.0));
}

#[test]
fn moving_a_parent_carries_a_child_edited_before() {
    let mut harness = harness(vec![region(), child(LayerKind::Region)]);
    // Snapping is not under test here.
    harness.key_press(Key::G);
    harness.run();
    drag_pixels(&mut harness, (75.0, 60.0), (85.0, 60.0));

    click(&mut harness, 50.0, 40.0);
    drag_pixels(&mut harness, (50.0, 40.0), (50.0, 140.0));
    let document = &harness.state().document;
    assert_eq!(
        document.edit(LayerId(0)).unwrap().target,
        rect(40.0, 130.0, 120.0, 190.0)
    );
    assert_eq!(
        document.edit(LayerId(1)).unwrap().target,
        rect(70.0, 150.0, 105.0, 170.0)
    );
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
fn shift_during_a_corner_drag_keeps_the_ratio_even_at_the_image_edge() {
    let mut harness = harness(vec![region()]);
    click(&mut harness, 80.0, 60.0);
    let start = screen(&harness, 120.0, 90.0);
    let end = screen(&harness, 180.0, 150.0);
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
    harness.hover_at(end);

    for (modifiers, expected) in [
        (Modifiers::NONE, rect(40.0, 30.0, 180.0, 150.0)),
        (Modifiers::SHIFT, rect(40.0, 30.0, 200.0, 150.0)),
        (Modifiers::NONE, rect(40.0, 30.0, 180.0, 150.0)),
    ] {
        harness.event(Event::ModifiersChanged(modifiers));
        harness.run();
        assert_eq!(
            harness.state().document.edit(LayerId(0)).unwrap().target,
            expected
        );
    }

    let edge = screen(&harness, 350.0, 210.0);
    harness.hover_at(edge);
    harness.run();
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.drop_at(edge);
    harness.run();
    let target = harness.state().document.edit(LayerId(0)).unwrap().target;
    assert_eq!(target.min(), Point::new(40.0, 30.0));
    assert_eq!(target.max().y, 200.0);
    assert!((target.width() / target.height() - 4.0 / 3.0).abs() < 0.0001);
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

/// Detection can leave a layer inside a card without making it the card's
/// child, or let one cross the card's edge. Moving the card carries their
/// pixels either way, so nothing may stay grabbable where they were.
#[test]
fn layers_overlapping_a_moved_layer_do_not_stay_behind() {
    let card = region();
    let inside = Layer {
        id: LayerId(1),
        source: rect(60.0, 50.0, 95.0, 70.0),
        kind: LayerKind::Region,
        parent: None,
    };
    let crossing = Layer {
        id: LayerId(2),
        source: rect(100.0, 40.0, 160.0, 80.0),
        kind: LayerKind::Region,
        parent: None,
    };
    let mut harness = harness(vec![card, inside, crossing]);
    // Snapping is not under test here.
    harness.key_press(Key::G);
    harness.run();
    drag_pixels(&mut harness, (50.0, 85.0), (50.0, 185.0));
    assert_eq!(
        harness.state().document.edit(LayerId(0)).unwrap().target,
        rect(40.0, 130.0, 120.0, 190.0)
    );
    let before = harness.state().document.snapshot();

    for (x, y) in [(80.0, 60.0), (140.0, 60.0)] {
        drag_pixels(&mut harness, (x, y), (x + 30.0, y + 20.0));
        assert!(
            harness.state().document.is_at(&before),
            "dragged at ({x}, {y})"
        );
    }

    modified_click(&mut harness, 80.0, 160.0, Modifiers::COMMAND);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(1)));
}

fn text_layer(text: &str) -> Layer {
    let mut layer = region();
    layer.kind = LayerKind::Text {
        text: text.into(),
        words: Vec::new(),
    };
    layer
}

#[test]
fn the_retype_field_sits_on_the_text_it_replaces() {
    let mut harness = harness(vec![text_layer("Original")]);
    double_click(&mut harness, 80.0, 60.0);

    let field = harness
        .get_by(|node| matches!(node.role(), Role::TextInput | Role::MultilineTextInput))
        .rect();
    let layer_top_left = screen(&harness, 40.0, 30.0);
    let layer_bottom = screen(&harness, 40.0, 90.0).y;
    let layer_right = screen(&harness, 120.0, 30.0).x;
    assert!(
        (field.left() - layer_top_left.x).abs() < 1.0,
        "{field:?} starts at the layer's left edge {layer_top_left:?}"
    );
    assert!(
        field.top() >= layer_top_left.y && field.bottom() <= layer_bottom + 1.0,
        "{field:?} stays within the layer's rows {layer_top_left:?}..{layer_bottom}"
    );
    // The original glyphs are still showing, so the selection spans them.
    assert!(
        (field.right() - layer_right).abs() < 3.0,
        "{field:?} ends at the layer's right edge {layer_right}"
    );
}

#[test]
fn retyping_a_text_layer_shows_the_new_text_while_typing() {
    let mut harness = harness(vec![text_layer("Original")]);
    double_click(&mut harness, 80.0, 60.0);
    command_key(&mut harness, Key::A);
    type_text(&mut harness, "Replacement");

    assert!(harness.state().text_entry.is_some());
    let edit = harness.state().document.edit(LayerId(0)).unwrap();
    assert_eq!(edit.text.as_deref(), Some("Replacement"));
}

#[test]
fn typing_right_after_opening_a_text_layer_replaces_all_of_it() {
    let mut harness = harness(vec![text_layer("Original")]);
    double_click(&mut harness, 80.0, 60.0);
    type_text(&mut harness, "New");
    harness.key_press(Key::Enter);
    harness.run();

    let edit = harness.state().document.edit(LayerId(0)).unwrap();
    assert_eq!(edit.text.as_deref(), Some("New"));
}

#[test]
fn one_click_on_another_layer_finishes_retyping_and_selects_it() {
    let mut layers = sibling_layers();
    layers[0].kind = text_layer("Original").kind;
    let mut harness = harness(layers);
    double_click(&mut harness, 80.0, 60.0);
    type_text(&mut harness, "New");

    click(&mut harness, 240.0, 60.0);

    assert!(harness.state().text_entry.is_none());
    let edit = harness.state().document.edit(LayerId(0)).cloned();
    assert_eq!(edit.and_then(|edit| edit.text).as_deref(), Some("New"));
    assert_eq!(harness.state().selected_layer(), Some(LayerId(1)));
}

#[test]
fn command_dragging_a_layer_moves_a_copy_and_leaves_the_original() {
    let mut harness = harness(vec![region()]);
    let (from, to) = (screen(&harness, 80.0, 60.0), screen(&harness, 120.0, 80.0));
    command_drag(&mut harness, from, to);

    let document = &harness.state().document;
    let [copy] = document.copies() else {
        panic!("expected one copy, found {:?}", document.copies());
    };
    let copy = copy.id;
    assert_eq!(
        document.edit(copy).unwrap().target,
        rect(80.0, 50.0, 160.0, 110.0)
    );
    assert!(document.edit(LayerId(0)).is_none());
    assert_eq!(harness.state().selected_layers(), &[copy]);

    command_key(&mut harness, Key::Z);
    assert!(harness.state().document.copies().is_empty());
}

#[test]
fn command_dragging_a_selection_copies_every_selected_layer() {
    let mut harness = harness(sibling_layers());
    select_siblings(&mut harness);
    let (from, to) = (screen(&harness, 80.0, 60.0), screen(&harness, 80.0, 120.0));
    command_drag(&mut harness, from, to);

    let document = &harness.state().document;
    let targets: Vec<_> = document
        .copies()
        .iter()
        .map(|copy| document.edit(copy.id).unwrap().target)
        .collect();
    assert_eq!(
        targets,
        [
            rect(40.0, 90.0, 120.0, 150.0),
            rect(200.0, 90.0, 280.0, 150.0)
        ]
    );
    assert!(document.edits().count() == 2);
    assert_eq!(harness.state().selected_layers(), &[LayerId(2), LayerId(3)]);
}

/// Every selection-coloured rectangle painted in the last frame, as the area
/// its stroke covers.
fn selection_frames(harness: &Harness<'_, Editor>) -> Vec<egui::Rect> {
    fn collect(shape: &egui::Shape, frames: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, frames)),
            egui::Shape::Rect(rect) if rect.stroke.color == SELECTION_COLOR => {
                let width = rect.stroke.width;
                let reach = match rect.stroke_kind {
                    StrokeKind::Inside => 0.0,
                    StrokeKind::Middle => width / 2.0,
                    StrokeKind::Outside => width,
                };
                frames.push(rect.rect.expand(reach));
            }
            _ => {}
        }
    }
    let mut frames = Vec::new();
    for clipped in &harness.output().shapes {
        collect(&clipped.shape, &mut frames);
    }
    frames
}

#[test]
fn each_selected_layer_gets_one_frame_on_itself_and_nothing_wraps_them() {
    let top = Layer {
        source: rect(40.0, 30.0, 120.0, 60.0),
        ..region()
    };
    let bottom = Layer {
        id: LayerId(1),
        source: rect(40.0, 62.0, 120.0, 92.0),
        ..region()
    };
    let mut harness = harness(vec![top, bottom]);
    click(&mut harness, 80.0, 45.0);
    modified_click(&mut harness, 80.0, 77.0, Modifiers::SHIFT);
    assert_eq!(harness.state().selected_layers(), &[LayerId(0), LayerId(1)]);

    let on_screen = |left, top, right, bottom| {
        egui::Rect::from_min_max(screen(&harness, left, top), screen(&harness, right, bottom))
    };
    let layers = [
        on_screen(40.0, 30.0, 120.0, 60.0),
        on_screen(40.0, 62.0, 120.0, 92.0),
    ];
    let frames = selection_frames(&harness);
    assert_eq!(frames.len(), 2, "one frame per selected layer: {frames:?}");
    for frame in frames {
        assert!(
            layers.iter().any(|layer| layer.contains_rect(frame)),
            "{frame:?} is not on one selected layer {layers:?}"
        );
    }
}

#[test]
fn a_command_dragged_card_brings_its_label_to_retype_or_delete_in_the_copy() {
    let label = LayerKind::Text {
        text: "Label".into(),
        words: Vec::new(),
    };
    let mut harness = harness(vec![region(), child(label)]);
    let (from, to) = (screen(&harness, 110.0, 40.0), screen(&harness, 310.0, 40.0));
    command_drag(&mut harness, from, to);
    let document = &harness.state().document;
    let [card, label] = document.copies() else {
        panic!("expected the card and its label: {:?}", document.copies());
    };
    let (card, label) = (card.id, label.id);
    assert_eq!(document.container(label), Some(card));
    let at = document.placement(label).min().translate(10.0, 10.0);

    double_click(&mut harness, at.x, at.y);
    type_text(&mut harness, "Renamed");
    harness.key_press(Key::Enter);
    harness.run();
    let document = &harness.state().document;
    assert_eq!(
        document.edit(label).unwrap().text.as_deref(),
        Some("Renamed")
    );
    assert!(
        document.edit(LayerId(1)).is_none(),
        "the original is untouched"
    );

    let card_at = document.placement(card).max().translate(-5.0, -5.0);
    modified_click(&mut harness, card_at.x, card_at.y, Modifiers::SHIFT);
    assert_eq!(harness.state().selected_layers(), [label]);
    assert_eq!(
        harness.state().status,
        super::super::layers::OVERLAPPING_SELECTION
    );

    harness.key_press(Key::Delete);
    harness.run();
    let document = &harness.state().document;
    assert!(document.edit(label).unwrap().removed);
    assert!(document.layer(card).is_some(), "the card copy stays");
}

#[test]
fn with_copy_drag_set_to_option_option_drags_a_copy_and_command_drags_the_original() {
    let mut settings = EditorSettings::for_test(std::env::temp_dir());
    settings.keys.copy_drag = CopyModifier::Option;
    let mut harness = harness_with_settings(vec![region()], None, settings);
    let (from, to) = (screen(&harness, 80.0, 60.0), screen(&harness, 120.0, 80.0));
    modifier_drag(&mut harness, from, to, Modifiers::ALT);

    let document = &harness.state().document;
    let [copy] = document.copies() else {
        panic!("expected one copy, found {:?}", document.copies());
    };
    assert_eq!(
        document.edit(copy.id).unwrap().target,
        rect(80.0, 50.0, 160.0, 110.0)
    );
    assert!(document.edit(LayerId(0)).is_none());

    let (from, to) = (screen(&harness, 60.0, 40.0), screen(&harness, 60.0, 50.0));
    command_drag(&mut harness, from, to);
    let document = &harness.state().document;
    assert_eq!(document.copies().len(), 1);
    assert_eq!(
        document.edit(LayerId(0)).unwrap().target,
        rect(40.0, 40.0, 120.0, 100.0)
    );
}
