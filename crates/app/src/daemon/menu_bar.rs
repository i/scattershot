//! The daemon's menu bar icon. Its menu starts a capture, opens screenshots
//! and settings, switches the login item, and quits.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, mpsc};

use global_hotkey::hotkey::HotKey;
use tray_icon::menu::accelerator::Accelerator;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::bundle;

/// The glyph `tools/app-icon.py` draws: black on transparent, 2x.
const GLYPH: &[u8] = include_bytes!("../../assets/menu-bar.png");

pub(super) enum Action {
    Capture,
    OpenScreenshots,
    Settings,
    ToggleLogin,
    Quit,
}

pub(super) struct MenuBar {
    _icon: TrayIcon,
    capture: MenuItem,
    screenshots: MenuItem,
    settings: MenuItem,
    /// Only Scattershot.app has a login item to switch.
    login: Option<CheckMenuItem>,
    quit: MenuItem,
    clicks: mpsc::Receiver<MenuId>,
}

impl MenuBar {
    /// `wake` runs after each click, so the daemon handles it on its next pass.
    pub(super) fn new(
        shortcut: Option<HotKey>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let capture = MenuItem::new("Capture", true, shortcut.map(accelerator));
        let screenshots = MenuItem::new("Open Screenshots Folder…", true, None);
        let settings = MenuItem::new("Settings…", true, None);
        let login = bundle::launched_as_app()
            .then(|| CheckMenuItem::new("Open at Login", true, bundle::starts_at_login(), None));
        let quit = MenuItem::new("Quit Scattershot", true, None);
        let menu = Menu::new();
        let error = |error: tray_icon::menu::Error| format!("cannot build the menu: {error}");
        menu.append(&capture).map_err(error)?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(error)?;
        menu.append(&screenshots).map_err(error)?;
        menu.append(&settings).map_err(error)?;
        if let Some(login) = &login {
            menu.append(login).map_err(error)?;
        }
        menu.append(&PredefinedMenuItem::separator())
            .map_err(error)?;
        menu.append(&quit).map_err(error)?;

        let icon = TrayIconBuilder::new()
            .with_icon_templated(glyph()?)
            .with_tooltip("Scattershot")
            .with_menu(Box::new(menu))
            .build()
            .map_err(|error| format!("cannot add the menu bar icon: {error}"))?;

        let (sender, clicks) = mpsc::channel();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if sender.send(event.id).is_ok() {
                wake();
            }
        })));
        Ok(Self {
            _icon: icon,
            capture,
            screenshots,
            settings,
            login,
            quit,
            clicks,
        })
    }

    pub(super) fn set_shortcut(&self, shortcut: Option<HotKey>) {
        if let Err(error) = self.capture.set_accelerator(shortcut.map(accelerator)) {
            eprintln!("scattershot: cannot show the capture shortcut in the menu: {error}");
        }
    }

    /// Shows the login item as macOS has it, after a change or a failed one.
    pub(super) fn refresh_login(&self) {
        if let Some(login) = &self.login {
            login.set_checked(bundle::starts_at_login());
        }
    }

    pub(super) fn actions(&self) -> impl Iterator<Item = Action> + '_ {
        self.clicks.try_iter().filter_map(|id| {
            if id == *self.capture.id() {
                Some(Action::Capture)
            } else if id == *self.screenshots.id() {
                Some(Action::OpenScreenshots)
            } else if id == *self.settings.id() {
                Some(Action::Settings)
            } else if self.login.as_ref().is_some_and(|login| id == *login.id()) {
                Some(Action::ToggleLogin)
            } else if id == *self.quit.id() {
                Some(Action::Quit)
            } else {
                None
            }
        })
    }
}

fn accelerator(hotkey: HotKey) -> Accelerator {
    Accelerator::new(hotkey.mods, hotkey.key)
}

fn glyph() -> Result<Icon, String> {
    let image = image::load_from_memory(GLYPH)
        .expect("the bundled menu bar glyph is a PNG")
        .into_rgba8();
    let (width, height) = image.dimensions();
    Icon::from_rgba_with_scale(image.into_raw(), width, height, 2.0)
        .map_err(|error| format!("cannot load the menu bar icon: {error}"))
}

/// The open-at-login state and the menu stay in step only through macOS, so
/// a switch flips whatever macOS reports now.
pub(super) fn toggle_login() -> Result<(), String> {
    bundle::set_starts_at_login(!bundle::starts_at_login())
}

pub(super) fn open_settings(path: &Path) -> Result<(), String> {
    open(path, &["-t"])
}

pub(super) fn open_screenshots(path: &Path) -> Result<(), String> {
    let directory = fs::create_dir_all(path)
        .and_then(|()| path.canonicalize())
        .map_err(|error| {
            format!(
                "cannot prepare screenshot directory {}: {error}",
                path.display()
            )
        })?;
    open(&directory, &[])
}

fn open(path: &Path, flags: &[&str]) -> Result<(), String> {
    let status = Command::new("open")
        .args(flags)
        .arg(path)
        .status()
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "cannot open {}: open exited with {status}",
            path.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::tests::TempHome;

    #[test]
    fn opening_screenshots_reports_a_blocked_output_directory() {
        let home = TempHome::new("blocked-screenshots");
        let path = home.0.join("Screenshot Folder");
        fs::write(&path, b"not a directory").unwrap();

        let error = open_screenshots(&path).unwrap_err();

        assert!(error.contains("cannot prepare screenshot directory"));
        assert!(error.contains(path.to_str().unwrap()));
        assert_eq!(fs::read(&path).unwrap(), b"not a directory");
    }
}
