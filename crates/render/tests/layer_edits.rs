use scattershot_core::{
    Color, Document, Layer, LayerEdit, LayerId, LayerKind, Point, Rect, Shape, Style, WordSpan,
};
use scattershot_render::{
    CHANGE_COLOR, Pixmap, after, background_patch, composite, output, retyped_runs, retyped_text,
    retyped_text_placement,
};

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect::from_corners(
        Point::new(x as f32, y as f32),
        Point::new((x + width) as f32, (y + height) as f32),
    )
}

fn pixel(image: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let color = image.pixel(x, y).unwrap().demultiply();
    [color.red(), color.green(), color.blue(), color.alpha()]
}

fn edited_document(width: u32, height: u32, source: Rect, target: Rect) -> Document {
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
            target,
            text: None,
            removed: false,
        },
    );
    document
}

#[test]
fn fills_a_flat_background_without_sampling_the_button() {
    let background = [52, 97, 150, 255];
    let mut rgba = [background; 8 * 6];
    for row in rgba.as_chunks_mut::<8>().0.iter_mut().take(4) {
        row[..3].fill([255, 0, 0, 255]);
    }

    let patch = background_patch(8, 6, rgba.as_flattened(), rect(0, 0, 3, 4));

    assert_eq!(patch.data(), background.repeat(3 * 4));
}

#[test]
fn a_thin_wire_across_a_flat_background_does_not_streak_the_patch() {
    let background = [27, 27, 27, 255];
    let mut rgba = [background; 24 * 20];
    rgba.as_chunks_mut::<24>().0[8..10].fill([[134, 52, 180, 255]; 24]);
    for row in &mut rgba.as_chunks_mut::<24>().0[4..16] {
        row[4..20].fill([52, 97, 150, 255]);
    }

    let patch = background_patch(24, 20, rgba.as_flattened(), rect(4, 4, 16, 12));

    assert!(
        patch
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|&pixel| pixel == background)
    );
}

#[test]
fn panels_touching_the_ring_do_not_turn_a_crossing_wire_into_a_streak() {
    let canvas = [27, 27, 27, 255];
    let mut rgba = [canvas; 24 * 24];
    let rows = rgba.as_chunks_mut::<24>().0;
    rows[1][8..10].fill([134, 52, 180, 255]);
    for row in &mut rows[2..22] {
        row[2..22].fill([64, 83, 106, 255]);
    }
    for row in &mut rows[2..15] {
        row[..2].fill([62, 62, 62, 255]);
        row[22..].fill([112, 112, 112, 255]);
    }

    let patch = background_patch(24, 24, rgba.as_flattened(), rect(2, 2, 20, 20));

    assert!(
        patch
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|&pixel| pixel == canvas)
    );
}

#[test]
fn interpolates_a_gradient_from_the_available_opposite_edges() {
    let mut rgba = [[0; 4]; 10 * 4];
    for row in rgba.as_chunks_mut::<10>().0 {
        for (x, color) in row.iter_mut().enumerate() {
            *color = [20 * x as u8, 40, 160, 255];
        }
        row[3..7].fill([255, 0, 0, 255]);
    }

    let patch = background_patch(10, 4, rgba.as_flattened(), rect(3, 0, 4, 4));

    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(pixel(&patch, x, y), [20 * (x as u8 + 3), 40, 160, 255]);
        }
    }
}

#[test]
fn preserves_a_gradient_inside_the_image() {
    let mut rgba = [[0; 4]; 10 * 6];
    for (y, row) in rgba.as_chunks_mut::<10>().0.iter_mut().enumerate() {
        for (x, color) in row.iter_mut().enumerate() {
            *color = [20 * x as u8, 9 * y as u8, 160, 255];
        }
        if (1..5).contains(&y) {
            row[3..7].fill([255, 0, 0, 255]);
        }
    }

    let patch = background_patch(10, 6, rgba.as_flattened(), rect(3, 1, 4, 4));

    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(
                pixel(&patch, x, y),
                [20 * (x as u8 + 3), 9 * (y as u8 + 1), 160, 255],
            );
        }
    }
}

