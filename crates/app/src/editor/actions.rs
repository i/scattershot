use std::io::Write as _;
use std::path::Path;

use scattershot_core::{Color, Style};
use scattershot_render::Pixmap;

use super::tool::Tool;
use super::{Detection, Editor, Selection, layers};
use crate::clipboard::{COPIES_PROMPT, ClipboardError, SystemClipboard};
use crate::export;

impl Editor {
    /// Commands settle each pending history record before removing or
    /// changing what that gesture or entry is editing.
    fn finish_pending(&mut self) {
        self.finish_drag();
        self.finish_text_entry();
    }

    pub(super) fn set_tool(&mut self, tool: Tool) {
        if self.tool == tool {
            return;
        }
        self.finish_pending();
        if matches!(self.selection, Some(Selection::Layers(_))) {
            self.selection = None;
            self.clear_layer_selection_notice();
        }
        self.tool = tool;
        if tool == Tool::Select && matches!(self.detection, Detection::Complete { .. }) {
            self.status = self.detection.notice().unwrap_or(self.select_hint()).into();
        } else if self.status == self.select_hint() {
            self.status.clear();
        }
    }

    pub(super) fn toggle_smart_guides(&mut self) {
        self.smart_guides = !self.smart_guides;
        self.status = if self.smart_guides {
            "Smart guides on: layers snap to their neighbours' edges and centers.".into()
        } else {
            "Smart guides off.".into()
        };
    }

    pub(super) fn set_color(&mut self, color: Color) {
        self.restyle_selection(|style| style.color = color);
    }

    pub(super) fn set_size(&mut self, size: f32) {
        self.restyle_selection(|style| style.size = size);
    }

    /// The style to draw with also applies immediately to a selected mark.
    fn restyle_selection(&mut self, change: impl Fn(&mut Style)) {
        self.finish_pending();
        change(&mut self.style);
        let Some(Selection::Mark(id)) = self.selection else {
            return;
        };
        self.history.record(&self.document);
        let annotation = self.document.get_mut(id).expect("the selection exists");
        change(&mut annotation.style);
        self.history.settle(&self.document);
    }

    pub(super) fn delete_selection(&mut self) {
        self.finish_pending();
        match self.selection {
            Some(Selection::Mark(id)) => {
                self.history.record(&self.document);
                self.document.remove(id);
                self.selection = None;
                self.history.settle(&self.document);
            }
            Some(Selection::Layers(_)) => self.remove_layers(),
            None => {}
        }
    }

    pub(super) fn undo(&mut self) {
        // An unfinished drag should never become a redo step.
        if self.cancel_drag() {
            return;
        }
        self.finish_pending();
        self.history.undo(&mut self.document);
        self.drop_stale_selection();
    }

    pub(super) fn redo(&mut self) {
        // Settling an unfinished drag would discard the existing redo steps.
        if self.cancel_drag() {
            return;
        }
        self.finish_pending();
        self.history.redo(&mut self.document);
        self.drop_stale_selection();
    }

    pub(super) fn drop_stale_selection(&mut self) {
        match &mut self.selection {
            Some(Selection::Mark(id)) if self.document.get(*id).is_none() => {
                self.selection = None;
            }
            Some(Selection::Layers(ids)) => {
                ids.retain(|&id| {
                    self.document
                        .layer(id)
                        .is_some_and(|layer| layers::visible_rect(&self.document, layer).is_some())
                });
                if ids.is_empty() {
                    self.selection = None;
                }
            }
            _ => {}
        }
    }

    pub(super) fn copy(&mut self) {
        self.finish_pending();
        let annotated = export::render(&self.screenshot, &self.document);
        if self.save.auto {
            match self.save_output(&annotated) {
                Ok(()) => return,
                Err(error) => {
                    self.copy_ephemeral(&annotated);
                    self.status = format!("Save failed: {error}. {}", self.status);
                    return;
                }
            }
        }
        self.copy_ephemeral(&annotated);
    }

    pub(super) fn save(&mut self) {
        self.finish_pending();
        let annotated = export::render(&self.screenshot, &self.document);
        if let Err(error) = self.save_output(&annotated) {
            self.status = format!("Save failed: {error}");
        }
    }

    fn save_output(&mut self, annotated: &Pixmap) -> std::io::Result<()> {
        let saved = export::save(annotated, &self.document, &self.save.directory)?;
        self.output(annotated, &saved.prompt, Some(&saved.directory));
        Ok(())
    }

    fn copy_ephemeral(&mut self, annotated: &Pixmap) {
        let prompt = export::copy_prompt(&self.document);
        self.output(annotated, &prompt, None);
    }

    fn output(&mut self, annotated: &Pixmap, prompt: &str, directory: Option<&Path>) {
        // Launchers read stdout without needing clipboard access or saved files.
        let stdout_result = writeln!(std::io::stdout().lock(), "{prompt}");
        let clipboard_result = self.copy_to_clipboard(annotated, prompt);
        self.status = match (directory, clipboard_result) {
            (None, Ok(())) if COPIES_PROMPT => "Copied the annotated image and the prompt.".into(),
            (None, Ok(())) => "Copied the annotated image.".into(),
            (None, Err(error)) => format!("Could not copy: {error}."),
            (Some(directory), Ok(())) if COPIES_PROMPT => {
                format!(
                    "Saved to {}, and copied the image and prompt.",
                    directory.display()
                )
            }
            (Some(directory), Ok(())) => {
                format!("Saved to {}, and copied the image.", directory.display())
            }
            (Some(directory), Err(error)) => {
                format!(
                    "Saved to {}, but could not copy: {error}.",
                    directory.display()
                )
            }
        };
        match stdout_result {
            Ok(()) if !COPIES_PROMPT => self
                .status
                .push_str(" The prompt was printed to stdout only."),
            Ok(()) => {}
            Err(error) => self
                .status
                .push_str(&format!(" Could not write the prompt to stdout: {error}.")),
        }
    }

    fn copy_to_clipboard(
        &mut self,
        annotated: &Pixmap,
        prompt: &str,
    ) -> Result<(), ClipboardError> {
        #[cfg(test)]
        if let Some(copied) = &mut self.copied_prompt {
            prompt.clone_into(copied);
            return Ok(());
        }

        let clipboard = match self.clipboard.as_mut() {
            Some(clipboard) => clipboard,
            None => self.clipboard.insert(SystemClipboard::new()?),
        };
        clipboard.copy(annotated, prompt)
    }
}
