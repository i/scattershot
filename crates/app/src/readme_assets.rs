use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::{fs, thread};

use egui::{
    Align2, CentralPanel, Color32, CursorIcon, Event, FontFamily, FontId, Frame, Key, LayerId,
    Modifiers, MouseWheelSource, MouseWheelUnit, Order, Pos2, Stroke, TouchPhase, Ui, Vec2, pos2,
    vec2,
};
use egui_kittest::{Harness, kittest::Queryable as _};
use image::{Rgb, RgbImage, RgbaImage};
use scattershot_core::{Color, LayerKind, Point, Rect, Size, Style};

use crate::capture::{Capture, DisplayCapture, WindowFrame};
use crate::crop::{Crop, CropOutcome};
use crate::editor::Editor;
use crate::screenshot::Screenshot;
use crate::{capture_session, export};

const SCALE: f32 = 2.0;
const HARNESS_MARGIN: f32 = 8.0;
const PLAYER_SIZE: [u32; 2] = [752, 418];
const DESKTOP_SIZE: [u32; 2] = [960, 560];
const PLAYER_ORIGIN: [u32; 2] = [52, 104];
const MOVE_START: [f32; 2] = [238.0, 141.0];
const MOVE_END: [f32; 2] = [514.0, 141.0];
const INK: Rgb<u8> = Rgb([34, 42, 58]);
const MUTED: Rgb<u8> = Rgb([83, 97, 124]);
const WHITE: Rgb<u8> = Rgb([255, 255, 255]);
const PAPER: Rgb<u8> = Rgb([249, 250, 253]);
const SIDEBAR: Rgb<u8> = Rgb([235, 239, 248]);
const ACCENT: Rgb<u8> = Rgb([72, 65, 191]);

// The inherent method takes precedence when egui_kittest/wgpu is enabled.
// Keep the ignored tests compilable without making wgpu a default test dependency.
#[allow(dead_code)]
trait RenderWithoutWgpu {
    fn render(&mut self) -> Result<RgbaImage, String>;
    fn set_render_cursor(&mut self, _render_cursor: bool) {}
}

impl<State> RenderWithoutWgpu for Harness<'_, State> {
    fn render(&mut self) -> Result<RgbaImage, String> {
        Err("run tools/readme-assets.sh to enable egui_kittest/wgpu".into())
    }
}

#[test]
#[ignore = "regenerate with tools/readme-assets.sh"]
fn capture() {
    let display = desktop();
    let mut harness = builder(points(DESKTOP_SIZE) + Vec2::splat(2.0 * HARNESS_MARGIN))
        .build_ui_state(
            |ui, crop: &mut Crop| {
                CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
                    crop.ui(ui, 0);
                    paint_crop_cursor(ui);
                });
            },
            Crop::new(Capture {
                displays: vec![display],
            }),
        );
    harness.set_render_cursor(false);
    let ctx = harness.ctx.clone();
    wait_for_detection(&mut harness, |crop| !crop.detected_layers(&ctx).is_empty());

    let mut frames = Animation::new("capture");
    let window = crop_pos([286.0, 245.0]);
    harness.hover_at(crop_pos([38.0, 77.0]));
    harness.run();
    frames.take(&mut harness, 550);
    for step in 1..=6 {
        harness.hover_at(crop_pos([38.0, 77.0]).lerp(window, step as f32 / 6.0));
        harness.run();
        frames.take(&mut harness, 55);
    }
    key(&mut harness, Key::Space);
    let whole_window = crop_highlight(&harness);
    frames.take(&mut harness, 800);
    harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, -3.0),
        source: MouseWheelSource::Unknown,
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    let region = crop_highlight(&harness);
    assert!(whole_window.contains_rect(region) && region.area() < whole_window.area() / 2.0);
    frames.take(&mut harness, 950);

    key(&mut harness, Key::Space);
    let start = crop_pos([233.0, 202.0]);
    let end = crop_pos([768.0, 455.0]);
    harness.hover_at(start);
    harness.run();
    frames.take(&mut harness, 260);
    animate_drag(&mut harness, Some(&mut frames), start, end, 1400);
    harness.drop_at(end);
    harness.run();
    assert!(matches!(
        harness.state_mut().take_outcome(),
        Some(CropOutcome::Edit(_))
    ));
    frames.finish();
}

