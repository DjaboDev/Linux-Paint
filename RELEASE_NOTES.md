# Linux Paint 1.0.0 — Full Modern Paint Parity + Local AI Studio

Milestone **v1.0.0** release of Linux Paint in **Rust** and **pure GTK4**, reaching full feature parity with modern Windows 11 MS Paint while preserving and expanding Linux Paint's exclusive advantages — 100% offline, native, lightweight, and open-source.

## Highlights

### Multi-Layer Engine & OpenRaster (`.ora`)
- Collapsible right-hand **Layers** panel (`Ctrl+Shift+L` and HeaderBar button) with live thumbnails, visibility toggles, per-layer opacity (`0–100%`), blend modes (`Normal`, `Multiply`, `Screen`, `Overlay`), add, duplicate, reorder up/down, merge down, flatten, inline rename, and full multi-layer Undo/Redo.
- Standard **OpenRaster (`.ora`)** project save & load (compatible with GIMP, Krita, and Pinta), with a clear flatten warning when saving a multi-layer document into a flat format (PNG/JPG/BMP/WebP).

### 10 Artistic Brushes & 24 Editable Shapes
- Expanded brush collection to **10 brushes**: Round, Square, Calligraphy 1, Calligraphy 2, Airbrush, Oil (with stroke paint depletion), Crayon, Marker, Natural Pencil, and Watercolor.
- Added **Heart** and **Lightning bolt** (24 shapes total in a 3×8 gallery), **textured media outlines & fills** (Crayon, Marker, Oil, Natural pencil, Watercolor), **3-step Bezier Curve**, and **multi-click Polygon** (with snap-to-start ring and double-click close).
- **Editable staged shapes**: shapes remain editable after dragging (8 resize handles, drag-to-move, live color/width/outline/fill/hardness/opacity restyling; `Enter` commits, `Esc` cancels).

### Core Productivity Polish
- **Stroke Opacity (`1–100%`)** alongside Width (`1–200 px`) and Edge Hardness (`0–100%`).
- **8 interactive selection resize handles** (lossless rescale from original pixels; `Shift` locks aspect ratio).
- **Resize & Skew (`Ctrl+W`)** with `%` / `px` toggle and horizontal/vertical skew (`-89°..89°`) acting on the active selection or full canvas.
- **Image Properties (`Ctrl+E`)** with file size, 96 DPI, transparency status, `px` / `cm` / `in` unit toggle, and canvas resize.
- **Text Alignment** (Left / Center / Right) integrated directly into the inline Home ribbon Text controls.
- **Centered Canvas View** enabled by default (toggleable in the View tab).

### 100% Local ONNX AI Tools
- **Object Select (AI)**: click to isolate objects (left-click include, right-click exclude) using local **MobileSAM** ONNX (~41 MB, Apache-2.0) with instant pure-Rust GrabCut fallback; apply directly as a floating selection or erase in one click.
- **Smart Erase (AI)**: paint over unwanted objects and remove them locally with **LaMa ONNX** (~208 MB, Apache-2.0) using smart ROI cropping and feathered boundary blending (plus instant pure-Rust harmonic diffusion fallback).
- **Local AI Model Cache Manager**: unified manager in the main menu (`Local AI models…`) to inspect disk usage, download, or clear BiRefNet, MobileSAM, and LaMa models in `~/.cache/LinuxPaint/models/`.

### Code Quality & Verification
- Modularized modal dialogs into `crates/paint-app/src/dialogs.rs`.
- **0 warnings** under `cargo clippy --workspace --all-targets -- -D warnings`.
- **45 automated unit tests** (+ real local BiRefNet ONNX integration test + `--self-test`).
