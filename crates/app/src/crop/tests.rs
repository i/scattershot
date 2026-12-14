use egui::{
    CursorIcon, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2,
    Shape, TouchPhase, vec2,
};
use egui_kittest::Harness;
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

fn display(pixel: impl Fn(u32, u32) -> [u8; 4] + Copy) -> DisplayCapture {
    let rgba = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).flat_map(move |x| pixel(x, y)))
        .collect();
    DisplayCapture {
        origin: Point::default(),
        #[cfg(target_os = "linux")]
        output: None,
        size: Size::new(WIDTH as f32 / SCALE, HEIGHT as f32 / SCALE),
        scale: SCALE,
        image: Screenshot {
            name: "fixture".into(),
            width: WIDTH,
            height: HEIGHT,
            rgba,
        },
        windows: vec![
            WindowFrame {
                rect: rect(40.0, 20.0, 320.0, 200.0),
                app: "Front".into(),
                title: String::new(),
            },
            WindowFrame {
                rect: rect(60.0, 30.0, 370.0, 230.0),
                app: "Behind".into(),
                title: String::new(),
            },
        ],
    }
}

fn harness() -> Harness<'static, Crop> {
    harness_with(display(|x, y| [x as u8, y as u8, (x >> 8) as u8, 255]))
}

fn harness_with(display: DisplayCapture) -> Harness<'static, Crop> {
    let crop = Crop::new(Capture {
        displays: vec![display],
    });
    let mut harness = Harness::builder()
        .with_size(vec2(
            WIDTH as f32 / SCALE + 16.0,
            HEIGHT as f32 / SCALE + 16.0,
        ))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(24)
        .build_ui_state(|ui, crop: &mut Crop| crop.ui(ui, 0), crop);
    harness.run();
    harness
}

fn screen(harness: &Harness<'_, Crop>, [x, y]: [f32; 2]) -> Pos2 {
    harness.ctx.content_rect().min + vec2(8.0 + x / SCALE, 8.0 + y / SCALE)
}

fn start(harness: &mut Harness<'_, Crop>, pixels: [f32; 2]) {
    let at = screen(harness, pixels);
    harness.hover_at(at);
    harness.drag_at(at);
    harness.run();
}

fn move_to(harness: &mut Harness<'_, Crop>, pixels: [f32; 2], modifiers: Modifiers) {
    let at = screen(harness, pixels);
    harness.event_modifiers(Event::PointerMoved(at), modifiers);
    harness.run();
}

fn release(harness: &mut Harness<'_, Crop>, pixels: [f32; 2], modifiers: Modifiers) {
    let pos = screen(harness, pixels);
    harness.event_modifiers(
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers,
        },
        modifiers,
    );
    harness.run();
}

fn key(harness: &mut Harness<'_, Crop>, key: Key, pressed: bool, modifiers: Modifiers) {
    harness.event_modifiers(
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        },
        modifiers,
    );
    harness.run();
}

fn assert_crop(harness: &mut Harness<'_, Crop>, selection: Rect, copy: bool) {
    let outcome = harness.state_mut().take_outcome();
    let image = match (outcome, copy) {
        (Some(CropOutcome::Edit(image)), false) | (Some(CropOutcome::Copy(image)), true) => image,
        _ => panic!("expected {} on release", if copy { "Copy" } else { "Edit" }),
    };
    let fixture = &harness.state().displays()[0].image;
    let expected = fixture.crop(selection, fixture.name.clone());
    assert_eq!(image.name, expected.name);
    assert_eq!(
        (image.width, image.height),
        (expected.width, expected.height)
    );
    assert_eq!(image.rgba, expected.rgba);
}

#[test]
fn crop_opens_with_undimmed_pixels_and_crosshair() {
    let mut harness = harness();
    assert_only_screenshot(&harness);
    move_to(&mut harness, [20.0, 10.0], Modifiers::NONE);
    assert_only_screenshot(&harness);
    assert_eq!(
        harness.output().platform_output.cursor_icon,
        CursorIcon::Crosshair
    );
}

fn assert_only_screenshot(harness: &Harness<'_, Crop>) {
    let shapes = &harness.output().shapes;
    let screenshot = shapes.iter().position(|shape| {
        matches!(&shape.shape, Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default())
    }).expect("the frozen desktop must be painted");
    assert!(
        shapes[screenshot + 1..]
            .iter()
            .all(|shape| matches!(shape.shape, Shape::Noop))
    );
}

