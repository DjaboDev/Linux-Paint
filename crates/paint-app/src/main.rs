mod canvas_widget;
mod color_dialog;
mod config;
mod cutout_dialog;
mod icons;
mod ribbon;
mod theme;
mod window;

use std::path::PathBuf;

use gtk::gio;
use gtk::prelude::*;
use paint_core::{Document, ImageBuffer, Rect, Rgba, ShapeKind, Tool};
use paint_cutout::{border_alpha, compose, grabcut_alpha, magic_region, ComposeOptions};

use crate::icons::glyph_svg;
use crate::window::{PaintAppWindow, APP_ID};

fn run_self_test() -> Result<(), String> {
    // 1. Verify paint-core drawing, shapes, selection transform fix, and undo/redo
    let mut doc = Document::new_blank(64, 64, Rgba::WHITE);
    doc.tool = Tool::Brush;
    doc.set_width(8);
    doc.set_hardness(40);
    doc.begin_stroke((10, 10), false);
    doc.continue_stroke((10, 10), (50, 10), false);
    doc.end_stroke();
    assert!(doc.can_undo());

    doc.update_shape_preview(ShapeKind::Ellipse, (12, 12), (48, 48), false, false);
    doc.commit_shape_preview();
    doc.select_rect(Rect::new(10, 10, 20, 20));
    doc.flip_horizontal();
    doc.commit_selection();
    assert!(doc.undo());

    // 2. Verify pure-Rust cutout algorithms (magic, border, grabcut, halo)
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

    // 3. Verify SVG symbolic icon generation
    let svg = glyph_svg("brush_round", "#ffffff");
    if !svg.contains("<svg") {
        return Err("SVG icon generation failed".into());
    }

    println!("Linux Paint Rust self-test passed: paint-core, paint-cutout (pure Rust GrabCut + halo), SVG icons");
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

    let initial_file = args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .map(PathBuf::from);

    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_startup(|_| {
        theme::install_css();
    });

    app.connect_activate(move |app| {
        let _win = PaintAppWindow::build(app, initial_file.clone());
    });

    // Pass only argv[0] to GTK so custom file paths aren't rejected by default flags
    app.run_with_args(&args[..1]);
}
