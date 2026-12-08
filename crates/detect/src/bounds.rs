use scattershot_core::{Point, Rect};

#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

impl Bounds {
    pub const EMPTY: Self = Self {
        left: usize::MAX,
        top: usize::MAX,
        right: 0,
        bottom: 0,
    };

    pub fn from_rect(rect: Rect, width: usize, height: usize) -> Self {
        Self {
            left: (rect.min().x.floor() as usize).min(width),
            top: (rect.min().y.floor() as usize).min(height),
            right: (rect.max().x.ceil() as usize).min(width),
            bottom: (rect.max().y.ceil() as usize).min(height),
        }
    }

    pub fn to_rect(self) -> Rect {
        Rect::from_corners(
            Point::new(self.left as f32, self.top as f32),
            Point::new(self.right as f32, self.bottom as f32),
        )
    }

    pub fn include(&mut self, other: Self) {
        self.left = self.left.min(other.left);
        self.top = self.top.min(other.top);
        self.right = self.right.max(other.right);
        self.bottom = self.bottom.max(other.bottom);
    }

    pub fn width(self) -> usize {
        self.right.saturating_sub(self.left)
    }

    pub fn height(self) -> usize {
        self.bottom.saturating_sub(self.top)
    }

    pub fn area(self) -> usize {
        self.width() * self.height()
    }

    pub fn contains(self, other: Self) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }

    pub fn encloses_glyphs(self, other: Self) -> bool {
        // Anti-aliased glyphs can extend a pixel beyond an OCR line's bounds.
        other.left.saturating_add(1) >= self.left
            && other.top.saturating_add(1) >= self.top
            && other.right.saturating_sub(1) <= self.right
            && other.bottom.saturating_sub(1) <= self.bottom
    }

    pub fn is_near_duplicate(self, other: Self) -> bool {
        self.left.abs_diff(other.left) <= 2
            && self.top.abs_diff(other.top) <= 2
            && self.right.abs_diff(other.right) <= 2
            && self.bottom.abs_diff(other.bottom) <= 2
            && self.width().abs_diff(other.width()) <= self.width() / 5
            && self.height().abs_diff(other.height()) <= self.height() / 5
    }
}
