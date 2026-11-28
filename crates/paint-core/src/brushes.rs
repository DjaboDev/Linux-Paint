use std::f32::consts::{FRAC_PI_4, TAU};

use crate::color::Rgba;
use crate::image_buf::ImageBuffer;
use crate::selection::Rect;
use crate::tools::{BrushStyle, EraserShape, MediaTexture, Tool};

/// Simple fast deterministic PRNG (Xorshift64*) for airbrush spray.
#[derive(Debug, Clone)]
pub struct SprayRng(u64);

impl SprayRng {
    pub fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let v = x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40;
        v as f32 / ((1u32 << 24) as f32)
    }
}

/// Deterministic 2D hash in `[0.0, 1.0]` used for procedural paper, wax, and bristle textures.
#[inline]
fn hash2d(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

/// Smooth value noise in `[0.0, 1.0]` for natural artistic media textures.
#[inline]
fn value_noise(x: f32, y: f32) -> f32 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let u = fx * fx * (3.0 - 2.0 * fx);
    let v = fy * fy * (3.0 - 2.0 * fy);
    let n00 = hash2d(x0, y0);
    let n10 = hash2d(x0 + 1, y0);
    let n01 = hash2d(x0, y0 + 1);
    let n11 = hash2d(x0 + 1, y0 + 1);
    let nx0 = n00 + (n10 - n00) * u;
    let nx1 = n01 + (n11 - n01) * u;
    nx0 + (nx1 - nx0) * v
}

/// Evaluates an artistic media texture multiplier in `[0.0, 1.0]` at canvas pixel `(px, py)`.
/// Shared by artistic brushes and textured shape outlines/fills for consistent MS Paint media look.
#[inline]
pub fn media_texture_factor(texture: MediaTexture, px: i32, py: i32) -> f32 {
    let x = px as f32;
    let y = py as f32;
    match texture {
        MediaTexture::Crayon => {
            // Coarse porous wax grain letting paper peek through
            let coarse = value_noise(x * 0.35, y * 0.35);
            let fine = hash2d(px, py);
            let grain = coarse * 0.65 + fine * 0.35;
            if grain < 0.30 {
                0.0
            } else {
                ((grain - 0.30) / 0.55).clamp(0.0, 1.0)
            }
        }
        MediaTexture::NaturalPencil => {
            // Subtle high-frequency graphite grain on textured drawing paper
            let paper = value_noise(x * 0.55, y * 0.55);
            let tooth = hash2d(px, py);
            let g = paper * 0.5 + tooth * 0.5;
            (0.28 + g * 0.72).clamp(0.0, 1.0)
        }
        MediaTexture::Oil => {
            // Bristle streaks along a slight diagonal with thick paint coverage
            let bristle = value_noise(x * 0.18 + y * 0.18, x * 0.75 - y * 0.75);
            (0.58 + bristle * 0.42).clamp(0.0, 1.0)
        }
        MediaTexture::Marker => {
            // Even translucent felt-tip ink
            0.62
        }
        MediaTexture::Watercolor => {
            // Soft cloudy pigment variation
            let wash = value_noise(x * 0.12, y * 0.12) * 0.6 + value_noise(x * 0.35, y * 0.35) * 0.4;
            (0.32 + wash * 0.34).clamp(0.0, 1.0)
        }
    }
}

/// Generates a brush stamp mask (coverage in `0..=255`).
pub struct BrushStamp {
    pub size: usize,
    pub alpha: Vec<u8>,
}

