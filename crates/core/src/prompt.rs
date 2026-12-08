use std::fmt::Write;
use std::path::Path;

use crate::{MarkSpec, PixelPoint, PixelRect, Spec, TargetSpec};

/// The annotated image's name and the directory it was saved in.
pub struct SavedFiles<'a> {
    pub directory: &'a Path,
    pub annotated: &'a str,
}

/// Markdown for a coding agent, referring to saved files or the attached screenshot.
pub fn prompt_markdown(spec: &Spec, saved: Option<&SavedFiles<'_>>) -> String {
    let image = &spec.image;
    let mut out = match saved {
        Some(files) => format!(
            "UI feedback from Scattershot. Coordinates are pixels in the {}x{} screenshot.\n\
             \n\
             - Annotated: {}\n",
            image.width,
            image.height,
            files.directory.join(files.annotated).display(),
        ),
        None => format!(
            "UI feedback from Scattershot on the attached screenshot. Coordinates are pixels in the {}x{} image.\n",
            image.width, image.height,
        ),
    };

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
    fn save_prompt_lists_annotated_path_then_numbered_notes_then_marks() {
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
        let spec = Spec::new(&document);
        let saved = SavedFiles {
            directory: Path::new("/tmp/export"),
            annotated: "annotated.png",
        };

        let markdown = prompt_markdown(&spec, Some(&saved));

        assert_eq!(
            markdown,
            "UI feedback from Scattershot. Coordinates are pixels in the 1440x900 screenshot.\n\
             \n\
             - Annotated: /tmp/export/annotated.png\n\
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

    #[test]
    fn copy_prompt_refers_to_the_attachment_without_file_paths() {
        let style = Style {
            color: Color::BLACK,
            size: 2.0,
        };
        let mut document = Document::new(800, 600);
        document.add(
            style,
            Shape::Note {
                target: NoteTarget::Point(Point::new(25.0, 40.0)),
                comment: "Align with the heading".to_owned(),
            },
        );
        document.add(
            style,
            Shape::Arrow {
                from: Point::new(10.0, 40.0),
                to: Point::new(25.0, 40.0),
            },
        );

        assert_eq!(
            prompt_markdown(&Spec::new(&document), None),
            "UI feedback from Scattershot on the attached screenshot. Coordinates are pixels in the 800x600 image.\n\
             \n\
             1. [at (25, 40)] Align with the heading\n\
             \n\
             Also marked on the image:\n\
             - arrow from (10, 40) to (25, 40)\n"
        );
    }
}
