//! Pure-Rust raster editing engine for Linux Paint.
//!
//! Keeps document state, layers, rasterization, selections, undo/redo history,
//! image/OpenRaster I/O, and localization completely independent of any GUI toolkit.

pub mod brushes;
pub mod color;
pub mod document;
pub mod flood_fill;
pub mod history;
pub mod i18n;
pub mod image_buf;
pub mod layers;
pub mod magnetic_lasso;
pub mod ora;
pub mod selection;
pub mod shapes;
pub mod tools;

pub use color::Rgba;
pub use document::{ActiveShape, Document};
pub use image_buf::{ImageBuffer, ImageError, MAX_PIXELS};
pub use layers::{blend_layers, composite_layer_onto, BlendMode, Layer};
pub use magnetic_lasso::MagneticEdgeMap;
pub use selection::{Rect, Selection, SelectionMode};
pub use tools::{BrushStyle, EraserShape, FillStyle, MediaTexture, OutlineStyle, ShapeKind, Tool};
