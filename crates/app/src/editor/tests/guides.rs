use egui::{Event, Key, Modifiers, Pos2};
use egui_kittest::Harness;
use scattershot_core::{Layer, LayerId, LayerKind, Point, Rect};

use super::{Editor, click, drag, harness_with_layers, screen};

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect::from_corners(Point::new(left, top), Point::new(right, bottom))
}

fn layer(id: u32, parent: Option<u32>, source: Rect) -> Layer {
    Layer {
        id: LayerId(id),
        parent: parent.map(LayerId),
        kind: LayerKind::Region,
        source,
    }
}

fn siblings() -> Harness<'static, Editor> {
    harness_with_layers(vec![
        layer(0, None, rect(15.0, 10.0, 330.0, 175.0)),
        layer(1, Some(0), rect(45.0, 40.0, 85.0, 70.0)),
        layer(2, Some(0), rect(140.0, 100.0, 230.0, 135.0)),
        layer(3, Some(0), rect(140.0, 145.0, 300.0, 155.0)),
    ])
}

fn target(harness: &Harness<'_, Editor>) -> Rect {
    harness.state().document.edit(LayerId(1)).unwrap().target
}

fn drag_pixels(harness: &mut Harness<'_, Editor>, from: (f32, f32), to: (f32, f32)) {
    let (start, end) = (screen(harness, from.0, from.1), screen(harness, to.0, to.1));
    drag(harness, start, end);
}

fn move_near_sibling(harness: &mut Harness<'_, Editor>) -> Pos2 {
    let (start, end) = (screen(harness, 65.0, 55.0), screen(harness, 157.0, 61.0));
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
    harness.hover_at(end);
    harness.run();
    end
}

#[test]
fn moving_near_a_siblings_left_edge_aligns_to_it() {
    let mut harness = siblings();
    drag_pixels(&mut harness, (65.0, 55.0), (157.0, 61.0));

    assert_eq!(target(&harness), rect(140.0, 46.0, 180.0, 76.0));
}

#[test]
fn moving_near_a_siblings_center_aligns_unequal_widths() {
    let mut harness = siblings();
    drag_pixels(&mut harness, (65.0, 55.0), (182.0, 61.0));

    assert_eq!(target(&harness), rect(165.0, 46.0, 205.0, 76.0));
}

#[test]
fn holding_command_temporarily_disables_snapping() {
    let mut harness = siblings();
    let end = move_near_sibling(&mut harness);
    let snapped = target(&harness);
    harness.event(Event::ModifiersChanged(Modifiers::COMMAND));
    harness.run();
    let unsnapped = target(&harness);
    harness.drop_at(end);
    harness.run();

    assert_eq!(snapped.min().x, 140.0);
    assert_eq!(unsnapped.min().x, 137.0);
}

#[test]
fn g_disables_snapping_for_subsequent_drags() {
    let mut harness = siblings();
    drag_pixels(&mut harness, (65.0, 55.0), (157.0, 61.0));
    let snapped = target(&harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    harness.key_press(Key::G);
    harness.run();
    drag_pixels(&mut harness, (65.0, 55.0), (157.0, 61.0));

    assert_eq!(snapped.min().x, 140.0);
    assert_eq!(target(&harness).min().x, 137.0);
}

#[test]
fn resizing_a_corner_snaps_the_dragged_edge() {
    let mut harness = siblings();
    click(&mut harness, 65.0, 55.0);
    drag_pixels(&mut harness, (85.0, 70.0), (137.0, 78.0));

    assert_eq!(target(&harness), rect(45.0, 40.0, 140.0, 78.0));
}

#[test]
fn shift_resizing_snaps_the_closer_axis_and_keeps_the_ratio() {
    let mut harness = harness_with_layers(vec![
        layer(0, None, rect(15.0, 10.0, 330.0, 175.0)),
        layer(1, Some(0), rect(45.0, 40.0, 85.0, 60.0)),
        layer(2, Some(0), rect(145.0, 93.0, 210.0, 165.0)),
    ]);
    click(&mut harness, 65.0, 50.0);
    let (start, end) = (screen(&harness, 85.0, 60.0), screen(&harness, 143.0, 89.0));
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
    harness.event(Event::ModifiersChanged(Modifiers::SHIFT));
    harness.hover_at(end);
    harness.run();
    let resized = target(&harness);
    harness.drop_at(end);
    harness.run();

    assert_eq!(resized, rect(45.0, 40.0, 145.0, 90.0));
}

#[test]
fn a_guide_spans_aligned_layers_and_disappears_on_release() {
    let mut harness = siblings();
    let end = move_near_sibling(&mut harness);
    let guide = |harness: &Harness<'_, Editor>| {
        harness.output().shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::LineSegment { points, stroke }
                    if stroke.color == egui::Color32::from_rgb(255, 46, 154)
                        && (points[0] - screen(harness, 140.0, 46.0)).length() <= 1.0
                        && (points[1] - screen(harness, 140.0, 155.0)).length() <= 1.0
            )
        })
    };
    let shown_during_drag = guide(&harness);
    harness.drop_at(end);
    harness.run();

    assert!(shown_during_drag);
    assert!(!guide(&harness));
}

#[test]
fn snapping_cannot_move_a_layer_outside_the_image() {
    let mut harness = harness_with_layers(vec![
        layer(0, None, rect(342.0, 22.0, 390.0, 169.0)),
        layer(1, Some(0), rect(350.0, 40.0, 390.0, 70.0)),
        layer(2, Some(0), rect(383.0, 93.0, 389.0, 155.0)),
    ]);
    drag_pixels(&mut harness, (370.0, 55.0), (380.0, 105.0));

    assert_eq!(target(&harness), rect(360.0, 93.0, 400.0, 123.0));
}
