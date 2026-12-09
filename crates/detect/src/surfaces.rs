use std::ops::Range;

use crate::{
    bounds::Bounds,
    edges::{HORIZONTAL, VERTICAL, color_difference},
};

const MIN_SIDE: usize = 18;

const FILL_REACH: Reach = Reach {
    corner: 14,
    beyond: 14,
    round: None,
    same: 2,
};

/// Border edges stop farther from a round corner than a fill does: the
/// corner's anti-aliasing fades the border into its fill. 32 covers the
/// 12-point radius of common cards at 2x. A card's side stays between its
/// top and bottom; one that runs on past them belongs to something larger.
/// Cards a few pixels apart would otherwise pair one card's bottom with the
/// next card's sides, so a side must also stop about as far short of the
/// corner as the horizontal edges do.
const BORDER_REACH: Reach = Reach {
    corner: 32,
    beyond: 2,
    round: Some(6),
    same: BORDER_CLEARANCE + 1,
};

/// How far from a border its sides must be clear of other edges: past a
/// 2-pixel border and the edge where it meets its fill.
const BORDER_CLEARANCE: usize = 3;

const HORIZONTAL_GAP: usize = 16;

const VERTICAL_GAP: usize = 12;

/// How far a panel's sides may miss its corners: by up to `corner` pixels
/// inside them, and `beyond` pixels past them. With `round`, a side may stop
/// short of the top and bottom by no more than the horizontal edges stop
/// short of it, plus `round` pixels: what a round corner does. Panels whose
/// sides are all within `same` pixels describe one shape: the two edges of a
/// thick border, say.
#[derive(Clone, Copy)]
struct Reach {
    corner: usize,
    beyond: usize,
    round: Option<usize>,
    same: usize,
}

struct Line {
    y: usize,
    start: usize,
    end: usize,
}

pub(crate) fn surfaces(width: usize, rgba: &[u8]) -> Vec<Bounds> {
    let pixels = rgba.as_chunks::<4>().0;
    let rows = pixels.chunks_exact(width);
    let height = rows.len();
    if width < MIN_SIDE || height < MIN_SIDE {
        return Vec::new();
    }

    let mut horizontal = Vec::new();
    let mut vertical = vec![Vec::new(); width];
    for y in 3..height - 2 {
        let [far_above, above, before, row, below, far_below] = std::array::from_fn(|offset| {
            &pixels[(y + offset - 3) * width..(y + offset - 2) * width]
        });
        let at_boundary = |x: usize| {
            fill_boundary([
                far_above[x],
                above[x],
                before[x],
                row[x],
                below[x],
                far_below[x],
            ])
        };
        horizontal_lines(y, width, at_boundary, &mut horizontal);
        for (x, window) in row.array_windows::<6>().enumerate() {
            if fill_boundary(*window) {
                vertical[x + 3].push(y);
            }
        }
    }
    panels(&mut horizontal, &vertical, FILL_REACH)
}

/// Cards drawn with a thin border, found from the straight sides of their
/// edges. Where a soft shadow or anti-aliasing breaks a round corner's
/// edges apart, tracing the outline cannot join the sides into one shape.
pub(crate) fn bordered(width: usize, edges: &[u8]) -> Vec<Bounds> {
    let rows: Vec<&[u8]> = edges.chunks_exact(width).collect();
    let mut horizontal = Vec::new();
    let mut vertical = vec![Vec::new(); width];
    // A border is a thin stroke: clear of edges a few pixels to either side,
    // unlike texture, where every row and column is full of them.
    for y in BORDER_CLEARANCE..rows.len().saturating_sub(BORDER_CLEARANCE) {
        let [above, row, below] = [
            rows[y - BORDER_CLEARANCE],
            rows[y],
            rows[y + BORDER_CLEARANCE],
        ];
        let is_border = |x: usize| row[x] & HORIZONTAL != 0 && above[x] == 0 && below[x] == 0;
        horizontal_lines(y, width, is_border, &mut horizontal);
        for x in BORDER_CLEARANCE..width.saturating_sub(BORDER_CLEARANCE) {
            if row[x] & VERTICAL != 0
                && row[x - BORDER_CLEARANCE] == 0
                && row[x + BORDER_CLEARANCE] == 0
            {
                vertical[x].push(y);
            }
        }
    }
    panels(&mut horizontal, &vertical, BORDER_REACH)
}

fn fill_boundary(
    [
        far_before,
        before,
        near_before,
        near_after,
        after,
        far_after,
    ]: [[u8; 4]; 6],
) -> bool {
    // Compare flat strips across the boundary so a one-pixel border still
    // separates its two fills, but a thin stroke on one fill does not.
    color_difference(near_before, near_after) >= 4
        && color_difference(far_before, before) <= 4
        && color_difference(after, far_after) <= 4
        && color_difference(before, after) >= 6
}

fn horizontal_lines(
    y: usize,
    width: usize,
    at_boundary: impl Fn(usize) -> bool,
    lines: &mut Vec<Line>,
) {
    let mut start = 0;
    let mut end = 0;
    let mut count = 0;
    for x in (0..width).filter(|&x| at_boundary(x)) {
        if x > end + HORIZONTAL_GAP {
            save_line(y, start, end, count, lines);
            count = 0;
        }
        if count == 0 {
            start = x;
        }
        end = x + 1;
        count += 1;
    }
    save_line(y, start, end, count, lines);
}

fn save_line(y: usize, start: usize, end: usize, count: usize, lines: &mut Vec<Line>) {
    if end - start >= MIN_SIDE && count * 4 >= (end - start) * 3 {
        lines.push(Line { y, start, end });
    }
}

