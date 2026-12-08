pub(crate) const HORIZONTAL: u8 = 1;

pub(crate) const VERTICAL: u8 = 2;

const TEXTURE: u8 = 4;

const EDGE_THRESHOLD: u8 = 12;

const TILE_SIDE: usize = 16;

pub(crate) fn edge_map(width: usize, height: usize, rgba: &[u8]) -> Vec<u8> {
    let mut edges = vec![0; width * height];
    let mut above = rgba[..width * 4].as_chunks::<4>().0;
    for (row, pixels) in edges
        .chunks_exact_mut(width)
        .zip(rgba.chunks_exact(width * 4))
    {
        let pixels = pixels.as_chunks::<4>().0;
        let mut left = &pixels[0];
        for ((edge, pixel), top) in row.iter_mut().zip(pixels).zip(above) {
            *edge = (u8::from(color_difference(*pixel, *top) >= EDGE_THRESHOLD) * HORIZONTAL)
                | (u8::from(color_difference(*pixel, *left) >= EDGE_THRESHOLD) * VERTICAL);
            left = pixel;
        }
        above = pixels;
    }
    merge_texture(width, height, &mut edges);
    edges
}

pub(crate) fn color_difference(pixel: [u8; 4], neighbor: [u8; 4]) -> u8 {
    // Comparing channels independently preserves chromatic edges that luma misses.
    pixel[0]
        .abs_diff(neighbor[0])
        .max(pixel[1].abs_diff(neighbor[1]))
        .max(pixel[2].abs_diff(neighbor[2]))
        .max(pixel[3].abs_diff(neighbor[3]))
}

fn merge_texture(width: usize, height: usize, edges: &mut [u8]) {
    // Dense edges in *both* directions indicate texture, not a straight border.
    // Joining edges within these tiles keeps a photo from producing many layers.
    for top in (0..height).step_by(TILE_SIDE) {
        let bottom = (top + TILE_SIDE).min(height);
        let band = &mut edges[top * width..bottom * width];
        for left in (0..width).step_by(TILE_SIDE) {
            let right = (left + TILE_SIDE).min(width);
            let threshold = (right - left) * (bottom - top) / 3;
            let mut horizontal = 0;
            let mut vertical = 0;
            for row in band.chunks_exact(width) {
                for &edge in &row[left..right] {
                    horizontal += usize::from(edge & HORIZONTAL);
                    vertical += usize::from(edge & VERTICAL);
                }
            }
            if horizontal > threshold && vertical > threshold * usize::from(VERTICAL) {
                for row in band.chunks_exact_mut(width) {
                    for edge in &mut row[left..right] {
                        *edge |= TEXTURE;
                    }
                }
            }
        }
    }
}
