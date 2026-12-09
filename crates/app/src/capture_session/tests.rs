use egui::ViewportId;
use scattershot_core::{Point, Size};

use super::Session;
use crate::capture::{Capture, CaptureError, DisplayCapture};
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
    let mut session = Session::new(".scattershot".into());
    session.start(frozen_screen).unwrap();
    session
        .start(|| panic!("an active overlay must not be recaptured"))
        .unwrap();
    session.finish(CropOutcome::Edit(screenshot())).unwrap();
    let first_editor = session.editors[0].id;
    session.start(frozen_screen).unwrap();
    session.finish(CropOutcome::Edit(screenshot())).unwrap();
    let editor_ids: Vec<ViewportId> = session.editors.iter().map(|editor| editor.id).collect();
    assert_eq!(editor_ids.len(), 2);
    assert_eq!(editor_ids[0], first_editor);
    assert_ne!(editor_ids[0], editor_ids[1]);
}