#[test]
fn moving_a_button_restores_its_background_and_copies_its_pixels() {
    let background = [20, 50, 80, 255];
    let button = [180, 214, 36, 255];
    let mut rgba = [background; 12 * 6];
    for row in rgba.as_chunks_mut::<12>().0.iter_mut().skip(1).take(2) {
        row[2..5].fill(button);
    }
    let document = edited_document(12, 6, rect(2, 1, 3, 2), rect(7, 2, 3, 2));

    let result = after(&document, rgba.as_flattened());

    for y in 0..6 {
        for x in 0..12 {
            let expected = if (7..10).contains(&x) && (2..4).contains(&y) {
                button
            } else {
                background
            };
            assert_eq!(pixel(&result, x, y), expected);
        }
    }
}

#[test]
fn pasted_copies_keep_the_original_and_draw_on_top_in_paste_order() {
    let original = rect(2, 1, 3, 2);
    let moved = rect(3, 4, 3, 2);
    let mut document = Document::new(12, 6);
    document.set_layers(vec![
        Layer {
            id: LayerId(0),
            source: original,
            kind: LayerKind::Region,
            parent: None,
        },
        Layer {
            id: LayerId(1),
            source: moved,
            kind: LayerKind::Region,
            parent: None,
        },
    ]);
    document.paste(LayerId(0), rect(7, 2, 3, 2));
    document.paste(LayerId(1), rect(9, 2, 3, 2));
    document.set_edit(
        LayerId(1),
        LayerEdit {
            target: rect(6, 2, 3, 2),
            text: None,
            removed: false,
        },
    );
    let background = [255; 4];
    let red = [160, 32, 46, 255];
    let green = [17, 193, 108, 255];
    let mut rgba = [background; 12 * 6];
    for row in &mut rgba.as_chunks_mut::<12>().0[1..3] {
        row[2..5].fill(red);
    }
    for row in &mut rgba.as_chunks_mut::<12>().0[4..6] {
        row[3..6].fill(green);
    }

    let result = after(&document, rgba.as_flattened());

    for y in 0..6 {
        for x in 0..12 {
            let expected = match (x, y) {
                (2..=4, 1..=2) | (7..=8, 2..=3) => red,
                (6 | 9..=11, 2..=3) => green,
                _ => background,
            };
            assert_eq!(pixel(&result, x, y), expected, "pixel ({x}, {y})");
        }
    }
}

#[test]
fn a_retyped_copy_draws_replacement_text_without_erasing_the_original() {
    let background = [220, 200, 180, 255];
    let ink = [35, 70, 150, 255];
    let mut rgba = [background; 30 * 14];
    for row in &mut rgba.as_chunks_mut::<30>().0[4..10] {
        row[3..6].fill(ink);
    }
    let mut document = Document::new(30, 14);
    document.set_layers(vec![Layer {
        id: LayerId(0),
        source: rect(2, 2, 10, 10),
        kind: LayerKind::Text {
            text: "I".into(),
            words: Vec::new(),
        },
        parent: None,
    }]);
    let target = rect(16, 1, 12, 12);
    let copy = document.paste(LayerId(0), target);
    document.set_edit(
        copy,
        LayerEdit {
            target,
            text: Some("M".into()),
            removed: false,
        },
    );

    let result = after(&document, rgba.as_flattened());

    let replacement = retyped_text(
        30,
        14,
        rgba.as_flattened(),
        document.layer(copy).unwrap(),
        "M",
        target,
    );
    for y in 0..12 {
        for x in 0..12 {
            assert_eq!(pixel(&result, x + 16, y + 1), pixel(&replacement, x, y));
        }
    }
    for y in 2..12 {
        for x in 2..12 {
            assert_eq!(pixel(&result, x, y), rgba[(y * 30 + x) as usize]);
        }
    }
}

