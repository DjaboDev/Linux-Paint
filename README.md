# Linux Paint

A fast, native Linux image editor crafted in **Rust** and **pure GTK4**, combining the sleek Fluent design and complete familiarity of **modern MS Paint (2026)** with exclusive power features: multi-layer **OpenRaster (`.ora`)** editing, **10 artistic brushes**, **24 editable shapes**, **0–100% edge hardness**, and **100% local ONNX AI tools** (Background Removal, Object Select, and Smart Erase) — with zero cloud uploads, zero accounts, and zero paid subscriptions.

![Linux Paint Dark Mode](screenshots/screenshot_dark.png)

<details>
<summary>View Light Mode screenshot</summary>

![Linux Paint Light Mode](screenshots/screenshot_light.png)

</details>

---

## Why Rust + pure GTK4?

- **Authentic MS Paint 2026 Fluent UX on Linux**: neutral charcoal Fluent Dark (`#1f1f1f` / `#262626` / `#2c2c2c` + `#60cdff`) and Mica Light (`#f3f3f3` / `#fafafa` / `#eef2f6` + `#0067c0`), fluid hover-switching top menus (`File`, `Edit`, `View`), compact single-row Ribbon, floating vertical Size & Opacity sliders on the left edge, slim floating Layers card on the right, and a floating contextual Text formatting pill.
- **Native Linux desktop integration**: native Wayland & X11, HiDPI / fractional scaling, native OS window controls (`HeaderBar`), `xdg-desktop-portal` file dialogs, Wayland/X11 image clipboard, system fonts via Pango/HarfBuzz with full IME accent support, Drag & Drop, and native printing — working seamlessly across **GNOME**, **KDE Plasma**, **Hyprland / Omarchy**, **Sway**, **XFCE**, **Cinnamon**, and **COSMIC**.
- **Lightweight and instant**: completely rewritten from Python/PyQt6 into native **Rust** — no Python interpreter, no Qt runtime, no OpenCV, ~17 MB standalone package, instant cold start, and memory-efficient dirty-rect undo/redo history.
- **100% offline & local AI**: optional ONNX Runtime (`ort`) models stored locally in `~/.cache/LinuxPaint/models/` with a unified **AI Hub** (local ONNX model manager + optional external provider / MCP configuration).

---

## Highlights & Features

### Modern Fluent Interface (MS Paint 2026 Parity)
- **Top Menu Bar with Windows-style hover fluidity**: `File` (New, New Transparent, Open, Import to canvas, Recent, Save, Save as PNG/JPEG/BMP/GIF/WebP/Other, Save as project `.ora`, Print, Open containing folder, Set as desktop background, Image properties, Quit), `Edit` (Undo/Redo, Cut/Copy/Paste/Paste from, Select all, Invert selection, Crop, Resize & Skew, Rotate, Flip, Invert colors, Clear), and `View` (Zoom, Rulers, Gridlines, Status bar, Floating Thumbnail preview, Auto-hide toolbar, Center canvas, Smooth edges, Full screen).
- **Compact Single-Row Ribbon**: `Selection` (Rectangular, Free-form, **Magnetic Lasso**, + dedicated Object Select), `Image` (3×2 grid: Crop / Remove background, Rotate / Flip, Resize & Skew / Smart erase), `Tools` (3×2 3× HiDPI full-color Fluent icons), `Brushes` (dropdown with live real-engine wavy stroke previews), `Shapes` (inline scrollable 6×3 gallery + Outline & Fill), `Colors` (circular Color 1/2 + 10×3 circular swatches + quick transparent + rainbow color wheel), `AI` Hub button, `Layers` toggle, and right-edge Auto-hide chevron.
- **Floating Left Vertical Sliders**: ergonomic vertical **Size (`1–200 px`)** and **Opacity (`1–100%`)** sliders docked on the left edge of the canvas with live value badges and a quick **Hardness (`0–100%`)** popover — and automatically switches to **Fill Tolerance (`0–100%`)** when the Bucket tool is active.
- **Settings Gear (`⚙`)**: instant **Theme** switching (`System`, `Dark`, `Light`), **Interface Scale** (`Default 100%`, `Medium 115%`, `Large 130%` — razor-sharp 3× HiDPI icons, zero restart), and **Language** selector (`English` default + `Português (Brasil)` with instant live switch).
- **Status Bar**: cursor coordinates, active selection size, canvas dimensions, file size, Fit to window button, `100% ▾` zoom preset dropdown, and logarithmic Fluent zoom slider centered at 100%.

