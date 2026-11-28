//! Pure-Rust raster editing engine for Linux Paint.
//!
//! Keeps document state, rasterization, selections, undo/redo history,
//! image I/O, and localization completely independent of any GUI toolkit.

pub mod brushes;
pub mod color;
pub mod document;
pub mod flood_fill;
pub mod history;
pub mod i18n;
pub mod image_buf;
pub mod selection;
pub mod shapes;
pub mod tools;

pub use color::Rgba;
pub use document::Document;
pub use image_buf::{ImageBuffer, ImageError, MAX_PIXELS};
pub use selection::{Rect, Selection, SelectionMode};
pub use tools::{BrushStyle, EraserShape, OutlineStyle, ShapeKind, Tool};
