use egui::CursorIcon;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, available};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSCursor, NSScreenSaverWindowLevel,
    NSTitlebarSeparatorStyle, NSToolbar, NSWindow, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowToolbarStyle,
};
use objc2_foundation::NSString;
use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};

pub(super) fn configure_event_loop(options: &mut eframe::NativeOptions, activate_on_launch: bool) {
    options.event_loop_builder = Some(Box::new(move |builder| {
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(activate_on_launch);
    }));
}

pub(super) fn prepare_overlay(title: &str) {
    if let Some(window) = window_with_title(title) {
        window.setLevel(NSScreenSaverWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        // A fade-in would blend the frozen screen with the live one.
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    }
}

pub(super) fn activate() {
    let application = application();
    if !application.isActive() {
        if available!(macos = 14.0) {
            application.activate();
        } else {
            #[allow(deprecated)]
            application.activateIgnoringOtherApps(true);
        }
    }
}

pub(super) fn focus_overlay(title: &str) {
    activate();
    if let Some(window) = window_with_title(title) {
        window.makeKeyAndOrderFront(None);
    }
}

pub(super) fn overlay_is_key(title: &str) -> bool {
    application().isActive() && window_with_title(title).is_some_and(|window| window.isKeyWindow())
}

pub(super) fn editor_titlebar_height(title: &str) -> Option<(f32, bool)> {
    let window = window_with_title(title)?;
    let installed_toolbar = available!(macos = 11.0) && window.toolbar().is_none();
    if installed_toolbar {
        // Let AppKit position the traffic lights through resize and fullscreen.
        // The viewport already hides the title and makes the titlebar transparent.
        let identifier = NSString::from_str("Scattershot.Editor");
        let toolbar = NSToolbar::initWithIdentifier(window.mtm().alloc(), &identifier);
        window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        window.setToolbar(Some(&toolbar));
        window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
    }

    // The full-size content view includes the titlebar; the layout rect excludes it.
    let layout = window.contentLayoutRect();
    let height = window.frame().size.height - (layout.origin.y + layout.size.height);
    Some((height as f32, installed_toolbar))
}

pub(super) fn set_regular_policy(regular: bool) -> Result<(), String> {
    let policy = if regular {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    if application().setActivationPolicy(policy) {
        Ok(())
    } else {
        Err(format!(
            "cannot switch to the {policy:?} macOS activation policy"
        ))
    }
}

fn application() -> Retained<NSApplication> {
    let main_thread = MainThreadMarker::new().expect("native windows run on the main thread");
    NSApplication::sharedApplication(main_thread)
}

fn window_with_title(title: &str) -> Option<Retained<NSWindow>> {
    let title = NSString::from_str(title);
    // Immediate viewports don't expose native handles.
    application()
        .windows()
        .iter()
        .find(|window| *window.title() == *title)
}

/// Sets the cursor now rather than on the next mouse move. Once the mouse
/// moves, winit's cursor rectangles apply the same icon.
pub(super) fn set_cursor(icon: CursorIcon) {
    let cursor = match icon {
        CursorIcon::Crosshair => NSCursor::crosshairCursor(),
        CursorIcon::PointingHand => NSCursor::pointingHandCursor(),
        _ => NSCursor::arrowCursor(),
    };
    cursor.set();
}
