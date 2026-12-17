pub(crate) mod command;
mod locations;
mod parse;
mod template;

#[cfg(test)]
pub(crate) mod tests;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use egui::Key;
use global_hotkey::hotkey::HotKey;

// Spelled per platform because the template shows it to the user.
#[cfg(target_os = "macos")]
const DEFAULT_HOTKEY: &str = "cmd+shift+2";

#[cfg(not(target_os = "macos"))]
const DEFAULT_HOTKEY: &str = "ctrl+shift+2";

const DEFAULT_SAVE_DIRECTORY: &str = "~/Pictures/Scattershot";

const DEFAULT_AUTO_SAVE: bool = false;

const DEFAULT_TAKEOVER: bool = false;

const DEFAULT_CAPTURE_SOUND: bool = true;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub(crate) capture: Vec<HotKey>,
    pub(crate) take_over_macos_shortcuts: bool,
    pub(crate) editor: EditorSettings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EditorSettings {
    pub(crate) keys: EditorKeys,
    pub(crate) save: SaveSettings,
    /// Play macOS's screenshot sound when a crop is kept. The capture
    /// session reads it; the editor does not.
    pub(crate) capture_sound: bool,
}

impl EditorSettings {
    #[cfg(test)]
    pub(crate) fn for_test(directory: PathBuf) -> Self {
        Self {
            keys: EditorKeys::default(),
            save: SaveSettings {
                directory,
                auto: false,
            },
            capture_sound: false,
        }
    }

    pub(crate) fn override_output(&mut self, out: Option<&Path>) {
        if let Some(out) = out {
            self.save.directory = out.to_owned();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SaveSettings {
    pub(crate) directory: PathBuf,
    pub(crate) auto: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EditorKeys {
    pub(crate) select: Key,
    pub(crate) text: Key,
    pub(crate) arrow: Key,
    pub(crate) rectangle: Key,
    pub(crate) filled: Key,
    pub(crate) draw: Key,
    pub(crate) crop: Key,
    pub(crate) guides: Key,
    pub(crate) eyedropper: Key,
    pub(crate) brush_sizes: [Key; 3],
    pub(crate) copy_drag: CopyModifier,
}

/// The modifier that, held as a drag starts, drags a copy instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyModifier {
    /// Cmd on macOS, Ctrl elsewhere.
    Command,
    /// Option on macOS, Alt elsewhere.
    Option,
}

impl CopyModifier {
    pub(crate) fn is_held(self, modifiers: egui::Modifiers) -> bool {
        match self {
            Self::Command => modifiers.command,
            Self::Option => modifiers.alt,
        }
    }

    /// The name the config file uses.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Command => "cmd",
            Self::Option => "option",
        }
    }
}

impl Default for EditorKeys {
    fn default() -> Self {
        Self {
            select: Key::V,
            text: Key::T,
            arrow: Key::A,
            rectangle: Key::R,
            filled: Key::F,
            draw: Key::D,
            crop: Key::C,
            guides: Key::G,
            eyedropper: Key::E,
            brush_sizes: [Key::Num1, Key::Num2, Key::Num3],
            copy_drag: CopyModifier::Command,
        }
    }
}

pub(crate) struct ConfigFile {
    home: PathBuf,
    path: PathBuf,
    state_path: PathBuf,
}

impl ConfigFile {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn load(&self) -> Result<Config, String> {
        match fs::read_to_string(&self.path) {
            Ok(text) => self.parse(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(self.defaults()),
            Err(error) => Err(self.error(1, format_args!("cannot read file: {error}"))),
        }
    }

    pub(crate) fn load_or_default(&self) -> Config {
        self.load().unwrap_or_else(|error| {
            eprintln!("scattershot: {error}");
            self.defaults()
        })
    }

    fn defaults(&self) -> Config {
        Config {
            capture: vec![
                DEFAULT_HOTKEY
                    .parse()
                    .expect("valid default capture shortcut"),
            ],
            take_over_macos_shortcuts: DEFAULT_TAKEOVER,
            editor: EditorSettings {
                keys: EditorKeys::default(),
                save: SaveSettings {
                    directory: self.save_directory(Path::new(DEFAULT_SAVE_DIRECTORY)),
                    auto: DEFAULT_AUTO_SAVE,
                },
                capture_sound: DEFAULT_CAPTURE_SOUND,
            },
        }
    }

    pub(crate) fn error(&self, line: usize, problem: impl std::fmt::Display) -> String {
        let problem = problem.to_string();
        format!(
            "{}:{line}: {}",
            self.path.display(),
            problem.replace(['\r', '\n'], " ")
        )
    }
}
