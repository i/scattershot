use egui::{CursorIcon, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Select,
    Note,
    Arrow,
    Box,
    Text,
    Layers,
}

impl Tool {
    pub const ALL: [Tool; 6] = [
        Tool::Select,
        Tool::Note,
        Tool::Arrow,
        Tool::Box,
        Tool::Text,
        Tool::Layers,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Note => "Note",
            Tool::Arrow => "Arrow",
            Tool::Box => "Box",
            Tool::Text => "Text",
            Tool::Layers => "Layers",
        }
    }

    pub fn key(self) -> Key {
        match self {
            Tool::Select => Key::V,
            Tool::Note => Key::N,
            Tool::Arrow => Key::A,
            Tool::Box => Key::R,
            Tool::Text => Key::T,
            Tool::Layers => Key::L,
        }
    }

    pub fn cursor(self) -> CursorIcon {
        match self {
            Tool::Select | Tool::Layers => CursorIcon::Default,
            Tool::Text => CursorIcon::Text,
            Tool::Note | Tool::Arrow | Tool::Box => CursorIcon::Crosshair,
        }
    }
}