fn crop_highlight(harness: &Harness<'_, Crop>) -> egui::Rect {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape)
                if shape.fill == Color32::from_rgba_unmultiplied(100, 145, 205, 55) =>
            {
                Some(shape.rect)
            }
            _ => None,
        })
        .expect("a hovered crop candidate is highlighted")
}

fn paint_crop_cursor(ui: &Ui) {
    let ctx = ui.ctx();
    let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) else {
        return;
    };
    // The harness's built-in cursor is a triangle regardless of the UI cursor.
    let painter = ctx.layer_painter(LayerId::new(
        Order::Foreground,
        egui::Id::unique("demo cursor"),
    ));
    if ctx.output(|output| output.cursor_icon) == CursorIcon::PointingHand {
        let font = FontId::new(21.0, FontFamily::Name("Phosphor Regular".into()));
        for (offset, color) in [
            (vec2(1.0, 1.0), Color32::BLACK),
            (Vec2::ZERO, Color32::WHITE),
        ] {
            painter.text(
                pointer - vec2(5.0, 1.0) + offset,
                Align2::LEFT_TOP,
                egui_phosphor::regular::HAND_POINTING,
                font.clone(),
                color,
            );
        }
    } else {
        for (width, color) in [(3.0, Color32::BLACK), (1.0, Color32::WHITE)] {
            for axis in [vec2(8.0, 0.0), vec2(0.0, 8.0)] {
                painter.line_segment([pointer - axis, pointer + axis], Stroke::new(width, color));
            }
        }
    }
}

#[test]
#[ignore = "regenerate with tools/readme-assets.sh"]
fn r#move() {
    let mut frames = Animation::new("move");
    move_button(&mut editor(false), Some(&mut frames));
    frames.finish();
}

#[test]
#[ignore = "regenerate with tools/readme-assets.sh"]
fn marks() {
    let mut harness = editor(false);
    let mut frames = Animation::new("marks");
    frames.take(&mut harness, 450);

    key(&mut harness, Key::A);
    draw(
        &mut harness,
        &mut frames,
        [514.0, 177.0],
        [345.0, 145.0],
        230,
    );

    key(&mut harness, Key::T);
    harness.get_by_label("L").click();
    harness.run();
    click(&mut harness, [514.0, 158.0]);
    for word in ["More", " bass", " please"] {
        harness.event(Event::Text(word.into()));
        harness.run();
        frames.take(&mut harness, 155);
    }
    key(&mut harness, Key::Enter);
    frames.take(&mut harness, 320);

    key(&mut harness, Key::R);
    draw(
        &mut harness,
        &mut frames,
        [389.0, 228.0],
        [533.0, 324.0],
        230,
    );

    key(&mut harness, Key::D);
    let scribble = [
        [605.0, 329.0],
        [615.0, 341.0],
        [625.0, 347.0],
        [634.0, 333.0],
        [645.0, 324.0],
        [654.0, 338.0],
        [665.0, 342.0],
        [673.0, 328.0],
        [687.0, 318.0],
        [702.0, 327.0],
        [714.0, 320.0],
    ]
    .map(|point| editor_pos(&harness, point));
    let start = scribble[0];
    harness.hover_at(start);
    harness.drag_at(start);
    harness.run();
    for &sample in &scribble[1..] {
        harness.hover_at(sample);
        harness.run();
        frames.take(&mut harness, 40);
    }
    harness.drop_at(scribble[scribble.len() - 1]);
    harness.run();
    key(&mut harness, Key::Escape);
    frames.take(&mut harness, 1450);
    assert_eq!(harness.state().export_parts().1.annotations().len(), 4);
    frames.finish();
}

#[test]
#[ignore = "regenerate with tools/readme-assets.sh"]
fn guides() {
    let mut harness = editor(true);
    let mut frames = Animation::new("guides");
    frames.take(&mut harness, 600);

    let start = editor_pos(&harness, [365.0, 227.0]);
    let end = editor_pos(&harness, [418.0, 242.0]);
    harness.hover_at(start);
    harness.run();
    frames.take(&mut harness, 380);
    animate_drag(&mut harness, Some(&mut frames), start, end, 1550);
    let gap_labels = harness.output().shapes.iter().filter(
        |clipped| matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text() == "92"),
    );
    let spec = scattershot_core::Spec::new(harness.state().export_parts().1);
    assert_eq!(gap_labels.count(), 2, "missing spacing guides: {spec:?}");
    harness.drop_at(end);
    harness.run();
    key(&mut harness, Key::Escape);
    frames.take(&mut harness, 1320);
    frames.finish();
}

