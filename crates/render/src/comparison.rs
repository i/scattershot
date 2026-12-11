use scattershot_core::{Color, Document, Point, Rect, change_label};
use tiny_skia::{PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

use crate::composite::stamp;
use crate::layers::{after_stamps, draw_stamps, split_top_marks};
use crate::pixels::{Screenshot, copy_pixels};
use crate::sprite::{label, paint};
use crate::text::{self, TextFace};

pub const CHANGE_COLOR: Color = Color::rgb(0, 125, 126);

const GUTTER: u32 = 12;

const HEADING_HEIGHT: u32 = 24;

/// Without layer edits, preserves the original annotated export. With edits,
/// shows the original beside the edited screenshot with matching change
/// chips. The user's marks go on the after panel, where the editor showed
/// them, and over the chips so a chip never hides what the user wrote.
pub fn output(document: &Document, rgba: &[u8]) -> Pixmap {
    if document.changes().next().is_none() {
        return crate::composite(document, rgba);
    }
    let image = Screenshot::new(document.width(), document.height(), rgba);
    let mut before = image.pixmap();
    let stamps = after_stamps(document);
    let (under, top) = split_top_marks(&stamps);
    let mut after = image.pixmap();
    draw_stamps(&mut after, image, under);
    let dash = Stroke {
        width: 2.0,
        dash: StrokeDash::new(vec![5.0, 3.0], 0.0),
        ..Stroke::default()
    };
    for (index, (layer, edit)) in document.changes().enumerate() {
        let chip = label(&change_label(index), 12.0, Color::WHITE, CHANGE_COLOR)
            .expect("change labels are nonblank and fit in a chip");
        mark(&mut before, layer.source, &chip, &dash);
        if !edit.removed {
            mark(&mut after, edit.target, &chip, &dash);
        }
    }
    draw_stamps(&mut after, image, top);
    compare(&before, &after)
}

fn mark(panel: &mut Pixmap, rect: Rect, chip: &Pixmap, dash: &Stroke) {
    let min = rect.min();
    let max = rect.max();
    // Keep the outline visible even on layers touching the screenshot edge.
    let inset = 1.0f32.min(rect.width().min(rect.height()) / 4.0);
    let bounds =
        tiny_skia::Rect::from_ltrb(min.x + inset, min.y + inset, max.x - inset, max.y - inset)
            .expect("layers have positive size");
    panel.stroke_path(
        &PathBuilder::from_rect(bounds),
        &paint(CHANGE_COLOR),
        dash,
        Transform::identity(),
        None,
    );
    let x = min
        .x
        .clamp(0.0, panel.width().saturating_sub(chip.width()) as f32);
    let above = min.y - chip.height() as f32 - 2.0;
    let below = max.y + 2.0;
    let last_y = panel.height().saturating_sub(chip.height()) as f32;
    let y = if above >= 0.0 {
        above.min(last_y)
    } else if below <= last_y {
        below.max(0.0)
    } else {
        min.y.clamp(0.0, last_y)
    };
    stamp(panel, chip, Point::new(x, y));
}

fn compare(before: &Pixmap, after: &Pixmap) -> Pixmap {
    let width = before.width();
    let panel_height = before.height() + HEADING_HEIGHT;
    let horizontal = (width * 2 + GUTTER, panel_height);
    let vertical = (width, panel_height * 2 + GUTTER);
    let aspect =
        |(width, height): (u32, u32)| (u64::from(width.max(height)), u64::from(width.min(height)));
    let (horizontal_long, horizontal_short) = aspect(horizontal);
    let (vertical_long, vertical_short) = aspect(vertical);
    let (size, after_x, after_y) =
        if horizontal_long * vertical_short <= vertical_long * horizontal_short {
            (horizontal, width + GUTTER, 0)
        } else {
            (vertical, 0, panel_height + GUTTER)
        };
    let mut result = Pixmap::new(size.0, size.1).expect("comparison dimensions fit a pixmap");
    result.fill(tiny_skia::Color::from_rgba8(242, 243, 245, 255));
    panel(&mut result, before, 0, 0, "Before");
    panel(&mut result, after, after_x, after_y, "After");
    result
}

fn panel(result: &mut Pixmap, image: &Pixmap, x: u32, y: u32, heading: &str) {
    let mut block = text::layout(heading, 14.0, TextFace::SemiBold);
    let padding = 8.0f32.min(image.width() as f32 / 8.0);
    let available = image.width() as f32 - padding * 2.0;
    if block.size.width > available {
        block = text::layout(
            heading,
            14.0 * available / block.size.width,
            TextFace::SemiBold,
        );
    }
    text::draw(
        &block,
        result,
        x as f32 + padding,
        y as f32 + (HEADING_HEIGHT as f32 - block.size.height) / 2.0,
        Color::rgb(40, 42, 46),
    );
    copy_pixels(result, image, x as i32, (y + HEADING_HEIGHT) as i32);
}