#[test]
fn swapping_sibling_layers_preserves_both_at_their_targets() {
    let first = rect(2, 2, 3, 2);
    let second = rect(8, 2, 3, 2);
    let mut document = Document::new(14, 6);
    document.set_layers(vec![
        Layer {
            id: LayerId(0),
            source: first,
            kind: LayerKind::Region,
            parent: None,
        },
        Layer {
            id: LayerId(1),
            source: second,
            kind: LayerKind::Region,
            parent: None,
        },
    ]);
    document.set_edit(
        LayerId(0),
        LayerEdit {
            target: second,
            text: None,
            removed: false,
        },
    );
    document.set_edit(
        LayerId(1),
        LayerEdit {
            target: first,
            text: None,
            removed: false,
        },
    );
    let red = [160, 32, 46, 255];
    let green = [17, 193, 108, 255];
    let mut rgba = [[255; 4]; 14 * 6];
    for row in &mut rgba.as_chunks_mut::<14>().0[2..4] {
        row[2..5].fill(red);
        row[8..11].fill(green);
    }

    let result = after(&document, rgba.as_flattened());

    for y in 2..4 {
        assert!((2..5).all(|x| pixel(&result, x, y) == green));
        assert!((8..11).all(|x| pixel(&result, x, y) == red));
    }
}

#[test]
fn scaling_a_layer_fills_its_target_with_bilinear_samples() {
    let background = [255; 4];
    let dark = [0, 0, 0, 255];
    let light = [200, 200, 200, 255];
    let mut rgba = [background; 10 * 9];
    for row in rgba.as_chunks_mut::<10>().0.iter_mut().skip(1).take(2) {
        row[1..3].copy_from_slice(&[dark, light]);
    }
    let document = edited_document(10, 9, rect(1, 1, 2, 2), rect(4, 4, 4, 4));

    let result = after(&document, rgba.as_flattened());

    for y in 4..8 {
        assert_eq!(pixel(&result, 3, y), background);
        assert_eq!(pixel(&result, 4, y), dark);
        assert_eq!(pixel(&result, 5, y), [50, 50, 50, 255]);
        assert_eq!(pixel(&result, 6, y), [150, 150, 150, 255]);
        assert_eq!(pixel(&result, 7, y), light);
        assert_eq!(pixel(&result, 8, y), background);
    }
    assert_eq!(pixel(&result, 5, 3), background);
    assert_eq!(pixel(&result, 5, 8), background);
}

#[test]
fn retyped_text_uses_the_source_ink_and_target_dimensions() {
    let background = [220, 200, 180, 255];
    let ink = [35, 70, 150, 255];
    let mut rgba = [background; 20 * 14];
    for row in rgba.as_chunks_mut::<20>().0.iter_mut().skip(4).take(6) {
        row[3..6].fill(ink);
    }
    let layer = Layer {
        id: LayerId(0),
        source: rect(2, 2, 10, 10),
        kind: LayerKind::Text {
            text: "I".into(),
            words: Vec::new(),
        },
        parent: None,
    };

    let result = retyped_text(20, 14, rgba.as_flattened(), &layer, "M", rect(0, 0, 8, 14));

    assert_eq!((result.width(), result.height()), (8, 14));
    assert!((0..14).any(|y| (0..8).any(|x| pixel(&result, x, y) == ink)));
    assert!((0..8).all(|x| pixel(&result, x, 0) == background));
    assert!((0..8).all(|x| pixel(&result, x, 13) == background));
}

#[test]
fn output_without_edits_is_identical_to_the_annotated_screenshot() {
    let mut document = Document::new(40, 32);
    document.add(
        Style {
            color: Color::BLACK,
            size: 2.0,
        },
        Shape::Rect {
            rect: rect(4, 4, 24, 18),
            filled: false,
        },
    );
    let rgba = [200; 40 * 32 * 4];

    assert_eq!(output(&document, &rgba), composite(&document, &rgba));
}

