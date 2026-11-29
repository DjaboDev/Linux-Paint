use std::path::{Path, PathBuf};

use crate::brushes::{draw_stroke, SprayRng, StrokeParams};
use crate::color::Rgba;
use crate::flood_fill::{fill_region_with_tolerance, DEFAULT_FILL_TOLERANCE};
use crate::history::History;
use crate::i18n::tr;
use crate::image_buf::{validate_dimensions, ImageBuffer, ImageError};
use crate::layers::{blend_layers, composite_layer_onto, BlendMode, Layer};
use crate::ora::{load_ora, save_ora};
use crate::selection::{Rect, Selection, SelectionMode};
use crate::shapes::{
    apply_shift_constrain, render_bezier_curve_layer, render_polygon_layer, render_shape_layer,
    ShapeParams,
};
use crate::tools::{BrushStyle, EraserShape, FillStyle, OutlineStyle, ShapeKind, Tool};

/// Staged, editable shape before it is rasterized onto the active layer (matches MS Paint workflow).
/// Supports live restyling (color, width, hardness, opacity, outline, fill), 8-handle resize,
/// drag-to-move, 3-step Bezier Curve bending, and multi-click Polygon vertex authoring.
#[derive(Debug, Clone)]
pub struct ActiveShape {
    pub kind: ShapeKind,
    pub start: (i32, i32),
    pub end: (i32, i32),
    pub right_button: bool,
    pub shift: bool,
    pub curve_c1: (i32, i32),
    pub curve_c2: (i32, i32),
    /// Curve authoring stage: 0 = base line, 1 = waiting/bending c1, 2 = waiting/bending c2, 3 = staged.
    pub curve_stage: u8,
    pub polygon_pts: Vec<(i32, i32)>,
    pub polygon_closed: bool,
}

impl ActiveShape {
    pub fn new(
        kind: ShapeKind,
        start: (i32, i32),
        end: (i32, i32),
        right_button: bool,
        shift: bool,
    ) -> Self {
        let mid1 = (
            start.0 + (end.0 - start.0) / 3,
            start.1 + (end.1 - start.1) / 3,
        );
        let mid2 = (
            start.0 + ((end.0 - start.0) * 2) / 3,
            start.1 + ((end.1 - start.1) * 2) / 3,
        );
        Self {
            kind,
            start,
            end,
            right_button,
            shift,
            curve_c1: mid1,
            curve_c2: mid2,
            curve_stage: 0,
            polygon_pts: Vec::new(),
            polygon_closed: false,
        }
    }

    /// Returns true when the shape is staged and ready for bounding-box move / 8-handle resize.
    pub fn is_editable_box(&self) -> bool {
        match self.kind {
            ShapeKind::Curve => self.curve_stage >= 3,
            ShapeKind::Polygon => self.polygon_closed,
            _ => true,
        }
    }

    /// Bounding rectangle in document coordinates.
    pub fn bounds(&self) -> Rect {
        match self.kind {
            ShapeKind::Polygon if !self.polygon_pts.is_empty() => {
                let mut min_x = i32::MAX;
                let mut max_x = i32::MIN;
                let mut min_y = i32::MAX;
                let mut max_y = i32::MIN;
                for &(x, y) in &self.polygon_pts {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
                Rect::from_points(min_x, min_y, max_x, max_y)
            }
            ShapeKind::Curve if self.curve_stage > 0 => {
                let min_x = self
                    .start
                    .0
                    .min(self.end.0)
                    .min(self.curve_c1.0)
                    .min(self.curve_c2.0);
                let max_x = self
                    .start
                    .0
                    .max(self.end.0)
                    .max(self.curve_c1.0)
                    .max(self.curve_c2.0);
                let min_y = self
                    .start
                    .1
                    .min(self.end.1)
                    .min(self.curve_c1.1)
                    .min(self.curve_c2.1);
                let max_y = self
                    .start
                    .1
                    .max(self.end.1)
                    .max(self.curve_c1.1)
                    .max(self.curve_c2.1);
                Rect::from_points(min_x, min_y, max_x, max_y)
            }
            _ => {
                let (a, b) = apply_shift_constrain(self.kind, self.start, self.end, self.shift);
                Rect::from_points(a.0, a.1, b.0, b.1)
            }
        }
    }

    /// Translates the staged shape by `(dx, dy)` in document pixels.
    pub fn translate(&mut self, dx: i32, dy: i32) {
        self.start = (self.start.0 + dx, self.start.1 + dy);
        self.end = (self.end.0 + dx, self.end.1 + dy);
        self.curve_c1 = (self.curve_c1.0 + dx, self.curve_c1.1 + dy);
        self.curve_c2 = (self.curve_c2.0 + dx, self.curve_c2.1 + dy);
        for pt in &mut self.polygon_pts {
            pt.0 += dx;
            pt.1 += dy;
        }
    }

    /// Remaps all coordinates of `orig` from `orig.bounds()` into `new_bounds`.
    pub fn resize_from(&mut self, orig: &ActiveShape, new_bounds: Rect) {
        let ob = orig.bounds();
        let ow = (ob.w - 1).max(1) as f32;
        let oh = (ob.h - 1).max(1) as f32;
        let nw = (new_bounds.w - 1).max(1) as f32;
        let nh = (new_bounds.h - 1).max(1) as f32;
        let map_pt = |p: (i32, i32)| -> (i32, i32) {
            let nx = new_bounds.x as f32 + ((p.0 - ob.x) as f32 / ow) * nw;
            let ny = new_bounds.y as f32 + ((p.1 - ob.y) as f32 / oh) * nh;
            (nx.round() as i32, ny.round() as i32)
        };
        let (oa, ob_end) = apply_shift_constrain(orig.kind, orig.start, orig.end, orig.shift);
        self.shift = false;
        self.start = map_pt(oa);
        self.end = map_pt(ob_end);
        self.curve_c1 = map_pt(orig.curve_c1);
        self.curve_c2 = map_pt(orig.curve_c2);
        self.polygon_pts = orig.polygon_pts.iter().copied().map(map_pt).collect();
    }
}

/// Complete multi-layer editor document model, independent of GTK/GUI.
///
/// Layer ordering invariant: `layers[0]` is the bottom-most layer (e.g. Background),
/// and `layers[layers.len() - 1]` is the top-most layer. `layers` is never empty and
/// all layers share identical canvas dimensions.
#[derive(Debug, Clone)]
pub struct Document {
    pub layers: Vec<Layer>,
    pub active_layer: usize,
    next_layer_id: u64,
    pub history: History,
    pub path: Option<PathBuf>,
    pub dirty: bool,

    // Tool & drawing state
    pub tool: Tool,
    pub brush_style: BrushStyle,
    pub eraser_shape: EraserShape,
    pub primary: Rgba,
    pub secondary: Rgba,
    pub stroke_width: u32,
    pub hardness: u8,
    pub stroke_opacity: u8,
    pub outline_style: OutlineStyle,
    pub fill_style: FillStyle,
    pub bucket_fill: bool,
    pub fill_tolerance: u8,
    pub antialias: bool,

    // Selection & non-destructive editable shape staging
    pub selection_mode: SelectionMode,
    pub transparent_selection: bool,
    pub selection: Option<Selection>,
    pub active_shape: Option<ActiveShape>,
    pub preview_layer: Option<(i32, i32, ImageBuffer)>,

    // Active stroke dirty tracking for compact undo patches
    stroke_before: Option<ImageBuffer>,
    stroke_dirty: Option<Rect>,
    stroke_distance: f32,
    rng: SprayRng,
}

impl Default for Document {
    fn default() -> Self {
        Self::new_blank(800, 500, Rgba::WHITE)
    }
}

impl Document {
    pub fn new_blank(width: u32, height: u32, fill: Rgba) -> Self {
        let base = Layer::new(1, tr("Background"), ImageBuffer::blank(width, height, fill));
        Self {
            layers: vec![base],
            active_layer: 0,
            next_layer_id: 2,
            history: History::default(),
            path: None,
            dirty: false,
            tool: Tool::Brush,
            brush_style: BrushStyle::Round,
            eraser_shape: EraserShape::Round,
            primary: Rgba::BLACK,
            secondary: Rgba::WHITE,
            stroke_width: 3,
            hardness: 100,
            stroke_opacity: 100,
            outline_style: OutlineStyle::Solid,
            fill_style: FillStyle::None,
            bucket_fill: true,
            fill_tolerance: DEFAULT_FILL_TOLERANCE,
            antialias: true,
            selection_mode: SelectionMode::Rect,
            transparent_selection: false,
            selection: None,
            active_shape: None,
            preview_layer: None,
            stroke_before: None,
            stroke_dirty: None,
            stroke_distance: 0.0,
            rng: SprayRng::new(0x51a7_2026_beef_cafe),
        }
    }

    pub fn seed_rng(&mut self, seed: u64) {
        self.rng = SprayRng::new(seed);
    }

    pub fn active_layer(&self) -> &Layer {
        &self.layers[self.active_layer.min(self.layers.len() - 1)]
    }

    pub fn active_layer_mut(&mut self) -> &mut Layer {
        let idx = self.active_layer.min(self.layers.len() - 1);
        &mut self.layers[idx]
    }

    pub fn active_image(&self) -> &ImageBuffer {
        &self.active_layer().image
    }

    pub fn active_image_mut(&mut self) -> &mut ImageBuffer {
        &mut self.active_layer_mut().image
    }

    /// Returns `true` when layer `idx` should vacate/erase pixels to true transparency:
    /// always true for upper layers (`idx > 0`), and true for the base layer (`idx == 0`)
    /// whenever it already contains transparent pixels (e.g., New Transparent, transparent PNG,
    /// transparent canvas background toggle, or after Remove Background).
    pub fn layer_uses_transparency(&self, idx: usize) -> bool {
        idx > 0
            || self
                .layers
                .get(idx)
                .is_some_and(|l| l.image.has_transparency())
    }

    /// Background fill color used when lifting/deleting selections or expanding layer `idx`.
    pub fn layer_bg_color(&self, idx: usize) -> Rgba {
        if self.layer_uses_transparency(idx) {
            Rgba::TRANSPARENT
        } else {
            self.secondary
        }
    }

    pub fn width(&self) -> u32 {
        self.layers[0].image.width()
    }

    pub fn height(&self) -> u32 {
        self.layers[0].image.height()
    }

    pub fn rect(&self) -> Rect {
        Rect::new(0, 0, self.width() as i32, self.height() as i32)
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.width() as i32 && y < self.height() as i32
    }

    pub fn has_multiple_layers(&self) -> bool {
        self.layers.len() > 1
    }

    pub fn has_transparency(&self) -> bool {
        self.flatten_visible().has_transparency()
    }

    pub fn has_active_shape(&self) -> bool {
        self.active_shape.is_some()
    }

    pub fn set_width(&mut self, width: u32) {
        self.stroke_width = width.clamp(1, 200);
    }

