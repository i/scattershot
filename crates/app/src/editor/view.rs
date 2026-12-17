use egui::{Pos2, Rect, Response, Ui, Vec2, vec2};
use scattershot_core::{Point, Rect as ImageRect};

pub(crate) const FIT_MARGIN: f32 = 36.0;

pub(crate) fn fit_ratio(image_points: Vec2, canvas_size: Vec2) -> f32 {
    let room = (canvas_size - Vec2::splat(FIT_MARGIN * 2.0)).max(Vec2::splat(1.0));
    (room.x / image_points.x)
        .min(room.y / image_points.y)
        .min(1.0)
}

const MIN_SCALE: f32 = 0.02;
const MAX_SCALE: f32 = 32.0;

pub(super) struct Viewport {
    image: ImageRect,
    view: Option<View>,
    /// Follow the window size until the user zooms or pans.
    fitted: bool,
    canvas_rect: Rect,
}

impl Viewport {
    pub fn new(image: ImageRect) -> Self {
        Self {
            image,
            view: None,
            fitted: true,
            canvas_rect: Rect::NOTHING,
        }
    }

    pub fn layout(&mut self, rect: Rect, pixels_per_point: f32, image: ImageRect) {
        if self.image != image {
            self.image = image;
            self.refit();
        }
        if self.view.is_none() || (self.fitted && rect != self.canvas_rect) {
            self.view = Some(View::fit(image, rect, pixels_per_point));
        } else if let Some(view) = &mut self.view {
            // The window can move to a display with a different scale.
            view.pixels_per_point = pixels_per_point;
        }
        self.canvas_rect = rect;
    }

    pub fn navigate(&mut self, ui: &Ui, response: &Response) {
        if !response.hovered() {
            return;
        }
        let (zoom, scroll, pointer) = ui.input(|input| {
            (
                input.zoom_delta(),
                input.smooth_scroll_delta(),
                input.pointer.hover_pos(),
            )
        });
        let view = self.view.as_mut().expect("the canvas is already laid out");
        if zoom != 1.0
            && let Some(pointer) = pointer
        {
            view.zoom_around(zoom, pointer);
            self.fitted = false;
        }
        if scroll != Vec2::ZERO {
            view.origin += scroll;
            self.fitted = false;
        }
    }

    pub fn refit(&mut self) {
        self.fitted = true;
        self.view = None;
    }

    pub fn image_at(&self, pointer: Pos2) -> Option<Point> {
        if !self.canvas_rect.contains(pointer) {
            return None;
        }
        let pixel = self.view?.to_image(pointer);
        self.image.contains(pixel).then_some(pixel)
    }

    pub fn view(&self) -> View {
        self.view.expect("the canvas is already laid out")
    }

    pub fn zoom_percent(&self, pixels_per_point: f32) -> Option<f32> {
        self.view
            .map(|view| view.length_to_screen(1.0) * pixels_per_point * 100.0)
    }
}

/// Maps image pixels to screen points.
#[derive(Clone, Copy, Debug)]
pub(super) struct View {
    /// Screen points per image pixel.
    scale: f32,
    /// Where the image's top-left corner would be without snapping. Kept
    /// exact so pans smaller than a physical pixel still add up.
    origin: Pos2,
    pixels_per_point: f32,
}

impl View {
    /// The whole image centered in `canvas`, magnified to at most one image
    /// pixel per physical pixel, so a screenshot never opens blurrier than it is.
    fn fit(image: ImageRect, canvas: Rect, pixels_per_point: f32) -> Self {
        let image_px = vec2(image.width(), image.height());
        let scale = fit_ratio(image_px / pixels_per_point, canvas.size()) / pixels_per_point;
        let size = image_px * scale;
        Self {
            scale,
            origin: canvas.center() - size / 2.0 - vec2(image.min().x, image.min().y) * scale,
            pixels_per_point,
        }
    }

    /// The top-left corner on a whole physical pixel. Off the pixel grid, even
    /// a 100% view resamples every pixel and softens text.
    fn snapped_origin(self) -> Pos2 {
        ((self.origin.to_vec2() * self.pixels_per_point).round() / self.pixels_per_point).to_pos2()
    }

    pub fn to_screen(self, point: Point) -> Pos2 {
        self.snapped_origin() + vec2(point.x, point.y) * self.scale
    }

    pub fn to_image(self, position: Pos2) -> Point {
        let offset = (position - self.snapped_origin()) / self.scale;
        Point::new(offset.x, offset.y)
    }

    pub fn length_to_image(self, points: f32) -> f32 {
        points / self.scale
    }

    pub fn length_to_screen(self, pixels: f32) -> f32 {
        pixels * self.scale
    }

    pub fn rect_to_screen(&self, rect: scattershot_core::Rect) -> Rect {
        Rect::from_min_max(self.to_screen(rect.min()), self.to_screen(rect.max()))
    }

    /// Zooms by `factor`, keeping the image point under `anchor` where it is.
    fn zoom_around(&mut self, factor: f32, anchor: Pos2) {
        let fixed = self.to_image(anchor);
        self.scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        self.origin = anchor - vec2(fixed.x, fixed.y) * self.scale;
    }
}

#[cfg(test)]
mod tests {
    use egui::{Rect, pos2, vec2};
    use scattershot_core::{Point, Rect as ImageRect};

    use super::View;

    fn is_whole_physical_pixel(position: egui::Pos2, pixels_per_point: f32) -> bool {
        let physical = position.to_vec2() * pixels_per_point;
        physical.x.fract() == 0.0 && physical.y.fract() == 0.0
    }

    #[test]
    fn a_fitted_image_starts_on_a_whole_physical_pixel() {
        // Centering 801 x 401 pixels at 2x in this canvas lands on a quarter point.
        let canvas = Rect::from_min_size(pos2(0.0, 30.25), vec2(600.0, 500.0));
        let image = ImageRect::from_corners(Point::default(), Point::new(801.0, 401.0));
        let view = View::fit(image, canvas, 2.0);

        assert!(is_whole_physical_pixel(
            view.to_screen(Point::new(0.0, 0.0)),
            2.0
        ));
    }

    #[test]
    fn slow_pans_accumulate_and_stay_on_whole_physical_pixels() {
        let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 500.0));
        let image = ImageRect::from_corners(Point::default(), Point::new(800.0, 400.0));
        let mut view = View::fit(image, canvas, 2.0);
        let start = view.to_screen(Point::new(0.0, 0.0));
        for _ in 0..5 {
            view.origin.x += 0.2;
            assert!(is_whole_physical_pixel(
                view.to_screen(Point::new(0.0, 0.0)),
                2.0
            ));
        }

        assert_eq!(view.to_screen(Point::new(0.0, 0.0)).x, start.x + 1.0);
    }
}
