use std::ffi::OsString;
use std::process::Command;

use super::{ConfigFile, template::template};

pub(crate) enum Mode {
    Edit,
    Path,
    Check,
    Template,
}

pub(crate) fn run(mode: Mode) -> Result<String, String> {
    match mode {
        Mode::Template => Ok(template()),
        Mode::Path => Ok(format!("{}\n", ConfigFile::for_user()?.path().display())),
        Mode::Check => {
            ConfigFile::for_user()?.load()?;
            Ok("config ok\n".into())
        }
        Mode::Edit => edit(
            &ConfigFile::for_user()?,
            |name| std::env::var_os(name),
            run_editor,
        ),
    }
}

fn edit(
    file: &ConfigFile,
    env: impl Fn(&str) -> Option<OsString>,
    run: impl FnOnce(Command) -> Result<(), String>,
) -> Result<String, String> {
    file.ensure_exists()?;
    let editor = || env("EDITOR").filter(|value| !value.is_empty());
    let selected = env("VISUAL")
        .filter(|value| !value.is_empty())
        .or_else(editor);
    if let Some(mut script) = selected {
        // Shell words and flags belong to the editor command, not to the config path.
        script.push(" \"$1\"");
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(script)
            .arg("scattershot-config")
            .arg(file.path());
        run(command)?;
        file.load()?;
        Ok("config ok — a running daemon reloads it automatically\n".into())
    } else {
        let mut command = Command::new("open");
        command.arg("-t").arg(file.path());
        run(command)?;
        Ok(format!("Opened {}\n", file.path().display()))
    }
}

fn run_editor(mut command: Command) -> Result<(), String> {
    let status = command.status().map_err(|error| {
        format!(
            "cannot start {}: {error}",
            command.get_program().to_string_lossy()
        )
    })?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("config editor exited with {status}"))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::config::tests::TempHome;

    #[test]
    fn edit_creates_the_template_then_leaves_existing_bytes_alone() {
        let home = TempHome::new("config-create");
        let file = ConfigFile::new(home.0.clone());
        let visual = |name: &str| (name == "VISUAL").then(|| "my-editor".into());
        let expected = template();
        let message = edit(&file, visual, |_| {
            assert_eq!(fs::read(file.path()).unwrap(), expected.as_bytes());
            Ok(())
        })
        .unwrap();
        assert!(message.contains("reloads"));

        let edited = b"# Keep me\r\n[save]\r\nauto = true\r\n";
        fs::write(file.path(), edited).unwrap();
        edit(&file, visual, |_| Ok(())).unwrap();
        assert_eq!(fs::read(file.path()).unwrap(), edited);
    }

    #[test]
    fn prefers_visual_then_editor_and_opens_without_checking_in_the_fallback() {
        let home = TempHome::new("config editor's precedence");
        let file = ConfigFile::new(home.0.clone());
        for (visual, editor, selected) in [
            (Some("code --wait"), Some("nano"), "code --wait"),
            (Some(""), Some("nano"), "nano"),
        ] {
            let env = |name: &str| match name {
                "VISUAL" => visual.map(OsString::from),
                "EDITOR" => editor.map(OsString::from),
                _ => None,
            };
            let error = edit(&file, env, |command| {
                assert_eq!(command.get_program(), "sh");
                assert_eq!(
                    command.get_args().collect::<Vec<_>>(),
                    [
                        OsString::from("-c"),
                        format!("{selected} \"$1\"").into(),
                        "scattershot-config".into(),
                        file.path().as_os_str().into(),
                    ]
                );
                fs::write(file.path(), "[save]\nunknown = true").unwrap();
                Ok(())
            })
            .unwrap_err();
            assert!(error.starts_with(&format!("{}:2: ", file.path().display())));
            assert!(error.contains("unknown"));
        }
        let message = edit(
            &file,
            |_| None,
            |command| {
                assert_eq!(command.get_program(), "open");
                assert_eq!(
                    command.get_args().collect::<Vec<_>>(),
                    ["-t".as_ref(), file.path().as_os_str()]
                );
                Ok(())
            },
        )
        .unwrap();
        assert!(message.contains(&file.path().display().to_string()));
    }
}
