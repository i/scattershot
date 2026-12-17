mod crop;
mod guides;
mod layers;
mod retype;
mod saving;
mod selection;
mod toolbar;

use std::sync::mpsc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use scattershot_core::{Layer, LayerId, LayerKind, Point, Rect, Shape};

use super::detection::DetectedLayers;
use super::{Detection, Editor, Selection};
use crate::config::EditorSettings;
use crate::screenshot::Screenshot;

fn harness() -> Harness<'static, Editor> {
    harness_with_layers(Vec::new())
}

fn harness_with_layers(layers: Vec<Layer>) -> Harness<'static, Editor> {
    harness_with_detection(layers, None)
}

fn harness_with_detection(layers: Vec<Layer>, notice: Option<&str>) -> Harness<'static, Editor> {
    harness_with_settings(
        layers,
        notice,
        EditorSettings::for_test(std::env::temp_dir()),
    )
}

fn harness_with_settings(
    layers: Vec<Layer>,
    notice: Option<&str>,
    settings: EditorSettings,
) -> Harness<'static, Editor> {
    let (width, height) = (400, 200);
    let screenshot = Screenshot {
        name: "fixture".into(),
        width,
        height,
        rgba: vec![255; (width * height * 4) as usize],
    };
    harness_with_screenshot(screenshot, layers, notice, settings)
}

fn harness_with_screenshot(
    screenshot: Screenshot,
    layers: Vec<Layer>,
    notice: Option<&str>,
    settings: EditorSettings,
) -> Harness<'static, Editor> {
    let mut editor = Editor::new(screenshot, settings);
    let (sender, receiver) = mpsc::channel();
    assert!(
        sender
            .send(DetectedLayers {
                layers,
                notice: notice.map(str::to_owned),
            })
            .is_ok()
    );
    editor.detection = Detection::Finding(receiver);
    let mut harness = Harness::builder()
        .with_size(vec2(800.0, 600.0))
        .with_step_dt(1.0 / 60.0)
        .with_context_setup(super::install_fonts)
        .with_theme(egui::Theme::Light)
        .build_ui_state(|ui, editor: &mut Editor| editor.ui(ui), editor);
    harness.run();
    harness
}

#[test]
fn the_editor_opens_in_select_with_layer_editing_available() {
    let layer = Layer {
        id: LayerId(0),
        parent: None,
        kind: LayerKind::Region,
        source: Rect::from_corners(Point::new(40.0, 30.0), Point::new(120.0, 90.0)),
    };
    let mut harness = harness_with_layers(vec![layer]);
    assert_eq!(harness.state().status, harness.state().select_hint());

    click(&mut harness, 80.0, 60.0);
    assert_eq!(harness.state().selected_layer(), Some(LayerId(0)));
}

#[test]
fn a_detection_notice_takes_precedence_over_the_default_select_hint() {
    let harness = harness_with_detection(Vec::new(), Some("OCR unavailable."));
    assert_eq!(harness.state().status, "OCR unavailable.");
}

fn screen(harness: &Harness<'_, Editor>, x: f32, y: f32) -> Pos2 {
    harness.state().viewport.view().to_screen(Point::new(x, y))
}

fn drag(harness: &mut Harness<'_, Editor>, from: Pos2, to: Pos2) {
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    harness.hover_at(from + (to - from) / 2.0);
    harness.run();
    harness.hover_at(to);
    harness.run();
    harness.drop_at(to);
    harness.run();
}

/// Clicks the screen point over image pixel `(x, y)`.
fn click(harness: &mut Harness<'_, Editor>, x: f32, y: f32) {
    let at = screen(harness, x, y);
    harness.hover_at(at);
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
}

fn type_text(harness: &mut Harness<'_, Editor>, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.run();
}

fn assert_near(actual: Point, expected: Point) {
    assert!(
        actual.distance(expected) < 0.5,
        "expected {expected:?}, got {actual:?}"
    );
}

