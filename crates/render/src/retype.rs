use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use scattershot_core::{Color, Layer, LayerKind, Point, Rect, WordSpan};
use tiny_skia::{BlendMode, FilterQuality, Pixmap, PixmapPaint, Transform};

use crate::fill::{Background, color_distance};
use crate::pixels::{Screenshot, premultiply, size, straight_color};
use crate::text::{self, StrokeMeasure, TextBlock, TextFace, TextPlacement};

/// The bytes `text` of a replacement line, laid out between `left` and
/// `right`, in patch pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct RetypedRun {
    pub text: Range<usize>,
    pub left: f32,
    pub right: f32,
    content: RunContent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum RunContent {
    /// The original pixels between these screenshot columns.
    Original { left: f32, right: f32 },
    /// Words in the bundled font.
    Drawn,
    /// The gap between two words.
    Space,
}

/// Redraws a text layer with new text over its reconstructed background at
/// the target size. Glyphs are clipped to the target, without wrapping.
pub fn retyped_text(
    width: u32,
    height: u32,
    rgba: &[u8],
    layer: &Layer,
    text: &str,
    target: Rect,
) -> Pixmap {
    draw(Screenshot::new(width, height, rgba), layer, text, target)
}

/// Where `retyped_text` puts drawn words in the patch for `target`: as tall
/// as the layer's original glyphs and level with them, or centered in the
/// line when the original ink cannot be measured.
pub fn retyped_text_placement(
    width: u32,
    height: u32,
    rgba: &[u8],
    layer: &Layer,
    target: Rect,
) -> TextPlacement {
    let image = Screenshot::new(width, height, rgba);
    let background = Background::sample_ring(image, layer.source);
    let foreground = text_color(image, &background, layer.source);
    placement(image, &background, foreground, layer, target)
}

/// Lays `text` out as the new content of the text layer at `target`, using
/// the replacement font and size in `placement`. Matching words at either end
/// keep their original pixels, so a misread or an unusual typeface survives
/// wherever the user did not change it. The runs cover all of `text`, in order.
pub fn retyped_runs(
    layer: &Layer,
    text: &str,
    target: Rect,
    placement: TextPlacement,
) -> Vec<RetypedRun> {
    layout_line(layer, text, target, placement).runs
}

fn layout_line<'a>(
    layer: &Layer,
    text: &'a str,
    target: Rect,
    placement: TextPlacement,
) -> LineBuilder<'a> {
    let (_, target_height) = size(target);
    let (_, source_height) = size(layer.source);
    let mut line = LineBuilder {
        source: layer.source,
        scale: target_height as f32 / source_height as f32,
        placement,
        text,
        runs: Vec::new(),
        drawn_block: None,
    };
    let (original, spans) = match &layer.kind {
        LayerKind::Text { text, words } => (text.as_str(), words.as_slice()),
        LayerKind::Region => ("", &[][..]),
    };
    if text == original {
        line.original(0..text.len(), layer.source.min().x, layer.source.max().x);
    } else {
        line.splice(original, spans);
    }
    line
}

fn placement(
    image: Screenshot<'_>,
    background: &Background<'_>,
    foreground: Color,
    layer: &Layer,
    target: Rect,
) -> TextPlacement {
    let (_, target_height) = size(target);
    let (_, source_height) = size(layer.source);
    let scale = target_height as f32 / source_height as f32;
    let line_box = || {
        let face = TextFace::SemiBold;
        let em = text::em_for_line_height(target_height as f32, face);
        TextPlacement {
            face,
            em,
            offset: Point::new(
                0.0,
                (target_height as f32 - text::line_height(em, face)) / 2.0,
            ),
        }
    };
    let LayerKind::Text { text: original, .. } = &layer.kind else {
        return line_box();
    };
    let Some(ink) = measure_ink(image, background, foreground, layer.source) else {
        return line_box();
    };
    let original = single_line(original);
    let match_face = |face| {
        // At a large reference size, raster bounds rounding barely matters.
        const REFERENCE_EM: f32 = 100.0;
        let reference = text::layout(&original, REFERENCE_EM, face);
        let (reference_top, reference_bottom) = reference.ink_rows()?;
        let em = REFERENCE_EM * (ink.rows.end - ink.rows.start) as f32
            / (reference_bottom - reference_top);
        let offset = ink.rows.start as f32 - reference_top * em / REFERENCE_EM;
        let weight = text::layout(&original, em, face).stroke_weight(offset)?;
        let error = (weight - ink.weight).abs();
        Some((
            error,
            TextPlacement {
                face,
                em: em * scale,
                offset: Point::new(0.0, offset * scale),
            },
        ))
    };
    let (Some((regular_error, regular)), Some((semibold_error, semibold))) = (
        match_face(TextFace::Regular),
        match_face(TextFace::SemiBold),
    ) else {
        return line_box();
    };
    if regular_error < semibold_error {
        regular
    } else {
        semibold
    }
}

