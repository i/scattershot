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
    Crop,
}

impl Tool {
    pub const ALL: [Tool; 7] = [
        Tool::Select,
        Tool::Text,
        Tool::Arrow,
        Tool::Outline,
        Tool::Filled,
        Tool::Draw,
        Tool::Crop,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Text => "Text",
            Tool::Arrow => "Arrow",
            Tool::Outline => "Outline shape",
            Tool::Filled => "Filled shape",
            Tool::Draw => "Draw",
            Tool::Crop => "Crop",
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
            Tool::Crop => keys.crop,
        }
    }

    pub fn cursor(self) -> CursorIcon {
        match self {
            Tool::Select => CursorIcon::Default,
            Tool::Text => CursorIcon::Text,
            Tool::Arrow | Tool::Outline | Tool::Filled | Tool::Draw | Tool::Crop => {
                CursorIcon::Crosshair
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ShapeKind {
    #[default]
    Rect,
    Ellipse,
}

#[derive(Clone, Copy)]
pub(super) struct BrushSize {
    pub label: &'static str,
    pub indicator_radius: f32,
    width_factor: f32,
}

impl BrushSize {
    pub const ALL: [Self; 3] = [
        Self {
            label: "S",
            indicator_radius: 2.0,
            width_factor: 0.6,
        },
        Self {
            label: "M",
            indicator_radius: 3.0,
            width_factor: 1.0,
        },
        Self {
            label: "L",
            indicator_radius: 4.0,
            width_factor: 1.6,
        },
    ];

    pub fn width(self, default_size: f32) -> f32 {
        (default_size * self.width_factor).round().max(1.0)
    }
}
