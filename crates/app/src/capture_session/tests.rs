use egui::{ViewportId, vec2};
use scattershot_core::{Point, Size};

use super::{CaptureDisplay, Session, editor_window_size};
use crate::capture::{Capture, CaptureError, DisplayCapture};
use crate::config::EditorSettings;
use crate::crop::CropOutcome;
use crate::screenshot::Screenshot;

fn frozen_screen() -> Result<Capture, CaptureError> {
    Ok(Capture {
        displays: vec![DisplayCapture {
            origin: Point::default(),
            size: Size::new(1.0, 1.0),
            scale: 1.0,
            image: screenshot(),
            windows: Vec::new(),
            #[cfg(target_os = "linux")]
            output: None,
        }],
    })
}

fn screenshot() -> Screenshot {
    Screenshot {
        name: "fixture".into(),
        width: 1,
        height: 1,
        rgba: vec![0, 0, 0, 255],
    }
}

#[test]
fn capture_session_ignores_reentry_until_crop_finishes_but_not_while_editors_are_open() {
    let mut session = Session::new(EditorSettings::for_test(std::env::temp_dir()), None);
    session.start(frozen_screen).unwrap();
    session
        .start(|| panic!("an active overlay must not be recaptured"))
        .unwrap();
    let display = CaptureDisplay {
        origin: Point::default(),
        size: vec2(1.0, 1.0),
        scale: 2.0,
    };
    session
        .finish(CropOutcome::Edit(screenshot()), display)
        .unwrap();
    let first_editor = session.editors[0].id;
    session.start(frozen_screen).unwrap();
    session
        .finish(CropOutcome::Edit(screenshot()), display)
        .unwrap();
    let editor_ids: Vec<ViewportId> = session.editors.iter().map(|editor| editor.id).collect();
    assert_eq!(editor_ids.len(), 2);
    assert_eq!(editor_ids[0], first_editor);
    assert_ne!(editor_ids[0], editor_ids[1]);
}

#[test]
fn a_small_retina_image_opens_at_actual_size_with_note_space() {
    let (size, minimum, zoom) = editor_window_size(vec2(600.0, 400.0), 2.0, vec2(1440.0, 960.0));
    assert_eq!(zoom, 1.0);
    assert_eq!(size.x, minimum.x);
    assert!(size.x < 700.0);
    let canvas_height = size.y - crate::editor::initial_chrome_height(size.x);
    assert_eq!(canvas_height, 272.0);
}

#[test]
fn a_large_image_fits_inside_the_screen_with_even_margins() {
    let (size, _, zoom) = editor_window_size(vec2(3000.0, 2000.0), 2.0, vec2(1440.0, 960.0));
    assert_eq!(size.y, 864.0);
    assert!(size.x <= 1296.0);
    let canvas = size - vec2(0.0, crate::editor::initial_chrome_height(size.x));
    let margins = (canvas - vec2(1500.0, 1000.0) * zoom) * 0.5;
    assert!((36.0..=36.5).contains(&margins.x));
    assert!((36.0..=36.5).contains(&margins.y));
}

#[test]
fn a_wide_image_on_a_narrow_screen_wraps_without_opening_a_tall_window() {
    let screen = vec2(600.0, 900.0);
    let (size, minimum, zoom) = editor_window_size(vec2(6000.0, 500.0), 2.0, screen);
    assert_eq!(size.x, 540.0);
    assert!(size.y < 320.0);
    assert!(minimum.x < size.x);
    assert!(
        crate::editor::initial_chrome_height(size.x) > crate::editor::initial_chrome_height(800.0)
    );
    assert!((zoom - 0.156).abs() < 0.0001);
}

#[cfg(target_os = "macos")]
#[test]
fn the_macos_screenshot_sound_loads() {
    assert!(super::platform::CaptureSound::load().is_some());
}

#[test]
fn the_app_icon_is_a_square_image_big_enough_for_the_dock() {
    let icon = super::app_icon();
    assert_eq!(icon.width, icon.height);
    assert!(icon.width >= 512, "{}", icon.width);
}
