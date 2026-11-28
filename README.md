# Linux Paint

A fast, native Linux image editor combining the complete familiarity of modern MS Paint with exclusive power features — multi-layer OpenRaster (`.ora`) editing, 10 artistic brushes, 24 editable shapes, 0–100% edge hardness, and **100% local ONNX AI tools** (Background Removal, Object Select, and Smart Erase). Written in **Rust** and **pure GTK4** for **Linux (Wayland & X11)**.

## Why Rust + pure GTK4?

- **Adapts naturally across Linux desktops**: uses pure GTK4 with semantic theme colors, native `HeaderBar` (`gtk-decoration-layout`), and `xdg-desktop-portal` dialogs — integrating cleanly with **GNOME**, **KDE Plasma**, **Hyprland / Omarchy**, **Sway**, **XFCE**, **Cinnamon**, and **COSMIC**.
- **Lightweight and instant**: no Python runtime, no bundled Qt, no OpenCV — instant startup, low RAM usage (compact dirty-rect undo/redo history), and native-speed pixel tools.
- **100% offline & local AI**: optional ONNX Runtime (`ort`) models live in `~/.cache/LinuxPaint/models/` with a built-in Local AI Model Manager and zero cloud uploads or paid APIs.

## Features

- **Multi-layer editing & OpenRaster (`.ora`)**: collapsible right-hand Layers panel (`Ctrl+Shift+L`) with live thumbnails, visibility toggles, opacity (`0–100%`), blend modes (`Normal`, `Multiply`, `Screen`, `Overlay`), add/duplicate/reorder/merge-down/flatten, inline rename, full multi-layer Undo/Redo, and standard `.ora` project save/load (interoperable with GIMP, Krita, and Pinta).
- **10 Artistic Brushes**: Round, Square, Calligraphy 1 (`/`), Calligraphy 2 (`\`), Airbrush, Oil (with paint depletion), Crayon, Marker, Natural Pencil, and Watercolor — all supporting **1–200 px** width (`[` / `]`), **0–100% edge hardness**, and **1–100% stroke opacity**.
- **24 Editable Shapes & Textured Media**: Line, **3-step Bezier Curve**, **multi-click Polygon**, Ellipse, Rectangle, Rounded Rectangle, Triangle, Right Triangle, Trapezoid, Diamond, Pentagon, Hexagon, 4 Arrows, 4/5/6-point Stars, 3 Callouts, **Heart**, and **Lightning bolt**. Shapes stay staged and editable after drawing (move, 8-handle resize, live color/width/outline/fill/hardness/opacity restyling; `Enter` commits, `Esc` cancels) with solid, dashed, and textured media outlines/fills (`Crayon`, `Marker`, `Oil`, `Natural pencil`, `Watercolor`).
- **Selections & Image Transforms**: rectangular and free-form lasso, **8 interactive resize handles** (`Shift` locks aspect ratio), floating selection, transparent selection by Color 2, invert selection, arrow-key nudging, **Resize & Skew (`Ctrl+W`)**, **Image Properties (`Ctrl+E`)** with `px`/`cm`/`in` units, and **selection-scoped flip/rotate/invert/skew**.
- **Inline Text Tool**: contextual Font/Size/B/I/U/S, **Left/Center/Right alignment**, Opaque/Transparent background directly inside the Home ribbon alongside the full Color palette, plus drag-to-move and corner resize handle on the canvas.
- **Centered Canvas & View Controls**: centered canvas view toggle, synchronized rulers, 400%+ pixel grid, pointer-anchored zoom (25%–800% with `Ctrl+Wheel`), live canvas resize handles, native printing, Drag & Drop, Wayland/X11 clipboard, real PNG transparency, and flat-format/opaque-export warnings.
- **Local AI Studio (`100% offline`)**:
  - **Background Removal**: edge detection, magic selection, local **BiRefNet General Lite** ONNX AI, Keep/Remove brushes, pure-Rust GrabCut refinement, feathering, expand/contract, and exact 2D distance-transform halo decontamination.
  - **Object Select (AI)**: click-to-select objects (left-click include, right-click exclude) powered by local **MobileSAM** ONNX (with instant pure-Rust GrabCut fallback), turning any object directly into a floating selection or erasing it in one click.
  - **Smart Erase (AI)**: paint over unwanted objects or blemishes and seamlessly erase them locally with **LaMa ONNX** inpainting (with smart ROI cropping, feathered blending, and instant harmonic diffusion fallback).

## Build and run from source

Requirements on Linux: Rust toolchain (`cargo`) and GTK 4 development libraries (`libgtk-4-dev` / `gtk4-devel` / `gtk4`).

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --release
```

To run the headless verification check:

```bash
cargo run --release -- --self-test
```

To package a standalone `.tar.gz` (and `.deb` / `.rpm` when `dpkg-deb` / `rpmbuild` are installed):

```bash
./scripts/package-linux.sh
```

To install locally into `~/.local` without `sudo`:

```bash
tar -xzf release/LinuxPaint-*-linux-x86_64.tar.gz -C /tmp
/tmp/LinuxPaint/install.sh
```

## Workspace structure

| Crate | Responsibility |
|---|---|
| `crates/paint-core` | Pure-Rust multi-layer document model, RGBA buffer, 10 artistic brushes, 24 editable shapes (3-step Curve, multi-click Polygon), blend modes, OpenRaster `.ora` I/O, flood-fill, selection transforms, dirty-rect & layer-stack undo/redo, and PT/EN i18n |
| `crates/paint-cutout` | Pure-Rust magic selection, border detection, morphology, halo decontamination, GrabCut, unified ONNX model manager (`models.rs`), BiRefNet background removal (`ai.rs`), MobileSAM Object Select (`object_select.rs`), and LaMa Smart Erase (`inpaint.rs`) |
| `crates/paint-app` | Pure GTK4 desktop UI, adaptive semantic CSS, symbolic SVG icons, Pango/Cairo canvas & text overlay, collapsible Layers panel, modal dialogs, printing, and local AI dialogs |

## Credits and license

- Development: [DjaboDev/Linux-Paint](https://github.com/DjaboDev/Linux-Paint)
- Original inspiration: [blankresearch/ClassicPaint](https://github.com/blankresearch/ClassicPaint)
- Licensed under the **MIT License**. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Independent of Microsoft.
