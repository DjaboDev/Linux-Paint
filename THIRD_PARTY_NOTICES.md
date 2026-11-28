# Third-party notices

Linux Paint's Rust code, symbolic SVG ribbon icons, and application icon are licensed under the project MIT license. Legacy embedded Microsoft Paint bitmap icons from the earlier Python fork were removed in the 0.5.0 Rust rewrite.

Original project inspiration: [blankresearch/ClassicPaint](https://github.com/blankresearch/ClassicPaint).

## Core & Desktop Libraries

- **GTK 4 / gtk-rs** (LGPL-2.1 / MIT) — Native Linux UI, Wayland/X11 integration, Pango/Cairo text and printing, xdg-desktop-portal dialogs.
- **tiny-skia & resvg** (BSD-3-Clause / MPL-2.0) — Pure-Rust 2D vector rasterization and SVG rendering.
- **image & fast_image_resize** (MIT / Apache-2.0) — Image decoding/encoding and SIMD Lanczos3 resampling.
- **zip** (MIT) — Standard OpenRaster (`.ora`) multi-layer archive support (OpenRaster specification by Create / freedesktop.org).

## Local Segmentation, Object Selection & Inpainting

- Magic selection, border detection, morphological operations, color halo decontamination (Felzenszwalb-Huttenlocher 2D EDT), GrabCut, and harmonic diffusion fallback are implemented directly in pure Rust (`crates/paint-cutout`).
- **ONNX Runtime** (`ort` bindings, MIT License): https://github.com/microsoft/onnxruntime — runs optional local AI models on-device.
- **BiRefNet** (MIT License, Copyright (c) 2024 ZhengPeng): https://github.com/ZhengPeng7/BiRefNet
  - Downloadable ONNX model: BiRefNet General Lite (`BiRefNet-general-bb_swin_v1_tiny-epoch_232.onnx`, MD5 `4fab47adc4ff364be1713e97b7e66334`), distributed via https://github.com/danielgatis/rembg/releases/tag/v0.0.0.
- **MobileSAM** (Apache-2.0 License, Chaoning Zhang et al.): https://github.com/ChaoningZhang/MobileSAM
  - Downloadable ONNX models: `mobile_sam_image_encoder.onnx` and `sam_mask_decoder_single.onnx`, distributed via https://huggingface.co/Acly/MobileSAM.
- **LaMa (Large Mask Inpainting)** (Apache-2.0 License, Samsung AI Center): https://github.com/advimman/lama
  - Downloadable ONNX model: `lama_fp32.onnx`, distributed via https://huggingface.co/Carve/LaMa-ONNX.

All AI models are downloaded strictly on demand into `~/.cache/LinuxPaint/models/` and are never bundled in the repository or executable.
