//! Where the parts of a mark go. The editor and the exporter both place marks
//! through these, so the two cannot drift apart.

use crate::{Point, Style};

pub struct ArrowGeometry {
    /// The shaft runs from the arrow's start to here, which is inside the head
    /// so the shaft's round cap never pokes out past the head's sides.
    pub shaft_end: Point,
    /// Tip first, then the two barbs.
    pub head: [Point; 3],
}

pub fn arrow_geometry(from: Point, to: Point, style: &Style) -> ArrowGeometry {
    let length = from.distance(to);
    if length == 0.0 {
        return ArrowGeometry {
            shaft_end: to,
            head: [to; 3],
        };
    }

    let head_length = (style.size * 4.5).min(length);
    let half_width = head_length * 0.55;
    let direction = ((to.x - from.x) / length, (to.y - from.y) / length);
    let normal = (-direction.1, direction.0);
    let base = to.translate(-direction.0 * head_length, -direction.1 * head_length);

    ArrowGeometry {
        shaft_end: to.translate(
            -direction.0 * head_length * 0.5,
            -direction.1 * head_length * 0.5,
        ),
        head: [
            to,
            base.translate(normal.0 * half_width, normal.1 * half_width),
            base.translate(-normal.0 * half_width, -normal.1 * half_width),
        ],
    }
}

/// Snaps the text sprite's top-left to whole image pixels so the preview and
/// export agree without needing to resample the sprite at export resolution.
pub fn text_origin(origin: Point) -> Point {
    origin.rounded()
}

/// A flattened stroke centerline in image pixels, rounding corners at the
/// midpoints between samples. The original endpoints are preserved.
pub fn smooth_stroke(points: &[Point]) -> impl Iterator<Item = Point> + '_ {
    points.first().copied().into_iter().chain(
        points
            .windows(3)
            .enumerate()
            .flat_map(|(index, window)| {
                let control = window[1];
                let start = midpoint(window[0], control);
                let end = midpoint(control, window[2]);
                // Subdivide only where the curve would visibly depart from its chord.
                let steps = (control.distance(midpoint(start, end)) * 2.0)
                    .sqrt()
                    .ceil()
                    .max(1.0) as u32;
                let first = u32::from(index != 0);
                (first..=steps).map(move |step| {
                    let t = step as f32 / steps as f32;
                    let u = 1.0 - t;
                    Point::new(
                        u * u * start.x + 2.0 * u * t * control.x + t * t * end.x,
                        u * u * start.y + 2.0 * u * t * control.y + t * t * end.y,
                    )
                })
            })
            .chain(points.get(1..).and_then(|rest| rest.last()).copied()),
    )
}

fn midpoint(a: Point, b: Point) -> Point {
    Point::new(a.x.midpoint(b.x), a.y.midpoint(b.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    const STYLE: Style = Style {
        color: Color::BLACK,
        size: 4.0,
    };

    #[test]
    fn a_short_arrow_keeps_its_head_inside_its_length() {
        let from = Point::new(0.0, 0.0);
        let to = Point::new(5.0, 0.0);
        let geometry = arrow_geometry(from, to, &STYLE);

        assert!(
            geometry
                .head
                .iter()
                .all(|point| point.x >= 0.0 && point.x <= 5.0)
        );
    }
}
