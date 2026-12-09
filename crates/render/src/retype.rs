use std::borrow::Cow;
use std::collections::HashMap;

use scattershot_core::{Color, Layer, Point, Rect};
use tiny_skia::Pixmap;

use crate::fill::{Background, color_distance};
use crate::pixels::{Screenshot, size, straight_color};
use crate::text::{self, TextPlacement};

/// Redraws a text layer over its reconstructed background at the target size.
/// Glyphs are clipped to the target, without wrapping the line.
pub fn retyped_text(
    width: u32,
    height: u32,
    rgba: &[u8],
    layer: &Layer,
    text: &str,
    target: Rect,
) -> Pixmap {
    draw(
        Screenshot::new(width, height, rgba),
        layer.source,
        text,
        target,
    )
}

/// Where `retyped_text` puts its single line inside the patch for `target`.
pub fn retyped_text_placement(target: Rect) -> TextPlacement {
    let (_, height) = size(target);
    let height = height as f32;
    let em = text::em_for_line_height(height);
    TextPlacement {
        em,
        offset: Point::new(0.0, (height - text::line_height(em)) / 2.0),
    }
}

pub(crate) fn draw(image: Screenshot<'_>, source: Rect, text: &str, target: Rect) -> Pixmap {
    let background = Background::sample_ring(image, source);
    let (width, height) = size(target);
    let mut patch = background.rasterize(width, height);
    if text.trim().is_empty() {
        return patch;
    }
    let foreground = text_color(image, &background, source);
    let line = if text.contains(['\r', '\n']) {
        Cow::Owned(text.replace("\r\n", " ").replace(['\r', '\n'], " "))
    } else {
        Cow::Borrowed(text)
    };
    let placement = retyped_text_placement(target);
    let block = text::layout(&line, placement.em);
    text::draw(
        &block,
        &mut patch,
        placement.offset.x,
        placement.offset.y,
        foreground,
    );
    patch
}

#[derive(Default)]
struct InkVote {
    weight: u64,
    strongest: u32,
    color: [u8; 4],
}

fn text_color(image: Screenshot<'_>, background: &Background<'_>, source: Rect) -> Color {
    let (width, height) = size(source);
    let origin = source.min();
    let mut votes = HashMap::<[u8; 4], InkVote>::new();
    for y in 0..height {
        for x in 0..width {
            let color = image.pixel(origin.x as u32 + x, origin.y as u32 + y);
            let distance = color_distance(color, background.pixel(x, y));
            if distance < 48u32.pow(2) {
                continue;
            }
            // Group close shades and favor opaque glyph interiors over the
            // many blended shades that can occur at antialiased edges.
            let vote = votes.entry(color.map(|channel| channel >> 4)).or_default();
            vote.weight += u64::from(distance);
            if distance > vote.strongest {
                vote.strongest = distance;
                vote.color = color;
            }
        }
    }
    votes
        .into_iter()
        .max_by_key(|(bucket, vote)| (vote.weight, vote.strongest, *bucket))
        .map_or_else(
            || straight_color(background.pixel(width / 2, height / 2)).contrasting(),
            |(_, vote)| straight_color(vote.color),
        )
}
