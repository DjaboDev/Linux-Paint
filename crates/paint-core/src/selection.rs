use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

use crate::color::Rgba;
use crate::image_buf::{ImageBuffer, ImageError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_points(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        let min_x = x0.min(x1);
        let min_y = y0.min(y1);
        let max_x = x0.max(x1);
        let max_y = y0.max(y1);
        Self {
            x: min_x,
            y: min_y,
            w: (max_x - min_x + 1).max(0),
            h: (max_y - min_y + 1).max(0),
        }
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    #[inline]
    pub const fn right(self) -> i32 {
        self.x + self.w
    }

    #[inline]
    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }

    #[inline]
    pub const fn contains(self, px: i32, py: i32) -> bool {
        !self.is_empty() && px >= self.x && py >= self.y && px < self.right() && py < self.bottom()
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 > x0 && y1 > y0 {
            Some(Self::new(x0, y0, x1 - x0, y1 - y0))
        } else {
            None
        }
    }

    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub fn translated(self, dx: i32, dy: i32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectionMode {
    Rect,
    FreeForm,
    MagneticLasso,
}

/// Active selection state: bounds, optional per-pixel shape mask (for free-form/inverted selections),
/// and optional lifted floating bitmap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub bounds: Rect,
    /// Optional binary/alpha mask of size `bounds.w * bounds.h` (0 = outside, 255 = inside).
    pub mask: Option<Vec<u8>>,
    /// Lifted pixel buffer of size `bounds.w x bounds.h`.
    pub floating: Option<ImageBuffer>,
}

impl Selection {
    pub fn rectangular(bounds: Rect) -> Self {
        Self {
            bounds,
            mask: None,
            floating: None,
        }
    }

    pub fn from_lasso(points: &[(f32, f32)], canvas_rect: Rect) -> Option<Self> {
        if points.len() < 3 {
            return None;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(points[0].0, points[0].1);
        for &(x, y) in &points[1..] {
            pb.line_to(x, y);
        }
        pb.close();
        let path = pb.finish()?;
        let pb_bounds = path.bounds();
        let raw = Rect::new(
            pb_bounds.left().floor() as i32,
            pb_bounds.top().floor() as i32,
            (pb_bounds.right().ceil() - pb_bounds.left().floor()) as i32,
            (pb_bounds.bottom().ceil() - pb_bounds.top().floor()) as i32,
        );
        let bounds = raw.intersect(canvas_rect)?;
        if bounds.w < 1 || bounds.h < 1 {
            return None;
        }

        let mut pixmap = Pixmap::new(bounds.w as u32, bounds.h as u32)?;
        let mut paint = Paint::default();
        paint.set_color_rgba8(255, 255, 255, 255);
        paint.anti_alias = false;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::EvenOdd,
            Transform::from_translate(-bounds.x as f32, -bounds.y as f32),
            None,
        );

        let mask: Vec<u8> = pixmap.data().chunks_exact(4).map(|px| px[3]).collect();
        if !mask.iter().any(|&v| v > 0) {
            return None;
        }
        Some(Self {
            bounds,
            mask: Some(mask),
            floating: None,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.bounds.is_empty()
    }

    /// Lifts pixels from `canvas` into `self.floating` and clears the vacated area with `bg`.
    pub fn lift(&mut self, canvas: &mut ImageBuffer, bg: Rgba) {
        if self.floating.is_some() || self.bounds.is_empty() {
            return;
        }
        let w = self.bounds.w as u32;
        let h = self.bounds.h as u32;
        let mut piece = ImageBuffer::blank(w, h, Rgba::TRANSPARENT);

        for ly in 0..h {
            let cy = self.bounds.y + ly as i32;
            for lx in 0..w {
                let cx = self.bounds.x + lx as i32;
                let inside = match &self.mask {
                    Some(m) => m[ly as usize * w as usize + lx as usize] > 0,
                    None => true,
                };
                if inside && canvas.in_bounds(cx, cy) {
                    let px = canvas.get_pixel(cx as u32, cy as u32);
                    piece.set_pixel(lx, ly, px);
                    canvas.set_pixel(cx as u32, cy as u32, bg);
                }
            }
        }
        self.floating = Some(piece);
    }

    /// Returns the effective floating image, honoring `transparent_selection` (masking `secondary` RGB).
    pub fn floating_image(&self, transparent_selection: bool, secondary: Rgba) -> Option<ImageBuffer> {
        let flt = self.floating.as_ref()?;
        if !transparent_selection {
            return Some(flt.clone());
        }
        let mut out = flt.clone();
        for px in out.data_mut().chunks_exact_mut(4) {
            if px[0] == secondary.r && px[1] == secondary.g && px[2] == secondary.b && px[3] > 0 {
                px[3] = 0;
            }
        }
        Some(out)
    }

    /// Transforms only the floating selection pixels (and its shape mask if present).
    pub fn flip_horizontal(&mut self) {
        if let Some(flt) = &mut self.floating {
            *flt = flt.flip_horizontal();
        }
        if let Some(mask) = &mut self.mask {
            let w = self.bounds.w as usize;
            let h = self.bounds.h as usize;
            for y in 0..h {
                mask[y * w..(y + 1) * w].reverse();
            }
        }
    }

    pub fn flip_vertical(&mut self) {
        if let Some(flt) = &mut self.floating {
            *flt = flt.flip_vertical();
        }
        if let Some(mask) = &mut self.mask {
            let w = self.bounds.w as usize;
            let h = self.bounds.h as usize;
            let mut out = vec![0u8; mask.len()];
            for y in 0..h {
                out[(h - 1 - y) * w..(h - y) * w].copy_from_slice(&mask[y * w..(y + 1) * w]);
            }
            *mask = out;
        }
    }

    pub fn rotate_cw(&mut self, degrees: u16) {
        let Some(flt) = self.floating.take() else {
            return;
        };
        let old_w = self.bounds.w as usize;
        let old_h = self.bounds.h as usize;
        let (rotated, new_mask) = match degrees % 360 {
            90 => {
                let m = self.mask.as_ref().map(|mask| {
                    let mut out = vec![0u8; mask.len()];
                    let nw = old_h;
                    for y in 0..old_h {
                        for x in 0..old_w {
                            out[x * nw + (old_h - 1 - y)] = mask[y * old_w + x];
                        }
                    }
                    out
                });
                (flt.rotate_90_cw(), m)
            }
            180 => {
                let m = self.mask.as_ref().map(|mask| {
                    let mut out = vec![0u8; mask.len()];
                    for y in 0..old_h {
                        for x in 0..old_w {
                            out[(old_h - 1 - y) * old_w + (old_w - 1 - x)] = mask[y * old_w + x];
                        }
                    }
                    out
                });
                (flt.rotate_180(), m)
            }
            270 => {
                let m = self.mask.as_ref().map(|mask| {
                    let mut out = vec![0u8; mask.len()];
                    let nw = old_h;
                    for y in 0..old_h {
                        for x in 0..old_w {
                            out[(old_w - 1 - x) * nw + y] = mask[y * old_w + x];
                        }
                    }
                    out
                });
                (flt.rotate_270_cw(), m)
            }
            _ => (flt, self.mask.clone()),
        };

        let cx = self.bounds.x + self.bounds.w / 2;
        let cy = self.bounds.y + self.bounds.h / 2;
        let nw = rotated.width() as i32;
        let nh = rotated.height() as i32;
        self.bounds = Rect::new(cx - nw / 2, cy - nh / 2, nw, nh);
        self.mask = new_mask;
        self.floating = Some(rotated);
    }

    /// Scales the floating selection (and its optional mask) to `new_w x new_h`.
    pub fn resize_to(&mut self, new_w: u32, new_h: u32) -> Result<(), ImageError> {
        let nw = new_w.max(1);
        let nh = new_h.max(1);
        if let Some(flt) = &self.floating {
            let scaled = flt.resize_scaled(nw, nh)?;
            self.floating = Some(scaled);
        }
        if let Some(old_mask) = &self.mask {
            let ow = self.bounds.w.max(1) as usize;
            let oh = self.bounds.h.max(1) as usize;
            let mut new_mask = vec![0u8; (nw as usize) * (nh as usize)];
            for y in 0..(nh as usize) {
                let sy = ((y as f32 + 0.5) * oh as f32 / nh as f32)
                    .floor()
                    .clamp(0.0, (oh - 1) as f32) as usize;
                for x in 0..(nw as usize) {
                    let sx = ((x as f32 + 0.5) * ow as f32 / nw as f32)
                        .floor()
                        .clamp(0.0, (ow - 1) as f32) as usize;
                    new_mask[y * nw as usize + x] = old_mask[sy * ow + sx];
                }
            }
            self.mask = Some(new_mask);
        }
        self.bounds.w = nw as i32;
        self.bounds.h = nh as i32;
        Ok(())
    }

    /// Skews the floating selection (and its optional mask) keeping it centered.
    pub fn skew(&mut self, horiz_deg: f32, vert_deg: f32) -> Result<(), ImageError> {
        if horiz_deg.abs() < 0.01 && vert_deg.abs() < 0.01 {
            return Ok(());
        }
        let Some(flt) = self.floating.take() else {
            return Ok(());
        };
        let skewed = flt.skew(horiz_deg, vert_deg, Rgba::TRANSPARENT)?;
        let new_mask = if let Some(mask) = &self.mask {
            let ow = self.bounds.w.max(1) as u32;
            let oh = self.bounds.h.max(1) as u32;
            let mut mdata = Vec::with_capacity((ow as usize) * (oh as usize) * 4);
            for &v in mask {
                mdata.extend_from_slice(&[255, 255, 255, v]);
            }
            if let Ok(mbuf) = ImageBuffer::from_rgba(ow, oh, mdata)
                && let Ok(sm) = mbuf.skew(horiz_deg, vert_deg, Rgba::TRANSPARENT)
            {
                Some(
                    sm.data()
                        .chunks_exact(4)
                        .map(|p| if p[3] >= 128 { 255 } else { 0 })
                        .collect(),
                )
            } else {
                None
            }
        } else {
            None
        };
        let cx = self.bounds.x + self.bounds.w / 2;
        let cy = self.bounds.y + self.bounds.h / 2;
        let nw = skewed.width() as i32;
        let nh = skewed.height() as i32;
        self.bounds = Rect::new(cx - nw / 2, cy - nh / 2, nw, nh);
        self.mask = new_mask;
        self.floating = Some(skewed);
        Ok(())
    }

    pub fn invert_rgb(&mut self) {
        if let Some(flt) = &mut self.floating {
            let w = flt.width() as usize;
            let h = flt.height() as usize;
            for y in 0..h {
                for x in 0..w {
                    let inside = match &self.mask {
                        Some(m) => m[y * w + x] > 0,
                        None => true,
                    };
                    if inside {
                        let px = flt.get_pixel(x as u32, y as u32);
                        if px.a > 0 {
                            flt.set_pixel(
                                x as u32,
                                y as u32,
                                Rgba::new(255 - px.r, 255 - px.g, 255 - px.b, px.a),
                            );
                        }
                    }
                }
            }
        }
    }
}
