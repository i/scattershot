use std::fs;
use std::path::{Path, PathBuf};

use egui::{Event, Key, Modifiers, ViewportCommand, ViewportId, ViewportInfo};

use super::{EditorSettings, click, harness_with_settings, type_text};

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("scattershot-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn output(&self) -> PathBuf {
        self.0.join("output")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn command_w_closes_only_the_editor_without_saving_or_copying() {
    let fixture = Fixture::new("close-without-saving");
    let output = fixture.output();
    let mut settings = EditorSettings::for_test(output.clone());
    settings.save.auto = true;
    let mut harness = harness_with_settings(Vec::new(), None, settings);
    harness.state_mut().copied_prompt = Some(String::new());
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 100.0, 80.0);
    type_text(&mut harness, "Discard this note");
    assert!(harness.state().text_entry.is_some());

    let ctx = harness.ctx.clone();
    let child = ViewportId::from_hash_of("captured editor");
    for id in [ViewportId::ROOT, child] {
        let mut input = harness.input().clone();
        input.viewport_id = id;
        if id == child {
            input.viewports.insert(
                child,
                ViewportInfo {
                    parent: Some(ViewportId::ROOT),
                    ..Default::default()
                },
            );
        }
        input.events.push(Event::Key {
            key: Key::W,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
        let frame = ctx.run_ui(input, |ui| harness.state_mut().ui(ui));
        let mut closed = frame
            .viewport_output
            .iter()
            .filter(|(_, viewport)| viewport.commands.contains(&ViewportCommand::Close))
            .map(|(id, _)| *id);
        assert_eq!(closed.next(), Some(id));
        assert_eq!(closed.next(), None);
    }
    assert!(!output.exists());
    assert_eq!(harness.state().copied_prompt.as_deref(), Some(""));
}

#[test]
fn copying_with_auto_save_writes_one_png_and_includes_its_path_in_the_prompt() {
    let fixture = Fixture::new("auto-save");
    let output = fixture.output();
    let mut settings = EditorSettings::for_test(output.clone());
    settings.save.auto = true;
    let mut harness = harness_with_settings(Vec::new(), None, settings);
    harness.state_mut().copied_prompt = Some(String::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();

    let entries: Vec<_> = fs::read_dir(&output)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    let [image] = entries.as_slice() else {
        panic!("expected one PNG directly in {output:?}, got {entries:?}");
    };
    assert_eq!(image.extension().unwrap(), "png");
    assert!(image.is_file());
    let prompt = harness.state().copied_prompt.as_deref().unwrap();
    let canonical = image.canonicalize().unwrap();
    assert!(prompt.contains(canonical.to_str().unwrap()));
    assert!(harness.state().status.contains(canonical.to_str().unwrap()));
}

#[test]
fn copying_is_ephemeral_by_default() {
    let fixture = Fixture::new("ephemeral-copy");
    let mut harness =
        harness_with_settings(Vec::new(), None, EditorSettings::for_test(fixture.output()));
    harness.state_mut().copied_prompt = Some(String::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert!(!fixture.output().exists());
    assert!(
        harness
            .state()
            .copied_prompt
            .as_ref()
            .is_some_and(|prompt| !prompt.is_empty())
    );
}

#[test]
fn command_shift_enter_copies_the_current_note_as_text_without_saving_an_image() {
    let fixture = Fixture::new("copy-prompt");
    let mut settings = EditorSettings::for_test(fixture.output());
    settings.save.auto = true;
    let mut harness = harness_with_settings(Vec::new(), None, settings);
    harness.state_mut().copied_prompt = Some(String::new());
    harness.key_press(Key::T);
    harness.run();
    click(&mut harness, 100.0, 80.0);
    type_text(&mut harness, "Move the button left");

    harness.event(Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND.plus(Modifiers::SHIFT),
    });
    harness.step();

    let commands = &harness.output().platform_output.commands;
    assert!(commands.iter().any(|command| {
        matches!(command, egui::OutputCommand::CopyText(text) if text.contains("Move the button left"))
    }));
    assert_eq!(harness.state().copied_prompt.as_deref(), Some(""));
    assert!(!fixture.output().exists());
}

#[test]
fn a_failed_auto_save_preserves_the_clipboard_copy_and_reports_the_error() {
    let fixture = Fixture::new("failed-auto-save");
    let output = fixture.output();
    fs::write(&output, "a file, not a directory").unwrap();
    let mut settings = EditorSettings::for_test(Path::new(&output).join("shots"));
    settings.save.auto = true;
    let mut harness = harness_with_settings(Vec::new(), None, settings);
    harness.state_mut().copied_prompt = Some(String::new());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run();
    assert!(harness.state().status.starts_with("Save failed: "));
    assert!(
        harness
            .state()
            .copied_prompt
            .as_ref()
            .is_some_and(|prompt| !prompt.is_empty())
    );
}
