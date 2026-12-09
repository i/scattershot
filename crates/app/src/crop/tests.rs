use egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, TouchPhase, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};
use scattershot_core::{Point, Rect, Size};

use super::{Crop, CropOutcome};
use crate::capture::{Capture, DisplayCapture, WindowFrame};
use crate::screenshot::Screenshot;

const WIDTH: u32 = 400;
const HEIGHT: u32 = 240;
const SCALE: f32 = 2.0;

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect::from_corners(Point::new(left, top), Point::new(right, bottom))
}

fn display(index: usize) -> DisplayCapture {
    let mut rgba = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let point = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            let color = if rect(130.0, 90.0, 230.0, 140.0).contains(point) {
                [235, 190, 130, 255]
            } else if rect(90.0, 60.0, 280.0, 170.0).contains(point) {
                [85, 130, 185, 255]
            } else {
                [28, 35, 47, 255]
            };
            rgba.extend_from_slice(&color);
        }
    }
    DisplayCapture {
        origin: Point::new(index as f32 * WIDTH as f32 / SCALE, 0.0),
        size: Size::new(WIDTH as f32 / SCALE, HEIGHT as f32 / SCALE),
        scale: SCALE,
        image: Screenshot {
            name: format!("fixture {index}"),
            width: WIDTH,
            height: HEIGHT,
            rgba,
        },
        windows: vec![
            WindowFrame {
                rect: rect(40.0, 20.0, 320.0, 200.0),
                app: "Safari".into(),
                title: "GitHub".into(),
            },
            WindowFrame {
                rect: rect(60.0, 30.0, 370.0, 230.0),
                app: "Behind".into(),
                title: String::new(),
            },
        ],
    }
}

fn harness(displays: usize) -> Harness<'static, (Crop, usize)> {
    let capture = Capture {
        displays: (0..displays).map(display).collect(),
    };
    let crop = Crop::new(capture);
    let mut harness = Harness::builder()
        .with_size(vec2(
            WIDTH as f32 / SCALE + 16.0,
            HEIGHT as f32 / SCALE + 16.0,
        ))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(24)
        .build_ui_state(
            |ui, (crop, index): &mut (Crop, usize)| crop.ui(ui, *index),
            (crop, 0),
        );
    harness.run();
    harness
}

fn screen(harness: &Harness<'_, (Crop, usize)>, x: f32, y: f32) -> Pos2 {
    let origin = harness.ctx.content_rect().min + vec2(8.0, 8.0);
    origin + vec2(x / SCALE, y / SCALE)
}

fn hover(harness: &mut Harness<'_, (Crop, usize)>, x: f32, y: f32) {
    harness.hover_at(screen(harness, x, y));
    harness.run();
}

fn click(harness: &mut Harness<'_, (Crop, usize)>, x: f32, y: f32) {
    let at = screen(harness, x, y);
    harness.hover_at(at);
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
}

fn scroll(harness: &mut Harness<'_, (Crop, usize)>, delta: f32) {
    wheel(harness, MouseWheelUnit::Line, delta);
}

fn wheel(harness: &mut Harness<'_, (Crop, usize)>, unit: MouseWheelUnit, delta: f32) {
    harness.event(Event::MouseWheel {
        unit,
        delta: vec2(0.0, delta),
        source: MouseWheelSource::Unknown,
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    harness.run();
}

fn key(harness: &mut Harness<'_, (Crop, usize)>, key: Key, modifiers: Modifiers) {
    harness.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    harness.run();
    harness.event(Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers,
    });
    harness.run();
}

fn assert_image(image: Screenshot, expected: Screenshot) {
    assert_eq!(image.name, expected.name);
    assert_eq!(
        (image.width, image.height),
        (expected.width, expected.height)
    );
    assert_eq!(image.rgba, expected.rgba);
}

fn expected_window(crop: &Crop, index: usize) -> Screenshot {
    let display = &crop.displays()[index];
    display
        .image
        .crop(display.windows[0].rect, display.image.name.clone())
}

#[test]
fn crop_hover_highlights_the_frontmost_overlapping_window() {
    let mut harness = harness(1);
    hover(&mut harness, 180.0, 110.0);
    harness.get_by_label("Safari - GitHub · 280×180");
    assert_eq!(
        harness.output().platform_output.cursor_icon,
        egui::CursorIcon::Crosshair
    );
}

fn hover_outer_region(harness: &mut Harness<'_, (Crop, usize)>) {
    hover(harness, 180.0, 110.0);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        scroll(harness, -1.0);
        if harness.query_by_label_contains("Region ·").is_some() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "detection did not expose a region"
        );
        std::thread::yield_now();
    }
    harness.get_by_label("Region · 190×110");
}

