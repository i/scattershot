use std::sync::LazyLock;

use ab_glyph::{Font, FontRef, Glyph, PxScale, ScaleFont, point};
use scattershot_core::{Color, Size};
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// One bundled face, so text looks the same on every platform and in every
/// export, whatever fonts the machine has.
static FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../fonts/Inter-SemiBold.ttf"))
        .expect("the bundled font parses")
});

/// Glyphs positioned relative to the block's top-left corner.
pub struct TextBlock {
    glyphs: Vec<Glyph>,
    pub size: Size,
}

pub(crate) fn em_for_line_height(height: f32) -> f32 {
    let font = &*FONT;
    let units_per_em = font
        .units_per_em()
        .expect("the bundled font has units per em");
    height * units_per_em / (font.height_unscaled() + font.line_gap_unscaled())
}

/// Lays `text` out at an em size of `px` pixels. Explicit newlines always
/// break; with `max_width`, lines also wrap at separators between words.
/// Leading spaces and extra spaces between words are preserved and can
/// overflow the limit, just as a word wider than `max_width` can.
pub fn layout(text: &str, px: f32, max_width: Option<f32>) -> TextBlock {
    let font = &*FONT;
    let units_per_em = font
        .units_per_em()
        .expect("the bundled font has units per em");
    let scale = PxScale::from(px * font.height_unscaled() / units_per_em);
    let scaled = font.as_scaled(scale);
    let line_height = scaled.height() + scaled.line_gap();
    let space_width = scaled.h_advance(font.glyph_id(' '));

    let mut glyphs = Vec::new();
    let mut widest = 0.0f32;
    let mut line = 0usize;
    for paragraph in text.split('\n') {
        let mut caret = 0.0f32;
        let mut has_word = false;
        for (index, word) in paragraph.split(' ').enumerate() {
            let separator = if index == 0 { 0.0 } else { space_width };
            // Only a separator between words may become a soft line break.
            if has_word
                && !word.is_empty()
                && max_width
                    .is_some_and(|max_width| caret + separator + measure(&scaled, word) > max_width)
            {
                line += 1;
                caret = 0.0;
            } else {
                caret += separator;
            }
            has_word |= !word.is_empty();

            let baseline = line as f32 * line_height + scaled.ascent();
            for character in word.chars() {
                let id = font.glyph_id(character);
                glyphs.push(id.with_scale_and_position(scale, point(caret, baseline)));
                caret += scaled.h_advance(id);
            }
            widest = widest.max(caret);
        }
        line += 1;
    }

    TextBlock {
        glyphs,
        size: Size::new(widest, line as f32 * line_height - scaled.line_gap()),
    }
}

fn measure<F: Font>(scaled: &impl ScaleFont<F>, word: &str) -> f32 {
    word.chars()
        .map(|character| scaled.h_advance(scaled.glyph_id(character)))
        .sum()
}

/// Draws `block` with its top-left corner at `(x, y)` in `pixmap`.
pub fn draw(block: &TextBlock, pixmap: &mut Pixmap, x: f32, y: f32, color: Color) {
    let font = &*FONT;
    for glyph in &block.glyphs {
        let mut glyph = glyph.clone();
        glyph.position = point(glyph.position.x + x, glyph.position.y + y);
        let Some(outline) = font.outline_glyph(glyph) else {
            continue;
        };
        let bounds = outline.px_bounds();
        if bounds.min.x >= pixmap.width() as f32
            || bounds.min.y >= pixmap.height() as f32
            || bounds.max.x <= 0.0
            || bounds.max.y <= 0.0
        {
            continue;
        }
        outline.draw(|column, row, coverage| {
            blend(
                pixmap,
                bounds.min.x as i32 + column as i32,
                bounds.min.y as i32 + row as i32,
                color,
                coverage,
            );
        });
    }
}

/// Source-over of `color` at `coverage` onto one premultiplied pixel.
fn blend(pixmap: &mut Pixmap, x: i32, y: i32, color: Color, coverage: f32) {
    let width = pixmap.width() as i32;
    let height = pixmap.height() as i32;
    if x < 0 || y < 0 || x >= width || y >= height {
        return;
    }

    let index = (y * width + x) as usize;
    let destination = pixmap.pixels()[index];
    let alpha = coverage.clamp(0.0, 1.0) * f32::from(color.a) / 255.0;
    let keep = 1.0 - alpha;
    let out_alpha = (alpha * 255.0 + f32::from(destination.alpha()) * keep).round();
    // Rounding each channel on its own can leave one a hair above alpha,
    // which a premultiplied pixel cannot hold.
    let channel = |source: u8, destination: u8| {
        (f32::from(source) * alpha + f32::from(destination) * keep)
            .round()
            .min(out_alpha) as u8
    };
    let out = PremultipliedColorU8::from_rgba(
        channel(color.r, destination.red()),
        channel(color.g, destination.green()),
        channel(color.b, destination.blue()),
        out_alpha as u8,
    )
    .expect("every channel is clamped to alpha");
    pixmap.pixels_mut()[index] = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_between_words_at_the_max_width() {
        let one_line = layout("alpha beta gamma", 20.0, None);
        let wrapped = layout("alpha beta gamma", 20.0, Some(one_line.size.width * 0.7));

        assert!(wrapped.size.height > one_line.size.height * 1.5);
        assert!(wrapped.size.width <= one_line.size.width * 0.7);
    }

    #[test]
    fn leading_spaces_make_a_line_wider() {
        let plain = layout("text", 20.0, None);
        let indented_once = layout(" text", 20.0, None);
        let indented_twice = layout("  text", 20.0, None);
        assert!(indented_once.size.width > plain.size.width);
        assert!(indented_twice.size.width > indented_once.size.width);
    }
}