fn shapes(harness: &Harness<'_, Editor>) -> Vec<Shape> {
    harness
        .state()
        .document
        .annotations()
        .iter()
        .map(|annotation| annotation.shape.clone())
        .collect()
}

#[test]
fn drawing_an_arrow_follows_the_drag_in_image_pixels() {
    let mut harness = harness();
    harness.key_press(Key::A);
    harness.run();

    let (from, to) = (screen(&harness, 50.0, 50.0), screen(&harness, 250.0, 120.0));
    drag(&mut harness, from, to);

    let [Shape::Arrow { from, to }] = shapes(&harness)[..] else {
        panic!("one arrow, got {:?}", shapes(&harness));
    };
    assert_near(from, Point::new(50.0, 50.0));
    assert_near(to, Point::new(250.0, 120.0));
}

#[test]
fn dragging_with_outline_and_circle_draws_an_outlined_ellipse() {
    let mut harness = harness();
    choose_circle(&mut harness, Key::R);
    let from = screen(&harness, 50.0, 40.0);
    let to = screen(&harness, 150.0, 100.0);
    drag(&mut harness, from, to);

    let [
        Shape::Ellipse {
            rect,
            filled: false,
        },
    ] = shapes(&harness)[..]
    else {
        panic!("expected one outlined ellipse");
    };
    assert_near(rect.min(), Point::new(50.0, 40.0));
    assert_near(rect.max(), Point::new(150.0, 100.0));
}

#[test]
fn shift_and_option_draw_a_circle_from_the_center() {
    let mut harness = harness();
    choose_circle(&mut harness, Key::R);
    let from = screen(&harness, 140.0, 100.0);
    let to = screen(&harness, 200.0, 130.0);
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT | Modifiers::ALT));
    drag(&mut harness, from, to);

    let [Shape::Ellipse { rect, .. }] = shapes(&harness)[..] else {
        panic!("expected one ellipse");
    };
    assert_near(rect.min(), Point::new(80.0, 40.0));
    assert_near(rect.max(), Point::new(200.0, 160.0));
}

#[test]
fn filled_ellipses_select_from_inside_but_not_from_a_bounds_corner() {
    let mut harness = harness();
    choose_circle(&mut harness, Key::F);
    let from = screen(&harness, 50.0, 40.0);
    let to = screen(&harness, 150.0, 100.0);
    drag(&mut harness, from, to);
    assert!(matches!(
        shapes(&harness)[..],
        [Shape::Ellipse { filled: true, .. }]
    ));

    harness.key_press(Key::V);
    harness.run();
    click(&mut harness, 50.0, 40.0);
    assert!(harness.state().selection.is_none());
    click(&mut harness, 100.0, 70.0);
    assert!(matches!(
        harness.state().selection,
        Some(Selection::Mark(_))
    ));
}

#[test]
fn draw_records_the_drag_in_image_pixels_and_undo_removes_it() {
    let mut harness = harness();
    harness.key_press(Key::D);
    harness.run();
    let from = screen(&harness, 50.0, 50.0);
    let to = screen(&harness, 150.0, 90.0);
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    harness.hover_at(screen(&harness, 52.0, 51.0));
    harness.run();
    harness.hover_at(screen(&harness, 100.0, 60.0));
    harness.hover_at(screen(&harness, 100.25, 60.0));
    harness.hover_at(to);
    harness.run();
    harness.drop_at(to);
    harness.run();

    let [Shape::Stroke { ref points }] = shapes(&harness)[..] else {
        panic!("expected one stroke");
    };
    let [start, near_press, middle, end] = points[..] else {
        panic!("expected four distinct samples: {points:?}");
    };
    assert_near(start, Point::new(50.0, 50.0));
    assert_near(near_press, Point::new(52.0, 51.0));
    assert_near(middle, Point::new(100.0, 60.0));
    assert_near(end, Point::new(150.0, 90.0));

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert!(shapes(&harness).is_empty());
}

