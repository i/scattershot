use std::collections::VecDeque;

use scattershot_core::Rect;
use tiny_skia::Pixmap;

use crate::fill::Background;
use crate::pixels::{Screenshot, size};

const BACKGROUND_TOLERANCE: u8 = 12;

const ELEMENT: u8 = 255;

const DILATED: u8 = 254;

const FEATHERED: u8 = 128;

/// None is full coverage: most rectangular elements touch every side.
pub(crate) fn coverage(
    image: Screenshot<'_>,
    source: Rect,
    background: &Background<'_>,
) -> Option<Vec<u8>> {
    let (width, height) = size(source);
    let width = width as usize;
    let height = height as usize;
    let origin = source.min();
    let matches = |index: usize| {
        let x = (index % width) as u32;
        let y = (index / width) as u32;
        image
            .pixel(origin.x as u32 + x, origin.y as u32 + y)
            .into_iter()
            .zip(background.pixel(x, y))
            .all(|(source, estimate)| source.abs_diff(estimate) <= BACKGROUND_TOLERANCE)
    };
    let border = (0..width)
        .flat_map(|x| [x, (height - 1) * width + x])
        .chain((1..height - 1).flat_map(|y| [y * width, y * width + width - 1]));
    let mut seeds = border.filter(|&index| matches(index)).peekable();
    seeds.peek()?;
    let mut mask = vec![ELEMENT; width * height];
    let mut frontier = VecDeque::new();
    for seed in seeds {
        if mask[seed] != 0 {
            mask[seed] = 0;
            frontier.push_back(seed);
        }
    }
    let mut reached = 0;
    while let Some(index) = frontier.pop_front() {
        reached += 1;
        for neighbor in neighbors(index, width, mask.len()).into_iter().flatten() {
            if mask[neighbor] != 0 && matches(neighbor) {
                mask[neighbor] = 0;
                frontier.push_back(neighbor);
            }
        }
    }
    // A handful of matching pixels on a card doesn't establish a cutout.
    if reached <= mask.len() / 100 {
        return None;
    }
    extend(&mut mask, width, ELEMENT, DILATED);
    extend(&mut mask, width, DILATED, FEATHERED);
    for alpha in &mut mask {
        if *alpha == DILATED {
            *alpha = ELEMENT;
        }
    }
    Some(mask)
}

pub(crate) fn cut_out(pixmap: &mut Pixmap, coverage: &[u8]) {
    for (pixel, &alpha) in pixmap
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(coverage)
    {
        if alpha != ELEMENT {
            *pixel =
                pixel.map(|channel| ((u16::from(channel) * u16::from(alpha) + 127) / 255) as u8);
        }
    }
}

fn extend(mask: &mut [u8], width: usize, from: u8, to: u8) {
    for index in 0..mask.len() {
        if mask[index] == 0
            && neighbors(index, width, mask.len())
                .into_iter()
                .flatten()
                .any(|neighbor| mask[neighbor] == from)
        {
            mask[index] = to;
        }
    }
}

fn neighbors(index: usize, width: usize, len: usize) -> [Option<usize>; 4] {
    let x = index % width;
    [
        (x > 0).then(|| index - 1),
        (x + 1 < width).then_some(index + 1),
        index.checked_sub(width),
        (index + width < len).then_some(index + width),
    ]
}
