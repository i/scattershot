use super::*;

pub(crate) struct TempHome(pub(crate) PathBuf);

impl TempHome {
    pub(crate) fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("scattershot-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn file() -> ConfigFile {
    ConfigFile::new(PathBuf::from("/home/test-user"))
}

#[test]
fn omitted_settings_preserve_the_standard_shortcuts_and_use_a_home_relative_save_root() {
    let config = file().parse("").unwrap();
    assert_eq!(config.capture, vec![DEFAULT_HOTKEY.parse().unwrap()]);
    assert!(!config.take_over_macos_shortcuts);
    assert_eq!(config.editor.keys.arrow, Key::A);
    assert_eq!(config.editor.keys.crop, Key::C);
    assert_eq!(config.editor.keys.guides, Key::G);
    assert_eq!(config.editor.keys.eyedropper, Key::E);
    assert_eq!(
        config.editor.keys.brush_sizes,
        [Key::Num1, Key::Num2, Key::Num3]
    );
    assert!(!config.editor.save.auto);
    assert_eq!(
        config.editor.save.directory,
        Path::new("/home/test-user/Pictures/Scattershot"),
    );
    assert!(config.editor.capture_sound);
}

#[test]
fn the_capture_sound_can_be_turned_off() {
    let config = file().parse("[capture]\nsound = false").unwrap();
    assert!(!config.editor.capture_sound);
}

#[test]
fn copy_drag_defaults_to_command_and_can_be_option() {
    assert_eq!(
        file().parse("").unwrap().editor.keys.copy_drag,
        CopyModifier::Command,
    );
    let config = file()
        .parse("[shortcuts.editor]\ncopy_drag = 'option'")
        .unwrap();
    assert_eq!(config.editor.keys.copy_drag, CopyModifier::Option);
}

#[test]
fn eyedropper_and_brush_size_shortcuts_can_be_remapped() {
    let config = file()
        .parse("[shortcuts.editor]\neyedropper = 'p'\nsize_small = '6'\nsize_medium = '7'\nsize_large = '8'")
        .unwrap();
    assert_eq!(config.editor.keys.eyedropper, Key::P);
    assert_eq!(
        config.editor.keys.brush_sizes,
        [Key::Num6, Key::Num7, Key::Num8]
    );
}

#[test]
fn capture_accepts_a_single_hotkey_or_a_list() {
    let config = file()
        .parse("[shortcuts]\ncapture = 'cmd+shift+4'")
        .unwrap();
    assert_eq!(config.capture, vec!["cmd+shift+4".parse().unwrap()]);
    let config = file()
        .parse("[shortcuts]\ncapture = ['cmd+shift+4', 'ctrl+alt+x']")
        .unwrap();
    assert_eq!(
        config.capture,
        vec![
            "cmd+shift+4".parse().unwrap(),
            "ctrl+alt+x".parse().unwrap()
        ],
    );
}

#[test]
fn invalid_settings_name_the_file_line_and_problem() {
    for (text, line, parts) in [
        ("[shortcuts]\ncaputre = 'x'", 2, &["caputre"][..]),
        ("[shortcuts.editor]\narrow = 'v'", 2, &["arrow", "select"]),
        ("[shortcuts.editor]\narrow = 'c'", 2, &["arrow", "crop"]),
        (
            "[shortcuts.editor]\nsize_small = 'e'",
            2,
            &["size_small", "eyedropper"],
        ),
        (
            "[shortcuts.editor]\narrow = '2'",
            2,
            &["arrow", "size_medium"],
        ),
        (
            "[shortcuts.editor]\nlayers = 'l'",
            2,
            &["unknown field", "layers"],
        ),
        (
            "[shortcuts.editor]\narrow = 'cmd+a'",
            2,
            &["arrow", "cmd+a"],
        ),
        (
            "[shortcuts.editor]\narrow = 'Escape'",
            2,
            &["Escape", "built-in"],
        ),
        (
            "[shortcuts.editor]\ncopy_drag = 'shift'",
            2,
            &["copy_drag", "shift", "\"option\""],
        ),
        (
            "[shortcuts]\ncapture = [\n  'no-such-key',\n]",
            3,
            &["no-such-key"],
        ),
    ] {
        let error = file().parse(text).unwrap_err();
        assert!(
            error.starts_with(&format!("{}:{line}: ", file().path().display())),
            "{error}"
        );
        assert_eq!(error.lines().count(), 1);
        for part in parts {
            assert!(error.contains(part), "{error}");
        }
    }
}

#[test]
fn save_directory_expands_home_and_resolves_relative_to_home() {
    for (directory, expected) in [
        ("~/shots", "/home/test-user/shots"),
        ("shots", "/home/test-user/shots"),
        ("/tmp/shots", "/tmp/shots"),
    ] {
        let config = file()
            .parse(&format!("[save]\nauto = true\ndirectory = '{directory}'"))
            .unwrap();
        assert!(config.editor.save.auto);
        assert_eq!(config.editor.save.directory, Path::new(expected));
    }
}

#[test]
fn explicit_output_directory_overrides_configuration_without_disabling_auto_save() {
    let mut config = file()
        .parse("[save]\nauto = true\ndirectory = 'shots'")
        .unwrap();
    let out = PathBuf::from("explicit");
    config.editor.override_output(Some(&out));
    assert_eq!(config.editor.save.directory, out);
    assert!(config.editor.save.auto);
}

#[test]
fn the_template_parses_to_the_defaults_with_or_without_comments() {
    let file = file();
    let defaults = file.parse("").unwrap();
    let template = template::template();
    assert_eq!(file.parse(&template).unwrap(), defaults);

    let uncommented: String = template
        .lines()
        .flat_map(|line| {
            let setting = line.strip_prefix("# ").filter(|line| line.contains(" = "));
            [setting.unwrap_or(line), "\n"]
        })
        .collect();
    let values = toml::from_str::<toml::Table>(&uncommented).unwrap();
    assert_eq!(values["shortcuts"].as_table().unwrap().len(), 3);
    let editor = values["shortcuts"]["editor"].as_table().unwrap();
    for key in [
        "crop",
        "eyedropper",
        "size_small",
        "size_medium",
        "size_large",
    ] {
        assert!(editor.contains_key(key), "missing {key} in the template");
    }
    assert_eq!(values["capture"].as_table().unwrap().len(), 1);
    assert_eq!(values["save"].as_table().unwrap().len(), 2);
    assert_eq!(file.parse(&uncommented).unwrap(), defaults);
}
