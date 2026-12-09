use scattershot_core::Rect;
use tiny_skia::Pixmap;

use crate::element_mask;
use crate::fill::Background;
use crate::pixels::{Screenshot, copy_pixels, size};

/// Reconstructs the source background as a sprite. Its alpha feathers the
/// fill around the element and is zero outside the element's footprint.
pub fn background_patch(width: u32, height: u32, rgba: &[u8], source: Rect) -> Pixmap {
    Patch::new(Screenshot::new(width, height, rgba), source).cut_out()
}

pub(crate) struct Patch {
    background: Pixmap,
    coverage: Option<Vec<u8>>,
}

impl Patch {
    pub fn new(image: Screenshot<'_>, source: Rect) -> Self {
        let background = Background::sample_ring(image, source);
        let (width, height) = size(source);
        Self {
            coverage: element_mask::coverage(image, source, &background),
            background: background.rasterize(width, height),
        }
    }

    /// The background as a sprite whose alpha is the element's coverage.
    pub fn cut_out(mut self) -> Pixmap {
        if let Some(coverage) = &self.coverage {
            element_mask::cut_out(&mut self.background, coverage);
        }
        self.background
    }

    pub fn apply(&self, destination: &mut Pixmap, source: Rect) {
        let origin = source.min();
        let Some(coverage) = &self.coverage else {
            copy_pixels(
                destination,
                &self.background,
                origin.x as i32,
                origin.y as i32,
            );
            return;
        };
        let left = origin.x as usize;
        let top = origin.y as usize;
        let width = self.background.width() as usize;
        let stride = destination.width() as usize;
        let pixels = destination.data_mut().as_chunks_mut::<4>().0;
        let backdrop = self.background.data().as_chunks::<4>().0;
        for (row, (colors, coverage)) in backdrop
            .chunks_exact(width)
            .zip(coverage.chunks_exact(width))
            .enumerate()
        {
            let first = (top + row) * stride + left;
            for ((pixel, &color), &alpha) in pixels[first..first + width]
                .iter_mut()
                .zip(colors)
                .zip(coverage)
            {
                match alpha {
                    0 => {}
                    255 => *pixel = color,
                    // Coverage is independent of background alpha: a patch
                    // over a transparent canvas must still clear the element.
                    _ => {
                        let alpha = u16::from(alpha);
                        *pixel = std::array::from_fn(|index| {
                            ((u16::from(pixel[index]) * (255 - alpha)
                                + u16::from(color[index]) * alpha
                                + 127)
                                / 255) as u8
                        });
                    }
                }
            }
        }
    }
}
