mod parse;

#[cfg(test)]
mod tests;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use egui::Key;
use global_hotkey::hotkey::HotKey;

const DEFAULT_HOTKEY: &str = "cmdorctrl+shift+2";

const DEFAULT_SAVE_DIRECTORY: &str = "Pictures/Scattershot";

#[derive(Debug)]
pub(crate) struct Config {
    pub(crate) capture: Vec<HotKey>,
    pub(crate) take_over_macos_shortcuts: bool,
    pub(crate) editor: EditorSettings,
}

#[derive(Clone, Debug)]
pub(crate) struct EditorSettings {
    pub(crate) keys: EditorKeys,
    pub(crate) save: SaveSettings,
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
        }
    }

    pub(crate) fn override_output(&mut self, out: Option<&Path>) {
        if let Some(out) = out {
            self.save.directory = out.to_owned();
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SaveSettings {
    pub(crate) directory: PathBuf,
    pub(crate) auto: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct EditorKeys {
    pub(crate) select: Key,
    pub(crate) layers: Key,
    pub(crate) text: Key,
    pub(crate) arrow: Key,
    pub(crate) rectangle: Key,
    pub(crate) filled: Key,
    pub(crate) draw: Key,
    pub(crate) guides: Key,
}

impl Default for EditorKeys {
    fn default() -> Self {
        Self {
            select: Key::V,
            layers: Key::L,
            text: Key::T,
            arrow: Key::A,
            rectangle: Key::R,
            filled: Key::F,
            draw: Key::D,
            guides: Key::G,
        }
    }
}

pub(crate) struct ConfigFile {
    home: PathBuf,
    path: PathBuf,
}

impl ConfigFile {
    pub(crate) fn for_user() -> Result<Self, String> {
        std::env::home_dir()
            .map(Self::new)
            .ok_or_else(|| "cannot locate your home directory".into())
    }

    pub(crate) fn new(home: PathBuf) -> Self {
        let path = home.join(".scattershot/config.toml");
        Self { home, path }
    }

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
            take_over_macos_shortcuts: false,
            editor: EditorSettings {
                keys: EditorKeys::default(),
                save: SaveSettings {
                    directory: self.home.join(DEFAULT_SAVE_DIRECTORY),
                    auto: false,
                },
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
