use egui::{Event, Key, Modifiers, Pos2};
use egui_kittest::Harness;
use scattershot_core::{Layer, LayerId, LayerKind, Point, Rect};

use crate::config::{CopyModifier, EditorSettings};

use super::{
    Editor, click, command_drag, drag, harness_with_layers, harness_with_settings, modifier_drag,
    screen,
};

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

fn sibling_layers() -> Vec<Layer> {
    vec![
        layer(0, None, rect(15.0, 10.0, 330.0, 175.0)),
        layer(1, Some(0), rect(45.0, 40.0, 85.0, 70.0)),
        layer(2, Some(0), rect(140.0, 100.0, 230.0, 135.0)),
        layer(3, Some(0), rect(140.0, 145.0, 300.0, 155.0)),
    ]
}

fn siblings() -> Harness<'static, Editor> {
    harness_with_layers(sibling_layers())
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

fn begin_move(harness: &mut Harness<'_, Editor>, x: f32, y: f32) {
    let start = screen(harness, x, y);
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
}

fn move_to(harness: &mut Harness<'_, Editor>, x: f32, y: f32) -> Pos2 {
    let end = screen(harness, x, y);
    harness.hover_at(end);
    harness.run();
    end
}

fn vertical_guide(harness: &Harness<'_, Editor>) -> Option<f32> {
    harness.output().shapes.iter().find_map(|clipped| {
        if let egui::Shape::LineSegment { points, stroke } = &clipped.shape
            && stroke.color == egui::Color32::from_rgb(255, 46, 154)
            && points[0].x == points[1].x
        {
            return Some(
                harness
                    .state()
                    .viewport
                    .view()
                    .to_image(points[0])
                    .x
                    .round(),
            );
        }
        None
    })
}

#[test]
fn dragging_outside_a_parent_keeps_its_sibling_guides() {
    let mut harness = siblings();
    begin_move(&mut harness, 65.0, 55.0);
    move_to(&mut harness, 157.0, 165.0);
    let before = vertical_guide(&harness);
    move_to(&mut harness, 157.0, 180.0);

    assert!(before.is_some());
    assert_eq!(vertical_guide(&harness), before);
    assert_eq!(target(&harness).min().x, 140.0);
}

#[test]
fn a_half_pixel_center_snaps_to_one_pixel_across_slow_frames() {
    let mut harness = harness_with_layers(vec![
        layer(0, None, rect(15.0, 10.0, 330.0, 175.0)),
        layer(1, Some(0), rect(45.0, 40.0, 85.0, 70.0)),
        layer(2, Some(0), rect(140.0, 100.0, 231.0, 135.0)),
    ]);
    begin_move(&mut harness, 65.0, 55.0);
    let mut positions = Vec::new();
    let mut lines = Vec::new();
    let samples = [
        182.0, 183.0, 184.0, 185.0, 185.1, 184.9, 186.0, 187.0, 188.0, 189.0,
    ];
    for x in samples {
        move_to(&mut harness, x, 61.0);
        positions.push(target(&harness).min().x);
        lines.push(vertical_guide(&harness));
    }

    assert_eq!(positions, [165.0; 10]);
    assert!(lines[0].is_some());
    assert_eq!(lines, [lines[0]; 10]);
}

#[test]
fn slow_drag_does_not_flip_between_nearby_guides() {
    let mut harness = harness_with_layers(vec![
        layer(0, None, rect(15.0, 10.0, 330.0, 175.0)),
        layer(1, Some(0), rect(45.0, 40.0, 85.0, 70.0)),
        layer(2, Some(0), rect(140.0, 100.0, 245.0, 135.0)),
        layer(3, Some(0), rect(144.0, 140.0, 280.0, 165.0)),
    ]);
    begin_move(&mut harness, 65.0, 55.0);
    let mut lines = Vec::new();
    for x in [
        157.0, 158.0, 159.0, 160.0, 161.0, 162.0, 163.0, 162.0, 163.0, 164.0, 165.0, 166.0,
    ] {
        move_to(&mut harness, x, 61.0);
        lines.push(vertical_guide(&harness));
    }

    assert!(lines.iter().all(Option::is_some));
    assert_eq!(
        lines.windows(2).filter(|pair| pair[0] != pair[1]).count(),
        1
    );
}

fn buttons() -> Harness<'static, Editor> {
    harness_with_layers(vec![
        layer(0, None, rect(30.0, 70.0, 60.0, 115.0)),
        layer(1, None, rect(93.0, 80.0, 117.0, 103.0)),
        layer(2, None, rect(203.0, 72.0, 250.0, 112.0)),
    ])
}

fn gap_labels(harness: &Harness<'_, Editor>, label: &str) -> usize {
    harness
        .output()
        .shapes
        .iter()
        .filter(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == label)
        })
        .count()
}

