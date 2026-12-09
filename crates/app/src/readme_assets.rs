use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::{fs, thread};

use egui::{CentralPanel, Event, Frame, Key, Modifiers, PointerButton, Pos2, Vec2, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use image::RgbaImage;
use scattershot_core::{Document, LayerId, LayerKind, Point, Rect, Size, Spec};

use crate::capture::{Capture, DisplayCapture, WindowFrame};
use crate::config::EditorSettings;
use crate::crop::{Crop, CropOutcome};
use crate::editor::Editor;
use crate::screenshot::Screenshot;
use crate::{capture_session, export};

const SCALE: f32 = 2.0;
const HARNESS_MARGIN: f32 = 8.0;
/// Where the demo grabs the card to copy, in the captured window's pixels:
/// inside the "Active Accounts" card, clear of its text.
const CARD_GRAB: [f32; 2] = [604.0, 378.0];
/// How far right the copy goes: one card plus the gap between cards.
const CARD_STEP: f32 = 409.0;
const RETYPES: [(&str, &str); 3] = [
    ("Active Accounts", "Retention"),
    ("45,678", "94.2%"),
    ("Engagement exceed targets", "Up 3 points this quarter"),
];
const NOTE: &str = "Add this here";
const NOTE_AT: [f32; 2] = [468.0, 512.0];
const ARROW_FROM: [f32; 2] = [610.0, 520.0];
const ARROW_TO: [f32; 2] = [740.0, 440.0];

// The inherent method takes precedence when egui_kittest/wgpu is enabled.
// Keep the ignored test compilable without making wgpu a default test dependency.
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

/// One take through the features: capture a window, ⌘-drag a card into the
/// gap with the guides, retype the copy, and point at it with a note.
#[test]
#[ignore = "regenerate with tools/readme-assets.sh"]
fn demo() {
    let display = desktop();
    let screen = vec2(display.size.width, display.size.height);
    let mut frames = Animation::new("demo");
    let window = capture_window(display, &mut frames);
    fs::write(
        asset_dir().join("title.txt"),
        format!("Scattershot - {}", window.name),
    )
    .unwrap();

    let mut harness = editor(window, screen);
    frames.scene = "editor";
    frames.take(&mut harness, 900);
    copy_card(&mut harness, &mut frames);
    for (from, to) in RETYPES {
        retype(&mut harness, &mut frames, from, to);
    }
    point_at_copy(&mut harness, &mut frames);
    frames.finish();

    let (image, document) = harness.state().export_parts();
    let root = asset_dir();
    export::render(image, document)
        .save_png(root.join("output.png"))
        .unwrap();
    fs::write(root.join("prompt.txt"), export::copy_prompt(document)).unwrap();
}

fn capture_window(display: DisplayCapture, frames: &mut Animation) -> Screenshot {
    let mut harness = builder(points([display.image.width, display.image.height])).build_ui_state(
        |ui, crop: &mut Crop| {
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ui, |ui| crop.ui(ui, 0));
        },
        Crop::new(Capture {
            displays: vec![display],
        }),
    );
    harness.set_render_cursor(false);
    let ctx = harness.ctx.clone();
    wait_for_detection(&mut harness, |crop| !crop.detected_layers(&ctx).is_empty());

    frames.scene = "capture";
    let start = crop_pos([700.0, 140.0]);
    harness.hover_at(start);
    harness.run();
    frames.take(&mut harness, 900);
    key(&mut harness, Key::Space);
    frames.take(&mut harness, 350);
    glide(&mut harness, frames, crop_pos([560.0, 520.0]), 900);
    harness.drag_at(
        harness
            .ctx
            .input(|input| input.pointer.hover_pos())
            .unwrap(),
    );
    harness.run();
    harness.drop_at(crop_pos([560.0, 520.0]));
    harness.run();
    match harness.state_mut().take_outcome() {
        Some(CropOutcome::Edit(window)) => window,
        _ => panic!("expected the click to edit the window"),
    }
}

