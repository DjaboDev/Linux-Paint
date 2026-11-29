//! Unified local ONNX model registry, cache inspector, and streaming downloader.
//!
//! All models live in `$XDG_CACHE_HOME/LinuxPaint/models` (or `~/.cache/LinuxPaint/models`)
//! and execute 100% locally via ONNX Runtime (`ort`).

use std::fs;
use std::path::PathBuf;
#[cfg(feature = "ai")]
use std::sync::atomic::{AtomicBool, Ordering};

use crate::CutoutError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelId {
    BiRefNet,
    MobileSamEncoder,
    MobileSamDecoder,
    LaMaInpaint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelGroup {
    BackgroundRemoval,
    ObjectSelect,
    SmartErase,
}

#[derive(Debug, Clone, Copy)]
pub struct ModelSpec {
    pub id: ModelId,
    pub filename: &'static str,
    pub url: &'static str,
    pub md5: Option<&'static str>,
    pub approx_mb: u32,
}

pub const BIREFNET_SPEC: ModelSpec = ModelSpec {
    id: ModelId::BiRefNet,
    filename: "birefnet-general-lite.onnx",
    url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-general-bb_swin_v1_tiny-epoch_232.onnx",
    md5: Some("4fab47adc4ff364be1713e97b7e66334"),
    approx_mb: 214,
};

pub const MOBILESAM_ENCODER_SPEC: ModelSpec = ModelSpec {
    id: ModelId::MobileSamEncoder,
    filename: "mobile_sam_image_encoder.onnx",
    url: "https://huggingface.co/Acly/MobileSAM/resolve/main/mobile_sam_image_encoder.onnx",
    md5: None,
    approx_mb: 25,
};

pub const MOBILESAM_DECODER_SPEC: ModelSpec = ModelSpec {
    id: ModelId::MobileSamDecoder,
    filename: "sam_mask_decoder_single.onnx",
    url: "https://huggingface.co/Acly/MobileSAM/resolve/main/sam_mask_decoder_single.onnx",
    md5: None,
    approx_mb: 16,
};

pub const LAMA_INPAINT_SPEC: ModelSpec = ModelSpec {
    id: ModelId::LaMaInpaint,
    filename: "lama_fp32.onnx",
    url: "https://huggingface.co/Carve/LaMa-ONNX/resolve/main/lama_fp32.onnx",
    md5: None,
    approx_mb: 208,
};

impl ModelId {
    pub const ALL: [Self; 4] = [
        Self::BiRefNet,
        Self::MobileSamEncoder,
        Self::MobileSamDecoder,
        Self::LaMaInpaint,
    ];

    pub fn spec(self) -> &'static ModelSpec {
        match self {
            Self::BiRefNet => &BIREFNET_SPEC,
            Self::MobileSamEncoder => &MOBILESAM_ENCODER_SPEC,
            Self::MobileSamDecoder => &MOBILESAM_DECODER_SPEC,
            Self::LaMaInpaint => &LAMA_INPAINT_SPEC,
        }
    }
}

impl ModelGroup {
    pub const ALL: [Self; 3] = [Self::BackgroundRemoval, Self::ObjectSelect, Self::SmartErase];

    pub fn models(self) -> &'static [ModelId] {
        match self {
            Self::BackgroundRemoval => &[ModelId::BiRefNet],
            Self::ObjectSelect => &[ModelId::MobileSamEncoder, ModelId::MobileSamDecoder],
            Self::SmartErase => &[ModelId::LaMaInpaint],
        }
    }

    pub fn title_key(self) -> &'static str {
        match self {
            Self::BackgroundRemoval => "Remove background",
            Self::ObjectSelect => "Object select (AI)",
            Self::SmartErase => "Smart erase (local AI)",
        }
    }

    pub fn model_display_name(self) -> &'static str {
        match self {
            Self::BackgroundRemoval => "BiRefNet General Lite (MIT)",
            Self::ObjectSelect => "MobileSAM Encoder + Decoder (Apache-2.0)",
            Self::SmartErase => "LaMa Inpainting ONNX (Apache-2.0)",
        }
    }

    pub fn approx_mb(self) -> u32 {
        self.models().iter().map(|m| m.spec().approx_mb).sum()
    }
}

