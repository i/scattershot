use std::process::Command;

use objc2::{MainThreadMarker, available};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication};
use objc2_core_graphics::CGRequestScreenCaptureAccess;
use objc2_foundation::ns_string;

const SCREEN_RECORDING_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// Tells the user why the capture did nothing. A daemon started by launchd
/// has no terminal, so without this a denied capture fails silently.
pub(super) fn explain_missing_permission() {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let application = NSApplication::sharedApplication(main_thread);
    // The daemon is a background app; without activation the alert opens
    // behind whatever the user is looking at.
    if available!(macos = 14.0) {
        application.activate();
    } else {
        #[allow(deprecated)]
        application.activateIgnoringOtherApps(true);
    }
    let alert = NSAlert::new(main_thread);
    alert.setMessageText(ns_string!("Scattershot needs Screen Recording permission"));
    alert.setInformativeText(ns_string!(
        "Turn on scattershot in System Settings > Privacy & Security > Screen Recording, \
         then press the capture shortcut again."
    ));
    alert.addButtonWithTitle(ns_string!("Open System Settings"));
    alert.addButtonWithTitle(ns_string!("Cancel"));
    if alert.runModal() == NSAlertFirstButtonReturn {
        // The request is what lists Scattershot in that setting, so the user
        // has a switch to turn on instead of adding the binary by hand.
        CGRequestScreenCaptureAccess();
        // Best effort: the alert already said where the setting is.
        let _ = Command::new("/usr/bin/open")
            .arg(SCREEN_RECORDING_SETTINGS)
            .status();
    }
}
