# Changelog

All notable changes to **Linux Paint** are documented in this file.

## [1.0.0] — Complete Rust + GTK4 Rewrite, MS Paint 2026 Fluent UI & Local AI Studio

Version **1.0.0** marks the full transformation of Linux Paint from its original Python/PyQt6 prototype (`v0.4.x`) into a native, high-performance **Rust + pure GTK4** desktop application with pixel-faithful **MS Paint 2026 Fluent UI**, multi-layer `.ora` editing, 10 artistic brushes, 24 editable shapes, and a 100% local ONNX AI Studio.

### 1. Architecture Transformation (Python/PyQt6 → Pure Rust + GTK4)
- **Full 3-crate Rust workspace** (`paint-core`, `paint-cutout`, `paint-app`) with zero Python runtime, zero PyQt6, and zero OpenCV dependencies — legacy Python files completely removed.
- **Native Wayland & X11 desktop integration**: pure GTK4 with `HeaderBar`, `xdg-desktop-portal` file dialogs, Wayland/X11 image clipboard, Drag & Drop, Pango/HarfBuzz system font rendering (with full IME/accent support), and native printing (`GtkPrintOperation`).
- **High-performance pixel engine**: custom RGBA `ImageBuffer` + `tiny-skia` rasterization + dirty-rect & layer-stack Undo/Redo history for instant editing with low RAM usage.
- **Single-command packaging & self-test**: `scripts/package-linux.sh` produces standalone `.tar.gz` (plus `.deb` / `.rpm` where available) with SHA-256 checksums and headless `--self-test` verification.

### 2. MS Paint 2026 Fluent UI & Ergonomics
- **Official Fluent Dark & Light palettes**: neutral charcoal Dark Mode (`#1f1f1f` / `#262626` / `#2c2c2c` + `#60cdff`) and Mica Light Mode (`#f3f3f3` / `#fafafa` / `#eef2f6` + `#0067c0`), with automatic System theme following or manual override.
- **Compact MS Paint 2026 proportions**: streamlined Titlebar, Menu Bar, Ribbon, and Status Bar maximizing canvas space, plus a **live Interface Scale selector** (`Default 100%`, `Medium 115%`, `Large 130%`) inside `⚙ Settings` requiring zero restart.
- **Windows-style hover-switching top menus (`File`, `Edit`, `View`)**: opening any top menu and hovering over a sibling switches menus fluidly without extra clicks; crisp Fluent popover styling (`has_arrow = false`, zero GNOME arrow beak, 15 px icons on every item, subtle `✓` checkmarks, right-aligned shortcuts, and clean expandable submenus).
- **Complete `File`, `Edit`, and `View` menus**:
  - `File`: New, New (Transparent), Open, **Import to canvas**, collapsible **Recent** list, Save, **Save as** format submenu (`PNG`, `JPEG`, `BMP`, `GIF`, `WebP`, `Other format`), dedicated **Save as project (`.ora`)** (`Ctrl+Shift+S`), Print, Open containing folder, **Set as desktop background** (GNOME, KDE Plasma, Hyprland/swww), Image properties (`Ctrl+E`), Quit.
  - `Edit`: Undo/Redo, Cut/Copy/Paste/Paste from, Delete, Select all, Invert selection, Crop, Resize & Skew, Rotate, Flip, Invert colors, Clear, Clear to transparent — plus a **right-click context menu directly on the canvas**.
  - `View`: Zoom controls, Rulers (`Ctrl+R`), Gridlines (`Ctrl+G`), Status bar, **Floating Thumbnail preview (`Miniatura`)**, **Auto-hide toolbar** (`˅` chevron), Center canvas, Smooth edges, Full screen (`F11`).
- **Streamlined Single-Row Ribbon**:
  - `Selection`: Select split button (Rectangular, Free-form, Select all, Invert, Delete, Transparent selection) + dedicated **Object Select** button.
  - `Image`: compact 3×2 grid — `Crop` / `Remove background`, `Rotate ▾` / `Flip ▾`, `Resize & Skew` / `Smart erase`.
  - `Tools`: compact 3×2 full-color Fluent SVG icons (`Pencil`, `Bucket`, `Text`, `Eraser`, `Eyedropper`, `Magnifier`).
  - `Brushes`: dropdown with **large 104×28 px real-engine wavy stroke previews** and active blue indicator pill.
  - `Shapes`: **inline scrollable 6×3 shapes gallery** + stacked `Outline ▾` and `Fill ▾` controls.
  - `Colors`: stacked circular `Color 1` / `Color 2`, compact 10×3 circular swatches (including quick transparent and 9 custom slots), and rainbow color wheel `+`.
  - `AI` & `Layers` buttons + right-edge Auto-hide toolbar chevron.
- **Floating Canvas Overlays**:
  - **Left Vertical Floating Sliders**: tall 186 px ergonomic vertical **Size (`1–200 px`)** and **Opacity (`1–100%`)** sliders with 1:1 pointer tracking, live value badges, and a quick **Hardness (`0–100%`)** popover.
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

### 5. Selection, Canvas & Dialog Precision
- **8 Canvas Resize Handles** (all 4 corners + 4 edges with layer-aligned offset expansion) and **8 Selection Resize Handles** (`Shift` locks aspect ratio).
- Modernized **Resize & Skew (`Ctrl+W`)** dialog with `%`/`px` toggle, central aspect-ratio link button, and horizontal/vertical skew (`-89°..89°`) scoped to active selection or full canvas.
- **Image Properties (`Ctrl+E`)** with file size, 96 DPI, transparency status, `px`/`cm`/`in` unit conversion, and Default (`800×500`) reset.

### 6. 100% Local ONNX AI Studio & AI Hub
- **Background Removal**: edge detection, magic selection, local **BiRefNet General Lite** ONNX (~220 MB), Keep/Remove brushes, pure-Rust GrabCut refinement, feathering, expand/contract, and exact 2D distance-transform halo decontamination.
- **Object Select (AI)**: click-to-select objects (left-click include, right-click exclude) via local **MobileSAM** ONNX (~41 MB, Apache-2.0) with instant pure-Rust GrabCut fallback — lift directly into a floating selection or erase in one click.
- **Smart Erase (AI)**: paint over unwanted objects and remove them locally with **LaMa ONNX** (~208 MB, Apache-2.0) using smart ROI cropping and feathered boundary blending (plus instant harmonic diffusion fallback).
- **Unified AI Hub**: tabbed dialog managing local ONNX models (`~/.cache/LinuxPaint/models/`) alongside optional **External Providers & MCP** configuration (`Ollama`, `Claude`, `ChatGPT`, `Grok`, `MCP Server`) persisted locally in `config.toml`.

### 7. Verification & Code Quality
- **0 warnings** under `cargo clippy --workspace --all-targets -- -D warnings`.
- **46 automated unit tests** (`32 paint-core` + `14 paint-cutout`) + headless `--self-test` verifying multi-layer `.ora` roundtrip, 10 brushes, 24 shapes, GrabCut, Object Select, Smart Erase, and SVG/icon rendering.
