use std::f32::consts::{FRAC_PI_2, TAU};

use gtk::gdk;
use paint_core::Rgba;

/// Windows 11 Fluent-inspired multicolor & symbolic SVG icons authored for Linux Paint (MIT).
pub fn glyph_svg(key: &str, color_hex: &str) -> String {
    // Full-color Fluent icons (do not wrap in monochrome stroke)
    match key {
        "pencil" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <path d="M4.2 19.8l1.2-4.6 9.8-9.8 3.4 3.4-9.8 9.8z" fill="#f5b041" stroke="#d48817" stroke-width="1.1" stroke-linejoin="round"/>
                <path d="M15.2 5.4l2.1-2.1a1.5 1.5 0 0 1 2.1 0l1.3 1.3a1.5 1.5 0 0 1 0 2.1l-2.1 2.1z" fill="#f48fb1" stroke="#c96b8b" stroke-width="1"/>
                <path d="M13.8 6.8l3.4 3.4 1.4-1.4-3.4-3.4z" fill="#cfd8e3"/>
                <path d="M4.2 19.8l1.2-4.6 3.4 3.4z" fill="#f5d6b8"/>
                <path d="M4.2 19.8l0.6-2.1 1.5 1.5z" fill="#3b4252"/>
            </svg>"##.to_string();
        }
        "bucket" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <path d="M3.5 12.8l7.3-7.3a1.6 1.6 0 0 1 2.3 0l5.6 5.6a1.6 1.6 0 0 1 0 2.3l-5.6 5.6a2 2 0 0 1-2.8 0l-6.8-4.2a1.4 1.4 0 0 1 0-2z" fill="#cbd5e1" stroke="#94a3b8" stroke-width="1.1"/>
                <path d="M8.5 3.5l5.5 5.5" stroke="#94a3b8" stroke-width="1.6" stroke-linecap="round"/>
                <path d="M17.8 13.2c1.8 1.8 3.2 3.8 3.2 5.5a3.2 3.2 0 1 1-6.4 0c0-1.7 1.4-3.7 3.2-5.5z" fill="#38bdf8"/>
                <path d="M6.2 12.5h11.6l-4.7 4.7a1.5 1.5 0 0 1-2.1 0z" fill="#38bdf8" opacity="0.85"/>
            </svg>"##.to_string();
        }
        "eraser" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <path d="M3.5 14.5l8.8-8.8a1.8 1.8 0 0 1 2.5 0l5.2 5.2a1.8 1.8 0 0 1 0 2.5L13.4 20H8.2l-4.7-4.7a.6.6 0 0 1 0-.8z" fill="#f472b6" stroke="#db2777" stroke-width="1"/>
                <path d="M3.5 14.5l4.4-4.4 6.6 6.6L11.2 20H8.2z" fill="#e2e8f0" stroke="#94a3b8" stroke-width="1"/>
                <path d="M12.5 20.5h8.5" stroke="#60cdff" stroke-width="1.8" stroke-linecap="round"/>
            </svg>"##.to_string();
        }
        "picker" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <path d="M14.2 5.2l4.6 4.6 1.8-1.8a2.3 2.3 0 0 0 0-3.2l-1.4-1.4a2.3 2.3 0 0 0-3.2 0z" fill="#64748b" stroke="#94a3b8" stroke-width="1"/>
                <path d="M12.6 5.2l6.2 6.2" stroke="#cbd5e1" stroke-width="2" stroke-linecap="round"/>
                <path d="M14.2 8.2L6.6 15.8l-1.8 3.6 3.6-1.8 7.6-7.6z" fill="#7dd3fc" fill-opacity="0.35" stroke="#7dd3fc" stroke-width="1.4" stroke-linejoin="round"/>
                <path d="M4.5 19.5l2.2-1.1-1.1-1.1z" fill="#38bdf8"/>
            </svg>"##.to_string();
        }
        "magnifier" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <circle cx="10.2" cy="10.2" r="6.2" fill="#38bdf8" fill-opacity="0.22" stroke="#7dd3fc" stroke-width="1.8"/>
                <path d="M14.8 14.8l5.6 5.6" stroke="#cbd5e1" stroke-width="2.4" stroke-linecap="round"/>
                <path d="M7.8 8.2a3.2 3.2 0 0 1 3.6-1.2" fill="none" stroke="#ffffff" stroke-width="1.2" stroke-linecap="round" opacity="0.7"/>
            </svg>"##.to_string();
        }
        "background" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <rect x="3" y="3" width="18" height="18" rx="3" fill="none" stroke="{color_hex}" stroke-width="1.5" stroke-dasharray="2.5 2"/>
                    <circle cx="12" cy="9.2" r="2.8" fill="#60cdff"/>
                    <path d="M6.8 18.2c.6-3.2 2.6-4.7 5.2-4.7s4.6 1.5 5.2 4.7" fill="#60cdff" opacity="0.88"/>
                    <path d="M4.5 19.5L19.5 4.5" stroke="#f87171" stroke-width="1.6" stroke-linecap="round" opacity="0.85"/>
                </svg>"##
            );
        }
        "magnetic_lasso" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <ellipse cx="10.5" cy="9.5" rx="7.2" ry="5.5" fill="none" stroke="{color_hex}" stroke-width="1.6" stroke-dasharray="2.6 1.8"/>
                    <path d="M7.8 14.8c-1.8 1.4-2.2 3.4-.7 4.7 1.3 1.1 3.2.7 3.7-1.1" fill="none" stroke="{color_hex}" stroke-width="1.6" stroke-linecap="round"/>
                    <path d="M14.5 13.5v4.1a3.2 3.2 0 0 0 6.4 0v-4.1" fill="none" stroke="#ef4444" stroke-width="2.3" stroke-linecap="butt"/>
                    <path d="M14.5 13.2v1.6M20.9 13.2v1.6" stroke="#e2e8f0" stroke-width="2.4" stroke-linecap="butt"/>
                </svg>"##
            );
        }
        "magic_eraser" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <path d="M3.5 15.2l7.4-7.4a1.6 1.6 0 0 1 2.2 0l4.4 4.4a1.6 1.6 0 0 1 0 2.2l-5.2 5.2H7.6z" fill="#f472b6" stroke="#db2777" stroke-width="1"/>
                <path d="M3.5 15.2l3.8-3.8 5.6 5.6-2.6 2.6H7.6z" fill="#e2e8f0"/>
                <path d="M18 3l.9 2.4L21.3 6.3l-2.4.9L18 9.6l-.9-2.4-2.4-.9 2.4-.9z" fill="#60cdff"/>
                <circle cx="20.5" cy="11.5" r="1.2" fill="#fbbf24"/>
            </svg>"##.to_string();
        }
        "shapes_group" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <circle cx="9.2" cy="9.5" r="5.6" fill="#60cdff" fill-opacity="0.22" stroke="#60cdff" stroke-width="1.6"/>
                    <rect x="10.2" y="10.2" width="10.2" height="10.2" rx="1.8" fill="none" stroke="{color_hex}" stroke-width="1.6"/>
                </svg>"##
            );
        }
        "size_wave" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <path d="M3 6.5c4.5-2.2 13.5 2.2 18 0" fill="none" stroke="{color_hex}" stroke-width="1.2" stroke-linecap="round"/>
                    <path d="M3 12c4.5-2.2 13.5 2.2 18 0" fill="none" stroke="{color_hex}" stroke-width="2.2" stroke-linecap="round"/>
                    <path d="M3 18c4.5-2.2 13.5 2.2 18 0" fill="none" stroke="#60cdff" stroke-width="3.2" stroke-linecap="round"/>
                </svg>"##
            );
        }
        "flip_h" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <path d="M12 3v18" stroke="{color_hex}" stroke-width="1.4" stroke-dasharray="2 2"/>
                    <path d="M9.5 6L4 17.5h5.5z" fill="#60cdff" stroke="#60cdff" stroke-width="1.2" stroke-linejoin="round"/>
                    <path d="M14.5 6L20 17.5h-5.5z" fill="none" stroke="{color_hex}" stroke-width="1.4" stroke-linejoin="round"/>
                </svg>"##
            );
        }
        "rotate" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <path d="M18.5 8.5A7.5 7.5 0 1 0 19 15" fill="none" stroke="#60cdff" stroke-width="1.8" stroke-linecap="round"/>
                    <path d="M18.5 3.5v5h-5" fill="none" stroke="#60cdff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
                    <rect x="9" y="10" width="6" height="6" rx="1" fill="none" stroke="{color_hex}" stroke-width="1.4"/>
                </svg>"##
            );
        }
        "resize" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <rect x="3.5" y="4.5" width="17" height="15" rx="2" fill="none" stroke="{color_hex}" stroke-width="1.5"/>
                    <path d="M8.5 15.5l7-7 M11 8.5h4.5V13" fill="none" stroke="#60cdff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
                </svg>"##
            );
        }
        "layers" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <path d="M12 3.2L3.2 8.2 12 13.2 20.8 8.2z" fill="#60cdff" fill-opacity="0.22" stroke="#60cdff" stroke-width="1.6" stroke-linejoin="round"/>
                    <path d="M3.6 12.6L12 17.4l8.4-4.8" fill="none" stroke="{color_hex}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>
                    <path d="M3.6 16.8L12 21.4l8.4-4.6" fill="none" stroke="{color_hex}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" opacity="0.78"/>
                </svg>"##
            );
        }
        "colors" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <defs>
                    <linearGradient id="g1" x1="0%" y1="0%" x2="100%" y2="100%">
                        <stop offset="0%" stop-color="#ff4b6e"/>
                        <stop offset="28%" stop-color="#ffd166"/>
                        <stop offset="55%" stop-color="#06d6a0"/>
                        <stop offset="80%" stop-color="#38bdf8"/>
                        <stop offset="100%" stop-color="#a855f7"/>
                    </linearGradient>
                </defs>
                <circle cx="11.5" cy="12.5" r="8.5" fill="url(#g1)"/>
                <circle cx="11.5" cy="12.5" r="3.4" fill="#ffffff" fill-opacity="0.22"/>
                <circle cx="18.2" cy="6.2" r="4.2" fill="#262626"/>
                <circle cx="18.2" cy="6.2" r="3.4" fill="#60cdff"/>
                <path d="M18.2 4.4v3.6 M16.4 6.2h3.6" stroke="#141414" stroke-width="1.4" stroke-linecap="round"/>
            </svg>"##.to_string();
        }
        "ai_spark" => {
            return r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                <defs>
                    <linearGradient id="ai1" x1="0%" y1="0%" x2="100%" y2="100%">
                        <stop offset="0%" stop-color="#38bdf8"/>
                        <stop offset="50%" stop-color="#818cf8"/>
                        <stop offset="100%" stop-color="#f472b6"/>
                    </linearGradient>
                    <linearGradient id="ai2" x1="0%" y1="100%" x2="100%" y2="0%">
                        <stop offset="0%" stop-color="#34d399"/>
                        <stop offset="100%" stop-color="#fbbf24"/>
                    </linearGradient>
                </defs>
                <path d="M10.5 3.2c.6 4.4 2.4 6.2 6.8 6.8-4.4.6-6.2 2.4-6.8 6.8-.6-4.4-2.4-6.2-6.8-6.8 4.4-.6 6.2-2.4 6.8-6.8z" fill="url(#ai1)"/>
                <path d="M18.2 12.6c.3 2.1 1.1 2.9 3.2 3.2-2.1.3-2.9 1.1-3.2 3.2-.3-2.1-1.1-2.9-3.2-3.2 2.1-.3 2.9-1.1 3.2-3.2z" fill="url(#ai2)"/>
            </svg>"##.to_string();
        }
        "object_select" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <path d="M5 10a5.5 5.5 0 0 1 10.6-2.1" fill="none" stroke="{color_hex}" stroke-width="1.6" stroke-dasharray="2.4 2" stroke-linecap="round"/>
                    <path d="M5.5 14.5A5.5 5.5 0 0 0 11 19" fill="none" stroke="{color_hex}" stroke-width="1.6" stroke-dasharray="2.4 2" stroke-linecap="round"/>
                    <path d="M13 11.5l7.2 3.4-3.1 1.2-1.2 3.1z" fill="#60cdff" stroke="#60cdff" stroke-width="1.1" stroke-linejoin="round"/>
                    <path d="M17.5 3.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z" fill="#60cdff"/>
                </svg>"##
            );
        }
        "brush_v" => {
            return format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
                    <path d="M9 3h6l-.8 7.5H9.8z" fill="none" stroke="{color_hex}" stroke-width="1.5" stroke-linejoin="round"/>
                    <rect x="9.5" y="10.5" width="5" height="2.8" rx="0.6" fill="#60cdff" fill-opacity="0.35" stroke="{color_hex}" stroke-width="1.4"/>
                    <path d="M9.6 13.5h4.8c0 3.2-.6 5.6-2.4 7.3-1.8-1.7-2.4-4.1-2.4-7.3z" fill="{color_hex}" fill-opacity="0.88"/>
                </svg>"##
            );
        }
        _ => {}
    }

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
        "lightning" => r#"<path d="M10 2h6l-3 7h6l-9 13 2-8H6z"/>"#.into(),
        "eye" => {
            r#"<path d="M2 12s4-6 10-6 10 6 10 6-4 6-10 6-10-6-10-6z"/><circle cx="12" cy="12" r="2.6"/>"#.into()
        }
        "eye_off" => {
            r#"<path d="M3 3l18 18 M10.5 6.2A9.8 9.8 0 0 1 12 6c6 0 10 6 10 6a17 17 0 0 1-3.4 3.8 M6.4 8.6A17 17 0 0 0 2 12s4 6 10 6a9.8 9.8 0 0 0 3.2-.5"/>"#.into()
        }
        "save" => {
            r#"<rect x="4" y="3" width="16" height="18" rx="1.5"/><path d="M8 3v6h8V3 M8 21v-7h8v7"/>"#.into()
        }
        "undo" => r#"<path d="M8 5L3 10l5 5 M3 10h9q8 0 8 9"/>"#.into(),
        "redo" => r#"<path d="M16 5l5 5-5 5 M21 10h-9q-8 0-8 9"/>"#.into(),
        "new" | "document" => r#"<path d="M6 3h8l4 4v14H6z M14 3v5h4"/>"#.into(),
        "open" => r#"<path d="M3 7h7l3 3h8l-3 10H3z M3 7V4h7l3 3h7v3"/>"#.into(),
        "paste" => {
            r#"<rect x="5" y="5" width="14" height="16" rx="1.5"/><rect x="9" y="3" width="6" height="4" rx="1"/>"#.into()
        }
        "copy" => r#"<rect x="8" y="7" width="11" height="14" rx="1.5"/><path d="M15 7V3H4v14h4"/>"#.into(),
        "cut" => {
            r#"<circle cx="6" cy="17" r="3"/><circle cx="18" cy="17" r="3"/><path d="M7 14L18 3 M17 14L6 3"/>"#.into()
        }
        "select" => {
            r#"<rect x="3.5" y="4.5" width="17" height="15" rx="1.5" stroke-dasharray="3.2 2.4"/>"#.into()
        }
        "crop" => r#"<path d="M7 3v14h14 M3 7h14v14"/>"#.into(),
        "text" => r#"<path d="M5.5 19.5L12 4.5l6.5 15 M7.8 14.5h8.4"/>"#.into(),
        "outline" => r#"<path d="M4 16L16 4l4 4L8 20H4z M13 7l4 4 M3 22h18"/>"#.into(),
        "fill" => r#"<path d="M4 13l9-9 8 8-9 9z M7 3l9 9 M3 14h17"/>"#.into(),
        "size" => {
            r#"<path d="M3 4h18 M3 9h18"/><path d="M3 15h18" stroke-width="3"/><path d="M3 21h18" stroke-width="4"/>"#.into()
        }
        "align_left" => r#"<path d="M3 5h18 M3 10h12 M3 15h16 M3 20h10"/>"#.into(),
        "align_center" => r#"<path d="M3 5h18 M6 10h12 M4 15h16 M7 20h10"/>"#.into(),
        "align_right" => r#"<path d="M3 5h18 M9 10h12 M5 15h16 M11 20h10"/>"#.into(),
        "status_pos" => r#"<path d="M5 4l13 7-5.5 1.8L10.5 19z"/>"#.into(),
        "status_dim" => r#"<rect x="4" y="4" width="16" height="16" rx="1.5"/><path d="M8 16l8-8"/>"#.into(),
        "status_file" => r#"<rect x="5" y="3.5" width="14" height="17" rx="1.5"/><path d="M8 8h8 M8 12h8 M8 16h5"/>"#.into(),
        "fit_screen" => r#"<path d="M4 9V4h5 M15 4h5v5 M20 15v5h-5 M9 20H4v-5"/>"#.into(),
        "settings" => {
            r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.08a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.08a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>"#.into()
        }
        "export" => {
            r#"<path d="M12 15V4 M8 8l4-4 4 4 M4 14v5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5"/>"#.into()
        }
        "import_canvas" => {
            r#"<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.4"/><path d="M4 16l4-4 3 3 3-3 6 5 M12 2v5 M9.5 4.8L12 7.2l2.5-2.4"/>"#.into()
        }
        "recent" => {
            r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v4.8l3.2 2"/>"#.into()
        }
        "save_as" => {
            r#"<path d="M5 3h11l3 3v5 M5 3v16a2 2 0 0 0 2 2h4 M8 3v5h7V3"/><path d="M14.5 19.5l5-5 1.8 1.8-5 5H14.5z"/>"#.into()
        }
        "save_project" => {
            r#"<rect x="4" y="3" width="16" height="18" rx="1.5"/><path d="M8 3v5h8V3 M7.5 13.5L12 16l4.5-2.5 M7.5 16.5L12 19l4.5-2.5"/>"#.into()
        }
        "print" => {
            r#"<path d="M6 9V4h12v5 M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2"/><rect x="6" y="14" width="12" height="6" rx="1"/>"#.into()
        }
        "wallpaper" => {
            r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8 M12 17v4 M4 14l4.5-4 3.5 3 2.5-2 5.5 4"/>"#.into()
        }
        "properties" => {
            r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M7.5 9.5h9 M7.5 13h6 M7.5 16.5h4"/>"#.into()
        }
        "exit" => r#"<path d="M6 6l12 12 M18 6L6 18"/>"#.into(),
        "trash" => {
            r#"<path d="M4 7h16 M9 4h6 M6 7l1 13a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-13 M10 11v6 M14 11v6"/>"#.into()
        }
        "select_all" => {
            r#"<rect x="3.5" y="3.5" width="17" height="17" rx="1.5" stroke-dasharray="3 2"/><rect x="7.5" y="7.5" width="9" height="9" rx="1"/>"#.into()
        }
        "invert_sel" => {
            r#"<rect x="3.5" y="3.5" width="17" height="17" rx="1.5" stroke-dasharray="3 2"/><path d="M8 8h8v8H8z" fill="currentColor" opacity="0.35"/>"#.into()
        }
        "invert_colors" => {
            r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="currentColor"/>"#.into()
        }
        "zoom_in" => {
            r#"<circle cx="10.5" cy="10.5" r="6.5"/><path d="M15.4 15.4L20 20 M10.5 7.5v6 M7.5 10.5h6"/>"#.into()
        }
        "zoom_out" => {
            r#"<circle cx="10.5" cy="10.5" r="6.5"/><path d="M15.4 15.4L20 20 M7.5 10.5h6"/>"#.into()
        }
        "zoom_100" => {
            r#"<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M8 9.5v5 M12 9.5v5 M16 9.5v5"/>"#.into()
        }
        "rulers" => {
            r#"<path d="M4 4h16v4H8v12H4z M11 4v2.5 M15 4v2.5 M4 11h2.5 M4 15h2.5"/>"#.into()
        }
        "grid" => {
            r#"<rect x="3.5" y="3.5" width="17" height="17" rx="1.5"/><path d="M9.2 3.5v17 M14.8 3.5v17 M3.5 9.2h17 M3.5 14.8h17"/>"#.into()
        }
        "statusbar" => {
            r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M3.5 15h17"/>"#.into()
        }
        "thumbnail" => {
            r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><rect x="11.5" y="10.5" width="6.5" height="6" rx="1" fill="currentColor" opacity="0.35"/>"#.into()
        }
        "fullscreen" => {
            r#"<path d="M4 9V4h5 M15 4h5v5 M20 15v5h-5 M9 20H4v-5 M4 4l5.5 5.5 M20 4l-5.5 5.5 M4 20l5.5-5.5 M20 20l-5.5-5.5"/>"#.into()
        }
        "opacity_drop" => {
            r#"<path d="M12 3.5C9.5 7 6 10.5 6 14.5a6 6 0 0 0 12 0C18 10.5 14.5 7 12 3.5z"/><path d="M12 3.5a6 6 0 0 1 0 17z" fill="currentColor" opacity="0.7"/>"#.into()
        }
        "hardness" => {
            r#"<circle cx="12" cy="12" r="8" stroke-dasharray="2.5 2"/><circle cx="12" cy="12" r="4" fill="currentColor"/>"#.into()
        }
        "check" => r#"<path d="M5 12.5l4.5 4.5L19 7.5" stroke-width="2"/>"#.into(),
        "chevron_right" => r#"<path d="M9 6l6 6-6 6"/>"#.into(),
        "chevron_down" => r#"<path d="M6 9l6 6 6-6"/>"#.into(),
        "chevron_up" => r#"<path d="M6 15l6-6 6 6"/>"#.into(),
        "link_chain" => {
            r#"<path d="M10 13a4 4 0 0 0 5.6 0l2.2-2.2a4 4 0 0 0-5.6-5.6L10.8 6.6 M14 11a4 4 0 0 0-5.6 0l-2.2 2.2a4 4 0 1 0 5.6 5.6l1.4-1.4"/>"#.into()
        }
        "folder" => {
            r#"<path d="M3 6.5a2 2 0 0 1 2-2h4.5l2 2H19a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#.into()
        }
        "bg_tile" => {
            r#"<rect x="4" y="4" width="16" height="16" rx="2.5"/><path d="M4 12h16 M12 4v16" opacity="0.45"/>"#.into()
        }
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
        "cloud" => r#"<path d="M5 18C-1 15 2 9 6 9C5 2 15 1 17 7C24 5 25 16 20 18z"/>"#.into(),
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
        _ => r#"<circle cx="12" cy="12" r="8"/>"#.into(),
    };

    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill="none" color="{color_hex}" stroke="{color_hex}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{body}</g></svg>"#
    )
}

