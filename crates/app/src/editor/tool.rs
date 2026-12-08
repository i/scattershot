use egui::{CursorIcon, Key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Select,
    Note,
    Arrow,
    Box,
    Text,
}

impl Tool {
    pub const ALL: [Tool; 5] = [Tool::Select, Tool::Note, Tool::Arrow, Tool::Box, Tool::Text];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Note => "Note",
            Tool::Arrow => "Arrow",
            Tool::Box => "Box",
            Tool::Text => "Text",
        }
    }

    pub fn key(self) -> Key {
        match self {
            Tool::Select => Key::V,
            Tool::Note => Key::N,
            Tool::Arrow => Key::A,
            Tool::Box => Key::R,
            Tool::Text => Key::T,
        }
    }

    pub fn cursor(self) -> CursorIcon {
        match self {
            Tool::Select => CursorIcon::Default,
            Tool::Text => CursorIcon::Text,
            Tool::Note | Tool::Arrow | Tool::Box => CursorIcon::Crosshair,
        }
    }
}
