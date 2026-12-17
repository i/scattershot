use std::fmt::Write;
use std::path::Path;

use crate::{ChangeSpec, MarkSpec, PixelPoint, PixelRect, Spec};

/// The annotated image's name and the directory it was saved in.
pub struct SavedFiles<'a> {
    pub directory: &'a Path,
    pub annotated: &'a str,
}

/// Markdown for a coding agent, referring to saved files or the attached screenshot.
pub fn prompt_markdown(spec: &Spec, saved: Option<&SavedFiles<'_>>) -> String {
    let image = &spec.image;
    let has_changes = !spec.changes.is_empty();
    let attachment = match (saved.is_some(), has_changes) {
        (true, _) => "",
        (false, false) => " on the attached screenshot",
        (false, true) => " on the attached before/after screenshot",
    };
    let coordinate_space = if image.crop.is_some() {
        "original screenshot"
    } else if has_changes {
        "original screenshot, in both halves; marks are drawn on the after half"
    } else if saved.is_some() {
        "screenshot"
    } else {
        "image"
    };
    let mut out = format!(
        "UI feedback from Scattershot{attachment}. Coordinates are pixels in the {}x{} {coordinate_space}.\n",
        image.width, image.height,
    );
    if let Some(crop) = image.crop {
        writeln!(
            out,
            "The {} shows a {}x{} crop starting at ({}, {}) in that screenshot.",
            if has_changes {
                "before/after comparison"
            } else {
                "image"
            },
            crop.width,
            crop.height,
            crop.x,
            crop.y,
        )
        .expect("writing to a String cannot fail");
    }
    if let Some(files) = saved {
        writeln!(
            out,
            "\n- Annotated: {}",
            files.directory.join(files.annotated).display(),
        )
        .expect("writing to a String cannot fail");
    }

    if !spec.text.is_empty() {
        out.push_str("\nWritten on the image:\n");
        for text in &spec.text {
            write!(out, "- At {}: ", describe_point(text.origin))
                .expect("writing to a String cannot fail");
            push_list_text(&mut out, &text.text, 2);
        }
    }

    if has_changes {
        out.push_str("\nMake the UI match the after image. Changes, lettered as on the image:\n");
        for change in &spec.changes {
            write!(out, "{}. ", change.label).expect("writing to a String cannot fail");
            push_list_text(&mut out, &describe_change(change), change.label.len() + 2);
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
                MarkSpec::Rect { region, filled } => describe_shape("rectangle", *region, *filled),
                MarkSpec::Ellipse { region, filled } => describe_shape("ellipse", *region, *filled),
                MarkSpec::Stroke { region } => {
                    format!("freehand stroke around {}", describe_region(*region))
                }
            };
            out.push_str("- ");
            push_list_text(&mut out, &line, 2);
        }
    }

    out
}

fn describe_change(change: &ChangeSpec) -> String {
    let mut description = match &change.layer.text {
        Some(text) => format!("Text \"{text}\""),
        None => String::from("Region"),
    };
    let source = change.layer.region;
    write!(
        description,
        " at ({}, {}) {}x{}: ",
        source.x, source.y, source.width, source.height,
    )
    .expect("writing to a String cannot fail");
    if let Some(within) = &change.within {
        let kind = if within.copy { "copy " } else { "" };
        write!(description, "in {kind}{}, ", within.label)
            .expect("writing to a String cannot fail");
    }

    let Some(target) = change.after else {
        description.push_str("remove it.");
        return description;
    };

    let resized = source.width != target.width || source.height != target.height;
    if let Some(within) = &change.within {
        describe_change_within(&mut description, within.moved, target, resized, change);
        return description;
    }
    let moved = source.x != target.x || source.y != target.y;
    if change.copy {
        write!(description, "add a copy at ({}, {})", target.x, target.y)
            .expect("writing to a String cannot fail");
        if resized {
            write!(
                description,
                " resized to {}x{}",
                target.width, target.height
            )
            .expect("writing to a String cannot fail");
        }
        if let Some(text) = &change.text {
            write!(description, " with the text \"{text}\"")
                .expect("writing to a String cannot fail");
        }
        description.push('.');
        return description;
    }

    if resized {
        write!(description, "resize to {}x{}", target.width, target.height)
            .expect("writing to a String cannot fail");
        if moved {
            write!(description, " and move to ({}, {})", target.x, target.y)
                .expect("writing to a String cannot fail");
        }
    } else if moved {
        describe_relative_move(&mut description, source, target);
    }

    if let Some(text) = &change.text {
        if moved || resized {
            description.push_str(" and ");
        }
        write!(description, "change the text to \"{text}\"")
            .expect("writing to a String cannot fail");
    }
    description.push('.');
    description
}