#[test]
fn a_tiny_stroke_is_dropped_without_undo_history() {
    let mut harness = harness();
    harness.key_press(Key::D);
    harness.run();
    let from = screen(&harness, 50.0, 50.0);
    drag(&mut harness, from, from + vec2(7.0, 0.0));
    assert!(shapes(&harness).is_empty());
    assert!(!harness.state().history.can_undo());
}

#[test]
fn select_moves_a_stroke_from_near_its_path_and_can_delete_it() {
    let mut harness = harness();
    harness.key_press(Key::D);
    harness.run();
    let start = screen(&harness, 50.0, 50.0);
    let end = screen(&harness, 150.0, 90.0);
    drag(&mut harness, start, end);

    harness.key_press(Key::V);
    harness.run();
    click(&mut harness, 100.0, 110.0);
    assert!(harness.state().selection.is_none());
    let grab = screen(&harness, 100.0, 73.0);
    let target = screen(&harness, 120.0, 113.0);
    drag(&mut harness, grab, target);

    let [Shape::Stroke { ref points }] = shapes(&harness)[..] else {
        panic!("expected one moved stroke");
    };
    assert_near(points[0], Point::new(70.0, 90.0));
    assert_near(*points.last().unwrap(), Point::new(170.0, 130.0));
    harness.key_press(Key::Delete);
    harness.run();
    assert!(shapes(&harness).is_empty());
}

fn choose_circle(harness: &mut Harness<'_, Editor>, key: Key) {
    harness.key_press(key);
    harness.run();
    harness.get_by_label("Circle").click_accesskit();
    harness.run();
}

#[test]
fn clicking_away_from_open_text_finishes_typing_without_adding_another_mark() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();

    click(&mut harness, 100.0, 80.0);
    type_text(&mut harness, "Too tight");
    click(&mut harness, 20.0, 150.0);

    assert_eq!(shapes(&harness).len(), 1);
    assert!(harness.state().text_entry.is_none());
}

#[test]
fn undo_removes_a_drawn_rectangle_and_redo_brings_it_back() {
    let mut harness = harness();
    harness.key_press(Key::R);
    harness.run();
    let (from, to) = (screen(&harness, 20.0, 20.0), screen(&harness, 120.0, 90.0));
    drag(&mut harness, from, to);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert!(shapes(&harness).is_empty());

    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert!(matches!(shapes(&harness)[..], [Shape::Rect { .. }]));
}

#[test]
fn dragging_the_head_of_a_selected_arrow_moves_only_the_head() {
    let mut harness = harness();
    harness.key_press(Key::A);
    harness.run();
    let (from, to) = (screen(&harness, 50.0, 50.0), screen(&harness, 200.0, 50.0));
    drag(&mut harness, from, to);

    let (head, moved) = (
        screen(&harness, 200.0, 50.0),
        screen(&harness, 200.0, 150.0),
    );
    drag(&mut harness, head, moved);

    let [Shape::Arrow { from, to }] = shapes(&harness)[..] else {
        panic!("one arrow, got {:?}", shapes(&harness));
    };
    assert_near(from, Point::new(50.0, 50.0));
    assert_near(to, Point::new(200.0, 150.0));
}

#[test]
fn a_text_mark_finished_blank_is_removed_and_leaves_nothing_to_undo() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();

    click(&mut harness, 60.0, 60.0);
    harness.key_press(Key::Enter);
    harness.run();

    assert!(shapes(&harness).is_empty());
    assert!(!harness.state().history.can_undo());
}

