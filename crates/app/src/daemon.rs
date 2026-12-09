use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Context, Ui, ViewportId};
use global_hotkey::hotkey::{HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::capture;
use crate::capture_session::{self, Session};

pub fn run(hotkey: HotKey, out: PathBuf) -> Result<(), String> {
    eframe::run_native(
        "Scattershot",
        capture_session::options(false),
        Box::new(move |creation| {
            let ctx = &creation.egui_ctx;
            capture_session::configure_context(ctx);
            let manager = GlobalHotKeyManager::new()
                .map_err(|error| format!("cannot start global hotkeys: {error}"))?;
            let shortcut = display_hotkey(hotkey, cfg!(target_os = "macos"));
            manager
                .register(hotkey)
                .map_err(|error| format!("cannot register {shortcut}: {error}"))?;
            let pressed = Arc::new(AtomicBool::new(false));
            GlobalHotKeyEvent::set_event_handler(Some({
                let pressed = Arc::clone(&pressed);
                let ctx = ctx.clone();
                move |event: GlobalHotKeyEvent| {
                    if event.id == hotkey.id() && event.state == HotKeyState::Pressed {
                        pressed.store(true, Ordering::Relaxed);
                        ctx.request_repaint_of(ViewportId::ROOT);
                    }
                }
            }));
            println!("{}", startup_line(&shortcut));
            Ok(Box::new(Daemon {
                _manager: manager,
                pressed,
                session: Session::new(out),
            }))
        }),
    )
    .map_err(|error| error.to_string())
}

struct Daemon {
    _manager: GlobalHotKeyManager,
    pressed: Arc<AtomicBool>,
    session: Session,
}

impl eframe::App for Daemon {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        capture_session::TRANSPARENT
    }

    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.pressed.swap(false, Ordering::Relaxed)
            && let Err(error) = self.session.start(capture::grab)
        {
            eprintln!("scattershot: {error}");
        }
        self.session.logic(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if let Err(error) = self.session.ui(ui) {
            eprintln!("scattershot: {error}");
        }
    }
}

fn startup_line(shortcut: &str) -> String {
    format!("Scattershot: press {shortcut} to capture (Ctrl+C to stop)")
}

fn display_hotkey(hotkey: HotKey, macos: bool) -> String {
    let mut display = String::new();
    let modifiers = if macos {
        [
            (Modifiers::CONTROL, "⌃"),
            (Modifiers::ALT, "⌥"),
            (Modifiers::META, "⌘"),
            (Modifiers::SHIFT, "⇧"),
        ]
    } else {
        [
            (Modifiers::CONTROL, "Ctrl+"),
            (Modifiers::ALT, "Alt+"),
            (Modifiers::SHIFT, "Shift+"),
            (Modifiers::META, "Super+"),
        ]
    };
    for (flag, label) in modifiers {
        if hotkey.mods.contains(flag) {
            display.push_str(label);
        }
    }
    let key = hotkey.key.to_string();
    display.push_str(
        key.strip_prefix("Digit")
            .or_else(|| key.strip_prefix("Key"))
            .filter(|suffix| suffix.len() == 1)
            .unwrap_or(&key),
    );
    display
}

#[cfg(test)]
#[test]
fn daemon_startup_formats_hotkeys_for_each_platform() {
    assert_eq!(
        startup_line(&display_hotkey("cmd+shift+2".parse().unwrap(), true)),
        "Scattershot: press ⌘⇧2 to capture (Ctrl+C to stop)"
    );
    assert_eq!(
        startup_line(&display_hotkey("ctrl+shift+2".parse().unwrap(), false)),
        "Scattershot: press Ctrl+Shift+2 to capture (Ctrl+C to stop)"
    );
}
