use egui::{Pos2, Rect, Response, Ui, Vec2, vec2};
use scattershot_core::{Point, Size};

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
    image: Size,
    view: Option<View>,
    /// Follow the window size until the user zooms or pans.
    fitted: bool,
    canvas_rect: Rect,
}

impl Viewport {
    pub fn new(image: Size) -> Self {
        Self {
            image,
            view: None,
            fitted: true,
            canvas_rect: Rect::NOTHING,
        }
    }

    pub fn layout(&mut self, rect: Rect, pixels_per_point: f32) {
        if self.view.is_none() || (self.fitted && rect != self.canvas_rect) {
            self.view = Some(View::fit(self.image, rect, pixels_per_point));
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
        ((0.0..=self.image.width).contains(&pixel.x)
            && (0.0..=self.image.height).contains(&pixel.y))
        .then_some(pixel)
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
    /// Where the image's top-left corner is on screen.
    origin: Pos2,
}

impl View {
    /// The whole image centered in `canvas`, magnified to at most one image
    /// pixel per physical pixel, so a screenshot never opens blurrier than it is.
    fn fit(image: Size, canvas: Rect, pixels_per_point: f32) -> Self {
        let image_px = vec2(image.width, image.height);
        let scale = fit_ratio(image_px / pixels_per_point, canvas.size()) / pixels_per_point;
        let size = image_px * scale;
        Self {
            scale,
            origin: canvas.center() - size / 2.0,
        }
    }

    pub fn to_screen(self, point: Point) -> Pos2 {
        self.origin + vec2(point.x, point.y) * self.scale
    }

    pub fn to_image(self, position: Pos2) -> Point {
        let offset = (position - self.origin) / self.scale;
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
