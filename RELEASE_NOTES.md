# Linux Paint v1.0.0 — Complete Rust + GTK4 Rewrite, MS Paint 2026 Fluent UI & Local AI Studio

**v1.0.0** is a landmark release marking the complete rewrite of **Linux Paint** from Python/PyQt6 (`v0.4.x`) into **native Rust + pure GTK4** — delivering a pixel-faithful **MS Paint 2026 Fluent experience** on Linux (Wayland & X11) combined with multi-layer `.ora` editing, 10 artistic brushes, 24 editable shapes, and a **100% local ONNX AI Studio**.

---

## Major Highlights

### Complete Transformation to Native Rust + Pure GTK4
- Rebuilt from the ground up into a modular 3-crate Rust workspace (`paint-core`, `paint-cutout`, `paint-app`) with **zero Python, zero Qt, and zero OpenCV** dependencies.
- Native Wayland & X11 support, `xdg-desktop-portal` file dialogs, Pango/HarfBuzz system fonts with full IME/accent support, Wayland/X11 image clipboard, Drag & Drop, native printing, instant startup, and ~17 MB standalone Linux package.

### Pixel-Faithful MS Paint 2026 Fluent UI
- **Official Neutral Charcoal Dark Mode** (`#1f1f1f` / `#262626` / `#2c2c2c` + `#60cdff`) and **Mica Light Mode** (`#f3f3f3` / `#fafafa` / `#eef2f6` + `#0067c0`), plus automatic System theme tracking.
- **Hover-switching Top Menus (`File`, `Edit`, `View`)**: authentic Windows-style fluidity — open any menu and hover across siblings to switch instantly; clean Fluent popovers with icons on every item, subtle `✓` toggles, shortcuts, and expandable submenus (`Import to canvas`, `Recent`, `Save as PNG/JPEG/BMP/GIF/WebP`, `Save as project .ora`, `Set as desktop background`).
- **Compact Single-Row Ribbon**: `Selection` (Rectangular, Free-form, **Magnetic Lasso**, + dedicated `Object Select`), `Image` (3×2: `Crop`/`Remove background`, `Rotate`/`Flip`, `Resize`/`Smart erase`), `Tools` (3×2 3× HiDPI full-color Fluent SVG icons), `Brushes` (dropdown with **large 104×28 px real-engine wavy stroke previews**), `Shapes` (**inline scrollable 6×3 gallery** + `Outline`/`Fill`), `Colors` (circular Color 1/2 + 10×3 circular swatches + rainbow color wheel `+`), `AI`, `Layers`, and right-edge Auto-hide chevron (`˅`).
- **Floating Left Vertical Sliders**: ergonomic 186 px vertical **Size (`1–200 px`)** and **Opacity (`1–100%`)** sliders with 1:1 pointer tracking, live value badges, and a quick **Hardness (`0–100%`)** popover — automatically switching to **Fill Tolerance (`0–100%`)** when the Bucket tool is active.
- **Floating Canvas Overlays**: contextual **Text Formatting Pill** above the canvas, live **Thumbnail (`View → Thumbnail`)** overview card for high-zoom editing, and a **slim floating Layers card (~86 px)** with a bottom **Canvas Background** quick tile.
- **Settings Gear (`⚙`)**: instant **Theme** switcher, **Interface Scale** (`Default 100%`, `Medium 115%`, `Large 130%` — razor-sharp 3× HiDPI icons, live without restart), and **Language** selector (`English` default + `Português (Brasil)` with seamless instant switch).
- **Modern Status Bar**: coordinates, dynamic selection & file size, canvas dimensions, Fit button, **`100% ▾` zoom preset dropdown**, magnifying glass controls, and logarithmic zoom slider centered at 100%.

