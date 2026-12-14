use std::io::{self, ErrorKind, Write};
use std::process::{Command, Stdio};

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use scattershot_core::{Point, Rect, WordSpan};
use scattershot_detect::TextLine;

use super::OcrError;

const PROGRAM: &str = "tesseract";

/// Recognizes text with the `tesseract` executable, which is an optional
/// runtime dependency. The screenshot goes in through stdin as a PNG and the
/// TSV result comes back through stdout, so nothing touches the disk.
pub fn recognize_text(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<TextLine>, OcrError> {
    recognize_with(PROGRAM, width, height, rgba)
}

fn recognize_with(
    program: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<Vec<TextLine>, OcrError> {
    if width == 0 || height == 0 {
        return Ok(Vec::new());
    }
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|error| OcrError(format!("could not encode the screenshot for OCR: {error}")))?;

    let mut child = Command::new(program)
        .args(["stdin", "stdout", "tsv"])
        // One thread is faster for a single page, and it keeps a background
        // detection from saturating every core.
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => OcrError(format!(
                "`{program}` is not installed; install Tesseract to recognize text"
            )),
            _ => failed("start Tesseract", error),
        })?;
    // Tesseract reads the whole image before it writes, so the pipes cannot
    // fill up in both directions at once.
    let written = child.stdin.take().expect("stdin is piped").write_all(&png);
    drop(png);
    let output = child
        .wait_with_output()
        .map_err(|error| failed("run Tesseract", error))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();
        return Err(OcrError(if stderr.is_empty() {
            format!("Tesseract exited with {}", output.status)
        } else {
            format!("Tesseract ({}) reported: {stderr}", output.status)
        }));
    }
    written.map_err(|error| failed("send the screenshot to Tesseract", error))?;
    parse_tsv(&String::from_utf8_lossy(&output.stdout))
}

fn failed(what: &str, error: io::Error) -> OcrError {
    OcrError(format!("could not {what}: {error}"))
}

const WORD_LEVEL: &str = "5";
const COLUMNS: usize = 12;

#[derive(Default)]
struct Line {
    bounds: Option<Rect>,
    words: Vec<String>,
    spans: Vec<WordSpan>,
}

impl Line {
    fn finish(self, lines: &mut Vec<TextLine>) {
        if let Some(rect) = self.bounds {
            lines.push(TextLine {
                rect,
                text: self.words.join(" "),
                words: self.spans,
            });
        }
    }
}

