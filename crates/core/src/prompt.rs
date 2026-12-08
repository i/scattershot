use std::fmt::Write;
use std::path::Path;

use crate::{MarkSpec, PixelPoint, PixelRect, Spec, TargetSpec};

/// Markdown to paste into a coding agent: where the files are and what each
/// note asks for. `directory` is where the spec's files were written.
pub fn prompt_markdown(spec: &Spec, directory: &Path, spec_file_name: &str) -> String {
    let image = &spec.image;
    let mut out = format!(
        "UI feedback from Scattershot. Coordinates are pixels in the {}x{} screenshot.\n\n",
        image.width, image.height,
    );
    out.push_str(&format!(
        "- Annotated: {}\n",
        directory.join(&image.annotated).display()
    ));
    out.push_str(&format!(
        "- Original: {}\n",
        directory.join(&image.original).display()
    ));
    out.push_str(&format!(
        "- Details: {}\n",
        directory.join(spec_file_name).display()
    ));

    if !spec.notes.is_empty() {
        out.push('\n');
        for note in &spec.notes {
            let target = match note.target {
                TargetSpec::Point(point) => format!("at {}", describe_point(point)),
                TargetSpec::Region(region) => format!("region {}", describe_region(region)),
            };
            let comment = if note.comment.is_empty() {
                "(no comment; see the image)"
            } else {
                &note.comment
            };
            write!(out, "{}. [{target}] ", note.number).expect("writing to a String cannot fail");
            push_list_text(&mut out, comment, "   ");
        }
    }

    if !spec.marks.is_empty() {
        out.push_str("\nAlso marked on the image:\n");
        for mark in &spec.marks {
            let line = match mark {
                MarkSpec::Arrow { from, to } => {
                    format!(
                        "arrow from {} to {}",
                        describe_point(*from),
                        describe_point(*to)
                    )
                }
                MarkSpec::Box { region } => format!("box {}", describe_region(*region)),
                MarkSpec::Text { origin, text } => {
                    format!("text at {}: \"{text}\"", describe_point(*origin))
                }
            };
            out.push_str("- ");
            push_list_text(&mut out, &line, "  ");
        }
    }

    out
}

fn push_list_text(out: &mut String, text: &str, indent: &str) {
    for (index, line) in text.split('\n').enumerate() {
        if index != 0 {
            out.push_str(indent);
        }
        out.push_str(line);
        out.push('\n');
    }
}

fn describe_point(point: PixelPoint) -> String {
    format!("({}, {})", point.x, point.y)
}

fn describe_region(region: PixelRect) -> String {
    format!(
        "({}, {}) {}x{}",
        region.x, region.y, region.width, region.height
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Document, NoteTarget, Point, Rect, Shape, Style};

    #[test]
    fn lists_files_then_numbered_notes_then_marks() {
        let style = Style {
            color: Color::BLACK,
            size: 2.0,
        };
        let mut document = Document::new(1440, 900);
        document.add(
            style,
            Shape::Note {
                target: NoteTarget::Region(Rect::from_corners(
                    Point::new(120.0, 40.0),
                    Point::new(420.0, 88.0),
                )),
                comment: "Button text is truncated\nLeave room for translations".to_owned(),
            },
        );
        document.add(
            style,
            Shape::Note {
                target: NoteTarget::Point(Point::new(800.0, 410.0)),
                comment: String::new(),
            },
        );
        document.add(
            style,
            Shape::Text {
                origin: Point::new(5.0, 6.0),
                text: "too much padding\non both sides".to_owned(),
            },
        );
        let spec = Spec::new(&document, "original.png", "annotated.png");

        let markdown = prompt_markdown(&spec, Path::new("/tmp/export"), "details.json");

        assert_eq!(
            markdown,
            "UI feedback from Scattershot. Coordinates are pixels in the 1440x900 screenshot.\n\
             \n\
             - Annotated: /tmp/export/annotated.png\n\
             - Original: /tmp/export/original.png\n\
             - Details: /tmp/export/details.json\n\
             \n\
             1. [region (120, 40) 300x48] Button text is truncated\n\
             \x20\x20\x20Leave room for translations\n\
             2. [at (800, 410)] (no comment; see the image)\n\
             \n\
             Also marked on the image:\n\
             - text at (5, 6): \"too much padding\n\
             \x20\x20on both sides\"\n"
        );
    }
}
