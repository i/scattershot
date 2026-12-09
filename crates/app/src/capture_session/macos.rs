use egui::{CursorIcon, pos2, vec2};
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, available};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication,
    NSApplicationActivationPolicy, NSAutoresizingMaskOptions, NSCursor, NSScreen,
    NSScreenSaverWindowLevel, NSSound, NSUserInterfaceItemIdentification,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowAnimationBehavior, NSWindowButton, NSWindowCollectionBehavior,
    NSWindowOrderingMode,
};
use objc2_foundation::{NSString, ns_string};
use scattershot_core::Point;
use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};

use super::EditorScreen;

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

pub(super) fn editor_screen(origin: Option<Point>) -> Option<EditorScreen> {
    let main_thread = MainThreadMarker::new()?;
    let _application = NSApplication::sharedApplication(main_thread);
    let screens = NSScreen::screens(main_thread);
    let primary = screens.firstObject()?;
    let primary_frame = primary.frame();
    let desktop_top = primary_frame.origin.y + primary_frame.size.height;
    let screen = origin
        .and_then(|origin| {
            screens.iter().find(|screen| {
                let frame = screen.frame();
                let top = desktop_top - frame.origin.y - frame.size.height;
                origin.x == frame.origin.x as f32 && origin.y == top as f32
            })
        })
        .or_else(|| NSScreen::mainScreen(main_thread))
        .unwrap_or(primary);
    let visible = screen.visibleFrame();
    Some(EditorScreen {
        origin: pos2(
            visible.origin.x as f32,
            (desktop_top - visible.origin.y - visible.size.height) as f32,
        ),
        visible_size: vec2(visible.size.width as f32, visible.size.height as f32),
        scale: screen.backingScaleFactor() as f32,
    })
}

pub(super) fn prepare_editor(title: &str) {
    let Some(window) = window_with_title(title) else {
        return;
    };
    install_vibrancy(&window);
    for kind in [
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        // AppKit can reset the controls when rebuilding its titlebar.
        if let Some(button) = window.standardWindowButton(kind)
            && !button.isHidden()
        {
            button.setHidden(true);
        }
    }
}

#[expect(
    unsafe_code,
    reason = "AppKit exposes the parent view as an unretained link"
)]
fn install_vibrancy(window: &NSWindow) {
    let Some(content) = window.contentView() else {
        return;
    };
    // SAFETY: The live window retains the frame view, and we are on the AppKit thread.
    let Some(parent) = (unsafe { content.superview() }) else {
        return;
    };
    let identifier = ns_string!("Scattershot.Editor.Vibrancy");
    if parent
        .subviews()
        .iter()
        .any(|view| view.identifier().as_deref() == Some(identifier))
    {
        return;
    }
    // SAFETY: The AppKit appearance name is an immutable framework constant.
    let appearance = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
    window.setAppearance(appearance.as_deref());
    let effect = NSVisualEffectView::initWithFrame(window.mtm().alloc(), content.frame());
    effect.setIdentifier(Some(identifier));
    effect.setMaterial(NSVisualEffectMaterial::HUDWindow);
    effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    effect.setState(NSVisualEffectState::Active);
    effect.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    // Winit casts contentView back to WinitView; wgpu puts its Metal layer inside
    // that view. A sibling underneath preserves both and can't take their clicks.
    parent.addSubview_positioned_relativeTo(&effect, NSWindowOrderingMode::Below, Some(&content));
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

/// The sound macOS plays for its own screenshots.
pub(super) struct CaptureSound(Retained<NSSound>);

impl CaptureSound {
    /// `None` when this macOS does not ship the sound file.
    pub(super) fn load() -> Option<Self> {
        let path = ns_string!(
            "/System/Library/Components/CoreAudio.component/Contents/SharedSupport/SystemSounds/system/Screen Capture.aif"
        );
        let sound = NSSound::initWithContentsOfFile_byReference(NSSound::alloc(), path, true)?;
        Some(Self(sound))
    }

    pub(super) fn play(&self) {
        // Restart it, so captures in quick succession each make a sound.
        self.0.stop();
        self.0.play();
    }
}
