pub(super) fn configure_event_loop(_options: &mut eframe::NativeOptions) {}

pub(super) fn prepare_windows() {}

pub(crate) fn focus_window(_frame: &eframe::Frame) -> bool {
    true
}

pub(super) fn check_activation() {}

pub(super) fn restore_editor_policy() -> Result<(), String> {
    Ok(())
}