impl BrushStamp {
    pub fn generate(width: u32, hardness: u8, square: bool, max_alpha: u8) -> Self {
        let width_f = width.max(1) as f32;
        if hardness >= 100 {
            let size = width.max(1) as usize;
            let radius = width_f / 2.0;
            let center = (size as f32 - 1.0) / 2.0;
            let mut alpha = vec![0u8; size * size];
            for y in 0..size {
                let dy = y as f32 - center;
                for x in 0..size {
                    let dx = x as f32 - center;
                    let inside = if square {
                        dx.abs() <= radius && dy.abs() <= radius
                    } else {
                        (dx * dx + dy * dy).sqrt() <= radius
                    };
                    if inside {
                        alpha[y * size + x] = max_alpha;
                    }
                }
            }
            return Self { size, alpha };
        }

        let size = (width + 2).max(3) as usize;
        let radius = (width_f / 2.0).max(1.0);
        let denom = (radius * (1.0 - hardness as f32 / 100.0)).max(0.1);
        let center = (size as f32 - 1.0) / 2.0;
        let mut alpha = vec![0u8; size * size];

        for y in 0..size {
            let py = y as f32 - center;
            for x in 0..size {
                let px = x as f32 - center;
                let coverage = if width < 3 {
                    let mut sum = 0.0f32;
                    for dy in [-0.375f32, -0.125, 0.125, 0.375] {
                        for dx in [-0.375f32, -0.125, 0.125, 0.375] {
                            let sx = px + dx;
                            let sy = py + dy;
                            let d = if square {
                                sx.abs().max(sy.abs())
                            } else {
                                sx.hypot(sy)
                            };
                            sum += ((radius - d) / denom).clamp(0.0, 1.0);
                        }
                    }
                    sum / 16.0
                } else {
                    let d = if square {
                        px.abs().max(py.abs())
                    } else {
                        px.hypot(py)
                    };
                    ((radius - d) / denom).clamp(0.0, 1.0)
                };
                alpha[y * size + x] =
                    (coverage * max_alpha as f32).round().clamp(0.0, 255.0) as u8;
            }
        }
        Self { size, alpha }
    }

