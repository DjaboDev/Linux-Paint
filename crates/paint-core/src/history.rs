use crate::image_buf::ImageBuffer;
use crate::layers::Layer;
use crate::selection::Rect;

pub const DEFAULT_HISTORY_BUDGET: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum HistoryEntry {
    /// Compact dirty-rect patch on a single layer (fast & memory-efficient for strokes/shapes/text).
    LayerPatch {
        layer_idx: usize,
        rect: Rect,
        before: ImageBuffer,
    },
    /// Full single-layer snapshot (used for flood fill or selection lift on one layer).
    LayerFull {
        layer_idx: usize,
        before: ImageBuffer,
    },
    /// Full document layer-stack snapshot (used for layer add/delete/reorder/merge/flatten & canvas transforms).
    DocumentSnapshot {
        layers: Vec<Layer>,
        active_layer: usize,
    },
}

impl HistoryEntry {
    pub fn byte_len(&self) -> usize {
        match self {
            Self::LayerPatch { before, .. } | Self::LayerFull { before, .. } => before.byte_len(),
            Self::DocumentSnapshot { layers, .. } => layers.iter().map(Layer::byte_len).sum(),
        }
    }
}

/// Memory-bounded Undo/Redo stack supporting compact single-layer patches and multi-layer snapshots.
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

    pub fn push_layer_patch(&mut self, layer_idx: usize, rect: Rect, before: ImageBuffer) {
        self.push_entry(HistoryEntry::LayerPatch {
            layer_idx,
            rect,
            before,
        });
    }

    pub fn push_layer_full(&mut self, layer_idx: usize, before: ImageBuffer) {
        self.push_entry(HistoryEntry::LayerFull { layer_idx, before });
    }

    pub fn push_document(&mut self, layers: Vec<Layer>, active_layer: usize) {
        self.push_entry(HistoryEntry::DocumentSnapshot {
            layers,
            active_layer,
        });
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

    pub fn undo(&mut self, layers: &mut Vec<Layer>, active_layer: &mut usize) -> bool {
        let Some(entry) = self.undo_stack.pop() else {
            return false;
        };
        self.total_undo_bytes = self.total_undo_bytes.saturating_sub(entry.byte_len());
        let redo_entry = apply_entry(entry, layers, active_layer);
        self.redo_stack.push(redo_entry);
        true
    }

    pub fn redo(&mut self, layers: &mut Vec<Layer>, active_layer: &mut usize) -> bool {
        let Some(entry) = self.redo_stack.pop() else {
            return false;
        };
        let undo_entry = apply_entry(entry, layers, active_layer);
        self.total_undo_bytes += undo_entry.byte_len();
        self.undo_stack.push(undo_entry);
        true
    }
}

fn apply_entry(
    entry: HistoryEntry,
    layers: &mut Vec<Layer>,
    active_layer: &mut usize,
) -> HistoryEntry {
    match entry {
        HistoryEntry::DocumentSnapshot {
            layers: prev_layers,
            active_layer: prev_active,
        } => {
            let old_layers = std::mem::replace(layers, prev_layers);
            let old_active = std::mem::replace(active_layer, prev_active);
            if *active_layer >= layers.len() {
                *active_layer = layers.len().saturating_sub(1);
            }
            HistoryEntry::DocumentSnapshot {
                layers: old_layers,
                active_layer: old_active,
            }
        }
        HistoryEntry::LayerFull { layer_idx, before } => {
            if let Some(layer) = layers.get_mut(layer_idx) {
                let prev = std::mem::replace(&mut layer.image, before);
                *active_layer = layer_idx;
                HistoryEntry::LayerFull {
                    layer_idx,
                    before: prev,
                }
            } else {
                HistoryEntry::DocumentSnapshot {
                    layers: layers.clone(),
                    active_layer: *active_layer,
                }
            }
        }
        HistoryEntry::LayerPatch {
            layer_idx,
            rect,
            before,
        } => {
            if let Some(layer) = layers.get_mut(layer_idx) {
                *active_layer = layer_idx;
                if let Ok(after_patch) = layer.image.crop(rect) {
                    layer.image.copy_from(&before, rect.x, rect.y);
                    HistoryEntry::LayerPatch {
                        layer_idx,
                        rect,
                        before: after_patch,
                    }
                } else {
                    let prev = std::mem::replace(&mut layer.image, before);
                    HistoryEntry::LayerFull {
                        layer_idx,
                        before: prev,
                    }
                }
            } else {
                HistoryEntry::DocumentSnapshot {
                    layers: layers.clone(),
                    active_layer: *active_layer,
                }
            }
        }
    }
}
