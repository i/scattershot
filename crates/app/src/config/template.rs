use std::fs::{self, OpenOptions};
use std::io::{self, Write};

use super::{
    ConfigFile, DEFAULT_AUTO_SAVE, DEFAULT_CAPTURE_SOUND, DEFAULT_HOTKEY, DEFAULT_SAVE_DIRECTORY,
    DEFAULT_TAKEOVER, EditorKeys,
};

pub(super) fn template() -> String {
    let keys = EditorKeys::default();
    let key = |key: egui::Key| key.name().to_ascii_lowercase();
    format!(
        r#"# Uncomment a setting to change it. Commented settings follow Scattershot's defaults.

[shortcuts]
# Start a capture with one shortcut or a list of shortcuts.
# capture = "{DEFAULT_HOTKEY}"

# Temporarily replace conflicting macOS screenshot shortcuts while the daemon runs.
# take_over_macos_shortcuts = {DEFAULT_TAKEOVER}

[shortcuts.editor]
# Pick and move annotations and detected layers, or box-select layers.
# select = "{select}"

# Add a text note.
# text = "{text}"

# Draw an arrow.
# arrow = "{arrow}"

# Draw an outline shape.
# rectangle = "{rectangle}"

# Draw a filled shape.
# filled = "{filled}"

# Draw a freehand stroke.
# draw = "{draw}"

# Crop the screenshot.
# crop = "{crop}"

# Toggle snapping and alignment guides.
# guides = "{guides}"

# Sample an onscreen color (macOS).
# eyedropper = "{eyedropper}"

# Choose the small, medium, or large brush size.
# size_small = "{size_small}"
# size_medium = "{size_medium}"
# size_large = "{size_large}"

# Hold while dragging to drag a copy: "cmd" or "option".
# copy_drag = "{copy_drag}"

[capture]
# Play the macOS screenshot sound when a capture is kept.
# sound = {DEFAULT_CAPTURE_SOUND}

[save]
# Save to disk on Copy, too. The Save command always writes files.
# auto = {DEFAULT_AUTO_SAVE}

# Save files here. Relative paths start in your home folder.
# directory = "{DEFAULT_SAVE_DIRECTORY}"
"#,
        select = key(keys.select),
        text = key(keys.text),
        arrow = key(keys.arrow),
        rectangle = key(keys.rectangle),
        filled = key(keys.filled),
        draw = key(keys.draw),
        crop = key(keys.crop),
        guides = key(keys.guides),
        eyedropper = key(keys.eyedropper),
        size_small = key(keys.brush_sizes[0]),
        size_medium = key(keys.brush_sizes[1]),
        size_large = key(keys.brush_sizes[2]),
        copy_drag = keys.copy_drag.name(),
    )
}

impl ConfigFile {
    pub(crate) fn ensure_exists(&self) -> Result<(), String> {
        self.create_template()
            .map_err(|error| self.error(1, format_args!("cannot create config: {error}")))
    }

    fn create_template(&self) -> io::Result<()> {
        if let Some(parent) = self.path().parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(self.path())
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
            Err(error) => return Err(error),
        };
        file.write_all(template().as_bytes())
    }
}