#[test]
fn comparison_stacks_wide_images_and_sets_tall_images_side_by_side() {
    let marker = [
        CHANGE_COLOR.r,
        CHANGE_COLOR.g,
        CHANGE_COLOR.b,
        CHANGE_COLOR.a,
    ];
    let background = [236, 236, 236, 255];
    let button = [180, 44, 51, 255];
    for (width, height) in [(240, 80), (80, 240)] {
        let mut rgba = vec![background; (width * height) as usize];
        for row in rgba.chunks_exact_mut(width as usize).skip(32).take(16) {
            row[8..24].fill(button);
        }
        let document = edited_document(width, height, rect(8, 32, 16, 16), rect(40, 32, 16, 16));

        let result = output(&document, rgba.as_flattened());
        let first_y = if width > height {
            assert_eq!(result.width(), width);
            let after_y = result.height() - height;
            assert!(after_y > height);
            (0..after_y - height)
                .find(|&y| pixel(&result, 0, y) == background)
                .unwrap()
        } else {
            assert!(result.width() > width * 2);
            assert!(result.height() > height);
            result.height() - height
        };
        let (after_x, after_y) = if width > height {
            (0, result.height() - height)
        } else {
            (result.width() - width, first_y)
        };

        assert_eq!(pixel(&result, 16, first_y + 40), button);
        assert_eq!(pixel(&result, 48, first_y + 40), background);
        assert_eq!(pixel(&result, after_x + 16, after_y + 40), background);
        assert_eq!(pixel(&result, after_x + 48, after_y + 40), button);
        assert!((8..24).any(|x| pixel(&result, x, first_y + 32) == marker));
        assert!((40..56).any(|x| pixel(&result, after_x + x, after_y + 32) == marker));
    }
}

#[test]
fn comparison_marks_removal_only_on_the_before_panel_and_keeps_alpha() {
    let width = 80;
    let height = 240;
    let source = rect(8, 32, 16, 16);
    let mut document = edited_document(width, height, source, rect(40, 32, 16, 16));
    document.set_edit(
        LayerId(0),
        LayerEdit {
            target: source,
            text: None,
            removed: true,
        },
    );
    let transparent = [0; 4];
    let mut rgba = vec![transparent; (width * height) as usize];
    for row in rgba.chunks_exact_mut(width as usize).skip(32).take(16) {
        row[8..24].fill([180, 44, 51, 255]);
    }

    let result = output(&document, rgba.as_flattened());
    let after_x = result.width() - width;
    let heading_height = result.height() - height;
    let marker = [
        CHANGE_COLOR.r,
        CHANGE_COLOR.g,
        CHANGE_COLOR.b,
        CHANGE_COLOR.a,
    ];

    assert_eq!(pixel(&result, 0, heading_height), transparent);
    assert!((8..24).any(|x| pixel(&result, x, heading_height + 32) == marker));
    for y in heading_height..result.height() {
        assert!((after_x..result.width()).all(|x| pixel(&result, x, y) == transparent));
    }
}

#[test]
fn comparison_draws_marks_on_the_after_panel_only() {
    // Marks are drawn on the edited view in the editor, so they describe the
    // after image; on the before panel they would also hide change chips.
    let (width, height) = (40, 80);
    let background = [236, 236, 236, 255];
    let rgba = vec![background; (width * height) as usize];
    let mut document = edited_document(width, height, rect(4, 4, 8, 8), rect(24, 4, 8, 8));
    document.add(
        Style {
            color: Color::BLACK,
            size: 2.0,
        },
        Shape::Rect {
            rect: rect(4, 40, 30, 30),
            filled: false,
        },
    );

    let result = output(&document, rgba.as_flattened());

    // Tall images sit side by side, each below a heading.
    let (heading, after_x) = (24, width + 12);
    let box_left = (4, heading + 55);
    assert_eq!(pixel(&result, box_left.0, box_left.1), background);
    assert_eq!(
        pixel(&result, after_x + box_left.0, box_left.1),
        [0, 0, 0, 255]
    );
}

const IMAGE_WIDTH: u32 = 220;
const IMAGE_HEIGHT: u32 = 30;
const LINE: (u32, u32) = (10, 5);

/// A dark screenshot with one line of three "words", each a block of
/// distinct ink columns, as Vision reported "==> Removing App" with its
/// arrow misread as "→". Word columns are in screenshot pixels.
fn misread_line() -> (Vec<[u8; 4]>, Layer) {
    let background = [40, 40, 40, 255];
    let width = IMAGE_WIDTH as usize;
    let mut rgba = vec![background; width * IMAGE_HEIGHT as usize];
    for (left, right, shade) in [(14, 40, 200), (50, 140, 150), (152, 190, 250)] {
        for y in 10..20 {
            for x in (left..right).step_by(2) {
                rgba[y * width + x] = [shade, 255 - shade, 90, 255];
            }
        }
    }
    let layer = Layer {
        id: LayerId(0),
        source: rect(LINE.0, LINE.1, 200, 20),
        kind: LayerKind::Text {
            text: "→ Removing App".into(),
            words: [(14.0, 40.0), (50.0, 140.0), (152.0, 190.0)]
                .map(|(left, right)| WordSpan { left, right })
                .into(),
        },
        parent: None,
    };
    (rgba, layer)
}