### Multi-Layer `.ora` Engine, Magnetic Lasso, Smart Fill, 10 Brushes & 24 Editable Shapes
- **Multi-layer editing & OpenRaster (`.ora`)**: per-layer opacity (`0–100%`), blend modes (`Normal`, `Multiply`, `Screen`, `Overlay`), visibility, add, duplicate, reorder, merge down, flatten, rename, true transparency preservation across transparent canvases & upper layers, and full multi-layer Undo/Redo.
- **Magnetic Lasso (Photoshop-style Intelligent Scissors)**: real-time multi-channel Sobel edge-snapping selection with auto-fastening anchors, live close ring, right-click/`Backspace` anchor undo, and `Enter`/double-click close.
- **Tolerance-Aware Bucket Fill (`0–100%`, default `22%`)**: eliminates white halos inside anti-aliased shapes via 1-px edge-seam re-compositing and cleans noisy backgrounds, with a floating vertical Tolerance slider and right-click presets.
- **10 Artistic Brushes**: Round, Square, Calligraphy 1 & 2, Airbrush, Oil (with paint depletion), Crayon, Marker, Natural Pencil, and Watercolor — all supporting `1–200 px` width, `0–100%` edge hardness, and `1–100%` opacity.
- **24 Editable Shapes**: includes 3-step Bezier Curve, multi-click Polygon, Heart, Lightning bolt, textured media outlines/fills, and live 8-handle post-draw editing (`Enter` commits, `Esc` cancels).
- **Precision Transforms**: all **8 canvas resize handles**, **8 selection resize handles**, right-click canvas context menu, modernized **Resize & Skew (`Ctrl+W`)** with aspect-link button, and **Image Properties (`Ctrl+E`)**.

### 100% Local ONNX AI Studio & AI Hub
- **Background Removal**: local **BiRefNet General Lite** ONNX (~220 MB), magic selection, Keep/Remove brushes, pure-Rust GrabCut refinement, feathering, and exact 2D distance-transform halo decontamination.
- **Object Select (AI)**: click-to-select objects via local **MobileSAM** ONNX (~41 MB) with edge-aware boundary snapping (zero ghost outline when moving objects) and instant pure-Rust GrabCut fallback.
- **Smart Erase (AI)**: paint over objects (or pre-fill from any active canvas selection) to erase locally via **LaMa ONNX** (~208 MB) with ROI cropping, alpha-aware transparency erasing, chained erases, live brush ring, and harmonic diffusion fallback.
- **Unified AI Hub**: manage local ONNX models (`~/.cache/LinuxPaint/models/`) and optional **External Providers & MCP** (`Ollama`, `Claude`, `ChatGPT`, `Grok`, `MCP Server`) in one place.

---

## Install (Linux x86_64)

Choose your preferred package format (all verified with `--self-test` and accompanied by `.sha256` checksums):

- **AppImage (portable)**:
  ```bash
  chmod +x LinuxPaint-1.0.0-linux-x86_64.AppImage
  ./LinuxPaint-1.0.0-linux-x86_64.AppImage
  ```
- **Flatpak (sandboxed)**:
  ```bash
  flatpak install --user LinuxPaint-1.0.0-linux-x86_64.flatpak
  flatpak run io.github.DjaboDev.LinuxPaint
  ```
- **Debian / Ubuntu / Mint (`.deb`)**:
  ```bash
  sudo apt install ./LinuxPaint-1.0.0-linux-x86_64.deb
  ```
- **Fedora / RHEL / openSUSE (`.rpm`)**:
  ```bash
  sudo dnf install ./LinuxPaint-1.0.0-linux-x86_64.rpm
  ```
- **Portable `.tar.gz` (no `sudo`)**:
  ```bash
  tar -xzf LinuxPaint-1.0.0-linux-x86_64.tar.gz -C /tmp
  /tmp/LinuxPaint/install.sh
  ```

Verify any checksum:

```bash
sha256sum -c LinuxPaint-1.0.0-linux-x86_64.*.sha256
```

## Verification
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings
- `cargo test --workspace`: 53/53 automated unit tests passed (`38 paint-core` + `15 paint-cutout`) + 3/3 real local ONNX inference tests (BiRefNet, MobileSAM, LaMa)
- Packaged headless `--self-test`: passed on `.tar.gz`, `.deb`, `.rpm`, `.AppImage`, and `.flatpak`