/// Rectangles from pairs of horizontal lines joined by vertical sides.
fn panels(horizontal: &mut [Line], vertical: &[Vec<usize>], reach: Reach) -> Vec<Bounds> {
    let vertical: Vec<_> = vertical.iter().map(|rows| vertical_runs(rows)).collect();
    horizontal.sort_unstable_by_key(|edge| (edge.start, edge.y));
    let mut panels = Vec::new();
    for (index, edge) in horizontal.iter().enumerate() {
        for other in horizontal[index + 1..]
            .iter()
            .take_while(|other| other.start <= edge.start + reach.corner)
        {
            let top = edge.y.min(other.y);
            let bottom = edge.y.max(other.y);
            if bottom - top < MIN_SIDE || edge.end.abs_diff(other.end) > reach.corner {
                continue;
            }
            // Rounded corners shorten each horizontal edge. The sides of the
            // card can sit farther out, but must cover most of its height.
            let left = edge.start.min(other.start);
            let right = edge.end.max(other.end);
            let Some(left) = side(
                &vertical,
                reach,
                left.saturating_sub(reach.corner)..left + 3,
                |x| left.saturating_sub(x),
                top,
                bottom,
            ) else {
                continue;
            };
            let Some(right) = side(
                &vertical,
                reach,
                right.saturating_sub(2)..right + reach.corner + 1,
                |x| x.saturating_sub(right),
                top,
                bottom,
            ) else {
                continue;
            };
            panels.push(Bounds {
                left,
                top,
                right,
                bottom,
            });
        }
    }
    panels.sort_unstable_by_key(|bounds| std::cmp::Reverse(bounds.area()));
    let mut selected: Vec<Bounds> = Vec::new();
    for panel in panels {
        // A header/body divider can make two valid-looking rectangles whose
        // sides are really part of one continuous silhouette.
        let same = reach.same;
        if !selected.iter().any(|outer| {
            outer.left.abs_diff(panel.left) <= same
                && outer.right.abs_diff(panel.right) <= same
                && panel.top + same >= outer.top
                && panel.bottom <= outer.bottom + same
                && (outer.top.abs_diff(panel.top) <= same
                    || outer.bottom.abs_diff(panel.bottom) <= same)
        }) {
            selected.push(panel);
        }
    }
    selected
}

fn vertical_runs(mut remaining: &[usize]) -> Vec<&[usize]> {
    let mut runs = Vec::new();
    while let Some(&first) = remaining.first() {
        let end = remaining
            .windows(2)
            .position(|pair| pair[1] - pair[0] > VERTICAL_GAP)
            .map_or(remaining.len(), |gap| gap + 1);
        let (run, rest) = remaining.split_at(end);
        if run[end - 1] - first + 1 >= MIN_SIDE / 2 {
            runs.push(run);
        }
        remaining = rest;
    }
    runs
}

/// The column in `columns` whose vertical edges best cover `top..bottom`,
/// or with `reach.round`, the nearest that covers enough of it. `inset` is
/// how far a column sits outside the horizontal edges' ends.
fn side(
    vertical: &[Vec<&[usize]>],
    reach: Reach,
    columns: Range<usize>,
    inset: impl Fn(usize) -> usize,
    top: usize,
    bottom: usize,
) -> Option<usize> {
    let mut covering = Vec::new();
    for (x, runs) in vertical
        .iter()
        .enumerate()
        .take(columns.end)
        .skip(columns.start)
    {
        let corner = reach
            .round
            .map_or(reach.corner, |slack| reach.corner.min(inset(x) + slack));
        let first = runs.partition_point(|run| run[0] < top.saturating_sub(reach.beyond));
        let count = runs[first..]
            .iter()
            .take_while(|run| run[0] <= top + corner)
            .filter(|run| {
                let end = run[run.len() - 1] + 1;
                end + corner >= bottom && end <= bottom + reach.beyond
            })
            .map(|run| {
                let first = run.partition_point(|&y| y < top);
                let last = run.partition_point(|&y| y < bottom);
                last - first
            })
            .max()
            .unwrap_or(0);
        if count * 5 >= (bottom - top) * 3 {
            covering.push((x, count));
        }
    }
    if reach.round.is_none() {
        // The first of equally good columns wins.
        return covering
            .iter()
            .rev()
            .max_by_key(|&&(_, count)| count)
            .map(|&(x, _)| x);
    }
    // A bordered card's side is the nearest one; a farther one is usually
    // the next card over. Its outer edge counts, a pixel or two farther out.
    let nearest = covering.iter().map(|&(x, _)| inset(x)).min()?;
    covering
        .iter()
        .map(|&(x, _)| x)
        .filter(|&x| inset(x) <= nearest + BORDER_CLEARANCE)
        .max_by_key(|&x| inset(x))
}

pub(crate) fn is_closed(bounds: Bounds, width: usize, edges: &[u8]) -> bool {
    let height = edges.len() / width;
    let horizontal = |y: usize| {
        y < height
            && (bounds.left..bounds.right)
                .filter(|&x| edges[y * width + x] & HORIZONTAL != 0)
                .count()
                * 5
                >= bounds.width() * 3
    };
    let vertical = |x: usize| {
        x < width
            && (bounds.top..bounds.bottom)
                .filter(|&y| edges[y * width + x] & VERTICAL != 0)
                .count()
                * 5
                >= bounds.height() * 3
    };
    // A side on the image's own border was cut off by the crop, so it has no
    // edge pixels; the panel still continues past it.
    (bounds.top == 0 || horizontal(bounds.top))
        && (bounds.bottom == height || horizontal(bounds.bottom))
        && (bounds.left == 0 || vertical(bounds.left))
        && (bounds.right == width || vertical(bounds.right))
}
