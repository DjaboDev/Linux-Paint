# Changelog

All notable changes to **Linux Paint** are documented in this file.

## [1.0.0] — Complete Rust + GTK4 Rewrite, MS Paint 2026 Fluent UI & Local AI Studio

Version **1.0.0** marks the full transformation of Linux Paint from its original Python/PyQt6 prototype (`v0.4.x`) into a native, high-performance **Rust + pure GTK4** desktop application with pixel-faithful **MS Paint 2026 Fluent UI**, multi-layer `.ora` editing, 10 artistic brushes, 24 editable shapes, and a 100% local ONNX AI Studio.

### 1. Architecture Transformation (Python/PyQt6 → Pure Rust + GTK4)
- **Full 3-crate Rust workspace** (`paint-core`, `paint-cutout`, `paint-app`) with zero Python runtime, zero PyQt6, and zero OpenCV dependencies — legacy Python files completely removed.
- **Native Wayland & X11 desktop integration**: pure GTK4 with `HeaderBar`, `xdg-desktop-portal` file dialogs, Wayland/X11 image clipboard, Drag & Drop, Pango/HarfBuzz system font rendering (with full IME/accent support), and native printing (`GtkPrintOperation`).
- **High-performance pixel engine**: custom RGBA `ImageBuffer` + `tiny-skia` rasterization + dirty-rect & layer-stack Undo/Redo history for instant editing with low RAM usage.
- **Single-command packaging & self-test**: `scripts/package-linux.sh` and GitHub Actions produce verified `.AppImage`, `.flatpak` (GNOME 50 Platform), `.deb`, `.rpm`, and `.tar.gz` binaries — each validated with headless `--self-test` and paired with `.sha256` checksums.

### 2. MS Paint 2026 Fluent UI & Ergonomics
- **Official Fluent Dark & Light palettes**: neutral charcoal Dark Mode (`#1f1f1f` / `#262626` / `#2c2c2c` + `#60cdff`) and Mica Light Mode (`#f3f3f3` / `#fafafa` / `#eef2f6` + `#0067c0`), with automatic System theme following or manual override.
- **3× HiDPI Supersampled Vector Icons & Responsive UI Scale**: all SVG icons, shapes, and circular color swatches are rasterized at 3× physical resolution for razor-sharp rendering on 1×, 1.25×, 1.5×, 2×, and 3× displays across **Default (100%)**, **Medium (115%)**, and **Large (130%)** live UI scales inside `⚙ Settings` (zero restart).
- **Windows-style hover-switching top menus (`File`, `Edit`, `View`)**: opening any top menu and hovering over a sibling switches menus fluidly without extra clicks; crisp Fluent popover styling (`has_arrow = false`, zero GNOME arrow beak, 15 px icons on every item, subtle `✓` checkmarks, right-aligned shortcuts, and clean expandable submenus).
- **Complete `File`, `Edit`, and `View` menus**:
  - `File`: New, New (Transparent), Open, **Import to canvas**, collapsible **Recent** list, Save, **Save as** format submenu (`PNG`, `JPEG`, `BMP`, `GIF`, `WebP`, `Other format`), dedicated **Save as project (`.ora`)** (`Ctrl+Shift+S`), Print, Open containing folder, **Set as desktop background** (GNOME, KDE Plasma, Hyprland/swww), Image properties (`Ctrl+E`), Quit.
  - `Edit`: Undo/Redo, Cut/Copy/Paste/Paste from, Delete, Select all, Invert selection, Crop, Resize & Skew, Rotate, Flip, Invert colors, Clear, Clear to transparent — plus a **right-click context menu directly on the canvas**.
  - `View`: Zoom controls, Rulers (`Ctrl+R`), Gridlines (`Ctrl+G`), Status bar, **Floating Thumbnail preview (`Miniatura`)**, **Auto-hide toolbar** (`˅` chevron), Center canvas, Smooth edges, Full screen (`F11`).
