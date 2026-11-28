use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use paint_core::color::DEFAULT_PALETTE;
use paint_core::i18n::tr;
use paint_core::Rgba;

use crate::icons::swatch_texture;

#[derive(Clone, Copy)]
struct Hsva {
    h: f64, // 0..360
    s: f64, // 0..1
    v: f64, // 0..1
    a: f64, // 0..1
}

impl Hsva {
    fn from_rgba(c: Rgba) -> Self {
        let r = c.r as f64 / 255.0;
        let g = c.g as f64 / 255.0;
        let b = c.b as f64 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d < 1e-6 {
            0.0
        } else if (max - r).abs() < 1e-6 {
            60.0 * (((g - b) / d).rem_euclid(6.0))
        } else if (max - g).abs() < 1e-6 {
            60.0 * (((b - r) / d) + 2.0)
        } else {
            60.0 * (((r - g) / d) + 4.0)
        };
        let s = if max < 1e-6 { 0.0 } else { d / max };
        Self {
            h: h.rem_euclid(360.0),
            s,
            v: max,
            a: c.a as f64 / 255.0,
        }
    }

    fn to_rgba(self) -> Rgba {
        let c = self.v * self.s;
        let h = self.h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r1, g1, b1) = match h as i32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = self.v - c;
        Rgba::new(
            ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            (self.a * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    }
}

/// Resizable, full-featured Edit Colors dialog with 2D SV square, Hue & Alpha bars,
/// RGB/HSV/Hex controls, before/after swatch preview, and basic colors palette.
pub fn open_color_dialog<F>(parent: &gtk::ApplicationWindow, initial: Rgba, on_pick: F)
where
    F: Fn(Rgba) + 'static,
{
    let dlg = gtk::Window::builder()
        .title(tr("Edit colors"))
        .transient_for(parent)
        .modal(true)
        .default_width(680)
        .default_height(460)
        .resizable(true)
        .build();

    let header = gtk::HeaderBar::new();
    let cancel_btn = gtk::Button::with_label(&tr("Cancel"));
    let ok_btn = gtk::Button::with_label(&tr("Select"));
    ok_btn.add_css_class("suggested-action");
    header.pack_start(&cancel_btn);
    header.pack_end(&ok_btn);
    dlg.set_titlebar(Some(&header));

    let state = Rc::new(RefCell::new(Hsva::from_rgba(initial)));
    let syncing = Rc::new(Cell::new(false));

    let root = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    root.set_margin_top(14);
    root.set_margin_bottom(14);
    root.set_margin_start(16);
    root.set_margin_end(16);

    // --- Left: SV square + Hue bar + Alpha bar ---
    let left_col = gtk::Box::new(gtk::Orientation::Vertical, 10);
    left_col.set_hexpand(true);
    left_col.set_vexpand(true);

    let picker_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    picker_row.set_hexpand(true);
    picker_row.set_vexpand(true);

    let sv_area = gtk::DrawingArea::new();
    sv_area.set_content_width(280);
    sv_area.set_content_height(260);
    sv_area.set_hexpand(true);
    sv_area.set_vexpand(true);
    sv_area.set_cursor_from_name(Some("crosshair"));

    let hue_area = gtk::DrawingArea::new();
    hue_area.set_content_width(28);
    hue_area.set_content_height(260);
    hue_area.set_vexpand(true);
    hue_area.set_cursor_from_name(Some("ns-resize"));

    picker_row.append(&sv_area);
    picker_row.append(&hue_area);
    left_col.append(&picker_row);

    // Alpha bar
    let alpha_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let alpha_title = gtk::Label::new(Some(&tr("Opacity")));
    alpha_title.set_xalign(0.0);
    let alpha_area = gtk::DrawingArea::new();
    alpha_area.set_content_height(24);
    alpha_area.set_hexpand(true);
    alpha_area.set_cursor_from_name(Some("ew-resize"));
    alpha_row.append(&alpha_title);
    alpha_row.append(&alpha_area);
    left_col.append(&alpha_row);

    // Basic palette strip underneath
    let pal_lbl = gtk::Label::new(Some(&tr("Basic colors")));
    pal_lbl.set_xalign(0.0);
    pal_lbl.add_css_class("dim-label");
    left_col.append(&pal_lbl);

    let pal_grid = gtk::Grid::new();
    pal_grid.set_row_spacing(4);
    pal_grid.set_column_spacing(4);

    // --- Right: Preview + Hex + RGB + HSV ---
    let right_col = gtk::Box::new(gtk::Orientation::Vertical, 12);
    right_col.set_size_request(230, -1);

    // Before / After preview
    let preview_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let cur_col_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
    cur_col_box.set_hexpand(true);
    let cur_lbl = gtk::Label::new(Some(&tr("Current")));
    cur_lbl.add_css_class("dim-label");
    let cur_preview = gtk::DrawingArea::new();
    cur_preview.set_content_height(42);
    cur_preview.set_hexpand(true);
    cur_col_box.append(&cur_lbl);
    cur_col_box.append(&cur_preview);

    let new_col_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
    new_col_box.set_hexpand(true);
    let new_lbl = gtk::Label::new(Some(&tr("New color")));
    new_lbl.add_css_class("dim-label");
    let new_preview = gtk::DrawingArea::new();
    new_preview.set_content_height(42);
    new_preview.set_hexpand(true);
    new_col_box.append(&new_lbl);
    new_col_box.append(&new_preview);

    preview_box.append(&cur_col_box);
    preview_box.append(&new_col_box);
    right_col.append(&preview_box);

    // Hex entry
    let hex_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let hex_lbl = gtk::Label::new(Some("Hex"));
    hex_lbl.set_width_chars(4);
    hex_lbl.set_xalign(0.0);
    let hex_entry = gtk::Entry::new();
    hex_entry.set_hexpand(true);
    hex_row.append(&hex_lbl);
    hex_row.append(&hex_entry);
    right_col.append(&hex_row);

    // RGB + Alpha spin buttons
    let rgba_grid = gtk::Grid::new();
    rgba_grid.set_row_spacing(6);
    rgba_grid.set_column_spacing(8);

    let r_spin = gtk::SpinButton::with_range(0.0, 255.0, 1.0);
    let g_spin = gtk::SpinButton::with_range(0.0, 255.0, 1.0);
    let b_spin = gtk::SpinButton::with_range(0.0, 255.0, 1.0);
    let a_spin = gtk::SpinButton::with_range(0.0, 255.0, 1.0);
    for (row, (lbl, sp)) in [
        ("R", &r_spin),
        ("G", &g_spin),
        ("B", &b_spin),
        ("A", &a_spin),
    ]
    .into_iter()
    .enumerate()
    {
        let l = gtk::Label::new(Some(lbl));
        l.set_width_chars(3);
        l.set_xalign(0.0);
        sp.set_hexpand(true);
        rgba_grid.attach(&l, 0, row as i32, 1, 1);
        rgba_grid.attach(sp, 1, row as i32, 1, 1);
    }
    right_col.append(&rgba_grid);

    right_col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    // HSV spin buttons
    let hsv_grid = gtk::Grid::new();
    hsv_grid.set_row_spacing(6);
    hsv_grid.set_column_spacing(8);
    let h_spin = gtk::SpinButton::with_range(0.0, 359.0, 1.0);
    let s_spin = gtk::SpinButton::with_range(0.0, 100.0, 1.0);
    let v_spin = gtk::SpinButton::with_range(0.0, 100.0, 1.0);
    for (row, (lbl, sp)) in [("H°", &h_spin), ("S%", &s_spin), ("V%", &v_spin)]
        .into_iter()
        .enumerate()
    {
        let l = gtk::Label::new(Some(lbl));
        l.set_width_chars(3);
        l.set_xalign(0.0);
        sp.set_hexpand(true);
        hsv_grid.attach(&l, 0, row as i32, 1, 1);
        hsv_grid.attach(sp, 1, row as i32, 1, 1);
    }
    right_col.append(&hsv_grid);

    // Sync helper
    let refresh_all = {
        let state = state.clone();
        let syncing = syncing.clone();
        let sv_area = sv_area.clone();
        let hue_area = hue_area.clone();
        let alpha_area = alpha_area.clone();
        let new_preview = new_preview.clone();
        let hex_entry = hex_entry.clone();
        let r_spin = r_spin.clone();
        let g_spin = g_spin.clone();
        let b_spin = b_spin.clone();
        let a_spin = a_spin.clone();
        let h_spin = h_spin.clone();
        let s_spin = s_spin.clone();
        let v_spin = v_spin.clone();
        Rc::new(move |update_hex: bool| {
            syncing.set(true);
            let hsva = *state.borrow();
            let c = hsva.to_rgba();
            r_spin.set_value(c.r as f64);
            g_spin.set_value(c.g as f64);
            b_spin.set_value(c.b as f64);
            a_spin.set_value(c.a as f64);
            h_spin.set_value(hsva.h.round().clamp(0.0, 359.0));
            s_spin.set_value((hsva.s * 100.0).round().clamp(0.0, 100.0));
            v_spin.set_value((hsva.v * 100.0).round().clamp(0.0, 100.0));
            if update_hex {
                let hex = if c.a == 255 {
                    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
                } else {
                    format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a)
                };
                hex_entry.set_text(&hex);
            }
            syncing.set(false);
            sv_area.queue_draw();
            hue_area.queue_draw();
            alpha_area.queue_draw();
            new_preview.queue_draw();
        })
    };

