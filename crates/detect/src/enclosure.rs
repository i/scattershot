//! Round and slanted controls (a record button, a play triangle) have no
//! straight sides and, once larger than an icon, too few edge pixels for
//! their size. What sets them apart from a wire or an arc is that their
//! outline walls off an inside.

use crate::components::Span;

const OPEN: u8 = 0;

const WALL: u8 = 1;

const OUTSIDE: u8 = 2;

/// Whether one outline's edge pixels wall off at least a quarter of their
/// bounding box. A circle walls off about three quarters and a triangle half;
/// a wire or an arc walls off nothing, and a small loop in a long wire too
/// little to count.
pub(crate) fn encloses(spans: &[Span]) -> bool {
    let (Some(first), Some(last)) = (spans.first(), spans.last()) else {
        return false;
    };
    let top = first.y;
    let height = last.y + 1 - top;
    let left = spans.iter().map(|span| span.start).min().unwrap_or(0);
    let right = spans.iter().map(|span| span.end).max().unwrap_or(0);
    let width = right - left;
    if width < 3 || height < 3 {
        return false;
    }

    let mut cells = vec![OPEN; width * height];
    for span in spans {
        let row = (span.y - top) * width;
        cells[row + span.start - left..row + span.end - left].fill(WALL);
    }

    // Spread from the box's border through 4-connected open cells: the
    // outline is 8-connected, so a diagonal step between two of its pixels
    // still blocks the way in.
    let mut pending: Vec<usize> = (0..width)
        .flat_map(|x| [x, (height - 1) * width + x])
        .chain((0..height).flat_map(|y| [y * width, y * width + width - 1]))
        .collect();
    while let Some(index) = pending.pop() {
        if cells[index] != OPEN {
            continue;
        }
        cells[index] = OUTSIDE;
        let (x, y) = (index % width, index / width);
        if x > 0 {
            pending.push(index - 1);
        }
        if x + 1 < width {
            pending.push(index + 1);
        }
        if y > 0 {
            pending.push(index - width);
        }
        if y + 1 < height {
            pending.push(index + width);
        }
    }

    let enclosed = cells.iter().filter(|&&cell| cell == OPEN).count();
    enclosed * 4 >= width * height
}