#[test]
fn crop_drag_release_edits_exact_pixels_at_scale_two() {
    let mut harness = harness();
    start(&mut harness, [101.0, 75.0]);
    move_to(&mut harness, [188.0, 147.0], Modifiers::COMMAND);
    release(&mut harness, [188.0, 147.0], Modifiers::COMMAND);
    assert_crop(&mut harness, rect(101.0, 75.0, 188.0, 147.0), false);
}

#[test]
fn crop_control_only_at_release_copies() {
    let mut harness = harness();
    start(&mut harness, [101.0, 75.0]);
    move_to(&mut harness, [188.0, 147.0], Modifiers::NONE);
    release(&mut harness, [188.0, 147.0], Modifiers::CTRL);
    assert_crop(&mut harness, rect(101.0, 75.0, 188.0, 147.0), true);
}

#[test]
fn crop_shift_mid_drag_locks_the_current_aspect_ratio() {
    let mut harness = harness();
    let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    start(&mut harness, [100.0, 80.0]);
    move_to(&mut harness, [160.0, 110.0], Modifiers::COMMAND);
    move_to(&mut harness, [160.0, 110.0], command_shift);
    release(&mut harness, [200.0, 100.0], command_shift);
    assert_crop(&mut harness, rect(100.0, 80.0, 200.0, 130.0), false);
}

#[test]
fn crop_option_grows_around_the_start_point() {
    let mut harness = harness();
    let modifiers = Modifiers::COMMAND | Modifiers::ALT;
    harness.drag_at(screen(&harness, [180.0, 110.0]));
    release(&mut harness, [250.0, 150.0], modifiers);
    assert_crop(&mut harness, rect(110.0, 70.0, 250.0, 150.0), false);
}

#[test]
fn crop_space_mid_drag_moves_then_resumes_resizing() {
    let mut harness = harness();
    start(&mut harness, [100.0, 80.0]);
    move_to(&mut harness, [160.0, 120.0], Modifiers::COMMAND);
    key(&mut harness, Key::Space, true, Modifiers::COMMAND);
    move_to(&mut harness, [190.0, 140.0], Modifiers::COMMAND);
    key(&mut harness, Key::Space, false, Modifiers::COMMAND);
    release(&mut harness, [200.0, 150.0], Modifiers::COMMAND);
    assert_crop(&mut harness, rect(130.0, 100.0, 200.0, 150.0), false);
}

#[test]
fn crop_drag_snaps_in_screen_points_unless_command_is_held() {
    for (modifiers, selection) in [
        (Modifiers::NONE, rect(0.0, 108.0, 60.0, 200.0)),
        (Modifiers::COMMAND, rect(15.0, 108.0, 53.0, 190.0)),
    ] {
        let mut harness = harness();
        start(&mut harness, [15.0, 108.0]);
        release(&mut harness, [53.0, 190.0], modifiers);
        assert_crop(&mut harness, selection, false);
    }
}

#[test]
fn crop_space_toggles_window_mode_and_click_takes_frontmost_window() {
    for (modifiers, copy) in [(Modifiers::NONE, false), (Modifiers::CTRL, true)] {
        let mut harness = harness();
        let at = [180.0, 110.0];
        move_to(&mut harness, at, Modifiers::NONE);
        for cursor in [
            CursorIcon::PointingHand,
            CursorIcon::Crosshair,
            CursorIcon::PointingHand,
        ] {
            key(&mut harness, Key::Space, true, Modifiers::NONE);
            key(&mut harness, Key::Space, false, Modifiers::NONE);
            assert_eq!(harness.output().platform_output.cursor_icon, cursor);
        }
        start(&mut harness, at);
        release(&mut harness, at, modifiers);
        assert_crop(&mut harness, rect(40.0, 20.0, 320.0, 200.0), copy);
    }
}

#[test]
fn crop_space_selects_a_display_without_window_geometry() {
    let mut display = display(|x, y| [x as u8, y as u8, 0, 255]);
    display.windows.clear();
    let mut harness = harness_with(display);
    let at = [180.0, 110.0];
    move_to(&mut harness, at, Modifiers::NONE);
    key(&mut harness, Key::Space, true, Modifiers::NONE);
    key(&mut harness, Key::Space, false, Modifiers::NONE);
    start(&mut harness, at);
    release(&mut harness, at, Modifiers::NONE);
    assert_crop(
        &mut harness,
        rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        false,
    );
}