    // Populate basic palette grid (20 basic colors + transparent)
    for (idx, col) in DEFAULT_PALETTE
        .iter()
        .copied()
        .chain(std::iter::once(Rgba::TRANSPARENT))
        .enumerate()
    {
        let btn = gtk::Button::new();
        btn.add_css_class("flat");
        btn.add_css_class("swatch-btn");
        let img = gtk::Image::from_paintable(Some(&swatch_texture(col, 22, 22)));
        img.set_pixel_size(22);
        btn.set_child(Some(&img));
        if col.a == 0 {
            btn.set_tooltip_text(Some(&tr("Transparent (Alpha 0)")));
        } else {
            btn.set_tooltip_text(Some(&col.to_hex()));
        }
        let st = state.clone();
        let ref_all = refresh_all.clone();
        btn.connect_clicked(move |_| {
            *st.borrow_mut() = Hsva::from_rgba(col);
            ref_all(true);
        });
        pal_grid.attach(&btn, (idx % 11) as i32, (idx / 11) as i32, 1, 1);
    }
    left_col.append(&pal_grid);

    root.append(&left_col);
    root.append(&right_col);
    dlg.set_child(Some(&root));

    // --- Drawing functions ---
    {
        let state = state.clone();
        sv_area.set_draw_func(move |_, cr, w, h| {
            let wf = w.max(1) as f64;
            let hf = h.max(1) as f64;
            let hsva = *state.borrow();
            let pure = Hsva {
                h: hsva.h,
                s: 1.0,
                v: 1.0,
                a: 1.0,
            }
            .to_rgba();

            // Base white -> pure hue horizontal gradient
            let hg = cairo::LinearGradient::new(0.0, 0.0, wf, 0.0);
            hg.add_color_stop_rgb(0.0, 1.0, 1.0, 1.0);
            hg.add_color_stop_rgb(
                1.0,
                pure.r as f64 / 255.0,
                pure.g as f64 / 255.0,
                pure.b as f64 / 255.0,
            );
            let _ = cr.set_source(&hg);
            cr.rectangle(0.0, 0.0, wf, hf);
            let _ = cr.fill();

            // Overlay transparent -> black vertical gradient
            let vg = cairo::LinearGradient::new(0.0, 0.0, 0.0, hf);
            vg.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.0);
            vg.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 1.0);
            let _ = cr.set_source(&vg);
            cr.rectangle(0.0, 0.0, wf, hf);
            let _ = cr.fill();

            // Subtle border
            cr.set_source_rgba(0.5, 0.5, 0.5, 0.4);
            cr.set_line_width(1.0);
            cr.rectangle(0.5, 0.5, wf - 1.0, hf - 1.0);
            let _ = cr.stroke();

            // Picker reticle
            let cx = hsva.s * wf;
            let cy = (1.0 - hsva.v) * hf;
            cr.set_source_rgb(0.0, 0.0, 0.0);
            cr.set_line_width(2.5);
            cr.arc(cx, cy, 6.5, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.set_line_width(1.5);
            cr.arc(cx, cy, 6.5, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
        });
    }

