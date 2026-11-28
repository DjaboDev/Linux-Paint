use std::f32::consts::{FRAC_PI_2, TAU};

use gtk::gdk;
use paint_core::Rgba;

/// Symbolic SVG path definitions authored for Linux Paint (MIT).
pub fn glyph_svg(key: &str, color_hex: &str) -> String {
    let body: String = match key {
        "brush_round" | "brush" => {
            r#"<path d="M10 14L18 3q3-2 3 1l-8 12z"/><path d="M10 14q-6 1-6 7q8 1 9-5z" fill="currentColor"/>"#.into()
        }
        "brush_square" => {
            r#"<path d="M10 14L18 3q3-2 3 1l-8 12z"/><path d="M10 13l5 4-4 5-6-5z" fill="currentColor"/>"#.into()
        }
        "brush_airbrush" => {
            r#"<path d="M8 9h9v5H8z M13 9V5h4 M11 14v7h4v-7 M17 11h4"/><circle cx="4" cy="8" r=".7"/><circle cx="3" cy="12" r=".7"/><circle cx="4" cy="16" r=".7"/><circle cx="1" cy="10" r=".5"/><circle cx="1" cy="14" r=".5"/>"#.into()
        }
        "brush_calligraphy1" => {
            r#"<path d="M5 19l4-1 10-10-3-3-10 10z M14 7l3 3 M4 20l4-1"/>"#.into()
        }
        "brush_calligraphy2" => {
            r#"<path d="M19 19l-4-1-10-10 3-3 10 10z M10 7l-3 3 M20 20l-4-1"/>"#.into()
        }
        "brush_oil" => {
            r#"<path d="M12 13L19 3q2-1 2 1l-7 10z"/><path d="M7 13h8v4q-1 4-5 5-4-1-3-5z" fill="currentColor"/><path d="M9 17v4 M12 17v4"/>"#.into()
        }
        "brush_crayon" => {
            r#"<path d="M5 19l2-5L17 4l3 3-10 10z M13 8l3 3 M10 11l3 3"/>"#.into()
        }
        "brush_marker" => {
            r#"<path d="M4 20l2-4 10-10 4 4-10 10z M13 9l4 4 M3 21h5"/>"#.into()
        }
        "brush_natural_pencil" => {
            r#"<path d="M4 20l2-5L17 4l3 3-11 11z M15 6l3 3 M6 15l3 3"/>"#.into()
        }
        "brush_watercolor" => {
            r#"<path d="M12 3q6 7 6 11a6 6 0 1 1-12 0q0-4 6-11z"/><path d="M9 15a3 3 0 0 0 3 3"/>"#.into()
        }
        "heart" => {
            r#"<path d="M12 20.5C6.5 16.5 3 13 3 8.8A4.8 4.8 0 0 1 12 6.2a4.8 4.8 0 0 1 9 2.6c0 4.2-3.5 7.7-9 11.7z"/>"#.into()
        }
        "lightning" => {
            r#"<path d="M10 2h6l-3 7h6l-9 13 2-8H6z"/>"#.into()
        }
        "layers" => {
            r#"<path d="M12 3L3 8l9 5 9-5z M3 13l9 5 9-5 M3 17.5l9 4.5 9-4.5"/>"#.into()
        }
        "eye" => {
            r#"<path d="M2 12s4-6 10-6 10 6 10 6-4 6-10 6-10-6-10-6z"/><circle cx="12" cy="12" r="2.6"/>"#.into()
        }
        "eye_off" => {
            r#"<path d="M3 3l18 18 M10.5 6.2A9.8 9.8 0 0 1 12 6c6 0 10 6 10 6a17 17 0 0 1-3.4 3.8 M6.4 8.6A17 17 0 0 0 2 12s4 6 10 6a9.8 9.8 0 0 0 3.2-.5"/>"#.into()
        }
        "magic_eraser" => {
            r#"<path d="M3 15l8-8 7 7-6 6H7z M8 10l7 7 M13 20h8"/><path d="M18 3v4 M16 5h4 M21 8v2 M20 9h2"/>"#.into()
        }
        "object_select" => {
            r#"<rect x="3" y="4" width="18" height="16" rx="2" stroke-dasharray="3 2.5"/><path d="M12 7l1.3 3.2L16.5 11.5l-3.2 1.3L12 16l-1.3-3.2-3.2-1.3 3.2-1.3z" fill="currentColor"/>"#.into()
        }
        "background" => {
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M4 17l6-7 5 5 4-4 M6 3v3 M3 6h3 M17 18l4 3 M21 18l-4 3"/>"#.into()
        }
        "save" => {
            r#"<rect x="4" y="3" width="16" height="18" rx="1"/><path d="M8 3v6h8V3 M8 21v-7h8v7"/>"#.into()
        }
        "undo" => r#"<path d="M8 4L3 9l5 5 M3 9h9q9 0 9 10"/>"#.into(),
        "redo" => r#"<path d="M16 4l5 5-5 5 M21 9h-9q-9 0-9 10"/>"#.into(),
        "new" | "document" => r#"<path d="M6 3h8l4 4v14H6z M14 3v5h4"/>"#.into(),
        "open" => r#"<path d="M3 7h7l3 3h8l-3 10H3z M3 7V4h7l3 3h7v3"/>"#.into(),
        "paste" => {
            r#"<rect x="5" y="5" width="14" height="16" rx="1"/><rect x="9" y="3" width="6" height="4" rx="1"/>"#.into()
        }
        "copy" => r#"<rect x="8" y="7" width="11" height="14" rx="1"/><path d="M15 7V3H4v14h4"/>"#.into(),
        "cut" => {
            r#"<circle cx="6" cy="17" r="3"/><circle cx="18" cy="17" r="3"/><path d="M7 14L18 3 M17 14L6 3"/>"#.into()
        }
        "select" => {
            r#"<rect x="3" y="4" width="18" height="16" stroke-dasharray="3 2.5"/>"#.into()
        }
        "crop" => r#"<path d="M7 3v14h14 M3 7h14v14 M4 20L20 4"/>"#.into(),
        "resize" => r#"<rect x="4" y="4" width="16" height="16" rx="1"/><path d="M8 16L16 8 M10 8h6v6"/>"#.into(),
        "rotate" => r#"<path d="M6 8a8 8 0 1 1-1 9 M6 3v5H1"/>"#.into(),
        "pencil" => r#"<path d="M4 16L16 4l4 4L8 20H4z M13 7l4 4"/>"#.into(),
        "bucket" => {
            r#"<path d="M4 13l9-9 8 8-9 9z M7 3l9 9 M3 14h17 M21 16q-4 5 0 5q4 0 0-5"/>"#.into()
        }
        "text" => r#"<path d="M5 19L12 4l7 15 M7.5 14h9"/>"#.into(),
        "eraser" => r#"<path d="M3 14L13 4l8 8-9 9H9z M8 9l8 8 M12 21h10"/>"#.into(),
        "picker" => r#"<path d="M5 15L15 5l4 4L9 19l-5 1z M13 4l7 7 M16 3l5 5"/>"#.into(),
        "magnifier" => r#"<circle cx="10" cy="10" r="6"/><path d="M15 15l6 6"/>"#.into(),
        "outline" => r#"<path d="M4 16L16 4l4 4L8 20H4z M13 7l4 4 M3 22h18"/>"#.into(),
        "fill" => r#"<path d="M4 13l9-9 8 8-9 9z M7 3l9 9 M3 14h17"/>"#.into(),
        "size" => {
            r#"<path d="M3 4h18 M3 9h18"/><path d="M3 15h18" stroke-width="3"/><path d="M3 21h18" stroke-width="4"/>"#.into()
        }
        "align_left" => r#"<path d="M3 5h18 M3 10h12 M3 15h16 M3 20h10"/>"#.into(),
        "align_center" => r#"<path d="M3 5h18 M6 10h12 M4 15h16 M7 20h10"/>"#.into(),
        "align_right" => r#"<path d="M3 5h18 M9 10h12 M5 15h16 M11 20h10"/>"#.into(),
        "line" => r#"<path d="M3 21L21 3"/>"#.into(),
        "curve" => r#"<path d="M2 17C8 0 14 24 22 7"/>"#.into(),
        "ellipse" => r#"<ellipse cx="12" cy="12" rx="10" ry="7"/>"#.into(),
        "rectangle" => r#"<rect x="3" y="5" width="18" height="14"/>"#.into(),
        "rounded" => r#"<rect x="3" y="5" width="18" height="14" rx="4"/>"#.into(),
        "triangle" => r#"<path d="M12 2L22 21H2z"/>"#.into(),
        "righttriangle" => r#"<path d="M3 3L21 21H3z"/>"#.into(),
        "trapezoid" => r#"<path d="M7 5h10l5 14H2z"/>"#.into(),
        "diamond" => r#"<path d="M12 2L22 12 12 22 2 12z"/>"#.into(),
        "polygon" => r#"<path d="M3 19V7l8 3 3-7 7 16z"/>"#.into(),
        "speech" => r#"<path d="M3 4h18v13h-8l-6 5v-5H3z"/>"#.into(),
        "ovalspeech" => r#"<path d="M8 19C-2 15 1 3 12 3s14 12 4 16l-8 3z"/>"#.into(),
        "cloud" => {
            r#"<path d="M5 18C-1 15 2 9 6 9C5 2 15 1 17 7C24 5 25 16 20 18z"/>"#.into()
        }
        "arrow" | "arrowleft" | "arrowup" | "arrowdown" => {
            let deg = match key {
                "arrowleft" => 180,
                "arrowup" => -90,
                "arrowdown" => 90,
                _ => 0,
            };
            format!(
                r#"<g transform="rotate({deg} 12 12)"><path d="M2 8h12V3l8 9-8 9v-5H2z"/></g>"#
            )
        }
        "pentagon" | "hexagon" | "star4" | "star" | "star6" => {
            let (n, is_star) = match key {
                "pentagon" => (5usize, false),
                "hexagon" => (6, false),
                "star4" => (8, true),
                "star" => (10, true),
                "star6" => (12, true),
                _ => (5, false),
            };
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let a = (i as f32) * TAU / (n as f32) - FRAC_PI_2;
                let r = if is_star && i % 2 == 1 { 4.5 } else { 10.0 };
                pts.push(format!("{:.2},{:.2}", 12.0 + r * a.cos(), 12.0 + r * a.sin()));
            }
            format!(r#"<polygon points="{}"/>"#, pts.join(" "))
        }
        "colors" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <circle cx="12" cy="12" r="9" fill="none" stroke="#ed5575" stroke-width="4" stroke-dasharray="10 47" stroke-dashoffset="0"/>
                <circle cx="12" cy="12" r="9" fill="none" stroke="#e7be51" stroke-width="4" stroke-dasharray="10 47" stroke-dashoffset="-9.4"/>
                <circle cx="12" cy="12" r="9" fill="none" stroke="#68b977" stroke-width="4" stroke-dasharray="10 47" stroke-dashoffset="-18.8"/>
                <circle cx="12" cy="12" r="9" fill="none" stroke="#55c3bc" stroke-width="4" stroke-dasharray="10 47" stroke-dashoffset="-28.2"/>
                <circle cx="12" cy="12" r="9" fill="none" stroke="#727ee4" stroke-width="4" stroke-dasharray="10 47" stroke-dashoffset="-37.6"/>
                <circle cx="12" cy="12" r="9" fill="none" stroke="#be7bdc" stroke-width="4" stroke-dasharray="10 47" stroke-dashoffset="-47.0"/>
            </svg>"##.to_string();
        }
        _ => r#"<circle cx="12" cy="12" r="8"/>"#.into(),
    };

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill="none" color="{color_hex}" stroke="{color_hex}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{body}</g></svg>"#
    )
}

