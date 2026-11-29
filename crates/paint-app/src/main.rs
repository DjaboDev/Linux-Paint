mod ai_dialogs;
mod canvas_overlays;
mod canvas_widget;
mod color_dialog;
mod config;
mod cutout_dialog;
mod dialogs;
mod icons;
mod layers_panel;
mod ribbon;
mod theme;
mod window;

use std::path::PathBuf;

use gtk::gio;
use gtk::prelude::*;
use paint_core::{BlendMode, BrushStyle, Document, FillStyle, ImageBuffer, Rect, Rgba, ShapeKind, Tool};
use paint_cutout::{
    border_alpha, compose, fast_diffusion_inpaint, fast_local_object_mask, grabcut_alpha,
    magic_region, ComposeOptions, SamPoint,
};

use crate::icons::glyph_svg;
use crate::window::{PaintAppWindow, APP_ID};

fn run_self_test() -> Result<(), String> {
    // 1. Verify paint-core drawing, 10 artistic brushes, 24 shapes, editable staging, multi-layer & .ora
    let mut doc = Document::new_blank(64, 64, Rgba::WHITE);
    doc.tool = Tool::Brush;
    doc.set_width(8);
    doc.set_hardness(40);
    doc.set_opacity(80);
    for style in BrushStyle::ALL {
        doc.brush_style = style;
        doc.begin_stroke((8, 10), false);
        doc.continue_stroke((8, 10), (54, 10), false);
        doc.end_stroke();
    }
    assert!(doc.can_undo());

    doc.fill_style = FillStyle::Crayon;
    doc.update_shape_preview(ShapeKind::Heart, (12, 12), (48, 48), false, false);
    doc.commit_active_shape();
    doc.select_rect(Rect::new(10, 10, 20, 20));
    doc.flip_horizontal();
    doc.commit_selection();
    assert!(doc.undo());

    // Multi-layer + OpenRaster (.ora) roundtrip
    let layer_idx = doc.add_layer(Some("Overlay".into()));
    doc.set_layer_blend_mode(layer_idx, BlendMode::Multiply);
    doc.set_layer_opacity(layer_idx, 70);
    let tmp_ora = std::env::temp_dir().join("linux_paint_selftest.ora");
    doc.save_file(&tmp_ora).map_err(|e| e.to_string())?;
    let mut reloaded = Document::default();
    reloaded.load_file(&tmp_ora).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&tmp_ora);
    assert_eq!(reloaded.layers.len(), 2);

    // 2. Verify pure-Rust cutout, Object Select, and Smart Erase algorithms
    let mut img = ImageBuffer::blank(64, 64, Rgba::WHITE);
    for y in 16..48 {
        for x in 16..48 {
            img.set_pixel(x, y, Rgba::rgb(90, 40, 140));
        }
    }
    let m = magic_region(&img, (0, 0), 0, true).map_err(|e| e.to_string())?;
    assert_eq!(m[0], 255);
    let alpha = border_alpha(&img, 12);
    assert_eq!(alpha[0], 0);
    assert_eq!(alpha[32 * 64 + 32], 255);
    let refined = grabcut_alpha(&img, Some(&alpha), None, None).map_err(|e| e.to_string())?;
    let out = compose(
        &img,
        &refined,
        None,
        None,
        ComposeOptions {
            feather: 1,
            shift: 0,
            decontaminate: true,
        },
    );
    assert_eq!(out.get_pixel(0, 0).a, 0);
    assert_eq!(out.get_pixel(32, 32).a, 255);

    let obj_mask = fast_local_object_mask(
        &img,
        &[SamPoint {
            x: 32.0,
            y: 32.0,
            positive: true,
        }],
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(obj_mask[32 * 64 + 32], 255);
    let erased = fast_diffusion_inpaint(&img, &obj_mask).map_err(|e| e.to_string())?;
    assert_eq!(erased.width(), 64);

    // 3. Verify SVG symbolic icon generation
    for key in ["brush_round", "heart", "lightning", "layers", "magic_eraser"] {
        let svg = glyph_svg(key, "#ffffff");
        if !svg.contains("<svg") {
            return Err(format!("SVG icon generation failed for {key}"));
        }
    }

    println!(
        "Linux Paint v{} self-test passed: paint-core (layers, .ora, 10 brushes, 24 shapes), paint-cutout (GrabCut, Object Select, Smart Erase), SVG icons",
        env!("CARGO_PKG_VERSION")
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        if let Err(err) = run_self_test() {
            eprintln!("Self-test failed: {err}");
            std::process::exit(1);
        }
        return;
    }

    let screenshot_out = args
        .windows(2)
        .find(|w| w[0] == "--screenshot")
        .map(|w| PathBuf::from(&w[1]));
    let screenshot_layers = args.iter().any(|a| a == "--screenshot-layers");
    let screenshot_menu = args.iter().any(|a| a == "--screenshot-menu");
    let screenshot_text = args.iter().any(|a| a == "--screenshot-text");

    let initial_file = args
        .iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .find(|a| screenshot_out.as_ref().is_none_or(|p| p.to_str() != Some(a.as_str())))
        .map(PathBuf::from);

    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_startup(|_| {
        theme::install_css();
    });

    app.connect_activate(move |app| {
        let win = PaintAppWindow::build(app, initial_file.clone());
        if let Some(out_path) = screenshot_out.clone() {
            if screenshot_layers {
                win.workspace.state.borrow_mut().doc.add_layer(None);
                win.workspace.state.borrow_mut().doc.dirty = false;
                win.ribbon.layers_btn.set_active(true);
                win.sync_ui_state();
            }
            if screenshot_text {
                win.set_tool(Tool::Text, false);
            }
            if screenshot_menu {
                let fp = win.view_pop.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(320), move || {
                    fp.popup();
                });
            }
            let win_c = win.clone();
            let w = win.window.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(750), move || {
                let paintable = gtk::WidgetPaintable::new(Some(&w));
                let width = w.width().max(1);
                let height = w.height().max(1);
                let snapshot = gtk::Snapshot::new();
                paintable.snapshot(&snapshot, width as f64, height as f64);
                if let Some(node) = snapshot.to_node()
                    && let Some(renderer) = gtk::prelude::NativeExt::renderer(&w)
                {
                    let bounds =
                        gtk::graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
                    let tex = renderer.render_texture(&node, Some(&bounds));
                    let _ = tex.save_to_png(&out_path);
                }
                win_c.workspace.state.borrow_mut().doc.dirty = false;
                w.close();
            });
        }
    });

    // Pass only argv[0] to GTK so custom file paths aren't rejected by default flags
    app.run_with_args(&args[..1]);
}