    {
        let state = state.clone();
        hue_area.set_draw_func(move |_, cr, w, h| {
            let wf = w.max(1) as f64;
            let hf = h.max(1) as f64;
            let grad = cairo::LinearGradient::new(0.0, 0.0, 0.0, hf);
            let stops = [
                (0.0 / 6.0, (1.0, 0.0, 0.0)),
                (1.0 / 6.0, (1.0, 1.0, 0.0)),
                (2.0 / 6.0, (0.0, 1.0, 0.0)),
                (3.0 / 6.0, (0.0, 1.0, 1.0)),
                (4.0 / 6.0, (0.0, 0.0, 1.0)),
                (5.0 / 6.0, (1.0, 0.0, 1.0)),
                (1.0, (1.0, 0.0, 0.0)),
            ];
            for (t, (r, g, b)) in stops {
                grad.add_color_stop_rgb(t, r, g, b);
            }
            let _ = cr.set_source(&grad);
            cr.rectangle(0.0, 0.0, wf, hf);
            let _ = cr.fill();

            cr.set_source_rgba(0.5, 0.5, 0.5, 0.4);
            cr.set_line_width(1.0);
            cr.rectangle(0.5, 0.5, wf - 1.0, hf - 1.0);
            let _ = cr.stroke();

            let y = (state.borrow().h / 360.0) * hf;
            cr.set_source_rgb(0.0, 0.0, 0.0);
            cr.set_line_width(3.0);
            cr.rectangle(1.0, y - 3.0, wf - 2.0, 6.0);
            let _ = cr.stroke();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.set_line_width(1.5);
            cr.rectangle(1.0, y - 3.0, wf - 2.0, 6.0);
            let _ = cr.stroke();
        });
    }

