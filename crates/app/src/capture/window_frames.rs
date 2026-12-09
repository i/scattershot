use scattershot_core::{Point, Rect, Size};

use super::WindowFrame;

pub(super) struct DesktopWindow {
    pub rect: Rect,
    pub app: String,
    pub title: String,
    pub layer: i32,
    pub alpha: f64,
}

pub(super) fn frames_on_display(
    windows: &[DesktopWindow],
    origin: Point,
    scale: f32,
    pixels: Size,
) -> Vec<WindowFrame> {
    let to_pixel = |point: Point| {
        Point::new(
            ((point.x - origin.x) * scale)
                .round()
                .clamp(0.0, pixels.width),
            ((point.y - origin.y) * scale)
                .round()
                .clamp(0.0, pixels.height),
        )
    };

    windows
        .iter()
        .filter(|window| {
            window.layer == 0
                && window.alpha > 0.0
                && window.rect.width() >= 40.0
                && window.rect.height() >= 40.0
        })
        .filter_map(|window| {
            let min = to_pixel(window.rect.min());
            let max = to_pixel(window.rect.max());
            (min.x < max.x && min.y < max.y).then(|| WindowFrame {
                rect: Rect::from_corners(min, max),
                app: window.app.clone(),
                title: window.title.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_origin_size(Point::new(x, y), Size::new(width, height))
    }

    fn window(app: &str, rect: Rect) -> DesktopWindow {
        DesktopWindow {
            rect,
            app: app.into(),
            title: format!("{app} title"),
            layer: 0,
            alpha: 1.0,
        }
    }

    #[test]
    fn clips_spanning_windows_to_each_display_in_front_to_back_order() {
        let windows = [
            window("Left", rect(-85.0, 0.0, 55.0, 40.0)),
            window("Across", rect(-25.4, 10.3, 86.0, 50.2)),
            window("Outside", rect(180.0, 10.0, 80.0, 80.0)),
            window("Right", rect(60.0, 20.0, 60.0, 80.0)),
        ];
        let left = frames_on_display(
            &windows,
            Point::new(-100.0, -20.0),
            2.0,
            Size::new(200.0, 160.0),
        );
        let right = frames_on_display(&windows, Point::default(), 1.0, Size::new(100.0, 100.0));

        assert_eq!(
            left,
            [
                WindowFrame {
                    rect: rect(30.0, 40.0, 110.0, 80.0),
                    app: "Left".into(),
                    title: "Left title".into(),
                },
                WindowFrame {
                    rect: rect(149.0, 61.0, 51.0, 99.0),
                    app: "Across".into(),
                    title: "Across title".into(),
                },
            ],
        );
        assert_eq!(
            right,
            [
                WindowFrame {
                    rect: rect(0.0, 10.0, 61.0, 51.0),
                    app: "Across".into(),
                    title: "Across title".into(),
                },
                WindowFrame {
                    rect: rect(60.0, 20.0, 40.0, 80.0),
                    app: "Right".into(),
                    title: "Right title".into(),
                },
            ],
        );
    }

    #[test]
    fn excludes_tiny_transparent_nonstandard_and_subpixel_windows() {
        let windows = [
            window("Too narrow", rect(10.0, 10.0, 39.0, 50.0)),
            window("Too short", rect(10.0, 10.0, 50.0, 39.0)),
            DesktopWindow {
                layer: 1,
                ..window("Floating", rect(10.0, 10.0, 50.0, 50.0))
            },
            DesktopWindow {
                alpha: 0.0,
                ..window("Invisible", rect(10.0, 10.0, 50.0, 50.0))
            },
            window("Rounded off", rect(99.8, 10.0, 50.0, 50.0)),
            DesktopWindow {
                alpha: 0.25,
                ..window("Ordinary", rect(10.0, 10.0, 40.0, 40.0))
            },
        ];
        let frames = frames_on_display(&windows, Point::default(), 1.0, Size::new(100.0, 100.0));

        assert_eq!(
            frames,
            [WindowFrame {
                rect: rect(10.0, 10.0, 40.0, 40.0),
                app: "Ordinary".into(),
                title: "Ordinary title".into(),
            }],
        );
    }
}