#[test]
#[ignore = "regenerate with tools/readme-assets.sh"]
fn output() {
    let mut harness = editor(false);
    move_button(&mut harness, None);
    let (image, document) = harness.state().export_parts();
    let root = asset_dir();
    export::render(image, document)
        .save_png(root.join("output.png"))
        .unwrap();
    fs::write(root.join("prompt.txt"), export::copy_prompt(document)).unwrap();
}

fn move_button(harness: &mut Harness<'_, Editor>, mut frames: Option<&mut Animation>) {
    let start = editor_pos(harness, MOVE_START);
    let end = editor_pos(harness, MOVE_END);
    if let Some(frames) = &mut frames {
        frames.take(harness, 650);
        harness.hover_at(start);
        harness.run();
        frames.take(harness, 420);
    }
    click(harness, MOVE_START);
    if let Some(frames) = &mut frames {
        frames.take(harness, 750);
    }
    animate_drag(harness, frames.as_deref_mut(), start, end, 300);
    harness.drop_at(end);
    harness.run();
    key(harness, Key::Escape);
    if let Some(frames) = frames {
        frames.take(harness, 1550);
    }
    let document = harness.state().export_parts().1;
    let spec = scattershot_core::Spec::new(document);
    let [change] = &spec.changes[..] else {
        panic!("expected one button move, got {:?}", spec.changes);
    };
    assert!(change.layer.region.width >= 100 && change.layer.region.width <= 120);
    assert!(change.after.expect("button moved").x > 480);
}

fn builder<State>(size: Vec2) -> egui_kittest::HarnessBuilder<State> {
    egui_kittest::HarnessBuilder::default()
        .with_size(size)
        .with_pixels_per_point(SCALE)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(24)
        .with_context_setup(capture_session::configure_context)
        .with_theme(egui::Theme::Dark)
        .with_os(egui::os::OperatingSystem::Mac)
}

fn editor(uneven_cards: bool) -> Harness<'static, Editor> {
    let image = screenshot("Loop Room", player(uneven_cards));
    let editor = Editor::new(image, asset_dir());
    let width = 480.0;
    let height = points(PLAYER_SIZE).y
        + 2.0 * crate::editor::FIT_MARGIN
        + crate::editor::initial_chrome_height(width);
    let editor_size = vec2(width, height);
    let mut harness =
        builder(editor_size).build_ui_state(|ui, editor: &mut Editor| editor.ui(ui), editor);
    wait_for_detection(&mut harness, |editor| {
        editor
            .export_parts()
            .1
            .all_layers()
            .any(|layer| matches!(&layer.kind, LayerKind::Text { .. }))
    });
    harness.run();
    harness
}

fn wait_for_detection<State>(harness: &mut Harness<'_, State>, ready: impl Fn(&mut State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready(harness.state_mut()) {
        assert!(
            Instant::now() < deadline,
            "synthetic layer detection did not finish"
        );
        thread::sleep(Duration::from_millis(5));
        harness.run();
    }
}

fn points([width, height]: [u32; 2]) -> Vec2 {
    vec2(width as f32 / SCALE, height as f32 / SCALE)
}

fn crop_pos([x, y]: [f32; 2]) -> Pos2 {
    pos2(HARNESS_MARGIN + x / SCALE, HARNESS_MARGIN + y / SCALE)
}

fn editor_pos(harness: &Harness<'_, Editor>, [x, y]: [f32; 2]) -> Pos2 {
    harness.state().image_to_screen(Point::new(x, y))
}

fn key<State>(harness: &mut Harness<'_, State>, key: Key) {
    harness.key_press(key);
    harness.run();
}

fn click(harness: &mut Harness<'_, Editor>, pixel: [f32; 2]) {
    let at = editor_pos(harness, pixel);
    harness.hover_at(at);
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
}

fn draw(
    harness: &mut Harness<'_, Editor>,
    frames: &mut Animation,
    from: [f32; 2],
    to: [f32; 2],
    hold: u32,
) {
    let from = editor_pos(harness, from);
    let to = editor_pos(harness, to);
    animate_drag(harness, Some(frames), from, to, hold);
    harness.drop_at(to);
    harness.run();
}