/// Supersampling factor for SVG icons and circular swatches so every glyph renders at
/// razor-sharp vector resolution on 1×, 1.25×, 1.5×, 2×, and 3× HiDPI displays across all UI scales.
const ICON_HIDPI_SCALE: u32 = 3;

/// Renders an SVG glyph to a `gdk::MemoryTexture` at 3× HiDPI supersampled resolution.
/// Callers set `gtk::Image::set_pixel_size(size)` for exact logical layout while GTK4/GSK
/// renders the high-resolution texture crisply into physical framebuffer pixels.
pub fn glyph_texture(key: &str, size: u32, color_hex: &str) -> gdk::MemoryTexture {
    let svg = glyph_svg(key, color_hex);
    let raster = (size.max(1) * ICON_HIDPI_SCALE).max(24);
    let mut pixmap = tiny_skia::Pixmap::new(raster, raster).expect("valid icon size");
    if let Ok(tree) = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()) {
        let sx = raster as f32 / tree.size().width();
        let sy = raster as f32 / tree.size().height();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(sx, sy),
            &mut pixmap.as_mut(),
        );
    }
    let bytes = glib::Bytes::from(pixmap.data());
    gdk::MemoryTexture::new(
        raster as i32,
        raster as i32,
        gdk::MemoryFormat::R8g8b8a8Premultiplied,
        &bytes,
        (raster * 4) as usize,
    )
}

