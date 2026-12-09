use scattershot_core::{
    Annotation, Document, Point, Rect, Shape, arrow_geometry, smooth_stroke, text_origin,
};
use tiny_skia::{FillRule, LineCap, LineJoin, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

use crate::pixels::Screenshot;
use crate::sprite::{paint, text_label};

/// The screenshot with every annotation drawn over it, at the screenshot's
/// resolution.
///
/// `rgba` is straight (not premultiplied) RGBA, row-major, four bytes for each
/// of the document's `width * height` pixels.
pub fn composite(document: &Document, rgba: &[u8]) -> Pixmap {
    let mut pixmap = Screenshot::new(document.width(), document.height(), rgba).pixmap();
    draw_annotations(&mut pixmap, document);
    pixmap
}

/// Draws every annotation over `pixmap`, which has the document's size.
pub(crate) fn draw_annotations(pixmap: &mut Pixmap, document: &Document) {
    for annotation in document.annotations() {
        draw_annotation(pixmap, annotation);
    }
}

fn draw_annotation(pixmap: &mut Pixmap, annotation: &Annotation) {
    let style = &annotation.style;
    match &annotation.shape {
        Shape::Arrow { from, to } => {
            let geometry = arrow_geometry(*from, *to, style);
            stroke_line(pixmap, [*from, geometry.shaft_end], annotation);
            let mut head = PathBuilder::new();
            head.move_to(geometry.head[0].x, geometry.head[0].y);
            head.line_to(geometry.head[1].x, geometry.head[1].y);
            head.line_to(geometry.head[2].x, geometry.head[2].y);
            head.close();
            if let Some(head) = head.finish() {
                pixmap.fill_path(
                    &head,
                    &paint(style.color),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        Shape::Rect { rect, filled } | Shape::Ellipse { rect, filled } => {
            draw_shape(pixmap, *rect, *filled, annotation);
        }
        Shape::Stroke { points } => stroke_line(pixmap, smooth_stroke(points), annotation),
        Shape::Text { origin, text } => {
            if let Some(label) = text_label(text, style) {
                stamp(pixmap, &label, text_origin(*origin));
            }
        }
    }
}

fn stroke_line(
    pixmap: &mut Pixmap,
    points: impl IntoIterator<Item = Point>,
    annotation: &Annotation,
) {
    let mut points = points.into_iter();
    let Some(start) = points.next() else {
        return;
    };
    let mut path = PathBuilder::new();
    path.move_to(start.x, start.y);
    for point in points {
        path.line_to(point.x, point.y);
    }
    if let Some(path) = path.finish() {
        pixmap.stroke_path(
            &path,
            &paint(annotation.style.color),
            &Stroke {
                width: annotation.style.size,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            },
            Transform::identity(),
            None,
        );
    }
}

fn draw_shape(pixmap: &mut Pixmap, rect: Rect, filled: bool, annotation: &Annotation) {
    let Some(bounds) =
        tiny_skia::Rect::from_ltrb(rect.min().x, rect.min().y, rect.max().x, rect.max().y)
    else {
        return;
    };
    let path = if matches!(annotation.shape, Shape::Ellipse { .. }) {
        let Some(path) = PathBuilder::from_oval(bounds) else {
            return;
        };
        path
    } else {
        PathBuilder::from_rect(bounds)
    };
    let paint = paint(annotation.style.color.with_alpha(255));
    if filled {
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    } else {
        pixmap.stroke_path(
            &path,
            &paint,
            &Stroke {
                width: annotation.style.size,
                ..Stroke::default()
            },
            Transform::identity(),
            None,
        );
    }
}

/// Sprites land on whole pixels, as the editor draws them, so text is not
/// resampled on the way into the export.
pub(crate) fn stamp(pixmap: &mut Pixmap, sprite: &Pixmap, origin: Point) {
    pixmap.draw_pixmap(
        origin.x as i32,
        origin.y as i32,
        sprite.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}

#[cfg(test)]
mod tests {
    use scattershot_core::{Color, Style};

    use super::*;

    fn white(width: u32, height: u32) -> Vec<u8> {
        vec![255; (width * height * 4) as usize]
    }

    fn pixel(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let color = pixmap.pixel(x, y).unwrap().demultiply();
        [color.red(), color.green(), color.blue(), color.alpha()]
    }

    #[test]
    fn draws_marks_over_the_screenshot_and_leaves_the_rest() {
        let red = Color::rgb(255, 0, 0);
        let mut document = Document::new(100, 50);
        document.add(
            Style {
                color: red,
                size: 4.0,
            },
            Shape::Arrow {
                from: Point::new(10.0, 25.0),
                to: Point::new(90.0, 25.0),
            },
        );

        let pixmap = composite(&document, &white(100, 50));

        assert_eq!(pixel(&pixmap, 40, 25), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixmap, 40, 5), [255, 255, 255, 255]);
    }

    #[test]
    fn a_filled_ellipse_paints_the_interior_but_not_the_bounds_corners() {
        let rect = Rect::from_corners(Point::new(10.0, 10.0), Point::new(50.0, 40.0));
        let pixmap = composite_mark(Shape::Ellipse { rect, filled: true });
        assert_eq!(pixel(&pixmap, 30, 25), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixmap, 12, 12), [255, 255, 255, 255]);
    }

    #[test]
    fn an_outlined_rectangle_leaves_the_center_untouched() {
        let rect = Rect::from_corners(Point::new(10.0, 10.0), Point::new(50.0, 40.0));
        let pixmap = composite_mark(Shape::Rect {
            rect,
            filled: false,
        });
        assert_eq!(pixel(&pixmap, 10, 25), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixmap, 30, 25), [255, 255, 255, 255]);
    }

    #[test]
    fn a_stroke_paints_a_continuous_path_with_round_caps() {
        let pixmap = composite_mark(Shape::Stroke {
            points: vec![
                Point::new(10.0, 10.0),
                Point::new(30.0, 10.0),
                Point::new(30.0, 40.0),
                Point::new(30.0, 50.0),
            ],
        });
        assert_eq!(pixel(&pixmap, 9, 10), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixmap, 20, 10), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixmap, 30, 40), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixmap, 20, 30), [255, 255, 255, 255]);
    }

    fn composite_mark(shape: Shape) -> Pixmap {
        let mut document = Document::new(60, 60);
        document.add(
            Style {
                color: Color::rgb(255, 0, 0),
                size: 4.0,
            },
            shape,
        );
        composite(&document, &white(60, 60))
    }
}
