use scattershot_core::{Document, Layer, LayerKind, Point, Rect};

use crate::{TextLine, detect_layers};

struct Screenshot {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Screenshot {
    fn new(width: u32, height: u32, background: [u8; 4]) -> Self {
        Self {
            width,
            height,
            rgba: background.repeat((width * height) as usize),
        }
    }

    fn fill(&mut self, [left, top, right, bottom]: [u32; 4], color: [u8; 4]) {
        for y in top..bottom {
            for x in left..right {
                let offset = ((y * self.width + x) * 4) as usize;
                self.rgba[offset..offset + 4].copy_from_slice(&color);
            }
        }
    }

    fn bordered(&mut self, [left, top, right, bottom]: [u32; 4], border: [u8; 4], fill: [u8; 4]) {
        self.fill([left, top, right, bottom], border);
        self.fill([left + 1, top + 1, right - 1, bottom - 1], fill);
    }

    /// Fills every pixel whose center lies within `radius` of `center`.
    fn disc(&mut self, (cx, cy): (u32, u32), radius: u32, color: [u8; 4]) {
        for y in cy - radius..cy + radius {
            for x in cx - radius..cx + radius {
                let (dx, dy) = (x as f32 + 0.5 - cx as f32, y as f32 + 0.5 - cy as f32);
                if dx * dx + dy * dy <= (radius * radius) as f32 {
                    self.fill([x, y, x + 1, y + 1], color);
                }
            }
        }
    }

