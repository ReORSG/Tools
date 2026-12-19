use super::Document;
use std::collections::VecDeque;
use tools_platform::write;

#[derive(Default)]
pub(super) struct History {
    undo: VecDeque<String>,
    undo_bytes: usize,
    redo: Vec<String>,
}

impl History {
    fn push_undo(&mut self, text: String) {
        // Retained bytes = sum of UTF-8 lengths in the undo queue.
        self.undo_bytes += text.len();
        self.undo.push_back(text);
    }

    fn remember(&mut self, previous: String, limit: usize) {
        self.redo.clear();
        self.push_undo(previous);
        while self.undo_bytes > limit {
            let Some(oldest) = self.undo.pop_front() else {
                break;
            };
            self.undo_bytes -= oldest.len();
        }
    }

    fn undo(&mut self, text: &mut String) {
        if let Some(previous) = self.undo.pop_back() {
            self.undo_bytes -= previous.len();
            self.redo.push(std::mem::replace(text, previous));
        }
    }

    fn redo(&mut self, text: &mut String) {
        if let Some(next) = self.redo.pop() {
            // Only a new edit evicts history. Redo must retrace the recorded edits.
            self.push_undo(std::mem::replace(text, next));
        }
    }
}

impl Document {
    pub fn remember(&mut self, previous: String) {
        if previous != self.text {
            self.history.remember(previous, write::MAX_WRITE);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    pub fn undo(&mut self) {
        self.history.undo(&mut self.text);
    }

    pub fn redo(&mut self) {
        self.history.redo(&mut self.text);
    }
}

#[cfg(test)]
mod tests {
    use super::History;

    #[test]
    fn history_evicts_oldest_by_bytes_and_branches_after_undo() {
        let mut history = History::default();
        let mut text = "latest".to_owned();
        for previous in ["oldest", "\u{3042}", "b"] {
            history.remember(previous.into(), 4);
        }
        assert_eq!(history.undo_bytes, 4);
        history.undo(&mut text);
        assert_eq!(text, "b");
        assert_eq!(history.undo_bytes, 3);
        history.undo(&mut text);
        assert_eq!(text, "\u{3042}");
        assert_eq!(history.undo_bytes, 0);
        history.redo(&mut text);
        assert_eq!(text, "b");
        assert_eq!(history.undo_bytes, 3);
        history.remember(text, 4);
        assert!(history.redo.is_empty());
        assert_eq!(history.undo_bytes, 4);
        history.remember("oversized".into(), 4);
        assert!(history.undo.is_empty());
        assert_eq!(history.undo_bytes, 0);
    }
}