#[test]
fn dragging_a_text_corner_resizes_the_export_sprite_around_its_opposite_corner() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 180.0, 100.0);
    type_text(&mut harness, "Resize me");
    harness.key_press(Key::Enter);
    harness.run();
    let [original] = harness.state().document.annotations() else {
        panic!("expected one text mark");
    };
    let original = original.clone();
    let Shape::Text { origin, text } = &original.shape else {
        panic!("expected a text mark");
    };
    let original_sprite = scattershot_render::text_label(text, &original.style).unwrap();
    let (width, height) = (
        original_sprite.width() as f32,
        original_sprite.height() as f32,
    );
    let origin = scattershot_core::text_origin(*origin);
    let opposite = origin.translate(width, height);
    let from = screen(&harness, origin.x, origin.y);
    let to = screen(&harness, origin.x - width * 0.2, origin.y - height * 0.75);
    drag(&mut harness, from, to);

    let [resized] = harness.state().document.annotations() else {
        panic!("expected one resized text mark");
    };
    let Shape::Text { origin, text } = &resized.shape else {
        panic!("expected a text mark");
    };
    let sprite = scattershot_render::text_label(text, &resized.style).unwrap();
    assert!((resized.style.size / original.style.size - 1.75).abs() < 0.01);
    assert!((sprite.width() as f32 - width * 1.75).abs() <= 2.0);
    assert!((sprite.height() as f32 - height * 1.75).abs() <= 2.0);
    assert_eq!(
        scattershot_core::text_origin(*origin)
            .translate(sprite.width() as f32, sprite.height() as f32),
        opposite
    );

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().document.annotations(), &[original]);
}

#[test]
fn shift_enter_adds_a_newline_and_enter_finishes_typing() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 100.0, 80.0);
    type_text(&mut harness, "First line");

    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.run();
    assert!(harness.state().text_entry.is_some());
    type_text(&mut harness, "Second line");
    harness.key_press(Key::Enter);
    harness.run();

    assert!(harness.state().text_entry.is_none());
    assert!(matches!(
        shapes(&harness).as_slice(),
        [Shape::Text { text, .. }] if text == "First line\nSecond line"
    ));
}

#[test]
fn escape_finishes_typing_without_deselecting_the_text_mark() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 100.0, 80.0);
    type_text(&mut harness, "Keep selected");
    let id = harness.state().document.annotations()[0].id;

    harness.key_press(Key::Escape);
    harness.run();

    assert!(harness.state().text_entry.is_none());
    assert_eq!(harness.state().selection, Some(Selection::Mark(id)));
}

#[test]
fn double_click_with_select_reopens_text_and_undo_restores_the_original() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 80.0, 60.0);
    type_text(&mut harness, "Original");
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::V);
    harness.run();
    harness.run_steps(20);

    click(&mut harness, 84.0, 65.0);
    click(&mut harness, 84.0, 65.0);
    assert!(harness.state().text_entry.is_some());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
    harness.run();
    type_text(&mut harness, "Replacement");
    harness.key_press(Key::Enter);
    harness.run();
    assert!(matches!(
        shapes(&harness).as_slice(),
        [Shape::Text { text, .. }] if text == "Replacement"
    ));

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert!(matches!(
        shapes(&harness).as_slice(),
        [Shape::Text { text, .. }] if text == "Original"
    ));
}

#[test]
fn toolbar_undo_while_typing_removes_the_text_mark() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 100.0, 80.0);
    type_text(&mut harness, "Undo both together");
    let original = shapes(&harness);

    harness.get_by_label("Undo").click_accesskit();
    harness.run();
    assert!(harness.state().text_entry.is_none());
    assert!(shapes(&harness).is_empty());

    harness.get_by_label("Redo").click_accesskit();
    harness.run();
    assert_eq!(shapes(&harness), original);
}

/// Drags from `from` to `to` with Command held throughout.
fn command_drag(harness: &mut Harness<'_, Editor>, from: Pos2, to: Pos2) {
    modifier_drag(harness, from, to, Modifiers::COMMAND);
}

/// Drags from `from` to `to` with `modifiers` held throughout.
fn modifier_drag(harness: &mut Harness<'_, Editor>, from: Pos2, to: Pos2, modifiers: Modifiers) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    };
    harness.hover_at(from);
    harness.event_modifiers(button(from, true), modifiers);
    harness.run();
    for pos in [from + (to - from) / 2.0, to] {
        harness.event_modifiers(Event::PointerMoved(pos), modifiers);
        harness.run();
    }
    harness.event_modifiers(button(to, false), modifiers);
    harness.run();
}