/// Shared cache directory for all local Linux Paint AI models.
pub fn models_dir() -> PathBuf {
    let cache_root = std::env::var_os("XDG_CACHE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".cache")
        });
    cache_root.join("LinuxPaint").join("models")
}

pub fn model_path(id: ModelId) -> PathBuf {
    models_dir().join(id.spec().filename)
}

pub fn model_exists(id: ModelId) -> bool {
    model_path(id).is_file()
}

pub fn group_ready(group: ModelGroup) -> bool {
    group.models().iter().all(|&id| model_exists(id))
}

pub fn group_disk_bytes(group: ModelGroup) -> u64 {
    group
        .models()
        .iter()
        .filter_map(|&id| fs::metadata(model_path(id)).ok())
        .map(|m| m.len())
        .sum()
}

pub fn total_cache_bytes() -> u64 {
    ModelId::ALL
        .iter()
        .filter_map(|&id| fs::metadata(model_path(id)).ok())
        .map(|m| m.len())
        .sum()
}

pub fn delete_group(group: ModelGroup) -> Result<(), CutoutError> {
    for &id in group.models() {
        let p = model_path(id);
        if p.is_file() {
            fs::remove_file(p)?;
        }
    }
    Ok(())
}

/// Formats byte counts cleanly for the Model Manager UI.
pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(feature = "ai")]
pub fn download_model_id<F>(
    id: ModelId,
    progress: F,
    cancel: &AtomicBool,
) -> Result<PathBuf, CutoutError>
where
    F: Fn(i32),
{
    use std::fs::File;
    use std::io::{Read, Write};

    use md5::{Digest, Md5};

    let spec = id.spec();
    let path = model_path(id);
    if path.is_file() {
        progress(100);
        return Ok(path);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_name = format!("{}.{}.download", spec.filename, std::process::id());
    let tmp_path = path.with_file_name(tmp_name);

    let result = (|| -> Result<PathBuf, CutoutError> {
        let response = ureq::get(spec.url)
            .header("User-Agent", "LinuxPaint/1.0")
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
            if spec.md5.is_some() {
                hasher.update(&buf[..n]);
            }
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

        if let Some(expected_md5) = spec.md5 {
            let digest = format!("{:x}", hasher.finalize());
            if digest != expected_md5 {
                return Err(CutoutError::IntegrityMismatch);
            }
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

#[cfg(feature = "ai")]
pub fn download_group<F>(
    group: ModelGroup,
    progress: F,
    cancel: &AtomicBool,
) -> Result<(), CutoutError>
where
    F: Fn(i32),
{
    let models = group.models();
    let total_mb: f32 = models.iter().map(|m| m.spec().approx_mb as f32).sum::<f32>().max(1.0);
    let mut done_mb = 0.0f32;
    for &id in models {
        let weight = id.spec().approx_mb as f32;
        download_model_id(
            id,
            |pct| {
                if pct < 0 {
                    progress(-1);
                } else {
                    let overall =
                        ((done_mb + weight * (pct as f32 / 100.0)) / total_mb * 100.0).round()
                            as i32;
                    progress(overall.clamp(0, 99));
                }
            },
            cancel,
        )?;
        done_mb += weight;
    }
    progress(100);
    Ok(())
}

/// Returns the single process-wide ONNX Runtime `Environment` shared by all local AI models
/// (BiRefNet, MobileSAM encoder/decoder, and LaMa inpainting). ONNX Runtime permits only one
/// `Environment` per process.
#[cfg(feature = "ai")]
pub fn shared_ort_env() -> Result<&'static ort::environment::Environment, CutoutError> {
    use std::sync::OnceLock;
    static ORT_ENV: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();
    match ORT_ENV.get_or_init(|| {
        ort::init()
            .with_name("LinuxPaint")
            .with_telemetry(false)
            .build()
            .map_err(|e| e.to_string())
    }) {
        Ok(env) => Ok(env),
        Err(msg) => Err(CutoutError::Runtime(msg.clone())),
    }
}