    /// Generates an angled elliptical/chisel nib stamp for Calligraphy 1/2 and Marker.
    pub fn generate_angled_nib(
        width: u32,
        hardness: u8,
        angle_rad: f32,
        aspect: f32,
        chisel: bool,
        max_alpha: u8,
    ) -> Self {
        let size = (width.max(3) + 4) as usize;
        let rx = (width.max(1) as f32 * 0.5).max(1.0);
        let ry = (rx / aspect.max(1.0)).max(0.8);
        let center = (size as f32 - 1.0) / 2.0;
        let cos_a = angle_rad.cos();
        let sin_a = angle_rad.sin();
        let soft = (1.0 - hardness.min(100) as f32 / 100.0).max(0.02);
        let mut alpha = vec![0u8; size * size];

        for y in 0..size {
            let py = y as f32 - center;
            for x in 0..size {
                let px = x as f32 - center;
                let lx = px * cos_a + py * sin_a;
                let ly = -px * sin_a + py * cos_a;
                let nx = lx / rx;
                let ny = ly / ry;
                let d = if chisel {
                    nx.abs().max(ny.abs())
                } else {
                    nx.hypot(ny)
                };
                let cov = if hardness >= 100 {
                    if d <= 1.0 { 1.0 } else { 0.0 }
                } else {
                    ((1.0 - d) / soft).clamp(0.0, 1.0)
                };
                alpha[y * size + x] = (cov * max_alpha as f32).round().clamp(0.0, 255.0) as u8;
            }
        }
        Self { size, alpha }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StrokeParams {
    pub tool: Tool,
    pub brush_style: BrushStyle,
    pub eraser_shape: EraserShape,
    pub primary: Rgba,
    pub secondary: Rgba,
    pub right_button: bool,
    pub width: u32,
    pub hardness: u8,
    pub opacity: u8,
    /// Cumulative stroke distance in pixels (used for Oil brush paint depletion).
    pub stroke_distance: f32,
}

/// Draws a stroke segment from `a` to `b` onto `image` and returns the dirty bounding rect.
pub fn draw_stroke(
    image: &mut ImageBuffer,
    a: (i32, i32),
    b: (i32, i32),
    params: StrokeParams,
    rng: &mut SprayRng,
) -> Option<Rect> {
    let width = params.width.clamp(1, 200);
    let hardness = params.hardness.min(100);
    let opacity = params.opacity.clamp(1, 100);
    let opacity_scale = opacity as f32 / 100.0;

    let (color, erase_transparent) = match params.tool {
        Tool::Eraser => {
            if params.right_button || params.secondary.a == 0 {
                (Rgba::TRANSPARENT, true)
            } else {
                (params.secondary, false)
            }
        }
        _ => {
            let active = if params.right_button {
                params.secondary
            } else {
                params.primary
            };
            (active, active.a == 0)
        }
    };

    if params.tool == Tool::Brush && params.brush_style == BrushStyle::Airbrush {
        return draw_airbrush(
            image,
            a,
            b,
            color,
            erase_transparent,
            width,
            hardness,
            opacity_scale,
            rng,
        );
    }

    let base_alpha = if erase_transparent { 255 } else { color.a };
    let max_alpha = ((base_alpha as f32) * opacity_scale).round().clamp(0.0, 255.0) as u8;

    let (stamp, texture_opt, spacing_mult, watercolor_wet_edge, oil_deplete) = match params.tool {
        Tool::Pencil => (
            BrushStamp::generate(width, hardness, true, max_alpha),
            None,
            0.20f32,
            false,
            false,
        ),
        Tool::Eraser => (
            BrushStamp::generate(width, hardness, params.eraser_shape == EraserShape::Square, max_alpha),
            None,
            0.20,
            false,
            false,
        ),
        Tool::Brush => match params.brush_style {
            BrushStyle::Round => (
                BrushStamp::generate(width, hardness, false, max_alpha),
                None,
                0.20,
                false,
                false,
            ),
            BrushStyle::Square => (
                BrushStamp::generate(width, hardness, true, max_alpha),
                None,
                0.20,
                false,
                false,
            ),
            BrushStyle::Calligraphy1 => (
                BrushStamp::generate_angled_nib(width, hardness, -FRAC_PI_4, 3.6, false, max_alpha),
                None,
                0.15,
                false,
                false,
            ),
            BrushStyle::Calligraphy2 => (
                BrushStamp::generate_angled_nib(width, hardness, FRAC_PI_4, 3.6, false, max_alpha),
                None,
                0.15,
                false,
                false,
            ),
            BrushStyle::Marker => (
                BrushStamp::generate_angled_nib(
                    width.max(3),
                    hardness.min(85),
                    -FRAC_PI_4 * 0.5,
                    2.0,
                    true,
                    max_alpha,
                ),
                Some(MediaTexture::Marker),
                0.22,
                false,
                false,
            ),
            BrushStyle::NaturalPencil => (
                BrushStamp::generate(width, hardness.min(75), false, max_alpha),
                Some(MediaTexture::NaturalPencil),
                0.25,
                false,
                false,
            ),
            BrushStyle::Crayon => (
                BrushStamp::generate(width.max(2), hardness.min(85), false, max_alpha),
                Some(MediaTexture::Crayon),
                0.30,
                false,
                false,
            ),
            BrushStyle::Oil => (
                BrushStamp::generate(width.max(3), hardness.min(80), false, max_alpha),
                Some(MediaTexture::Oil),
                0.25,
                false,
                true,
            ),
            BrushStyle::Watercolor => (
                BrushStamp::generate(width.max(4), hardness.min(60), false, max_alpha),
                Some(MediaTexture::Watercolor),
                0.32,
                true,
                false,
            ),
            BrushStyle::Airbrush => unreachable!(),
        },
        _ => (
            BrushStamp::generate(width, hardness, false, max_alpha),
            None,
            0.20,
            false,
            false,
        ),
    };

    let dx = (b.0 - a.0) as f32;
    let dy = (b.1 - a.1) as f32;
    let length = dx.hypot(dy);
    let step_spacing = if hardness < 100 || texture_opt.is_some() {
        (width as f32 * spacing_mult).max(1.0)
    } else {
        1.0
    };
    let steps = if length == 0.0 {
        0
    } else {
        (length / step_spacing).ceil().max(1.0) as usize
    };

    let half = stamp.size as f32 / 2.0;
    let pad = (stamp.size as i32) / 2 + 2;
    let dirty = Rect::from_points(
        a.0.min(b.0) - pad,
        a.1.min(b.1) - pad,
        a.0.max(b.0) + pad,
        a.1.max(b.1) + pad,
    )
    .intersect(image.rect());

    let replace_source = !erase_transparent
        && params.tool == Tool::Eraser
        && color.a < 255
        && hardness == 100
        && opacity == 100;

    // For translucent brushes (Marker / Watercolor) cap per-step deposit so dragging smoothly
    // doesn't immediately saturate to 100% opaque in a single pass.
    let step_alpha_damp = if matches!(
        (params.tool, params.brush_style),
        (Tool::Brush, BrushStyle::Marker)
    ) {
        0.35f32
    } else if watercolor_wet_edge {
        0.26f32
    } else {
        1.0f32
    };

    for i in 0..=steps {
        let t = if steps == 0 {
            0.0
        } else {
            i as f32 / steps as f32
        };
        let cx = a.0 as f32 + dx * t;
        let cy = a.1 as f32 + dy * t;
        let ox = (cx - half + 0.5).floor() as i32;
        let oy = (cy - half + 0.5).floor() as i32;

        // Oil brush gently depletes paint along a long stroke (minimum 28% retention)
        let oil_factor = if oil_deplete {
            let dist = params.stroke_distance + length * t;
            let span = (width as f32 * 28.0).max(180.0);
            (1.0 - (dist / span) * 0.72).clamp(0.28, 1.0)
        } else {
            1.0
        };

        for sy in 0..stamp.size {
            let py = oy + sy as i32;
            if py < 0 || py >= image.height() as i32 {
                continue;
            }
            let row_off = sy * stamp.size;
            for sx in 0..stamp.size {
                let raw_a = stamp.alpha[row_off + sx];
                if raw_a == 0 {
                    continue;
                }
                let px = ox + sx as i32;
                if px < 0 || px >= image.width() as i32 {
                    continue;
                }
                let mut a_f = raw_a as f32 * step_alpha_damp * oil_factor;
                if let Some(tex) = texture_opt {
                    a_f *= media_texture_factor(tex, px, py);
                }
                if watercolor_wet_edge {
                    // Slight pigment pooling near outer rim of watercolor dab
                    let rx = (sx as f32 - (stamp.size as f32 - 1.0) * 0.5) / half.max(1.0);
                    let ry = (sy as f32 - (stamp.size as f32 - 1.0) * 0.5) / half.max(1.0);
                    let r = rx.hypot(ry);
                    if r > 0.65 && r < 0.96 {
                        a_f *= 1.32;
                    }
                }
                let a_val = a_f.round().clamp(0.0, 255.0) as u8;
                if a_val == 0 {
                    continue;
                }

                if erase_transparent {
                    if hardness == 100 && opacity == 100 && texture_opt.is_none() {
                        image.set_pixel(px as u32, py as u32, Rgba::TRANSPARENT);
                    } else {
                        image.erase_pixel_dest_out(px, py, a_val);
                    }
                } else if replace_source {
                    image.set_pixel(px as u32, py as u32, color);
                } else {
                    image.blend_pixel_over(px, py, Rgba::new(color.r, color.g, color.b, a_val));
                }
            }
        }
    }

    dirty
}

#[allow(clippy::too_many_arguments)]
fn draw_airbrush(
    image: &mut ImageBuffer,
    a: (i32, i32),
    b: (i32, i32),
    color: Rgba,
    erase_transparent: bool,
    width: u32,
    hardness: u8,
    opacity_scale: f32,
    rng: &mut SprayRng,
) -> Option<Rect> {
    let radius = (width * 2).max(3) as f32;
    let dx = (b.0 - a.0) as f32;
    let dy = (b.1 - a.1) as f32;
    let steps = (dx.hypot(dy) / 2.0).floor().max(1.0) as usize;
    let dots_per_step = (width * 4).max(8) as usize;
    let denom = (radius * (1.0 - hardness as f32 / 100.0)).max(0.1);

    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let cx = a.0 as f32 + dx * t;
        let cy = a.1 as f32 + dy * t;
        for _ in 0..dots_per_step {
            let angle = rng.next_f32() * TAU;
            let r = rng.next_f32().sqrt() * radius;
            let coverage = if hardness >= 100 {
                1.0
            } else {
                ((radius - r) / denom).clamp(0.0, 1.0)
            };
            let px = (cx + angle.cos() * r).round() as i32;
            let py = (cy + angle.sin() * r).round() as i32;
            if erase_transparent {
                let ea = (255.0 * coverage * opacity_scale)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                image.erase_pixel_dest_out(px, py, ea);
            } else {
                let da = (color.a as f32 * coverage * opacity_scale)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                image.blend_pixel_over(px, py, Rgba::new(color.r, color.g, color.b, da));
            }
        }
    }

    let pad = radius.ceil() as i32 + 2;
    Rect::from_points(
        a.0.min(b.0) - pad,
        a.1.min(b.1) - pad,
        a.0.max(b.0) + pad,
        a.1.max(b.1) + pad,
    )
    .intersect(image.rect())
}

/// Separable Gaussian blur on premultiplied RGBA to soften shapes without dark halos.
pub fn feather_premultiplied(image: &ImageBuffer, sigma: f32) -> ImageBuffer {
    if sigma <= 0.01 {
        return image.clone();
    }
    let w = image.width() as usize;
    let h = image.height() as usize;
    let radius = (sigma * 3.0).ceil().max(1.0) as usize;
    let kernel = gaussian_kernel_1d(sigma, radius);

    let mut buf = vec![0.0f32; w * h * 4];
    for (src, dst) in image.data().chunks_exact(4).zip(buf.chunks_exact_mut(4)) {
        let a = src[3] as f32 / 255.0;
        dst[0] = (src[0] as f32 / 255.0) * a;
        dst[1] = (src[1] as f32 / 255.0) * a;
        dst[2] = (src[2] as f32 / 255.0) * a;
        dst[3] = a;
    }

    let mut temp = vec![0.0f32; w * h * 4];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = [0.0f32; 4];
            for (k_idx, &kw) in kernel.iter().enumerate() {
                let sx = x as isize + k_idx as isize - radius as isize;
                if sx >= 0 && (sx as usize) < w {
                    let off = (row + sx as usize) * 4;
                    acc[0] += buf[off] * kw;
                    acc[1] += buf[off + 1] * kw;
                    acc[2] += buf[off + 2] * kw;
                    acc[3] += buf[off + 3] * kw;
                }
            }
            let off = (row + x) * 4;
            temp[off..off + 4].copy_from_slice(&acc);
        }
    }

    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 4];
            for (k_idx, &kw) in kernel.iter().enumerate() {
                let sy = y as isize + k_idx as isize - radius as isize;
                if sy >= 0 && (sy as usize) < h {
                    let off = (sy as usize * w + x) * 4;
                    acc[0] += temp[off] * kw;
                    acc[1] += temp[off + 1] * kw;
                    acc[2] += temp[off + 2] * kw;
                    acc[3] += temp[off + 3] * kw;
                }
            }
            let off = (y * w + x) * 4;
            let a = acc[3].clamp(0.0, 1.0);
            if a > 1e-6 {
                out[off] = ((acc[0] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                out[off + 1] = ((acc[1] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                out[off + 2] = ((acc[2] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                out[off + 3] = (a * 255.0).round() as u8;
            }
        }
    }

    ImageBuffer::from_rgba(image.width(), image.height(), out).expect("valid feathered buffer")
}

pub fn gaussian_kernel_1d(sigma: f32, radius: usize) -> Vec<f32> {
    let mut k = Vec::with_capacity(radius * 2 + 1);
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
    let mut sum = 0.0f32;
    for i in -(radius as isize)..=(radius as isize) {
        let v = (-((i * i) as f32) * inv_2s2).exp();
        k.push(v);
        sum += v;
    }
    for v in &mut k {
        *v /= sum;
    }
    k
}
