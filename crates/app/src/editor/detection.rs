use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use egui::Context;
use scattershot_core::{Document, Layer};

use crate::{ocr, screenshot::Screenshot};

pub(super) enum Detection {
    NotStarted,
    Finding(Receiver<DetectedLayers>),
    Complete { notice: Option<String> },
}

pub(super) struct DetectedLayers {
    pub(super) layers: Vec<Layer>,
    pub(super) notice: Option<String>,
}

impl Detection {
    pub fn poll(
        &mut self,
        ctx: &Context,
        screenshot: &Arc<Screenshot>,
        document: &mut Document,
        layer_hint: Option<&str>,
        layers_key: egui::Key,
    ) -> Option<String> {
        match self {
            Self::NotStarted => Some(self.start(ctx, screenshot)),
            Self::Finding(receiver) => match receiver.try_recv() {
                Ok(result) => {
                    let count = result.layers.len();
                    document.set_layers(result.layers);
                    *self = Self::Complete {
                        notice: result.notice,
                    };
                    Some(self.notice().or(layer_hint).map_or_else(
                        || {
                            format!(
                                "Found {count} layers. Press {} to edit the screenshot.",
                                layers_key.name()
                            )
                        },
                        str::to_owned,
                    ))
                }
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    *self = Self::Complete { notice: None };
                    Some("Layer detection stopped unexpectedly.".into())
                }
            },
            Self::Complete { .. } => None,
        }
    }

    fn start(&mut self, ctx: &Context, screenshot: &Arc<Screenshot>) -> String {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let screenshot = Arc::clone(screenshot);
        let result = thread::Builder::new()
            .name("layer detection".into())
            .spawn(move || {
                let Screenshot {
                    width,
                    height,
                    rgba,
                    ..
                } = &*screenshot;
                let (text, notice) = match ocr::recognize_text(*width, *height, rgba) {
                    Ok(text) if ocr::RECOGNIZES_TEXT => (text, None),
                    Ok(text) => (text, Some("Text layers are macOS-only for now.".into())),
                    Err(error) => (
                        Vec::new(),
                        Some(format!("Text recognition failed: {error}.")),
                    ),
                };
                let layers = scattershot_detect::detect_layers(*width, *height, rgba, &text);
                // A closed editor no longer needs the result or a repaint.
                if sender.send(DetectedLayers { layers, notice }).is_ok() {
                    ctx.request_repaint();
                }
            });
        match result {
            Ok(_) => {
                *self = Self::Finding(receiver);
                "Finding layers...".into()
            }
            Err(error) => {
                *self = Self::Complete { notice: None };
                format!("Could not start layer detection: {error}.")
            }
        }
    }

    pub fn notice(&self) -> Option<&str> {
        match self {
            Self::Complete { notice } => notice.as_deref(),
            _ => None,
        }
    }
}
