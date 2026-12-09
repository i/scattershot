use egui::{Color32, Event, Key, Pos2, Rect, Shape, epaint::ColorMode};
use egui_kittest::Harness;

use super::super::{Editor, Selection, canvas::SELECTION_COLOR};
use super::{choose_circle, click, drag, harness, screen, type_text};

#[test]
fn selecting_an_arrow_highlights_its_shaft_and_head_with_two_end_handles() {
    let mut harness = harness();
    let ends = draw_mark(&mut harness, Key::A, false);
    select(&mut harness, 100.0, 75.0);

    assert!(selection_rects(&harness).next().is_none());
    assert_handles(&harness, &ends);
    let (halo_width, shaft_width) = arrow_widths(&harness);
    assert!(halo_width > shaft_width);
    assert!(painted(&harness).any(|shape| matches!(shape,
        Shape::Path(path) if path.closed
            && matches!(&path.stroke.color, ColorMode::Solid(color) if is_halo(*color))
            && path.points.iter().any(|point| point.distance(ends[1]) < 0.5)
    )));

    harness.hover_at(screen(&harness, 100.0, 75.0));
    harness.run();
    harness.event(Event::Zoom(1.5));
    harness.run();
    let (zoomed_halo_width, zoomed_shaft_width) = arrow_widths(&harness);
    assert!(zoomed_shaft_width > shaft_width);
    assert!(((zoomed_halo_width - zoomed_shaft_width) - (halo_width - shaft_width)).abs() < 0.01);
}

fn arrow_widths(harness: &Harness<'_, Editor>) -> (f32, f32) {
    let tail = screen(harness, 50.0, 40.0);
    let strokes: Vec<_> = painted(harness)
        .filter_map(|shape| match shape {
            Shape::LineSegment { points, stroke } if points[0].distance(tail) < 0.5 => Some(stroke),
            _ => None,
        })
        .collect();
    let [halo, shaft] = strokes[..] else {
        panic!("expected the shaft and its halo");
    };
    assert!(is_halo(halo.color));
    assert!(!is_accent(shaft.color));
    (halo.width, shaft.width)
}

#[test]
fn selecting_a_freehand_stroke_highlights_the_path_without_handles() {
    let mut harness = harness();
    let [start, end] = draw_stroke(&mut harness);
    select(&mut harness, 52.0, 66.0);

    assert!(selection_rects(&harness).next().is_none());
    assert_handles(&harness, &[]);
    assert!(painted(&harness).any(|shape| matches!(shape,
        Shape::Path(path) if !path.closed
            && matches!(&path.stroke.color, ColorMode::Solid(color) if is_halo(*color))
            && path.points.first().is_some_and(|point| point.distance(start) < 0.5)
            && path.points.last().is_some_and(|point| point.distance(end) < 0.5)
    )));
}

#[test]
fn selecting_a_rectangle_highlights_its_own_outline_with_four_corners() {
    for key in [Key::R, Key::F] {
        let mut harness = harness();
        let [start, end] = draw_mark(&mut harness, key, false);
        select(&mut harness, 100.0, 40.0);

        let bounds = Rect::from_two_pos(start, end);
        let [halo] = selection_rects(&harness).collect::<Vec<_>>()[..] else {
            panic!("expected only the rectangle's outline halo");
        };
        assert!(is_halo(halo.stroke.color));
        assert!(halo.rect.min.distance(bounds.min) < 0.5);
        assert!(halo.rect.max.distance(bounds.max) < 0.5);
        assert_handles(&harness, &corners(bounds));
    }
}

#[test]
fn selecting_an_ellipse_highlights_its_curve_with_four_unconnected_corners() {
    for key in [Key::R, Key::F] {
        let mut harness = harness();
        let [start, end] = draw_mark(&mut harness, key, true);
        select(&mut harness, 100.0, 40.0);

        let bounds = Rect::from_two_pos(start, end);
        assert!(selection_rects(&harness).next().is_none());
        assert_handles(&harness, &corners(bounds));
        assert!(painted(&harness).any(|shape| matches!(shape,
            Shape::Ellipse(ellipse) if is_halo(ellipse.stroke.color)
                && ellipse.center.distance(bounds.center()) < 0.5
                && (ellipse.radius - bounds.size() / 2.0).length() < 0.5
        )));
    }
}

