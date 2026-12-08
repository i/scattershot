use crate::{Annotation, AnnotationId, Shape, Size, Style};

/// What the user drew over one screenshot. The pixels are not held here: the
/// screenshot is immutable input, and every coordinate is one of its pixels.
#[derive(Clone, Debug)]
pub struct Document {
    width: u32,
    height: u32,
    annotations: Vec<Annotation>,
    next_id: u64,
}

impl Document {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            annotations: Vec::new(),
            next_id: 1,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn size(&self) -> Size {
        Size::new(self.width as f32, self.height as f32)
    }

    /// In drawing order: later annotations are drawn over earlier ones.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    pub fn add(&mut self, style: Style, shape: Shape) -> AnnotationId {
        let id = AnnotationId(self.next_id);
        self.next_id += 1;
        self.annotations.push(Annotation { id, style, shape });
        id
    }

    pub fn get(&self, id: AnnotationId) -> Option<&Annotation> {
        self.annotations
            .iter()
            .find(|annotation| annotation.id == id)
    }

    pub fn get_mut(&mut self, id: AnnotationId) -> Option<&mut Annotation> {
        self.annotations
            .iter_mut()
            .find(|annotation| annotation.id == id)
    }

    pub fn remove(&mut self, id: AnnotationId) {
        self.annotations.retain(|annotation| annotation.id != id);
    }

    /// Swaps in a whole set of annotations, as undo and redo do. The id counter
    /// is kept, so an id handed out after the swap is still new.
    pub fn replace_annotations(&mut self, annotations: Vec<Annotation>) {
        self.annotations = annotations;
    }

    /// Each annotation with its note number. Notes are numbered from 1 in
    /// drawing order, so deleting one renumbers those after it.
    pub fn numbered(&self) -> impl Iterator<Item = (&Annotation, Option<u32>)> {
        let mut notes_seen = 0;
        self.annotations.iter().map(move |annotation| {
            let number = match annotation.shape {
                Shape::Note { .. } => {
                    notes_seen += 1;
                    Some(notes_seen)
                }
                _ => None,
            };
            (annotation, number)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, NoteTarget, Point};

    fn note(document: &mut Document) -> AnnotationId {
        document.add(
            Style {
                color: Color::BLACK,
                size: 2.0,
            },
            Shape::Note {
                target: NoteTarget::Point(Point::new(1.0, 1.0)),
                comment: String::new(),
            },
        )
    }

    #[test]
    fn deleting_a_note_renumbers_the_later_ones() {
        let mut document = Document::new(10, 10);
        let first = note(&mut document);
        let second = note(&mut document);
        document.remove(first);

        let numbers: Vec<_> = document
            .numbered()
            .map(|(annotation, number)| (annotation.id, number))
            .collect();
        assert_eq!(numbers, vec![(second, Some(1))]);
    }

    #[test]
    fn ids_are_not_reused_after_undoing_an_add() {
        let mut document = Document::new(10, 10);
        let before = document.annotations().to_vec();
        let undone = note(&mut document);
        document.replace_annotations(before);

        assert_ne!(note(&mut document), undone);
    }
}