- **Streamlined Single-Row Ribbon**:
  - `Selection`: Select split button (Rectangular, Free-form, **Magnetic lasso**, Select all, Invert, Delete, Transparent selection) + dedicated **Object Select** button (dynamically updates icon to active selection mode).
  - `Image`: compact 3×2 grid — `Crop` / `Remove background`, `Rotate ▾` / `Flip ▾`, `Resize & Skew` / `Smart erase`.
  - `Tools`: compact 3×2 3× HiDPI full-color Fluent SVG icons (`Pencil`, `Bucket` w/ right-click tolerance presets, `Text`, `Eraser` w/ right-click Round/Square, `Eyedropper`, `Magnifier`).
  - `Brushes`: dropdown with **large 104×28 px real-engine wavy stroke previews** (including realistic misty Airbrush spray curve) and active blue indicator pill.
  - `Shapes`: **inline scrollable 6×3 shapes gallery** (scales proportionally across all UI scales with crisp Fluent active-selection highlight) + stacked `Outline ▾` and `Fill ▾` controls.
  - `Colors`: stacked circular `Color 1` / `Color 2`, compact 10×3 circular swatches (including quick transparent and 9 custom slots), and rainbow color wheel `+`.
  - `AI` & `Layers` buttons + right-edge Auto-hide toolbar chevron.
- **Floating Canvas Overlays**:
  - **Left Vertical Floating Sliders**: tall 186 px ergonomic vertical **Size (`1–200 px`)** and **Opacity (`1–100%`)** sliders with 1:1 pointer tracking, live value badges, and a quick **Hardness (`0–100%`)** popover; automatically switches to **Fill Tolerance (`0–100%`)** when the Bucket tool is active.
  - **Floating Contextual Text Pill**: clean horizontal pill above the canvas (`Font`, `Size`, `B`/`I`/`U`/`S`, Left/Center/Right alignment, Background fill) when Text tool is active.
  - **Floating Thumbnail Overview**: real-time miniature preview card for editing at high zoom.
  - **Slim Floating Layers Card (`~86 px`)**: top circular `+`, clean layer thumbnails, Fluent right-click / `⋮` context menu, and bottom **Canvas Background** quick tile.
- **Modern Status Bar**: pointer coordinates, active selection dimensions, canvas size, file size on disk, Fit to window button, **`100% ▾` zoom preset dropdown**, magnifying glass buttons, and logarithmic blue zoom slider centered at 100%.
- **Runtime Language Selector**: defaults to **English**, with instant live switching to **Português (Brasil)** inside `⚙ Settings` while preserving the active document in memory.

### 3. Multi-Layer Engine & OpenRaster (`.ora`)
- Full multi-layer compositing stack (`Normal`, `Multiply`, `Screen`, `Overlay`) with per-layer opacity (`0–100%`), visibility toggle, add, duplicate, reorder up/down, merge down, flatten, inline rename, and complete multi-layer Undo/Redo.
- Standard **OpenRaster (`.ora`)** project save & load (compatible with GIMP, Krita, and Pinta), plus flatten/transparency safety warnings when exporting to flat or opaque formats.

