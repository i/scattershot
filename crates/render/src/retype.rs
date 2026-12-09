use std::collections::HashMap;
use std::ops::Range;

use scattershot_core::{Color, Layer, LayerKind, Point, Rect, WordSpan};
use tiny_skia::{BlendMode, FilterQuality, Pixmap, PixmapPaint, Transform};

use crate::fill::{Background, color_distance};
use crate::pixels::{Screenshot, size, straight_color};
use crate::text::{self, TextPlacement};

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

/// Lays `text` out as the new content of the text layer at `target`, drawn
/// words at an em size of `em`. Words that match the original at the start
/// and the end of the line keep their original pixels, so a misread or an
/// unusual typeface survives wherever the user did not change it. Only the
/// words between are drawn. The runs cover all of `text`, in order.
pub fn retyped_runs(layer: &Layer, text: &str, target: Rect, em: f32) -> Vec<RetypedRun> {
    let (target_width, _) = size(target);
    let (source_width, _) = size(layer.source);
    let mut line = LineBuilder {
        source: layer.source,
        scale: target_width as f32 / source_width as f32,
        em,
        text,
        runs: Vec::new(),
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
    line.runs
}

fn placement(
    image: Screenshot<'_>,
    background: &Background<'_>,
    foreground: Color,
    layer: &Layer,
    target: Rect,
) -> TextPlacement {
    // Measured at a large size so glyph bounds rounding barely matters.
    const REFERENCE_EM: f32 = 100.0;
    let (_, target_height) = size(target);
    let (_, source_height) = size(layer.source);
    let scale = target_height as f32 / source_height as f32;
    let line_box = {
        let em = text::em_for_line_height(target_height as f32);
        TextPlacement {
            em,
            offset: Point::new(0.0, (target_height as f32 - text::line_height(em)) / 2.0),
        }
    };
    let LayerKind::Text { text: original, .. } = &layer.kind else {
        return line_box;
    };
    let (Some((top, bottom)), Some((reference_top, reference_bottom))) = (
        ink_rows(image, background, foreground, layer.source),
        text::ink_rows(original, REFERENCE_EM),
    ) else {
        return line_box;
    };
    // The same words in the bundled font cover the same rows as the original.
    let em = REFERENCE_EM * (bottom - top) as f32 * scale / (reference_bottom - reference_top);
    TextPlacement {
        em,
        offset: Point::new(0.0, top as f32 * scale - reference_top * em / REFERENCE_EM),
    }
}

/// The first and past-the-last rows of `source` holding text-colored pixels.
fn ink_rows(
    image: Screenshot<'_>,
    background: &Background<'_>,
    foreground: Color,
    source: Rect,
) -> Option<(u32, u32)> {
    let (width, height) = size(source);
    let origin = source.min();
    let ink = [foreground.r, foreground.g, foreground.b, foreground.a];
    let mut rows = (0..height).filter(|&y| {
        (0..width).any(|x| {
            let color = image.pixel(origin.x as u32 + x, origin.y as u32 + y);
            // Other marks in the line, like a selection outline, are not text.
            color_distance(color, ink) < 64u32.pow(2)
                && color_distance(color, background.pixel(x, y)) >= 48u32.pow(2)
        })
    });
    let top = rows.next()?;
    Some((top, rows.next_back().unwrap_or(top) + 1))
}

struct LineBuilder<'a> {
    source: Rect,
    /// Patch pixels per screenshot pixel, across the line.
    scale: f32,
    em: f32,
    text: &'a str,
    runs: Vec<RetypedRun>,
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
        let typical = typical_gap(spans, self.em, self.scale);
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
        let width = text::layout(&single_line(&self.text[text.clone()]), self.em)
            .size
            .width;
        self.runs.push(RetypedRun {
            text,
            left,
            right: left + width,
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
fn typical_gap(spans: &[WordSpan], em: f32, scale: f32) -> f32 {
    if spans.len() < 2 {
        return text::space_width(em) / scale;
    }
    let total: f32 = spans
        .windows(2)
        .map(|pair| pair[1].left - pair[0].right)
        .sum();
    total / (spans.len() - 1) as f32
}

/// A layer holds one line; line breaks become spaces of the same length.
fn single_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

pub(crate) fn draw(image: Screenshot<'_>, layer: &Layer, text: &str, target: Rect) -> Pixmap {
    let source = layer.source;
    let background = Background::sample_ring(image, source);
    let (width, height) = size(target);
    let (_, source_height) = size(source);
    let mut patch = background.rasterize(width, height);
    let foreground = text_color(image, &background, source);
    let placement = placement(image, &background, foreground, layer, target);
    let runs = retyped_runs(layer, text, target, placement.em);
    let text = single_line(text);
    for run in &runs {
        match run.content {
            RunContent::Original { left, right } => {
                let columns = (right - left) as u32;
                if columns == 0 {
                    continue;
                }
                let crop = image.crop(left as u32, source.min().y as u32, columns, source_height);
                let scale_x = (run.right - run.left) / columns as f32;
                let scale_y = height as f32 / source_height as f32;
                let unscaled = scale_x == 1.0 && scale_y == 1.0;
                patch.draw_pixmap(
                    0,
                    0,
                    crop.as_ref(),
                    &PixmapPaint {
                        blend_mode: BlendMode::Source,
                        quality: if unscaled {
                            FilterQuality::Nearest
                        } else {
                            FilterQuality::Bilinear
                        },
                        ..PixmapPaint::default()
                    },
                    Transform::from_scale(scale_x, scale_y).post_translate(run.left, 0.0),
                    None,
                );
            }
            RunContent::Drawn if !text[run.text.clone()].trim().is_empty() => {
                text::draw(
                    &text::layout(&text[run.text.clone()], placement.em),
                    &mut patch,
                    run.left,
                    placement.offset.y,
                    foreground,
                );
            }
            RunContent::Drawn | RunContent::Space => {}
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
