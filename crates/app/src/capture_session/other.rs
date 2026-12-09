use scattershot_core::Point;

use super::EditorScreen;

pub(super) fn configure_event_loop(
    _options: &mut eframe::NativeOptions,
    _activate_on_launch: bool,
) {
}

pub(super) fn prepare_overlay(_title: &str) {}

pub(super) fn activate() {}

pub(super) fn focus_overlay(_title: &str) {}

pub(super) fn overlay_is_key(_title: &str) -> bool {
    true
}

pub(super) fn editor_screen(_origin: Option<Point>) -> Option<EditorScreen> {
    None
}

pub(super) fn prepare_editor(_title: &str) {}

pub(super) fn set_regular_policy(_regular: bool) -> Result<(), String> {
    Ok(())
}

pub(super) fn set_cursor(_icon: egui::CursorIcon) {}

pub(super) struct CaptureSound;

impl CaptureSound {
    pub(super) fn load() -> Option<Self> {
        None
    }

    pub(super) fn play(&self) {}
}
