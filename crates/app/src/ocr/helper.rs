//! Vision keeps working memory after recognition finishes. Run it in a
//! short-lived child so that memory is reclaimed without restarting the editor.

use std::io::{self, Cursor, Read, Write};
use std::process::{Command, Stdio};

use image::{ImageFormat, ImageReader};
use scattershot_core::{Point, Rect, WordSpan};
use scattershot_detect::TextLine;
use serde::{Deserialize, Serialize};

use super::OcrError;
use super::macos::{encode_png, recognize_png};

/// The hidden subcommand the child runs: a PNG on stdin, lines as JSON on stdout.
pub const COMMAND: &str = "recognize-text";

/// A recognized line as it crosses the pipe. Image pixels.
#[derive(Serialize, Deserialize)]
struct WireLine {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    text: String,
    /// Left and right edge of each word.
    words: Vec<[f32; 2]>,
}

/// Recognizes text in a straight RGBA screenshot, with bounds in image pixels.
pub fn recognize_text(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<TextLine>, OcrError> {
    let png = encode_png(width, height, rgba)?;
    // The README asset tests run inside a harness with no CLI to spawn.
    if cfg!(test) {
        return recognize_png(png, width, height);
    }
    let failed = |what: &str, error: io::Error| OcrError(format!("could not {what}: {error}"));
    let executable =
        std::env::current_exe().map_err(|error| failed("locate scattershot", error))?;
    let mut child = Command::new(executable)
        .arg(COMMAND)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failed("start text recognition", error))?;
    // The child reads all of stdin before it writes, so the pipes cannot fill up
    // in both directions at once.
    let written = child.stdin.take().expect("stdin is piped").write_all(&png);
    drop(png);
    let output = child
        .wait_with_output()
        .map_err(|error| failed("run text recognition", error))?;
    if !output.status.success() {
        return Err(OcrError(format!(
            "OCR helper ({}) reported: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    written.map_err(|error| failed("send the screenshot to text recognition", error))?;
    let lines: Vec<WireLine> = serde_json::from_slice(&output.stdout)
        .map_err(|error| OcrError(format!("text recognition printed invalid lines: {error}")))?;
    Ok(lines.into_iter().map(TextLine::from).collect())
}

/// The child's side of [`recognize_text`].
pub fn serve() -> Result<(), OcrError> {
    let mut png = Vec::new();
    io::stdin()
        .read_to_end(&mut png)
        .map_err(|error| OcrError(format!("could not read the screenshot: {error}")))?;
    let (width, height) = ImageReader::with_format(Cursor::new(&png), ImageFormat::Png)
        .into_dimensions()
        .map_err(|error| OcrError(format!("could not read the screenshot: {error}")))?;
    let lines: Vec<WireLine> = recognize_png(png, width, height)?
        .into_iter()
        .map(WireLine::from)
        .collect();
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &lines)
        .map_err(|error| OcrError(format!("could not print the lines: {error}")))?;
    stdout
        .flush()
        .map_err(|error| OcrError(format!("could not flush the lines: {error}")))
}

impl From<TextLine> for WireLine {
    fn from(line: TextLine) -> Self {
        Self {
            left: line.rect.min().x,
            top: line.rect.min().y,
            right: line.rect.max().x,
            bottom: line.rect.max().y,
            words: line
                .words
                .into_iter()
                .map(|word| [word.left, word.right])
                .collect(),
            text: line.text,
        }
    }
}

impl From<WireLine> for TextLine {
    fn from(line: WireLine) -> Self {
        Self {
            rect: Rect::from_corners(
                Point::new(line.left, line.top),
                Point::new(line.right, line.bottom),
            ),
            text: line.text,
            words: line
                .words
                .into_iter()
                .map(|[left, right]| WordSpan { left, right })
                .collect(),
        }
    }
}