/// Whether `count` columns of the patch from `at` hold the screenshot's
/// columns from `from`, over the line's rows.
fn same_columns(patch: &Pixmap, at: u32, rgba: &[[u8; 4]], from: u32, count: u32) -> bool {
    (0..20).all(|y| {
        (0..count).all(|x| {
            pixel(patch, at + x, y) == rgba[((y + LINE.1) * IMAGE_WIDTH + from + x) as usize]
        })
    })
}

#[test]
fn retyping_one_word_keeps_the_original_pixels_of_the_words_around_it() {
    let (rgba, layer) = misread_line();
    let target = layer.source;

    let result = retyped_text(
        IMAGE_WIDTH,
        IMAGE_HEIGHT,
        rgba.as_flattened(),
        &layer,
        "→ Removed App",
        target,
    );

    // The misread arrow keeps its pixels instead of being drawn as "→".
    assert!(same_columns(&result, 0, &rgba, 10, 30));
    // "App" keeps its pixels too, wherever the new middle word left it.
    let placement = retyped_text_placement(
        IMAGE_WIDTH,
        IMAGE_HEIGHT,
        rgba.as_flattened(),
        &layer,
        target,
    );
    let runs = retyped_runs(&layer, "→ Removed App", target, placement);
    let last = runs.last().unwrap();
    assert_eq!(last.text, "→ Removed ".len().."→ Removed App".len());
    let at = last.left as u32;
    assert!(at + 58 <= 200, "App stays inside the layer");
    assert!(same_columns(&result, at, &rgba, 152, 58));
}

#[test]
fn kept_words_keep_their_pixels_when_the_target_grows() {
    let (rgba, layer) = misread_line();
    let target = rect(LINE.0, LINE.1, 270, 20);
    let result = retyped_text(
        IMAGE_WIDTH,
        IMAGE_HEIGHT,
        rgba.as_flattened(),
        &layer,
        "→ Removed App",
        target,
    );

    assert!(same_columns(&result, 0, &rgba, 10, 30));
    assert!((0..=210).any(|at| same_columns(&result, at, &rgba, 152, 58)));
}

#[test]
fn appending_a_word_keeps_every_original_word() {
    let (rgba, layer) = misread_line();
    let text = "→ Removing App now";

    let result = retyped_text(
        IMAGE_WIDTH,
        IMAGE_HEIGHT,
        rgba.as_flattened(),
        &layer,
        text,
        layer.source,
    );

    assert!(same_columns(&result, 0, &rgba, 10, 180));
}

#[test]
fn retyped_runs_cover_the_whole_replacement_in_order() {
    let (rgba, layer) = misread_line();
    let placement = retyped_text_placement(
        IMAGE_WIDTH,
        IMAGE_HEIGHT,
        rgba.as_flattened(),
        &layer,
        layer.source,
    );
    for text in [
        "→ Removed App",
        "Removed App",
        "→ Removing",
        "→ Removing App now",
        "→ App",
        "Totally different",
        "  ",
        "→ Removing App",
    ] {
        let mut end = (0, 0.0f32);
        for run in &retyped_runs(&layer, text, layer.source, placement) {
            // Kept pixels start on a whole column.
            assert_eq!(run.text.start, end.0, "{text:?}");
            assert!((run.left - end.1).abs() <= 0.5, "{text:?}");
            assert!(run.right >= run.left, "{text:?}");
            end = (run.text.end, run.right);
        }
        assert_eq!(end.0, text.len(), "{text:?}");
    }
}

