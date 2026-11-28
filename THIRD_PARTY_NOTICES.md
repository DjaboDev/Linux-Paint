# Third-party notices

Linux Paint's Rust code, symbolic SVG ribbon icons, and application icon are licensed under the project MIT license. Legacy embedded Microsoft Paint bitmap icons from the earlier Python fork were removed in the 0.5.0 Rust rewrite.

Original project inspiration: [blankresearch/ClassicPaint](https://github.com/blankresearch/ClassicPaint).

## Core & Desktop Libraries

- **GTK 4 / gtk-rs** (LGPL-2.1 / MIT) — Native Linux UI, Wayland/X11 integration, Pango/Cairo text and printing, xdg-desktop-portal dialogs.
- **tiny-skia & resvg** (BSD-3-Clause / MPL-2.0) — Pure-Rust 2D vector rasterization and SVG rendering.
- **image & fast_image_resize** (MIT / Apache-2.0) — Image decoding/encoding and SIMD Lanczos3 resampling.

## Background Segmentation

- Magic selection, border detection, morphological operations, color halo decontamination (Felzenszwalb-Huttenlocher 2D EDT), and GrabCut are implemented directly in pure Rust (`crates/paint-cutout`).
- **ONNX Runtime** (`ort` bindings, MIT License): https://github.com/microsoft/onnxruntime — runs optional local AI segmentation.
- **BiRefNet** (MIT License, Copyright (c) 2024 ZhengPeng): https://github.com/ZhengPeng7/BiRefNet
- Downloadable ONNX model: BiRefNet General Lite, distributed by https://github.com/danielgatis/rembg/releases/tag/v0.0.0. File: `BiRefNet-general-bb_swin_v1_tiny-epoch_232.onnx`. Expected MD5: `4fab47adc4ff364be1713e97b7e66334`. Downloaded on demand into `~/.cache/LinuxPaint/models/` and never bundled in the repository or executable.