/// Renders a symbolic SVG glyph to a `gdk::MemoryTexture` at the requested pixel size.
pub fn glyph_texture(key: &str, size: u32, color_hex: &str) -> gdk::MemoryTexture {
    let svg = glyph_svg(key, color_hex);
    let mut pixmap = tiny_skia::Pixmap::new(size.max(1), size.max(1)).expect("valid icon size");
    if let Ok(tree) = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()) {
        let sx = size as f32 / tree.size().width();
        let sy = size as f32 / tree.size().height();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(sx, sy),
            &mut pixmap.as_mut(),
        );
    }
    let bytes = glib::Bytes::from(pixmap.data());
    gdk::MemoryTexture::new(
        size as i32,
        size as i32,
        gdk::MemoryFormat::R8g8b8a8Premultiplied,
        &bytes,
        (size * 4) as usize,
    )
}

/// Renders a color swatch (with checkerboard underneath when transparent) as a `gdk::MemoryTexture`.
pub fn swatch_texture(color: Rgba, width: u32, height: u32) -> gdk::MemoryTexture {
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let mut data = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let bg = if ((x / 5) + (y / 5)) % 2 == 0 {
                Rgba::rgb(0xee, 0xee, 0xee)
            } else {
                Rgba::rgb(0xaa, 0xaa, 0xaa)
            };
            let blended = Rgba::blend_over(bg, color);
            let off = (y * w + x) * 4;
            data[off] = blended.r;
            data[off + 1] = blended.g;
            data[off + 2] = blended.b;
            data[off + 3] = 255;
        }
    }
    let bytes = glib::Bytes::from_owned(data);
    gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        w * 4,
    )
}

