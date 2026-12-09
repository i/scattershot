use std::path::Path;

use scattershot_core::Rect;

/// The image being annotated. Never modified: annotations live beside it in a
/// `Document` and are drawn over a copy when exported.
pub struct Screenshot {
    /// What the editor's title calls it: a file name, or when it was captured.
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Straight RGBA, row-major.
    pub rgba: Vec<u8>,
}

impl Screenshot {
    pub fn load(path: &Path) -> Result<Self, image::ImageError> {
        let image = image::open(path)?.into_rgba8();
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        Ok(Self {
            name,
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        })
    }

    /// The pixels inside `rect`, which must lie on whole pixels inside the
    /// image and be at least one pixel on each side.
    pub fn crop(&self, rect: Rect, name: String) -> Self {
        let min = rect.min();
        let (left, top) = (min.x as usize, min.y as usize);
        let (width, height) = (rect.width() as u32, rect.height() as u32);
        assert!(
            width > 0 && height > 0,
            "a crop needs at least one pixel per side"
        );
        assert!(
            left + width as usize <= self.width as usize
                && top + height as usize <= self.height as usize,
            "the crop lies inside the image"
        );
        let stride = self.width as usize * 4;
        let row_bytes = width as usize * 4;
        let mut rgba = Vec::with_capacity(row_bytes * height as usize);
        for row in top..top + height as usize {
            let start = row * stride + left * 4;
            rgba.extend_from_slice(&self.rgba[start..start + row_bytes]);
        }
        Self {
            name,
            width,
            height,
            rgba,
        }
    }
}

#[cfg(test)]
mod tests {
    use scattershot_core::Point;

    use super::*;

    #[test]
    fn cropping_keeps_exactly_the_pixels_inside_the_rect() {
        // Each pixel's red channel is its index, so any off-by-one in rows or
        // columns shows up as a wrong value.
        let rgba = (0..12u8).flat_map(|index| [index, 0, 0, 255]).collect();
        let screenshot = Screenshot {
            name: "grid".into(),
            width: 4,
            height: 3,
            rgba,
        };

        let crop = screenshot.crop(
            Rect::from_corners(Point::new(1.0, 1.0), Point::new(3.0, 3.0)),
            "crop".into(),
        );

        let reds: Vec<u8> = crop
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[0])
            .collect();
        assert_eq!((crop.width, crop.height), (2, 2));
        assert_eq!(reds, [5, 6, 9, 10]);
    }
}
