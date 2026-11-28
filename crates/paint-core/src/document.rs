use std::path::{Path, PathBuf};

use crate::brushes::{draw_stroke, SprayRng, StrokeParams};
use crate::color::Rgba;
use crate::flood_fill::fill_region;
use crate::history::History;
use crate::image_buf::{validate_dimensions, ImageBuffer, ImageError};
use crate::selection::{Rect, Selection, SelectionMode};
use crate::shapes::{render_shape_layer, ShapeParams};
use crate::tools::{BrushStyle, EraserShape, OutlineStyle, ShapeKind, Tool};

/// Complete editor document model, independent of GTK/GUI.
#[derive(Debug, Clone)]
pub struct Document {
    pub image: ImageBuffer,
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
    pub outline_style: OutlineStyle,
    pub shape_fill: bool,
    pub bucket_fill: bool,
    pub antialias: bool,

    // Selection & non-destructive shape preview
    pub selection_mode: SelectionMode,
    pub transparent_selection: bool,
    pub selection: Option<Selection>,
    pub preview_layer: Option<(i32, i32, ImageBuffer)>,

    // Active stroke dirty tracking for compact undo patches
    stroke_before: Option<ImageBuffer>,
    stroke_dirty: Option<Rect>,
    rng: SprayRng,
}

impl Default for Document {
    fn default() -> Self {
        Self::new_blank(354, 408, Rgba::WHITE)
    }
}

impl Document {
    pub fn new_blank(width: u32, height: u32, fill: Rgba) -> Self {
        Self {
            image: ImageBuffer::blank(width, height, fill),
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
            outline_style: OutlineStyle::Solid,
            shape_fill: false,
            bucket_fill: true,
            antialias: true,
            selection_mode: SelectionMode::Rect,
            transparent_selection: false,
            selection: None,
            preview_layer: None,
            stroke_before: None,
            stroke_dirty: None,
            rng: SprayRng::new(0x51a7_2026_beef_cafe),
        }
    }

    pub fn seed_rng(&mut self, seed: u64) {
        self.rng = SprayRng::new(seed);
    }

    pub fn width(&self) -> u32 {
        self.image.width()
    }

    pub fn height(&self) -> u32 {
        self.image.height()
    }

    pub fn set_width(&mut self, width: u32) {
        self.stroke_width = width.clamp(1, 200);
    }

    pub fn set_hardness(&mut self, hardness: u8) {
        self.hardness = hardness.min(100);
    }