#[test]
fn crop_escape_cancels_during_a_drag() {
    let mut harness = harness();
    start(&mut harness, [101.0, 75.0]);
    move_to(&mut harness, [188.0, 147.0], Modifiers::NONE);
    key(&mut harness, Key::Escape, true, Modifiers::NONE);
    assert!(matches!(
        harness.state_mut().take_outcome(),
        Some(CropOutcome::Cancel)
    ));
}

#[test]
fn crop_click_takes_the_frontmost_window_without_space() {
    for (at, modifiers, selection, copy) in [
        (
            [180.0, 110.0],
            Modifiers::NONE,
            rect(40.0, 20.0, 320.0, 200.0),
            false,
        ),
        (
            [345.0, 110.0],
            Modifiers::CTRL,
            rect(60.0, 30.0, 370.0, 230.0),
            true,
        ),
    ] {
        let mut harness = harness();
        start(&mut harness, at);
        assert!(harness.state_mut().take_outcome().is_none());
        release(&mut harness, at, modifiers);
        assert_crop(&mut harness, selection, copy);
    }
}

#[test]
fn crop_click_on_empty_desktop_does_not_finish() {
    let mut harness = harness();
    let at = [20.0, 10.0];
    start(&mut harness, at);
    release(&mut harness, at, Modifiers::NONE);
    assert!(harness.state_mut().take_outcome().is_none());
}

#[test]
fn crop_outlines_the_hovered_window_until_a_drag_starts() {
    let mut harness = harness();
    let at = [180.0, 110.0];
    let window = egui::Rect::from_min_max(
        screen(&harness, [40.0, 20.0]),
        screen(&harness, [320.0, 200.0]),
    );
    let has_outline = |harness: &Harness<'_, Crop>| {
        harness.output().shapes.iter().any(|shape| {
            matches!(&shape.shape, Shape::Rect(frame)
                if frame.rect == window && frame.fill == egui::Color32::TRANSPARENT
                    && frame.stroke.width > 0.0)
        })
    };
    move_to(&mut harness, at, Modifiers::NONE);
    assert!(has_outline(&harness));
    assert_eq!(
        harness.output().platform_output.cursor_icon,
        CursorIcon::Crosshair
    );
    start(&mut harness, at);
    move_to(&mut harness, [240.0, 150.0], Modifiers::COMMAND);
    assert!(!has_outline(&harness));

    // Returning inside the click threshold doesn't turn a drag into a click.
    release(&mut harness, [184.0, 114.0], Modifiers::COMMAND);
    assert_crop(&mut harness, rect(180.0, 110.0, 184.0, 114.0), false);
}

#[test]
fn crop_enter_does_not_capture_the_hovered_window() {
    let mut harness = harness();
    move_to(&mut harness, [180.0, 110.0], Modifiers::NONE);
    key(&mut harness, Key::Enter, true, Modifiers::NONE);
    assert!(harness.state_mut().take_outcome().is_none());
}

#[test]
fn crop_window_scroll_narrows_to_nested_region_and_widens_back() {
    let outer = rect(90.0, 60.0, 280.0, 170.0);
    let inner = rect(130.0, 90.0, 230.0, 140.0);
    let at = [180.0, 110.0];
    for (widen, expected) in [(false, inner), (true, outer)] {
        let mut harness = harness_with(display(|x, y| {
            let point = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            if inner.contains(point) {
                [235, 190, 130, 255]
            } else if outer.contains(point) {
                [85, 130, 185, 255]
            } else {
                [28, 35, 47, 255]
            }
        }));
        let ctx = harness.ctx.clone();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !harness.state_mut().views[0]
            .detection
            .layers(&ctx)
            .iter()
            .any(|layer| layer.source == inner)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "nested region detection did not finish"
            );
            std::thread::yield_now();
        }
        move_to(&mut harness, at, Modifiers::NONE);
        harness.key_press(Key::Space);
        harness.run();
        for delta in [Some(-2.0), widen.then_some(1.0)].into_iter().flatten() {
            harness.event(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: vec2(0.0, delta),
                source: MouseWheelSource::Unknown,
                phase: TouchPhase::Move,
                modifiers: Modifiers::NONE,
            });
            harness.run();
        }
        start(&mut harness, at);
        release(&mut harness, at, Modifiers::NONE);
        assert_crop(&mut harness, expected, false);
    }
}
