use scattershot_core::{Point, Rect};

use super::Axis;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Neighbors {
    before: usize,
    after: usize,
}

impl Neighbors {
    pub(super) fn nearest(candidates: &[Rect], moving: Rect, axis: Axis) -> Option<Self> {
        let mut before = None;
        let mut after = None;
        let [min, max] = axis.span(moving);
        for (index, &rect) in candidates.iter().enumerate() {
            if overlap(moving, rect, axis).is_none() {
                continue;
            }
            let [start, end] = axis.span(rect);
            if end <= min && before.is_none_or(|(_, edge)| end > edge) {
                before = Some((index, end));
            }
            if start >= max && after.is_none_or(|(_, edge)| start < edge) {
                after = Some((index, start));
            }
        }
        Some(Self {
            before: before?.0,
            after: after?.0,
        })
    }

    pub(super) fn offset(
        self,
        candidates: &[Rect],
        moving: Rect,
        axis: Axis,
        motion: f32,
        [original_min, original_max]: [f32; 2],
    ) -> Option<(f32, f32)> {
        let [before, after] = [candidates[self.before], candidates[self.after]];
        overlap(moving, before, axis)?;
        overlap(moving, after, axis)?;
        let [min, max] = axis.span(moving);
        let before_edge = axis.span(before)[1];
        let after_edge = axis.span(after)[0];
        let left_gap = min - before_edge;
        let right_gap = after_edge - max;
        if left_gap < 0.0 || right_gap < 0.0 {
            return None;
        }
        let difference = right_gap - left_gap;
        // Round the absolute translation down so an indivisible pixel belongs
        // to the right or bottom gap and the result cannot oscillate.
        let min_shift = before_edge - original_min;
        let max_shift = after_edge - original_max;
        let shift = min_shift.midpoint(max_shift).floor().max(min_shift.ceil());
        if shift > max_shift {
            return None;
        }
        let offset = shift - motion;
        Some((offset, difference.abs()))
    }

    pub(super) fn measurements(
        self,
        candidates: &[Rect],
        moving: Rect,
        axis: Axis,
    ) -> [Option<[Point; 2]>; 2] {
        let [before, after] = [candidates[self.before], candidates[self.after]];
        let [min, max] = axis.span(moving);
        [
            overlap(moving, before, axis).map(|across| {
                [
                    axis.point(axis.span(before)[1], across),
                    axis.point(min, across),
                ]
            }),
            overlap(moving, after, axis).map(|across| {
                [
                    axis.point(max, across),
                    axis.point(axis.span(after)[0], across),
                ]
            }),
        ]
    }
}

fn overlap(moving: Rect, target: Rect, axis: Axis) -> Option<f32> {
    let across = axis.across();
    let [min, max] = across.span(moving);
    let [start, end] = across.span(target);
    let start = start.max(min);
    let end = end.min(max);
    (start < end).then_some(start.midpoint(end))
}