#[test]
fn crop_scroll_follows_nested_regions_and_back_out_to_the_display() {
    let mut harness = harness(1);
    hover_outer_region(&mut harness);
    key(&mut harness, Key::ArrowDown, Modifiers::NONE);
    harness.get_by_label("Region · 100×50");
    key(&mut harness, Key::ArrowUp, Modifiers::NONE);
    harness.get_by_label("Region · 190×110");
    scroll(&mut harness, 1.0);
    harness.get_by_label("Safari - GitHub · 280×180");
    scroll(&mut harness, 1.0);
    harness.get_by_label("Display · 400×240");
}

#[test]
fn crop_point_scroll_accumulates_to_one_step_per_threshold() {
    let mut harness = harness(1);
    hover_outer_region(&mut harness);
    for _ in 0..2 {
        key(&mut harness, Key::ArrowUp, Modifiers::NONE);
    }
    for delta in [-4.0, -7.0, -8.0, -10.0] {
        wheel(&mut harness, MouseWheelUnit::Point, delta);
        harness.get_by_label("Display · 400×240");
    }
    for delta in [-22.0, -16.0, -13.0, -20.0] {
        wheel(&mut harness, MouseWheelUnit::Point, delta);
    }
    harness.get_by_label("Region · 190×110");
}

#[test]
fn crop_wheel_remainder_resets_when_the_hover_chain_changes() {
    let mut harness = harness(1);
    hover_outer_region(&mut harness);
    key(&mut harness, Key::ArrowUp, Modifiers::NONE);
    hover(&mut harness, 70.0, 110.0);
    wheel(&mut harness, MouseWheelUnit::Point, -30.0);
    hover(&mut harness, 180.0, 110.0);
    wheel(&mut harness, MouseWheelUnit::Point, -20.0);
    harness.get_by_label("Safari - GitHub · 280×180");
    wheel(&mut harness, MouseWheelUnit::Point, -20.0);
    harness.get_by_label("Region · 190×110");
}

#[test]
fn crop_click_then_enter_edits_exact_window_pixels() {
    let mut harness = harness(1);
    let expected = expected_window(&harness.state().0, 0);
    click(&mut harness, 180.0, 110.0);
    hover(&mut harness, 18.0, 16.0);
    key(&mut harness, Key::Enter, Modifiers::NONE);
    let Some(CropOutcome::Edit(image)) = harness.state_mut().0.take_outcome() else {
        panic!("Enter must edit the selected window");
    };
    assert_image(image, expected);
}

#[test]
fn crop_drag_snaps_in_screen_points_unless_command_is_held() {
    for modifiers in [Modifiers::NONE, Modifiers::COMMAND] {
        let mut harness = harness(1);
        let from = screen(&harness, 15.0, 108.0);
        let to = screen(&harness, 53.0, 190.0);
        harness.hover_at(from);
        harness.drag_at(from);
        harness.run();
        harness.event(Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers,
        });
        harness.run();
        key(&mut harness, Key::Enter, Modifiers::NONE);
        let Some(CropOutcome::Edit(image)) = harness.state_mut().0.take_outcome() else {
            panic!("Enter must edit the dragged rectangle");
        };
        let selection = if modifiers.command {
            rect(15.0, 108.0, 53.0, 190.0)
        } else {
            rect(0.0, 108.0, 60.0, 200.0)
        };
        let fixture = &harness.state().0.displays()[0].image;
        assert_image(image, fixture.crop(selection, fixture.name.clone()));
    }
}

