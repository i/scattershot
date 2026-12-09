use std::ops::Range;

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use objc2::rc::{Retained, autoreleasepool};
use objc2::{AnyThread, msg_send};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSRange};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRecognizedTextObservation,
    VNRectangleObservation, VNRequest, VNRequestTextRecognitionLevel,
};
use scattershot_core::{Point, Rect, WordSpan};
use scattershot_detect::TextLine;

use super::OcrError;

/// Recognizes text synchronously in a straight RGBA screenshot, with bounds in image pixels.
pub fn recognize_text(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<TextLine>, OcrError> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|error| OcrError(format!("could not encode the screenshot for OCR: {error}")))?;

    // The editor calls this on a worker thread without an AppKit autorelease pool.
    autoreleasepool(|_| {
        let data = NSData::from_vec(png);
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(),
            &data,
            &NSDictionary::new(),
        );
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        // Preserve identifiers and short UI labels rather than correcting them as prose.
        request.setUsesLanguageCorrection(false);

        let requests = NSArray::<VNRequest>::from_slice(&[&request]);
        handler
            .performRequests_error(&requests)
            .map_err(|error| OcrError(format!("Vision text recognition failed: {error}")))?;
        let observations = request
            .results()
            .ok_or_else(|| OcrError("Vision text recognition returned no results".into()))?;
        Ok(observations
            .iter()
            .filter_map(|observation| text_line(&observation, width, height))
            .collect())
    })
}

fn text_line(
    observation: &VNRecognizedTextObservation,
    width: u32,
    height: u32,
) -> Option<TextLine> {
    let candidate = observation.topCandidates(1).firstObject()?;
    let text = candidate.string().to_string();
    if text.is_empty() {
        return None;
    }
    Some(TextLine {
        rect: pixel_bounds(observation, width, height),
        words: word_spans(&candidate, &text, width).unwrap_or_default(),
        text,
    })
}

/// The columns of each whitespace-separated word, or `None` when Vision
/// cannot box one of them. Vision boxes the whole word even for a range of
/// one character, so words are the finest unit it locates.
#[expect(
    unsafe_code,
    reason = "Vision's range bounding box is not in the generated bindings"
)]
fn word_spans(candidate: &VNRecognizedText, text: &str, width: u32) -> Option<Vec<WordSpan>> {
    let width = f64::from(width);
    utf16_words(text)
        .into_iter()
        .map(|word| {
            let range = NSRange::new(word.start, word.len());
            // SAFETY: `boundingBoxForRange:error:` takes an NSRange and an
            // error out-pointer and returns a retained rectangle observation.
            let result: Result<Retained<VNRectangleObservation>, Retained<NSError>> =
                unsafe { msg_send![candidate, boundingBoxForRange: range, error: _] };
            // SAFETY: The retained observation is a live VNRectangleObservation.
            let bounds = unsafe { result.ok()?.boundingBox() };
            let left = (bounds.origin.x.clamp(0.0, 1.0) * width).floor();
            let right = ((bounds.origin.x + bounds.size.width).clamp(0.0, 1.0) * width).ceil();
            (right > left).then_some(WordSpan {
                left: left as f32,
                right: right as f32,
            })
        })
        .collect()
}

/// The UTF-16 ranges of the whitespace-separated words in `text`, as
/// NSString counts them.
fn utf16_words(text: &str) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let mut start = None;
    let mut offset = 0;
    for character in text.chars() {
        match (character.is_whitespace(), start) {
            (true, Some(word_start)) => {
                words.push(word_start..offset);
                start = None;
            }
            (false, None) => start = Some(offset),
            _ => {}
        }
        offset += character.len_utf16();
    }
    if let Some(word_start) = start {
        words.push(word_start..offset);
    }
    words
}

#[expect(
    unsafe_code,
    reason = "Vision's observation rectangle accessor is an unsafe binding"
)]
fn pixel_bounds(observation: &VNRecognizedTextObservation, width: u32, height: u32) -> Rect {
    // SAFETY: The retained observation is a live VNDetectedObjectObservation subclass.
    let bounds = unsafe { observation.boundingBox() };
    let width = f64::from(width);
    let height = f64::from(height);
    // Flip the Y axis and round outward so the layer retains partially covered pixels.
    let left = (bounds.origin.x.clamp(0.0, 1.0) * width).floor();
    let right = ((bounds.origin.x + bounds.size.width).clamp(0.0, 1.0) * width).ceil();
    let top = ((1.0 - bounds.origin.y - bounds.size.height).clamp(0.0, 1.0) * height).floor();
    let bottom = ((1.0 - bounds.origin.y).clamp(0.0, 1.0) * height).ceil();
    Rect::from_corners(
        Point::new(left as f32, top as f32),
        Point::new(right as f32, bottom as f32),
    )
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};
    use scattershot_core::{Color, Point, Rect, Size, Style};
    use scattershot_render::text_label;

    use crate::ocr::recognize_text;

    #[test]
    fn recognizes_a_rendered_label_at_its_screenshot_position() {
        let style = Style {
            color: Color::BLACK,
            size: 6.0,
        };
        let label = text_label("Save changes", &style).unwrap();
        let (label_x, label_y) = (47, 31);
        let mut screenshot = RgbaImage::from_pixel(420, 270, Rgba([255; 4]));
        for (index, pixel) in label.pixels().iter().enumerate() {
            let index = index as u32;
            let x = label_x + index % label.width();
            let y = label_y + index / label.width();
            // The sprite is premultiplied; the opaque white contributes the remaining alpha.
            let white = 255 - pixel.alpha();
            screenshot.put_pixel(
                x,
                y,
                Rgba([
                    pixel.red() + white,
                    pixel.green() + white,
                    pixel.blue() + white,
                    255,
                ]),
            );
        }

        let lines = recognize_text(screenshot.width(), screenshot.height(), screenshot.as_raw())
            .expect("recognize the screenshot");
        let line = lines
            .iter()
            .find(|line| line.text.contains("Save"))
            .expect("Vision recognizes the Save label");
        let origin = Point::new(label_x as f32, label_y as f32);
        let (width, height) = (label.width() as f32, label.height() as f32);
        let drawn = Rect::from_origin_size(origin, Size::new(width, height));
        let vicinity = drawn.expand(2.0);
        assert!(
            vicinity.contains(line.rect.min()) && vicinity.contains(line.rect.max()),
            "recognized bounds {:?} are outside the drawn label {drawn:?}",
            line.rect,
        );
        assert!(
            line.rect
                .contains(origin.translate(width / 2.0, height / 2.0))
        );
        // Retyping one word keeps the other's pixels only if both are located.
        assert_eq!(line.words.len(), 2, "{:?} {:?}", line.rect, line.words);
        let (save, changes) = (line.words[0], line.words[1]);
        assert!(
            line.rect.min().x <= save.left
                && save.right <= changes.left
                && changes.right <= line.rect.max().x,
            "{:?} {:?}",
            line.rect,
            line.words
        );
    }
}
