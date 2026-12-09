//! Pieces of the screenshot itself (a button, a label, a card) that the user
//! moves, resizes, retypes or removes to show the result they want.

use crate::Rect;

/// A layer's index in `Document::layers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub enum LayerKind {
    /// A box-like area: a button, an icon, a card, a panel.
    Region,
    /// One line of recognized text. `words` has one entry per
    /// whitespace-separated word of `text`, in order, or is empty when the
    /// recognizer gave no word positions.
    Text { text: String, words: Vec<WordSpan> },
}

/// The columns of the screenshot one recognized word covers, in image pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordSpan {
    pub left: f32,
    pub right: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: LayerId,
    /// Where the layer is in the original screenshot, on whole pixels.
    pub source: Rect,
    pub kind: LayerKind,
    /// The smallest layer that contains this one.
    pub parent: Option<LayerId>,
}

/// How the user changed a layer. A layer without an edit is unchanged.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerEdit {
    /// Where the layer's pixels go in the after image, on whole pixels. Equal
    /// to the layer's source when only its text changed.
    pub target: Rect,
    /// Replacement text, for a text layer.
    pub text: Option<String>,
    pub removed: bool,
}

impl LayerEdit {
    /// The edit that leaves `layer` as it was.
    pub fn unchanged(layer: &Layer) -> Self {
        Self {
            target: layer.source,
            text: None,
            removed: false,
        }
    }

    pub fn changes(&self, layer: &Layer) -> bool {
        self.removed || self.target != layer.source || self.retypes(layer)
    }

    /// Whether the edit replaces `layer`'s text with different text.
    pub fn retypes(&self, layer: &Layer) -> bool {
        match (&self.text, &layer.kind) {
            (Some(text), LayerKind::Text { text: original, .. }) => text != original,
            (Some(_), LayerKind::Region) => true,
            (None, _) => false,
        }
    }
}

/// The letter naming the `index`th change, in the prompt and on both halves
/// of the before/after image: A to Z, then AA, AB and so on.
pub fn change_label(index: usize) -> String {
    let mut label = Vec::new();
    let mut remaining = index + 1;
    while remaining > 0 {
        remaining -= 1;
        label.push(b'A' + (remaining % 26) as u8);
        remaining /= 26;
    }
    label.reverse();
    String::from_utf8(label).expect("labels are ASCII letters")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_labels_continue_past_z_like_spreadsheet_columns() {
        let labels: Vec<_> = [0, 1, 25, 26, 27, 701, 702].map(change_label).into();

        assert_eq!(labels, ["A", "B", "Z", "AA", "AB", "ZZ", "AAA"]);
    }
}