/// Renders an unused custom palette slot as a subtle neutral tile (distinct from the Transparent swatch).
pub fn empty_swatch_texture(width: u32, height: u32) -> gdk::MemoryTexture {
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let mut data = vec![0u8; w * h * 4];
    for px in data.chunks_exact_mut(4) {
        px[0] = 128;
        px[1] = 128;
        px[2] = 128;
        px[3] = 28;
    }
    let bytes = glib::Bytes::from_owned(data);
    gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        w * 4,
    )
}

/// Renders a brush/eraser circular or square cursor texture with crisp high-contrast double ring.
pub fn tool_cursor_texture(size: u32, square: bool) -> gdk::MemoryTexture {
    let s = size.clamp(6, 128);
    let dim = s + 2;
    let mut pixmap = tiny_skia::Pixmap::new(dim, dim).expect("valid cursor size");
    let mut stroke = tiny_skia::Stroke {
        width: 1.0,
        ..tiny_skia::Stroke::default()
    };

    for (hex, inset) in [(Rgba::WHITE, 0.5f32), (Rgba::BLACK, 1.5f32)] {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(hex.to_skia());
        paint.anti_alias = !square;
        let mut pb = tiny_skia::PathBuilder::new();
        let side = (dim as f32 - 2.0 * inset).max(1.0);
        if let Some(rect) = tiny_skia::Rect::from_xywh(inset, inset, side, side) {
            if square {
                pb.push_rect(rect);
            } else {
                pb.push_oval(rect);
            }
        }
        if let Some(path) = pb.finish() {
            stroke.width = 1.0;
            pixmap.stroke_path(
                &path,
                &paint,
                &stroke,
                tiny_skia::Transform::identity(),
                None,
            );
        }
    }

    let bytes = glib::Bytes::from(pixmap.data());
    gdk::MemoryTexture::new(
        dim as i32,
        dim as i32,
        gdk::MemoryFormat::R8g8b8a8Premultiplied,
        &bytes,
        (dim * 4) as usize,
    )
}