fn animate_drag<State>(
    harness: &mut Harness<'_, State>,
    mut frames: Option<&mut Animation>,
    from: Pos2,
    to: Pos2,
    hold: u32,
) {
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run();
    let steps = 10;
    for step in 1..=steps {
        harness.hover_at(from.lerp(to, step as f32 / steps as f32));
        harness.run();
        if let Some(frames) = &mut frames {
            frames.take(harness, if step == steps { hold } else { 46 });
        }
    }
}

fn asset_dir() -> PathBuf {
    std::env::var_os("SCATTERSHOT_README_FRAMES")
        .map(PathBuf::from)
        .expect("run tools/readme-assets.sh to set the frame output directory")
}

struct Animation {
    directory: PathBuf,
    timing: String,
    index: usize,
}

impl Animation {
    fn new(name: &str) -> Self {
        let directory = asset_dir().join(name);
        fs::create_dir(&directory).unwrap();
        Self {
            directory,
            timing: String::new(),
            index: 0,
        }
    }

    fn take<State>(&mut self, harness: &mut Harness<'_, State>, millis: u32) {
        let file = format!("{:03}.png", self.index);
        harness
            .render()
            .unwrap()
            .save(self.directory.join(&file))
            .unwrap();
        writeln!(self.timing, "{file} {millis}").unwrap();
        self.index += 1;
    }

    fn finish(self) {
        fs::write(self.directory.join("timing.txt"), self.timing).unwrap();
    }
}

fn desktop() -> DisplayCapture {
    let [width, height] = DESKTOP_SIZE;
    let mut desktop = RgbImage::from_fn(width, height, |x, y| {
        let glow = (2 * x + y) * 60 / (2 * width + height);
        Rgb([24 + glow as u8, 34 + glow as u8, 68 + glow as u8])
    });
    fill(&mut desktop, [0, 0, width, 38], Rgb([29, 37, 66]));
    text(
        &mut desktop,
        [24, 2],
        "Loop Room     File     Edit     View",
        19.0,
        WHITE,
    );
    text(&mut desktop, [811, 2], "9:41 AM", 19.0, WHITE);

    fill(&mut desktop, [475, 56, 451, 384], Rgb([23, 29, 50]));
    fill(&mut desktop, [464, 48, 448, 378], Rgb([234, 246, 246]));
    fill(&mut desktop, [464, 48, 448, 44], Rgb([201, 231, 231]));
    traffic_lights(&mut desktop, [479, 65]);
    text(&mut desktop, [543, 54], "Library", 20.0, INK);
    for y in [110, 192, 274] {
        fill(&mut desktop, [822, y, 70, 62], Rgb([174, 215, 218]));
    }

    let [x, y] = PLAYER_ORIGIN;
    let [player_width, player_height] = PLAYER_SIZE;
    fill(
        &mut desktop,
        [x + 9, y + 10, player_width, player_height],
        Rgb([23, 29, 50]),
    );
    image::imageops::overlay(&mut desktop, &player(false), i64::from(x), i64::from(y));
    let size = points(DESKTOP_SIZE);
    DisplayCapture {
        origin: Point::default(),
        size: Size::new(size.x, size.y),
        scale: SCALE,
        image: screenshot("Desktop", desktop),
        windows: vec![
            WindowFrame {
                rect: rect(x, y, player_width, player_height),
                app: "Loop Room".into(),
                title: "Loop Room".into(),
            },
            WindowFrame {
                rect: rect(464, 48, 448, 378),
                app: "Library".into(),
                title: "Library".into(),
            },
        ],
    }
}

