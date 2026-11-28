use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use md5::{Digest, Md5};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use paint_core::ImageBuffer;

use crate::CutoutError;

pub const MODEL_URL: &str = "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-general-bb_swin_v1_tiny-epoch_232.onnx";
pub const MODEL_MD5: &str = "4fab47adc4ff364be1713e97b7e66334";

static SESSION: Mutex<Option<(Environment, Session)>> = Mutex::new(None);

/// Reuses the exact same cache path as Linux Paint 0.4.x so users never re-download the 220 MB model.
pub fn model_path() -> PathBuf {
    let cache_root = std::env::var_os("XDG_CACHE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".cache")
        });
    cache_root
        .join("LinuxPaint")
        .join("models")
        .join("birefnet-general-lite.onnx")
}

pub fn model_exists() -> bool {
    model_path().is_file()
}

pub fn download_model<F>(progress: F, cancel: &AtomicBool) -> Result<PathBuf, CutoutError>
where
    F: Fn(i32),
{
    let path = model_path();
    if path.is_file() {
        progress(100);
        return Ok(path);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_name = format!(
        "{}.{}.download",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("model.onnx"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);

    let result = (|| -> Result<PathBuf, CutoutError> {
        let response = ureq::get(MODEL_URL)
            .header("User-Agent", "LinuxPaint/0.5")
            .call()
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;

        let total: u64 = response
            .headers()
            .get("Content-Length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        let mut reader = response.into_body().into_reader();
        let mut file = File::create(&tmp_path)?;
        let mut hasher = Md5::new();
        let mut buf = vec![0u8; 256 * 1024];
        let mut count: u64 = 0;

        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(CutoutError::Cancelled);
            }
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            count += n as u64;
            if total > 0 {
                let pct = ((count as f64 * 100.0) / total as f64).round() as i32;
                progress(pct.min(99));
            } else {
                progress(-1);
            }
        }
        file.flush()?;
        drop(file);

        let digest = format!("{:x}", hasher.finalize());
        if digest != MODEL_MD5 {
            return Err(CutoutError::IntegrityMismatch);
        }

        fs::rename(&tmp_path, &path)?;
        progress(100);
        Ok(path)
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

/// Runs local BiRefNet General Lite segmentation via ONNX Runtime.
pub fn ai_alpha(rgba: &ImageBuffer) -> Result<Vec<u8>, CutoutError> {
    let path = model_path();
    if !path.is_file() {
        return Err(CutoutError::ModelNotDownloaded);
    }

    let orig_w = rgba.width();
    let orig_h = rgba.height();

    // Composite transparent pixels over neutral gray (128) for analysis only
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
    let mut resized = FirImage::new(1024, 1024, PixelType::U8x3);
    let mut resizer = Resizer::new();
    let opts = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    resizer
        .resize(&src_img, &mut resized, &opts)
        .map_err(|e| CutoutError::Runtime(e.to_string()))?;

    let resized_bytes = resized.into_vec();
    let mean = [0.485f32, 0.456, 0.406];
    let std = [0.229f32, 0.224, 0.225];
    let hw = 1024 * 1024;
    let mut tensor_data = vec![0.0f32; 3 * hw];
    for i in 0..hw {
        let off = i * 3;
        tensor_data[i] = (resized_bytes[off] as f32 / 255.0 - mean[0]) / std[0];
        tensor_data[hw + i] = (resized_bytes[off + 1] as f32 / 255.0 - mean[1]) / std[1];
        tensor_data[2 * hw + i] = (resized_bytes[off + 2] as f32 / 255.0 - mean[2]) / std[2];
    }

    let input_tensor = Tensor::from_array(([1usize, 3, 1024, 1024], tensor_data))
        .map_err(|e| CutoutError::Runtime(e.to_string()))?;

    let logits_vec: Vec<f32> = {
        let mut guard = SESSION
            .lock()
            .map_err(|_| CutoutError::Runtime("ONNX session lock poisoned".into()))?;
        if guard.is_none() {
            let env = ort::init()
                .with_name("LinuxPaint")
                .with_telemetry(false)
                .build()
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;
            let threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2)
                .clamp(1, 4);
            let session = Session::builder(&env)
                .map_err(|e| CutoutError::Runtime(e.to_string()))?
                .with_intra_threads(threads)
                .map_err(|e| CutoutError::Runtime(e.to_string()))?
                .commit_from_file(&path)
                .map_err(|e| CutoutError::Runtime(e.to_string()))?;
            *guard = Some((env, session));
        }
        let (_, session) = guard.as_mut().unwrap();
        let input_name = session.inputs()[0].name().to_string();
        let outputs = session
            .run(ort::inputs![input_name.as_str() => input_tensor])
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        let (_, slice) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| CutoutError::Runtime(e.to_string()))?;
        slice.iter().take(hw).copied().collect()
    };

    let mut probs = Vec::with_capacity(hw);
    let mut low = f32::MAX;
    let mut high = f32::MIN;
    for &logit in &logits_vec {
        let p = 1.0 / (1.0 + (-logit.clamp(-60.0, 60.0)).exp());
        if p < low {
            low = p;
        }
        if p > high {
            high = p;
        }
        probs.push(p);
    }

    let range = high - low;
    let mask_1024: Vec<u8> = probs
        .into_iter()
        .map(|p| {
            let norm = if range > 1e-6 { (p - low) / range } else { p };
            (norm.clamp(0.0, 1.0) * 255.0).round() as u8
        })
        .collect();

    let mask_img = FirImage::from_vec_u8(1024, 1024, mask_1024, PixelType::U8)
        .map_err(|e| CutoutError::Runtime(e.to_string()))?;
    let mut out_mask = FirImage::new(orig_w, orig_h, PixelType::U8);
    resizer
        .resize(&mask_img, &mut out_mask, &opts)
        .map_err(|e| CutoutError::Runtime(e.to_string()))?;

    Ok(out_mask.into_vec())
}
