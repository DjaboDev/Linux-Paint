# Linux Paint

A fast, native Linux image editor combining the familiarity of classic Paint with a compact adaptive ribbon and local background removal. Rewritten in **Rust** and **pure GTK4** for **Linux (Wayland & X11)**.

## Why Rust + pure GTK4?

- **Adapts naturally across Linux desktops**: uses pure GTK4 with semantic theme colors, native `HeaderBar` (`gtk-decoration-layout`), and `xdg-desktop-portal` dialogs — integrating cleanly with **GNOME**, **KDE Plasma**, **Hyprland / Omarchy**, **Sway**, **XFCE**, **Cinnamon**, and **COSMIC**.
- **Lightweight and instant**: no Python runtime, no bundled Qt, no OpenCV — fast startup, low RAM usage (dirty-rect undo history), and native-speed pixel tools.
- **100% local processing**: optional AI background removal uses BiRefNet General Lite locally via ONNX Runtime (`ort`) with zero cloud uploads.

## Features

- Native header bar with File menu, quick Save / Undo / Redo, and automatic desktop window buttons.
- Automatic theme adaptation (System / Dark / Light), automatic PT/EN localization from system locale, and persistent window size, maximized state, recent files, and last opened folder.
- Selection (rectangular and free-form lasso, floating selection, transparent selection by Color 2, invert selection, arrow-key nudging, and **selection-scoped flip/rotate/invert**).
- Pencil, brushes (Round, Square, Airbrush), Eraser (Round/Square with real alpha erasing), Bucket (fast scanline flood-fill), Color Picker, Magnifier, and interactive Pango/Cairo Text tool.
- Stroke widths from **1 to 200 px** (`[` / `]`) and edge **hardness (0–100%)** for brushes, pencil, eraser, and all **21 geometric shapes** with outline styles and fill.
- Rulers, 400%+ pixel grid, zoom (25%–800% with `Ctrl+Wheel`), live canvas resize handles, native printing, Drag & Drop, Wayland/X11 clipboard, real PNG transparency, and opaque-export warning.
- **Background removal editor**: edge detection, magic selection, local BiRefNet AI (`~/.cache/LinuxPaint/models/`), Keep/Remove brushes, pure-Rust GrabCut refinement, feathering, expand/contract, and exact 2D distance-transform halo decontamination.

## Build and run from source

Requirements on Linux: Rust toolchain (`cargo`) and GTK 4 development libraries (`libgtk-4-dev` / `gtk4-devel` / `gtk4`).

```bash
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
| `crates/paint-core` | Pure-Rust document model, RGBA buffer, brushes, 22 shapes, flood-fill, selection transforms, dirty-rect undo/redo, image I/O, and i18n |
| `crates/paint-cutout` | Pure-Rust magic selection, border detection, morphology, halo decontamination, GrabCut, and optional `ort` BiRefNet AI inference |
| `crates/paint-app` | Pure GTK4 desktop UI, adaptive semantic CSS, symbolic SVG icons, Pango/Cairo canvas & text overlay, printing, and cutout dialog |

## Credits and license

- Development: [DjaboDev/Linux-Paint](https://github.com/DjaboDev/Linux-Paint)
- Original inspiration: [blankresearch/ClassicPaint](https://github.com/blankresearch/ClassicPaint)
- Licensed under the **MIT License**. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Independent of Microsoft.
