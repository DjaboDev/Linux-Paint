# Linux Paint 0.5.0 — Native Rust + GTK4 rewrite

Complete rewrite of Linux Paint in **Rust** and **pure GTK4**, replacing Python, PySide6, NumPy, OpenCV, Pillow, and PyInstaller with a lean, fast, memory-safe native Linux application.

## Highlights

- **Adapts to every Linux desktop**: built on pure GTK4 (without forcing Libadwaita) using semantic theme colors and standard `xdg-desktop-portal` dialogs — follows GNOME Adwaita, KDE Breeze-GTK, Hyprland/Omarchy themes, and tiling WM decoration layouts (`gtk-decoration-layout`) automatically.
- **Drastically smaller and faster**: drops unpacked install size by ~10×+ compared to the 480 MB Python/PyInstaller bundle, with near-instant startup, native-speed flood-fill, non-destructive live shape previews, and compact dirty-rect Undo/Redo history.
- **Zero OpenCV dependency**: magic selection, border detection, elliptical morphology, Gaussian blur, exact O(W·H) color-halo decontamination, and deterministic GrabCut are implemented in pure Rust (`crates/paint-cutout`), while keeping full compatibility with the existing local BiRefNet ONNX model cache (`~/.cache/LinuxPaint/models/`) via `ort`.
- **Fixed selection transforms**: flipping horizontally/vertically, rotating 90°/180°/270°, and inverting colors now transform **only the active selection** when a selection is present, matching classic MS Paint behavior.
- **Cleaner licensing**: removed legacy embedded MS Paint bitmap icons in favor of 100% original symbolic SVG artwork.
