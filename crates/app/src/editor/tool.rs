use egui::{CursorIcon, Key};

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

    pub fn key(self) -> Key {
        match self {
            Tool::Select => Key::V,
            Tool::Text => Key::T,
            Tool::Arrow => Key::A,
            Tool::Outline => Key::R,
            Tool::Filled => Key::F,
            Tool::Draw => Key::D,
            Tool::Layers => Key::L,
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
