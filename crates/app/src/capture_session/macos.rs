use objc2::{MainThreadMarker, available};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSScreenSaverWindowLevel,
    NSWindowCollectionBehavior,
};
use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};

pub(super) fn configure_event_loop(options: &mut eframe::NativeOptions) {
    // winit would otherwise promote the capture process to Regular during launch.
    options.event_loop_builder = Some(Box::new(|builder| {
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(true);
    }));
}

pub(super) fn prepare_windows() {
    let main_thread = MainThreadMarker::new().expect("overlay windows run on the main thread");
    let application = NSApplication::sharedApplication(main_thread);
    let behavior = NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::IgnoresCycle;

    // eframe does not expose native handles for immediate viewports.
    for window in &application.windows() {
        if window.level() != NSScreenSaverWindowLevel {
            window.setLevel(NSScreenSaverWindowLevel);
            window.setCollectionBehavior(behavior);
        }
    }
    request_activation(&application);
}

pub(crate) fn focus_window(frame: &eframe::Frame) -> bool {
    let Some(window) = frame.winit_window() else {
        return true;
    };
    // eframe only shows the root window after it has painted the first frame.
    if window.is_visible() != Some(true) {
        return false;
    }

    let main_thread = MainThreadMarker::new().expect("window focus runs on the main thread");
    request_activation(&NSApplication::sharedApplication(main_thread));
    // The root must end up key even if showing a secondary viewport made it key first.
    window.focus_window();
    true
}

pub(super) fn check_activation() {
    let main_thread = MainThreadMarker::new().expect("window focus runs on the main thread");
    if !NSApplication::sharedApplication(main_thread).isActive() {
        eprintln!(
            "scattershot: the capture overlay is visible but macOS did not give it keyboard focus"
        );
    }
}

fn request_activation(application: &NSApplication) {
    if available!(macos = 14.0) && !application.isActive() {
        application.activate();
    }
}

pub(super) fn restore_editor_policy() -> Result<(), String> {
    let main_thread = MainThreadMarker::new().expect("the editor runs on the main thread");
    let application = NSApplication::sharedApplication(main_thread);
    if !application.setActivationPolicy(NSApplicationActivationPolicy::Regular) {
        return Err("cannot make the editor a regular macOS application".into());
    }
    Ok(())
}