fn player(uneven_cards: bool) -> RgbImage {
    let [width, height] = PLAYER_SIZE;
    let mut image = RgbImage::from_pixel(width, height, PAPER);
    fill(&mut image, [0, 0, 172, height], SIDEBAR);
    traffic_lights(&mut image, [20, 20]);
    text(&mut image, [18, 49], "Loop Room", 23.0, INK);
    text(&mut image, [20, 105], "WORKSPACE", 15.0, MUTED);
    fill(&mut image, [14, 139, 144, 42], Rgb([217, 221, 249]));
    text(&mut image, [26, 142], "Discover", 21.0, ACCENT);
    text(&mut image, [26, 193], "My library", 21.0, INK);
    text(&mut image, [26, 235], "Playlists", 21.0, INK);
    text(&mut image, [21, 368], "DEMO STUDIO", 15.0, MUTED);

    text(&mut image, [201, 24], "Late Night Mix", 39.0, INK);
    text(
        &mut image,
        [203, 79],
        "Small beats for big ideas.",
        21.0,
        MUTED,
    );
    fill(&mut image, [224, 118, 112, 48], ACCENT);
    text(&mut image, [242, 125], "Play mix", 20.0, WHITE);
    text(&mut image, [201, 185], "Up next", 23.0, INK);

    let (middle_x, middle_y) = if uneven_cards { (360, 220) } else { (400, 236) };
    card(&mut image, [200, 236], "Moss FM", Rgb([188, 231, 213]));
    card(
        &mut image,
        [middle_x, middle_y],
        "Soft Static",
        Rgb([229, 208, 247]),
    );
    let right_x = if uneven_cards { 624 } else { 600 };
    card(
        &mut image,
        [right_x, 236],
        "Blue Hour",
        Rgb([194, 218, 251]),
    );
    fill(&mut image, [200, 369, 520, 3], Rgb([214, 222, 238]));
    fill(&mut image, [200, 369, 139, 3], ACCENT);
    text(&mut image, [200, 379], "0:48", 17.0, MUTED);
    text(&mut image, [681, 379], "3:12", 17.0, MUTED);
    image
}

fn traffic_lights(image: &mut RgbImage, [x, y]: [u32; 2]) {
    for (index, color) in [[247, 115, 111], [236, 177, 75], [83, 184, 137]]
        .into_iter()
        .enumerate()
    {
        let center = x + index as u32 * 18;
        for dy in -5i32..=5 {
            for dx in -5i32..=5 {
                if dx * dx + dy * dy <= 28 {
                    image.put_pixel(
                        center.saturating_add_signed(dx),
                        y.saturating_add_signed(dy),
                        Rgb(color),
                    );
                }
            }
        }
    }
}

fn card(image: &mut RgbImage, [x, y]: [u32; 2], title: &str, color: Rgb<u8>) {
    fill(image, [x, y, 120, 80], color);
    for (index, height) in [9, 18, 13, 23, 15, 10, 17, 8].into_iter().enumerate() {
        fill(
            image,
            [x + 13 + index as u32 * 7, y + 40 - height, 4, height],
            INK,
        );
    }
    text(image, [x + 9, y + 43], title, 19.0, INK);
}

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect::from_origin_size(
        Point::new(x as f32, y as f32),
        Size::new(width as f32, height as f32),
    )
}

fn fill(image: &mut RgbImage, [x, y, width, height]: [u32; 4], color: Rgb<u8>) {
    for row in y..y + height {
        for column in x..x + width {
            image.put_pixel(column, row, color);
        }
    }
}

fn text(image: &mut RgbImage, [x, y]: [u32; 2], value: &str, px: f32, ink: Rgb<u8>) {
    let sprite = scattershot_render::text_label(
        value,
        &Style {
            color: Color::BLACK,
            size: px / 6.0,
        },
    )
    .unwrap();
    let inset = (px * 0.4) as u32;
    for (index, pixel) in sprite.data().as_chunks::<4>().0.iter().enumerate() {
        // Black Inter is composited onto a white backdrop. In premultiplied
        // RGBA, alpha minus red recovers the ink coverage without the backdrop.
        let coverage = u16::from(pixel[3] - pixel[0]);
        if coverage == 0 {
            continue;
        }
        let column = x + index as u32 % sprite.width() - inset;
        let row = y + index as u32 / sprite.width();
        let output = image.get_pixel_mut(column, row);
        for (channel, ink) in output.0.iter_mut().zip(ink.0) {
            *channel = ((u16::from(*channel) * (255 - coverage) + u16::from(ink) * coverage + 127)
                / 255) as u8;
        }
    }
}

fn screenshot(name: &str, image: RgbImage) -> Screenshot {
    let (width, height) = image.dimensions();
    let rgba = image::DynamicImage::ImageRgb8(image)
        .into_rgba8()
        .into_raw();
    Screenshot {
        name: name.into(),
        width,
        height,
        rgba,
    }
}