    pub fn has_selection(&self) -> bool {
        self.selection.as_ref().is_some_and(|s| !s.is_empty())
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
            || self
                .selection
                .as_ref()
                .is_some_and(|s| s.floating.is_some())
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Begins a freehand stroke (pencil / brush / eraser).
    pub fn begin_stroke(&mut self, pt: (i32, i32), right_button: bool) {
        self.commit_selection();
        self.stroke_before = Some(self.image.clone());
        self.stroke_dirty = None;
        self.continue_stroke(pt, pt, right_button);
    }

    /// Continues a freehand stroke from `a` to `b`.
    pub fn continue_stroke(&mut self, a: (i32, i32), b: (i32, i32), right_button: bool) {
        let params = StrokeParams {
            tool: self.tool,
            brush_style: self.brush_style,
            eraser_shape: self.eraser_shape,
            primary: self.primary,
            secondary: self.secondary,
            right_button,
            width: self.stroke_width,
            hardness: self.hardness,
        };
        if let Some(dirty) = draw_stroke(&mut self.image, a, b, params, &mut self.rng) {
            self.stroke_dirty = Some(match self.stroke_dirty {
                Some(prev) => prev.union(dirty),
                None => dirty,
            });
            self.dirty = true;
        }
    }

    /// Finalizes a freehand stroke, recording a compact dirty-rect patch in Undo history.
    pub fn end_stroke(&mut self) {
        let Some(before_full) = self.stroke_before.take() else {
            return;
        };
        if let Some(rect) = self.stroke_dirty.take() {
            if let Ok(patch) = before_full.crop(rect) {
                self.history.push_patch(rect, patch);
            } else {
                self.history.push_full(before_full);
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
        };
        if draw_stroke(&mut self.image, a, b, params, &mut self.rng).is_some() {
            self.dirty = true;
        }
    }

    /// Updates the non-destructive live preview for a shape drag (fast — zero full-canvas copy!).
    pub fn update_shape_preview(
        &mut self,
        kind: ShapeKind,
        start: (i32, i32),
        end: (i32, i32),
        right_button: bool,
        shift: bool,
    ) {
        let (outline_color, fill_color) = if right_button {
            (self.secondary, self.primary)
        } else {
            (self.primary, self.secondary)
        };
        let params = ShapeParams {
            kind,
            start,
            end,
            shift,
            outline_style: self.outline_style,
            fill: self.shape_fill,
            outline_color,
            fill_color,
            stroke_width: self.stroke_width,
            hardness: self.hardness,
            antialias: self.antialias,
        };
        self.preview_layer = render_shape_layer(self.image.rect(), params);
    }

    /// Commits the current shape preview layer onto `self.image` with a compact undo patch.
    pub fn commit_shape_preview(&mut self) {
        let Some((ox, oy, layer)) = self.preview_layer.take() else {
            return;
        };
        let layer_rect = Rect::new(ox, oy, layer.width() as i32, layer.height() as i32);
        let Some(clipped) = layer_rect.intersect(self.image.rect()) else {
            return;
        };
        if let Ok(before_patch) = self.image.crop(clipped) {
            self.history.push_patch(clipped, before_patch);
        } else {
            self.history.push_full(self.image.clone());
        }
        self.image.blit_over(&layer, ox, oy);
        self.dirty = true;
    }

    pub fn cancel_shape_preview(&mut self) {
        self.preview_layer = None;
    }

    /// Bucket flood-fill at `(x, y)`.
    pub fn bucket_fill_at(&mut self, x: i32, y: i32, right_button: bool) -> bool {
        if !self.bucket_fill {
            return false;
        }
        self.commit_selection();
        let color = if right_button {
            self.secondary
        } else {
            self.primary
        };
        let snapshot = self.image.clone();
        if fill_region(&mut self.image, x, y, color) {
            self.history.push_full(snapshot);
            self.dirty = true;
            true
        } else {
            false
        }
    }

    /// Composites canvas + floating selection + shape preview into a single image.
    pub fn composite(&self) -> ImageBuffer {
        let mut out = self.image.clone();
        if let Some(sel) = &self.selection
            && let Some(flt) = sel.floating_image(self.transparent_selection, self.secondary)
        {
            out.blit_over(&flt, sel.bounds.x, sel.bounds.y);
        }
        if let Some((ox, oy, layer)) = &self.preview_layer {
            out.blit_over(layer, *ox, *oy);
        }
        out
    }

    pub fn set_image(&mut self, image: ImageBuffer, remember: bool) {
        self.commit_selection();
        self.preview_layer = None;
        if remember {
            self.history.push_full(self.image.clone());
        } else {
            self.history.clear();
        }
        self.image = image;
        self.selection = None;
        if remember {
            self.dirty = true;
        }
    }

    pub fn undo(&mut self) -> bool {
        self.preview_layer = None;
        self.stroke_before = None;
        self.stroke_dirty = None;
        self.commit_selection();
        if self.history.undo(&mut self.image) {
            self.selection = None;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        self.preview_layer = None;
        self.commit_selection();
        if self.history.redo(&mut self.image) {
            self.selection = None;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    // --- Selection operations ---

    pub fn select_rect(&mut self, rect: Rect) {
        self.commit_selection();
        if let Some(clipped) = rect.intersect(self.image.rect()) {
            self.selection = Some(Selection::rectangular(clipped));
        }
    }

    pub fn select_lasso(&mut self, points: &[(f32, f32)]) {
        self.commit_selection();
        self.selection = Selection::from_lasso(points, self.image.rect());
    }

    pub fn select_all(&mut self) {
        self.commit_selection();
        self.tool = Tool::Select;
        self.selection = Some(Selection::rectangular(self.image.rect()));
    }

    pub fn lift_selection(&mut self) {
        if let Some(sel) = &mut self.selection
            && sel.floating.is_none()
            && !sel.is_empty()
        {
            self.history.push_full(self.image.clone());
            sel.lift(&mut self.image, self.secondary);
            self.dirty = true;
        }
    }

    pub fn commit_selection(&mut self) {
        if let Some(sel) = self.selection.take()
            && let Some(flt) = sel.floating_image(self.transparent_selection, self.secondary)
        {
            self.image.blit_over(&flt, sel.bounds.x, sel.bounds.y);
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
        if sel.floating.is_none() {
            self.history.push_full(self.image.clone());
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
                    if inside && self.image.in_bounds(cx, cy) {
                        self.image.set_pixel(cx as u32, cy as u32, self.secondary);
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
        // Commit floating pixels first, matching MS Paint
        let prev = self.selection.take().unwrap();
        if let Some(flt) = prev.floating_image(self.transparent_selection, self.secondary) {
            self.image.blit_over(&flt, prev.bounds.x, prev.bounds.y);
            self.dirty = true;
        }
        let w = self.image.width() as usize;
        let h = self.image.height() as usize;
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
                bounds: self.image.rect(),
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
            if let Ok(cropped) = self.image.crop(sel.bounds) {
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
        self.image.clone()
    }

    pub fn paste_image(&mut self, source: ImageBuffer) -> Result<(), ImageError> {
        let new_w = source.width().max(self.image.width());
        let new_h = source.height().max(self.image.height());
        validate_dimensions(new_w, new_h)?;

        self.commit_selection();
        self.history.push_full(self.image.clone());
        if new_w != self.image.width() || new_h != self.image.height() {
            self.image = self.image.resize_canvas(new_w, new_h, self.secondary)?;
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
        let Some(clipped) = sel.bounds.intersect(self.image.rect()) else {
            return false;
        };
        let comp = self.composite();
        if let Ok(cropped) = comp.crop(clipped) {
            self.set_image(cropped, true);
            true
        } else {
            false
        }
    }

    // --- Transforms (BUG FIX: apply to active selection if present, otherwise full canvas!) ---

    pub fn flip_horizontal(&mut self) {
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                sel.flip_horizontal();
                self.dirty = true;
            }
        } else {
            let flipped = self.image.flip_horizontal();
            self.set_image(flipped, true);
        }
    }

    pub fn flip_vertical(&mut self) {
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                sel.flip_vertical();
                self.dirty = true;
            }
        } else {
            let flipped = self.image.flip_vertical();
            self.set_image(flipped, true);
        }
    }

    pub fn rotate_cw(&mut self, degrees: u16) {
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                sel.rotate_cw(degrees);
                self.dirty = true;
            }
        } else {
            let rotated = match degrees % 360 {
                90 => self.image.rotate_90_cw(),
                180 => self.image.rotate_180(),
                270 => self.image.rotate_270_cw(),
                _ => return,
            };
            self.set_image(rotated, true);
        }
    }

    pub fn invert_colors(&mut self) {
        if self.has_selection() {
            self.lift_selection();
            if let Some(sel) = &mut self.selection {
                sel.invert_rgb();
                self.dirty = true;
            }
        } else {
            let mut inverted = self.image.clone();
            inverted.invert_rgb();
            self.set_image(inverted, true);
        }
    }

    pub fn resize_document(&mut self, width: u32, height: u32, scale: bool) -> Result<(), ImageError> {
        validate_dimensions(width, height)?;
        self.commit_selection();
        let next = if scale {
            self.image.resize_scaled(width, height)?
        } else {
            self.image.resize_canvas(width, height, self.secondary)?
        };
        self.set_image(next, true);
        Ok(())
    }

    pub fn clear(&mut self, color: Rgba) {
        let blank = ImageBuffer::blank(self.image.width(), self.image.height(), color);
        self.set_image(blank, true);
    }

    pub fn load_file(&mut self, path: &Path) -> Result<(), ImageError> {
        let img = ImageBuffer::load_from_path(path)?;
        self.set_image(img, false);
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    pub fn save_file(&mut self, path: &Path) -> Result<(), ImageError> {
        self.commit_selection();
        self.image.save_to_path(path)?;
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
        doc.shape_fill = false;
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
                .filter(|&y| doc.image.get_pixel(90, y).a > 0)
                .count();
            footprints.push(count);
        }
        assert_eq!(footprints, vec![1, 8, 20]);

        let mut images = Vec::new();
        for style in [BrushStyle::Round, BrushStyle::Square, BrushStyle::Airbrush] {
            let mut doc = prepare(Tool::Pencil, 12, 100);
            doc.brush_style = style;
            doc.draw_stroke_direct((90, 90), (90, 90), false);
            images.push(doc.image);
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

        let hard_max = hard.image.data().chunks_exact(4).map(|p| p[3]).max().unwrap();
        let soft_max = soft.image.data().chunks_exact(4).map(|p| p[3]).max().unwrap();
        assert_eq!(hard_max, 255);
        assert!(soft_max < 255 && soft_max > 0);
        assert_ne!(hard.image, soft.image);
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

            assert_ne!(hard.image, soft.image, "shape {:?} ignored hardness", kind);
            let has_partial_alpha = soft
                .image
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
        doc.image.set_pixel(5, 5, yellow);
        doc.update_shape_preview(ShapeKind::Rectangle, (45, 45), (130, 130), false, false);
        doc.commit_shape_preview();

        assert_eq!(doc.image.get_pixel(5, 5), yellow);
        let edge = doc.image.get_pixel(90, 40);
        assert!(edge.a > 0 && edge.a < 255);
        assert_eq!((edge.r, edge.g, edge.b), (172, 32, 128));
    }

    #[test]
    fn feather_does_not_create_edge_at_canvas_boundary() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Rectangle), 12, 0);
        doc.shape_fill = true;
        doc.outline_style = OutlineStyle::None;
        doc.update_shape_preview(ShapeKind::Rectangle, (-40, -40), (220, 220), false, false);
        doc.commit_shape_preview();
        assert_eq!(doc.image.get_pixel(0, 0), doc.secondary);
        assert_eq!(doc.image.get_pixel(179, 179), doc.secondary);
    }

    #[test]
    fn soft_eraser_has_alpha_falloff() {
        let mut doc = Document::new_blank(100, 100, Rgba::rgb(255, 0, 0));
        doc.tool = Tool::Eraser;
        doc.eraser_shape = EraserShape::Round;
        doc.set_width(30);
        doc.set_hardness(0);
        doc.draw_stroke_direct((50, 50), (50, 50), true);
        assert!(doc.image.get_pixel(50, 50).a < 30);
        assert!(doc.image.get_pixel(60, 50).a > 100);
        assert_eq!(doc.image.get_pixel(70, 50).a, 255);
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

        let hard_sum: u64 = hard.image.data().chunks_exact(4).map(|p| p[3] as u64).sum();
        let soft_sum: u64 = soft.image.data().chunks_exact(4).map(|p| p[3] as u64).sum();
        assert_ne!(hard.image, soft.image);
        assert!(soft_sum < hard_sum);
    }

    #[test]
    fn right_button_swaps_outline_and_fill() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Rectangle), 12, 100);
        doc.shape_fill = true;
        doc.update_shape_preview(ShapeKind::Rectangle, (45, 45), (130, 130), true, false);
        doc.commit_shape_preview();
        assert_eq!(doc.image.get_pixel(90, 90), doc.primary);
        assert_eq!(doc.image.get_pixel(45, 90), doc.secondary);
    }

    #[test]
    fn undo_and_redo_restore_exact_pixels() {
        let mut doc = prepare(Tool::Shape(ShapeKind::Ellipse), 12, 0);
        let original = doc.image.clone();
        doc.update_shape_preview(ShapeKind::Ellipse, (40, 40), (130, 130), false, false);
        doc.commit_shape_preview();
        let drawn = doc.image.clone();
        assert_ne!(drawn, original);
        assert!(doc.undo());
        assert_eq!(doc.image, original);
        assert!(doc.redo());
        assert_eq!(doc.image, drawn);
    }

    #[test]
    fn flip_and_rotate_and_invert_affect_only_active_selection() {
        let mut doc = Document::new_blank(40, 40, Rgba::WHITE);
        let red = Rgba::rgb(255, 0, 0);
        let blue = Rgba::rgb(0, 0, 255);
        // Outside selection marker at (2, 2)
        doc.image.set_pixel(2, 2, blue);
        // Inside selection (10..20, 10..20): paint left side red
        doc.image.set_pixel(10, 12, red);

        doc.select_rect(Rect::new(10, 10, 10, 10));
        doc.flip_horizontal();
        doc.commit_selection();

        // Outside pixel must be untouched!
        assert_eq!(doc.image.get_pixel(2, 2), blue);
        assert_eq!(doc.image.get_pixel(37, 2), Rgba::WHITE);
        // Inside pixel should have mirrored from x=10 to x=19
        assert_eq!(doc.image.get_pixel(19, 12), red);
        assert_eq!(doc.image.get_pixel(10, 12), Rgba::WHITE);

        // Now flip vertically only inside selection
        doc.select_rect(Rect::new(10, 10, 10, 10));
        doc.flip_vertical();
        doc.commit_selection();
        assert_eq!(doc.image.get_pixel(2, 2), blue);
        assert_eq!(doc.image.get_pixel(19, 17), red);

        // Now invert colors only inside selection
        doc.select_rect(Rect::new(10, 10, 10, 10));
        doc.invert_colors();
        doc.commit_selection();
        assert_eq!(doc.image.get_pixel(2, 2), blue);
        assert_eq!(doc.image.get_pixel(19, 17), Rgba::rgb(0, 255, 255));
    }

    #[test]
    fn bucket_fill_fills_contiguous_region() {
        let mut doc = Document::new_blank(20, 20, Rgba::WHITE);
        for y in 0..20 {
            doc.image.set_pixel(10, y, Rgba::BLACK);
        }
        doc.primary = Rgba::rgb(0, 200, 0);
        assert!(doc.bucket_fill_at(2, 2, false));
        assert_eq!(doc.image.get_pixel(0, 0), Rgba::rgb(0, 200, 0));
        assert_eq!(doc.image.get_pixel(15, 5), Rgba::WHITE);
    }

    #[test]
    fn rotate_selection_leaves_outside_pixels_intact_and_without_selection_rotates_canvas() {
        let mut doc = Document::new_blank(30, 20, Rgba::WHITE);
        let green = Rgba::rgb(0, 200, 0);
        let red = Rgba::rgb(220, 20, 20);
        doc.image.set_pixel(1, 1, green);
        doc.image.set_pixel(10, 5, red);

        // Rotate only 10x10 selection by 90° CW -> canvas remains 30x20, outside pixel untouched
        doc.select_rect(Rect::new(10, 5, 10, 10));
        doc.rotate_cw(90);
        doc.commit_selection();
        assert_eq!((doc.width(), doc.height()), (30, 20));
        assert_eq!(doc.image.get_pixel(1, 1), green);
        // Top-left (0,0) of 10x10 selection moves to top-right (9,0) => (19, 5)
        assert_eq!(doc.image.get_pixel(19, 5), red);

        // Without selection, rotate 90° CW swaps canvas dimensions to 20x30
        doc.rotate_cw(90);
        assert_eq!((doc.width(), doc.height()), (20, 30));
    }

    #[test]
    fn lasso_invert_transparent_selection_and_crop() {
        let mut doc = Document::new_blank(40, 40, Rgba::WHITE);
        doc.secondary = Rgba::WHITE;
        for y in 10..20 {
            for x in 10..20 {
                doc.image.set_pixel(x, y, Rgba::rgb(10, 10, 200));
            }
        }
        doc.select_lasso(&[(8.0, 8.0), (22.0, 8.0), (22.0, 22.0), (8.0, 22.0)]);
        assert!(doc.has_selection());
        doc.transparent_selection = true;
        doc.move_selection(10, 0);
        // Moving right by 10 places blue square at x=20..30 without covering (18, 12) with white
        doc.commit_selection();
        assert_eq!(doc.image.get_pixel(25, 15), Rgba::rgb(10, 10, 200));

        // Crop to selection
        doc.select_rect(Rect::new(20, 10, 10, 10));
        assert!(doc.crop_to_selection());
        assert_eq!((doc.width(), doc.height()), (10, 10));
        assert_eq!(doc.image.get_pixel(5, 5), Rgba::rgb(10, 10, 200));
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
            hollow.shape_fill = false;
            hollow.update_shape_preview(kind, (20, 20), (160, 140), false, false);
            hollow.commit_shape_preview();
            // Interior center of the bubble body must remain transparent (no crossing lines)
            assert_eq!(
                hollow.image.get_pixel(90, 62).a,
                0,
                "shape {:?} drew stray lines through hollow interior",
                kind
            );

            let mut filled = prepare(Tool::Shape(kind), 3, 100);
            filled.shape_fill = true;
            filled.update_shape_preview(kind, (20, 20), (160, 140), false, false);
            filled.commit_shape_preview();
            assert_eq!(
                filled.image.get_pixel(90, 62),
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

        let ltr_count = ltr.image.data().chunks_exact(4).filter(|p| p[3] > 0).count();
        let rtl_count = rtl.image.data().chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(ltr_count > 100);
        assert!(rtl_count > 100);
        assert!((ltr_count as isize - rtl_count as isize).abs() < 40);
    }

    #[test]
    fn paste_expands_canvas_and_delete_clears_to_secondary_and_eraser_modes_work() {
        let mut doc = Document::new_blank(30, 30, Rgba::WHITE);
        doc.secondary = Rgba::rgb(250, 220, 100);

        // Paste larger 50x40 image expands canvas automatically and creates floating selection
        let pasted = ImageBuffer::blank(50, 40, Rgba::rgb(40, 120, 210));
        doc.paste_image(pasted).unwrap();
        assert_eq!((doc.width(), doc.height()), (50, 40));
        assert!(doc.has_selection());
        doc.commit_selection();
        assert_eq!(doc.image.get_pixel(45, 35), Rgba::rgb(40, 120, 210));

        // Delete selection fills region with secondary color
        doc.select_rect(Rect::new(5, 5, 10, 10));
        assert!(doc.delete_selection());
        assert_eq!(doc.image.get_pixel(8, 8), doc.secondary);

        // Eraser left-click paints secondary; right-click erases to real alpha 0
        doc.tool = Tool::Eraser;
        doc.set_width(6);
        doc.set_hardness(100);
        doc.begin_stroke((30, 20), false);
        doc.end_stroke();
        assert_eq!(doc.image.get_pixel(30, 20), doc.secondary);

        doc.begin_stroke((30, 20), true);
        doc.end_stroke();
        assert_eq!(doc.image.get_pixel(30, 20).a, 0);
    }
}