/// A white card on grey holding a dark mark and a red one, both stand-ins
/// for labels.
#[test]
fn moving_or_removing_a_label_inside_a_pasted_card_clears_its_place_in_the_copy() {
    const WIDTH: usize = 60;
    let (grey, white) = ([200, 200, 200, 255], [255, 255, 255, 255]);
    let (dark, red) = ([20, 20, 20, 255], [220, 30, 30, 255]);
    let mut rgba = [grey; WIDTH * 24];
    for (row, pixels) in rgba.as_chunks_mut::<WIDTH>().0.iter_mut().enumerate() {
        if (2..22).contains(&row) {
            pixels[2..22].fill(white);
        }
        if (5..9).contains(&row) {
            pixels[5..9].fill(dark);
        }
        if (13..17).contains(&row) {
            pixels[13..17].fill(red);
        }
    }
    let region = |id, parent, source| Layer {
        id: LayerId(id),
        source,
        kind: LayerKind::Region,
        parent,
    };
    let mut document = Document::new(WIDTH as u32, 24);
    document.set_layers(vec![
        region(0, None, rect(2, 2, 20, 20)),
        region(1, Some(LayerId(0)), rect(5, 5, 4, 4)),
        region(2, Some(LayerId(0)), rect(13, 13, 4, 4)),
    ]);
    document.paste(LayerId(0), rect(32, 2, 20, 20));
    let copy_of = |document: &Document, original: u32| {
        let source = document.layer(LayerId(original)).unwrap().source;
        let copy = document.copies().iter().find(|copy| copy.source == source);
        copy.unwrap().id
    };
    let (dark_copy, red_copy) = (copy_of(&document, 1), copy_of(&document, 2));
    document.set_edit(
        dark_copy,
        LayerEdit {
            target: rect(40, 5, 4, 4),
            text: None,
            removed: false,
        },
    );
    let removed = LayerEdit {
        removed: true,
        ..document.edit(red_copy).unwrap().clone()
    };
    document.set_edit(red_copy, removed);

    let result = after(&document, rgba.as_flattened());

    assert_eq!(pixel(&result, 36, 6), white, "the dark mark left its place");
    assert_eq!(pixel(&result, 41, 6), dark, "the dark mark moved");
    assert_eq!(pixel(&result, 44, 14), white, "the red mark was removed");
    assert_eq!(pixel(&result, 6, 6), dark, "the original card is untouched");
    assert_eq!(
        pixel(&result, 14, 14),
        red,
        "the original card is untouched"
    );
}

/// The same card and marks, with the card moved instead of copied.
#[test]
fn moving_or_removing_a_label_inside_a_moved_card_clears_its_place_where_the_card_went() {
    const WIDTH: usize = 60;
    let (grey, white) = ([200, 200, 200, 255], [255, 255, 255, 255]);
    let (dark, red) = ([20, 20, 20, 255], [220, 30, 30, 255]);
    let mut rgba = [grey; WIDTH * 24];
    for (row, pixels) in rgba.as_chunks_mut::<WIDTH>().0.iter_mut().enumerate() {
        if (2..22).contains(&row) {
            pixels[2..22].fill(white);
        }
        if (5..9).contains(&row) {
            pixels[5..9].fill(dark);
        }
        if (13..17).contains(&row) {
            pixels[13..17].fill(red);
        }
    }
    let region = |id, parent, source| Layer {
        id: LayerId(id),
        source,
        kind: LayerKind::Region,
        parent,
    };
    let mut document = Document::new(WIDTH as u32, 24);
    document.set_layers(vec![
        region(0, None, rect(2, 2, 20, 20)),
        region(1, Some(LayerId(0)), rect(5, 5, 4, 4)),
        region(2, Some(LayerId(0)), rect(13, 13, 4, 4)),
    ]);
    document.set_edit(
        LayerId(0),
        LayerEdit {
            target: rect(32, 2, 20, 20),
            text: None,
            removed: false,
        },
    );
    document.set_edit(
        LayerId(1),
        LayerEdit {
            target: rect(40, 5, 4, 4),
            text: None,
            removed: false,
        },
    );
    let removed = LayerEdit {
        removed: true,
        ..LayerEdit::unchanged(document.layer(LayerId(2)).unwrap())
    };
    document.set_edit(LayerId(2), removed);

    let result = after(&document, rgba.as_flattened());

    assert_eq!(pixel(&result, 36, 6), white, "the dark mark left its place");
    assert_eq!(pixel(&result, 41, 6), dark, "the dark mark moved");
    assert_eq!(pixel(&result, 44, 14), white, "the red mark was removed");
    assert_eq!(pixel(&result, 6, 6), grey, "the card left its place");
    assert_eq!(pixel(&result, 14, 14), grey, "the card left its place");
}
