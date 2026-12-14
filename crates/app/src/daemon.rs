mod watch;

#[cfg(target_os = "macos")]
mod macos_shortcuts;
#[cfg(target_os = "macos")]
mod menu_bar;
#[cfg(target_os = "macos")]
mod quit_event;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
#[cfg(target_os = "macos")]
use std::time::Duration;

use egui::{Context, Ui, ViewportCommand, ViewportId};
use global_hotkey::hotkey::{HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use crate::capture;
use crate::capture_session::{self, Session};
use crate::config::{Config, ConfigFile};

use self::watch::{Monitor, Update};

#[cfg(target_os = "macos")]
use self::macos_shortcuts::Takeover;
#[cfg(target_os = "macos")]
use self::menu_bar::{Action, MenuBar};

/// A menu fades out after the click that closes it; capturing sooner would
/// freeze the fading menu into the screenshot.
#[cfg(target_os = "macos")]
const MENU_FADE: Duration = Duration::from_millis(250);

struct Overrides {
    hotkey: Option<HotKey>,
    out: Option<PathBuf>,
}

impl Overrides {
    fn apply(&self, config: &mut Config) {
        if let Some(hotkey) = self.hotkey {
            config.capture.clear();
            config.capture.push(hotkey);
        }
        config.editor.override_output(self.out.as_deref());
    }
}

pub fn run(hotkey: Option<HotKey>, out: Option<PathBuf>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if capture::linux::is_wayland() {
        return Err(
            "bind `scattershot capture` in your Wayland compositor instead of running the daemon"
                .into(),
        );
    }

    let file = ConfigFile::for_user()?;
    #[cfg(target_os = "macos")]
    let config_path = file.path().to_path_buf();
    let overrides = Overrides { hotkey, out };
    eframe::run_native(
        "Scattershot",
        capture_session::options(false),
        Box::new(move |creation| {
            let ctx = &creation.egui_ctx;
            capture_session::configure_context(ctx);
            #[cfg(target_os = "macos")]
            capture::request_permission();
            #[cfg(target_os = "macos")]
            quit_event::install();
            let mut bindings = Bindings::new(file.state_path())?;
            let (monitor, updates, mut config) = Monitor::start(file, ctx.clone())?;
            if let Some(hotkey) = overrides.hotkey {
                eprintln!(
                    "scattershot: --hotkey {} overrides configured capture shortcuts",
                    label(hotkey)
                );
            }
            overrides.apply(&mut config);
            let shortcuts = bindings.apply(&config);
            println!("{}", startup_line(&shortcuts));
            // The shortcuts still work without the icon, so a failure is only reported.
            #[cfg(target_os = "macos")]
            let menu_bar = MenuBar::new(config.capture.first().copied(), {
                let ctx = ctx.clone();
                move || wake(&ctx)
            })
            .inspect_err(|error| eprintln!("scattershot: {error}"))
            .ok();
            let pressed = Arc::new(AtomicBool::new(false));
            GlobalHotKeyEvent::set_event_handler(Some({
                let registered = Arc::clone(&bindings.registered);
                let pressed = Arc::clone(&pressed);
                let ctx = ctx.clone();
                move |event: GlobalHotKeyEvent| {
                    if event.state == HotKeyState::Pressed
                        && registered
                            .lock()
                            .unwrap()
                            .iter()
                            .any(|key| key.id() == event.id)
                    {
                        pressed.store(true, Ordering::Relaxed);
                        wake(&ctx);
                    }
                }
            }));
            Ok(Box::new(Daemon {
                _monitor: monitor,
                updates,
                bindings,
                overrides,
                pressed,
                session: Session::new(config.editor, Some(creation)),
                #[cfg(target_os = "macos")]
                menu_bar,
                #[cfg(target_os = "macos")]
                config_path,
            }))
        }),
    )
    .map_err(|error| error.to_string())
}

/// Runs the daemon's next pass even while its root window is hidden.
fn wake(ctx: &Context) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::RequestPaintWhileHidden);
    ctx.request_repaint_of(ViewportId::ROOT);
}

struct Bindings {
    manager: GlobalHotKeyManager,
    registered: Arc<Mutex<Vec<HotKey>>>,
    #[cfg(target_os = "macos")]
    takeover: Takeover<'static>,
}

impl Bindings {
    fn new(_state_path: &Path) -> Result<Self, String> {
        let manager = GlobalHotKeyManager::new()
            .map_err(|error| format!("cannot start global hotkeys: {error}"))?;
        Ok(Self {
            manager,
            registered: Arc::new(Mutex::new(Vec::new())),
            #[cfg(target_os = "macos")]
            takeover: Takeover::new(_state_path),
        })
    }

    fn apply(&mut self, config: &Config) -> String {
        let mut registered = self.unregister_previous();
        #[cfg(target_os = "macos")]
        self.update_macos_shortcuts(&config.capture, config.take_over_macos_shortcuts);
        #[cfg(not(target_os = "macos"))]
        let _ = config.take_over_macos_shortcuts;
        for &hotkey in &config.capture {
            if registered.contains(&hotkey) {
                continue;
            }
            match self.manager.register(hotkey) {
                Ok(()) => registered.push(hotkey),
                Err(error) => eprintln!("scattershot: cannot register {}: {error}", label(hotkey)),
            }
        }

        #[cfg(target_os = "macos")]
        if config.take_over_macos_shortcuts
            && config
                .capture
                .iter()
                .any(|hotkey| !registered.contains(hotkey))
        {
            // Do not hold a system shortcut disabled if we could not register ours.
            self.update_macos_shortcuts(&registered, true);
        }
        let shortcuts = registered
            .iter()
            .copied()
            .map(label)
            .collect::<Vec<_>>()
            .join(", ");
        *self.registered.lock().unwrap() = registered;
        shortcuts
    }