#[test]
fn selecting_text_keeps_its_frame_and_four_corner_handles() {
    let mut harness = harness();
    draw_text(&mut harness, 50.0, 40.0);
    select(&mut harness, 53.0, 43.0);

    let [frame] = selection_rects(&harness).collect::<Vec<_>>()[..] else {
        panic!("expected one text frame");
    };
    assert_eq!(frame.stroke.color, SELECTION_COLOR);
    assert_handles(&harness, &corners(frame.rect.shrink(4.0)));
}

fn draw_mark(harness: &mut Harness<'_, Editor>, key: Key, ellipse: bool) -> [Pos2; 2] {
    if ellipse {
        choose_circle(harness, key);
    } else {
        harness.key_press(key);
        harness.run();
    }
    let [start, end] = [screen(harness, 50.0, 40.0), screen(harness, 150.0, 110.0)];
    drag(harness, start, end);
    [start, end]
}

fn draw_stroke(harness: &mut Harness<'_, Editor>) -> [Pos2; 2] {
    harness.key_press(Key::D);
    harness.run();
    let start = screen(harness, 50.0, 40.0);
    let end = screen(harness, 155.0, 90.0);
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
    for (x, y) in [(52.0, 66.0), (77.0, 100.0), (120.0, 115.0)] {
        harness.hover_at(screen(harness, x, y));
        harness.run();
    }
    harness.drop_at(end);
    harness.run();
    [start, end]
}

fn draw_text(harness: &mut Harness<'_, Editor>, x: f32, y: f32) {
    harness.key_press(Key::T);
    harness.run();
    click(harness, x, y);
    type_text(harness, "Label");
    harness.key_press(Key::Enter);
    harness.run();
}

fn select(harness: &mut Harness<'_, Editor>, x: f32, y: f32) {
    harness.key_press(Key::V);
    harness.run();
    click(harness, 380.0, 180.0);
    assert!(harness.state().selection.is_none());
    click(harness, x, y);
    assert!(matches!(
        harness.state().selection,
        Some(Selection::Mark(_))
    ));
}

fn corners(bounds: Rect) -> [Pos2; 4] {
    [
        bounds.min,
        bounds.right_top(),
        bounds.max,
        bounds.left_bottom(),
    ]
}

fn painted<'a>(harness: &'a Harness<'_, Editor>) -> impl Iterator<Item = &'a Shape> {
    harness.output().shapes.iter().map(|clipped| &clipped.shape)
}

fn selection_rects<'a>(
    harness: &'a Harness<'_, Editor>,
) -> impl Iterator<Item = &'a egui::epaint::RectShape> {
    let image = Rect::from_two_pos(screen(harness, 0.0, 0.0), screen(harness, 400.0, 200.0));
    painted(harness).filter_map(move |shape| match shape {
        Shape::Rect(rect) if is_accent(rect.stroke.color) && image.contains(rect.rect.center()) => {
            Some(rect)
        }
        _ => None,
    })
}

fn assert_handles(harness: &Harness<'_, Editor>, expected: &[Pos2]) {
    let handles: Vec<_> = painted(harness)
        .filter_map(|shape| match shape {
            Shape::Circle(circle) if circle.stroke.color == SELECTION_COLOR => Some(circle.center),
            _ => None,
        })
        .collect();
    assert_eq!(handles.len(), expected.len());
    for point in expected {
        assert!(handles.iter().any(|handle| handle.distance(*point) < 0.5));
    }
}

fn is_accent(color: Color32) -> bool {
    color.r() < color.g() && color.g() < color.b()
}

fn is_halo(color: Color32) -> bool {
    is_accent(color) && color.a() < 255
}