    {
        let state = state.clone();
        alpha_area.set_draw_func(move |_, cr, w, h| {
            let wf = w.max(1) as f64;
            let hf = h.max(1) as f64;
            draw_checker(cr, wf, hf);

            let c = state.borrow().to_rgba();
            let grad = cairo::LinearGradient::new(0.0, 0.0, wf, 0.0);
            grad.add_color_stop_rgba(0.0, c.r as f64 / 255.0, c.g as f64 / 255.0, c.b as f64 / 255.0, 0.0);
            grad.add_color_stop_rgba(1.0, c.r as f64 / 255.0, c.g as f64 / 255.0, c.b as f64 / 255.0, 1.0);
            let _ = cr.set_source(&grad);
            cr.rectangle(0.0, 0.0, wf, hf);
            let _ = cr.fill();

            cr.set_source_rgba(0.5, 0.5, 0.5, 0.4);
            cr.set_line_width(1.0);
            cr.rectangle(0.5, 0.5, wf - 1.0, hf - 1.0);
            let _ = cr.stroke();

            let x = state.borrow().a * wf;
            cr.set_source_rgb(0.0, 0.0, 0.0);
            cr.set_line_width(3.0);
            cr.rectangle(x - 3.0, 1.0, 6.0, hf - 2.0);
            let _ = cr.stroke();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.set_line_width(1.5);
            cr.rectangle(x - 3.0, 1.0, 6.0, hf - 2.0);
            let _ = cr.stroke();
        });
    }