fn draw_rectangle(harness: &mut Harness<'_, Editor>) {
    harness.key_press(Key::R);
    harness.run();
    let (from, to) = (screen(harness, 20.0, 20.0), screen(harness, 120.0, 90.0));
    drag(harness, from, to);
    harness.key_press(Key::V);
    harness.run();
}

#[test]
fn a_rectangle_corner_drag_reads_shift_until_the_pointer_is_released() {
    let mut harness = harness();
    draw_rectangle(&mut harness);
    let from = screen(&harness, 120.0, 90.0);
    let to = screen(&harness, 220.0, 120.0);
    let corners = |harness: &Harness<'_, Editor>, expected: Point| {
        let [Shape::Rect { rect, .. }] = shapes(harness)[..] else {
            panic!("expected one rectangle");
        };
        assert_near(rect.min(), Point::new(20.0, 20.0));
        assert_near(rect.max(), expected);
    };
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    harness.hover_at(to);
    harness.run();
    corners(&harness, Point::new(220.0, 120.0));

    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.run();
    corners(&harness, Point::new(220.0, 160.0));

    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.drop_at(to);
    harness.run();
    corners(&harness, Point::new(220.0, 120.0));
}

#[test]
fn a_shift_drag_on_an_ellipse_handle_clamps_without_changing_its_ratio() {
    let mut harness = harness();
    choose_circle(&mut harness, Key::R);
    let (from, to) = (screen(&harness, 20.0, 20.0), screen(&harness, 120.0, 90.0));
    drag(&mut harness, from, to);
    harness.key_press(Key::V);
    harness.run();

    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    let outside = screen(&harness, 390.0, 150.0);
    drag(&mut harness, to, outside);

    let [Shape::Ellipse { rect, .. }] = shapes(&harness)[..] else {
        panic!("expected one ellipse");
    };
    assert_near(rect.min(), Point::new(20.0, 20.0));
    assert_near(rect.max(), Point::new(20.0 + 180.0 / 0.7, 200.0));
}

#[test]
fn dragging_a_selected_rectangle_moves_it_and_undo_restores_it() {
    let mut harness = harness();
    draw_rectangle(&mut harness);
    let original = shapes(&harness);
    let (from, to) = (screen(&harness, 70.0, 20.0), screen(&harness, 150.0, 50.0));
    drag(&mut harness, from, to);

    let [Shape::Rect { rect, .. }] = shapes(&harness)[..] else {
        panic!("one rectangle, got {:?}", shapes(&harness));
    };
    assert_near(rect.min(), Point::new(100.0, 50.0));
    assert_near(rect.max(), Point::new(200.0, 120.0));

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(shapes(&harness), original);
}

#[test]
fn undo_mid_drag_cancels_the_move_without_making_it_redoable() {
    let mut harness = harness();
    draw_rectangle(&mut harness);
    let original = shapes(&harness);
    let (from, to) = (screen(&harness, 70.0, 20.0), screen(&harness, 150.0, 50.0));
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    harness.hover_at(to);
    harness.run();
    assert_ne!(shapes(&harness), original);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(shapes(&harness), original);
    harness.drop_at(to);
    harness.run();

    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert_eq!(shapes(&harness), original);
}

#[test]
fn redo_mid_drag_cancels_the_move_and_preserves_the_redo_step() {
    let mut harness = harness();
    draw_rectangle(&mut harness);
    let original = shapes(&harness);
    let (from, to) = (screen(&harness, 70.0, 20.0), screen(&harness, 150.0, 50.0));
    drag(&mut harness, from, to);
    let moved = shapes(&harness);
    assert_ne!(moved, original);

    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(shapes(&harness), original);

    let other = screen(&harness, 110.0, 100.0);
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    harness.hover_at(other);
    harness.run();
    assert_ne!(shapes(&harness), original);

    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert_eq!(shapes(&harness), original);
    harness.drop_at(other);
    harness.run();

    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert_eq!(shapes(&harness), moved);
}