#[test]
fn crop_escape_cancels_without_a_selection() {
    let mut harness = harness(1);
    key(&mut harness, Key::Escape, Modifiers::NONE);
    assert!(matches!(
        harness.state_mut().0.take_outcome(),
        Some(CropOutcome::Cancel)
    ));
}

#[test]
fn crop_command_c_without_selection_copies_the_hovered_window() {
    let mut harness = harness(1);
    let expected = expected_window(&harness.state().0, 0);
    hover(&mut harness, 180.0, 110.0);
    key(&mut harness, Key::C, Modifiers::COMMAND);
    let Some(CropOutcome::Copy(image)) = harness.state_mut().0.take_outcome() else {
        panic!("Command-C must copy the hovered window");
    };
    assert_image(image, expected);
}

#[test]
fn crop_command_c_in_the_key_viewport_copies_the_other_viewports_hover() {
    let mut harness = harness(2);
    let expected = expected_window(&harness.state().0, 1);
    harness.state_mut().1 = 1;
    hover(&mut harness, 180.0, 110.0);
    harness.get_by_label("Safari - GitHub · 280×180");

    harness.event(Event::PointerGone);
    harness.state_mut().1 = 0;
    key(&mut harness, Key::C, Modifiers::COMMAND);
    let Some(CropOutcome::Copy(image)) = harness.state_mut().0.take_outcome() else {
        panic!("Command-C on the key viewport must copy the window hovered on display 2");
    };
    assert_image(image, expected);
}

#[test]
fn crop_selecting_on_a_second_display_clears_the_first_selection() {
    let mut harness = harness(2);
    click(&mut harness, 180.0, 110.0);
    harness.get_by_label("Edit ↵");
    harness.state_mut().1 = 1;
    harness.run();
    click(&mut harness, 180.0, 110.0);
    harness.get_by_label("Edit ↵");
    harness.state_mut().1 = 0;
    harness.run();
    assert!(harness.query_by_label("Edit ↵").is_none());
}

#[test]
fn crop_double_click_inside_the_selection_edits_it() {
    let mut harness = harness(1);
    let expected = expected_window(&harness.state().0, 0);
    click(&mut harness, 180.0, 110.0);
    click(&mut harness, 180.0, 110.0);
    let Some(CropOutcome::Edit(image)) = harness.state_mut().0.take_outcome() else {
        panic!("double click must edit the selected window");
    };
    assert_image(image, expected);
}

#[test]
fn crop_shift_corner_resize_then_move_can_be_copied_from_the_action_bar() {
    let mut harness = harness(1);
    click(&mut harness, 180.0, 110.0);
    for (from, to, modifiers) in [
        (
            (320.0, 200.0),
            (250.0, 110.0),
            Modifiers::SHIFT | Modifiers::COMMAND,
        ),
        ((160.0, 90.0), (190.0, 114.0), Modifiers::COMMAND),
    ] {
        let from = screen(&harness, from.0, from.1);
        let to = screen(&harness, to.0, to.1);
        harness.hover_at(from);
        harness.drag_at(from);
        harness.run();
        harness.event_modifiers(Event::PointerMoved(to), modifiers);
        harness.run();
        harness.event(Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers,
        });
        harness.run();
    }
    let fixture = &harness.state().0.displays()[0].image;
    let expected = fixture.crop(rect(70.0, 44.0, 280.0, 179.0), fixture.name.clone());
    harness.get_by_label("Copy ⌘C").click();
    harness.run();
    let Some(CropOutcome::Copy(image)) = harness.state_mut().0.take_outcome() else {
        panic!("Copy button must copy the adjusted selection");
    };
    assert_image(image, expected);
}
