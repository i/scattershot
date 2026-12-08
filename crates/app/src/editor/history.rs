use scattershot_core::{Document, Snapshot};

/// Undo and redo as whole snapshots of the document's marks and layer edits.
/// A document holds a handful of each, so a snapshot is cheaper than
/// describing each change.
///
/// Every `record` is paired with one `settle` once the change it guards is
/// finished, which is when it is known whether anything changed.
#[derive(Default)]
pub(super) struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

impl History {
    /// Snapshots the document before a change.
    pub fn record(&mut self, document: &Document) {
        self.undo.push(document.snapshot());
    }

    /// Ends the change opened by the last `record`. One that left the
    /// document as it was is dropped, so neither undo nor redo steps through
    /// a no-op, and redo survives a click that changed nothing.
    pub fn settle(&mut self, document: &Document) {
        if self
            .undo
            .last()
            .is_some_and(|before| document.is_at(before))
        {
            self.undo.pop();
        } else {
            self.redo.clear();
        }
    }

    /// Ends an interrupted drag without replacing any existing redo steps.
    pub fn cancel(&mut self, document: &mut Document) {
        let before = self.undo.pop().expect("the drag has a history record");
        document.restore(before);
    }

    pub fn undo(&mut self, document: &mut Document) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(document.snapshot());
            document.restore(previous);
        }
    }

    pub fn redo(&mut self, document: &mut Document) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(document.snapshot());
            document.restore(next);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