#[test]
fn backspace_edits_text_and_delete_removes_the_selection_after_typing() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 100.0, 80.0);
    type_text(&mut harness, "Aligned?");
    harness.key_press(Key::Backspace);
    harness.run();
    assert!(matches!(
        shapes(&harness).as_slice(),
        [Shape::Text { text, .. }] if text == "Aligned"
    ));

    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::Delete);
    harness.run();
    assert!(shapes(&harness).is_empty());
}

#[test]
fn drawing_a_rectangle_past_the_right_edge_clamps_its_corner_to_the_image() {
    let mut harness = harness();
    harness.key_press(Key::R);
    harness.run();
    let (from, to) = (screen(&harness, 250.0, 20.0), screen(&harness, 450.0, 80.0));
    drag(&mut harness, from, to);

    let [Shape::Rect { rect, .. }] = shapes(&harness)[..] else {
        panic!("one rectangle, got {:?}", shapes(&harness));
    };
    assert_near(rect.min(), Point::new(250.0, 20.0));
    assert_eq!(rect.max().x, 400.0);
    assert_near(rect.max(), Point::new(400.0, 80.0));
}

#[test]
fn moving_a_rectangle_past_the_edges_keeps_its_size_and_bounds() {
    let mut harness = harness();
    draw_rectangle(&mut harness);
    let (from, to) = (screen(&harness, 70.0, 20.0), screen(&harness, 450.0, -50.0));
    drag(&mut harness, from, to);

    let [Shape::Rect { rect, .. }] = shapes(&harness)[..] else {
        panic!("one rectangle, got {:?}", shapes(&harness));
    };
    assert_near(rect.min(), Point::new(300.0, 0.0));
    assert_near(rect.max(), Point::new(400.0, 70.0));
}

#[test]
fn escape_mid_drag_cancels_a_new_rectangle_without_leaving_an_undo_step() {
    let mut harness = harness();
    harness.key_press(Key::R);
    harness.run();
    let (from, to) = (screen(&harness, 20.0, 20.0), screen(&harness, 120.0, 90.0));
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    harness.hover_at(to);
    harness.run();
    assert!(matches!(shapes(&harness).as_slice(), [Shape::Rect { .. }]));

    harness.key_press(Key::Escape);
    harness.run();
    harness.drop_at(to);
    harness.run();
    assert!(shapes(&harness).is_empty());
    assert!(harness.get_by_label("Undo").accesskit_node().is_disabled());
}

#[test]
fn a_narrow_window_truncates_the_status_hint_before_the_size_readout() {
    let mut harness = harness();
    harness.set_size(vec2(480.0, 600.0));
    harness.run();

    let hint = harness.get_by_label(harness.state().select_hint()).rect();
    let readout = harness.get_by_label("400 x 200 px   100%").rect();
    assert!(
        hint.max.x <= readout.min.x,
        "hint {hint:?} runs under readout {readout:?}"
    );
}

#[test]
fn command_dragging_a_mark_moves_a_copy_and_leaves_the_original() {
    let mut harness = harness();
    draw_rectangle(&mut harness);
    let (from, to) = (screen(&harness, 20.0, 55.0), screen(&harness, 60.0, 75.0));
    command_drag(&mut harness, from, to);

    let corners: Vec<Point> = shapes(&harness)
        .iter()
        .map(|shape| match shape {
            Shape::Rect { rect, .. } => rect.min(),
            other => panic!("expected rectangles, found {other:?}"),
        })
        .collect();
    assert_eq!(corners.len(), 2);
    assert_near(corners[0], Point::new(20.0, 20.0));
    assert_near(corners[1], Point::new(60.0, 40.0));
}

#[test]
fn an_empty_text_mark_shows_its_placeholder_on_one_line() {
    let mut harness = harness();
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 60.0, 60.0);

    let field = harness
        .get_by(|node| node.role() == egui::accesskit::Role::MultilineTextInput)
        .rect();
    assert!(
        field.width() > field.height(),
        "{field:?} is wide enough for the placeholder"
    );
}