    fn detect(&self, text: &[TextLine]) -> Document {
        let mut document = Document::new(self.width, self.height);
        document.set_layers(detect_layers(self.width, self.height, &self.rgba, text));
        document
    }
}

fn rect([left, top, right, bottom]: [u32; 4]) -> Rect {
    Rect::from_corners(
        Point::new(left as f32, top as f32),
        Point::new(right as f32, bottom as f32),
    )
}

fn find(layers: &[Layer], expected: [u32; 4]) -> &Layer {
    let expected = rect(expected);
    layers
        .iter()
        .find(|layer| {
            (layer.source.min().x - expected.min().x).abs() <= 1.0
                && (layer.source.min().y - expected.min().y).abs() <= 1.0
                && (layer.source.max().x - expected.max().x).abs() <= 1.0
                && (layer.source.max().y - expected.max().y).abs() <= 1.0
        })
        .unwrap_or_else(|| panic!("missing {expected:?} in {layers:?}"))
}

#[test]
fn detects_nested_bordered_controls_and_not_the_background() {
    let mut shot = Screenshot::new(160, 120, [235, 235, 235, 255]);
    // A one-pixel frame around the screenshot must not select the whole canvas.
    shot.bordered([0, 0, 160, 120], [50, 50, 50, 255], [235, 235, 235, 255]);
    let card = [14, 12, 144, 97];
    let button = [31, 44, 84, 75];
    let icon = [39, 53, 49, 65];
    shot.bordered(card, [190, 190, 190, 255], [250, 250, 250, 255]);
    shot.bordered(button, [65, 65, 65, 255], [200, 0, 0, 255]);
    // The icon and its red background have nearly identical luminance.
    shot.fill(icon, [0, 59, 0, 255]);
    shot.fill([105, 45, 110, 55], [0, 0, 0, 255]);

    let document = shot.detect(&[]);
    let layers = document.layers();
    let card = find(layers, card);
    let button = find(layers, button);
    let icon = find(layers, icon);
    assert_eq!(card.parent, None);
    assert_eq!(button.parent, Some(card.id));
    assert_eq!(icon.parent, Some(button.id));
    assert_eq!(layers.len(), 3, "{layers:?}");
}

#[test]
fn collapses_nested_outlines_that_describe_the_same_control() {
    let mut shot = Screenshot::new(70, 50, [250, 250, 250, 255]);
    let outer = [10, 8, 60, 38];
    shot.fill(outer, [70, 70, 70, 255]);
    shot.fill([12, 10, 58, 36], [220, 220, 220, 255]);

    let document = shot.detect(&[]);
    find(document.layers(), outer);
    assert_eq!(document.layers().len(), 1);
}

#[test]
fn recognized_line_replaces_individual_glyph_outlines() {
    let mut shot = Screenshot::new(130, 80, [255, 255, 255, 255]);
    let button = [12, 16, 112, 64];
    shot.bordered(button, [45, 45, 45, 255], [210, 210, 210, 255]);
    let glyphs = [[31, 34, 37, 44], [42, 34, 48, 44], [53, 34, 59, 44]];
    for glyph in glyphs {
        shot.bordered(glyph, [20, 20, 20, 255], [210, 210, 210, 255]);
    }
    let without_ocr = shot.detect(&[]);
    for glyph in glyphs {
        find(without_ocr.layers(), glyph);
    }

    let line = [32, 34, 58, 43];
    let document = shot.detect(&[TextLine {
        rect: rect(line),
        text: "OOO".into(),
        words: Vec::new(),
    }]);
    let layers = document.layers();
    let text = find(layers, line);
    assert_eq!(
        text.kind,
        LayerKind::Text {
            text: "OOO".into(),
            words: Vec::new()
        }
    );
    assert_eq!(text.source, rect(line));
    assert_eq!(text.parent, Some(find(layers, button).id));
    assert_eq!(layers.len(), 2);
}

#[test]
fn a_high_texture_block_stays_selectable_without_splintering() {
    let mut shot = Screenshot::new(181, 153, [250, 250, 250, 255]);
    let block = [25, 19, 153, 131];
    let mut random = 1_u32;
    for y in block[1]..block[3] {
        for x in block[0]..block[2] {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [r, g, b, _] = random.to_be_bytes();
            shot.fill([x, y, x + 1, y + 1], [r, g, b, 255]);
        }
    }

    let document = shot.detect(&[]);
    find(document.layers(), block);
    assert!(document.layers().len() <= 4, "{:?}", document.layers());
}

#[test]
fn caps_layers_without_discarding_large_controls_or_recognized_text() {
    let mut shot = Screenshot::new(440, 160, [250, 250, 250, 255]);
    for y in 0..10 {
        for x in 0..42 {
            let (left, top) = (x * 10 + 4, y * 10 + 4);
            shot.fill([left, top, left + 6, top + 6], [50, 50, 50, 255]);
        }
    }
    let panel = [10, 115, 415, 150];
    shot.fill(panel, [90, 90, 90, 255]);
    let text = [15, 123, 45, 128];
    let document = shot.detect(&[TextLine {
        rect: rect(text),
        text: "Status".into(),
        words: Vec::new(),
    }]);
    let layers = document.layers();
    assert_eq!(layers.len(), 400);
    assert_eq!(find(layers, text).parent, Some(find(layers, panel).id));
}

#[test]
fn low_contrast_rounded_card_contains_its_bordered_widgets() {
    let mut shot = Screenshot::new(180, 140, [27, 27, 27, 255]);
    let card = [18, 14, 156, 124];
    let radius = 8_u32;
    for y in card[1]..card[3] {
        let from_top = y - card[1];
        let from_bottom = card[3] - 1 - y;
        let corner_y = radius.saturating_sub(from_top.min(from_bottom));
        let inset = (0..radius)
            .find(|&x| (radius - x).pow(2) + corner_y.pow(2) <= radius.pow(2))
            .unwrap_or(radius);
        shot.fill(
            [card[0] + inset, y, card[2] - inset, y + 1],
            [38, 38, 38, 255],
        );
    }
    let first = [31, 36, 110, 57];
    let second = [34, 73, 142, 101];
    for widget in [first, second] {
        shot.bordered(widget, [72, 72, 72, 255], [49, 49, 49, 255]);
    }

    let document = shot.detect(&[]);
    let layers = document.layers();
    let card = find(layers, card);
    assert_eq!(card.kind, LayerKind::Region);
    assert_eq!(find(layers, first).parent, Some(card.id));
    assert_eq!(find(layers, second).parent, Some(card.id));
}

#[test]
fn a_thin_antialiased_wire_does_not_join_two_cards() {
    let mut shot = Screenshot::new(250, 160, [27, 27, 27, 255]);
    let left = [15, 14, 88, 65];
    let right = [153, 89, 230, 145];
    for x in 85..156 {
        let y = 49 + (x - 85) * 5 / 7;
        shot.fill([x, y - 1, x + 1, y + 2], [115, 101, 153, 255]);
        shot.fill([x, y, x + 1, y + 1], [205, 186, 232, 255]);
    }
    shot.bordered(left, [80, 80, 80, 255], [49, 49, 49, 255]);
    shot.bordered(right, [82, 82, 82, 255], [51, 51, 51, 255]);

    let document = shot.detect(&[]);
    let layers = document.layers();
    assert_eq!(find(layers, left).parent, None);
    assert_eq!(find(layers, right).parent, None);
    assert_eq!(layers.len(), 2, "{layers:?}");
}

#[test]
fn a_round_button_is_selectable_down_to_its_center() {
    // A record button: a dark-red halo around a red disc with a black dot,
    // each too large for the edge-density test and with no straight side.
    let mut shot = Screenshot::new(200, 200, [26, 27, 32, 255]);
    let center = (100, 100);
    shot.disc(center, 48, [80, 40, 40, 255]);
    shot.disc(center, 40, [240, 90, 74, 255]);
    shot.disc(center, 16, [24, 24, 28, 255]);

    let document = shot.detect(&[]);
    let layers = document.layers();
    let halo = find(layers, [52, 52, 148, 148]);
    let disc = find(layers, [60, 60, 140, 140]);
    let dot = find(layers, [84, 84, 116, 116]);
    assert_eq!(halo.parent, None);
    assert_eq!(disc.parent, Some(halo.id));
    assert_eq!(dot.parent, Some(disc.id));
}

#[test]
fn an_open_arc_does_not_become_a_layer() {
    // The top half of a large ring: it spans its whole bounding box like a
    // circle does, but encloses nothing.
    let mut shot = Screenshot::new(220, 220, [26, 27, 32, 255]);
    let center = (110, 120);
    shot.disc(center, 90, [205, 186, 232, 255]);
    shot.disc(center, 87, [26, 27, 32, 255]);
    shot.fill([0, 120, 220, 220], [26, 27, 32, 255]);

    let document = shot.detect(&[]);
    assert_eq!(document.layers(), [], "{:?}", document.layers());
}

#[test]
fn a_panel_cut_off_by_the_screenshot_edge_is_still_a_layer() {
    // Cropping often cuts through a panel, leaving no edge on that side.
    let mut shot = Screenshot::new(200, 120, [41, 44, 51, 255]);
    let at_left = [0, 20, 120, 70];
    let in_corner = [150, 80, 200, 120];
    shot.fill(at_left, [16, 18, 22, 255]);
    shot.fill(in_corner, [16, 18, 22, 255]);

    let document = shot.detect(&[]);
    let layers = document.layers();
    find(layers, at_left);
    find(layers, in_corner);
}

/// A shadcn/ui stat card at 2×: a 2 px border barely darker than its
/// gradient fill, and a soft shadow that leaves gaps in the edges of its
/// round corners.
#[test]
fn a_soft_shadowed_card_with_round_corners_is_a_layer() {
    let card = image::load_from_memory(include_bytes!("../tests/fixtures/stat-card.png"))
        .unwrap()
        .into_rgba8();
    let layers = detect_layers(card.width(), card.height(), card.as_raw(), &[]);
    find(&layers, [24, 20, 944, 388]);
}

/// The same card after a half-pixel resample, as when a browser scales an
/// image of it or a capture lands between device pixels. Its faint border
/// spreads over two rows and columns at half the contrast.
#[test]
fn a_card_whose_faint_border_was_resampled_is_still_a_layer() {
    let card = image::load_from_memory(include_bytes!("../tests/fixtures/stat-card.png"))
        .unwrap()
        .into_rgba8();
    let (width, height) = card.dimensions();
    let resampled = image::RgbaImage::from_fn(width - 1, height - 1, |x, y| {
        let mut sum = [0u32; 4];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            for (total, channel) in sum.iter_mut().zip(card.get_pixel(x + dx, y + dy).0) {
                *total += u32::from(channel);
            }
        }
        image::Rgba(sum.map(|total| ((total + 2) / 4) as u8))
    });
    let layers = detect_layers(
        resampled.width(),
        resampled.height(),
        resampled.as_raw(),
        &[],
    );
    find(&layers, [24, 20, 944, 388]);
}

/// A title bar cropped at both sides: a light strip under a dark one, ended
/// by a thin rule, with window buttons in it. Its sides were cut off, so
/// only its top and bottom show where it is.
#[test]
fn a_strip_crossing_the_whole_screenshot_holds_its_controls() {
    let mut shot = Screenshot::new(300, 120, [255, 255, 255, 255]);
    let strip = [0, 24, 300, 72];
    shot.fill([0, 0, 300, 24], [75, 75, 75, 255]);
    shot.fill([0, 24, 300, 70], [250, 250, 250, 255]);
    shot.fill([0, 70, 300, 72], [230, 230, 230, 255]);
    let buttons = [
        ((210, 48), [224, 108, 96, 255]),
        ((240, 48), [240, 196, 96, 255]),
        ((270, 48), [120, 196, 96, 255]),
    ];
    for (center, color) in buttons {
        shot.disc(center, 10, color);
    }

    let document = shot.detect(&[]);
    let layers = document.layers();
    let strip = find(layers, strip);
    for ((x, y), _) in buttons {
        let button = find(layers, [x - 10, y - 10, x + 10, y + 10]);
        assert_eq!(button.parent, Some(strip.id));
    }
}
