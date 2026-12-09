//! The text-bearing pieces of a mark, each rasterized on its own so the editor
//! can cache it as a texture and the exporter can stamp it onto the image.

use scattershot_core::{Color, Size, Style};
use tiny_skia::{FillRule, IntSize, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::text;

/// Free text in the mark's color on a backdrop that contrasts with it, so it
/// stays legible over any screenshot. `None` for blank text.
pub fn text_label(text: &str, style: &Style) -> Option<Pixmap> {
    label(
        text,
        style.text_px(),
        None,
        style.color,
        style.color.contrasting().with_alpha(225),
    )
}

/// The padded sprite dimensions in whole image pixels, without rasterizing.
/// Like `text_label`, returns `None` for blank text.
pub fn text_label_size(text: &str, style: &Style) -> Option<Size> {
    LabelLayout::new(text, style.text_px(), None).map(|layout| layout.size)
}

/// A note's comment in a chip of the mark's color. Wraps at about forty
/// characters so a long comment does not cover the whole screenshot.
pub fn note_label(comment: &str, style: &Style) -> Option<Pixmap> {
    let px = style.note_text_px();
    label(
        comment.trim(),
        px,
        Some(px * 22.0),
        style.color.contrasting(),
        style.color,
    )
}

/// The numbered disc that marks a note's anchor, ringed in the contrasting
/// color so it shows on top of its own color.
pub fn badge(number: u32, style: &Style) -> Pixmap {
    let radius = style.badge_radius();
    let ring = (style.size * 0.5).max(1.0);
    let side = ((radius + ring) * 2.0).ceil();
    let mut pixmap = Pixmap::new(side as u32, side as u32).expect("a badge has a positive size");
    let center = side / 2.0;
    let disc =
        PathBuilder::from_circle(center, center, radius).expect("a badge has a positive radius");

    pixmap.fill_path(
        &disc,
        &paint(style.color),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    pixmap.stroke_path(
        &disc,
        &paint(style.color.contrasting()),
        &Stroke {
            width: ring,
            ..Stroke::default()
        },
        Transform::identity(),
        None,
    );

    let digits = text::layout(&number.to_string(), radius * 1.1, None);
    text::draw(
        &digits,
        &mut pixmap,
        center - digits.size.width / 2.0,
        center - digits.size.height / 2.0,
        style.color.contrasting(),
    );
    pixmap
}

pub(crate) fn label(
    text: &str,
    px: f32,
    max_width: Option<f32>,
    foreground: Color,
    background: Color,
) -> Option<Pixmap> {
    let layout = LabelLayout::new(text, px, max_width)?;
    let Size { width, height } = layout.size;
    let mut pixmap = Pixmap::new(width as u32, height as u32)?;

    let backdrop = rounded_rect(width, height, px * 0.3);
    pixmap.fill_path(
        &backdrop,
        &paint(background),
        FillRule::Winding,
        Transform::identity(),
        None,
    );
    text::draw(
        &layout.block,
        &mut pixmap,
        layout.padding_x,
        layout.padding_y,
        foreground,
    );
    Some(pixmap)
}

struct LabelLayout {
    block: text::TextBlock,
    padding_x: f32,
    padding_y: f32,
    size: Size,
}

impl LabelLayout {
    fn new(text: &str, px: f32, max_width: Option<f32>) -> Option<Self> {
        if text.trim().is_empty() {
            return None;
        }

        let block = text::layout(text, px, max_width);
        let padding_x = px * 0.4;
        let padding_y = px * 0.2;
        let width = (block.size.width + padding_x * 2.0).ceil() as u32;
        let height = (block.size.height + padding_y * 2.0).ceil() as u32;
        let size = IntSize::from_wh(width, height)?;
        // Match Pixmap's RGBA row-width limit without allocating the pixels.
        if size.width() > i32::MAX as u32 / 4 {
            return None;
        }
        Some(Self {
            block,
            padding_x,
            padding_y,
            size: Size::new(size.width() as f32, size.height() as f32),
        })
    }
}

fn rounded_rect(width: f32, height: f32, radius: f32) -> tiny_skia::Path {
    let radius = radius.min(width / 2.0).min(height / 2.0);
    // How far a cubic's control points sit along the tangents to approximate a
    // quarter circle.
    let handle = radius * 0.552_284_8;
    let mut builder = PathBuilder::new();
    builder.move_to(radius, 0.0);
    builder.line_to(width - radius, 0.0);
    builder.cubic_to(
        width - radius + handle,
        0.0,
        width,
        radius - handle,
        width,
        radius,
    );
    builder.line_to(width, height - radius);
    builder.cubic_to(
        width,
        height - radius + handle,
        width - radius + handle,
        height,
        width - radius,
        height,
    );
    builder.line_to(radius, height);
    builder.cubic_to(
        radius - handle,
        height,
        0.0,
        height - radius + handle,
        0.0,
        height - radius,
    );
    builder.line_to(0.0, radius);
    builder.cubic_to(0.0, radius - handle, radius - handle, 0.0, radius, 0.0);
    builder.close();
    builder.finish().expect("a label has a positive size")
}

pub(crate) fn paint(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    paint.anti_alias = true;
    paint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_label_size_matches_the_multiline_sprite() {
        let style = Style {
            color: Color::WHITE,
            size: 2.35,
        };
        let text = "Wide first line\nShorter\n";
        let sprite = text_label(text, &style).unwrap();
        assert_eq!(
            text_label_size(text, &style),
            Some(Size::new(sprite.width() as f32, sprite.height() as f32))
        );
        assert_eq!(text_label_size(" \n ", &style), None);
    }
}
