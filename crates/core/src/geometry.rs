/// A position in image pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Point) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    pub fn translate(self, dx: f32, dy: f32) -> Point {
        Point::new(self.x + dx, self.y + dy)
    }

    pub fn rounded(self) -> Point {
        Point::new(self.x.round(), self.y.round())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// An axis-aligned rectangle whose `min` is never right of or below its `max`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    min: Point,
    max: Point,
}

impl Rect {
    pub fn from_corners(a: Point, b: Point) -> Self {
        Self {
            min: Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: Point::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    pub fn enclosing(points: &[Point]) -> Option<Self> {
        let (first, rest) = points.split_first()?;
        let bounds = rest
            .iter()
            .fold(Self::from_corners(*first, *first), |bounds, point| Self {
                min: Point::new(bounds.min.x.min(point.x), bounds.min.y.min(point.y)),
                max: Point::new(bounds.max.x.max(point.x), bounds.max.y.max(point.y)),
            });
        Some(bounds)
    }

    pub fn from_origin_size(origin: Point, size: Size) -> Self {
        Self::from_corners(origin, origin.translate(size.width, size.height))
    }

    pub fn min(self) -> Point {
        self.min
    }

    pub fn max(self) -> Point {
        self.max
    }

    pub fn width(self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(self) -> f32 {
        self.max.y - self.min.y
    }

    /// Clockwise from the top left: top left, top right, bottom right, bottom left.
    /// The corner opposite index `i` is `(i + 2) % 4`.
    pub fn corners(self) -> [Point; 4] {
        [
            self.min,
            Point::new(self.max.x, self.min.y),
            self.max,
            Point::new(self.min.x, self.max.y),
        ]
    }

    pub fn contains(self, point: Point) -> bool {
        (self.min.x..=self.max.x).contains(&point.x) && (self.min.y..=self.max.y).contains(&point.y)
    }

    pub fn expand(self, margin: f32) -> Rect {
        Rect::from_corners(
            self.min.translate(-margin, -margin),
            self.max.translate(margin, margin),
        )
    }

    pub fn translate(self, dx: f32, dy: f32) -> Rect {
        Rect {
            min: self.min.translate(dx, dy),
            max: self.max.translate(dx, dy),
        }
    }

    pub fn union(self, other: Rect) -> Rect {
        Rect::from_corners(
            Point::new(self.min.x.min(other.min.x), self.min.y.min(other.min.y)),
            Point::new(self.max.x.max(other.max.x), self.max.y.max(other.max.y)),
        )
    }

    /// Where `self` lands when `from` is moved and scaled onto `to`.
    pub fn project(self, from: Rect, to: Rect) -> Rect {
        let map = |point: Point| {
            to.min.translate(
                (point.x - from.min.x) * to.width() / from.width(),
                (point.y - from.min.y) * to.height() / from.height(),
            )
        };
        Rect::from_corners(map(self.min), map(self.max))
    }

    /// The rectangle with both corners on whole pixels.
    pub fn rounded(self) -> Rect {
        Rect::from_corners(self.min.rounded(), self.max.rounded())
    }

    pub fn contains_rect(self, other: Rect) -> bool {
        self.contains(other.min) && self.contains(other.max)
    }

    /// Whether the two share some area; touching edges share none.
    pub fn overlaps(self, other: Rect) -> bool {
        self.min.x < other.max.x
            && other.min.x < self.max.x
            && self.min.y < other.max.y
            && other.min.y < self.max.y
    }

    /// Distance from `point` to the nearest point on the outline, inside or out.
    pub fn distance_to_outline(self, point: Point) -> f32 {
        let corners = self.corners();
        (0..4)
            .map(|index| distance_to_segment(point, corners[index], corners[(index + 1) % 4]))
            .fold(f32::INFINITY, f32::min)
    }
}

pub fn distance_to_segment(point: Point, start: Point, end: Point) -> f32 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length_squared = dx * dx + dy * dy;
    if length_squared == 0.0 {
        return point.distance(start);
    }

    let along = ((point.x - start.x) * dx + (point.y - start.y) * dy) / length_squared;
    let t = along.clamp(0.0, 1.0);
    point.distance(Point::new(start.x + t * dx, start.y + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_distance_is_measured_from_inside_too() {
        let rect = Rect::from_corners(Point::new(0.0, 0.0), Point::new(100.0, 50.0));

        assert_eq!(rect.distance_to_outline(Point::new(50.0, 25.0)), 25.0);
        assert_eq!(rect.distance_to_outline(Point::new(50.0, 60.0)), 10.0);
    }

    #[test]
    fn segment_distance_clamps_to_the_ends() {
        let start = Point::new(0.0, 0.0);
        let end = Point::new(10.0, 0.0);

        assert_eq!(distance_to_segment(Point::new(5.0, 3.0), start, end), 3.0);
        assert_eq!(distance_to_segment(Point::new(14.0, 3.0), start, end), 5.0);
    }
}
