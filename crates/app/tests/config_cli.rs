#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Home(PathBuf);

impl Home {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("scattershot-{test}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.0
                .join("Library/Application Support/Scattershot/config.toml")
        } else {
            self.0.join(".scattershot/config.toml")
        }
    }

    fn config(&self, flag: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_scattershot"))
            .env_remove("SCATTERSHOT_CONFIG")
            .env("HOME", &self.0)
            .args(["config", flag])
            .output()
            .unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn path_prints_only_the_config_location() {
    let home = Home::new("path-flag");
    let result = home.config("--path");
    assert_eq!(result.status.code(), Some(0));
    assert_eq!(
        result.stdout,
        format!("{}\n", home.file().display()).as_bytes()
    );
    assert!(result.stderr.is_empty());
    assert!(!home.file().exists());
}

#[test]
fn check_returns_an_error_for_an_invalid_config_and_success_for_a_valid_one() {
    let home = Home::new("check-flag");
    let file = home.file();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "[save]\nauto = true\n").unwrap();
    let good = home.config("--check");
    assert_eq!(good.status.code(), Some(0));
    assert!(
        String::from_utf8(good.stdout)
            .unwrap()
            .starts_with("config ok")
    );
    assert!(good.stderr.is_empty());

    fs::write(&file, "[save]\nautoo = true\n").unwrap();
    let bad = home.config("--check");
    assert_eq!(bad.status.code(), Some(1));
    assert!(bad.stdout.is_empty());
    let error = String::from_utf8(bad.stderr).unwrap();
    assert!(error.starts_with(&format!("scattershot: {}:2: ", file.display())));
    assert!(error.contains("autoo"));
    assert_eq!(error.lines().count(), 1);
}

#[test]
fn template_prints_valid_toml_without_creating_a_file() {
    let home = Home::new("template-flag");
    let generated = home.config("--template");
    assert_eq!(generated.status.code(), Some(0));
    assert!(generated.stderr.is_empty());
    assert!(!home.file().exists());

    fs::create_dir_all(home.file().parent().unwrap()).unwrap();
    fs::write(home.file(), generated.stdout).unwrap();
    assert_eq!(home.config("--check").status.code(), Some(0));
}
