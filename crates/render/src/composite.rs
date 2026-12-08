use scattershot_core::{
    Annotation, Document, NoteTarget, Point, Rect, Shape, Size, arrow_geometry, note_layout,
    text_origin,
};
use tiny_skia::{FillRule, IntSize, LineCap, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

use crate::sprite::{badge, note_label, paint, text_label};

/// The screenshot with every annotation drawn over it, at the screenshot's
/// resolution.
///
/// `rgba` is straight (not premultiplied) RGBA, row-major, four bytes for each
/// of the document's `width * height` pixels.
pub fn composite(document: &Document, rgba: &[u8]) -> Pixmap {
    let mut pixmap = premultiplied(rgba, document.width(), document.height());
    let image = document.size();
    for (annotation, number) in document.numbered() {
        draw_annotation(&mut pixmap, annotation, number, image);
    }
    pixmap
}

fn premultiplied(rgba: &[u8], width: u32, height: u32) -> Pixmap {
    let size = IntSize::from_wh(width, height).expect("a screenshot has a positive size");
    let (pixels, _) = rgba.as_chunks::<4>();
    let data = pixels
        .iter()
        .flat_map(|&[red, green, blue, alpha]| {
            let scale = |channel: u8| ((u16::from(channel) * u16::from(alpha) + 127) / 255) as u8;
            [scale(red), scale(green), scale(blue), alpha]
        })
        .collect();
    Pixmap::from_vec(data, size).expect("the buffer holds width * height pixels")
}

fn draw_annotation(pixmap: &mut Pixmap, annotation: &Annotation, number: Option<u32>, image: Size) {
    let style = &annotation.style;
    match &annotation.shape {
        Shape::Arrow { from, to } => {
            let geometry = arrow_geometry(*from, *to, style);
            stroke_line(pixmap, *from, geometry.shaft_end, annotation);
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
        Shape::Box { rect } => stroke_rect(pixmap, *rect, annotation),
        Shape::Text { origin, text } => {
            if let Some(label) = text_label(text, style) {
                stamp(pixmap, &label, text_origin(*origin));
            }
        }
        Shape::Note { target, comment } => {
            if let NoteTarget::Region(rect) = target {
                stroke_rect(pixmap, *rect, annotation);
            }
            let label = note_label(comment, style);
            let label_size = label.as_ref().map(pixmap_size);
            let badge = badge(
                number.expect("Document::numbered numbers every note"),
                style,
            );
            let badge_size = pixmap_size(&badge);
            let layout = note_layout(*target, badge_size, label_size, image);
            stamp(pixmap, &badge, layout.badge_origin);
            if let (Some(label), Some(origin)) = (label, layout.label_origin) {
                stamp(pixmap, &label, origin);
            }
        }
    }
}

fn pixmap_size(pixmap: &Pixmap) -> Size {
    Size::new(pixmap.width() as f32, pixmap.height() as f32)
}

fn stroke_line(pixmap: &mut Pixmap, from: Point, to: Point, annotation: &Annotation) {
    let mut path = PathBuilder::new();
    path.move_to(from.x, from.y);
    path.line_to(to.x, to.y);
    if let Some(path) = path.finish() {
        pixmap.stroke_path(
            &path,
            &paint(annotation.style.color),
            &Stroke {
                width: annotation.style.size,
                line_cap: LineCap::Round,
                ..Stroke::default()
            },
            Transform::identity(),
            None,
        );
    }
}

fn stroke_rect(pixmap: &mut Pixmap, rect: Rect, annotation: &Annotation) {
    let Some(bounds) =
        tiny_skia::Rect::from_ltrb(rect.min().x, rect.min().y, rect.max().x, rect.max().y)
    else {
        return;
    };
    pixmap.stroke_path(
        &PathBuilder::from_rect(bounds),
        &paint(annotation.style.color),
        &Stroke {
            width: annotation.style.size,
            ..Stroke::default()
        },
        Transform::identity(),
        None,
    );
}

/// Sprites land on whole pixels, as the editor draws them, so text is not
/// resampled on the way into the export.
fn stamp(pixmap: &mut Pixmap, sprite: &Pixmap, origin: Point) {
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
    fn a_note_label_at_the_edge_stays_inside_the_export() {
        let mut document = Document::new(200, 60);
        document.add(
            Style {
                color: Color::rgb(0, 90, 255),
                size: 2.0,
            },
            Shape::Note {
                target: NoteTarget::Point(Point::new(195.0, 30.0)),
                comment: "Label overflows its button".to_owned(),
            },
        );

        let pixmap = composite(&document, &white(200, 60));

        let blue_columns = (0..150)
            .filter(|&x| {
                (0..60).any(|y| pixel(&pixmap, x, y)[2] == 255 && pixel(&pixmap, x, y)[0] < 100)
            })
            .count();
        assert!(
            blue_columns > 50,
            "the comment chip is drawn left of the badge"
        );
    }
}
