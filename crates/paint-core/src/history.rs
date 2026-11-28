use crate::image_buf::ImageBuffer;
use crate::selection::Rect;

pub const DEFAULT_HISTORY_BUDGET: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum HistoryEntry {
    /// Compact patch storing only the pixels before a local edit.
    Patch { rect: Rect, before: ImageBuffer },
    /// Full image snapshot used when canvas dimensions change or for whole-image operations.
    Full(ImageBuffer),
}

impl HistoryEntry {
    pub fn byte_len(&self) -> usize {
        match self {
            Self::Patch { before, .. } => before.byte_len(),
            Self::Full(img) => img.byte_len(),
        }
    }
}

/// Memory-bounded Undo/Redo stack supporting both compact dirty-rect patches and full snapshots.
#[derive(Debug, Clone)]
pub struct History {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    budget_bytes: usize,
    total_undo_bytes: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::new(DEFAULT_HISTORY_BUDGET)
    }
}

impl History {
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            budget_bytes,
            total_undo_bytes: 0,
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.total_undo_bytes = 0;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn push_full(&mut self, image: ImageBuffer) {
        self.push_entry(HistoryEntry::Full(image));
    }

    pub fn push_patch(&mut self, rect: Rect, before: ImageBuffer) {
        self.push_entry(HistoryEntry::Patch { rect, before });
    }

    fn push_entry(&mut self, entry: HistoryEntry) {
        self.total_undo_bytes += entry.byte_len();
        self.undo_stack.push(entry);
        while self.undo_stack.len() > 1 && self.total_undo_bytes > self.budget_bytes {
            let removed = self.undo_stack.remove(0);
            self.total_undo_bytes = self.total_undo_bytes.saturating_sub(removed.byte_len());
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, current: &mut ImageBuffer) -> bool {
        let Some(entry) = self.undo_stack.pop() else {
            return false;
        };
        self.total_undo_bytes = self.total_undo_bytes.saturating_sub(entry.byte_len());
        match entry {
            HistoryEntry::Full(prev) => {
                let redo = std::mem::replace(current, prev);
                self.redo_stack.push(HistoryEntry::Full(redo));
            }
            HistoryEntry::Patch { rect, before } => {
                if let Ok(after_patch) = current.crop(rect) {
                    current.copy_from(&before, rect.x, rect.y);
                    self.redo_stack.push(HistoryEntry::Patch {
                        rect,
                        before: after_patch,
                    });
                } else {
                    let redo = std::mem::replace(current, before);
                    self.redo_stack.push(HistoryEntry::Full(redo));
                }
            }
        }
        true
    }

    pub fn redo(&mut self, current: &mut ImageBuffer) -> bool {
        let Some(entry) = self.redo_stack.pop() else {
            return false;
        };
        match entry {
            HistoryEntry::Full(next) => {
                let undo = std::mem::replace(current, next);
                self.total_undo_bytes += undo.byte_len();
                self.undo_stack.push(HistoryEntry::Full(undo));
            }
            HistoryEntry::Patch { rect, before: next } => {
                if let Ok(prev_patch) = current.crop(rect) {
                    current.copy_from(&next, rect.x, rect.y);
                    let undo_entry = HistoryEntry::Patch {
                        rect,
                        before: prev_patch,
                    };
                    self.total_undo_bytes += undo_entry.byte_len();
                    self.undo_stack.push(undo_entry);
                } else {
                    let undo = std::mem::replace(current, next);
                    self.total_undo_bytes += undo.byte_len();
                    self.undo_stack.push(HistoryEntry::Full(undo));
                }
            }
        }
        true
    }
}