    pub fn set_hardness(&mut self, hardness: u8) {
        self.hardness = hardness.min(100);
    }

    pub fn set_opacity(&mut self, opacity: u8) {
        self.stroke_opacity = opacity.clamp(1, 100);
    }

    pub fn has_selection(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| !s.is_empty())
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
            || self.active_shape.is_some()
            || self
                .selection
                .as_ref()
                .is_some_and(|s| s.floating.is_some())
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    // --- Layer stack management (all Undo/Redo tracked) ---

    pub fn select_layer(&mut self, idx: usize) {
        if idx >= self.layers.len() || idx == self.active_layer {
            return;
        }
        self.commit_active_shape();
        self.commit_selection();
        self.active_layer = idx;
    }

    /// Inserts a new transparent layer directly above `active_layer` and makes it active.
    pub fn add_layer(&mut self, name: Option<String>) -> usize {
        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        let layer_name = name.unwrap_or_else(|| format!("{} {}", tr("Layer"), id));
        let img = ImageBuffer::blank(self.width(), self.height(), Rgba::TRANSPARENT);
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, Layer::new(id, layer_name, img));
        self.active_layer = insert_at;
        self.dirty = true;
        insert_at
    }

    /// Duplicates layer at `idx` directly above it and selects the copy.
    pub fn duplicate_layer(&mut self, idx: usize) -> Option<usize> {
        if idx >= self.layers.len() {
            return None;
        }
        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        let mut copy = self.layers[idx].clone();
        copy.id = id;
        copy.name = format!("{} (2)", copy.name);
        let insert_at = idx + 1;
        self.layers.insert(insert_at, copy);
        self.active_layer = insert_at;
        self.dirty = true;
        Some(insert_at)
    }

    /// Removes layer at `idx`. Always keeps at least 1 layer.
    pub fn remove_layer(&mut self, idx: usize) -> bool {
        if self.layers.len() <= 1 || idx >= self.layers.len() {
            return false;
        }
        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        self.layers.remove(idx);
        if self.active_layer >= self.layers.len() {
            self.active_layer = self.layers.len() - 1;
        } else if idx < self.active_layer {
            self.active_layer -= 1;
        }
        self.dirty = true;
        true
    }

    /// Moves layer `idx` one step higher in z-order (toward top of stack).
    pub fn move_layer_up(&mut self, idx: usize) -> bool {
        if idx + 1 >= self.layers.len() {
            return false;
        }
        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        self.layers.swap(idx, idx + 1);
        if self.active_layer == idx {
            self.active_layer = idx + 1;
        } else if self.active_layer == idx + 1 {
            self.active_layer = idx;
        }
        self.dirty = true;
        true
    }

    /// Moves layer `idx` one step lower in z-order (toward bottom of stack).
    pub fn move_layer_down(&mut self, idx: usize) -> bool {
        if idx == 0 || idx >= self.layers.len() {
            return false;
        }
        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        self.layers.swap(idx, idx - 1);
        if self.active_layer == idx {
            self.active_layer = idx - 1;
        } else if self.active_layer == idx - 1 {
            self.active_layer = idx;
        }
        self.dirty = true;
        true
    }

    /// Merges layer `idx` down onto `idx - 1` respecting opacity and blend mode.
    pub fn merge_layer_down(&mut self, idx: usize) -> bool {
        if idx == 0 || idx >= self.layers.len() {
            return false;
        }
        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        let upper = self.layers.remove(idx);
        let lower = &mut self.layers[idx - 1];
        if upper.visible && upper.opacity > 0 {
            composite_layer_onto(
                &mut lower.image,
                &upper.image,
                upper.opacity,
                upper.blend_mode,
            );
        }
        self.active_layer = idx - 1;
        self.dirty = true;
        true
    }

    /// Flattens all visible layers into a single layer.
    pub fn flatten_layers(&mut self) {
        if self.layers.len() <= 1 {
            return;
        }
        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        let merged = self.flatten_visible();
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        self.layers = vec![Layer::new(id, tr("Background"), merged)];
        self.active_layer = 0;
        self.dirty = true;
    }

    pub fn set_layer_visible(&mut self, idx: usize, visible: bool) {
        if let Some(layer) = self.layers.get(idx)
            && layer.visible != visible
        {
            self.history
                .push_document(self.layers.clone(), self.active_layer);
            self.layers[idx].visible = visible;
            self.dirty = true;
        }
    }

    pub fn set_layer_opacity(&mut self, idx: usize, opacity: u8) {
        let clamped = opacity.min(100);
        if let Some(layer) = self.layers.get(idx)
            && layer.opacity != clamped
        {
            self.history
                .push_document(self.layers.clone(), self.active_layer);
            self.layers[idx].opacity = clamped;
            self.dirty = true;
        }
    }

    pub fn set_layer_blend_mode(&mut self, idx: usize, mode: BlendMode) {
        if let Some(layer) = self.layers.get(idx)
            && layer.blend_mode != mode
        {
            self.history
                .push_document(self.layers.clone(), self.active_layer);
            self.layers[idx].blend_mode = mode;
            self.dirty = true;
        }
    }