/// The source is where the layer sat before its container went anywhere, so
/// a layer riding in a pasted or moved card is placed absolutely, and only
/// if it left its place in the card.
fn describe_change_within(
    description: &mut String,
    moved: bool,
    target: PixelRect,
    resized: bool,
    change: &ChangeSpec,
) {
    let mut parts = Vec::new();
    if moved {
        let mut part = format!("move it to ({}, {})", target.x, target.y);
        if resized {
            write!(part, " resized to {}x{}", target.width, target.height)
                .expect("writing to a String cannot fail");
        }
        parts.push(part);
    }
    if let Some(text) = &change.text {
        parts.push(format!("change the text to \"{text}\""));
    }
    description.push_str(&parts.join(" and "));
    description.push('.');
}

fn describe_relative_move(out: &mut String, source: PixelRect, target: PixelRect) {
    let horizontal = i64::from(target.x) - i64::from(source.x);
    let vertical = i64::from(target.y) - i64::from(source.y);
    out.push_str("move ");
    if horizontal != 0 {
        let direction = if horizontal < 0 { "left" } else { "right" };
        write!(out, "{}px {direction}", horizontal.abs()).expect("writing to a String cannot fail");
    }
    if vertical != 0 {
        if horizontal != 0 {
            out.push_str(" and ");
        }
        let direction = if vertical < 0 { "up" } else { "down" };
        write!(out, "{}px {direction}", vertical.abs()).expect("writing to a String cannot fail");
    }
}

