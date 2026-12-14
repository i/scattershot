use wl_clipboard_rs::copy::{
    self, MimeSource, MimeType, Options, PreparedCopy, ServeRequests, Source,
};

use super::{ClipboardError, Payload};

pub(super) struct Serving(PreparedCopy);

/// Claims the Wayland clipboard with a PNG and plain text flavor in one data source.
pub(super) fn publish(payload: Payload) -> Result<Serving, ClipboardError> {
    let mut options = Options::new();
    options
        .foreground(true)
        .serve_requests(ServeRequests::Unlimited);
    let sources = vec![
        MimeSource {
            source: Source::Bytes(payload.png.into_boxed_slice()),
            mime_type: MimeType::Specific("image/png".into()),
        },
        MimeSource {
            source: Source::Bytes(payload.text.into_bytes().into_boxed_slice()),
            mime_type: MimeType::Text,
        },
    ];
    options
        .prepare_copy_multi(sources)
        .map(Serving)
        .map_err(|error: copy::Error| ClipboardError(format!("Wayland clipboard: {error}")))
}

impl Serving {
    /// Blocks until another client replaces the selection.
    pub(super) fn run(self) -> Result<(), ClipboardError> {
        self.0
            .serve()
            .map_err(|error| ClipboardError(format!("Wayland clipboard: {error}")))
    }
}
