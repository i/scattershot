use std::sync::LazyLock;

use ab_glyph::{Font, FontRef, Glyph, PxScale, ScaleFont, point};
use scattershot_core::{Color, Point, Size};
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

/// Where a renderer puts a text block inside the sprite or patch it draws, so
/// an editor can lay a caret over the drawn glyphs. Image pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextPlacement {
    /// The em size the text is drawn at.
    pub em: f32,
    /// The block's top-left corner, from the sprite's or patch's.
    pub offset: Point,
}

/// The height of one line at an em size of `px`, without the gap below it.
pub(crate) fn line_height(px: f32) -> f32 {
    let font = &*FONT;
    let units_per_em = font
        .units_per_em()
        .expect("the bundled font has units per em");
    px * font.height_unscaled() / units_per_em
}

pub(crate) fn em_for_line_height(height: f32) -> f32 {
    let font = &*FONT;
    let units_per_em = font
        .units_per_em()
        .expect("the bundled font has units per em");
    height * units_per_em / (font.height_unscaled() + font.line_gap_unscaled())
}

/// The advance of a space at an em size of `px`.
pub(crate) fn space_width(px: f32) -> f32 {
    let font = &*FONT;
    font.as_scaled(PxScale::from(line_height(px)))
        .h_advance(font.glyph_id(' '))
}

/// The rows the glyphs of `text` cover at an em size of `px`, measured from
/// the top of its block, or `None` when no glyph has ink.
pub(crate) fn ink_rows(text: &str, px: f32) -> Option<(f32, f32)> {
    let font = &*FONT;
    layout(text, px)
        .glyphs
        .into_iter()
        .filter_map(|glyph| font.outline_glyph(glyph))
        .map(|outline| outline.px_bounds())
        .map(|bounds| (bounds.min.y, bounds.max.y))
        .reduce(|(top, bottom), (glyph_top, glyph_bottom)| {
            (top.min(glyph_top), bottom.max(glyph_bottom))
        })
}

/// Lays `text` out at an em size of `px` pixels, breaking at explicit newlines.
pub fn layout(text: &str, px: f32) -> TextBlock {
    let font = &*FONT;
    let scale = PxScale::from(line_height(px));
    let scaled = font.as_scaled(scale);
    let line_height = scaled.height() + scaled.line_gap();
    let space_width = scaled.h_advance(font.glyph_id(' '));

    let mut glyphs = Vec::new();
    let mut widest = 0.0f32;
    let mut lines = 0;
    for (line, text) in text.split('\n').enumerate() {
        let mut caret = 0.0f32;
        let baseline = line as f32 * line_height + scaled.ascent();
        for character in text.chars() {
            if character == ' ' {
                caret += space_width;
            } else {
                let id = font.glyph_id(character);
                glyphs.push(id.with_scale_and_position(scale, point(caret, baseline)));
                caret += scaled.h_advance(id);
            }
        }
        widest = widest.max(caret);
        lines += 1;
    }

    TextBlock {
        glyphs,
        size: Size::new(widest, lines as f32 * line_height - scaled.line_gap()),
    }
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
    fn leading_spaces_make_a_line_wider() {
        let plain = layout("text", 20.0);
        let indented_once = layout(" text", 20.0);
        let indented_twice = layout("  text", 20.0);
        assert!(indented_once.size.width > plain.size.width);
        assert!(indented_twice.size.width > indented_once.size.width);
    }
}
