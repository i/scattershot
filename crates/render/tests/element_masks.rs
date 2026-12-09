use scattershot_core::{Document, Layer, LayerEdit, LayerId, LayerKind, Point, Rect, Size};
use scattershot_render::{Pixmap, after, background_patch};

const PANEL: [u8; 4] = [23, 25, 29, 255];

const HALO: [u8; 4] = [76, 43, 42, 255];

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect::from_origin_size(
        Point::new(x as f32, y as f32),
        Size::new(width as f32, height as f32),
    )
}

fn document(width: u32, height: u32, source: Rect, target: Option<Rect>) -> Document {
    let mut document = Document::new(width, height);
    document.set_layers(vec![Layer {
        id: LayerId(0),
        source,
        kind: LayerKind::Region,
        parent: None,
    }]);
    document.set_edit(
        LayerId(0),
        LayerEdit {
            target: target.unwrap_or(source),
            text: None,
            removed: target.is_none(),
        },
    );
    document
}

fn record_button() -> Pixmap {
    Pixmap::decode_png(include_bytes!("fixtures/record-button.png")).unwrap()
}

fn pixel(image: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    image.data().as_chunks::<4>().0[(y * image.width() + x) as usize]
}

fn assert_color_near(actual: [u8; 4], expected: [u8; 4], x: u32, y: u32) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| actual.abs_diff(expected) <= 6),
        "at ({x}, {y}): {actual:?} differs from {expected:?}"
    );
}

#[test]
fn removing_the_record_halo_leaves_only_the_dark_panel() {
    let original = record_button();
    let source = rect(12, 13, 281, 281);
    let doc = document(original.width(), original.height(), source, None);

    let patch = background_patch(original.width(), original.height(), original.data(), source);
    let result = after(&doc, original.data());

    assert_eq!(pixel(&patch, 0, 0), [0; 4]);
    for y in 13..294 {
        for x in 12..293 {
            assert_color_near(pixel(&result, x, y), PANEL, x, y);
        }
    }
}

#[test]
fn removing_the_inner_disc_leaves_the_halo_outside_its_round_footprint() {
    let mut original = record_button();
    let width = original.width();
    let height = original.height();
    let (left, top, side) = (106, 107, 93);
    let source = rect(left, top, side, side);
    // The screenshot already has a rectangular panel-colored cut behind the
    // inner disc. Restore those halo pixels to exercise removing the disc itself.
    for (y, row) in original
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .chunks_exact_mut(width as usize)
        .skip(top as usize)
        .take(side as usize)
        .enumerate()
    {
        for (x, pixel) in row[left as usize..(left + side) as usize]
            .iter_mut()
            .enumerate()
        {
            let center = side as usize / 2;
            let outside_dot = x.abs_diff(center).pow(2) + y.abs_diff(center).pow(2) > 20 * 20;
            if outside_dot && pixel[0] < HALO[0] {
                *pixel = HALO;
            }
        }
    }
    let doc = document(width, height, source, None);

    let patch = background_patch(width, height, original.data(), source);
    let result = after(&doc, original.data());

    assert_eq!(pixel(&patch, 0, 0), [0; 4]);
    for y in 0..height {
        for x in 0..width {
            let dx = x.abs_diff(left + side / 2);
            let dy = y.abs_diff(top + side / 2);
            if dx * dx + dy * dy <= 45 * 45 {
                assert_color_near(pixel(&result, x, y), HALO, x, y);
            } else if dx * dx + dy * dy > 49 * 49 {
                assert_eq!(
                    pixel(&result, x, y),
                    pixel(&original, x, y),
                    "at ({x}, {y})"
                );
            }
        }
    }
}

const WIDTH: u32 = 55;

const HEIGHT: u32 = 29;

const CIRCLE: [u8; 4] = [206, 78, 70, 255];

const DESTINATION: [u8; 4] = [77, 118, 155, 255];

fn circle_distance_squared(x: u32, y: u32) -> u32 {
    x.abs_diff(14).pow(2) + y.abs_diff(14).pow(2)
}

fn circle_image() -> Vec<[u8; 4]> {
    let mut rgba = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            rgba.push(if circle_distance_squared(x, y) <= 81 {
                CIRCLE
            } else if x >= 27 {
                DESTINATION
            } else if (5..9).contains(&x) && (5..9).contains(&y) {
                [28, 29, 32, 255]
            } else {
                PANEL
            });
        }
    }
    rgba
}

#[test]
fn removing_a_circle_does_not_change_pixels_outside_the_feathered_silhouette() {
    let rgba = circle_image();
    let doc = document(WIDTH, HEIGHT, rect(5, 5, 19, 19), None);

    let result = after(&doc, rgba.as_flattened());

    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let distance = circle_distance_squared(x, y);
            if distance <= 81 {
                assert_eq!(pixel(&result, x, y), PANEL);
            } else if distance > 121 {
                assert_eq!(
                    pixel(&result, x, y),
                    rgba[(y * WIDTH + x) as usize],
                    "at ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn moving_a_circle_does_not_carry_its_background_corners() {
    let rgba = circle_image();
    let source = rect(5, 5, 19, 19);
    let offset = 27;
    let doc = document(WIDTH, HEIGHT, source, Some(rect(5 + offset, 5, 19, 19)));

    let result = after(&doc, rgba.as_flattened());

    for y in 5..24 {
        for x in 5..24 {
            let distance = circle_distance_squared(x, y);
            if distance <= 81 {
                assert_eq!(pixel(&result, x + offset, y), CIRCLE);
            } else if distance > 121 {
                assert_eq!(pixel(&result, x + offset, y), DESTINATION, "at ({x}, {y})");
            }
        }
    }
}
