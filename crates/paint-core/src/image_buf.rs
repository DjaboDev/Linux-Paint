use std::path::Path;

use fast_image_resize::images::{Image as FirImage, ImageRef as FirImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{ImageDecoder, ImageFormat, ImageReader};
use thiserror::Error;

use crate::color::Rgba;
use crate::selection::Rect;

pub const MAX_PIXELS: usize = 32_000_000;

#[derive(Debug, Error)]
pub enum ImageError {
    #[error("Image dimensions ({0}x{1}) are invalid")]
    InvalidDimensions(u32, u32),
    #[error("Image exceeds the 32 megapixel limit")]
    TooLarge,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Image codec error: {0}")]
    Codec(#[from] image::ImageError),
}

/// Contiguous straight-alpha RGBA8 raster image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageBuffer {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl ImageBuffer {
    pub fn new_filled(width: u32, height: u32, color: Rgba) -> Result<Self, ImageError> {
        validate_dimensions(width, height)?;
        let len = (width as usize) * (height as usize) * 4;
        let mut data = vec![0u8; len];
        let px = color.to_array();
        if px != [0, 0, 0, 0] {
            for chunk in data.chunks_exact_mut(4) {
                chunk.copy_from_slice(&px);
            }
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }

    pub fn blank(width: u32, height: u32, color: Rgba) -> Self {
        Self::new_filled(width, height, color).expect("valid blank dimensions")
    }

    pub fn from_rgba(width: u32, height: u32, data: Vec<u8>) -> Result<Self, ImageError> {
        validate_dimensions(width, height)?;
        if data.len() != (width as usize) * (height as usize) * 4 {
            return Err(ImageError::InvalidDimensions(width, height));
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }

    #[inline]
    pub fn width(&self) -> u32 {
        self.width
    }

    #[inline]
    pub fn height(&self) -> u32 {
        self.height
    }

    #[inline]
    pub fn rect(&self) -> Rect {
        Rect::new(0, 0, self.width as i32, self.height as i32)
    }

    #[inline]
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    #[inline]
    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    #[inline]
    pub fn byte_len(&self) -> usize {
        self.data.len()
    }

    #[inline]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height
    }

    #[inline]
    pub fn get_pixel(&self, x: u32, y: u32) -> Rgba {
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        Rgba::new(
            self.data[idx],
            self.data[idx + 1],
            self.data[idx + 2],
            self.data[idx + 3],
        )
    }

    #[inline]
    pub fn get_pixel_checked(&self, x: i32, y: i32) -> Option<Rgba> {
        if self.in_bounds(x, y) {
            Some(self.get_pixel(x as u32, y as u32))
        } else {
            None
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: u32, y: u32, color: Rgba) {
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        self.data[idx..idx + 4].copy_from_slice(&color.to_array());
    }

    #[inline]
    pub fn blend_pixel_over(&mut self, x: i32, y: i32, color: Rgba) {
        if !self.in_bounds(x, y) {
            return;
        }
        let dst = self.get_pixel(x as u32, y as u32);
        self.set_pixel(x as u32, y as u32, Rgba::blend_over(dst, color));
    }

    #[inline]
    pub fn erase_pixel_dest_out(&mut self, x: i32, y: i32, erase_alpha: u8) {
        if !self.in_bounds(x, y) {
            return;
        }
        let dst = self.get_pixel(x as u32, y as u32);
        self.set_pixel(x as u32, y as u32, Rgba::destination_out(dst, erase_alpha));
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Rgba) {
        let Some(clipped) = rect.intersect(self.rect()) else {
            return;
        };
        let px = color.to_array();
        for y in clipped.y..clipped.bottom() {
            let row_start = ((y as usize) * (self.width as usize) + (clipped.x as usize)) * 4;
            let row_end = row_start + (clipped.w as usize) * 4;
            for chunk in self.data[row_start..row_end].chunks_exact_mut(4) {
                chunk.copy_from_slice(&px);
            }
        }
    }

    pub fn crop(&self, rect: Rect) -> Result<Self, ImageError> {
        let clipped = rect
            .intersect(self.rect())
            .ok_or(ImageError::InvalidDimensions(0, 0))?;
        let mut out = vec![0u8; (clipped.w as usize) * (clipped.h as usize) * 4];
        let src_stride = (self.width as usize) * 4;
        let dst_stride = (clipped.w as usize) * 4;
        for row in 0..(clipped.h as usize) {
            let sy = (clipped.y as usize) + row;
            let src_off = sy * src_stride + (clipped.x as usize) * 4;
            let dst_off = row * dst_stride;
            out[dst_off..dst_off + dst_stride]
                .copy_from_slice(&self.data[src_off..src_off + dst_stride]);
        }
        Self::from_rgba(clipped.w as u32, clipped.h as u32, out)
    }

    /// Copies pixels from `src` directly (replacing destination) at `(dst_x, dst_y)`.
    pub fn copy_from(&mut self, src: &Self, dst_x: i32, dst_y: i32) {
        let x0 = dst_x.max(0);
        let y0 = dst_y.max(0);
        let x1 = (dst_x + src.width as i32).min(self.width as i32);
        let y1 = (dst_y + src.height as i32).min(self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let copy_w = (x1 - x0) as usize;
        for y in y0..y1 {
            let sy = (y - dst_y) as usize;
            let sx = (x0 - dst_x) as usize;
            let src_off = (sy * src.width as usize + sx) * 4;
            let dst_off = (y as usize * self.width as usize + x0 as usize) * 4;
            self.data[dst_off..dst_off + copy_w * 4]
                .copy_from_slice(&src.data[src_off..src_off + copy_w * 4]);
        }
    }

    /// Alpha-composites `src` over `self` at `(dst_x, dst_y)` using Porter-Duff SourceOver.
    pub fn blit_over(&mut self, src: &Self, dst_x: i32, dst_y: i32) {
        let x0 = dst_x.max(0);
        let y0 = dst_y.max(0);
        let x1 = (dst_x + src.width as i32).min(self.width as i32);
        let y1 = (dst_y + src.height as i32).min(self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for y in y0..y1 {
            let sy = (y - dst_y) as u32;
            for x in x0..x1 {
                let sx = (x - dst_x) as u32;
                let s = src.get_pixel(sx, sy);
                if s.a == 0 {
                    continue;
                }
                if s.a == 255 {
                    self.set_pixel(x as u32, y as u32, s);
                } else {
                    let d = self.get_pixel(x as u32, y as u32);
                    self.set_pixel(x as u32, y as u32, Rgba::blend_over(d, s));
                }
            }
        }
    }

    pub fn has_transparency(&self) -> bool {
        self.data.chunks_exact(4).any(|px| px[3] < 255)
    }

    pub fn flatten_on(&self, bg: Rgba) -> Self {
        let mut out = Self::blank(self.width, self.height, bg);
        out.blit_over(self, 0, 0);
        out
    }

    pub fn resize_scaled(&self, new_w: u32, new_h: u32) -> Result<Self, ImageError> {
        validate_dimensions(new_w, new_h)?;
        if new_w == self.width && new_h == self.height {
            return Ok(self.clone());
        }
        let src_view = FirImageRef::new(self.width, self.height, &self.data, PixelType::U8x4)
            .map_err(|_| ImageError::InvalidDimensions(self.width, self.height))?;
        let mut dst_view = FirImage::new(new_w, new_h, PixelType::U8x4);
        let mut resizer = Resizer::new();
        let options = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
        resizer
            .resize(&src_view, &mut dst_view, &options)
            .map_err(|_| ImageError::InvalidDimensions(new_w, new_h))?;
        Self::from_rgba(new_w, new_h, dst_view.into_vec())
    }

    pub fn resize_canvas(&self, new_w: u32, new_h: u32, fill: Rgba) -> Result<Self, ImageError> {
        self.resize_canvas_with_offset(new_w, new_h, 0, 0, fill)
    }

    /// Resizes the canvas to `(new_w, new_h)` placing the original pixels at `(offset_x, offset_y)`.
    /// Allows expanding or cropping from ANY of the 8 canvas resize handles (including top & left).
    pub fn resize_canvas_with_offset(
        &self,
        new_w: u32,
        new_h: u32,
        offset_x: i32,
        offset_y: i32,
        fill: Rgba,
    ) -> Result<Self, ImageError> {
        let mut out = Self::new_filled(new_w, new_h, fill)?;
        out.copy_from(self, offset_x, offset_y);
        Ok(out)
    }

    pub fn flip_horizontal(&self) -> Self {
        let mut out = vec![0u8; self.data.len()];
        let w = self.width as usize;
        let h = self.height as usize;
        for y in 0..h {
            for x in 0..w {
                let src = (y * w + x) * 4;
                let dst = (y * w + (w - 1 - x)) * 4;
                out[dst..dst + 4].copy_from_slice(&self.data[src..src + 4]);
            }
        }
        Self {
            width: self.width,
            height: self.height,
            data: out,
        }
    }

    pub fn flip_vertical(&self) -> Self {
        let mut out = vec![0u8; self.data.len()];
        let stride = (self.width as usize) * 4;
        let h = self.height as usize;
        for y in 0..h {
            let src = y * stride;
            let dst = (h - 1 - y) * stride;
            out[dst..dst + stride].copy_from_slice(&self.data[src..src + stride]);
        }
        Self {
            width: self.width,
            height: self.height,
            data: out,
        }
    }

    pub fn rotate_90_cw(&self) -> Self {
        let w = self.width as usize;
        let h = self.height as usize;
        let new_w = h;
        let mut out = vec![0u8; self.data.len()];
        for y in 0..h {
            for x in 0..w {
                let src = (y * w + x) * 4;
                let nx = h - 1 - y;
                let ny = x;
                let dst = (ny * new_w + nx) * 4;
                out[dst..dst + 4].copy_from_slice(&self.data[src..src + 4]);
            }
        }
        Self {
            width: self.height,
            height: self.width,
            data: out,
        }
    }

    pub fn rotate_180(&self) -> Self {
        let w = self.width as usize;
        let h = self.height as usize;
        let mut out = vec![0u8; self.data.len()];
        for y in 0..h {
            for x in 0..w {
                let src = (y * w + x) * 4;
                let dst = ((h - 1 - y) * w + (w - 1 - x)) * 4;
                out[dst..dst + 4].copy_from_slice(&self.data[src..src + 4]);
            }
        }
        Self {
            width: self.width,
            height: self.height,
            data: out,
        }
    }

    pub fn rotate_270_cw(&self) -> Self {
        let w = self.width as usize;
        let h = self.height as usize;
        let new_w = h;
        let mut out = vec![0u8; self.data.len()];
        for y in 0..h {
            for x in 0..w {
                let src = (y * w + x) * 4;
                let nx = y;
                let ny = w - 1 - x;
                let dst = (ny * new_w + nx) * 4;
                out[dst..dst + 4].copy_from_slice(&self.data[src..src + 4]);
            }
        }
        Self {
            width: self.height,
            height: self.width,
            data: out,
        }
    }

    pub fn invert_rgb(&mut self) {
        for px in self.data.chunks_exact_mut(4) {
            px[0] = 255 - px[0];
            px[1] = 255 - px[1];
            px[2] = 255 - px[2];
        }
    }

    /// Applies horizontal and/or vertical affine skew (shear) in degrees (`-89..=89`),
    /// expanding bounds to fit the skewed image with bilinear premultiplied sampling.
    pub fn skew(&self, horiz_deg: f32, vert_deg: f32, bg: Rgba) -> Result<Self, ImageError> {
        let h_deg = horiz_deg.clamp(-89.0, 89.0);
        let v_deg = vert_deg.clamp(-89.0, 89.0);
        if h_deg.abs() < 0.01 && v_deg.abs() < 0.01 {
            return Ok(self.clone());
        }
        let shx = h_deg.to_radians().tan();
        let shy = v_deg.to_radians().tan();
        let det = 1.0 - shx * shy;
        if det.abs() < 1e-4 {
            return Err(ImageError::InvalidDimensions(self.width, self.height));
        }

        let wf = self.width as f32;
        let hf = self.height as f32;
        let corners = [
            (0.0f32, 0.0f32),
            (wf, shy * wf),
            (shx * hf, hf),
            (wf + shx * hf, shy * wf + hf),
        ];
        let min_x = corners.iter().map(|c| c.0).fold(f32::INFINITY, f32::min);
        let max_x = corners.iter().map(|c| c.0).fold(f32::NEG_INFINITY, f32::max);
        let min_y = corners.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
        let max_y = corners.iter().map(|c| c.1).fold(f32::NEG_INFINITY, f32::max);

        let new_w = (max_x - min_x).ceil().max(1.0) as u32;
        let new_h = (max_y - min_y).ceil().max(1.0) as u32;
        validate_dimensions(new_w, new_h)?;

        let mut out = Self::blank(new_w, new_h, bg);
        let inv_det = 1.0 / det;
        let sw = self.width as i32;
        let sh = self.height as i32;

        let sample_premul = |ix: i32, iy: i32| -> [f32; 4] {
            if ix < 0 || iy < 0 || ix >= sw || iy >= sh {
                return [0.0; 4];
            }
            let p = self.get_pixel(ix as u32, iy as u32);
            let a = p.a as f32 / 255.0;
            [
                (p.r as f32 / 255.0) * a,
                (p.g as f32 / 255.0) * a,
                (p.b as f32 / 255.0) * a,
                a,
            ]
        };

        for dy in 0..new_h {
            let y_p = dy as f32 + 0.5 + min_y;
            for dx in 0..new_w {
                let x_p = dx as f32 + 0.5 + min_x;
                let sx = (x_p - shx * y_p) * inv_det - 0.5;
                let sy = (y_p - shy * x_p) * inv_det - 0.5;
                if sx < -1.0 || sy < -1.0 || sx > wf || sy > hf {
                    continue;
                }
                let x0 = sx.floor() as i32;
                let y0 = sy.floor() as i32;
                let fx = sx - x0 as f32;
                let fy = sy - y0 as f32;

                let c00 = sample_premul(x0, y0);
                let c10 = sample_premul(x0 + 1, y0);
                let c01 = sample_premul(x0, y0 + 1);
                let c11 = sample_premul(x0 + 1, y0 + 1);

                let w00 = (1.0 - fx) * (1.0 - fy);
                let w10 = fx * (1.0 - fy);
                let w01 = (1.0 - fx) * fy;
                let w11 = fx * fy;

                let a = (c00[3] * w00 + c10[3] * w10 + c01[3] * w01 + c11[3] * w11).clamp(0.0, 1.0);
                if a <= 1e-5 {
                    continue;
                }
                let r = ((c00[0] * w00 + c10[0] * w10 + c01[0] * w01 + c11[0] * w11) / a)
                    .clamp(0.0, 1.0);
                let g = ((c00[1] * w00 + c10[1] * w10 + c01[1] * w01 + c11[1] * w11) / a)
                    .clamp(0.0, 1.0);
                let b = ((c00[2] * w00 + c10[2] * w10 + c01[2] * w01 + c11[2] * w11) / a)
                    .clamp(0.0, 1.0);
                let fg = Rgba::new(
                    (r * 255.0).round() as u8,
                    (g * 255.0).round() as u8,
                    (b * 255.0).round() as u8,
                    (a * 255.0).round() as u8,
                );
                let blended = Rgba::blend_over(bg, fg);
                out.set_pixel(dx, dy, blended);
            }
        }
        Ok(out)
    }

    /// Loads an image from disk with EXIF auto-orientation and 32 MP limit check.
    pub fn load_from_path(path: &Path) -> Result<Self, ImageError> {
        let reader = ImageReader::open(path)?.with_guessed_format()?;
        let mut decoder = reader.into_decoder()?;
        let (w, h) = decoder.dimensions();
        validate_dimensions(w, h)?;
        let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut dyn_img = image::DynamicImage::from_decoder(decoder)?;
        dyn_img.apply_orientation(orientation);
        let rgba = dyn_img.to_rgba8();
        let (fw, fh) = rgba.dimensions();
        Self::from_rgba(fw, fh, rgba.into_raw())
    }

    /// Saves the image to disk. Flattens on white automatically for opaque formats (JPEG, BMP).
    pub fn save_to_path(&self, path: &Path) -> Result<(), ImageError> {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let (format, opaque) = match ext.as_str() {
            "jpg" | "jpeg" => (ImageFormat::Jpeg, true),
            "bmp" => (ImageFormat::Bmp, true),
            "tif" | "tiff" => (ImageFormat::Tiff, false),
            "webp" => (ImageFormat::WebP, false),
            "gif" => (ImageFormat::Gif, false),
            _ => (ImageFormat::Png, false),
        };
        if opaque {
            let flat = self.flatten_on(Rgba::WHITE);
            let mut rgb = Vec::with_capacity((flat.width as usize) * (flat.height as usize) * 3);
            for px in flat.data.chunks_exact(4) {
                rgb.push(px[0]);
                rgb.push(px[1]);
                rgb.push(px[2]);
            }
            let img = image::RgbImage::from_raw(flat.width, flat.height, rgb)
                .ok_or(ImageError::InvalidDimensions(flat.width, flat.height))?;
            img.save_with_format(path, format)?;
        } else {
            let img = image::RgbaImage::from_raw(self.width, self.height, self.data.clone())
                .ok_or(ImageError::InvalidDimensions(self.width, self.height))?;
            img.save_with_format(path, format)?;
        }
        Ok(())
    }

    pub fn is_opaque_format(path: &Path) -> bool {
        matches!(
            path.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .as_deref(),
            Some("jpg" | "jpeg" | "bmp")
        )
    }

    /// Convert to premultiplied `tiny_skia::Pixmap`.
    pub fn to_skia_pixmap(&self) -> Option<tiny_skia::Pixmap> {
        let mut pixmap = tiny_skia::Pixmap::new(self.width, self.height)?;
        let dst = pixmap.data_mut();
        for (src, out) in self.data.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            let a = src[3] as u16;
            out[0] = ((src[0] as u16 * a + 127) / 255) as u8;
            out[1] = ((src[1] as u16 * a + 127) / 255) as u8;
            out[2] = ((src[2] as u16 * a + 127) / 255) as u8;
            out[3] = src[3];
        }
        Some(pixmap)
    }

    /// Convert from premultiplied `tiny_skia::Pixmap` back to straight RGBA8.
    pub fn from_skia_pixmap(pixmap: &tiny_skia::Pixmap) -> Self {
        let w = pixmap.width();
        let h = pixmap.height();
        let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
        for (src, out) in pixmap.data().chunks_exact(4).zip(data.chunks_exact_mut(4)) {
            let a = src[3];
            if a == 0 {
                out.copy_from_slice(&[0, 0, 0, 0]);
            } else if a == 255 {
                out.copy_from_slice(src);
            } else {
                let af = a as f32;
                out[0] = ((src[0] as f32 * 255.0 / af).round().clamp(0.0, 255.0)) as u8;
                out[1] = ((src[1] as f32 * 255.0 / af).round().clamp(0.0, 255.0)) as u8;
                out[2] = ((src[2] as f32 * 255.0 / af).round().clamp(0.0, 255.0)) as u8;
                out[3] = a;
            }
        }
        Self {
            width: w,
            height: h,
            data,
        }
    }
}

pub fn validate_dimensions(width: u32, height: u32) -> Result<(), ImageError> {
    if width == 0 || height == 0 {
        return Err(ImageError::InvalidDimensions(width, height));
    }
    let pixels = (width as usize).saturating_mul(height as usize);
    if pixels > MAX_PIXELS {
        return Err(ImageError::TooLarge);
    }
    Ok(())
}