### 4. 10 Artistic Brushes & 24 Editable Shapes
- **10 Artistic Brushes**: Round, Square, Calligraphy 1 (`/`), Calligraphy 2 (`\`), Airbrush, Oil (with paint depletion), Crayon, Marker, Natural Pencil, and Watercolor — all honoring width (`1–200 px`), hardness (`0–100%`), and opacity (`1–100%`).
- **24 Editable Shapes**: Line, **3-step Bezier Curve**, **multi-click Polygon** (with snap-to-start close), Ellipse, Rectangle, Rounded Rectangle, Triangle, Right Triangle, Trapezoid, Diamond, Pentagon, Hexagon, 4 Arrows, 4/5/6-point Stars, 3 Callouts, **Heart**, and **Lightning bolt**.
- **Live Staged Shapes**: move, 8-handle resize, and restyle (color, width, outline, fill, hardness, opacity) live before committing (`Enter` commits, `Esc` cancels), with solid, dashed, and textured media outlines/fills.

### 5. Selection, Magnetic Lasso, Flood Fill & Canvas Precision
- **Magnetic Lasso (`magnetic_lasso.rs`)**: Photoshop-style Intelligent Scissors engine using multi-channel (RGBA) Sobel gradients and corridor-bounded A\* shortest-path snapping (`< 2 ms` per cursor move), auto-fastening anchors on sweeps, live magnetic close-loop ring, `Enter`/double-click/click-start to close, right-click/`Backspace` to undo anchor, and `Esc` to cancel.
- **Tolerance-Aware Bucket Flood Fill (`flood_fill.rs`)**: configurable `0–100%` fill tolerance (default `22%`) with 1-pixel anti-aliased edge-seam re-compositing that eliminates white halos inside anti-aliased shapes (triangles, circles, curves) and cleans noisy/compressed backgrounds while keeping `0%` exact pixel fill for pixel art.
- **True Transparency Preservation**: moving/deleting selections, left-click erasing, clearing, and resizing on transparent canvases or upper layers always vacate cleanly to `alpha = 0` transparency (no white holes).
- **8 Canvas Resize Handles** (all 4 corners + 4 edges with layer-aligned offset expansion) and **8 Selection Resize Handles** (`Shift` locks aspect ratio).
- Modernized **Resize & Skew (`Ctrl+W`)** dialog with `%`/`px` toggle, central aspect-ratio link button, and horizontal/vertical skew (`-89°..89°`) scoped to active selection or full canvas.
- **Image Properties (`Ctrl+E`)** with file size, 96 DPI, transparency status, `px`/`cm`/`in` unit conversion, and Default (`800×500`) reset.

### 6. 100% Local ONNX AI Studio & AI Hub
- **Shared Process-Wide ONNX Runtime Environment (`shared_ort_env`)**: all local ONNX models (BiRefNet, MobileSAM encoder/decoder, and LaMa) coexist seamlessly in the same session.
- **Background Removal**: edge detection, magic selection, local **BiRefNet General Lite** ONNX (~220 MB), Keep/Remove brushes, pure-Rust GrabCut refinement, feathering, expand/contract, and exact 2D distance-transform halo decontamination.
- **Object Select (AI)**: click-to-select objects (left-click include, right-click exclude) via local **MobileSAM** ONNX (~41 MB, Apache-2.0, supports rank-3 HWC and rank-4 NCHW encoders) with **edge-aware boundary snapping** (`refine_object_mask_edges`) so lifting and moving selected objects leaves zero ghost outline behind, plus instant pure-Rust GrabCut fallback.
- **Smart Erase (AI)**: paint over unwanted objects (or auto-load from an active canvas selection mask) and remove them locally with **LaMa ONNX** (~208 MB, Apache-2.0) using smart ROI cropping, **alpha-channel transparency inpainting** (erases objects on transparent canvases back to true `alpha = 0`), right-click mask erasing, live circular brush ring, transparency checkerboard preview, and chained multi-pass erases (plus instant harmonic diffusion fallback).
- **Unified AI Hub**: tabbed dialog managing local ONNX models (`~/.cache/LinuxPaint/models/`) alongside optional **External Providers & MCP** configuration (`Ollama`, `Claude`, `ChatGPT`, `Grok`, `MCP Server`) persisted locally in `config.toml`.

### 7. Verification & Code Quality
- **0 warnings** under `cargo clippy --workspace --all-targets -- -D warnings`.
- **53 automated unit tests** (`38 paint-core` + `15 paint-cutout`) + **3 real local ONNX inference tests** (BiRefNet, MobileSAM, and LaMa running together in one process) + headless `--self-test` across all 5 Linux package formats (`.AppImage`, `.flatpak`, `.deb`, `.rpm`, `.tar.gz`).