struct Ink {
    rows: Range<u32>,
    weight: f32,
}

fn measure_ink(
    image: Screenshot<'_>,
    background: &Background<'_>,
    foreground: Color,
    source: Rect,
) -> Option<Ink> {
    let (width, height) = size(source);
    let origin = source.min();
    let foreground = premultiply([foreground.r, foreground.g, foreground.b, foreground.a]);
    let mut rows = height..0;
    let mut measure = StrokeMeasure::default();
    measure.start(width as usize);
    for y in 0..height {
        for x in 0..width {
            let pixel = image.pixel(origin.x as u32 + x, origin.y as u32 + y);
            let background = background.pixel(x, y);
            let alpha = ink_coverage(pixel, background, foreground);
            if alpha >= 0.5 {
                rows.start = rows.start.min(y);
                rows.end = y + 1;
            }
            measure.add_pixel(x as usize, alpha);
        }
    }
    Some(Ink {
        rows: (!rows.is_empty()).then_some(rows)?,
        weight: measure.weight()?,
    })
}

fn ink_coverage(pixel: [u8; 4], background: [u8; 4], foreground: [u8; 4]) -> f32 {
    let distance = color_distance(pixel, background) as f32;
    if distance == 0.0 {
        return 0.0;
    }
    let contrast = color_distance(foreground, background) as f32;
    if contrast == 0.0 {
        return 0.0;
    }
    let projection: f32 = (0..4)
        .map(|channel| {
            (f32::from(pixel[channel]) - f32::from(background[channel]))
                * (f32::from(foreground[channel]) - f32::from(background[channel]))
        })
        .sum();
    let alpha = projection / contrast;
    // A selection outline or other unrelated mark does not blend toward the ink color.
    if alpha >= 0.05 && distance - projection * alpha < 32.0 * 32.0 {
        alpha.min(1.0)
    } else {
        0.0
    }
}

struct LineBuilder<'a> {
    source: Rect,
    /// Patch pixels per screenshot pixel; widening the patch must not stretch kept words.
    scale: f32,
    placement: TextPlacement,
    text: &'a str,
    runs: Vec<RetypedRun>,
    drawn_block: Option<TextBlock>,
}

impl LineBuilder<'_> {
    fn splice(&mut self, original: &str, spans: &[WordSpan]) {
        let old: Vec<&str> = original.split_whitespace().collect();
        let new = word_ranges(self.text);
        // Without a position for every word, nothing can be kept.
        let shared = if spans.len() == old.len() {
            old.len().min(new.len())
        } else {
            0
        };
        let word = |index: usize| &self.text[new[index].clone()];
        let kept_before = (0..shared)
            .take_while(|&index| old[index] == word(index))
            .count();
        let kept_after = (0..shared - kept_before)
            .take_while(|&index| old[old.len() - 1 - index] == word(new.len() - 1 - index))
            .count();
        let drawn = kept_before..new.len() - kept_after;
        let typical = typical_gap(spans, self.placement, self.scale);
        let gap = |index: usize| match index {
            1.. if index < spans.len() => spans[index].left - spans[index - 1].right,
            _ => typical,
        };

        if kept_before > 0 {
            let end = if drawn.is_empty() && kept_after == 0 {
                self.text.len()
            } else {
                new[kept_before - 1].end
            };
            let right = spans[kept_before - 1].right;
            self.original(0..end, self.source.min().x, right);
        }
        if !drawn.is_empty() {
            let start = if kept_before == 0 {
                0
            } else {
                self.space(new[drawn.start].start, gap(kept_before));
                new[drawn.start].start
            };
            let end = if kept_after == 0 {
                self.text.len()
            } else {
                new[drawn.end - 1].end
            };
            self.drawn(start..end);
        }
        if kept_after > 0 {
            let first_old = old.len() - kept_after;
            let start = if self.runs.is_empty() {
                0
            } else {
                self.space(new[drawn.end].start, gap(first_old));
                new[drawn.end].start
            };
            let left = spans[first_old].left;
            self.original(start..self.text.len(), left, self.source.max().x);
        }
        if self.runs.is_empty() {
            self.drawn(0..self.text.len());
        }
    }

    fn end(&self) -> (usize, f32) {
        self.runs
            .last()
            .map_or((0, 0.0), |run| (run.text.end, run.right))
    }

    /// Original pixels go on whole patch pixels so an unscaled run is exact.
    fn original(&mut self, text: Range<usize>, left: f32, right: f32) {
        let left = left.clamp(self.source.min().x, self.source.max().x);
        let right = right.clamp(left, self.source.max().x);
        let start = self.end().1.round();
        self.runs.push(RetypedRun {
            text,
            left: start,
            right: start + (right - left) * self.scale,
            content: RunContent::Original { left, right },
        });
    }

    fn space(&mut self, until: usize, gap: f32) {
        let (text_end, left) = self.end();
        self.runs.push(RetypedRun {
            text: text_end..until,
            left,
            right: left + gap * self.scale,
            content: RunContent::Space,
        });
    }

    fn drawn(&mut self, text: Range<usize>) {
        let left = self.end().1;
        let block = text::layout(
            &single_line(&self.text[text.clone()]),
            self.placement.em,
            self.placement.face,
        );
        let right = block.right_edge(left);
        if !self.text[text.clone()].trim().is_empty() {
            self.drawn_block = Some(block);
        }
        self.runs.push(RetypedRun {
            text,
            left,
            right,
            content: RunContent::Drawn,
        });
    }
}

