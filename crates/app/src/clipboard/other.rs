use std::borrow::Cow;

use scattershot_render::Pixmap;

use super::ClipboardError;

// X11 serves pastes from this handle, so keep it alive after copying.
pub struct SystemClipboard(arboard::Clipboard);

impl SystemClipboard {
    pub fn new() -> Result<Self, ClipboardError> {
        arboard::Clipboard::new()
            .map(Self)
            .map_err(|error| ClipboardError(error.to_string()))
    }

    pub fn copy(&mut self, annotated: &Pixmap, _prompt: &str) -> Result<(), ClipboardError> {
        let rgba = annotated
            .pixels()
            .iter()
            .flat_map(|pixel| {
                let color = pixel.demultiply();
                [color.red(), color.green(), color.blue(), color.alpha()]
            })
            .collect();
        self.0
            .set_image(arboard::ImageData {
                width: annotated.width() as usize,
                height: annotated.height() as usize,
                bytes: Cow::Owned(rgba),
            })
            .map_err(|error| ClipboardError(error.to_string()))
    }
}
