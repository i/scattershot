use egui::{CursorIcon, Key};

use crate::config::EditorKeys;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Select,
    Text,
    Arrow,
    Outline,
    Filled,
    Draw,
    Layers,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Select,
        Tool::Text,
        Tool::Arrow,
        Tool::Outline,
        Tool::Filled,
        Tool::Draw,
        Tool::Layers,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Text => "Text",
            Tool::Arrow => "Arrow",
            Tool::Outline => "Outline shape",
            Tool::Filled => "Filled shape",
            Tool::Draw => "Draw",
            Tool::Layers => "Layers",
        }
    }

    pub fn shortcut(self, keys: EditorKeys) -> Key {
        match self {
            Tool::Select => keys.select,
            Tool::Text => keys.text,
            Tool::Arrow => keys.arrow,
            Tool::Outline => keys.rectangle,
            Tool::Filled => keys.filled,
            Tool::Draw => keys.draw,
            Tool::Layers => keys.layers,
        }
    }

    pub fn cursor(self) -> CursorIcon {
        match self {
            Tool::Select | Tool::Layers => CursorIcon::Default,
            Tool::Text => CursorIcon::Text,
            Tool::Arrow | Tool::Outline | Tool::Filled | Tool::Draw => CursorIcon::Crosshair,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ShapeKind {
    #[default]
    Rect,
    Ellipse,
}
