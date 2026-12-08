use scattershot_core::{Annotation, Document};

/// Undo and redo as whole snapshots of the annotations. A document holds a
/// handful of small marks, so a snapshot is cheaper than describing each edit.
///
/// Every `record` is paired with one `settle` once the change it guards is
/// finished, which is when it is known whether anything changed.
#[derive(Default)]
pub(super) struct History {
    undo: Vec<Vec<Annotation>>,
    redo: Vec<Vec<Annotation>>,
}

impl History {
    /// Snapshots the document before a change.
    pub fn record(&mut self, document: &Document) {
        self.undo.push(document.annotations().to_vec());
    }

    /// Ends the change opened by the last `record`. One that left the
    /// document as it was is dropped, so neither undo nor redo steps through
    /// a no-op, and redo survives a click that changed nothing.
    pub fn settle(&mut self, document: &Document) {
        if self
            .undo
            .last()
            .is_some_and(|before| before == document.annotations())
        {
            self.undo.pop();
        } else {
            self.redo.clear();
        }
    }

    /// Ends an interrupted drag without replacing any existing redo steps.
    pub fn cancel(&mut self, document: &mut Document) {
        let before = self.undo.pop().expect("the drag has a history record");
        document.replace_annotations(before);
    }

    pub fn undo(&mut self, document: &mut Document) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(document.annotations().to_vec());
            document.replace_annotations(previous);
        }
    }

    pub fn redo(&mut self, document: &mut Document) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(document.annotations().to_vec());
            document.replace_annotations(next);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
