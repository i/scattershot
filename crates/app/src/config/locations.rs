use std::fs;
use std::path::{Path, PathBuf};

use super::ConfigFile;

impl ConfigFile {
    pub(crate) fn for_user() -> Result<Self, String> {
        let home =
            std::env::home_dir().ok_or_else(|| "cannot locate your home directory".to_owned())?;
        let executable = std::env::current_exe().ok();
        let explicit = std::env::var_os("SCATTERSHOT_CONFIG").map(PathBuf::from);
        Ok(Self::resolve(home, executable.as_deref(), explicit))
    }

    #[cfg(test)]
    pub(crate) fn new(home: PathBuf) -> Self {
        Self::resolve(home, None, None)
    }

    fn resolve(home: PathBuf, executable: Option<&Path>, explicit: Option<PathBuf>) -> Self {
        let canonical = executable.and_then(|path| fs::canonicalize(path).ok());
        let prefix = canonical.as_deref().and_then(homebrew_prefix);
        let path = explicit.unwrap_or_else(|| match prefix {
            Some(prefix) => prefix.join("etc/scattershot/config.toml"),
            None => home.join(".scattershot/config.toml"),
        });
        let state_path = match prefix {
            Some(prefix) => prefix.join("var/scattershot/state.toml"),
            None => path.with_file_name("state.toml"),
        };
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

fn homebrew_prefix(executable: &Path) -> Option<&Path> {
    let bin = executable.parent()?;
    let formula = bin.parent()?.parent()?;
    let cellar = formula.parent()?;
    // Brew's bin link resolves into a versioned keg even when launchd has no Brew environment.
    if executable.file_name()? == "scattershot"
        && bin.file_name()? == "bin"
        && formula.file_name()? == "scattershot"
        && cellar.file_name()? == "Cellar"
    {
        cellar.parent()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::tests::TempHome;

    #[test]
    fn development_builds_fall_back_to_home_unless_the_path_is_overridden() {
        let scratch = TempHome::new("locations-dev");
        let exe = scratch.0.join("scattershot");
        fs::write(&exe, "").unwrap();
        let file = ConfigFile::resolve(scratch.0.clone(), Some(&exe), None);
        assert_eq!(file.path(), scratch.0.join(".scattershot/config.toml"));
        assert_eq!(file.state_path(), scratch.0.join(".scattershot/state.toml"));

        let override_path = scratch.0.join("custom/shortcuts.toml");
        let file = ConfigFile::resolve(scratch.0.clone(), Some(&exe), Some(override_path.clone()));
        assert_eq!(file.path(), override_path);
        assert_eq!(file.state_path(), scratch.0.join("custom/state.toml"));
    }

    #[cfg(unix)]
    #[test]
    fn homebrew_uses_etc_and_var_even_when_launched_through_its_bin_symlink() {
        let scratch = TempHome::new("locations-brew");
        let prefix = scratch.0.canonicalize().unwrap();
        let cellar_exe = prefix.join("Cellar/scattershot/0.1/bin/scattershot");
        fs::create_dir_all(cellar_exe.parent().unwrap()).unwrap();
        fs::write(&cellar_exe, "").unwrap();
        let symlink = prefix.join("bin/scattershot");
        fs::create_dir(symlink.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&cellar_exe, &symlink).unwrap();

        for exe in [&cellar_exe, &symlink] {
            let file = ConfigFile::resolve(scratch.0.join("home"), Some(exe), None);
            assert_eq!(file.path(), prefix.join("etc/scattershot/config.toml"));
            assert_eq!(file.state_path(), prefix.join("var/scattershot/state.toml"));
            let config = file.parse("[save]\ndirectory = 'shots'\n").unwrap();
            assert_eq!(config.editor.save.directory, scratch.0.join("home/shots"));
        }
        let explicit = prefix.join("custom.toml");
        let file = ConfigFile::resolve(
            scratch.0.join("home"),
            Some(&symlink),
            Some(explicit.clone()),
        );
        assert_eq!(file.path(), explicit);
        assert_eq!(file.state_path(), prefix.join("var/scattershot/state.toml"));
    }
}
