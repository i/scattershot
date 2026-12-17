use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use egui::Key;
use global_hotkey::hotkey::HotKey;
use serde::Deserialize;
use serde::de::{Deserializer, SeqAccess, Visitor};
use toml::Spanned;

use super::{Config, ConfigFile, CopyModifier, EditorKeys};
use crate::editor::is_reserved_shortcut;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawConfig {
    shortcuts: RawShortcuts,
    capture: RawCapture,
    save: RawSave,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawShortcuts {
    capture: Option<Spanned<Capture>>,
    take_over_macos_shortcuts: Option<bool>,
    editor: RawEditor,
}

enum Capture {
    Single(String),
    Multiple(Vec<Spanned<String>>),
}

impl<'de> Deserialize<'de> for Capture {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(CaptureVisitor)
    }
}

struct CaptureVisitor;

impl<'de> Visitor<'de> for CaptureVisitor {
    type Value = Capture;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a capture shortcut string or a list of shortcut strings")
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Capture, E> {
        Ok(Capture::Single(value.into()))
    }

    // Keep TOML's span on each item; an untagged enum loses the item spans.
    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Capture, A::Error> {
        let mut inputs = Vec::new();
        while let Some(input) = sequence.next_element()? {
            inputs.push(input);
        }
        Ok(Capture::Multiple(inputs))
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawEditor {
    select: Option<Spanned<String>>,
    text: Option<Spanned<String>>,
    arrow: Option<Spanned<String>>,
    rectangle: Option<Spanned<String>>,
    filled: Option<Spanned<String>>,
    draw: Option<Spanned<String>>,
    crop: Option<Spanned<String>>,
    guides: Option<Spanned<String>>,
    eyedropper: Option<Spanned<String>>,
    size_small: Option<Spanned<String>>,
    size_medium: Option<Spanned<String>>,
    size_large: Option<Spanned<String>>,
    copy_drag: Option<Spanned<String>>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawCapture {
    sound: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawSave {
    auto: Option<bool>,
    directory: Option<Spanned<PathBuf>>,
}

impl ConfigFile {
    pub(super) fn parse(&self, source: &str) -> Result<Config, String> {
        let error = |span: Range<usize>, message: &str| {
            let before = source.as_bytes().get(..span.start).unwrap_or_default();
            let line = before.iter().filter(|&&byte| byte == b'\n').count() + 1;
            self.error(line, message)
        };
        let raw: RawConfig = toml::from_str(source)
            .map_err(|problem| error(problem.span().unwrap_or_default(), problem.message()))?;
        let mut config = self.defaults();
        let shortcuts = raw.shortcuts;
        if let Some(capture) = shortcuts.capture {
            let span = capture.span();
            let parse = |input: &str, span| {
                input.parse::<HotKey>().map_err(|problem| {
                    error(
                        span,
                        &format!("invalid capture shortcut {input:?}: {problem}"),
                    )
                })
            };
            config.capture = match capture.into_inner() {
                Capture::Single(input) => vec![parse(&input, span)?],
                Capture::Multiple(inputs) => inputs
                    .iter()
                    .map(|input| parse(input.get_ref(), input.span()))
                    .collect::<Result<_, _>>()?,
            };
        }
        if let Some(take_over) = shortcuts.take_over_macos_shortcuts {
            config.take_over_macos_shortcuts = take_over;
        }
        shortcuts.editor.apply(&mut config.editor.keys, &error)?;
        if let Some(sound) = raw.capture.sound {
            config.editor.capture_sound = sound;
        }
        if let Some(auto) = raw.save.auto {
            config.editor.save.auto = auto;
        }
        if let Some(directory) = raw.save.directory {
            let path = directory.get_ref();
            if path.as_os_str().is_empty() {
                return Err(error(directory.span(), "save.directory cannot be empty"));
            }
            config.editor.save.directory = self.save_directory(path);
        }
        Ok(config)
    }

    pub(super) fn save_directory(&self, path: &Path) -> PathBuf {
        if let Ok(relative) = path.strip_prefix("~") {
            self.home.join(relative)
        } else if path.is_absolute() {
            path.to_owned()
        } else {
            self.home.join(path)
        }
    }
}

impl RawEditor {
    fn apply(
        self,
        keys: &mut EditorKeys,
        error: &impl Fn(Range<usize>, &str) -> String,
    ) -> Result<(), String> {
        if let Some(input) = self.copy_drag {
            let name = input.get_ref();
            keys.copy_drag = [CopyModifier::Command, CopyModifier::Option]
                .into_iter()
                .find(|modifier| modifier.name() == name)
                .ok_or_else(|| {
                    error(
                        input.span(),
                        &format!("copy_drag: expected \"cmd\" or \"option\", found {name:?}"),
                    )
                })?;
        }
        let [small, medium, large] = &mut keys.brush_sizes;
        let actions = [
            ("select", self.select, &mut keys.select),
            ("text", self.text, &mut keys.text),
            ("arrow", self.arrow, &mut keys.arrow),
            ("rectangle", self.rectangle, &mut keys.rectangle),
            ("filled", self.filled, &mut keys.filled),
            ("draw", self.draw, &mut keys.draw),
            ("crop", self.crop, &mut keys.crop),
            ("guides", self.guides, &mut keys.guides),
            ("eyedropper", self.eyedropper, &mut keys.eyedropper),
            ("size_small", self.size_small, small),
            ("size_medium", self.size_medium, medium),
            ("size_large", self.size_large, large),
        ];
        let mut seen: [Option<(&str, Key, Range<usize>)>; 12] = Default::default();
        for (index, (action, input, key)) in actions.into_iter().enumerate() {
            let span = if let Some(input) = input {
                let name = input.get_ref();
                *key = Key::from_name(name).ok_or_else(|| {
                    error(
                        input.span(),
                        &format!("{action}: invalid editor key {name:?}"),
                    )
                })?;
                if is_reserved_shortcut(*key) {
                    return Err(error(
                        input.span(),
                        &format!("{action}: {name} is a built-in editor shortcut"),
                    ));
                }
                input.span()
            } else {
                0..0
            };
            for (previous, assigned, previous_span) in seen[..index].iter().flatten() {
                if key == assigned {
                    let span = if span.start >= previous_span.start {
                        span
                    } else {
                        previous_span.clone()
                    };
                    return Err(error(
                        span,
                        &format!(
                            "editor actions {previous} and {action} both use {}",
                            key.name()
                        ),
                    ));
                }
            }
            seen[index] = Some((action, *key, span));
        }
        Ok(())
    }
}