fn push_list_text(out: &mut String, text: &str, indent: usize) {
    for (index, line) in text.split('\n').enumerate() {
        if index != 0 {
            write!(out, "{:indent$}", "").expect("writing to a String cannot fail");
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

fn describe_shape(name: &str, region: PixelRect, filled: bool) -> String {
    let treatment = if filled { "filled" } else { "outlined" };
    format!("{treatment} {name} at {}", describe_region(region))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Document, Layer, LayerEdit, LayerId, LayerKind, Point, Rect, Shape, Style};

    #[test]
    fn save_prompt_lists_annotated_path_then_the_written_feedback() {
        let style = Style {
            color: Color::BLACK,
            size: 2.0,
        };
        let mut document = Document::new(1440, 900);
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
        let annotated = Path::new("/tmp/export").join("annotated.png");

        assert_eq!(
            markdown,
            format!(
                "UI feedback from Scattershot. Coordinates are pixels in the 1440x900 screenshot.\n\
                 \n\
                 - Annotated: {}\n\
                 \n\
                 Written on the image:\n\
                 - At (5, 6): too much padding\n\
                 \x20\x20on both sides\n",
                annotated.display(),
            )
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
            Shape::Text {
                origin: Point::new(25.0, 40.0),
                text: "Align with the heading".to_owned(),
            },
        );
        document.add(
            style,
            Shape::Arrow {
                from: Point::new(10.0, 40.0),
                to: Point::new(25.0, 40.0),
            },
        );
        let rect = Rect::from_corners(Point::new(30.0, 40.0), Point::new(70.0, 90.0));
        document.add(
            style,
            Shape::Rect {
                rect,
                filled: false,
            },
        );
        document.add(style, Shape::Ellipse { rect, filled: true });
        document.add(
            style,
            Shape::Stroke {
                points: vec![
                    Point::new(50.0, 50.0),
                    Point::new(30.0, 40.0),
                    Point::new(70.0, 90.0),
                ],
            },
        );

        assert_eq!(
            prompt_markdown(&Spec::new(&document), None),
            "UI feedback from Scattershot on the attached screenshot. Coordinates are pixels in the 800x600 image.\n\
             \n\
             Written on the image:\n\
             - At (25, 40): Align with the heading\n\
             \n\
             Also marked on the image:\n\
             - arrow from (10, 40) to (25, 40)\n\
             - outlined rectangle at (30, 40) 40x50\n\
             - filled ellipse at (30, 40) 40x50\n\
             - freehand stroke around (30, 40) 40x50\n"
        );
    }

    #[test]
    fn edit_prompt_describes_changes_between_written_feedback_and_other_marks() {
        let mut document = Document::new(800, 600);
        let style = Style {
            color: Color::BLACK,
            size: 2.0,
        };
        document.add(
            style,
            Shape::Text {
                origin: Point::new(25.0, 40.0),
                text: "Keep the heading".to_owned(),
            },
        );
        document.add(
            style,
            Shape::Arrow {
                from: Point::new(10.0, 40.0),
                to: Point::new(25.0, 40.0),
            },
        );
        let cases = [
            (
                (120., 40., 300., 48.),
                None,
                Some((132., 44., 300., 48.)),
                None,
            ),
            (
                (500., 300., 200., 24.),
                Some("Submit changes"),
                Some((500., 300., 200., 24.)),
                Some("Save"),
            ),
            ((10., 10., 50., 50.), None, None, None),
            (
                (120., 100., 300., 48.),
                None,
                Some((110., 100., 320., 48.)),
                None,
            ),
            (
                (120., 160., 300., 48.),
                None,
                Some((120., 160., 320., 48.)),
                None,
            ),
            (
                (120., 220., 300., 48.),
                None,
                Some((108., 220., 300., 48.)),
                None,
            ),
            (
                (120., 280., 300., 48.),
                None,
                Some((120., 276., 300., 48.)),
                None,
            ),
            (
                (500., 400., 200., 24.),
                Some("Sign\nout"),
                Some((490., 394., 220., 25.)),
                Some("Log\nout"),
            ),
        ];
        let rect = |(x, y, width, height)| {
            Rect::from_corners(Point::new(x, y), Point::new(x + width, y + height))
        };
        document.set_layers(
            cases
                .iter()
                .enumerate()
                .map(|(index, &(source, original_text, _, _))| Layer {
                    id: LayerId(index as u32),
                    source: rect(source),
                    kind: match original_text {
                        Some(text) => LayerKind::Text {
                            text: text.to_owned(),
                            words: Vec::new(),
                        },
                        None => LayerKind::Region,
                    },
                    parent: None,
                })
                .collect(),
        );
        for (index, (source, _, target, text)) in cases.into_iter().enumerate() {
            document.set_edit(
                LayerId(index as u32),
                LayerEdit {
                    target: rect(target.unwrap_or(source)),
                    text: text.map(str::to_owned),
                    removed: target.is_none(),
                },
            );
        }
        let spec = Spec::new(&document);

        assert_eq!(
            prompt_markdown(&spec, None),
            "UI feedback from Scattershot on the attached before/after screenshot. Coordinates are pixels in the 800x600 original screenshot, in both halves; marks are drawn on the after half.\n\
             \n\
             Written on the image:\n\
             - At (25, 40): Keep the heading\n\
             \n\
             Make the UI match the after image. Changes, lettered as on the image:\n\
             A. Region at (120, 40) 300x48: move 12px right and 4px down.\n\
             B. Text \"Submit changes\" at (500, 300) 200x24: change the text to \"Save\".\n\
             C. Region at (10, 10) 50x50: remove it.\n\
             D. Region at (120, 100) 300x48: resize to 320x48 and move to (110, 100).\n\
             E. Region at (120, 160) 300x48: resize to 320x48.\n\
             F. Region at (120, 220) 300x48: move 12px left.\n\
             G. Region at (120, 280) 300x48: move 4px up.\n\
             H. Text \"Sign\n\
             \x20\x20\x20out\" at (500, 400) 200x24: resize to 220x25 and move to (490, 394) and change the text to \"Log\n\
             \x20\x20\x20out\".\n\
             \n\
             Also marked on the image:\n\
             - arrow from (10, 40) to (25, 40)\n",
        );

        let saved = SavedFiles {
            directory: Path::new("/tmp/export"),
            annotated: "annotated.png",
        };
        let annotated = Path::new("/tmp/export").join("annotated.png");
        assert!(
            prompt_markdown(&spec, Some(&saved)).starts_with(&format!(
                "UI feedback from Scattershot. Coordinates are pixels in the 800x600 original screenshot, in both halves; marks are drawn on the after half.\n\
                 \n\
                 - Annotated: {}\n",
                annotated.display(),
            ))
        );
    }

    #[test]
    fn edit_prompt_letters_copies_after_detected_changes_and_describes_their_edits() {
        let mut document = Document::new(800, 600);
        let source = Rect::from_corners(Point::new(120.0, 40.0), Point::new(420.0, 88.0));
        let label = Rect::from_corners(Point::new(120.0, 100.0), Point::new(420.0, 148.0));
        document.set_layers(vec![
            Layer {
                id: LayerId(0),
                source,
                kind: LayerKind::Region,
                parent: None,
            },
            Layer {
                id: LayerId(1),
                source: label,
                kind: LayerKind::Text {
                    text: "OK".into(),
                    words: Vec::new(),
                },
                parent: None,
            },
        ]);
        let target = |y: f32, width: f32| {
            Rect::from_corners(Point::new(440.0, y), Point::new(440.0 + width, y + 48.0))
        };
        document.paste(LayerId(0), target(40.0, 300.0));
        for (y, width) in [(100.0, 300.0), (160.0, 320.0)] {
            let target = target(y, width);
            let copy = document.paste(LayerId(1), target);
            document.set_edit(
                copy,
                LayerEdit {
                    target,
                    text: Some("Cancel".into()),
                    removed: false,
                },
            );
        }
        document.paste(LayerId(0), target(220.0, 320.0));
        document.set_edit(
            LayerId(0),
            LayerEdit {
                target: source,
                text: None,
                removed: true,
            },
        );

        let markdown = prompt_markdown(&Spec::new(&document), None);

        assert!(
            markdown.ends_with(
                "A. Region at (120, 40) 300x48: remove it.\n\
             B. Region at (120, 40) 300x48: add a copy at (440, 40).\n\
             C. Text \"OK\" at (120, 100) 300x48: add a copy at (440, 100) with the text \"Cancel\".\n\
             D. Text \"OK\" at (120, 100) 300x48: add a copy at (440, 160) resized to 320x48 with the text \"Cancel\".\n\
             E. Region at (120, 40) 300x48: add a copy at (440, 220) resized to 320x48.\n"
            ),
            "{markdown}"
        );
    }

    #[test]
    fn edit_prompt_describes_edits_inside_a_moved_card_relative_to_it() {
        let rect = |left: f32, top: f32, right: f32, bottom: f32| {
            Rect::from_corners(Point::new(left, top), Point::new(right, bottom))
        };
        let mut document = Document::new(800, 600);
        document.set_layers(vec![
            Layer {
                id: LayerId(0),
                source: rect(100.0, 100.0, 300.0, 200.0),
                kind: LayerKind::Region,
                parent: None,
            },
            Layer {
                id: LayerId(1),
                source: rect(120.0, 110.0, 200.0, 130.0),
                kind: LayerKind::Text {
                    text: "Revenue".into(),
                    words: Vec::new(),
                },
                parent: Some(LayerId(0)),
            },
        ]);
        document.set_edit(
            LayerId(0),
            LayerEdit {
                target: rect(400.0, 100.0, 600.0, 200.0),
                text: None,
                removed: false,
            },
        );
        document.set_edit(
            LayerId(1),
            LayerEdit {
                target: document.placement(LayerId(1)),
                text: Some("Churn".into()),
                removed: false,
            },
        );

        let markdown = prompt_markdown(&Spec::new(&document), None);

        assert!(
            markdown.ends_with(
                "A. Region at (100, 100) 200x100: move 300px right.\n\
             B. Text \"Revenue\" at (120, 110) 80x20: in A, change the text to \"Churn\".\n"
            ),
            "{markdown}"
        );
    }

    #[test]
    fn edit_prompt_describes_edits_inside_a_copied_card_relative_to_its_copy() {
        let rect = |left: f32, top: f32, right: f32, bottom: f32| {
            Rect::from_corners(Point::new(left, top), Point::new(right, bottom))
        };
        let text = |id, source, words: &str| Layer {
            id: LayerId(id),
            source,
            kind: LayerKind::Text {
                text: words.into(),
                words: Vec::new(),
            },
            parent: Some(LayerId(0)),
        };
        let mut document = Document::new(800, 600);
        document.set_layers(vec![
            Layer {
                id: LayerId(0),
                source: rect(100.0, 100.0, 300.0, 200.0),
                kind: LayerKind::Region,
                parent: None,
            },
            text(1, rect(120.0, 110.0, 200.0, 130.0), "Revenue"),
            text(2, rect(120.0, 140.0, 240.0, 180.0), "$1,250"),
            text(3, rect(220.0, 110.0, 280.0, 130.0), "+12%"),
        ]);
        let card = document.paste(LayerId(0), rect(400.0, 100.0, 600.0, 200.0));
        let inside = |document: &Document, words: &str| {
            document
                .copies()
                .iter()
                .find(|copy| matches!(&copy.kind, LayerKind::Text { text, .. } if text == words))
                .unwrap()
                .id
        };
        let (title, figure, badge) = (
            inside(&document, "Revenue"),
            inside(&document, "$1,250"),
            inside(&document, "+12%"),
        );
        let edit = |document: &Document, id| document.edit(id).unwrap().clone();
        document.set_edit(
            title,
            LayerEdit {
                text: Some("Churn".into()),
                ..edit(&document, title)
            },
        );
        document.set_edit(
            figure,
            LayerEdit {
                target: rect(420.0, 150.0, 540.0, 190.0),
                ..edit(&document, figure)
            },
        );
        document.set_edit(
            badge,
            LayerEdit {
                removed: true,
                ..edit(&document, badge)
            },
        );
        assert!(document.container(title) == Some(card));

        let markdown = prompt_markdown(&Spec::new(&document), None);

        assert!(
            markdown.ends_with(
                "A. Region at (100, 100) 200x100: add a copy at (400, 100).\n\
             B. Text \"$1,250\" at (120, 140) 120x40: in copy A, move it to (420, 150).\n\
             C. Text \"Revenue\" at (120, 110) 80x20: in copy A, change the text to \"Churn\".\n\
             D. Text \"+12%\" at (220, 110) 60x20: in copy A, remove it.\n"
            ),
            "{markdown}"
        );
    }
}