/// ⌘-drags the "Active Accounts" card into the gap. The guides line the
/// copy up with the card above it and the card beside it.
fn copy_card(harness: &mut Harness<'_, Editor>, frames: &mut Animation) {
    let from = editor_pos(harness, CARD_GRAB);
    let to = editor_pos(harness, [CARD_GRAB[0] + CARD_STEP, CARD_GRAB[1]]);
    glide(harness, frames, from, 500);
    harness.event(Event::ModifiersChanged(Modifiers::COMMAND));
    harness.event_modifiers(button(from, true), Modifiers::COMMAND);
    harness.run();
    let steps = 14;
    for step in 1..=steps {
        let pos = from.lerp(to, step as f32 / steps as f32);
        harness.event_modifiers(Event::PointerMoved(pos), Modifiers::COMMAND);
        harness.run();
        frames.take(harness, if step == steps { 1100 } else { 45 });
    }
    harness.event_modifiers(button(to, false), Modifiers::COMMAND);
    harness.event(Event::ModifiersChanged(Modifiers::NONE));
    harness.run();
    frames.take(harness, 500);

    let document = harness.state().export_parts().1;
    let card = document.copies().first().expect("the drag made a copy");
    let copy = document.placement(card.id);
    let above = card_around(document, "New Customers");
    let beside = card_around(document, "Active Accounts");
    assert!(
        copy.min().x == above.min().x && copy.min().y == beside.min().y,
        "the copy at {copy:?} should line up with {above:?} and {beside:?}"
    );
}

/// The smallest detected region around the text `words`: its card.
fn card_around(document: &Document, words: &str) -> Rect {
    let text = text_layer(document, words, false);
    document
        .layers()
        .iter()
        .filter(|layer| matches!(layer.kind, LayerKind::Region))
        .filter(|layer| layer.source.contains_rect(document.placement(text)))
        .map(|layer| layer.source)
        .min_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
        .unwrap_or_else(|| panic!("no card around {words:?}"))
}

/// A detected text layer, or with `copy` the copy of it that came in the
/// pasted card.
fn text_layer(document: &Document, words: &str, copy: bool) -> LayerId {
    let layers = if copy {
        document.copies()
    } else {
        document.layers()
    };
    layers
        .iter()
        .find(|layer| matches!(&layer.kind, LayerKind::Text { text, .. } if text == words))
        .unwrap_or_else(|| {
            let found: Vec<_> = layers
                .iter()
                .filter_map(|layer| match &layer.kind {
                    LayerKind::Text { text, .. } => Some(text.as_str()),
                    LayerKind::Region => None,
                })
                .collect();
            panic!("no text layer {words:?} among {found:?}")
        })
        .id
}

fn retype(harness: &mut Harness<'_, Editor>, frames: &mut Animation, from: &str, to: &str) {
    let label = text_layer(harness.state().export_parts().1, from, true);
    let rect = harness.state().export_parts().1.placement(label);
    // The end of the line: detection can put a small region over its start.
    let at = editor_pos(
        harness,
        [rect.max().x - 8.0, (rect.min().y + rect.max().y) / 2.0],
    );
    glide(harness, frames, at, 250);
    harness.run_steps(20);
    for _ in 0..2 {
        click_at(harness, at);
    }
    frames.take(harness, 450);
    let mut typed = String::new();
    for character in to.chars() {
        typed.push(character);
        harness.event(Event::Text(character.to_string()));
        harness.run();
        if character == ' ' || typed.len() == to.len() {
            frames.take(harness, 140);
        }
    }
    key(harness, Key::Enter);
    frames.take(harness, 450);
    let document = harness.state().export_parts().1;
    assert_eq!(document.edit(label).unwrap().text.as_deref(), Some(to));
}

fn point_at_copy(harness: &mut Harness<'_, Editor>, frames: &mut Animation) {
    key(harness, Key::A);
    let from = editor_pos(harness, ARROW_FROM);
    let to = editor_pos(harness, ARROW_TO);
    glide(harness, frames, from, 250);
    harness.drag_at(from);
    harness.run();
    let steps = 10;
    for step in 1..=steps {
        harness.hover_at(from.lerp(to, step as f32 / steps as f32));
        harness.run();
        frames.take(harness, if step == steps { 300 } else { 40 });
    }
    harness.drop_at(to);
    harness.run();

    key(harness, Key::T);
    harness.get_by_label("L").click();
    harness.run();
    let at = editor_pos(harness, NOTE_AT);
    glide(harness, frames, at, 300);
    click_at(harness, at);
    for word in NOTE.split_inclusive(' ') {
        harness.event(Event::Text(word.into()));
        harness.run();
        frames.take(harness, 180);
    }
    key(harness, Key::Enter);
    key(harness, Key::V);
    key(harness, Key::Escape);
    let rest = editor_pos(harness, [NOTE_AT[0] - 120.0, NOTE_AT[1] + 40.0]);
    glide(harness, frames, rest, 2600);

    let spec = Spec::new(harness.state().export_parts().1);
    assert!(
        spec.text.iter().any(|text| text.text == NOTE) && spec.marks.len() == 1,
        "expected the note and its arrow: {spec:?}"
    );
}