/// Renders a crisp HiDPI anti-aliased **circular** color swatch (matching Windows 11 MS Paint's Fluent palette).
pub fn circle_swatch_texture(color: Rgba, size: u32) -> gdk::MemoryTexture {
    let scale = ICON_HIDPI_SCALE as f32;
    let dim = (size.max(8) * ICON_HIDPI_SCALE) as usize;
    let mut data = vec![0u8; dim * dim * 4];
    let center = (dim as f32 - 1.0) * 0.5;
    let outer_r = dim as f32 * 0.5 - 0.5 * scale;
    let inner_r = outer_r - 1.1 * scale;
    let cell = (4 * ICON_HIDPI_SCALE as usize).max(4);

    for y in 0..dim {
        let dy = y as f32 - center;
        for x in 0..dim {
            let dx = x as f32 - center;
            let dist = dx.hypot(dy);
            let cov = (outer_r - dist + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let bg = if ((x / cell) + (y / cell)).is_multiple_of(2) {
                Rgba::rgb(0xe8, 0xe8, 0xe8)
            } else {
                Rgba::rgb(0xa4, 0xa4, 0xa4)
            };
            let fill = Rgba::blend_over(bg, color);
            // Subtle crisp rim so black swatches stay visible on dark backgrounds and white on light
            let border_mix = ((dist - inner_r) / scale).clamp(0.0, 1.0) * 0.35;
            let rim = 165.0f32;
            let r = (fill.r as f32 * (1.0 - border_mix) + rim * border_mix).round() as u8;
            let g = (fill.g as f32 * (1.0 - border_mix) + rim * border_mix).round() as u8;
            let b = (fill.b as f32 * (1.0 - border_mix) + rim * border_mix).round() as u8;
            let a = (cov * 255.0).round().clamp(0.0, 255.0) as u8;

            let off = (y * dim + x) * 4;
            data[off] = r;
            data[off + 1] = g;
            data[off + 2] = b;
            data[off + 3] = a;
        }
    }
    let bytes = glib::Bytes::from_owned(data);
    gdk::MemoryTexture::new(
        dim as i32,
        dim as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        dim * 4,
    )
}

/// Renders an unused HiDPI circular custom-color slot (hollow subtle ring, matching Windows 11 MS Paint).
pub fn empty_circle_swatch_texture(size: u32) -> gdk::MemoryTexture {
    let scale = ICON_HIDPI_SCALE as f32;
    let dim = (size.max(8) * ICON_HIDPI_SCALE) as usize;
    let mut data = vec![0u8; dim * dim * 4];
    let center = (dim as f32 - 1.0) * 0.5;
    let outer_r = dim as f32 * 0.5 - 0.8 * scale;
    let inner_r = outer_r - 1.2 * scale;

    for y in 0..dim {
        let dy = y as f32 - center;
        for x in 0..dim {
            let dx = x as f32 - center;
            let dist = dx.hypot(dy);
            let outer_cov = (outer_r - dist + 0.5).clamp(0.0, 1.0);
            let inner_cov = (dist - inner_r + 0.5).clamp(0.0, 1.0);
            let ring = (outer_cov * inner_cov).clamp(0.0, 1.0);
            if ring <= 0.0 {
                continue;
            }
            let off = (y * dim + x) * 4;
            data[off] = 150;
            data[off + 1] = 158;
            data[off + 2] = 172;
            data[off + 3] = (ring * 135.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    let bytes = glib::Bytes::from_owned(data);
    gdk::MemoryTexture::new(
        dim as i32,
        dim as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        dim * 4,
    )
}

/// Renders a rectangular color swatch (used by the custom Edit Colors dialog).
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

/// Renders an authentic Windows 11 Paint wavy stroke preview using the real `paint-core` brush engine.
pub fn brush_preview_texture(
    style: paint_core::BrushStyle,
    width: u32,
    height: u32,
    color_hex: &str,
) -> gdk::MemoryTexture {
    use paint_core::brushes::{draw_stroke, SprayRng, StrokeParams};
    use paint_core::{BrushStyle, EraserShape, ImageBuffer, Tool};

    let w = width.max(64);
    let h = height.max(22);
    let stroke_color = Rgba::from_hex(color_hex).unwrap_or(Rgba::WHITE);
    let mut img = ImageBuffer::blank(w, h, Rgba::TRANSPARENT);
    let mut rng = SprayRng::new(0x5A17_BEEF);

    let (stroke_w, hardness, opacity) = match style {
        // Airbrush computes spray radius = width * 2, so width=2 produces an ~8 px misty S-curve
        BrushStyle::Airbrush => (2, 25, 42),
        BrushStyle::Watercolor => (9, 88, 100),
        BrushStyle::Marker => (9, 88, 100),
        BrushStyle::Oil => (8, 88, 100),
        BrushStyle::Crayon => (8, 88, 100),
        BrushStyle::NaturalPencil => (5, 88, 100),
        BrushStyle::Calligraphy1 | BrushStyle::Calligraphy2 => (8, 88, 100),
        _ => (7, 88, 100),
    };

    let x0 = 9.0f32;
    let x1 = (w as f32) - 9.0;
    let cy = (h as f32) * 0.5;
    let amp = (h as f32) * 0.24;
    let steps = 36usize;
    let mut prev: Option<(i32, i32)> = None;
    let mut dist = 0.0f32;

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 + (x1 - x0) * t;
        // Authentic MS Paint wavy S-curve (rises left, dips right, lifts slightly at tip)
        let y = cy - amp * (t * TAU).sin();
        let pt = (x.round() as i32, y.round() as i32);
        if let Some(a) = prev {
            let seg = ((pt.0 - a.0) as f32).hypot((pt.1 - a.1) as f32);
            let params = StrokeParams {
                tool: Tool::Brush,
                brush_style: style,
                eraser_shape: EraserShape::Round,
                primary: stroke_color,
                secondary: Rgba::TRANSPARENT,
                right_button: false,
                width: stroke_w,
                hardness,
                opacity,
                stroke_distance: dist,
            };
            let _ = draw_stroke(&mut img, a, pt, params, &mut rng);
            dist += seg;
        }
        prev = Some(pt);
    }

    let bytes = glib::Bytes::from(img.data());
    gdk::MemoryTexture::new(
        w as i32,
        h as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        (w * 4) as usize,
    )
}
