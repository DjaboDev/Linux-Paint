//! Local interactive Object Select powered by MobileSAM ONNX (plus pure-Rust GrabCut fallback).
//!
//! Click an object to generate a clean mask; right-click to exclude regions.
//! MobileSAM encoder runs once per image (~150-350 ms on CPU) and each click decodes in <30 ms.

#[cfg(feature = "ai")]
use std::sync::Mutex;

use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use paint_core::ImageBuffer;

use crate::grabcut::grabcut_alpha;
use crate::morphology::paint_mask_line;
use crate::CutoutError;

/// Interactive point prompt in original image pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamPoint {
    pub x: f32,
    pub y: f32,
    /// `true` = foreground (include object), `false` = background (exclude).
    pub positive: bool,
}

/// Preprocessed 1024×1024 NCHW float32 tensor and scale metadata for MobileSAM.
#[derive(Debug, Clone)]
pub struct SamPreprocess {
    pub tensor: Vec<f32>,
    pub orig_w: u32,
    pub orig_h: u32,
    pub scaled_w: u32,
    pub scaled_h: u32,
    pub scale: f32,
}

/// Preprocesses an RGBA image into the standard SAM 1024×1024 padded input tensor.
pub fn preprocess_for_mobilesam(rgba: &ImageBuffer) -> Result<SamPreprocess, CutoutError> {
    let orig_w = rgba.width();
    let orig_h = rgba.height();
    if orig_w == 0 || orig_h == 0 {
        return Err(CutoutError::TooSmall);
    }
    let scale = 1024.0 / (orig_w.max(orig_h) as f32);
    let scaled_w = ((orig_w as f32) * scale).round().clamp(1.0, 1024.0) as u32;
    let scaled_h = ((orig_h as f32) * scale).round().clamp(1.0, 1024.0) as u32;

    let mut rgb = Vec::with_capacity((orig_w as usize) * (orig_h as usize) * 3);
    for px in rgba.data().chunks_exact(4) {
        let a = px[3] as f32 / 255.0;
        let inv = 1.0 - a;
        rgb.push((px[0] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
        rgb.push((px[1] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
        rgb.push((px[2] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
    }

    let src_img = FirImage::from_vec_u8(orig_w, orig_h, rgb, PixelType::U8x3)
        .map_err(|e| CutoutError::Runtime(e.to_string()))?;
    let mut resized = FirImage::new(scaled_w, scaled_h, PixelType::U8x3);
    let mut resizer = Resizer::new();
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    resizer
        .resize(&src_img, &mut resized, &opts)
        .map_err(|e| CutoutError::Runtime(e.to_string()))?;

    let resized_bytes = resized.into_vec();
    let mean = [123.675f32, 116.28, 103.53];
    let std = [58.395f32, 57.12, 57.375];
    let hw = 1024 * 1024;
    // Zero-initialized padding corresponds to normalized mean pixel value per SAM spec
    let mut tensor = vec![0.0f32; 3 * hw];
    let sw = scaled_w as usize;
    let sh = scaled_h as usize;

    for y in 0..sh {
        for x in 0..sw {
            let src_off = (y * sw + x) * 3;
            let dst_idx = y * 1024 + x;
            tensor[dst_idx] = (resized_bytes[src_off] as f32 - mean[0]) / std[0];
            tensor[hw + dst_idx] = (resized_bytes[src_off + 1] as f32 - mean[1]) / std[1];
            tensor[2 * hw + dst_idx] = (resized_bytes[src_off + 2] as f32 - mean[2]) / std[2];
        }
    }

    Ok(SamPreprocess {
        tensor,
        orig_w,
        orig_h,
        scaled_w,
        scaled_h,
        scale,
    })
}

/// Converts raw SAM mask logits (either `256×256` low-res or `orig_h×orig_w` / `1024×1024`)
/// into a full-resolution binary `0`/`255` selection mask aligned with `(orig_w, orig_h)`.
pub fn postprocess_sam_logits(
    logits: &[f32],
    mask_w: u32,
    mask_h: u32,
    scaled_w: u32,
    scaled_h: u32,
    orig_w: u32,
    orig_h: u32,
) -> Result<Vec<u8>, CutoutError> {
    if mask_w == 0 || mask_h == 0 || orig_w == 0 || orig_h == 0 {
        return Err(CutoutError::TooSmall);
    }
    let mw = mask_w as usize;
    let mh = mask_h as usize;
    if logits.len() < mw * mh {
        return Err(CutoutError::Runtime(
            "SAM decoder returned fewer logits than expected".into(),
        ));
    }

    // If decoder already returned original-size logits (as many SAM ONNX exports do via orig_im_size)
    if mask_w == orig_w && mask_h == orig_h {
        return Ok(logits[..mw * mh]
            .iter()
            .map(|&v| if v > 0.0 { 255 } else { 0 })
            .collect());
    }

    // Otherwise crop the valid `(scaled_w / 1024) * mask_w` region and bilinearly sample to `(orig_w, orig_h)`
    let valid_w = (scaled_w as f32 / 1024.0) * (mask_w as f32);
    let valid_h = (scaled_h as f32 / 1024.0) * (mask_h as f32);
    let ow = orig_w as usize;
    let oh = orig_h as usize;
    let mut out = vec![0u8; ow * oh];

    for y in 0..oh {
        let fy = ((y as f32 + 0.5) * valid_h / orig_h as f32 - 0.5).clamp(0.0, (mh - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(mh - 1);
        let ty = fy - y0 as f32;

        for x in 0..ow {
            let fx =
                ((x as f32 + 0.5) * valid_w / orig_w as f32 - 0.5).clamp(0.0, (mw - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(mw - 1);
            let tx = fx - x0 as f32;

            let v00 = logits[y0 * mw + x0];
            let v10 = logits[y0 * mw + x1];
            let v01 = logits[y1 * mw + x0];
            let v11 = logits[y1 * mw + x1];
            let top = v00 + (v10 - v00) * tx;
            let bot = v01 + (v11 - v01) * tx;
            let val = top + (bot - top) * ty;
            if val > 0.0 {
                out[y * ow + x] = 255;
            }
        }
    }
    Ok(out)
}

/// Fast pure-Rust fallback object selector using GrabCut seeded from positive/negative clicks.
/// Used immediately when MobileSAM weights are not downloaded yet or in offline environments.
pub fn fast_local_object_mask(
    rgba: &ImageBuffer,
    points: &[SamPoint],
) -> Result<Vec<u8>, CutoutError> {
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;
    if w < 4 || h < 4 {
        return Err(CutoutError::TooSmall);
    }
    if !points.iter().any(|p| p.positive) {
        return Err(CutoutError::MissingForegroundOrBackground);
    }

    let mut keep = vec![0u8; w * h];
    let mut erase = vec![0u8; w * h];
    let brush_w = ((w.min(h) as f32) * 0.06).round().clamp(6.0, 28.0) as u32;

    let mut has_neg = false;
    for p in points {
        let pt = (p.x.round() as i32, p.y.round() as i32);
        if p.positive {
            paint_mask_line(&mut keep, &mut erase, w, h, pt, pt, brush_w);
        } else {
            paint_mask_line(&mut erase, &mut keep, w, h, pt, pt, brush_w);
            has_neg = true;
        }
    }

    // If user hasn't placed any negative points yet, seed the 2px outer border as likely background
    if !has_neg {
        for x in 0..w {
            if keep[x] == 0 {
                erase[x] = 255;
            }
            if keep[(h - 1) * w + x] == 0 {
                erase[(h - 1) * w + x] = 255;
            }
        }
        for y in 0..h {
            if keep[y * w] == 0 {
                erase[y * w] = 255;
            }
            if keep[y * w + (w - 1)] == 0 {
                erase[y * w + (w - 1)] = 255;
            }
        }
    }

    let mut mask = grabcut_alpha(rgba, None, Some(&keep), Some(&erase))?;
    refine_object_mask_edges(rgba, &mut mask);
    Ok(mask)
}

/// Edge-aware boundary snapping for object selection masks.
///
/// MobileSAM operates on a 256×256 internal mask grid before upsampling, which can leave 1–2 px
/// anti-aliased rim pixels or sharp corners just outside the `logit > 0` threshold (creating a
/// faint ghost outline when the object is lifted and moved). This pass inspects up to 3 pixels
/// outside the coarse mask and absorbs only pixels that clearly belong to the object or its
/// anti-aliased edge transition relative to the local outer background, stopping immediately at
/// pure background pixels.
pub fn refine_object_mask_edges(rgba: &ImageBuffer, mask: &mut [u8]) {
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;
    if w < 5 || h < 5 || mask.len() != w * h {
        return;
    }
    let data = rgba.data();
    const N8: [(isize, isize); 8] = [
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
        (1, 1),
    ];

    let rgba_dist = |a: [f32; 4], b: [f32; 4]| -> f32 {
        let dr = a[0] - b[0];
        let dg = a[1] - b[1];
        let db = a[2] - b[2];
        let da = (a[3] - b[3]).abs();
        ((dr * dr + dg * dg + db * db) / 3.0).sqrt().max(da)
    };

    // Perform up to 3 thin 1-px edge-aware expansion sweeps (catches 1-2px AA rims + sharp corners)
    for _pass in 0..3 {
        let prev = mask.to_vec();
        let mut additions: Vec<usize> = Vec::new();

        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let idx = row + x;
                if prev[idx] > 127 {
                    continue;
                }
                let mut touches_fg = false;
                for (dx, dy) in N8 {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx >= 0
                        && ny >= 0
                        && nx < w as isize
                        && ny < h as isize
                        && prev[ny as usize * w + nx as usize] > 127
                    {
                        touches_fg = true;
                        break;
                    }
                }
                if !touches_fg {
                    continue;
                }

                // Sample local foreground (inside mask, radius 1..=3) and local outer background
                // (outside mask and NOT adjacent to mask, radius 3..=6) around (x, y)
                let mut fg_sum = [0.0f32; 4];
                let mut fg_cnt = 0.0f32;
                let mut bg_sum = [0.0f32; 4];
                let mut bg_cnt = 0.0f32;

                let y0 = y.saturating_sub(6);
                let y1 = (y + 6).min(h - 1);
                let x0 = x.saturating_sub(6);
                let x1 = (x + 6).min(w - 1);
                for sy in y0..=y1 {
                    let dy = sy as isize - y as isize;
                    let srow = sy * w;
                    for sx in x0..=x1 {
                        let dx = sx as isize - x as isize;
                        let d2 = dx * dx + dy * dy;
                        if d2 == 0 || d2 > 36 {
                            continue;
                        }
                        let sidx = srow + sx;
                        let off = sidx * 4;
                        if prev[sidx] > 127 {
                            if d2 <= 16 {
                                fg_sum[0] += data[off] as f32;
                                fg_sum[1] += data[off + 1] as f32;
                                fg_sum[2] += data[off + 2] as f32;
                                fg_sum[3] += data[off + 3] as f32;
                                fg_cnt += 1.0;
                            }
                        } else if d2 >= 9 {
                            bg_sum[0] += data[off] as f32;
                            bg_sum[1] += data[off + 1] as f32;
                            bg_sum[2] += data[off + 2] as f32;
                            bg_sum[3] += data[off + 3] as f32;
                            bg_cnt += 1.0;
                        }
                    }
                }

                if fg_cnt < 1.0 || bg_cnt < 1.0 {
                    continue;
                }
                let fg = [
                    fg_sum[0] / fg_cnt,
                    fg_sum[1] / fg_cnt,
                    fg_sum[2] / fg_cnt,
                    fg_sum[3] / fg_cnt,
                ];
                let bg = [
                    bg_sum[0] / bg_cnt,
                    bg_sum[1] / bg_cnt,
                    bg_sum[2] / bg_cnt,
                    bg_sum[3] / bg_cnt,
                ];

                let contrast = rgba_dist(fg, bg);
                if contrast < 18.0 {
                    continue;
                }

                let off = idx * 4;
                let p = [
                    data[off] as f32,
                    data[off + 1] as f32,
                    data[off + 2] as f32,
                    data[off + 3] as f32,
                ];
                let d_bg = rgba_dist(p, bg);
                let d_fg = rgba_dist(p, fg);

                // Stop immediately at pixels that match the local outer background
                if d_bg <= 8.0 {
                    continue;
                }

                // Project p onto the linear anti-aliasing segment bg -> fg
                let mut v = [0.0f32; 4];
                let mut d = [0.0f32; 4];
                let mut len2 = 0.0f32;
                let mut dot = 0.0f32;
                for ch in 0..4 {
                    v[ch] = fg[ch] - bg[ch];
                    d[ch] = p[ch] - bg[ch];
                    len2 += v[ch] * v[ch];
                    dot += d[ch] * v[ch];
                }
                let t_fg = if len2 > 1.0 {
                    (dot / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let mut res2 = 0.0f32;
                for ch in 0..4 {
                    let diff = d[ch] - t_fg * v[ch];
                    res2 += diff * diff;
                }
                let residual = (res2 / 4.0).sqrt();

                // Absorb pixel if it is closer to foreground OR clearly an anti-aliased edge
                // transition pixel (at least 6% toward fg along the bg->fg blend line)
                let is_aa_edge = t_fg >= 0.06 && residual <= 28.0 && d_bg > 10.0;
                let is_fg_like = d_fg < d_bg * 0.9;
                if is_aa_edge || is_fg_like {
                    additions.push(idx);
                }
            }
        }

        if additions.is_empty() {
            break;
        }
        for idx in additions {
            mask[idx] = 255;
        }
    }
}

#[cfg(feature = "ai")]
mod onnx {
    use ort::session::Session;
    use ort::value::Tensor;

    use super::*;
    use crate::models::{model_path, shared_ort_env, ModelId};

    static ENCODER_SESSION: Mutex<Option<Session>> = Mutex::new(None);
    static DECODER_SESSION: Mutex<Option<Session>> = Mutex::new(None);

    /// Cached image embedding from MobileSAM encoder so repeated clicks decode in <30 ms.
    #[derive(Debug, Clone)]
    pub struct SamEmbedding {
        pub data: Vec<f32>,
        pub shape: Vec<usize>,
        pub source: ImageBuffer,
        pub orig_w: u32,
        pub orig_h: u32,
        pub scaled_w: u32,
        pub scaled_h: u32,
        pub scale: f32,
    }

    fn ensure_session(
        slot: &Mutex<Option<Session>>,
        id: ModelId,
    ) -> Result<std::sync::MutexGuard<'_, Option<Session>>, CutoutError> {
        let path = model_path(id);
        if !path.is_file() {
            return Err(CutoutError::ModelNotDownloaded);
        }
        let mut guard = slot
            .lock()
            .map_err(|_| CutoutError::Runtime("MobileSAM session lock poisoned".into()))?;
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
        Ok(guard)
    }

    /// Runs the MobileSAM image encoder once for `rgba` and returns a reusable `SamEmbedding`.
    pub fn encode_image_mobilesam(rgba: &ImageBuffer) -> Result<SamEmbedding, CutoutError> {
        let prep = preprocess_for_mobilesam(rgba)?;

        let mut guard = ensure_session(&ENCODER_SESSION, ModelId::MobileSamEncoder)?;
        let session = guard.as_mut().unwrap();
        let in_info = &session.inputs()[0];
        let in_name = in_info.name().to_string();
        let in_rank = in_info
            .dtype()
            .tensor_shape()
            .map(|s| s.len())
            .unwrap_or(4);

        let outputs = if in_rank == 3 {
            // Acly/MobileSAM encoder expects rank-3 HWC float32 [H, W, 3] in [0..255]
            let sw = prep.scaled_w as usize;
            let sh = prep.scaled_h as usize;
            let orig_w = rgba.width();
            let orig_h = rgba.height();
            let mut rgb = Vec::with_capacity((orig_w as usize) * (orig_h as usize) * 3);
            for px in rgba.data().chunks_exact(4) {
                let a = px[3] as f32 / 255.0;
                let inv = 1.0 - a;
                rgb.push((px[0] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
                rgb.push((px[1] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
                rgb.push((px[2] as f32 * a + 128.0 * inv).round().clamp(0.0, 255.0) as u8);
            }
            let src_img = FirImage::from_vec_u8(orig_w, orig_h, rgb, PixelType::U8x3)
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;
            let mut resized = FirImage::new(prep.scaled_w, prep.scaled_h, PixelType::U8x3);
            let mut resizer = Resizer::new();
            let opts =
                ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
            resizer
                .resize(&src_img, &mut resized, &opts)
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;
            let hwc_f32: Vec<f32> = resized.into_vec().into_iter().map(|b| b as f32).collect();
            let input_tensor = Tensor::from_array(([sh, sw, 3usize], hwc_f32))
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;
            session
                .run(ort::inputs![in_name.as_str() => input_tensor])
                .map_err(|e| CutoutError::Runtime(e.to_string()))?
        } else {
            let input_tensor = Tensor::from_array(([1usize, 3, 1024, 1024], prep.tensor))
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;
            session
                .run(ort::inputs![in_name.as_str() => input_tensor])
                .map_err(|e| CutoutError::Runtime(e.to_string()))?
        };
        let (shape, slice) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let shape_vec: Vec<usize> = shape.iter().map(|&d| d as usize).collect();

        Ok(SamEmbedding {
            data: slice.to_vec(),
            shape: shape_vec,
            source: rgba.clone(),
            orig_w: prep.orig_w,
            orig_h: prep.orig_h,
            scaled_w: prep.scaled_w,
            scaled_h: prep.scaled_h,
            scale: prep.scale,
        })
    }

    /// Runs the MobileSAM mask decoder for `points` using a previously computed `SamEmbedding`.
    pub fn decode_points_mobilesam(
        emb: &SamEmbedding,
        points: &[SamPoint],
    ) -> Result<Vec<u8>, CutoutError> {
        if points.is_empty() {
            return Err(CutoutError::MissingForegroundOrBackground);
        }

        // Standard SAM ONNX convention: append padding point (0, 0) with label -1.0
        let n = points.len() + 1;
        let mut coords = Vec::with_capacity(n * 2);
        let mut labels = Vec::with_capacity(n);
        for p in points {
            coords.push(p.x * emb.scale);
            coords.push(p.y * emb.scale);
            labels.push(if p.positive { 1.0f32 } else { 0.0f32 });
        }
        coords.push(0.0);
        coords.push(0.0);
        labels.push(-1.0);

        let emb_tensor = Tensor::from_array((emb.shape.clone(), emb.data.clone()))
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let coords_tensor = Tensor::from_array(([1usize, n, 2], coords))
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let labels_tensor = Tensor::from_array(([1usize, n], labels))
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let mask_in_tensor = Tensor::from_array(([1usize, 1, 256, 256], vec![0.0f32; 256 * 256]))
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let has_mask_tensor = Tensor::from_array(([1usize], vec![0.0f32]))
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let orig_size_tensor =
            Tensor::from_array(([2usize], vec![emb.orig_h as f32, emb.orig_w as f32]))
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;

        let mut guard = ensure_session(&DECODER_SESSION, ModelId::MobileSamDecoder)?;
        let session = guard.as_mut().unwrap();

        // Dynamically bind only the inputs this decoder export actually expects
        let input_names: Vec<String> = session.inputs().iter().map(|i| i.name().to_string()).collect();
        let mut inputs: Vec<(String, ort::value::DynValue)> = Vec::with_capacity(input_names.len());
        for name in &input_names {
            let val: ort::value::DynValue = match name.as_str() {
                "image_embeddings" => emb_tensor.clone().into_dyn(),
                "point_coords" => coords_tensor.clone().into_dyn(),
                "point_labels" => labels_tensor.clone().into_dyn(),
                "mask_input" => mask_in_tensor.clone().into_dyn(),
                "has_mask_input" => has_mask_tensor.clone().into_dyn(),
                "orig_im_size" => orig_size_tensor.clone().into_dyn(),
                other => {
                    return Err(CutoutError::Runtime(format!(
                        "Unsupported MobileSAM decoder input: {other}"
                    )));
                }
            };
            inputs.push((name.clone(), val));
        }

        let outputs = session
            .run(inputs)
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;

        // Locate masks output (first 4D tensor, typically `masks` or `low_res_masks`)
        let mut chosen: Option<(Vec<usize>, Vec<f32>)> = None;
        for (_, val) in outputs.iter() {
            if let Ok((shape, slice)) = val.try_extract_tensor::<f32>()
                && shape.len() == 4
            {
                let dims: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
                if dims[2] >= 64 && dims[3] >= 64 {
                    chosen = Some((dims, slice.to_vec()));
                    break;
                }
            }
        }
        let (dims, data) = chosen
            .ok_or_else(|| CutoutError::Runtime("MobileSAM decoder produced no mask tensor".into()))?;
        let mh = dims[2] as u32;
        let mw = dims[3] as u32;
        let plane = (mh as usize) * (mw as usize);
        let mut mask = if mw == emb.orig_w && mh == emb.orig_h {
            // Decoder already unpadded and resized masks to original image coordinates
            data[..plane]
                .iter()
                .map(|&v| if v > 0.0 { 255u8 } else { 0u8 })
                .collect()
        } else {
            postprocess_sam_logits(
                &data[..plane],
                mw,
                mh,
                emb.scaled_w,
                emb.scaled_h,
                emb.orig_w,
                emb.orig_h,
            )?
        };
        refine_object_mask_edges(&emb.source, &mut mask);
        Ok(mask)
    }
}

#[cfg(feature = "ai")]
pub use onnx::{decode_points_mobilesam, encode_image_mobilesam, SamEmbedding};
