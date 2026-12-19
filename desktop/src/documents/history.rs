use super::Document;
use tools_platform::write;

impl Document {
    pub fn remember(&mut self, previous: String) {
        if previous != self.text {
            self.redo.clear();
            self.undo.push(previous);
            // Retain history within the same byte budget as one authored document.
            while self.undo.iter().map(String::len).sum::<usize>() > write::MAX_WRITE {
                self.undo.remove(0);
            }
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.text, previous));
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.text, next));
        }
    }
}