/// Groups Tesseract's word rows into one `TextLine` per recognized line.
/// Rows are `level page block par line word left top width height conf text`.
fn parse_tsv(tsv: &str) -> Result<Vec<TextLine>, OcrError> {
    let malformed = |row: &str| OcrError(format!("Tesseract returned an unreadable row: {row:?}"));
    let mut lines = Vec::new();
    let mut current = Line::default();
    let mut key: Option<[&str; 4]> = None;
    for row in tsv.lines().skip(1) {
        let mut columns = row.splitn(COLUMNS, '\t');
        if columns.next() != Some(WORD_LEVEL) {
            continue;
        }
        let mut fields = [""; COLUMNS];
        for field in &mut fields[1..] {
            *field = columns.next().ok_or_else(|| malformed(row))?;
        }
        let text = fields[11].trim();
        if text.is_empty() {
            continue;
        }
        let number = |index: usize| fields[index].parse::<f32>().map_err(|_| malformed(row));
        let (left, top) = (number(6)?, number(7)?);
        let (right, bottom) = (left + number(8)?, top + number(9)?);
        if right <= left || bottom <= top {
            continue;
        }

        let line = [fields[1], fields[2], fields[3], fields[4]];
        if key != Some(line) {
            std::mem::take(&mut current).finish(&mut lines);
            key = Some(line);
        }
        let word = Rect::from_corners(Point::new(left, top), Point::new(right, bottom));
        current.bounds = Some(current.bounds.map_or(word, |bounds| bounds.union(word)));
        current.words.push(text.to_owned());
        current.spans.push(WordSpan { left, right });
    }
    current.finish(&mut lines);

    // `words` promises one span per whitespace-separated word, so a word that
    // itself holds spaces leaves the line without word positions.
    for line in &mut lines {
        if line.text.split_whitespace().count() != line.words.len() {
            line.words.clear();
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";

    fn tsv(rows: &[&str]) -> String {
        std::iter::once(HEADER)
            .chain(rows.iter().copied())
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    }

    #[test]
    fn groups_words_into_lines_with_union_bounds_and_spans() {
        let text = tsv(&[
            "1\t1\t0\t0\t0\t0\t0\t0\t300\t200\t-1\t",
            "2\t1\t1\t0\t0\t0\t10\t20\t200\t60\t-1\t",
            "4\t1\t1\t1\t1\t0\t10\t20\t120\t18\t-1\t",
            "5\t1\t1\t1\t1\t1\t10\t22\t50\t16\t96.5\tHello",
            "5\t1\t1\t1\t1\t2\t70\t20\t60\t18\t91.0\tworld",
            "4\t1\t1\t1\t2\t0\t10\t50\t80\t18\t-1\t",
            "5\t1\t1\t1\t2\t1\t10\t50\t80\t18\t90\tbelow",
            "5\t1\t2\t1\t1\t1\t150\t120\t40\t12\t88\tOther",
        ]);
        let lines = parse_tsv(&text).unwrap();
        assert_eq!(lines.len(), 3);

        assert_eq!(lines[0].text, "Hello world");
        assert_eq!(
            lines[0].rect,
            Rect::from_corners(Point::new(10.0, 20.0), Point::new(130.0, 38.0))
        );
        assert_eq!(
            lines[0].words,
            [
                WordSpan {
                    left: 10.0,
                    right: 60.0
                },
                WordSpan {
                    left: 70.0,
                    right: 130.0
                }
            ]
        );
        assert_eq!(lines[1].text, "below");
        assert_eq!(lines[2].text, "Other");
        assert_eq!(
            lines[2].rect,
            Rect::from_corners(Point::new(150.0, 120.0), Point::new(190.0, 132.0))
        );
    }

    #[test]
    fn keeps_unicode_and_tabs_free_text_intact() {
        let text = tsv(&[
            "5\t1\t1\t1\t1\t1\t0\t0\t30\t10\t90\tcafé",
            "5\t1\t1\t1\t1\t2\t40\t0\t30\t10\t90\t日本語",
            "5\t1\t1\t1\t1\t3\t80\t0\t10\t10\t90\t😀\r",
        ]);
        let lines = parse_tsv(&text).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "café 日本語 😀");
        assert_eq!(lines[0].words.len(), 3);
    }

    #[test]
    fn blank_output_has_no_lines() {
        assert!(parse_tsv("").unwrap().is_empty());
        assert!(parse_tsv(&tsv(&[])).unwrap().is_empty());
        let blank = tsv(&[
            "1\t1\t0\t0\t0\t0\t0\t0\t300\t200\t-1\t",
            "5\t1\t1\t1\t1\t1\t10\t10\t20\t10\t-1\t ",
            "5\t1\t1\t1\t1\t2\t10\t10\t0\t10\t80\tzero",
        ]);
        assert!(parse_tsv(&blank).unwrap().is_empty());
    }

    #[test]
    fn rejects_unreadable_rows() {
        let Err(error) = parse_tsv(&tsv(&["5\t1\t1\t1\t1\t1\tx\t0\t30\t10\t90\tword"])) else {
            panic!("accepted an unreadable word");
        };
        assert!(error.to_string().contains("unreadable"));
        assert!(parse_tsv(&tsv(&["5\t1\t1\t1"])).is_err());
    }

    #[test]
    fn missing_executable_is_an_error_not_empty_text() {
        let Err(error) = recognize_with("scattershot-no-such-tesseract", 1, 1, &[0; 4]) else {
            panic!("recognized text without an OCR executable");
        };
        assert!(error.to_string().contains("not installed"), "{error}");
    }

    #[test]
    fn failing_executable_reports_its_status() {
        let Err(error) = recognize_with("false", 1, 1, &[0; 4]) else {
            panic!("accepted a failed OCR command");
        };
        assert!(error.to_string().contains("Tesseract"), "{error}");
    }

    #[test]
    fn empty_images_skip_the_executable() {
        assert!(
            recognize_with("scattershot-no-such-tesseract", 0, 0, &[])
                .unwrap()
                .is_empty()
        );
    }
}