fn builder<State>(size: Vec2) -> egui_kittest::HarnessBuilder<State> {
    egui_kittest::HarnessBuilder::default()
        .with_size(size + Vec2::splat(2.0 * HARNESS_MARGIN))
        .with_pixels_per_point(SCALE)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(24)
        .with_context_setup(capture_session::configure_context)
        .with_theme(egui::Theme::Dark)
        .with_os(egui::os::OperatingSystem::Mac)
}

/// The editor a capture opens, sized for a screen of `screen` points.
fn editor(image: Screenshot, screen: Vec2) -> Harness<'static, Editor> {
    let image_px = vec2(image.width as f32, image.height as f32);
    let (size, _, _) = capture_session::editor_window_size(image_px, SCALE, screen);
    let editor = Editor::new(image, EditorSettings::for_test(asset_dir()));
    let mut harness = builder(size).build_ui_state(|ui, editor: &mut Editor| editor.ui(ui), editor);
    harness.set_render_cursor(false);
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

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::COMMAND,
    }
}

fn click_at(harness: &mut Harness<'_, Editor>, at: Pos2) {
    harness.hover_at(at);
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
}

/// Moves the pointer to `to` the way a hand would, then holds for `hold`
/// milliseconds.
fn glide<State>(harness: &mut Harness<'_, State>, frames: &mut Animation, to: Pos2, hold: u32) {
    let from = harness
        .ctx
        .input(|input| input.pointer.hover_pos())
        .unwrap_or(to);
    let steps = ((to - from).length() / 40.0).ceil().clamp(1.0, 10.0) as u32;
    for step in 1..=steps {
        // Ease out, so the pointer settles on its target.
        let t = step as f32 / steps as f32;
        harness.hover_at(from.lerp(to, 1.0 - (1.0 - t).powi(2)));
        harness.run();
        frames.take(harness, if step == steps { hold } else { 35 });
    }
}

fn asset_dir() -> PathBuf {
    std::env::var_os("SCATTERSHOT_README_FRAMES")
        .map(PathBuf::from)
        .expect("run tools/readme-assets.sh to set the frame output directory")
}

/// Frames for `tools/readme-assets.py`, which draws the real macOS cursor
/// over each one: the harness can only draw its own.
struct Animation {
    directory: PathBuf,
    timing: String,
    index: usize,
    scene: &'static str,
}

impl Animation {
    fn new(name: &str) -> Self {
        let directory = asset_dir().join(name);
        fs::create_dir(&directory).unwrap();
        Self {
            directory,
            timing: String::new(),
            index: 0,
            scene: "",
        }
    }

    fn take<State>(&mut self, harness: &mut Harness<'_, State>, millis: u32) {
        let file = format!("{:03}.png", self.index);
        harness
            .render()
            .unwrap()
            .save(self.directory.join(&file))
            .unwrap();
        let pointer = harness.ctx.input(|input| input.pointer.hover_pos());
        let cursor = harness.output().platform_output.cursor_icon;
        let at = pointer.map_or_else(|| "- -".to_owned(), |at| format!("{} {}", at.x, at.y));
        writeln!(
            self.timing,
            "{file} {millis} {} {at} {cursor:?}",
            self.scene
        )
        .unwrap();
        self.index += 1;
    }

    fn finish(self) {
        fs::write(self.directory.join("timing.txt"), self.timing).unwrap();
    }
}

fn desktop() -> DisplayCapture {
    let mut image = load("desktop");
    image.name = "Capture 2026-12-10 09:41:00".into();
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