    cur_preview.set_draw_func(move |_, cr, w, h| {
        draw_color_tile(cr, w as f64, h as f64, initial);
    });
    {
        let state = state.clone();
        new_preview.set_draw_func(move |_, cr, w, h| {
            draw_color_tile(cr, w as f64, h as f64, state.borrow().to_rgba());
        });
    }

    // --- Pointer drags on SV, Hue, Alpha ---
    {
        let drag = gtk::GestureDrag::new();
        let start = Rc::new(Cell::new((0.0f64, 0.0f64)));
        let update_sv = {
            let state = state.clone();
            let area = sv_area.clone();
            let ref_all = refresh_all.clone();
            Rc::new(move |x: f64, y: f64| {
                let w = area.width().max(1) as f64;
                let h = area.height().max(1) as f64;
                {
                    let mut st = state.borrow_mut();
                    st.s = (x / w).clamp(0.0, 1.0);
                    st.v = (1.0 - y / h).clamp(0.0, 1.0);
                }
                ref_all(true);
            })
        };
        let s1 = start.clone();
        let u1 = update_sv.clone();
        drag.connect_drag_begin(move |g, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            s1.set((x, y));
            u1(x, y);
        });
        let s2 = start.clone();
        let u2 = update_sv.clone();
        drag.connect_drag_update(move |_, ox, oy| {
            let (sx, sy) = s2.get();
            u2(sx + ox, sy + oy);
        });
        sv_area.add_controller(drag);
    }

    {
        let drag = gtk::GestureDrag::new();
        let start_y = Rc::new(Cell::new(0.0f64));
        let update_hue = {
            let state = state.clone();
            let area = hue_area.clone();
            let ref_all = refresh_all.clone();
            Rc::new(move |y: f64| {
                let h = area.height().max(1) as f64;
                state.borrow_mut().h = (y / h).clamp(0.0, 0.9999) * 360.0;
                ref_all(true);
            })
        };
        let sy1 = start_y.clone();
        let u1 = update_hue.clone();
        drag.connect_drag_begin(move |g, _, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            sy1.set(y);
            u1(y);
        });
        let sy2 = start_y.clone();
        let u2 = update_hue.clone();
        drag.connect_drag_update(move |_, _, oy| {
            u2(sy2.get() + oy);
        });
        hue_area.add_controller(drag);
    }

    {
        let drag = gtk::GestureDrag::new();
        let start_x = Rc::new(Cell::new(0.0f64));
        let update_alpha = {
            let state = state.clone();
            let area = alpha_area.clone();
            let ref_all = refresh_all.clone();
            Rc::new(move |x: f64| {
                let w = area.width().max(1) as f64;
                state.borrow_mut().a = (x / w).clamp(0.0, 1.0);
                ref_all(true);
            })
        };
        let sx1 = start_x.clone();
        let u1 = update_alpha.clone();
        drag.connect_drag_begin(move |g, x, _| {
            g.set_state(gtk::EventSequenceState::Claimed);
            sx1.set(x);
            u1(x);
        });
        let sx2 = start_x.clone();
        let u2 = update_alpha.clone();
        drag.connect_drag_update(move |_, ox, _| {
            u2(sx2.get() + ox);
        });
        alpha_area.add_controller(drag);
    }

    // --- Numeric inputs ---
    let on_rgba_changed = {
        let state = state.clone();
        let syncing = syncing.clone();
        let r_s = r_spin.clone();
        let g_s = g_spin.clone();
        let b_s = b_spin.clone();
        let a_s = a_spin.clone();
        let ref_all = refresh_all.clone();
        Rc::new(move || {
            if syncing.get() {
                return;
            }
            let c = Rgba::new(
                r_s.value().round() as u8,
                g_s.value().round() as u8,
                b_s.value().round() as u8,
                a_s.value().round() as u8,
            );
            *state.borrow_mut() = Hsva::from_rgba(c);
            ref_all(true);
        })
    };
    for sp in [&r_spin, &g_spin, &b_spin, &a_spin] {
        let cb = on_rgba_changed.clone();
        sp.connect_value_changed(move |_| cb());
    }

    let on_hsv_changed = {
        let state = state.clone();
        let syncing = syncing.clone();
        let h_s = h_spin.clone();
        let s_s = s_spin.clone();
        let v_s = v_spin.clone();
        let ref_all = refresh_all.clone();
        Rc::new(move || {
            if syncing.get() {
                return;
            }
            {
                let mut st = state.borrow_mut();
                st.h = h_s.value().clamp(0.0, 359.0);
                st.s = (s_s.value() / 100.0).clamp(0.0, 1.0);
                st.v = (v_s.value() / 100.0).clamp(0.0, 1.0);
            }
            ref_all(true);
        })
    };
    for sp in [&h_spin, &s_spin, &v_spin] {
        let cb = on_hsv_changed.clone();
        sp.connect_value_changed(move |_| cb());
    }

    {
        let state = state.clone();
        let syncing = syncing.clone();
        let ref_all = refresh_all.clone();
        hex_entry.connect_changed(move |entry| {
            if syncing.get() {
                return;
            }
            if let Some(c) = parse_hex_color(entry.text().as_str()) {
                *state.borrow_mut() = Hsva::from_rgba(c);
                ref_all(false);
            }
        });
    }

    // Buttons & Escape key
    {
        let d = dlg.clone();
        cancel_btn.connect_clicked(move |_| d.close());
    }
    {
        let d = dlg.clone();
        let st = state.clone();
        ok_btn.connect_clicked(move |_| {
            let picked = st.borrow().to_rgba();
            d.close();
            on_pick(picked);
        });
    }
    {
        let key = gtk::EventControllerKey::new();
        let d = dlg.clone();
        key.connect_key_pressed(move |_, k, _, _| {
            if k == gtk::gdk::Key::Escape {
                d.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dlg.add_controller(key);
    }

    refresh_all(true);
    dlg.present();
}

fn draw_checker(cr: &cairo::Context, w: f64, h: f64) {
    let cell = 6.0;
    let cols = (w / cell).ceil() as i32;
    let rows = (h / cell).ceil() as i32;
    for r in 0..rows {
        for c in 0..cols {
            if (r + c) % 2 == 0 {
                cr.set_source_rgb(0.92, 0.92, 0.92);
            } else {
                cr.set_source_rgb(0.72, 0.72, 0.72);
            }
            cr.rectangle(c as f64 * cell, r as f64 * cell, cell, cell);
            let _ = cr.fill();
        }
    }
}

fn draw_color_tile(cr: &cairo::Context, w: f64, h: f64, c: Rgba) {
    draw_checker(cr, w, h);
    cr.set_source_rgba(
        c.r as f64 / 255.0,
        c.g as f64 / 255.0,
        c.b as f64 / 255.0,
        c.a as f64 / 255.0,
    );
    cr.rectangle(0.0, 0.0, w, h);
    let _ = cr.fill();
    cr.set_source_rgba(0.5, 0.5, 0.5, 0.45);
    cr.set_line_width(1.0);
    cr.rectangle(0.5, 0.5, w - 1.0, h - 1.0);
    let _ = cr.stroke();
}

fn parse_hex_color(raw: &str) -> Option<Rgba> {
    let s = raw.trim().trim_start_matches('#');
    match s.len() {
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            Some(Rgba::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            let a = u8::from_str_radix(&s[6..8], 16).ok()?;
            Some(Rgba::new(r, g, b, a))
        }
        _ => None,
    }
}