    fn unregister_previous(&mut self) -> Vec<HotKey> {
        // Native registration can run on a thread that also delivers key events.
        // Never hold the event handler's lock while waiting for that thread.
        let mut registered = std::mem::take(&mut *self.registered.lock().unwrap());
        registered.retain(|&hotkey| {
            if let Err(error) = self.manager.unregister(hotkey) {
                eprintln!("scattershot: cannot unregister {}: {error}", label(hotkey));
                true
            } else {
                false
            }
        });
        registered
    }

    #[cfg(target_os = "macos")]
    fn update_macos_shortcuts(&self, hotkeys: &[HotKey], take_over: bool) {
        match self.takeover.update(hotkeys, take_over) {
            Ok(blocked) => {
                for hotkey in blocked {
                    eprintln!(
                        "scattershot: {} won't fire while the macOS shortcut is enabled. Turn it off in System Settings → Keyboard → Keyboard Shortcuts → Screenshots, or set take_over_macos_shortcuts = true.",
                        label(hotkey),
                    );
                }
            }
            Err(error) => {
                eprintln!("scattershot: could not update macOS screenshot shortcuts: {error}")
            }
        }
    }
}

impl Drop for Bindings {
    fn drop(&mut self) {
        self.unregister_previous();
        #[cfg(target_os = "macos")]
        self.update_macos_shortcuts(&[], false);
    }
}

fn label(hotkey: HotKey) -> String {
    display_hotkey(hotkey, cfg!(target_os = "macos"))
}

struct Daemon {
    updates: mpsc::Receiver<Update>,
    bindings: Bindings,
    overrides: Overrides,
    pressed: Arc<AtomicBool>,
    session: Session,
    #[cfg(target_os = "macos")]
    menu_bar: Option<MenuBar>,
    #[cfg(target_os = "macos")]
    config_path: PathBuf,
    _monitor: Monitor,
}

impl Daemon {
    #[cfg(target_os = "macos")]
    fn handle_menu(&self, ctx: &Context) {
        let Some(menu_bar) = &self.menu_bar else {
            return;
        };
        for action in menu_bar.actions() {
            match action {
                Action::Capture => {
                    let pressed = Arc::clone(&self.pressed);
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(MENU_FADE);
                        pressed.store(true, Ordering::Relaxed);
                        wake(&ctx);
                    });
                }
                Action::OpenScreenshots => {
                    if let Err(error) = menu_bar::open_screenshots(self.session.save_directory()) {
                        eprintln!("scattershot: {error}");
                    }
                }
                Action::Settings => {
                    if let Err(error) = menu_bar::open_settings(&self.config_path) {
                        eprintln!("scattershot: {error}");
                    }
                }
                Action::ToggleLogin => {
                    if let Err(error) = menu_bar::toggle_login() {
                        eprintln!("scattershot: cannot change the login item: {error}");
                    }
                    menu_bar.refresh_login();
                }
                Action::Quit => {
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for Daemon {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        capture_session::TRANSPARENT
    }

    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        for update in self.updates.try_iter() {
            match update {
                Update::Reload(Ok(mut config)) => {
                    self.overrides.apply(&mut config);
                    let shortcuts = self.bindings.apply(&config);
                    #[cfg(target_os = "macos")]
                    if let Some(menu_bar) = &self.menu_bar {
                        menu_bar.set_shortcut(config.capture.first().copied());
                    }
                    self.session.update_settings(config.editor);
                    let display = if shortcuts.is_empty() {
                        "none registered"
                    } else {
                        &shortcuts
                    };
                    println!("scattershot: shortcuts reloaded: {display}");
                }
                Update::Reload(Err(error)) => eprintln!("scattershot: {error}"),
                Update::Quit => {
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                    return;
                }
            }
        }

        #[cfg(target_os = "macos")]
        self.handle_menu(ctx);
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
    if shortcut.is_empty() {
        "Scattershot: no capture shortcuts registered (Ctrl+C to stop)".into()
    } else {
        format!("Scattershot: press {shortcut} to capture (Ctrl+C to stop)")
    }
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

#[cfg(test)]
#[test]
fn cli_hotkey_overrides_all_configured_capture_hotkeys() {
    let mut config = Config {
        capture: vec![
            "cmd+shift+4".parse().unwrap(),
            "ctrl+alt+x".parse().unwrap(),
        ],
        take_over_macos_shortcuts: false,
        editor: crate::config::EditorSettings::for_test(std::env::temp_dir()),
    };
    let hotkey = "cmd+shift+3".parse().unwrap();
    Overrides {
        hotkey: Some(hotkey),
        out: None,
    }
    .apply(&mut config);
    assert_eq!(config.capture, [hotkey]);
}
