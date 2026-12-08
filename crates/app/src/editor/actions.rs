use std::borrow::Cow;
use std::io::Write as _;

use scattershot_core::{Color, Style};

use super::Editor;
use crate::export;

impl Editor {
    /// Commands settle each pending history record exactly once, before any
    /// command can remove the mark an entry is editing.
    fn finish_pending(&mut self) {
        self.finish_drag();
        self.finish_text_entry();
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
        let Some(id) = self.selection else {
            return;
        };
        self.history.record(&self.document);
        let annotation = self.document.get_mut(id).expect("the selection exists");
        change(&mut annotation.style);
        self.history.settle(&self.document);
    }

    pub(super) fn delete_selection(&mut self) {
        self.finish_pending();
        if let Some(id) = self.selection.take() {
            self.history.record(&self.document);
            self.document.remove(id);
            self.history.settle(&self.document);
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
        if self
            .selection
            .is_some_and(|id| self.document.get(id).is_none())
        {
            self.selection = None;
        }
    }

    pub(super) fn copy_image(&mut self) {
        self.finish_pending();
        let image = arboard::ImageData {
            width: self.screenshot.width as usize,
            height: self.screenshot.height as usize,
            bytes: Cow::Owned(export::annotated_rgba(&self.screenshot, &self.document)),
        };
        self.status = match self
            .clipboard()
            .and_then(|clipboard| clipboard.set_image(image))
        {
            Ok(()) => "Copied the annotated image.".to_owned(),
            Err(error) => format!("Could not copy the image: {error}"),
        };
    }

    pub(super) fn export(&mut self) {
        self.finish_pending();
        let export = match export::export(&self.screenshot, &self.document, &self.export_root) {
            Ok(export) => export,
            Err(error) => {
                self.status = format!("Export failed: {error}");
                return;
            }
        };

        // The launcher can read the prompt from stdout without opening the files.
        let stdout_result = writeln!(std::io::stdout().lock(), "{}", export.prompt);
        let directory = export.directory.display();
        let clipboard_result = self
            .clipboard()
            .and_then(|clipboard| clipboard.set_text(export.prompt));
        self.status = match (stdout_result, clipboard_result) {
            (Ok(()), Ok(())) => format!("Exported to {directory}. The prompt is on the clipboard."),
            (Err(error), Ok(())) => format!(
                "Exported to {directory} and copied the prompt, but could not write it to stdout: {error}"
            ),
            (Ok(()), Err(error)) => {
                format!("Exported to {directory}, but could not copy the prompt: {error}")
            }
            (Err(stdout_error), Err(clipboard_error)) => format!(
                "Exported to {directory}, but could not write the prompt to stdout ({stdout_error}) or copy it ({clipboard_error})."
            ),
        };
    }

    fn clipboard(&mut self) -> Result<&mut arboard::Clipboard, arboard::Error> {
        if self.clipboard.is_none() {
            self.clipboard = Some(arboard::Clipboard::new()?);
        }
        Ok(self.clipboard.as_mut().expect("set above"))
    }
}