    pub fn rename_layer(&mut self, idx: usize, name: String) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(layer) = self.layers.get(idx)
            && layer.name != trimmed
        {
            self.history
                .push_document(self.layers.clone(), self.active_layer);
            self.layers[idx].name = trimmed.to_string();
            self.dirty = true;
        }
    }

    /// Replaces the active layer's image with `image` (used by Background Removal & Smart Erase).
    pub fn replace_active_layer_image(&mut self, image: ImageBuffer) {
        self.commit_active_shape();
        self.commit_selection();
        if image.width() != self.width() || image.height() != self.height() {
            self.set_image(image, true);
            return;
        }
        let idx = self.active_layer;
        self.history
            .push_layer_full(idx, self.layers[idx].image.clone());
        self.layers[idx].image = image;
        self.dirty = true;
    }

    /// Blits an RGBA overlay (such as rasterized text) onto the active layer with compact Undo.
    pub fn blit_onto_active_layer(&mut self, overlay: &ImageBuffer, ox: i32, oy: i32) {
        let rect = Rect::new(ox, oy, overlay.width() as i32, overlay.height() as i32);
        let idx = self.active_layer;
        if let Some(clipped) = rect.intersect(self.rect())
            && let Ok(patch) = self.layers[idx].image.crop(clipped)
        {
            self.history.push_layer_patch(idx, clipped, patch);
        } else {
            self.history
                .push_layer_full(idx, self.layers[idx].image.clone());
        }
        self.layers[idx].image.blit_over(overlay, ox, oy);
        self.dirty = true;
    }

    /// Samples the visible composited pixel at `(x, y)` (for Eyedropper tool across all layers).
    pub fn sample_composite_pixel(&self, x: u32, y: u32) -> Rgba {
        self.composite().get_pixel(x, y)
    }

    // --- Freehand drawing (operates on active layer) ---

    /// Begins a freehand stroke (pencil / brush / eraser) on the active layer.
    pub fn begin_stroke(&mut self, pt: (i32, i32), right_button: bool) {
        self.commit_active_shape();
        self.commit_selection();
        self.stroke_before = Some(self.active_image().clone());
        self.stroke_dirty = None;
        self.stroke_distance = 0.0;
        self.continue_stroke(pt, pt, right_button);
    }

    /// Continues a freehand stroke from `a` to `b`.
    pub fn continue_stroke(&mut self, a: (i32, i32), b: (i32, i32), right_button: bool) {
        let idx = self.active_layer;
        let effective_secondary = if self.tool == Tool::Eraser && self.layer_uses_transparency(idx)
        {
            Rgba::TRANSPARENT
        } else {
            self.secondary
        };
        let params = StrokeParams {
            tool: self.tool,
            brush_style: self.brush_style,
            eraser_shape: self.eraser_shape,
            primary: self.primary,
            secondary: effective_secondary,
            right_button,
            width: self.stroke_width,
            hardness: self.hardness,
            opacity: self.stroke_opacity,
            stroke_distance: self.stroke_distance,
        };
        let seg_len = ((b.0 - a.0) as f32).hypot((b.1 - a.1) as f32);
        if let Some(dirty) = draw_stroke(&mut self.layers[idx].image, a, b, params, &mut self.rng) {
            self.stroke_dirty = Some(match self.stroke_dirty {
                Some(prev) => prev.union(dirty),
                None => dirty,
            });
            self.dirty = true;
        }
        self.stroke_distance += seg_len;
    }

    /// Finalizes a freehand stroke, recording a compact dirty-rect patch in Undo history.
    pub fn end_stroke(&mut self) {
        self.stroke_distance = 0.0;
        let Some(before_full) = self.stroke_before.take() else {
            return;
        };
        let idx = self.active_layer;
        if let Some(rect) = self.stroke_dirty.take() {
            if let Ok(patch) = before_full.crop(rect) {
                self.history.push_layer_patch(idx, rect, patch);
            } else {
                self.history.push_layer_full(idx, before_full);
            }
        }
    }

    /// Convenience helper for applying a single stroke (used in tests and direct drawing).
    pub fn draw_stroke_direct(&mut self, a: (i32, i32), b: (i32, i32), right_button: bool) {
        let params = StrokeParams {
            tool: self.tool,
            brush_style: self.brush_style,
            eraser_shape: self.eraser_shape,
            primary: self.primary,
            secondary: self.secondary,
            right_button,
            width: self.stroke_width,
            hardness: self.hardness,
            opacity: self.stroke_opacity,
            stroke_distance: 0.0,
        };
        let idx = self.active_layer;
        if draw_stroke(&mut self.layers[idx].image, a, b, params, &mut self.rng).is_some() {
            self.dirty = true;
        }
    }

    // --- Shape staging, 3-step Curve & multi-click Polygon ---

    fn build_shape_params(
        &self,
        kind: ShapeKind,
        start: (i32, i32),
        end: (i32, i32),
        right_button: bool,
        shift: bool,
    ) -> ShapeParams {
        let (outline_color, fill_color) = if right_button {
            (self.secondary, self.primary)
        } else {
            (self.primary, self.secondary)
        };
        ShapeParams {
            kind,
            start,
            end,
            shift,
            outline_style: self.outline_style,
            fill_style: self.fill_style,
            outline_color,
            fill_color,
            stroke_width: self.stroke_width,
            hardness: self.hardness,
            opacity: self.stroke_opacity,
            antialias: self.antialias,
        }
    }

    /// Re-renders `self.preview_layer` from `self.active_shape` using current document styles.
    pub fn refresh_active_shape(&mut self) {
        let Some(shape) = self.active_shape.clone() else {
            return;
        };
        let params = self.build_shape_params(
            shape.kind,
            shape.start,
            shape.end,
            shape.right_button,
            shape.shift,
        );
        let rect = self.rect();
        self.preview_layer = match shape.kind {
            ShapeKind::Curve if shape.curve_stage > 0 => render_bezier_curve_layer(
                rect,
                shape.start,
                shape.curve_c1,
                shape.curve_c2,
                shape.end,
                params,
            ),
            ShapeKind::Curve => {
                let (a, b) =
                    apply_shift_constrain(ShapeKind::Line, shape.start, shape.end, shape.shift);
                let mut line_params = params;
                line_params.kind = ShapeKind::Line;
                line_params.start = a;
                line_params.end = b;
                line_params.shift = false;
                render_shape_layer(rect, line_params)
            }
            ShapeKind::Polygon if !shape.polygon_pts.is_empty() => {
                render_polygon_layer(rect, &shape.polygon_pts, shape.polygon_closed, params)
            }
            _ => render_shape_layer(rect, params),
        };
    }

    /// Updates the non-destructive live preview for a standard shape drag (also stages `active_shape`).
    pub fn update_shape_preview(
        &mut self,
        kind: ShapeKind,
        start: (i32, i32),
        end: (i32, i32),
        right_button: bool,
        shift: bool,
    ) {
        if kind == ShapeKind::Curve {
            let params = self.build_shape_params(kind, start, end, right_button, shift);
            self.active_shape = None;
            self.preview_layer = render_shape_layer(self.rect(), params);
            return;
        }
        self.active_shape = Some(ActiveShape::new(kind, start, end, right_button, shift));
        self.refresh_active_shape();
    }

    /// MS Paint 3-step Curve authoring: begins a new base line or bends control point 1 / 2.
    pub fn curve_begin_or_step(&mut self, pt: (i32, i32), right_button: bool, shift: bool) {
        if let Some(shape) = &mut self.active_shape
            && shape.kind == ShapeKind::Curve
            && shape.curve_stage < 3
        {
            if shape.curve_stage == 1 {
                shape.curve_c1 = pt;
                shape.curve_c2 = pt;
            } else if shape.curve_stage == 2 {
                shape.curve_c2 = pt;
            }
            self.refresh_active_shape();
            return;
        }
        self.commit_active_shape();
        self.commit_selection();
        let mut s = ActiveShape::new(ShapeKind::Curve, pt, pt, right_button, shift);
        s.curve_stage = 0;
        self.active_shape = Some(s);
        self.refresh_active_shape();
    }

    pub fn curve_drag(&mut self, pt: (i32, i32), shift: bool) {
        if let Some(shape) = &mut self.active_shape
            && shape.kind == ShapeKind::Curve
        {
            match shape.curve_stage {
                0 => {
                    shape.end = pt;
                    shape.shift = shift;
                    let (a, b) =
                        apply_shift_constrain(ShapeKind::Line, shape.start, shape.end, shift);
                    shape.curve_c1 = (a.0 + (b.0 - a.0) / 3, a.1 + (b.1 - a.1) / 3);
                    shape.curve_c2 = (a.0 + ((b.0 - a.0) * 2) / 3, a.1 + ((b.1 - a.1) * 2) / 3);
                }
                1 => {
                    shape.curve_c1 = pt;
                    shape.curve_c2 = pt;
                }
                2 => {
                    shape.curve_c2 = pt;
                }
                _ => {}
            }
            self.refresh_active_shape();
        }
    }

    pub fn curve_release(&mut self) {
        if let Some(shape) = &mut self.active_shape
            && shape.kind == ShapeKind::Curve
        {
            match shape.curve_stage {
                0 => {
                    let (a, b) =
                        apply_shift_constrain(ShapeKind::Line, shape.start, shape.end, shape.shift);
                    shape.start = a;
                    shape.end = b;
                    shape.shift = false;
                    shape.curve_c1 = (a.0 + (b.0 - a.0) / 3, a.1 + (b.1 - a.1) / 3);
                    shape.curve_c2 = (a.0 + ((b.0 - a.0) * 2) / 3, a.1 + ((b.1 - a.1) * 2) / 3);
                    if a == b {
                        self.active_shape = None;
                        self.preview_layer = None;
                        return;
                    }
                    shape.curve_stage = 1;
                }
                1 => shape.curve_stage = 2,
                2 => shape.curve_stage = 3,
                _ => {}
            }
            self.refresh_active_shape();
        }
    }

    pub fn polygon_begin_or_add(&mut self, pt: (i32, i32), right_button: bool) -> bool {
        if let Some(shape) = &mut self.active_shape
            && shape.kind == ShapeKind::Polygon
            && !shape.polygon_closed
        {
            if shape.polygon_pts.len() >= 3
                && let Some(&first) = shape.polygon_pts.first()
            {
                let dist = ((pt.0 - first.0) as f32).hypot((pt.1 - first.1) as f32);
                if dist <= 10.0 {
                    shape.polygon_closed = true;
                    self.refresh_active_shape();
                    return true;
                }
            }
            shape.polygon_pts.push(pt);
            self.refresh_active_shape();
            return false;
        }
        self.commit_active_shape();
        self.commit_selection();
        let mut s = ActiveShape::new(ShapeKind::Polygon, pt, pt, right_button, false);
        s.polygon_pts = vec![pt, pt];
        s.polygon_closed = false;
        self.active_shape = Some(s);
        self.refresh_active_shape();
        false
    }

    pub fn polygon_drag(&mut self, pt: (i32, i32)) {
        if let Some(shape) = &mut self.active_shape
            && shape.kind == ShapeKind::Polygon
            && !shape.polygon_closed
            && let Some(last) = shape.polygon_pts.last_mut()
        {
            *last = pt;
            self.refresh_active_shape();
        }
    }

    pub fn polygon_close(&mut self) {
        if let Some(shape) = &mut self.active_shape
            && shape.kind == ShapeKind::Polygon
            && !shape.polygon_closed
        {
            if shape.polygon_pts.len() >= 3 {
                shape.polygon_closed = true;
                self.refresh_active_shape();
            } else {
                self.commit_active_shape();
            }
        }
    }

    /// Commits the current staged shape (or preview layer) onto the active layer with a compact undo patch.
    pub fn commit_active_shape(&mut self) {
        if let Some(shape) = &mut self.active_shape
            && shape.kind == ShapeKind::Polygon
            && !shape.polygon_closed
            && shape.polygon_pts.len() >= 3
        {
            shape.polygon_closed = true;
            self.refresh_active_shape();
        }
        self.active_shape = None;
        let Some((ox, oy, layer)) = self.preview_layer.take() else {
            return;
        };
        let layer_rect = Rect::new(ox, oy, layer.width() as i32, layer.height() as i32);
        let Some(clipped) = layer_rect.intersect(self.rect()) else {
            return;
        };
        let idx = self.active_layer;
        if let Ok(before_patch) = self.layers[idx].image.crop(clipped) {
            self.history.push_layer_patch(idx, clipped, before_patch);
        } else {
            self.history
                .push_layer_full(idx, self.layers[idx].image.clone());
        }
        self.layers[idx].image.blit_over(&layer, ox, oy);
        self.dirty = true;
    }

    pub fn commit_shape_preview(&mut self) {
        self.commit_active_shape();
    }

    pub fn cancel_active_shape(&mut self) {
        self.active_shape = None;
        self.preview_layer = None;
    }

    pub fn cancel_shape_preview(&mut self) {
        self.cancel_active_shape();
    }

    pub fn set_fill_tolerance(&mut self, tolerance: u8) {
        self.fill_tolerance = tolerance.min(100);
    }

    /// Bucket flood-fill at `(x, y)` on the active layer.
    pub fn bucket_fill_at(&mut self, x: i32, y: i32, right_button: bool) -> bool {
        if !self.bucket_fill {
            return false;
        }
        self.commit_active_shape();
        self.commit_selection();
        let color = if right_button {
            self.secondary
        } else {
            self.primary
        };
        let idx = self.active_layer;
        let snapshot = self.layers[idx].image.clone();
        if fill_region_with_tolerance(
            &mut self.layers[idx].image,
            x,
            y,
            color,
            self.fill_tolerance,
        ) {
            self.history.push_layer_full(idx, snapshot);
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// Flattens all visible layers into one RGBA image (without floating selection/shape preview).
    pub fn flatten_visible(&self) -> ImageBuffer {
        blend_layers(self.width(), self.height(), &self.layers)
    }

    /// Composites all visible layers, placing any floating selection & shape preview right on top
    /// of the active layer so z-ordering is 100% accurate while editing.
    pub fn composite(&self) -> ImageBuffer {
        let has_sel_float = self.selection.as_ref().is_some_and(|s| s.floating.is_some());
        let has_preview = self.preview_layer.is_some();

        // Fast single-layer path
        if self.layers.len() == 1 {
            let mut out = self.flatten_visible();
            if let Some(sel) = &self.selection
                && let Some(flt) = sel.floating_image(self.transparent_selection, self.secondary)
            {
                out.blit_over(&flt, sel.bounds.x, sel.bounds.y);
            }
            if let Some((ox, oy, layer)) = &self.preview_layer {
                out.blit_over(layer, *ox, *oy);
            }
            return out;
        }

        if !has_sel_float && !has_preview {
            return self.flatten_visible();
        }

        let mut out = ImageBuffer::blank(self.width(), self.height(), Rgba::TRANSPARENT);
        for (idx, layer) in self.layers.iter().enumerate() {
            if !layer.visible || layer.opacity == 0 {
                continue;
            }
            if idx == self.active_layer {
                let mut active_buf = layer.image.clone();
                if let Some(sel) = &self.selection
                    && let Some(flt) =
                        sel.floating_image(self.transparent_selection, self.secondary)
                {
                    active_buf.blit_over(&flt, sel.bounds.x, sel.bounds.y);
                }
                if let Some((ox, oy, preview)) = &self.preview_layer {
                    active_buf.blit_over(preview, *ox, *oy);
                }
                composite_layer_onto(&mut out, &active_buf, layer.opacity, layer.blend_mode);
            } else {
                composite_layer_onto(&mut out, &layer.image, layer.opacity, layer.blend_mode);
            }
        }
        out
    }

    /// Replaces the entire document with a single layer containing `image`.
    pub fn set_image(&mut self, image: ImageBuffer, remember: bool) {
        self.commit_active_shape();
        self.commit_selection();
        self.preview_layer = None;
        if remember {
            self.history
                .push_document(self.layers.clone(), self.active_layer);
        } else {
            self.history.clear();
        }
        let id = self.next_layer_id;
        self.next_layer_id += 1;
        self.layers = vec![Layer::new(id, tr("Background"), image)];
        self.active_layer = 0;
        self.selection = None;
        if remember {
            self.dirty = true;
        }
    }

    pub fn undo(&mut self) -> bool {
        if self.active_shape.is_some() {
            self.cancel_active_shape();
            return true;
        }
        self.preview_layer = None;
        self.stroke_before = None;
        self.stroke_dirty = None;
        self.commit_selection();
        if self.history.undo(&mut self.layers, &mut self.active_layer) {
            self.selection = None;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        self.cancel_active_shape();
        self.commit_selection();
        if self.history.redo(&mut self.layers, &mut self.active_layer) {
            self.selection = None;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    // --- Selection operations (operate on active layer) ---

    pub fn select_rect(&mut self, rect: Rect) {
        self.commit_active_shape();
        self.commit_selection();
        if let Some(clipped) = rect.intersect(self.rect()) {
            self.selection = Some(Selection::rectangular(clipped));
        }
    }

    pub fn select_lasso(&mut self, points: &[(f32, f32)]) {
        self.commit_active_shape();
        self.commit_selection();
        self.selection = Selection::from_lasso(points, self.rect());
    }

    /// Creates a selection from an arbitrary full-canvas binary alpha mask (e.g. AI Object Select).
    pub fn select_from_mask(&mut self, mask_full: &[u8]) -> bool {
        let w = self.width() as usize;
        let h = self.height() as usize;
        if mask_full.len() != w * h {
            return false;
        }
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        let mut any = false;
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                if mask_full[row + x] > 127 {
                    any = true;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
        if !any {
            return false;
        }
        self.commit_active_shape();
        self.commit_selection();
        let bw = max_x - min_x + 1;
        let bh = max_y - min_y + 1;
        let mut local_mask = vec![0u8; bw * bh];
        for ly in 0..bh {
            for lx in 0..bw {
                local_mask[ly * bw + lx] = if mask_full[(min_y + ly) * w + (min_x + lx)] > 127 {
                    255
                } else {
                    0
                };
            }
        }
        self.tool = Tool::Select;
        self.selection = Some(Selection {
            bounds: Rect::new(min_x as i32, min_y as i32, bw as i32, bh as i32),
            mask: Some(local_mask),
            floating: None,
        });
        true
    }

    pub fn select_all(&mut self) {
        self.commit_active_shape();
        self.commit_selection();
        self.tool = Tool::Select;
        self.selection = Some(Selection::rectangular(self.rect()));
    }

    pub fn lift_selection(&mut self) {
        let idx = self.active_layer;
        let fill_under = self.layer_bg_color(idx);
        if let Some(sel) = &mut self.selection
            && sel.floating.is_none()
            && !sel.is_empty()
        {
            self.history
                .push_layer_full(idx, self.layers[idx].image.clone());
            sel.lift(&mut self.layers[idx].image, fill_under);
            self.dirty = true;
        }
    }

    pub fn commit_selection(&mut self) {
        let idx = self.active_layer;
        if let Some(sel) = self.selection.take()
            && let Some(flt) = sel.floating_image(self.transparent_selection, self.secondary)
        {
            self.layers[idx]
                .image
                .blit_over(&flt, sel.bounds.x, sel.bounds.y);
            self.dirty = true;
        }
    }

    pub fn move_selection(&mut self, dx: i32, dy: i32) {
        if !self.has_selection() {
            return;
        }
        self.lift_selection();
        if let Some(sel) = &mut self.selection {
            sel.bounds = sel.bounds.translated(dx, dy);
            self.dirty = true;
        }
    }

    pub fn delete_selection(&mut self) -> bool {
        let Some(sel) = self.selection.take() else {
            return false;
        };
        if sel.is_empty() {
            return false;
        }
        let idx = self.active_layer;
        let fill_color = self.layer_bg_color(idx);
        if sel.floating.is_none() {
            self.history
                .push_layer_full(idx, self.layers[idx].image.clone());
            let w = sel.bounds.w as u32;
            let h = sel.bounds.h as u32;
            for ly in 0..h {
                let cy = sel.bounds.y + ly as i32;
                for lx in 0..w {
                    let cx = sel.bounds.x + lx as i32;
                    let inside = match &sel.mask {
                        Some(m) => m[ly as usize * w as usize + lx as usize] > 0,
                        None => true,
                    };
                    if inside && self.layers[idx].image.in_bounds(cx, cy) {
                        self.layers[idx]
                            .image
                            .set_pixel(cx as u32, cy as u32, fill_color);
                    }
                }
            }
        }
        self.dirty = true;
        true
    }

    pub fn invert_selection(&mut self) {
        if !self.has_selection() {
            self.select_all();
            return;
        }
        let idx = self.active_layer;
        let prev = self.selection.take().unwrap();
        if let Some(flt) = prev.floating_image(self.transparent_selection, self.secondary) {
            self.layers[idx]
                .image
                .blit_over(&flt, prev.bounds.x, prev.bounds.y);
            self.dirty = true;
        }
        let w = self.width() as usize;
        let h = self.height() as usize;
        let mut mask = vec![255u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let px = x as i32;
                let py = y as i32;
                if prev.bounds.contains(px, py) {
                    let lx = (px - prev.bounds.x) as usize;
                    let ly = (py - prev.bounds.y) as usize;
                    let inside_prev = match &prev.mask {
                        Some(m) => m[ly * prev.bounds.w as usize + lx] > 0,
                        None => true,
                    };
                    if inside_prev {
                        mask[y * w + x] = 0;
                    }
                }
            }
        }
        if mask.iter().any(|&v| v > 0) {
            self.selection = Some(Selection {
                bounds: self.rect(),
                mask: Some(mask),
                floating: None,
            });
        }
    }

    pub fn copy_selection_or_canvas(&self) -> ImageBuffer {
        if let Some(sel) = &self.selection
            && !sel.is_empty()
        {
            if let Some(flt) = &sel.floating {
                return flt.clone();
            }
            if let Ok(cropped) = self.active_image().crop(sel.bounds) {
                if let Some(mask) = &sel.mask {
                    let mut masked = cropped;
                    for (px, &m) in masked.data_mut().chunks_exact_mut(4).zip(mask.iter()) {
                        if m == 0 {
                            px.copy_from_slice(&[0, 0, 0, 0]);
                        }
                    }
                    return masked;
                }
                return cropped;
            }
        }
        self.flatten_visible()
    }

    pub fn paste_image(&mut self, source: ImageBuffer) -> Result<(), ImageError> {
        let new_w = source.width().max(self.width());
        let new_h = source.height().max(self.height());
        validate_dimensions(new_w, new_h)?;

        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        if new_w != self.width() || new_h != self.height() {
            for (i, layer) in self.layers.iter_mut().enumerate() {
                let bg = if i == 0 {
                    self.secondary
                } else {
                    Rgba::TRANSPARENT
                };
                layer.image = layer.image.resize_canvas(new_w, new_h, bg)?;
            }
        }
        let bounds = Rect::new(0, 0, source.width() as i32, source.height() as i32);
        self.selection = Some(Selection {
            bounds,
            mask: None,
            floating: Some(source),
        });
        self.tool = Tool::Select;
        self.dirty = true;
        Ok(())
    }

    pub fn crop_to_selection(&mut self) -> bool {
        let Some(sel) = &self.selection else {
            return false;
        };
        let Some(clipped) = sel.bounds.intersect(self.rect()) else {
            return false;
        };
        self.commit_active_shape();
        self.commit_selection();
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        let mut next_layers = Vec::with_capacity(self.layers.len());
        for layer in &self.layers {
            let Ok(cropped) = layer.image.crop(clipped) else {
                return false;
            };
            let mut nl = layer.clone();
            nl.image = cropped;
            next_layers.push(nl);
        }
        self.layers = next_layers;
        self.selection = None;
        self.dirty = true;
        true
    }

    // --- Transforms (apply to active selection if present, otherwise ALL layers!) ---

    pub fn flip_horizontal(&mut self) {
        self.commit_active_shape();
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                sel.flip_horizontal();
                self.dirty = true;
            }
        } else {
            self.history
                .push_document(self.layers.clone(), self.active_layer);
            for layer in &mut self.layers {
                layer.image = layer.image.flip_horizontal();
            }
            self.dirty = true;
        }
    }

    pub fn flip_vertical(&mut self) {
        self.commit_active_shape();
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                sel.flip_vertical();
                self.dirty = true;
            }
        } else {
            self.history
                .push_document(self.layers.clone(), self.active_layer);
            for layer in &mut self.layers {
                layer.image = layer.image.flip_vertical();
            }
            self.dirty = true;
        }
    }

    pub fn rotate_cw(&mut self, degrees: u16) {
        self.commit_active_shape();
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                sel.rotate_cw(degrees);
                self.dirty = true;
            }
        } else {
            if !matches!(degrees % 360, 90 | 180 | 270) {
                return;
            }
            self.history
                .push_document(self.layers.clone(), self.active_layer);
            for layer in &mut self.layers {
                layer.image = match degrees % 360 {
                    90 => layer.image.rotate_90_cw(),
                    180 => layer.image.rotate_180(),
                    270 => layer.image.rotate_270_cw(),
                    _ => unreachable!(),
                };
            }
            self.dirty = true;
        }
    }

    pub fn invert_colors(&mut self) {
        self.commit_active_shape();
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                sel.invert_rgb();
                self.dirty = true;
            }
        } else {
            let idx = self.active_layer;
            self.history
                .push_layer_full(idx, self.layers[idx].image.clone());
            self.layers[idx].image.invert_rgb();
            self.dirty = true;
        }
    }

    pub fn resize_document(
        &mut self,
        width: u32,
        height: u32,
        scale: bool,
    ) -> Result<(), ImageError> {
        validate_dimensions(width, height)?;
        self.commit_active_shape();
        self.commit_selection();
        let mut next = Vec::with_capacity(self.layers.len());
        for (i, layer) in self.layers.iter().enumerate() {
            let img = if scale {
                layer.image.resize_scaled(width, height)?
            } else {
                let bg = self.layer_bg_color(i);
                layer.image.resize_canvas(width, height, bg)?
            };
            let mut nl = layer.clone();
            nl.image = img;
            next.push(nl);
        }
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        self.layers = next;
        self.dirty = true;
        Ok(())
    }

    /// Resizes the canvas to `new_rect` expressed in original document coordinates.
    /// Negative `new_rect.x` / `new_rect.y` expands the canvas to the left / top cleanly across all layers.
    pub fn resize_canvas_rect(&mut self, new_rect: Rect) -> Result<(), ImageError> {
        if new_rect.w < 1 || new_rect.h < 1 {
            return Ok(());
        }
        let nw = new_rect.w as u32;
        let nh = new_rect.h as u32;
        validate_dimensions(nw, nh)?;
        if new_rect.x == 0 && new_rect.y == 0 && nw == self.width() && nh == self.height() {
            return Ok(());
        }
        self.commit_active_shape();
        self.commit_selection();
        let ox = -new_rect.x;
        let oy = -new_rect.y;
        let mut next = Vec::with_capacity(self.layers.len());
        for (i, layer) in self.layers.iter().enumerate() {
            let bg = self.layer_bg_color(i);
            let img = layer.image.resize_canvas_with_offset(nw, nh, ox, oy, bg)?;
            let mut nl = layer.clone();
            nl.image = img;
            next.push(nl);
        }
        self.history
            .push_document(self.layers.clone(), self.active_layer);
        self.layers = next;
        self.dirty = true;
        Ok(())
    }

    pub fn resize_selection(&mut self, new_bounds: Rect) -> Result<(), ImageError> {
        if !self.has_selection() || new_bounds.w < 1 || new_bounds.h < 1 {
            return Ok(());
        }
        let nw = new_bounds.w as u32;
        let nh = new_bounds.h as u32;
        validate_dimensions(nw, nh)?;
        self.lift_selection();
        if let Some(sel) = &mut self.selection {
            sel.resize_to(nw, nh)?;
            sel.bounds = new_bounds;
            self.dirty = true;
        }
        Ok(())
    }

    pub fn resize_and_skew(
        &mut self,
        width: u32,
        height: u32,
        skew_h_deg: f32,
        skew_v_deg: f32,
    ) -> Result<(), ImageError> {
        validate_dimensions(width, height)?;
        self.commit_active_shape();
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                if sel.bounds.w as u32 != width || sel.bounds.h as u32 != height {
                    sel.resize_to(width, height)?;
                }
                sel.skew(skew_h_deg, skew_v_deg)?;
                self.dirty = true;
            }
            Ok(())
        } else {
            let mut next = Vec::with_capacity(self.layers.len());
            for (i, layer) in self.layers.iter().enumerate() {
                let scaled = if layer.image.width() != width || layer.image.height() != height {
                    layer.image.resize_scaled(width, height)?
                } else {
                    layer.image.clone()
                };
                let bg = if i == 0 {
                    self.secondary
                } else {
                    Rgba::TRANSPARENT
                };
                let skewed = scaled.skew(skew_h_deg, skew_v_deg, bg)?;
                let mut nl = layer.clone();
                nl.image = skewed;
                next.push(nl);
            }
            self.history
                .push_document(self.layers.clone(), self.active_layer);
            self.layers = next;
            self.dirty = true;
            Ok(())
        }
    }

    pub fn clear(&mut self, color: Rgba) {
        self.commit_active_shape();
        self.commit_selection();
        let idx = self.active_layer;
        self.history
            .push_layer_full(idx, self.layers[idx].image.clone());
        self.layers[idx].image = ImageBuffer::blank(self.width(), self.height(), color);
        self.dirty = true;
    }

    // --- File I/O (PNG/JPG/BMP/WebP/GIF/TIFF + native multi-layer OpenRaster .ora) ---

    pub fn load_file(&mut self, path: &Path) -> Result<(), ImageError> {
        let is_ora = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ora"));

        if is_ora {
            let (_w, _h, layers) = load_ora(path)?;
            self.commit_active_shape();
            self.commit_selection();
            self.history.clear();
            let max_id = layers.iter().map(|l| l.id).max().unwrap_or(0);
            self.next_layer_id = max_id + 1;
            self.active_layer = layers.len().saturating_sub(1);
            self.layers = layers;
            self.selection = None;
            self.path = Some(path.to_path_buf());
            self.dirty = false;
            return Ok(());
        }

        let img = ImageBuffer::load_from_path(path)?;
        self.set_image(img, false);
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    pub fn save_file(&mut self, path: &Path) -> Result<(), ImageError> {
        self.commit_active_shape();
        self.commit_selection();
        let is_ora = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ora"));
        let merged = self.flatten_visible();
        if is_ora {
            save_ora(path, self.width(), self.height(), &self.layers, &merged)?;
        } else {
            merged.save_to_path(path)?;
        }
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepare(tool: Tool, width: u32, hardness: u8) -> Document {
        let mut doc = Document::new_blank(180, 180, Rgba::TRANSPARENT);
        doc.primary = Rgba::from_hex("#ac2080").unwrap();
        doc.secondary = Rgba::from_hex("#2080ac").unwrap();
        doc.outline_style = OutlineStyle::Solid;
        doc.fill_style = FillStyle::None;
        doc.stroke_width = width;
        doc.hardness = hardness;
        doc.tool = tool;
        doc
    }

    #[test]
    fn pencil_uses_width_and_does_not_inherit_brush_shape() {
        let mut footprints = Vec::new();
        for w in [1, 8, 20] {
            let mut doc = prepare(Tool::Pencil, w, 100);
            doc.draw_stroke_direct((40, 90), (130, 90), false);
            let count = (0..180)
                .filter(|&y| doc.active_image().get_pixel(90, y).a > 0)
                .count();
            footprints.push(count);
        }
        assert_eq!(footprints, vec![1, 8, 20]);

        let mut images = Vec::new();
        for style in [BrushStyle::Round, BrushStyle::Square, BrushStyle::Airbrush] {
            let mut doc = prepare(Tool::Pencil, 12, 100);
            doc.brush_style = style;
            doc.draw_stroke_direct((90, 90), (90, 90), false);
            images.push(doc.active_image().clone());
        }
        assert_eq!(images[0], images[1]);
        assert_eq!(images[0], images[2]);
    }

    #[test]
    fn one_pixel_pencil_obeys_hardness() {
        let mut hard = prepare(Tool::Pencil, 1, 100);
        hard.draw_stroke_direct((90, 90), (90, 90), false);
        let mut soft = prepare(Tool::Pencil, 1, 0);
        soft.draw_stroke_direct((90, 90), (90, 90), false);

        let hard_max = hard
            .active_image()
            .data()
            .chunks_exact(4)
            .map(|p| p[3])
            .max()
            .unwrap();
        let soft_max = soft
            .active_image()
            .data()
            .chunks_exact(4)
            .map(|p| p[3])
            .max()
            .unwrap();
        assert_eq!(hard_max, 255);
        assert!(soft_max < 255 && soft_max > 0);
        assert_ne!(hard.active_image(), soft.active_image());
    }

    #[test]
    fn pencil_and_all_shapes_obey_hardness() {
        for &kind in &ShapeKind::ALL {
            let mut hard = prepare(Tool::Shape(kind), 12, 100);
            hard.antialias = false;
            hard.update_shape_preview(kind, (45, 45), (130, 130), false, false);
            hard.commit_shape_preview();

            let mut soft = prepare(Tool::Shape(kind), 12, 0);
            soft.antialias = false;
            soft.update_shape_preview(kind, (45, 45), (130, 130), false, false);
            soft.commit_shape_preview();

            assert_ne!(
                hard.active_image(),
                soft.active_image(),
                "shape {:?} ignored hardness",
                kind
            );
            let has_partial_alpha = soft
                .active_image()
                .data()
                .chunks_exact(4)
                .any(|p| p[3] > 0 && p[3] < 255);
            assert!(has_partial_alpha, "shape {:?} has no soft alpha", kind);
        }
    }

    #[test]
    fn soft_shape_preserves_existing_pixels_and_paint_color() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Rectangle), 12, 0);
        let yellow = Rgba::rgb(255, 255, 0);
        doc.active_image_mut().set_pixel(5, 5, yellow);
        doc.update_shape_preview(ShapeKind::Rectangle, (45, 45), (130, 130), false, false);
        doc.commit_shape_preview();

        assert_eq!(doc.active_image().get_pixel(5, 5), yellow);
        let edge = doc.active_image().get_pixel(90, 40);
        assert!(edge.a > 0 && edge.a < 255);
        assert_eq!((edge.r, edge.g, edge.b), (172, 32, 128));
    }

    #[test]
    fn feather_does_not_create_edge_at_canvas_boundary() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Rectangle), 12, 0);
        doc.fill_style = FillStyle::Solid;
        doc.outline_style = OutlineStyle::None;
        doc.update_shape_preview(ShapeKind::Rectangle, (-40, -40), (220, 220), false, false);
        doc.commit_shape_preview();
        assert_eq!(doc.active_image().get_pixel(0, 0), doc.secondary);
        assert_eq!(doc.active_image().get_pixel(179, 179), doc.secondary);
    }

    #[test]
    fn soft_eraser_has_alpha_falloff() {
        let mut doc = Document::new_blank(100, 100, Rgba::rgb(255, 0, 0));
        doc.tool = Tool::Eraser;
        doc.eraser_shape = EraserShape::Round;
        doc.set_width(30);
        doc.set_hardness(0);
        doc.draw_stroke_direct((50, 50), (50, 50), true);
        assert!(doc.active_image().get_pixel(50, 50).a < 30);
        assert!(doc.active_image().get_pixel(60, 50).a > 100);
        assert_eq!(doc.active_image().get_pixel(70, 50).a, 255);
    }

    #[test]
    fn airbrush_hardness_changes_falloff() {
        let mut hard = prepare(Tool::Brush, 12, 100);
        hard.brush_style = BrushStyle::Airbrush;
        hard.seed_rng(42);
        hard.draw_stroke_direct((90, 90), (90, 90), false);

        let mut soft = prepare(Tool::Brush, 12, 0);
        soft.brush_style = BrushStyle::Airbrush;
        soft.seed_rng(42);
        soft.draw_stroke_direct((90, 90), (90, 90), false);

        let hard_sum: u64 = hard
            .active_image()
            .data()
            .chunks_exact(4)
            .map(|p| p[3] as u64)
            .sum();
        let soft_sum: u64 = soft
            .active_image()
            .data()
            .chunks_exact(4)
            .map(|p| p[3] as u64)
            .sum();
        assert_ne!(hard.active_image(), soft.active_image());
        assert!(soft_sum < hard_sum);
    }

    #[test]
    fn right_button_swaps_outline_and_fill() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Rectangle), 12, 100);
        doc.fill_style = FillStyle::Solid;
        doc.update_shape_preview(ShapeKind::Rectangle, (45, 45), (130, 130), true, false);
        doc.commit_shape_preview();
        assert_eq!(doc.active_image().get_pixel(90, 90), doc.primary);
        assert_eq!(doc.active_image().get_pixel(45, 90), doc.secondary);
    }

    #[test]
    fn undo_and_redo_restore_exact_pixels() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Ellipse), 12, 0);
        let original = doc.active_image().clone();
        doc.update_shape_preview(ShapeKind::Ellipse, (40, 40), (130, 130), false, false);
        doc.commit_shape_preview();
        let drawn = doc.active_image().clone();
        assert_ne!(drawn, original);
        assert!(doc.undo());
        assert_eq!(doc.active_image(), &original);
        assert!(doc.redo());
        assert_eq!(doc.active_image(), &drawn);
    }

    #[test]
    fn flip_and_rotate_and_invert_affect_only_active_selection() {
        let mut doc = Document::new_blank(40, 40, Rgba::WHITE);
        let red = Rgba::rgb(255, 0, 0);
        let blue = Rgba::rgb(0, 0, 255);
        doc.active_image_mut().set_pixel(2, 2, blue);
        doc.active_image_mut().set_pixel(10, 12, red);

        doc.select_rect(Rect::new(10, 10, 10, 10));
        doc.flip_horizontal();
        doc.commit_selection();

        assert_eq!(doc.active_image().get_pixel(2, 2), blue);
        assert_eq!(doc.active_image().get_pixel(37, 2), Rgba::WHITE);
        assert_eq!(doc.active_image().get_pixel(19, 12), red);
        assert_eq!(doc.active_image().get_pixel(10, 12), Rgba::WHITE);

        doc.select_rect(Rect::new(10, 10, 10, 10));
        doc.flip_vertical();
        doc.commit_selection();
        assert_eq!(doc.active_image().get_pixel(2, 2), blue);
        assert_eq!(doc.active_image().get_pixel(19, 17), red);

        doc.select_rect(Rect::new(10, 10, 10, 10));
        doc.invert_colors();
        doc.commit_selection();
        assert_eq!(doc.active_image().get_pixel(2, 2), blue);
        assert_eq!(doc.active_image().get_pixel(19, 17), Rgba::rgb(0, 255, 255));
    }

    #[test]
    fn bucket_fill_fills_contiguous_region() {
        let mut doc = Document::new_blank(20, 20, Rgba::WHITE);
        for y in 0..20 {
            doc.active_image_mut().set_pixel(10, y, Rgba::BLACK);
        }
        doc.primary = Rgba::rgb(0, 200, 0);
        assert!(doc.bucket_fill_at(2, 2, false));
        assert_eq!(doc.active_image().get_pixel(0, 0), Rgba::rgb(0, 200, 0));
        assert_eq!(doc.active_image().get_pixel(15, 5), Rgba::WHITE);
    }

    #[test]
    fn bucket_fill_antialiased_triangle_eliminates_white_halo() {
        // Draw an anti-aliased black triangle on white canvas (exact user workflow)
        let mut doc = Document::new_blank(140, 140, Rgba::WHITE);
        doc.primary = Rgba::BLACK;
        doc.set_width(3);
        doc.antialias = true;
        doc.update_shape_preview(ShapeKind::Triangle, (20, 20), (120, 120), false, false);
        doc.commit_active_shape();

        // Fill interior with black using default tolerance (22%)
        assert!(doc.bucket_fill_at(70, 90, false));
        // Scan well inside the triangle bounding region: no bright white/gray halo should remain!
        let mut bright_interior = 0usize;
        for y in 40..118 {
            // Left and right inner boundaries of triangle (20,120)-(70,20)-(120,120)
            let t = (y - 20) as f32 / 100.0;
            let x_left = (70.0 - 50.0 * t).ceil() as u32 + 2;
            let x_right = (70.0 + 50.0 * t).floor() as u32 - 2;
            for x in x_left..=x_right {
                let p = doc.active_image().get_pixel(x, y);
                if p.r > 25 || p.g > 25 || p.b > 25 {
                    bright_interior += 1;
                }
            }
        }
        assert_eq!(
            bright_interior, 0,
            "expected zero bright anti-aliased halo pixels inside filled black triangle"
        );
        // Outside the triangle must still be pure white
        assert_eq!(doc.active_image().get_pixel(5, 5), Rgba::WHITE);
    }

    #[test]
    fn bucket_fill_antialiased_triangle_with_color_blends_edges_cleanly() {
        let mut doc = Document::new_blank(140, 140, Rgba::WHITE);
        doc.primary = Rgba::BLACK;
        doc.set_width(3);
        doc.antialias = true;
        doc.update_shape_preview(ShapeKind::Triangle, (20, 20), (120, 120), false, false);
        doc.commit_active_shape();

        doc.primary = Rgba::rgb(220, 20, 20);
        assert!(doc.bucket_fill_at(70, 90, false));

        // Center must be pure red, and no white/light-gray halo pixels (g > 40 & b > 40) inside!
        assert_eq!(doc.active_image().get_pixel(70, 90), Rgba::rgb(220, 20, 20));
        let mut white_halo = 0usize;
        for y in 40..118 {
            let t = (y - 20) as f32 / 100.0;
            let x_left = (70.0 - 50.0 * t).ceil() as u32 + 2;
            let x_right = (70.0 + 50.0 * t).floor() as u32 - 2;
            for x in x_left..=x_right {
                let p = doc.active_image().get_pixel(x, y);
                if p.g > 50 && p.b > 50 {
                    white_halo += 1;
                }
            }
        }
        assert_eq!(
            white_halo, 0,
            "expected zero white halo pixels inside red-filled black triangle"
        );
        assert_eq!(doc.active_image().get_pixel(5, 5), Rgba::WHITE);
    }

    #[test]
    fn rotate_selection_leaves_outside_pixels_intact_and_without_selection_rotates_canvas() {
        let mut doc = Document::new_blank(30, 20, Rgba::WHITE);
        let green = Rgba::rgb(0, 200, 0);
        let red = Rgba::rgb(220, 20, 20);
        doc.active_image_mut().set_pixel(1, 1, green);
        doc.active_image_mut().set_pixel(10, 5, red);

        doc.select_rect(Rect::new(10, 5, 10, 10));
        doc.rotate_cw(90);
        doc.commit_selection();
        assert_eq!((doc.width(), doc.height()), (30, 20));
        assert_eq!(doc.active_image().get_pixel(1, 1), green);
        assert_eq!(doc.active_image().get_pixel(19, 5), red);

        doc.rotate_cw(90);
        assert_eq!((doc.width(), doc.height()), (20, 30));
    }

    #[test]
    fn lasso_invert_transparent_selection_and_crop() {
        let mut doc = Document::new_blank(40, 40, Rgba::WHITE);
        doc.secondary = Rgba::WHITE;
        for y in 10..20 {
            for x in 10..20 {
                doc.active_image_mut()
                    .set_pixel(x, y, Rgba::rgb(10, 10, 200));
            }
        }
        doc.select_lasso(&[(8.0, 8.0), (22.0, 8.0), (22.0, 22.0), (8.0, 22.0)]);
        assert!(doc.has_selection());
        doc.transparent_selection = true;
        doc.move_selection(10, 0);
        doc.commit_selection();
        assert_eq!(doc.active_image().get_pixel(25, 15), Rgba::rgb(10, 10, 200));

        doc.select_rect(Rect::new(20, 10, 10, 10));
        assert!(doc.crop_to_selection());
        assert_eq!((doc.width(), doc.height()), (10, 10));
        assert_eq!(doc.active_image().get_pixel(5, 5), Rgba::rgb(10, 10, 200));
    }

    #[test]
    fn png_transparency_and_jpeg_flatten_roundtrip_and_32mp_limit() {
        let mut img = ImageBuffer::blank(16, 16, Rgba::TRANSPARENT);
        img.set_pixel(4, 4, Rgba::new(120, 40, 200, 180));
        assert!(img.has_transparency());

        let tmp = std::env::temp_dir();
        let png_path = tmp.join("linux_paint_rust_test.png");
        let jpg_path = tmp.join("linux_paint_rust_test.jpg");

        img.save_to_path(&png_path).unwrap();
        let loaded_png = ImageBuffer::load_from_path(&png_path).unwrap();
        assert_eq!(loaded_png.get_pixel(0, 0).a, 0);
        assert_eq!(loaded_png.get_pixel(4, 4), Rgba::new(120, 40, 200, 180));

        img.save_to_path(&jpg_path).unwrap();
        let loaded_jpg = ImageBuffer::load_from_path(&jpg_path).unwrap();
        assert!(!loaded_jpg.has_transparency());
        let bg_jpg = loaded_jpg.get_pixel(0, 0);
        assert!(bg_jpg.r > 240 && bg_jpg.g > 240 && bg_jpg.b > 240 && bg_jpg.a == 255);

        let bmp_path = tmp.join("linux_paint_rust_test.bmp");
        img.save_to_path(&bmp_path).unwrap();
        let loaded_bmp = ImageBuffer::load_from_path(&bmp_path).unwrap();
        assert!(!loaded_bmp.has_transparency());
        assert_eq!(loaded_bmp.get_pixel(0, 0), Rgba::WHITE);

        let _ = std::fs::remove_file(&png_path);
        let _ = std::fs::remove_file(&jpg_path);
        let _ = std::fs::remove_file(&bmp_path);

        assert!(ImageBuffer::new_filled(8000, 8000, Rgba::WHITE).is_err());
    }

    #[test]
    fn oval_speech_and_cloud_have_clean_hollow_interiors_without_fill() {
        for kind in [ShapeKind::OvalSpeech, ShapeKind::Cloud] {
            let mut hollow = prepare(Tool::Shape(kind), 3, 100);
            hollow.fill_style = FillStyle::None;
            hollow.update_shape_preview(kind, (20, 20), (160, 140), false, false);
            hollow.commit_shape_preview();
            assert_eq!(
                hollow.active_image().get_pixel(90, 62).a,
                0,
                "shape {:?} drew stray lines through hollow interior",
                kind
            );

            let mut filled = prepare(Tool::Shape(kind), 3, 100);
            filled.fill_style = FillStyle::Solid;
            filled.update_shape_preview(kind, (20, 20), (160, 140), false, false);
            filled.commit_shape_preview();
            assert_eq!(
                filled.active_image().get_pixel(90, 62),
                filled.secondary,
                "shape {:?} interior was not filled with secondary color",
                kind
            );
        }
    }

    #[test]
    fn curve_renders_cleanly_in_both_directions() {
        let mut ltr = prepare(Tool::Shape(ShapeKind::Curve), 4, 100);
        ltr.update_shape_preview(ShapeKind::Curve, (30, 90), (150, 90), false, false);
        ltr.commit_shape_preview();

        let mut rtl = prepare(Tool::Shape(ShapeKind::Curve), 4, 100);
        rtl.update_shape_preview(ShapeKind::Curve, (150, 90), (30, 90), false, false);
        rtl.commit_shape_preview();

        let ltr_count = ltr
            .active_image()
            .data()
            .chunks_exact(4)
            .filter(|p| p[3] > 0)
            .count();
        let rtl_count = rtl
            .active_image()
            .data()
            .chunks_exact(4)
            .filter(|p| p[3] > 0)
            .count();
        assert!(ltr_count > 100);
        assert!(rtl_count > 100);
        assert!((ltr_count as isize - rtl_count as isize).abs() < 40);
    }

    #[test]
    fn paste_expands_canvas_and_delete_clears_to_secondary_and_eraser_modes_work() {
        let mut doc = Document::new_blank(30, 30, Rgba::WHITE);
        doc.secondary = Rgba::rgb(250, 220, 100);

        let pasted = ImageBuffer::blank(50, 40, Rgba::rgb(40, 120, 210));
        doc.paste_image(pasted).unwrap();
        assert_eq!((doc.width(), doc.height()), (50, 40));
        assert!(doc.has_selection());
        doc.commit_selection();
        assert_eq!(doc.active_image().get_pixel(45, 35), Rgba::rgb(40, 120, 210));

        doc.select_rect(Rect::new(5, 5, 10, 10));
        assert!(doc.delete_selection());
        assert_eq!(doc.active_image().get_pixel(8, 8), doc.secondary);

        doc.tool = Tool::Eraser;
        doc.set_width(6);
        doc.set_hardness(100);
        doc.begin_stroke((30, 20), false);
        doc.end_stroke();
        assert_eq!(doc.active_image().get_pixel(30, 20), doc.secondary);

        doc.begin_stroke((30, 20), true);
        doc.end_stroke();
        assert_eq!(doc.active_image().get_pixel(30, 20).a, 0);
    }

    #[test]
    fn transparent_canvas_keeps_true_transparency_when_moving_or_deleting_selection() {
        let mut doc = Document::new_blank(80, 60, Rgba::TRANSPARENT);
        doc.primary = Rgba::BLACK;
        doc.secondary = Rgba::WHITE;
        for y in 15..25 {
            for x in 15..25 {
                doc.active_image_mut().set_pixel(x, y, Rgba::BLACK);
            }
        }
        // Select the drawing and move it right — the vacated area MUST stay transparent (a == 0), NOT white!
        doc.select_rect(Rect::new(12, 12, 16, 16));
        doc.move_selection(30, 0);
        doc.commit_selection();
        assert_eq!(doc.active_image().get_pixel(20, 20).a, 0);
        assert_eq!(doc.active_image().get_pixel(50, 20), Rgba::BLACK);

        // Deleting a selection on transparent canvas MUST also leave transparent (a == 0)
        doc.select_rect(Rect::new(45, 12, 16, 16));
        assert!(doc.delete_selection());
        assert_eq!(doc.active_image().get_pixel(50, 20).a, 0);

        // Left-click Eraser on transparent canvas MUST erase to transparent (a == 0)
        doc.active_image_mut().set_pixel(30, 30, Rgba::BLACK);
        doc.tool = Tool::Eraser;
        doc.set_width(8);
        doc.set_hardness(100);
        doc.begin_stroke((30, 30), false);
        doc.end_stroke();
        assert_eq!(doc.active_image().get_pixel(30, 30).a, 0);
    }

    #[test]
    fn stroke_opacity_scales_brush_eraser_and_shapes_without_mutating_color() {
        let mut doc = Document::new_blank(80, 80, Rgba::TRANSPARENT);
        doc.primary = Rgba::rgb(200, 40, 20);
        doc.tool = Tool::Brush;
        doc.set_width(10);
        doc.set_hardness(100);
        doc.set_opacity(50);
        doc.begin_stroke((20, 20), false);
        doc.end_stroke();
        let px = doc.active_image().get_pixel(20, 20);
        assert!(px.a > 100 && px.a < 155, "expected ~50% alpha, got {}", px.a);
        assert_eq!(doc.primary.a, 255);

        doc.tool = Tool::Shape(ShapeKind::Rectangle);
        doc.fill_style = FillStyle::Solid;
        doc.secondary = Rgba::rgb(20, 40, 200);
        doc.update_shape_preview(ShapeKind::Rectangle, (40, 40), (70, 70), false, false);
        doc.commit_shape_preview();
        let spx = doc.active_image().get_pixel(55, 55);
        assert!(
            spx.a > 100 && spx.a < 155,
            "expected ~50% shape alpha, got {}",
            spx.a
        );

        let mut solid = Document::new_blank(40, 40, Rgba::rgb(20, 180, 60));
        solid.tool = Tool::Eraser;
        solid.set_width(10);
        solid.set_hardness(100);
        solid.set_opacity(40);
        solid.begin_stroke((20, 20), true);
        solid.end_stroke();
        let epx = solid.active_image().get_pixel(20, 20);
        assert!(
            epx.a > 100 && epx.a < 200,
            "expected partial erase alpha, got {}",
            epx.a
        );
    }

    #[test]
    fn selection_resize_and_skew_operate_on_selection_or_full_canvas() {
        let mut doc = Document::new_blank(60, 60, Rgba::WHITE);
        let marker = Rgba::rgb(10, 200, 30);
        doc.active_image_mut().set_pixel(2, 2, marker);
        for y in 10..20 {
            for x in 10..20 {
                doc.active_image_mut()
                    .set_pixel(x, y, Rgba::rgb(220, 30, 30));
            }
        }

        doc.select_rect(Rect::new(10, 10, 10, 10));
        doc.resize_selection(Rect::new(10, 10, 20, 15)).unwrap();
        assert_eq!(
            doc.selection.as_ref().unwrap().bounds,
            Rect::new(10, 10, 20, 15)
        );

        doc.resize_and_skew(20, 15, 20.0, 0.0).unwrap();
        assert_eq!((doc.width(), doc.height()), (60, 60));
        assert!(doc.selection.as_ref().unwrap().bounds.w > 20);
        doc.commit_selection();
        assert_eq!(doc.active_image().get_pixel(2, 2), marker);

        doc.resize_and_skew(40, 40, 25.0, 0.0).unwrap();
        assert!(doc.width() > 40);
        assert_eq!(doc.height(), 40);
        assert!(doc.undo());
        assert_eq!((doc.width(), doc.height()), (60, 60));
    }

    #[test]
    fn all_ten_artistic_brushes_draw_distinct_strokes() {
        let mut results = Vec::new();
        for style in BrushStyle::ALL {
            let mut doc = Document::new_blank(120, 60, Rgba::TRANSPARENT);
            doc.tool = Tool::Brush;
            doc.brush_style = style;
            doc.primary = Rgba::rgb(20, 90, 210);
            doc.set_width(14);
            doc.set_hardness(100);
            doc.seed_rng(77);
            doc.begin_stroke((15, 30), false);
            doc.continue_stroke((15, 30), (105, 30), false);
            doc.end_stroke();
            let painted = doc
                .active_image()
                .data()
                .chunks_exact(4)
                .filter(|p| p[3] > 0)
                .count();
            assert!(
                painted > 20,
                "brush {:?} drew too few pixels ({})",
                style,
                painted
            );
            results.push((style, doc.active_image().clone()));
        }
        assert_eq!(results.len(), 10);
        let cal1 = &results
            .iter()
            .find(|(s, _)| *s == BrushStyle::Calligraphy1)
            .unwrap()
            .1;
        let cal2 = &results
            .iter()
            .find(|(s, _)| *s == BrushStyle::Calligraphy2)
            .unwrap()
            .1;
        assert_ne!(cal1, cal2);
        let round = &results
            .iter()
            .find(|(s, _)| *s == BrushStyle::Round)
            .unwrap()
            .1;
        let crayon = &results
            .iter()
            .find(|(s, _)| *s == BrushStyle::Crayon)
            .unwrap()
            .1;
        assert_ne!(round, crayon);
    }

    #[test]
    fn heart_lightning_and_textured_fills_render_properly() {
        for kind in [ShapeKind::Heart, ShapeKind::Lightning] {
            let mut doc = prepare(Tool::Shape(kind), 4, 100);
            doc.fill_style = FillStyle::Solid;
            doc.update_shape_preview(kind, (25, 25), (155, 155), false, false);
            doc.commit_active_shape();
            let painted = doc
                .active_image()
                .data()
                .chunks_exact(4)
                .filter(|p| p[3] > 0)
                .count();
            assert!(
                painted > 1500,
                "shape {:?} rendered too few pixels ({})",
                kind,
                painted
            );
        }

        let mut solid = prepare(Tool::Shape(ShapeKind::Rectangle), 4, 100);
        solid.fill_style = FillStyle::Solid;
        solid.update_shape_preview(ShapeKind::Rectangle, (20, 20), (120, 120), false, false);
        solid.commit_active_shape();

        let mut crayon = prepare(Tool::Shape(ShapeKind::Rectangle), 4, 100);
        crayon.fill_style = FillStyle::Crayon;
        crayon.update_shape_preview(ShapeKind::Rectangle, (20, 20), (120, 120), false, false);
        crayon.commit_active_shape();

        assert_ne!(solid.active_image(), crayon.active_image());
    }

    #[test]
    fn active_shape_live_restyle_move_resize_and_cancel() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Rectangle), 4, 100);
        doc.fill_style = FillStyle::Solid;
        doc.update_shape_preview(ShapeKind::Rectangle, (20, 20), (80, 80), false, false);
        assert!(doc.has_active_shape());
        doc.secondary = Rgba::rgb(10, 220, 40);
        if let Some(s) = &mut doc.active_shape {
            s.translate(20, 10);
        }
        doc.refresh_active_shape();
        doc.commit_active_shape();
        assert!(!doc.has_active_shape());
        assert_eq!(doc.active_image().get_pixel(70, 60), Rgba::rgb(10, 220, 40));

        let snap = doc.active_image().clone();
        doc.update_shape_preview(ShapeKind::Heart, (10, 10), (140, 140), false, false);
        doc.cancel_active_shape();
        assert!(!doc.has_active_shape());
        assert_eq!(doc.active_image(), &snap);
    }

    #[test]
    fn three_step_curve_and_multiclick_polygon_workflow() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Curve), 4, 100);
        doc.curve_begin_or_step((20, 90), false, false);
        doc.curve_drag((160, 90), false);
        doc.curve_release();
        assert_eq!(doc.active_shape.as_ref().unwrap().curve_stage, 1);

        doc.curve_begin_or_step((60, 20), false, false);
        doc.curve_drag((60, 15), false);
        doc.curve_release();
        assert_eq!(doc.active_shape.as_ref().unwrap().curve_stage, 2);

        doc.curve_begin_or_step((120, 160), false, false);
        doc.curve_drag((120, 165), false);
        doc.curve_release();
        assert_eq!(doc.active_shape.as_ref().unwrap().curve_stage, 3);
        doc.commit_active_shape();
        let curve_px = doc
            .active_image()
            .data()
            .chunks_exact(4)
            .filter(|p| p[3] > 0)
            .count();
        assert!(curve_px > 200);

        let mut pdoc = prepare(Tool::Shape(ShapeKind::Polygon), 3, 100);
        pdoc.fill_style = FillStyle::Solid;
        assert!(!pdoc.polygon_begin_or_add((30, 30), false));
        pdoc.polygon_drag((140, 30));
        assert!(!pdoc.polygon_begin_or_add((90, 140), false));
        assert!(pdoc.polygon_begin_or_add((32, 31), false));
        assert!(pdoc.active_shape.as_ref().unwrap().polygon_closed);
        pdoc.commit_active_shape();
        assert_eq!(pdoc.active_image().get_pixel(85, 70), pdoc.secondary);
    }

    #[test]
    fn multilayer_compositing_blend_modes_reorder_merge_and_undo() {
        let mut doc = Document::new_blank(40, 40, Rgba::rgb(200, 100, 50));
        let top = doc.add_layer(Some("Overlay".into()));
        assert_eq!(top, 1);
        assert_eq!(doc.layers.len(), 2);

        // Paint blue on top layer at (10, 10)
        doc.active_image_mut()
            .set_pixel(10, 10, Rgba::rgb(0, 0, 255));
        assert_eq!(doc.composite().get_pixel(10, 10), Rgba::rgb(0, 0, 255));
        // Background pixel at (5, 5) still shines through transparent top layer
        assert_eq!(doc.composite().get_pixel(5, 5), Rgba::rgb(200, 100, 50));

        // 50% opacity blends top blue (0,0,255) over bottom orange (200,100,50) -> ~(100, 50, 153)
        doc.set_layer_opacity(1, 50);
        let blended = doc.composite().get_pixel(10, 10);
        assert!(blended.r > 90 && blended.r < 110 && blended.b > 145 && blended.b < 160);

        // Multiply blend mode at 100% opacity
        doc.set_layer_opacity(1, 100);
        doc.set_layer_blend_mode(1, BlendMode::Multiply);
        let mult = doc.composite().get_pixel(10, 10);
        assert_eq!(mult, Rgba::rgb(0, 0, 50));

        // Visibility off hides top layer cleanly
        doc.set_layer_visible(1, false);
        assert_eq!(doc.composite().get_pixel(10, 10), Rgba::rgb(200, 100, 50));
        doc.set_layer_visible(1, true);

        // Merge down collapses back to 1 layer and Undo restores 2 layers!
        assert!(doc.merge_layer_down(1));
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.active_image().get_pixel(10, 10), Rgba::rgb(0, 0, 50));
        assert!(doc.undo());
        assert_eq!(doc.layers.len(), 2);
        assert_eq!(doc.layers[1].name, "Overlay");
        assert_eq!(doc.layers[1].blend_mode, BlendMode::Multiply);
    }

    #[test]
    fn openraster_ora_roundtrip_preserves_layers_names_opacity_visibility_and_blend() {
        let mut doc = Document::new_blank(48, 36, Rgba::rgb(240, 240, 240));
        doc.rename_layer(0, "Base & BG".into());
        doc.add_layer(Some("Sketch <1>".into()));
        doc.active_image_mut()
            .set_pixel(12, 8, Rgba::new(220, 40, 60, 200));
        doc.set_layer_opacity(1, 75);
        doc.set_layer_blend_mode(1, BlendMode::Screen);

        doc.add_layer(Some("Hidden Notes".into()));
        doc.active_image_mut()
            .set_pixel(4, 4, Rgba::rgb(10, 20, 30));
        doc.set_layer_visible(2, false);

        let expected_flat = doc.flatten_visible();
        let tmp = std::env::temp_dir().join("linux_paint_roundtrip_test.ora");
        doc.save_file(&tmp).unwrap();

        let mut loaded = Document::default();
        loaded.load_file(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!((loaded.width(), loaded.height()), (48, 36));
        assert_eq!(loaded.layers.len(), 3);
        assert_eq!(loaded.layers[0].name, "Base & BG");
        assert_eq!(loaded.layers[1].name, "Sketch <1>");
        assert_eq!(loaded.layers[1].opacity, 75);
        assert_eq!(loaded.layers[1].blend_mode, BlendMode::Screen);
        assert_eq!(
            loaded.layers[1].image.get_pixel(12, 8),
            Rgba::new(220, 40, 60, 200)
        );
        assert_eq!(loaded.layers[2].name, "Hidden Notes");
        assert!(!loaded.layers[2].visible);
        assert_eq!(loaded.flatten_visible(), expected_flat);
    }

    #[test]
    fn all_blend_modes_produce_expected_composited_rgb() {
        // Test Normal, Multiply, Screen, Overlay deterministically on solid mid-tones
        let base = Rgba::rgb(128, 64, 192);
        let top = Rgba::rgb(128, 128, 128);
        let mut results = Vec::new();
        for mode in BlendMode::ALL {
            let mut doc = Document::new_blank(8, 8, base);
            let idx = doc.add_layer(Some("Top".into()));
            doc.active_image_mut().set_pixel(2, 2, top);
            doc.set_layer_blend_mode(idx, mode);
            results.push((mode, doc.composite().get_pixel(2, 2)));
        }
        let get = |m: BlendMode| results.iter().find(|(k, _)| *k == m).unwrap().1;
        assert_eq!(get(BlendMode::Normal), top);
        // Multiply darkens mid-gray over mid-tone
        assert!(get(BlendMode::Multiply).r < 80);
        // Screen lightens mid-gray over mid-tone
        assert!(get(BlendMode::Screen).r > 180);
        // Overlay darkens dark channels (< 0.5) and brightens bright channels (> 0.5)
        assert!(get(BlendMode::Overlay).g < 70);
        assert!(get(BlendMode::Overlay).b > 180);
    }

    #[test]
    fn layer_reorder_duplicate_remove_flatten_and_undo_redo() {
        let mut doc = Document::new_blank(24, 24, Rgba::WHITE);
        let l1 = doc.add_layer(Some("Red".into()));
        doc.active_image_mut().set_pixel(4, 4, Rgba::rgb(255, 0, 0));
        let l2 = doc.add_layer(Some("Blue".into()));
        doc.active_image_mut().set_pixel(4, 4, Rgba::rgb(0, 0, 255));
        assert_eq!((l1, l2), (1, 2));
        assert_eq!(doc.composite().get_pixel(4, 4), Rgba::rgb(0, 0, 255));

        // Move Red above Blue -> Red wins at (4,4)
        assert!(doc.move_layer_up(1));
        assert_eq!(doc.composite().get_pixel(4, 4), Rgba::rgb(255, 0, 0));

        // Move Red back down -> Blue wins again
        assert!(doc.move_layer_down(2));
        assert_eq!(doc.composite().get_pixel(4, 4), Rgba::rgb(0, 0, 255));

        // Duplicate top layer -> 4 layers
        let dup = doc.duplicate_layer(2).unwrap();
        assert_eq!(dup, 3);
        assert_eq!(doc.layers.len(), 4);

        // Remove layer -> 3 layers; cannot remove last remaining layer
        assert!(doc.remove_layer(3));
        assert_eq!(doc.layers.len(), 3);

        // Flatten -> 1 layer, then Undo restores 3 layers, Redo flattens again
        doc.flatten_layers();
        assert_eq!(doc.layers.len(), 1);
        assert!(!doc.remove_layer(0));
        assert!(doc.undo());
        assert_eq!(doc.layers.len(), 3);
        assert!(doc.redo());
        assert_eq!(doc.layers.len(), 1);
    }

    #[test]
    fn multilayer_transforms_keep_all_layers_aligned() {
        let mut doc = Document::new_blank(30, 20, Rgba::WHITE);
        doc.add_layer(Some("Marks".into()));
        doc.active_image_mut().set_pixel(2, 3, Rgba::rgb(255, 0, 0));

        // Rotate 90 CW rotates BOTH layers to 20x30
        doc.rotate_cw(90);
        assert_eq!((doc.width(), doc.height()), (20, 30));
        assert_eq!((doc.layers[0].image.width(), doc.layers[0].image.height()), (20, 30));
        assert_eq!((doc.layers[1].image.width(), doc.layers[1].image.height()), (20, 30));

        // Resize scales BOTH layers
        doc.resize_document(40, 60, true).unwrap();
        assert_eq!((doc.layers[0].image.width(), doc.layers[0].image.height()), (40, 60));
        assert_eq!((doc.layers[1].image.width(), doc.layers[1].image.height()), (40, 60));

        // Crop crops BOTH layers
        doc.select_rect(Rect::new(5, 5, 16, 12));
        assert!(doc.crop_to_selection());
        assert_eq!((doc.layers[0].image.width(), doc.layers[0].image.height()), (16, 12));
        assert_eq!((doc.layers[1].image.width(), doc.layers[1].image.height()), (16, 12));
    }

    #[test]
    fn select_from_mask_lifts_and_moves_arbitrary_object() {
        let mut doc = Document::new_blank(40, 40, Rgba::WHITE);
        let red = Rgba::rgb(220, 30, 30);
        let mut mask = vec![0u8; 40 * 40];
        for y in 10..20 {
            for x in 10..20 {
                doc.active_image_mut().set_pixel(x, y, red);
                mask[y as usize * 40 + x as usize] = 255;
            }
        }
        assert!(doc.select_from_mask(&mask));
        assert!(doc.has_selection());
        assert_eq!(doc.selection.as_ref().unwrap().bounds, Rect::new(10, 10, 10, 10));

        doc.move_selection(12, 5);
        doc.commit_selection();
        assert_eq!(doc.active_image().get_pixel(25, 18), red);
        assert_eq!(doc.active_image().get_pixel(12, 12), Rgba::WHITE);
    }

    #[test]
    fn active_shape_resize_from_remaps_bounds_and_blit_undo_works() {
        let mut doc = Document::new_blank(100, 100, Rgba::WHITE);
        doc.primary = Rgba::rgb(10, 20, 200);
        doc.fill_style = FillStyle::Solid;
        doc.secondary = Rgba::rgb(200, 220, 10);
        doc.update_shape_preview(ShapeKind::Rectangle, (10, 10), (40, 40), false, false);
        let orig = doc.active_shape.clone().unwrap();
        let mut resized = orig.clone();
        resized.resize_from(&orig, Rect::new(20, 20, 60, 50));
        assert_eq!(resized.bounds(), Rect::new(20, 20, 60, 50));
        doc.active_shape = Some(resized);
        doc.refresh_active_shape();
        doc.commit_active_shape();
        assert_eq!(doc.active_image().get_pixel(50, 45), doc.secondary);

        // Blit onto active layer + replace active layer both support Undo/Redo
        let overlay = ImageBuffer::blank(10, 10, Rgba::rgb(5, 240, 5));
        doc.blit_onto_active_layer(&overlay, 2, 2);
        assert_eq!(doc.active_image().get_pixel(4, 4), Rgba::rgb(5, 240, 5));
        assert!(doc.undo());
        assert_eq!(doc.active_image().get_pixel(4, 4), Rgba::WHITE);

        let replacement = ImageBuffer::blank(100, 100, Rgba::rgb(33, 44, 55));
        doc.replace_active_layer_image(replacement);
        assert_eq!(doc.active_image().get_pixel(0, 0), Rgba::rgb(33, 44, 55));
        assert!(doc.undo());
        assert_eq!(doc.active_image().get_pixel(0, 0), Rgba::WHITE);
    }

    #[test]
    fn resize_canvas_rect_expands_from_top_left_and_shifts_all_layers() {
        let mut doc = Document::new_blank(20, 20, Rgba::WHITE);
        let red = Rgba::rgb(255, 0, 0);
        doc.active_image_mut().set_pixel(5, 6, red);
        doc.add_layer(Some("Top".into()));
        let blue = Rgba::rgb(0, 0, 255);
        doc.active_image_mut().set_pixel(10, 12, blue);

        // Expand 10px to the left and 8px to the top -> new size 30x28
        doc.resize_canvas_rect(Rect::new(-10, -8, 30, 28)).unwrap();
        assert_eq!((doc.width(), doc.height()), (30, 28));
        assert_eq!(doc.layers[0].image.get_pixel(15, 14), red);
        assert_eq!(doc.layers[1].image.get_pixel(20, 20), blue);
        assert_eq!(doc.layers[1].image.get_pixel(2, 2).a, 0);
        assert!(doc.undo());
        assert_eq!((doc.width(), doc.height()), (20, 20));
    }
}
