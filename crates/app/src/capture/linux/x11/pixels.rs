//! Converting the raw pixels an X server returns into straight RGBA.
//!
//! The server describes its pixels with a pixmap format (bits per pixel and
//! row padding), the connection's byte order, and the visual's channel masks.
//! Nothing about them is fixed: 16-bit 5-6-5 and big-endian servers exist.

use scattershot_core::Size;

/// A rectangle of whole pixels inside a raw image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    pub fn size(self) -> Size {
        Size::new(self.width as f32, self.height as f32)
    }
}

/// How one color channel sits inside a pixel value.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Channel {
    mask: u32,
    shift: u32,
    bits: u32,
}

impl Channel {
    fn new(mask: u32) -> Self {
        Self {
            mask,
            shift: mask.trailing_zeros(),
            bits: mask.count_ones(),
        }
    }

    /// The channel scaled to 0..=255, so a full 5-bit channel is 255 rather
    /// than 248.
    fn extract(self, pixel: u32) -> u8 {
        let value = (pixel & self.mask) >> self.shift;
        match self.bits {
            0 => 0,
            1..=7 => {
                let max = (1 << self.bits) - 1;
                ((value * 255 + max / 2) / max) as u8
            }
            bits => (value >> (bits - 8)) as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PixelFormat {
    bytes_per_pixel: usize,
    /// Each row is padded to a multiple of this many bits.
    scanline_pad: usize,
    big_endian: bool,
    red: Channel,
    green: Channel,
    blue: Channel,
}

impl PixelFormat {
    /// `bits_per_pixel` and `scanline_pad` come from the server's pixmap
    /// format for the image's depth; the masks from its TrueColor visual.
    pub fn new(
        bits_per_pixel: u8,
        scanline_pad: u8,
        big_endian: bool,
        masks: [u32; 3],
    ) -> Result<Self, String> {
        if !matches!(bits_per_pixel, 16 | 24 | 32) {
            return Err(format!("{bits_per_pixel} bits per pixel isn't supported"));
        }
        if scanline_pad == 0 {
            return Err("the server reports no row padding".into());
        }
        let [red, green, blue] = masks;
        if masks.iter().all(|&mask| mask == 0) {
            return Err("the visual has no color channels".into());
        }
        let pixel_bits = u32::from(bits_per_pixel);
        if masks
            .iter()
            .any(|mask| 32 - mask.leading_zeros() > pixel_bits)
        {
            return Err("the visual's channels don't fit in a pixel".into());
        }
        Ok(Self {
            bytes_per_pixel: usize::from(bits_per_pixel / 8),
            scanline_pad: usize::from(scanline_pad),
            big_endian,
            red: Channel::new(red),
            green: Channel::new(green),
            blue: Channel::new(blue),
        })
    }

    /// Bytes per row of an image `width` pixels wide.
    pub fn row_stride(&self, width: u32) -> usize {
        let row_bits = width as usize * self.bytes_per_pixel * 8;
        row_bits.div_ceil(self.scanline_pad) * self.scanline_pad / 8
    }

    /// The pixels of `region` in `raw`, an image `image_width` pixels wide,
    /// as straight opaque RGBA.
    pub fn to_rgba(self, raw: &[u8], image_width: u32, region: Region) -> Result<Vec<u8>, String> {
        let stride = self.row_stride(image_width);
        let row_end = (region.x + region.width) as usize * self.bytes_per_pixel;
        let needed = (region.y + region.height) as usize * stride;
        if row_end > stride || raw.len() < needed || region.width == 0 || region.height == 0 {
            return Err("the server returned a truncated image".into());
        }
        let mut rgba = Vec::with_capacity(region.width as usize * region.height as usize * 4);
        for row in region.y..region.y + region.height {
            let start = row as usize * stride + region.x as usize * self.bytes_per_pixel;
            let end = start + region.width as usize * self.bytes_per_pixel;
            for bytes in raw[start..end].chunks_exact(self.bytes_per_pixel) {
                let pixel = self.pixel_value(bytes);
                rgba.extend_from_slice(&[
                    self.red.extract(pixel),
                    self.green.extract(pixel),
                    self.blue.extract(pixel),
                    255,
                ]);
            }
        }
        Ok(rgba)
    }

    fn pixel_value(&self, bytes: &[u8]) -> u32 {
        let accumulate = |value: u32, &byte: &u8| value << 8 | u32::from(byte);
        if self.big_endian {
            bytes.iter().fold(0, accumulate)
        } else {
            bytes.iter().rev().fold(0, accumulate)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: fn(u32, u32) -> Region = |width, height| Region {
        x: 0,
        y: 0,
        width,
        height,
    };

    #[test]
    fn little_endian_32_bit_xrgb_becomes_rgba() {
        let format = PixelFormat::new(32, 32, false, [0xff0000, 0xff00, 0xff]).unwrap();
        // Memory order is B, G, R, unused.
        let raw = [3, 2, 1, 0xee, 30, 20, 10, 0];

        let rgba = format.to_rgba(&raw, 2, WHOLE(2, 1)).unwrap();

        assert_eq!(rgba, [1, 2, 3, 255, 10, 20, 30, 255]);
    }

    #[test]
    fn big_endian_32_bit_reads_the_same_masks_from_reversed_bytes() {
        let format = PixelFormat::new(32, 32, true, [0xff0000, 0xff00, 0xff]).unwrap();
        let raw = [0xee, 1, 2, 3];

        assert_eq!(
            format.to_rgba(&raw, 1, WHOLE(1, 1)).unwrap(),
            [1, 2, 3, 255]
        );
    }

    #[test]
    fn sixteen_bit_565_expands_to_full_range() {
        let format = PixelFormat::new(16, 16, false, [0xf800, 0x07e0, 0x001f]).unwrap();
        let white = 0xffffu16.to_le_bytes();
        let red = 0xf800u16.to_le_bytes();
        let raw = [white, red].concat();

        let rgba = format.to_rgba(&raw, 2, WHOLE(2, 1)).unwrap();

        assert_eq!(rgba, [255, 255, 255, 255, 255, 0, 0, 255]);
    }

    #[test]
    fn packed_24_bit_pixels_are_three_bytes_wide() {
        let format = PixelFormat::new(24, 32, false, [0xff0000, 0xff00, 0xff]).unwrap();
        // Three pixels take 9 bytes, padded to 12 per row.
        assert_eq!(format.row_stride(3), 12);
        let raw = [
            3, 2, 1, 6, 5, 4, 9, 8, 7, 0, 0, 0, //
            13, 12, 11, 16, 15, 14, 19, 18, 17, 0, 0, 0,
        ];
        let region = Region {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        };

        let rgba = format.to_rgba(&raw, 3, region).unwrap();

        assert_eq!(rgba, [14, 15, 16, 255, 17, 18, 19, 255]);
    }

    #[test]
    fn row_padding_is_skipped_when_reading_later_rows() {
        let format = PixelFormat::new(32, 64, false, [0xff0000, 0xff00, 0xff]).unwrap();
        // One pixel per row, padded to 8 bytes.
        assert_eq!(format.row_stride(1), 8);
        let raw = [3, 2, 1, 0, 9, 9, 9, 9, 6, 5, 4, 0, 9, 9, 9, 9];

        let rgba = format.to_rgba(&raw, 1, WHOLE(1, 2)).unwrap();

        assert_eq!(rgba, [1, 2, 3, 255, 4, 5, 6, 255]);
    }

    #[test]
    fn rgb_ordered_masks_swap_channels() {
        let format = PixelFormat::new(32, 32, false, [0xff, 0xff00, 0xff0000]).unwrap();

        let rgba = format.to_rgba(&[1, 2, 3, 0], 1, WHOLE(1, 1)).unwrap();

        assert_eq!(rgba, [1, 2, 3, 255]);
    }

    #[test]
    fn ten_bit_channels_keep_their_top_eight_bits() {
        let format = PixelFormat::new(32, 32, false, [0x3ff00000, 0xffc00, 0x3ff]).unwrap();
        let pixel = (0x3ffu32 << 20) | (0x200 << 10) | 0x100;

        let rgba = format
            .to_rgba(&pixel.to_le_bytes(), 1, WHOLE(1, 1))
            .unwrap();

        assert_eq!(rgba, [255, 128, 64, 255]);
    }

    #[test]
    fn truncated_data_is_an_error_instead_of_a_panic() {
        let format = PixelFormat::new(32, 32, false, [0xff0000, 0xff00, 0xff]).unwrap();

        assert!(format.to_rgba(&[0; 4], 1, WHOLE(1, 2)).is_err());
    }

    #[test]
    fn indexed_depths_are_rejected() {
        assert!(PixelFormat::new(8, 8, false, [0xe0, 0x1c, 0x03]).is_err());
    }
}
