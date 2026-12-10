#![cfg(target_os = "macos")]

use std::io::Write;
use std::process::{Command, Stdio};

use image::{ImageFormat, Rgba, RgbaImage};
use scattershot_core::{Color, Point, Rect, Size, Style};
use scattershot_render::text_label;
use serde_json::Value;

fn screenshot_png() -> (Vec<u8>, Rect) {
    let style = Style {
        color: Color::BLACK,
        size: 6.0,
    };
    let label = text_label("Save changes", &style).unwrap();
    let (label_x, label_y) = (47, 31);
    let mut screenshot = RgbaImage::from_pixel(420, 270, Rgba([255; 4]));
    for (index, pixel) in label.pixels().iter().enumerate() {
        let index = index as u32;
        // The sprite is premultiplied; the opaque white contributes the remaining alpha.
        let white = 255 - pixel.alpha();
        screenshot.put_pixel(
            label_x + index % label.width(),
            label_y + index / label.width(),
            Rgba([
                pixel.red() + white,
                pixel.green() + white,
                pixel.blue() + white,
                255,
            ]),
        );
    }
    let mut png = Vec::new();
    screenshot
        .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
        .unwrap();
    let drawn = Rect::from_origin_size(
        Point::new(label_x as f32, label_y as f32),
        Size::new(label.width() as f32, label.height() as f32),
    );
    (png, drawn)
}

fn recognize(stdin: &[u8]) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_scattershot"))
        .arg("recognize-text")
        .env("__CFBundleIdentifier", "sh.scattershot")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn the_helper_prints_each_line_with_its_bounds_and_words() {
    let (png, drawn) = screenshot_png();
    let output = recognize(&png);
    assert!(output.status.success(), "{output:?}");

    let lines: Value = serde_json::from_slice(&output.stdout).unwrap();
    let line = lines
        .as_array()
        .unwrap()
        .iter()
        .find(|line| line["text"] == "Save changes")
        .unwrap_or_else(|| panic!("no Save line in {lines}"));
    let edge = |name: &str| line[name].as_f64().unwrap() as f32;
    let min = Point::new(edge("left"), edge("top"));
    let max = Point::new(edge("right"), edge("bottom"));
    let vicinity = drawn.expand(2.0);
    assert!(
        vicinity.contains(min) && vicinity.contains(max),
        "{line} is outside the drawn label {drawn:?}"
    );
    let center = drawn
        .min()
        .translate(drawn.width() / 2.0, drawn.height() / 2.0);
    assert!(min.x < center.x && center.x < max.x, "{line}");
    assert!(min.y < center.y && center.y < max.y, "{line}");

    let words = line["words"].as_array().unwrap();
    assert_eq!(words.len(), 2, "{line}");
    let [save, changes] =
        [0, 1].map(|word| [0, 1].map(|edge| words[word][edge].as_f64().unwrap() as f32));
    assert!(
        min.x <= save[0]
            && save[0] < save[1]
            && save[1] <= changes[0]
            && changes[0] < changes[1]
            && changes[1] <= max.x,
        "{line}"
    );
}

#[test]
fn the_helper_rejects_input_that_is_not_a_png() {
    let output = recognize(b"not a png");
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("could not read the screenshot"),
        "{output:?}"
    );
}
