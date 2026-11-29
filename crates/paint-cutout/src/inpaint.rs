//! Local Smart Erase (Generative Erase equivalent) powered by LaMa ONNX inpainting,
//! with smart ROI cropping, feathered boundary compositing, and a fast pure-Rust fallback.

#[cfg(feature = "ai")]
use std::sync::Mutex;

use paint_core::{ImageBuffer, Rect, Rgba};

use crate::morphology::{dilate_ellipse, gaussian_blur_u8};
use crate::CutoutError;

/// Computes a generous context ROI around the painted mask (`mask > 127`) so LaMa inpaints
/// local details at high resolution without downsampling the whole photo.
pub fn compute_inpaint_roi(img_w: u32, img_h: u32, mask: &[u8]) -> Option<Rect> {
    let w = img_w as usize;
    let h = img_h as usize;
    if mask.len() != w * h || w == 0 || h == 0 {
        return None;
    }

    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut any = false;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            if mask[row + x] > 127 {
                any = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !any {
        return None;
    }

    let bw = (max_x - min_x + 1) as i32;
    let bh = (max_y - min_y + 1) as i32;
    let cx = min_x as i32 + bw / 2;
    let cy = min_y as i32 + bh / 2;

    // Context window is at least 512 px or 2.5× the mask size, clamped to image dimensions
    let side = ((bw.max(bh) as f32 * 2.5).ceil() as i32).max(512);
    let rw = side.min(img_w as i32);
    let rh = side.min(img_h as i32);

    let x0 = (cx - rw / 2).clamp(0, (img_w as i32 - rw).max(0));
    let y0 = (cy - rh / 2).clamp(0, (img_h as i32 - rh).max(0));
    Some(Rect::new(x0, y0, rw, rh))
}

/// Composites `inpainted_roi` back into `source` ONLY inside the masked region, using a soft
/// feathered transition so unmasked pixels remain bit-for-bit untouched.
pub fn composite_inpainted_roi(
    source: &ImageBuffer,
    roi: Rect,
    inpainted_roi: &ImageBuffer,
    mask_full: &[u8],
    feather_px: u32,
) -> ImageBuffer {
    let w = source.width() as usize;
    let h = source.height() as usize;
    let rw = roi.w.max(0) as usize;
    let rh = roi.h.max(0) as usize;

    // Extract ROI binary mask, dilate slightly for clean seam coverage, then feather
    let mut roi_mask = vec![0u8; rw * rh];
    for ry in 0..rh {
        let sy = roi.y as usize + ry;
        if sy >= h {
            continue;
        }
        for rx in 0..rw {
            let sx = roi.x as usize + rx;
            if sx < w && mask_full[sy * w + sx] > 127 {
                roi_mask[ry * rw + rx] = 255;
            }
        }
    }

    let dilated = if feather_px > 0 {
        dilate_ellipse(&roi_mask, rw, rh, 2)
    } else {
        roi_mask
    };
    let soft_mask = if feather_px > 0 {
        gaussian_blur_u8(&dilated, rw, rh, feather_px as usize)
    } else {
        dilated
    };

    let mut out = source.clone();
    let out_data = out.data_mut();
    let inp_data = inpainted_roi.data();
    let inp_w = inpainted_roi.width() as usize;

    for ry in 0..rh.min(inpainted_roi.height() as usize) {
        let sy = roi.y as usize + ry;
        if sy >= h {
            continue;
        }
        for rx in 0..rw.min(inp_w) {
            let sx = roi.x as usize + rx;
            if sx >= w {
                continue;
            }
            let m = soft_mask[ry * rw + rx];
            if m == 0 {
                continue;
            }
            let dst_off = (sy * w + sx) * 4;
            let src_off = (ry * inp_w + rx) * 4;
            if m == 255 {
                out_data[dst_off] = inp_data[src_off];
                out_data[dst_off + 1] = inp_data[src_off + 1];
                out_data[dst_off + 2] = inp_data[src_off + 2];
                out_data[dst_off + 3] = inp_data[src_off + 3];
            } else {
                let t = m as f32 / 255.0;
                let inv = 1.0 - t;
                out_data[dst_off] =
                    (out_data[dst_off] as f32 * inv + inp_data[src_off] as f32 * t).round() as u8;
                out_data[dst_off + 1] = (out_data[dst_off + 1] as f32 * inv
                    + inp_data[src_off + 1] as f32 * t)
                    .round() as u8;
                out_data[dst_off + 2] = (out_data[dst_off + 2] as f32 * inv
                    + inp_data[src_off + 2] as f32 * t)
                    .round() as u8;
                out_data[dst_off + 3] = (out_data[dst_off + 3] as f32 * inv
                    + inp_data[src_off + 3] as f32 * t)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Diffuses the alpha channel from unmasked surrounding pixels into the masked area.
/// - For fully opaque regions, returns `255` everywhere immediately.
/// - For objects on a transparent canvas/layer, smoothly diffuses `alpha = 0` so erasing
///   removes the object cleanly to true transparency instead of painting an opaque gray blob.
fn inpaint_alpha_channel(crop: &ImageBuffer, roi_mask: &[bool]) -> Vec<u8> {
    let rw = crop.width() as usize;
    let rh = crop.height() as usize;
    let n = rw * rh;

    let mut any_transparent = false;
    let mut sum_a = 0.0f64;
    let mut cnt = 0usize;
    for (i, &masked) in roi_mask.iter().enumerate().take(n) {
        if !masked {
            let a = crop.data()[i * 4 + 3];
            if a < 255 {
                any_transparent = true;
            }
            sum_a += a as f64;
            cnt += 1;
        }
    }
    if !any_transparent {
        return vec![255u8; n];
    }

    let avg_a = if cnt > 0 {
        (sum_a / cnt as f64) as f32
    } else {
        0.0
    };
    let mut alpha = vec![0.0f32; n];
    for i in 0..n {
        alpha[i] = if roi_mask[i] {
            avg_a
        } else {
            crop.data()[i * 4 + 3] as f32
        };
    }

    // Harmonic SOR relaxation for smooth alpha continuation
    let omega = 1.65f32;
    for _ in 0..90 {
        for ry in 1..rh.saturating_sub(1) {
            let row = ry * rw;
            for rx in 1..rw.saturating_sub(1) {
                let idx = row + rx;
                if !roi_mask[idx] {
                    continue;
                }
                let nb = 0.25
                    * (alpha[idx - 1] + alpha[idx + 1] + alpha[idx - rw] + alpha[idx + rw]);
                alpha[idx] += omega * (nb - alpha[idx]);
            }
        }
    }

    alpha
        .into_iter()
        .map(|a| {
            let v = a.round().clamp(0.0, 255.0) as u8;
            if v < 8 { 0 } else { v }
        })
        .collect()
}

/// Fast pure-Rust harmonic diffusion inpainter (instant local fallback when LaMa weights are not
/// downloaded yet, and deterministic reference for headless unit tests).
pub fn fast_diffusion_inpaint(
    source: &ImageBuffer,
    mask_full: &[u8],
) -> Result<ImageBuffer, CutoutError> {
    let Some(roi) = compute_inpaint_roi(source.width(), source.height(), mask_full) else {
        return Ok(source.clone());
    };
    let crop = source
        .crop(roi)
        .map_err(|e| CutoutError::Runtime(e.to_string()))?;
    let rw = crop.width() as usize;
    let rh = crop.height() as usize;
    let w = source.width() as usize;

    let mut roi_mask = vec![false; rw * rh];
    let mut sum_rgb = [0.0f64; 3];
    let mut border_cnt = 0usize;
    for ry in 0..rh {
        let sy = roi.y as usize + ry;
        for rx in 0..rw {
            let sx = roi.x as usize + rx;
            let m = mask_full[sy * w + sx] > 127;
            roi_mask[ry * rw + rx] = m;
            if !m {
                let px = crop.get_pixel(rx as u32, ry as u32);
                sum_rgb[0] += px.r as f64;
                sum_rgb[1] += px.g as f64;
                sum_rgb[2] += px.b as f64;
                border_cnt += 1;
            }
        }
    }
    let avg = if border_cnt > 0 {
        [
            (sum_rgb[0] / border_cnt as f64) as f32,
            (sum_rgb[1] / border_cnt as f64) as f32,
            (sum_rgb[2] / border_cnt as f64) as f32,
        ]
    } else {
        [128.0, 128.0, 128.0]
    };

    let mut buf = vec![0.0f32; rw * rh * 3];
    for ry in 0..rh {
        for rx in 0..rw {
            let idx = ry * rw + rx;
            if roi_mask[idx] {
                buf[idx * 3] = avg[0];
                buf[idx * 3 + 1] = avg[1];
                buf[idx * 3 + 2] = avg[2];
            } else {
                let px = crop.get_pixel(rx as u32, ry as u32);
                buf[idx * 3] = px.r as f32;
                buf[idx * 3 + 1] = px.g as f32;
                buf[idx * 3 + 2] = px.b as f32;
            }
        }
    }

    // Gauss-Seidel SOR harmonic relaxation converges smoothly in ~90 sweeps
    let omega = 1.65f32;
    for _ in 0..90 {
        for ry in 1..rh.saturating_sub(1) {
            for rx in 1..rw.saturating_sub(1) {
                let idx = ry * rw + rx;
                if !roi_mask[idx] {
                    continue;
                }
                let l = (idx - 1) * 3;
                let r = (idx + 1) * 3;
                let u = (idx - rw) * 3;
                let d = (idx + rw) * 3;
                let c = idx * 3;
                for ch in 0..3 {
                    let nb = 0.25 * (buf[l + ch] + buf[r + ch] + buf[u + ch] + buf[d + ch]);
                    buf[c + ch] += omega * (nb - buf[c + ch]);
                }
            }
        }
    }

    let inpainted_alpha = inpaint_alpha_channel(&crop, &roi_mask);
    let mut inpainted = ImageBuffer::blank(crop.width(), crop.height(), Rgba::TRANSPARENT);
    let data = inpainted.data_mut();
    for i in 0..(rw * rh) {
        let a = inpainted_alpha[i];
        if a == 0 {
            data[i * 4..i * 4 + 4].copy_from_slice(&[0, 0, 0, 0]);
        } else {
            data[i * 4] = buf[i * 3].round().clamp(0.0, 255.0) as u8;
            data[i * 4 + 1] = buf[i * 3 + 1].round().clamp(0.0, 255.0) as u8;
            data[i * 4 + 2] = buf[i * 3 + 2].round().clamp(0.0, 255.0) as u8;
            data[i * 4 + 3] = a;
        }
    }

    Ok(composite_inpainted_roi(source, roi, &inpainted, mask_full, 2))
}

#[cfg(feature = "ai")]
mod onnx {
    use fast_image_resize::images::Image as FirImage;
    use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
    use ort::session::Session;
    use ort::value::Tensor;

    use super::*;
    use crate::models::{model_path, shared_ort_env, ModelId};

    static LAMA_SESSION: Mutex<Option<Session>> = Mutex::new(None);

    /// Runs local LaMa ONNX inpainting (`lama_fp32.onnx`) on the masked area and composites the
    /// result seamlessly back into `source`.
    pub fn lama_inpaint(
        source: &ImageBuffer,
        mask_full: &[u8],
    ) -> Result<ImageBuffer, CutoutError> {
        let path = model_path(ModelId::LaMaInpaint);
        if !path.is_file() {
            return Err(CutoutError::ModelNotDownloaded);
        }
        let Some(roi) = compute_inpaint_roi(source.width(), source.height(), mask_full) else {
            return Ok(source.clone());
        };
        let crop = source
            .crop(roi)
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let rw = crop.width();
        let rh = crop.height();
        let w = source.width() as usize;

        // Extract and slightly dilate ROI mask (+3px) so object halos are fully covered by LaMa
        let mut roi_mask = vec![0u8; (rw as usize) * (rh as usize)];
        for ry in 0..(rh as usize) {
            let sy = roi.y as usize + ry;
            for rx in 0..(rw as usize) {
                let sx = roi.x as usize + rx;
                if mask_full[sy * w + sx] > 127 {
                    roi_mask[ry * rw as usize + rx] = 255;
                }
            }
        }
        let dilated_mask = dilate_ellipse(&roi_mask, rw as usize, rh as usize, 3);
        let roi_mask_bool: Vec<bool> = dilated_mask.iter().map(|&v| v > 127).collect();
        let inpainted_alpha = inpaint_alpha_channel(&crop, &roi_mask_bool);

        // Fast path: if every masked pixel sits on a completely transparent background, erase
        // directly to true transparency without wasting seconds running LaMa on empty alpha!
        let all_masked_transparent = roi_mask_bool
            .iter()
            .zip(inpainted_alpha.iter())
            .filter(|&(&m, _)| m)
            .all(|(_, &a)| a == 0);
        if all_masked_transparent {
            let blank_roi = ImageBuffer::blank(rw, rh, Rgba::TRANSPARENT);
            return Ok(composite_inpainted_roi(source, roi, &blank_roi, mask_full, 2));
        }

        // Prepare RGB (composite over neutral gray if partially transparent)
        let mut rgb = Vec::with_capacity((rw as usize) * (rh as usize) * 3);
        for px in crop.data().chunks_exact(4) {
            let a = px[3] as f32 / 255.0;
            let inv = 1.0 - a;
            rgb.push((px[0] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
            rgb.push((px[1] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
            rgb.push((px[2] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
        }

        let mut resizer = Resizer::new();
        let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));

        let src_rgb = FirImage::from_vec_u8(rw, rh, rgb, PixelType::U8x3)
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let mut rgb_512 = FirImage::new(512, 512, PixelType::U8x3);
        resizer
            .resize(&src_rgb, &mut rgb_512, &opts)
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;

        let src_m = FirImage::from_vec_u8(rw, rh, dilated_mask, PixelType::U8)
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let mut mask_512 = FirImage::new(512, 512, PixelType::U8);
        resizer
            .resize(
                &src_m,
                &mut mask_512,
                &ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Box)),
            )
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;

        let hw = 512 * 512;
        let rgb_bytes = rgb_512.into_vec();
        let mask_bytes = mask_512.into_vec();
        let mut img_tensor_data = vec![0.0f32; 3 * hw];
        let mut mask_tensor_data = vec![0.0f32; hw];
        for i in 0..hw {
            let off = i * 3;
            img_tensor_data[i] = rgb_bytes[off] as f32 / 255.0;
            img_tensor_data[hw + i] = rgb_bytes[off + 1] as f32 / 255.0;
            img_tensor_data[2 * hw + i] = rgb_bytes[off + 2] as f32 / 255.0;
            mask_tensor_data[i] = if mask_bytes[i] > 16 { 1.0 } else { 0.0 };
        }

        let img_tensor = Tensor::from_array(([1usize, 3, 512, 512], img_tensor_data))
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let mask_tensor = Tensor::from_array(([1usize, 1, 512, 512], mask_tensor_data))
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;

        let out_f32: Vec<f32> = {
            let mut guard = LAMA_SESSION
                .lock()
                .map_err(|_| CutoutError::Runtime("LaMa session lock poisoned".into()))?;
            if guard.is_none() {
                let env = shared_ort_env()?;
                let threads = std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(2)
                    .clamp(1, 4);
                let session = Session::builder(env)
                    .map_err(|e| CutoutError::Runtime(e.to_string()))?
                    .with_intra_threads(threads)
                    .map_err(|e| CutoutError::Runtime(e.to_string()))?
                    .commit_from_file(&path)
                    .map_err(|e| CutoutError::Runtime(e.to_string()))?;
                *guard = Some(session);
            }
            let session = guard.as_mut().unwrap();
            let in_names: Vec<String> = session
                .inputs()
                .iter()
                .map(|i| i.name().to_string())
                .collect();
            let img_name = in_names
                .iter()
                .find(|n| n.to_ascii_lowercase().contains("image"))
                .cloned()
                .unwrap_or_else(|| in_names[0].clone());
            let mask_name = in_names
                .iter()
                .find(|n| n.to_ascii_lowercase().contains("mask"))
                .cloned()
                .unwrap_or_else(|| in_names.get(1).cloned().unwrap_or_else(|| "mask".into()));

            let outputs = session
                .run(ort::inputs![
                    img_name.as_str() => img_tensor,
                    mask_name.as_str() => mask_tensor,
                ])
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;
            let (_, slice) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;
            slice.iter().take(3 * hw).copied().collect()
        };

        // Detect whether this LaMa ONNX export outputs [0..1] or [0..255]
        let max_val = out_f32
            .iter()
            .copied()
            .fold(0.0f32, f32::max);
        let scale = if max_val <= 1.5 { 255.0 } else { 1.0 };

        let mut out_rgb_512 = vec![0u8; hw * 3];
        for i in 0..hw {
            out_rgb_512[i * 3] = (out_f32[i] * scale).round().clamp(0.0, 255.0) as u8;
            out_rgb_512[i * 3 + 1] = (out_f32[hw + i] * scale).round().clamp(0.0, 255.0) as u8;
            out_rgb_512[i * 3 + 2] = (out_f32[2 * hw + i] * scale).round().clamp(0.0, 255.0) as u8;
        }

        let out_512_img = FirImage::from_vec_u8(512, 512, out_rgb_512, PixelType::U8x3)
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let mut out_roi_rgb = FirImage::new(rw, rh, PixelType::U8x3);
        resizer
            .resize(&out_512_img, &mut out_roi_rgb, &opts)
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;

        let roi_bytes = out_roi_rgb.into_vec();
        let mut inpainted_roi = ImageBuffer::blank(rw, rh, Rgba::TRANSPARENT);
        let dst = inpainted_roi.data_mut();
        for i in 0..((rw as usize) * (rh as usize)) {
            let a = inpainted_alpha[i];
            if a == 0 {
                dst[i * 4..i * 4 + 4].copy_from_slice(&[0, 0, 0, 0]);
            } else {
                dst[i * 4] = roi_bytes[i * 3];
                dst[i * 4 + 1] = roi_bytes[i * 3 + 1];
                dst[i * 4 + 2] = roi_bytes[i * 3 + 2];
                dst[i * 4 + 3] = a;
            }
        }

        Ok(composite_inpainted_roi(source, roi, &inpainted_roi, mask_full, 3))
    }
}

#[cfg(feature = "ai")]
pub use onnx::lama_inpaint;
