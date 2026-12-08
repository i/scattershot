//! Where the parts of a mark go. The editor and the exporter both place marks
//! through these, so the two cannot drift apart.

use crate::{NoteTarget, Point, Size, Style};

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

pub struct NoteLayout {
    pub badge_origin: Point,
    pub label_origin: Option<Point>,
}

/// Places the badge as close as possible to the note's anchor. The comment
/// goes right, left, below, or above, in that order, based on the room along
/// the placement axis. If neither vertical side fits, it uses the one with
/// more room (below on ties). Sizes and returned top-left origins are whole
/// image pixels. A sprite can cross an edge only if it is larger than the image.
pub fn note_layout(
    target: NoteTarget,
    badge: Size,
    label: Option<Size>,
    image: Size,
) -> NoteLayout {
    let badge_center = match target {
        NoteTarget::Point(point) => point,
        NoteTarget::Region(rect) => rect.min(),
    };
    let badge_origin = fit_sprite(
        badge_center.translate(-badge.width / 2.0, -badge.height / 2.0),
        badge,
        image,
    );
    let label_origin = label.map(|label| {
        let badge_right = badge_origin.x + badge.width;
        let badge_bottom = badge_origin.y + badge.height;
        let beside_y = badge_origin.y + (badge.height - label.height) / 2.0;
        let origin = if label.width <= image.width - badge_right {
            Point::new(badge_right, beside_y)
        } else if label.width <= badge_origin.x {
            Point::new(badge_origin.x - label.width, beside_y)
        } else {
            let room_below = image.height - badge_bottom;
            let room_above = badge_origin.y;
            let place_below = label.height <= room_below
                || (label.height > room_above && room_below >= room_above);
            let y = if place_below {
                badge_bottom
            } else {
                badge_origin.y - label.height
            };
            Point::new(badge_origin.x + (badge.width - label.width) / 2.0, y)
        };
        fit_sprite(origin, label, image)
    });

    NoteLayout {
        badge_origin,
        label_origin,
    }
}

fn fit_sprite(origin: Point, sprite: Size, image: Size) -> Point {
    let origin = origin.rounded();
    Point::new(
        origin.x.clamp(0.0, (image.width - sprite.width).max(0.0)),
        origin.y.clamp(0.0, (image.height - sprite.height).max(0.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Rect};

    const STYLE: Style = Style {
        color: Color::BLACK,
        size: 4.0,
    };

    const BADGE: Size = Size::new(28.0, 28.0);

    #[test]
    fn a_note_near_the_right_edge_puts_its_comment_on_the_left() {
        let image = Size::new(400.0, 300.0);
        let label = Size::new(120.0, 30.0);
        let layout = note_layout(
            NoteTarget::Point(Point::new(380.0, 150.0)),
            BADGE,
            Some(label),
            image,
        );

        let origin = layout.label_origin.unwrap();
        assert!(origin.x + label.width < 380.0);
    }

    #[test]
    fn a_comment_too_wide_for_either_side_goes_below_its_badge() {
        let image = Size::new(200.0, 100.0);
        let label = Size::new(150.0, 30.0);
        let badge_center = Point::new(100.0, 2.0);
        let layout = note_layout(NoteTarget::Point(badge_center), BADGE, Some(label), image);

        let origin = layout.label_origin.unwrap();
        let label_rect = Rect::from_origin_size(origin, label);
        let image_rect = Rect::from_origin_size(Point::new(0.0, 0.0), image);
        assert!(origin.y >= layout.badge_origin.y + BADGE.height);
        assert_eq!(
            label_rect.union(image_rect),
            image_rect,
            "stays inside the image"
        );
    }

    #[test]
    fn note_sprite_origins_are_whole_pixels_inside_the_image() {
        let image = Size::new(200.0, 100.0);
        let label = Size::new(70.0, 30.0);
        let image_rect = Rect::from_origin_size(Point::default(), image);
        for anchor in [Point::new(52.3, 48.7), Point::new(1.2, 99.8)] {
            let layout = note_layout(NoteTarget::Point(anchor), BADGE, Some(label), image);

            for (origin, size) in [
                (layout.badge_origin, BADGE),
                (layout.label_origin.unwrap(), label),
            ] {
                assert_eq!(origin, Point::new(origin.x.round(), origin.y.round()));
                assert_eq!(
                    Rect::from_origin_size(origin, size).union(image_rect),
                    image_rect
                );
            }
        }
    }

    #[test]
    fn a_comment_that_fits_on_neither_vertical_side_uses_the_side_with_more_room() {
        let image = Size::new(200.0, 60.0);
        let label = Size::new(150.0, 30.0);
        for (badge_y, expected_y) in [(28.0, 30.0), (30.0, 30.0), (32.0, 0.0)] {
            let layout = note_layout(
                NoteTarget::Point(Point::new(100.0, badge_y)),
                BADGE,
                Some(label),
                image,
            );

            assert_eq!(layout.label_origin.unwrap().y, expected_y);
        }
    }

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
