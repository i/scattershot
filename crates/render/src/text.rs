use std::sync::LazyLock;

use ab_glyph::{Font, FontRef, Glyph, OutlinedGlyph, PxScale, ScaleFont, point};
use scattershot_core::{Color, Point, Size};
use tiny_skia::{Pixmap, PremultipliedColorU8};

static REGULAR_FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../fonts/Inter-Regular.ttf"))
        .expect("the bundled font parses")
});

static SEMIBOLD_FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../fonts/Inter-SemiBold.ttf"))
        .expect("the bundled font parses")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFace {
    Regular,
    SemiBold,
}

impl TextFace {
    fn font(self) -> &'static FontRef<'static> {
        match self {
            Self::Regular => &REGULAR_FONT,
            Self::SemiBold => &SEMIBOLD_FONT,
        }
    }
}

/// Glyphs positioned relative to the block's top-left corner.
pub struct TextBlock {
    face: TextFace,
    glyphs: Vec<Glyph>,
    pub size: Size,
}

/// Where a renderer puts a text block inside the sprite or patch it draws, so
/// an editor can lay a caret over the drawn glyphs. Image pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextPlacement {
    pub face: TextFace,
    /// The em size the text is drawn at.
    pub em: f32,
    /// The block's top-left corner, from the sprite's or patch's.
    pub offset: Point,
}

/// The height of one line at an em size of `px`, without the gap below it.
pub(crate) fn line_height(px: f32, face: TextFace) -> f32 {
    let font = face.font();
    let units_per_em = font
        .units_per_em()
        .expect("the bundled font has units per em");
    px * font.height_unscaled() / units_per_em
}

pub(crate) fn em_for_line_height(height: f32, face: TextFace) -> f32 {
    let font = face.font();
    let units_per_em = font
        .units_per_em()
        .expect("the bundled font has units per em");
    height * units_per_em / (font.height_unscaled() + font.line_gap_unscaled())
}

/// The advance of a space at an em size of `px`.
pub(crate) fn space_width(px: f32, face: TextFace) -> f32 {
    let font = face.font();
    font.as_scaled(PxScale::from(line_height(px, face)))
        .h_advance(font.glyph_id(' '))
}

impl TextBlock {
    fn outlines(&self, x: f32, y: f32) -> impl Iterator<Item = OutlinedGlyph> + '_ {
        let font = self.face.font();
        self.glyphs.iter().filter_map(move |glyph| {
            let mut glyph = glyph.clone();
            glyph.position = point(glyph.position.x + x, glyph.position.y + y);
            font.outline_glyph(glyph)
        })
    }

    pub(crate) fn ink_rows(&self) -> Option<(f32, f32)> {
        self.outlines(0.0, 0.0)
            .map(|outline| outline.px_bounds())
            .map(|bounds| (bounds.min.y, bounds.max.y))
            .reduce(|(top, bottom), (glyph_top, glyph_bottom)| {
                (top.min(glyph_top), bottom.max(glyph_bottom))
            })
    }

    pub(crate) fn stroke_weight(&self, y: f32) -> Option<f32> {
        let mut measure = StrokeMeasure::default();
        for outline in self.outlines(0.0, y) {
            measure.start(outline.px_bounds().width() as usize);
            outline.draw(|x, _, coverage| measure.add_pixel(x as usize, coverage.min(1.0)));
        }
        measure.weight()
    }

    pub(crate) fn right_edge(&self, x: f32) -> f32 {
        self.outlines(x, 0.0)
            .map(|outline| outline.px_bounds().max.x)
            .fold(x + self.size.width, f32::max)
    }
}

#[derive(Default)]
pub(crate) struct StrokeMeasure {
    row: Vec<f32>,
    area: f32,
    edges: f32,
}

impl StrokeMeasure {
    pub fn start(&mut self, width: usize) {
        self.edges += self.row.iter().sum::<f32>();
        self.row.clear();
        self.row.resize(width, 0.0);
    }

    /// Pixels arrive left-to-right in each row, with the top row first.
    pub fn add_pixel(&mut self, x: usize, coverage: f32) {
        let left = if x == 0 { 0.0 } else { self.row[x - 1] };
        self.area += coverage;
        self.edges += (coverage - left).abs() + (coverage - self.row[x]).abs();
        if x + 1 == self.row.len() {
            self.edges += coverage;
        }
        self.row[x] = coverage;
    }

    pub fn weight(self) -> Option<f32> {
        let edges = self.edges + self.row.iter().sum::<f32>();
        // Ink per contour length distinguishes stroke thickness from glyph width.
        (edges > 0.0).then(|| self.area / edges)
    }
}

/// Lays `text` out at an em size of `px` pixels, breaking at explicit newlines.
pub fn layout(text: &str, px: f32, face: TextFace) -> TextBlock {
    let font = face.font();
    let scale = PxScale::from(line_height(px, face));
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
        face,
        glyphs,
        size: Size::new(widest, lines as f32 * line_height - scaled.line_gap()),
    }
}

/// Draws `block` with its top-left corner at `(x, y)` in `pixmap`.
pub fn draw(block: &TextBlock, pixmap: &mut Pixmap, x: f32, y: f32, color: Color) {
    for outline in block.outlines(x, y) {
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
        let plain = layout("text", 20.0, TextFace::SemiBold);
        let indented_once = layout(" text", 20.0, TextFace::SemiBold);
        let indented_twice = layout("  text", 20.0, TextFace::SemiBold);
        assert!(indented_once.size.width > plain.size.width);
        assert!(indented_twice.size.width > indented_once.size.width);
    }
}