#[test]
fn moving_the_middle_button_equalizes_horizontal_gaps_and_shows_both() {
    let mut harness = buttons();
    begin_move(&mut harness, 105.0, 91.0);
    let end = move_to(&mut harness, 129.0, 91.0);
    let gaps = (gap_labels(&harness, "59"), gap_labels(&harness, "60"));
    harness.drop_at(end);
    harness.run();

    assert_eq!(target(&harness).min().x, 119.0);
    assert_eq!(gaps, (1, 1));
    assert_eq!(gap_labels(&harness, "59") + gap_labels(&harness, "60"), 0);
}

#[test]
fn moving_the_middle_button_equalizes_vertical_gaps() {
    let mut harness = harness_with_layers(vec![
        layer(0, None, rect(130.0, 20.0, 175.0, 46.0)),
        layer(1, None, rect(140.0, 70.0, 163.0, 94.0)),
        layer(2, None, rect(132.0, 176.0, 172.0, 188.0)),
    ]);
    begin_move(&mut harness, 151.0, 82.0);
    move_to(&mut harness, 151.0, 108.0);

    assert_eq!(target(&harness).min().y, 99.0);
    assert_eq!(gap_labels(&harness, "53"), 2);
}

#[test]
fn moving_out_of_the_neighbors_row_releases_equal_spacing() {
    let mut harness = buttons();
    begin_move(&mut harness, 105.0, 91.0);
    move_to(&mut harness, 129.0, 91.0);
    let snapped = target(&harness).min().x;
    move_to(&mut harness, 129.0, 145.0);

    assert_eq!(snapped, 119.0);
    assert_eq!(target(&harness).min().x, 117.0);
    assert_eq!(gap_labels(&harness, "59"), 0);
}

#[test]
fn command_releases_equal_spacing_mid_drag() {
    let mut harness = buttons();
    begin_move(&mut harness, 105.0, 91.0);
    move_to(&mut harness, 129.0, 91.0);
    let snapped = target(&harness).min().x;
    harness.event(Event::ModifiersChanged(Modifiers::COMMAND));
    harness.run();

    assert_eq!(snapped, 119.0);
    assert_eq!(target(&harness).min().x, 117.0);
    assert_eq!(gap_labels(&harness, "59"), 0);
}

#[test]
fn g_turns_off_equal_spacing() {
    let mut harness = buttons();
    begin_move(&mut harness, 105.0, 91.0);
    move_to(&mut harness, 129.0, 91.0);
    let snapped = target(&harness).min().x;
    harness.key_press(Key::G);
    harness.run();

    assert_eq!(snapped, 119.0);
    assert_eq!(target(&harness).min().x, 117.0);
    assert_eq!(gap_labels(&harness, "59"), 0);
}

#[test]
fn a_copy_dragged_with_command_held_still_snaps() {
    let mut harness = siblings();
    let (from, to) = (screen(&harness, 65.0, 55.0), screen(&harness, 157.0, 61.0));
    command_drag(&mut harness, from, to);

    let document = &harness.state().document;
    let copy = document.copies().first().expect("the drag made a copy").id;
    assert_eq!(document.edit(copy).unwrap().target.min().x, 140.0);
}

#[test]
fn a_copy_dragged_with_option_snaps_unless_command_is_also_held() {
    let mut settings = EditorSettings::for_test(std::env::temp_dir());
    settings.keys.copy_drag = CopyModifier::Option;
    for (modifiers, expected) in [
        (Modifiers::ALT, 140.0),
        (Modifiers::ALT | Modifiers::COMMAND, 137.0),
    ] {
        let mut harness = harness_with_settings(sibling_layers(), None, settings.clone());
        let (from, to) = (screen(&harness, 65.0, 55.0), screen(&harness, 157.0, 61.0));
        modifier_drag(&mut harness, from, to, modifiers);

        let document = &harness.state().document;
        let copy = document.copies().first().expect("the drag made a copy").id;
        assert_eq!(document.edit(copy).unwrap().target.min().x, expected);
    }
}

#[test]
fn a_selected_row_of_buttons_centers_in_its_strip() {
    let mut harness = harness_with_layers(vec![
        layer(0, None, rect(0.0, 40.0, 400.0, 100.0)),
        layer(1, Some(0), rect(250.0, 50.0, 270.0, 70.0)),
        layer(2, Some(0), rect(280.0, 50.0, 300.0, 70.0)),
        layer(3, Some(0), rect(310.0, 50.0, 330.0, 70.0)),
    ]);
    drag_pixels(&mut harness, (240.0, 45.0), (340.0, 75.0));
    assert_eq!(
        harness.state().selected_layers(),
        &[LayerId(1), LayerId(2), LayerId(3)]
    );

    drag_pixels(&mut harness, (260.0, 60.0), (260.0, 68.0));

    for id in 1..=3 {
        let target = harness.state().document.edit(LayerId(id)).unwrap().target;
        assert_eq!(target.min().y, 60.0, "layer {id} is centered in the strip");
    }
}
