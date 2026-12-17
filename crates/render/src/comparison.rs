use scattershot_core::{Color, Document, Point, Rect, change_label};
use tiny_skia::{IntRect, PathBuilder, Pixmap, Stroke, StrokeDash, Transform};

use crate::composite::stamp;
use crate::layers::{after_stamps, draw_stamps, split_top_marks};
use crate::pixels::{Screenshot, copy_pixels};
use crate::sprite::{label, paint};
use crate::text::{self, TextFace};

pub const CHANGE_COLOR: Color = Color::rgb(0, 125, 126);

const GUTTER: u32 = 12;

const HEADING_HEIGHT: u32 = 24;

/// Exports the visible frame. With visible layer edits, shows before and after
/// panels with matching change chips. The top marks go over the after chips.
pub fn output(document: &Document, rgba: &[u8]) -> Pixmap {
    let image = Screenshot::new(document.width(), document.height(), rgba);
    let frame = document.frame();
    let origin = frame.min();
    let (width, height) = crate::pixels::size(frame);
    let mut changes = document.framed_changes().peekable();
    if changes.peek().is_none() {
        if document.changes().next().is_none() {
            if document.annotations().is_empty() {
                return image.crop(origin.x as u32, origin.y as u32, width, height);
            }
            return crop_panel(crate::composite(document, rgba), document.crop());
        }
        let rendered = crate::layers::render_stamps(document, rgba, &after_stamps(document));
        return crop_panel(rendered, document.crop());
    }
    let mut before = image.crop(origin.x as u32, origin.y as u32, width, height);
    let before_frame = frame.translate(-origin.x, -origin.y);
    let stamps = after_stamps(document);
    let (under, top) = split_top_marks(&stamps);
    let mut after = image.pixmap();
    draw_stamps(&mut after, image, under);
    let dash = Stroke {
        width: 2.0,
        dash: StrokeDash::new(vec![5.0, 3.0], 0.0),
        ..Stroke::default()
    };
    for (index, (layer, edit)) in changes.enumerate() {
        let chip = label(&change_label(index), 12.0, Color::WHITE, CHANGE_COLOR)
            .expect("change labels are nonblank and fit in a chip");
        if frame.overlaps(layer.source) {
            mark(
                &mut before,
                layer.source.translate(-origin.x, -origin.y),
                before_frame,
                &chip,
                &dash,
            );
        }
        if !edit.removed && frame.overlaps(edit.target) {
            mark(&mut after, edit.target, frame, &chip, &dash);
        }
    }
    draw_stamps(&mut after, image, top);
    compare(&before, &crop_panel(after, document.crop()))
}

fn crop_panel(panel: Pixmap, crop: Option<Rect>) -> Pixmap {
    let Some(crop) = crop else {
        return panel;
    };
    let origin = crop.min();
    let (width, height) = crate::pixels::size(crop);
    let bounds = IntRect::from_xywh(origin.x as i32, origin.y as i32, width, height)
        .expect("the crop is a positive rectangle");
    panel
        .clone_rect(bounds)
        .expect("the crop is inside the panel")
}

fn mark(panel: &mut Pixmap, rect: Rect, frame: Rect, chip: &Pixmap, dash: &Stroke) {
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
    let first = frame.min();
    let last_x = (frame.max().x - chip.width() as f32).max(first.x);
    let last_y = (frame.max().y - chip.height() as f32).max(first.y);
    let x = min.x.clamp(first.x, last_x);
    let above = min.y - chip.height() as f32 - 2.0;
    let below = max.y + 2.0;
    let y = if above >= first.y {
        above.min(last_y)
    } else if below <= last_y {
        below.max(first.y)
    } else {
        min.y.clamp(first.y, last_y)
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