### Multi-Layer Engine & OpenRaster (`.ora`)
- Slim floating right-hand **Layers** card (`Ctrl+Shift+L`) with top circular `+`, clean thumbnails, right-click / `⋮` Fluent context menu (Hide/Show, Duplicate, Merge down, Move up/down, Flatten, Delete, per-layer **Opacity 0–100%**, **Blend Modes** `Normal` / `Multiply` / `Screen` / `Overlay`, and inline Rename), plus a **Canvas Background** quick tile at the bottom.
- Standard **OpenRaster (`.ora`)** project save/load (`Ctrl+Shift+S` — interoperable with GIMP, Krita, and Pinta), with a clear flatten warning when exporting multi-layer documents to flat formats.

### 10 Artistic Brushes & 24 Editable Shapes
- **10 Artistic Brushes**: Round, Square, Calligraphy 1 (`/`), Calligraphy 2 (`\`), Airbrush, Oil (with paint depletion), Crayon, Marker, Natural Pencil, and Watercolor — all supporting **1–200 px** width (`[` / `]`), **0–100% edge hardness**, and **1–100% stroke opacity**.
- **24 Editable Shapes**: Line, **3-step Bezier Curve**, **multi-click Polygon**, Ellipse, Rectangle, Rounded Rectangle, Triangle, Right Triangle, Trapezoid, Diamond, Pentagon, Hexagon, 4 Arrows, 4/5/6-point Stars, 3 Callouts, **Heart**, and **Lightning bolt**. Shapes remain live and editable after dragging (8 resize handles, drag-to-move, live color/width/outline/fill/hardness/opacity restyling; `Enter` commits, `Esc` cancels) with solid, dashed, and textured media outlines/fills.

### Precision Editing, Magnetic Lasso & Smart Flood Fill
- **Magnetic Lasso (Photoshop-style Intelligent Scissors)**: multi-channel Sobel edge map + real-time corridor-bounded A\* path snapping (`< 2 ms`) that hugs object contours automatically as you trace, with auto-fastening anchors, live close-loop ring, and right-click / `Backspace` anchor undo.
- **Tolerance-Aware Bucket Fill (`0–100%`, default `22%`)**: eliminates white halos on anti-aliased shapes (triangles, circles, curves) via 1-pixel anti-aliased rim re-compositing and cleans noisy/compressed backgrounds — with a floating vertical Tolerance slider on the left edge plus right-click presets on the Bucket tool (`0%` exact for pixel art up to `100%`).
- **True Transparency & 8 Resize Handles**: moving/deleting selections, erasing, clearing, and expanding on transparent canvases or upper layers always preserve true `alpha = 0` transparency; all **8 canvas resize handles**, **8 interactive selection resize handles** (`Shift` locks aspect ratio), rectangular & free-form lasso, transparent selection by Color 2, right-click canvas context menu, **Resize & Skew (`Ctrl+W`)**, and **Image Properties (`Ctrl+E`)**.
- **Floating Contextual Text Pill**: clean overlay above the canvas (`Font`, `Size`, `B`/`I`/`U`/`S`, Left/Center/Right alignment, Background fill) with drag-to-move and corner resize directly on the canvas.
- **Floating Thumbnail Preview (`View → Thumbnail`)**: real-time overview card for pixel-level editing at high zoom.

### 100% Local AI Studio (`AI Hub`)
- **Background Removal**: edge detection, magic selection, local **BiRefNet General Lite** ONNX (~220 MB), Keep/Remove refinement brushes, pure-Rust GrabCut, feathering, expand/contract, and exact 2D distance-transform halo decontamination.
- **Object Select (AI)**: click-to-select objects (left-click include, right-click exclude) powered by local **MobileSAM** ONNX (~41 MB, Apache-2.0) with edge-aware boundary snapping (zero leftover ghost rim when lifting/moving objects) and instant pure-Rust GrabCut fallback; convert directly into a floating selection or erase in one click.
- **Smart Erase (AI)**: paint over unwanted objects (or pre-fill automatically from any active canvas selection) and erase them locally with **LaMa ONNX** inpainting (~208 MB, Apache-2.0, smart ROI cropping, alpha-aware transparency erasing, chained erases, live brush ring preview, and feathered blending) or instant harmonic diffusion fallback.
- **AI Hub (`Local models` + `External providers & MCP`)**: manage local ONNX cache usage/downloads/removals in one place, plus optional local/external provider configuration (Ollama, Claude, ChatGPT, Grok, MCP servers) stored locally in `config.toml`.

---

## Installation

Download the package for your Linux distribution from [GitHub Releases](https://github.com/DjaboDev/Linux-Paint/releases/latest):

### AppImage (Universal / Portable)

```bash
chmod +x LinuxPaint-1.0.0-linux-x86_64.AppImage
./LinuxPaint-1.0.0-linux-x86_64.AppImage
```

### Flatpak (Sandboxed, includes GNOME GTK4 runtime)

```bash
flatpak install --user LinuxPaint-1.0.0-linux-x86_64.flatpak
flatpak run io.github.DjaboDev.LinuxPaint
```

### Debian / Ubuntu / Linux Mint / Pop!_OS (`.deb`)

```bash
sudo apt install ./LinuxPaint-1.0.0-linux-x86_64.deb
```

### Fedora / RHEL / openSUSE (`.rpm`)

```bash
sudo dnf install ./LinuxPaint-1.0.0-linux-x86_64.rpm
```

### Portable Archive (`.tar.gz`, no `sudo` required)

```bash
tar -xzf LinuxPaint-1.0.0-linux-x86_64.tar.gz -C /tmp
/tmp/LinuxPaint/install.sh
```

This installs Linux Paint into `~/.local` and adds it to your desktop application launcher (`linux-paint`).

### Build from Source

Requirements on Linux: Rust toolchain (`cargo`) and GTK 4 development libraries (`libgtk-4-dev` on Debian/Ubuntu, `gtk4-devel` on Fedora, `gtk4` on Arch).

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --release
```

Headless verification self-test:

```bash
cargo run --release -- --self-test
```

Package all available formats (`.tar.gz`, `.AppImage`, `.deb`, `.rpm`, `.flatpak`):

```bash
./scripts/package-linux.sh
```

---

## Workspace Structure

| Crate | Responsibility |
|---|---|
| `crates/paint-core` | Pure-Rust multi-layer document engine, RGBA buffer, 10 artistic brushes, 24 editable shapes (3-step Curve, multi-click Polygon), blend modes, OpenRaster `.ora` I/O, flood-fill, selection/canvas transforms, dirty-rect & layer-stack undo/redo, and runtime EN/PT-BR i18n |
| `crates/paint-cutout` | Pure-Rust magic selection, border detection, morphology, halo decontamination, GrabCut, unified ONNX model manager (`models.rs`), BiRefNet background removal (`ai.rs`), MobileSAM Object Select (`object_select.rs`), and LaMa Smart Erase (`inpaint.rs`) |
| `crates/paint-app` | Pure GTK4 desktop UI, MS Paint 2026 Fluent Dark/Light CSS & live UI scaling (`theme.rs`), multicolor & symbolic SVG + real-brush previews (`icons.rs`), Fluent Ribbon & floating text pill (`ribbon.rs`), left vertical sliders & Thumbnail overview (`canvas_overlays.rs`), slim floating Layers card (`layers_panel.rs`), Pango/Cairo canvas workspace (`canvas_widget.rs`), modal dialogs (`dialogs.rs`), AI Hub & cutout dialogs (`ai_dialogs.rs`, `cutout_dialog.rs`) |

---

## Changelog

See [CHANGELOG.md](CHANGELOG.md) for the complete history of the transformation from Python/PyQt6 to Rust + GTK4 v1.0.0.

## Credits & License

- Development: [DjaboDev/Linux-Paint](https://github.com/DjaboDev/Linux-Paint)
- Original inspiration: [blankresearch/ClassicPaint](https://github.com/blankresearch/ClassicPaint)
- Licensed under the **MIT License**. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Independent of Microsoft.
