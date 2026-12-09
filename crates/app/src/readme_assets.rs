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
use image::RgbaImage;
use scattershot_core::{LayerKind, Point, Rect, Size, Spec};

use crate::capture::{Capture, DisplayCapture, WindowFrame};
use crate::config::EditorSettings;
use crate::crop::{Crop, CropOutcome};
use crate::editor::Editor;
use crate::screenshot::Screenshot;
use crate::{capture_session, export};

const SCALE: f32 = 2.0;
const HARNESS_MARGIN: f32 = 8.0;
const LAPTOP_SCREEN: Vec2 = vec2(1512.0, 982.0);
const MOVE_START: [f32; 2] = [176.0, 68.0];
const MOVE_END: [f32; 2] = [176.0, 452.0];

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
    let [width, height] = [display.image.width, display.image.height];
    let mut harness = builder(points([width, height]) + Vec2::splat(2.0 * HARNESS_MARGIN))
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
    let start = crop_pos([38.0, 73.0]);
    let window = crop_pos([174.0, 221.0]);
    harness.hover_at(start);
    harness.run();
    frames.take(&mut harness, 550);
    for step in 1..=6 {
        harness.hover_at(start.lerp(window, step as f32 / 6.0));
        harness.run();
        frames.take(&mut harness, 55);
    }
    key(&mut harness, Key::Space);
    let whole_window = crop_highlight(&harness);
    frames.take(&mut harness, 800);
    harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, -1.0),
        source: MouseWheelSource::Unknown,
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    let region = crop_highlight(&harness);
    assert!(
        whole_window.contains_rect(region) && (55.0..70.0).contains(&region.width()),
        "scroll should narrow {whole_window:?} to Quick Create, got {region:?}"
    );
    frames.take(&mut harness, 950);

    key(&mut harness, Key::Space);
    let start = crop_pos([231.0, 219.0]);
    let end = crop_pos([759.0, 462.0]);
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
    move_button(&mut editor("dashboard"), Some(&mut frames));
    frames.finish();
}

#[test]
#[ignore = "regenerate with tools/readme-assets.sh"]
fn marks() {
    let mut harness = editor("login");
    let mut frames = Animation::new("marks");
    frames.take(&mut harness, 450);

    key(&mut harness, Key::A);
    draw(
        &mut harness,
        &mut frames,
        [353.0, 299.0],
        [485.0, 329.0],
        230,
    );

    key(&mut harness, Key::T);
    harness.get_by_label("L").click();
    harness.run();
    click(&mut harness, [241.0, 278.0]);
    for word in ["Too", " faint"] {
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
        [45.0, 613.0],
        [681.0, 697.0],
        230,
    );

    key(&mut harness, Key::D);
    let scribble = [
        [434.0, 767.0],
        [450.0, 764.0],
        [468.0, 767.0],
        [487.0, 764.0],
        [505.0, 766.0],
        [521.0, 763.0],
        [531.0, 765.0],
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
    let mut harness = editor("login");
    // Start with a wider gap on the right so spacing competes with neither
    // the form's centre line nor the button's original x coordinate.
    let right_start = editor_pos(&harness, [625.0, 639.0]);
    let right_end = editor_pos(&harness, [655.0, 639.0]);
    click(&mut harness, [625.0, 639.0]);
    animate_drag(&mut harness, None, right_start, right_end, 0);
    harness.drop_at(right_end);
    harness.run();
    key(&mut harness, Key::Escape);
    let spec = Spec::new(harness.state().export_parts().1);
    let [right] = &spec.changes[..] else {
        panic!("expected one right-hand button move: {spec:?}");
    };
    let right_shift = right.after.unwrap().x - right.layer.region.x;
    assert!(
        right_shift > 20,
        "right-hand button did not move far enough: {spec:?}"
    );

    let mut frames = Animation::new("guides");
    frames.take(&mut harness, 450);

    let start = [286.0, 639.0];
    click(&mut harness, start);
    draw(&mut harness, &mut frames, start, [334.0, 553.0], 260);
    let spec = Spec::new(harness.state().export_parts().1);
    let change = spec
        .changes
        .iter()
        .find(|change| change.layer.region.x < 400)
        .unwrap_or_else(|| panic!("expected the centre button to move: {spec:?}"));
    let source = change.layer.region;
    assert!(
        source.width > 150 && source.height > 40,
        "wrong button: {spec:?}"
    );
    let offset = change.after.unwrap();
    let lifted = editor_pos(
        &harness,
        [
            start[0] + (offset.x - source.x) as f32,
            start[1] + (offset.y - source.y) as f32,
        ],
    );
    let end = editor_pos(
        &harness,
        [start[0] + (right_shift / 2) as f32 + 1.0, start[1] - 2.0],
    );
    animate_drag(&mut harness, Some(&mut frames), lifted, end, 120);
    // Releasing Command here lets the new spacing candidate take over from
    // the alignment line that was held while the pointer was above the row.
    harness.event(Event::ModifiersChanged(Modifiers::COMMAND));
    harness.run();
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
    frames.take(&mut harness, 1430);
    let labels: Vec<_> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => text.galley.text().parse::<u32>().ok(),
            _ => None,
        })
        .collect();
    let snapped = Spec::new(harness.state().export_parts().1);
    assert!(
        matches!(labels[..], [a, b] if a.abs_diff(b) <= 1),
        "missing equal gaps: {labels:?}; {snapped:?}"
    );
    harness.drop_at(end);
    harness.run();
    key(&mut harness, Key::Escape);
    frames.take(&mut harness, 1320);
    frames.finish();
}

#[test]
#[ignore = "regenerate with tools/readme-assets.sh"]
fn output() {
    let mut harness = editor("dashboard");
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
    let spec = Spec::new(harness.state().export_parts().1);
    let [change] = &spec.changes[..] else {
        panic!("expected one button move: {spec:?}");
    };
    assert!(change.layer.region.width > 140, "wrong button: {spec:?}");
    assert!(change.after.expect("button moved").y > 410);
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

fn editor(name: &str) -> Harness<'static, Editor> {
    let image = load(name);
    let image_px = vec2(image.width as f32, image.height as f32);
    let (size, _, _) = capture_session::editor_window_size(image_px, SCALE, LAPTOP_SCREEN);
    let editor = Editor::new(image, EditorSettings::for_test(asset_dir()));
    // The harness wraps the editor UI in an 8-point margin on every side.
    let mut harness = builder(size + Vec2::splat(2.0 * HARNESS_MARGIN))
        .build_ui_state(|ui, editor: &mut Editor| editor.ui(ui), editor);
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
            "demo layer detection did not finish"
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
    let image = load("desktop");
    let size = points([image.width, image.height]);
    DisplayCapture {
        origin: Point::default(),
        size: Size::new(size.x, size.y),
        scale: SCALE,
        image,
        windows: fs::read_to_string(asset_dir().join("windows.txt"))
            .unwrap()
            .lines()
            .map(window)
            .collect(),
    }
}

fn window(bounds: &str) -> WindowFrame {
    let bounds: Vec<f32> = bounds
        .split_whitespace()
        .map(|value| value.parse().unwrap())
        .collect();
    let [x, y, width, height] = bounds[..] else {
        panic!("invalid demo window bounds: {bounds:?}");
    };
    WindowFrame {
        rect: Rect::from_origin_size(Point::new(x, y), Size::new(width, height)),
        app: "Browser".into(),
        title: String::new(),
    }
}

fn load(name: &str) -> Screenshot {
    Screenshot::load(&asset_dir().join(format!("{name}.png"))).unwrap()
}
