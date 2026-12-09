use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

/// Lists Scattershot under Screen Recording and, the first time this binary
/// asks, shows macOS's own prompt with a button to the setting.
pub(super) fn request() {
    if !CGPreflightScreenCaptureAccess() {
        CGRequestScreenCaptureAccess();
    }
}