/// The byte ranges of the whitespace-separated words in `text`.
fn word_ranges(text: &str) -> Vec<Range<usize>> {
    text.split_whitespace()
        .map(|word| {
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            start..start + word.len()
        })
        .collect()
}

/// The original spacing between words, in screenshot pixels, or a space in
/// the bundled font when the line had one word.
fn typical_gap(spans: &[WordSpan], placement: TextPlacement, scale: f32) -> f32 {
    if spans.len() < 2 {
        return text::space_width(placement.em, placement.face) / scale;
    }
    let total: f32 = spans
        .windows(2)
        .map(|pair| pair[1].left - pair[0].right)
        .sum();
    total / (spans.len() - 1) as f32
}

/// A layer holds one line; line breaks become spaces of the same length.
fn single_line(text: &str) -> Cow<'_, str> {
    if text.contains(['\r', '\n']) {
        Cow::Owned(text.replace(['\r', '\n'], " "))
    } else {
        Cow::Borrowed(text)
    }
}

pub(crate) fn draw(image: Screenshot<'_>, layer: &Layer, text: &str, target: Rect) -> Pixmap {
    let source = layer.source;
    let background = Background::sample_ring(image, source);
    let (width, height) = size(target);
    let (_, source_height) = size(source);
    let mut patch = background.rasterize(width, height);
    let foreground = text_color(image, &background, source);
    let placement = placement(image, &background, foreground, layer, target);
    let line = layout_line(layer, text, target, placement);
    for run in &line.runs {
        match run.content {
            RunContent::Original { left, right } => {
                let columns = (right - left) as u32;
                if columns == 0 {
                    continue;
                }
                let crop = image.crop(left as u32, source.min().y as u32, columns, source_height);
                let scale = height as f32 / source_height as f32;
                patch.draw_pixmap(
                    0,
                    0,
                    crop.as_ref(),
                    &PixmapPaint {
                        blend_mode: BlendMode::Source,
                        quality: if scale == 1.0 {
                            FilterQuality::Nearest
                        } else {
                            FilterQuality::Bilinear
                        },
                        ..PixmapPaint::default()
                    },
                    Transform::from_scale(scale, scale).post_translate(run.left, 0.0),
                    None,
                );
            }
            RunContent::Drawn => {
                if let Some(block) = &line.drawn_block {
                    text::draw(block, &mut patch, run.left, placement.offset.y, foreground);
                }
            }
            RunContent::Space => {}
        }
    }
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

#[cfg(test)]
mod tests {
    use scattershot_core::LayerId;
    use tiny_skia::Color as SkiaColor;

    use super::*;

    fn raster_line(face: TextFace, text: &str, em: f32, x: f32, y: f32) -> Pixmap {
        let mut image = Pixmap::new(190, 64).unwrap();
        image.fill(SkiaColor::WHITE);
        text::draw(
            &text::layout(text, em, face),
            &mut image,
            x,
            y,
            Color::BLACK,
        );
        image
    }

    fn check_weight(face: TextFace) {
        let image = raster_line(face, "request", 44.0, 6.0, 6.0);
        let layer = Layer {
            id: LayerId(0),
            parent: None,
            source: Rect::from_corners(Point::new(5.0, 6.0), Point::new(185.0, 60.0)),
            kind: LayerKind::Text {
                text: "request".into(),
                words: Vec::new(),
            },
        };
        let target = Rect::from_corners(Point::new(0.0, 0.0), Point::new(190.0, 64.0));
        let image = Screenshot::new(image.width(), image.height(), image.data());
        let background = Background::sample_ring(image, layer.source);
        let foreground = text_color(image, &background, layer.source);
        let placement = placement(image, &background, foreground, &layer, target);
        let patch = draw(image, &layer, "result", target);
        let expected = raster_line(face, "result", placement.em, 0.0, placement.offset.y);
        assert!(patch.data() == expected.data(), "{face:?} redraw differs");
    }

    #[test]
    fn retyping_regular_ink_draws_regular_strokes() {
        check_weight(TextFace::Regular);
    }

    #[test]
    fn retyping_semibold_ink_draws_semibold_strokes() {
        check_weight(TextFace::SemiBold);
    }
}
