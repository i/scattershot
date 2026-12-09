use std::path::{Path, PathBuf};

use super::ConfigFile;

/// Where settings live unless `SCATTERSHOT_CONFIG` names a file.
#[cfg(target_os = "macos")]
const DEFAULT_PATH: &str = "Library/Application Support/Scattershot/config.toml";
#[cfg(not(target_os = "macos"))]
const DEFAULT_PATH: &str = ".scattershot/config.toml";

impl ConfigFile {
    pub(crate) fn for_user() -> Result<Self, String> {
        let home =
            std::env::home_dir().ok_or_else(|| "cannot locate your home directory".to_owned())?;
        let explicit = std::env::var_os("SCATTERSHOT_CONFIG").map(PathBuf::from);
        Ok(Self::resolve(home, explicit))
    }

    #[cfg(test)]
    pub(crate) fn new(home: PathBuf) -> Self {
        Self::resolve(home, None)
    }

    fn resolve(home: PathBuf, explicit: Option<PathBuf>) -> Self {
        let path = explicit.unwrap_or_else(|| home.join(DEFAULT_PATH));
        let state_path = path.with_file_name("state.toml");
        Self {
            home,
            path,
            state_path,
        }
    }

    pub(crate) fn state_path(&self) -> &Path {
        &self.state_path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_sits_next_to_the_config_even_when_the_path_is_overridden() {
        let home = PathBuf::from("/home/test-user");
        let file = ConfigFile::resolve(home.clone(), None);
        assert_eq!(file.path(), home.join(DEFAULT_PATH));
        assert_eq!(file.state_path(), file.path().with_file_name("state.toml"));

        let custom = home.join("custom/shortcuts.toml");
        let file = ConfigFile::resolve(home.clone(), Some(custom.clone()));
        assert_eq!(file.path(), custom);
        assert_eq!(file.state_path(), home.join("custom/state.toml"));
    }
}
