use crate::{
    bounds::Bounds,
    edges::{HORIZONTAL, VERTICAL, color_difference},
};

const MIN_SIDE: usize = 18;

const CORNER_REACH: usize = 14;

const HORIZONTAL_GAP: usize = 16;

const VERTICAL_GAP: usize = 12;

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
    panels(&mut horizontal, &vertical)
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

fn panels(horizontal: &mut [Line], vertical: &[Vec<usize>]) -> Vec<Bounds> {
    let vertical: Vec<_> = vertical.iter().map(|rows| vertical_runs(rows)).collect();
    horizontal.sort_unstable_by_key(|edge| (edge.start, edge.y));
    let mut panels = Vec::new();
    for (index, edge) in horizontal.iter().enumerate() {
        for other in horizontal[index + 1..]
            .iter()
            .take_while(|other| other.start <= edge.start + CORNER_REACH)
        {
            let top = edge.y.min(other.y);
            let bottom = edge.y.max(other.y);
            if bottom - top < MIN_SIDE || edge.end.abs_diff(other.end) > CORNER_REACH {
                continue;
            }
            // Rounded corners shorten each horizontal edge. The sides of the
            // card can sit farther out, but must cover most of its height.
            let left = edge.start.min(other.start);
            let right = edge.end.max(other.end);
            let Some(left) = side(
                &vertical,
                left.saturating_sub(CORNER_REACH),
                left + 2,
                top,
                bottom,
            ) else {
                continue;
            };
            let Some(right) = side(
                &vertical,
                right.saturating_sub(2),
                right + CORNER_REACH,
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
        if !selected.iter().any(|outer| {
            outer.left.abs_diff(panel.left) <= 2
                && outer.right.abs_diff(panel.right) <= 2
                && panel.top + 2 >= outer.top
                && panel.bottom <= outer.bottom + 2
                && (outer.top.abs_diff(panel.top) <= 2 || outer.bottom.abs_diff(panel.bottom) <= 2)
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

fn side(
    vertical: &[Vec<&[usize]>],
    start: usize,
    end: usize,
    top: usize,
    bottom: usize,
) -> Option<usize> {
    let mut best_count = 0;
    let mut best = None;
    for (x, runs) in vertical.iter().enumerate().take(end + 1).skip(start) {
        let first = runs.partition_point(|run| run[0] < top.saturating_sub(CORNER_REACH));
        let count = runs[first..]
            .iter()
            .take_while(|run| run[0] <= top + CORNER_REACH)
            .filter(|run| (run[run.len() - 1] + 1).abs_diff(bottom) <= CORNER_REACH)
            .map(|run| {
                let first = run.partition_point(|&y| y < top);
                let last = run.partition_point(|&y| y < bottom);
                last - first
            })
            .max()
            .unwrap_or(0);
        if count > best_count && count * 5 >= (bottom - top) * 3 {
            best_count = count;
            best = Some(x);
        }
    }
    best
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
