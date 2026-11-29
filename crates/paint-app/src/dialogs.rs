//! Standard modal dialogs for Linux Paint:
//! Resize & Skew (`Ctrl+W`), Image Properties (`Ctrl+E`), Keyboard Shortcuts, About, and Alerts.

use std::cell::Cell;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use paint_core::i18n::tr;

use crate::icons::glyph_texture;
use crate::theme::is_dark_theme;
use crate::window::VERSION;

/// Simple modal alert dialog with OK button.
pub fn show_alert(parent: &gtk::ApplicationWindow, title: &str, text: &str) {
    let dlg = gtk::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .default_width(380)
        .resizable(false)
        .build();
    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 12);
    vbox.set_margin_top(18);
    vbox.set_margin_bottom(18);
    vbox.set_margin_start(18);
    vbox.set_margin_end(18);
    let msg = gtk::Label::new(Some(text));
    msg.set_wrap(true);
    let ok = gtk::Button::with_label("OK");
    ok.set_halign(gtk::Align::End);
    ok.add_css_class("suggested-action");
    let d = dlg.clone();
    ok.connect_clicked(move |_| d.close());
    vbox.append(&msg);
    vbox.append(&ok);
    dlg.set_child(Some(&vbox));
    dlg.present();
}

/// Modern Windows 11 MS Paint 2026 Resize & Skew dialog (% or px, central aspect-ratio link button, H/V skew in degrees).
pub fn open_resize_and_skew_dialog<F: Fn(u32, u32, f32, f32) + 'static>(
    parent: &gtk::ApplicationWindow,
    cur_w: u32,
    cur_h: u32,
    on_apply: F,
) {
    let dlg = gtk::Window::builder()
        .title(tr("Resize and skew"))
        .transient_for(parent)
        .modal(true)
        .default_width(360)
        .resizable(false)
        .build();

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 12);
    vbox.set_margin_top(18);
    vbox.set_margin_bottom(16);
    vbox.set_margin_start(20);
    vbox.set_margin_end(20);

    let resize_hdr = gtk::Label::new(Some(&tr("Resize")));
    resize_hdr.set_xalign(0.0);
    resize_hdr.add_css_class("heading");
    vbox.append(&resize_hdr);

    let mode_row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let pct_radio = gtk::CheckButton::with_label(&tr("Percentage"));
    let px_radio = gtk::CheckButton::with_label(&tr("Pixels"));
    px_radio.set_group(Some(&pct_radio));
    pct_radio.set_active(true);
    mode_row.append(&pct_radio);
    mode_row.append(&px_radio);
    vbox.append(&mode_row);

    // Side-by-side Horizontal [Link] Vertical (exact match to MS Paint 2026 `v2/f_055.png`!)
    let dim_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let h_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    h_col.set_hexpand(true);
    let h_lbl = gtk::Label::new(Some(&tr("Horizontal:")));
    h_lbl.set_xalign(0.0);
    let h_spin = gtk::SpinButton::with_range(1.0, 500.0, 1.0);
    h_spin.set_value(100.0);
    h_col.append(&h_lbl);
    h_col.append(&h_spin);

    let aspect = gtk::ToggleButton::new();
    aspect.add_css_class("resize-link-btn");
    aspect.add_css_class("suggested-action");
    aspect.set_active(true);
    aspect.set_valign(gtk::Align::End);
    aspect.set_tooltip_text(Some(&tr("Maintain aspect ratio")));
    let dark_mode = is_dark_theme(parent);
    let link_ico = gtk::Image::from_paintable(Some(&glyph_texture("link_chain", 15, "#ffffff")));
    link_ico.set_pixel_size(15);
    aspect.set_child(Some(&link_ico));
    {
        let ico = link_ico.clone();
        aspect.connect_toggled(move |b| {
            if b.is_active() {
                b.add_css_class("suggested-action");
                b.set_tooltip_text(Some(&tr("Unlock aspect ratio")));
                ico.set_paintable(Some(&glyph_texture("link_chain", 15, "#ffffff")));
            } else {
                b.remove_css_class("suggested-action");
                b.set_tooltip_text(Some(&tr("Lock aspect ratio")));
                let c = if dark_mode { "#e6e6e6" } else { "#242424" };
                ico.set_paintable(Some(&glyph_texture("link_chain", 15, c)));
            }
        });
    }

    let v_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    v_col.set_hexpand(true);
    let v_lbl = gtk::Label::new(Some(&tr("Vertical:")));
    v_lbl.set_xalign(0.0);
    let v_spin = gtk::SpinButton::with_range(1.0, 500.0, 1.0);
    v_spin.set_value(100.0);
    v_col.append(&v_lbl);
    v_col.append(&v_spin);

    dim_row.append(&h_col);
    dim_row.append(&aspect);
    dim_row.append(&v_col);
    vbox.append(&dim_row);

    let skew_heading = gtk::Label::new(Some(&tr("Skew (degrees)")));
    skew_heading.set_xalign(0.0);
    skew_heading.add_css_class("heading");
    skew_heading.set_margin_top(4);
    vbox.append(&skew_heading);

    let skew_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let sh_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    sh_col.set_hexpand(true);
    let sh_lbl = gtk::Label::new(Some(&tr("Horizontal:")));
    sh_lbl.set_xalign(0.0);
    let sh_spin = gtk::SpinButton::with_range(-89.0, 89.0, 1.0);
    sh_spin.set_value(0.0);
    sh_col.append(&sh_lbl);
    sh_col.append(&sh_spin);

    let sv_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    sv_col.set_hexpand(true);
    let sv_lbl = gtk::Label::new(Some(&tr("Vertical:")));
    sv_lbl.set_xalign(0.0);
    let sv_spin = gtk::SpinButton::with_range(-89.0, 89.0, 1.0);
    sv_spin.set_value(0.0);
    sv_col.append(&sv_lbl);
    sv_col.append(&sv_spin);

    skew_row.append(&sh_col);
    skew_row.append(&sv_col);
    vbox.append(&skew_row);

    let ratio = cur_w as f64 / cur_h.max(1) as f64;
    let syncing = Rc::new(Cell::new(false));

    {
        let hs = h_spin.clone();
        let vs = v_spin.clone();
        let sy = syncing.clone();
        pct_radio.connect_toggled(move |b| {
            sy.set(true);
            if b.is_active() {
                let cur_px_w = hs.value();
                let cur_px_h = vs.value();
                hs.set_range(1.0, 500.0);
                vs.set_range(1.0, 500.0);
                hs.set_value((cur_px_w * 100.0 / cur_w.max(1) as f64).round().clamp(1.0, 500.0));
                vs.set_value((cur_px_h * 100.0 / cur_h.max(1) as f64).round().clamp(1.0, 500.0));
            } else {
                let cur_pct_w = hs.value();
                let cur_pct_h = vs.value();
                hs.set_range(1.0, 16000.0);
                vs.set_range(1.0, 16000.0);
                hs.set_value((cur_w as f64 * cur_pct_w / 100.0).round().clamp(1.0, 16000.0));
                vs.set_value((cur_h as f64 * cur_pct_h / 100.0).round().clamp(1.0, 16000.0));
            }
            sy.set(false);
        });
    }
    {
        let vs = v_spin.clone();
        let asp = aspect.clone();
        let pct = pct_radio.clone();
        let sy = syncing.clone();
        h_spin.connect_value_changed(move |hs| {
            if !sy.get() && asp.is_active() {
                sy.set(true);
                if pct.is_active() {
                    vs.set_value(hs.value());
                } else {
                    vs.set_value((hs.value() / ratio).round().max(1.0));
                }
                sy.set(false);
            }
        });
    }
    {
        let hs = h_spin.clone();
        let asp = aspect.clone();
        let pct = pct_radio.clone();
        let sy = syncing.clone();
        v_spin.connect_value_changed(move |vs| {
            if !sy.get() && asp.is_active() {
                sy.set(true);
                if pct.is_active() {
                    hs.set_value(vs.value());
                } else {
                    hs.set_value((vs.value() * ratio).round().max(1.0));
                }
                sy.set(false);
            }
        });
    }

    let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    btn_row.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(&tr("Cancel"));
    let ok = gtk::Button::with_label(&tr("Apply"));
    ok.add_css_class("suggested-action");
    btn_row.append(&cancel);
    btn_row.append(&ok);
    vbox.append(&btn_row);
    dlg.set_child(Some(&vbox));

    let d1 = dlg.clone();
    cancel.connect_clicked(move |_| d1.close());
    let d2 = dlg.clone();
    ok.connect_clicked(move |_| {
        let (nw, nh) = if pct_radio.is_active() {
            (
                (cur_w as f64 * h_spin.value() / 100.0).round().max(1.0) as u32,
                (cur_h as f64 * v_spin.value() / 100.0).round().max(1.0) as u32,
            )
        } else {
            (
                h_spin.value().round().max(1.0) as u32,
                v_spin.value().round().max(1.0) as u32,
            )
        };
        let sk_h = sh_spin.value() as f32;
        let sk_v = sv_spin.value() as f32;
        d2.close();
        on_apply(nw, nh, sk_h, sk_v);
    });
    dlg.present();
}

/// MS Paint-style Image Properties dialog (`Ctrl+E`) with file info, px/cm/in units, and canvas resize.
pub fn open_properties_dialog<F: Fn(u32, u32) + 'static>(
    parent: &gtk::ApplicationWindow,
    cur_w: u32,
    cur_h: u32,
    has_alpha: bool,
    file_size_text: String,
    on_apply: F,
) {
    let dlg = gtk::Window::builder()
        .title(tr("Image properties"))
        .transient_for(parent)
        .modal(true)
        .default_width(400)
        .resizable(false)
        .build();

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 12);
    vbox.set_margin_top(16);
    vbox.set_margin_bottom(16);
    vbox.set_margin_start(18);
    vbox.set_margin_end(18);

    let info_grid = gtk::Grid::new();
    info_grid.add_css_class("about-card");
    info_grid.set_row_spacing(6);
    info_grid.set_column_spacing(14);
    let rows = [
        (tr("File size"), file_size_text),
        (tr("Resolution"), "96 DPI".to_string()),
        (tr("Transparency"), tr(if has_alpha { "Yes" } else { "No" })),
    ];
    for (idx, (k, v)) in rows.into_iter().enumerate() {
        let kl = gtk::Label::new(Some(&format!("{k}:")));
        kl.set_xalign(0.0);
        kl.add_css_class("dim-label");
        let vl = gtk::Label::new(Some(&v));
        vl.set_xalign(0.0);
        info_grid.attach(&kl, 0, idx as i32, 1, 1);
        info_grid.attach(&vl, 1, idx as i32, 1, 1);
    }
    vbox.append(&info_grid);

    let unit_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    unit_row.append(&gtk::Label::new(Some(&format!("{}:", tr("Units")))));
    let u_px = gtk::CheckButton::with_label(&tr("Pixels"));
    let u_cm = gtk::CheckButton::with_label(&tr("Centimeters"));
    let u_in = gtk::CheckButton::with_label(&tr("Inches"));
    u_cm.set_group(Some(&u_px));
    u_in.set_group(Some(&u_px));
    u_px.set_active(true);
    unit_row.append(&u_px);
    unit_row.append(&u_cm);
    unit_row.append(&u_in);
    vbox.append(&unit_row);

    let dim_grid = gtk::Grid::new();
    dim_grid.set_row_spacing(8);
    dim_grid.set_column_spacing(12);
    let w_spin = gtk::SpinButton::with_range(1.0, 16000.0, 1.0);
    w_spin.set_value(cur_w as f64);
    w_spin.set_hexpand(true);
    let h_spin = gtk::SpinButton::with_range(1.0, 16000.0, 1.0);
    h_spin.set_value(cur_h as f64);
    h_spin.set_hexpand(true);
    let wl = gtk::Label::new(Some(&tr("Horizontal:")));
    wl.set_xalign(0.0);
    let hl = gtk::Label::new(Some(&tr("Vertical:")));
    hl.set_xalign(0.0);
    dim_grid.attach(&wl, 0, 0, 1, 1);
    dim_grid.attach(&w_spin, 1, 0, 1, 1);
    dim_grid.attach(&hl, 0, 1, 1, 1);
    dim_grid.attach(&h_spin, 1, 1, 1, 1);
    vbox.append(&dim_grid);

    let unit_px_per = Rc::new(Cell::new(1.0f64));
    let switch_unit = {
        let ws = w_spin.clone();
        let hs = h_spin.clone();
        let up = unit_px_per.clone();
        Rc::new(move |new_factor: f64, digits: u32| {
            let old_factor = up.get();
            let cur_px_w = ws.value() * old_factor;
            let cur_px_h = hs.value() * old_factor;
            up.set(new_factor);
            ws.set_digits(digits);
            hs.set_digits(digits);
            let max_v = 16000.0 / new_factor;
            let min_v = (1.0 / new_factor).max(0.01);
            ws.set_range(min_v, max_v);
            hs.set_range(min_v, max_v);
            ws.set_value((cur_px_w / new_factor).clamp(min_v, max_v));
            hs.set_value((cur_px_h / new_factor).clamp(min_v, max_v));
        })
    };
    for (btn, factor, digits) in [(&u_px, 1.0, 0u32), (&u_cm, 96.0 / 2.54, 2), (&u_in, 96.0, 2)] {
        let sw = switch_unit.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                sw(factor, digits);
            }
        });
    }

    let btn_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let default_btn = gtk::Button::with_label(&tr("Default"));
    {
        let ws = w_spin.clone();
        let hs = h_spin.clone();
        let up = unit_px_per.clone();
        default_btn.connect_clicked(move |_| {
            let f = up.get();
            ws.set_value(800.0 / f);
            hs.set_value(500.0 / f);
        });
    }
    let sp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    sp.set_hexpand(true);
    let cancel = gtk::Button::with_label(&tr("Cancel"));
    let ok = gtk::Button::with_label(&tr("Apply"));
    ok.add_css_class("suggested-action");
    btn_row.append(&default_btn);
    btn_row.append(&sp);
    btn_row.append(&cancel);
    btn_row.append(&ok);
    vbox.append(&btn_row);
    dlg.set_child(Some(&vbox));

    let d1 = dlg.clone();
    cancel.connect_clicked(move |_| d1.close());
    let d2 = dlg.clone();
    ok.connect_clicked(move |_| {
        let f = unit_px_per.get();
        let nw = (w_spin.value() * f).round().max(1.0) as u32;
        let nh = (h_spin.value() * f).round().max(1.0) as u32;
        d2.close();
        on_apply(nw, nh);
    });
    dlg.present();
}

/// Keyboard shortcuts reference dialog.
pub fn show_shortcuts_dialog(parent: &gtk::ApplicationWindow) {
    let text = [
        "Ctrl+N / Ctrl+Shift+N   — Novo / Novo (transparente)",
        "Ctrl+O / Ctrl+S / Ctrl+Shift+S — Abrir / Salvar / Salvar como (.png, .ora, …)",
        "Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z — Desfazer / Refazer",
        "Ctrl+X / Ctrl+C / Ctrl+V — Recortar / Copiar / Colar",
        "Ctrl+A / Ctrl+D / Delete — Selecionar tudo / Desselecionar / Excluir",
        "Ctrl+Shift+L — Mostrar / ocultar painel de Camadas",
        "Ctrl+K / Ctrl+W / Ctrl+E — Cortar / Redimensionar e inclinar / Propriedades",
        "Ctrl+] / Ctrl+[ / Ctrl+Alt+R — Girar 90° / -90° / 180°",
        "Ctrl+Shift+H / Ctrl+Shift+V / Ctrl+Shift+I — Espelhar H / V / Inverter cores",
        "Ctrl++ / Ctrl+- / Ctrl+0 / Ctrl+1 — Zoom + / - / 100% / Ajustar",
        "[ / ] — Diminuir / Aumentar espessura (1–200 px)",
        "S / B / P / F / E / I / Z / T — Ferramentas (quando a tela tem foco)",
        "Setas / Shift+Setas — Mover seleção ou forma 1 px / 10 px",
        "Enter / Esc — Confirmar / Cancelar forma editável ou texto (Ctrl+Enter)",
    ]
    .join("\n");
    show_alert(parent, &tr("Keyboard shortcuts"), &text);
}

/// Visual About dialog with embedded application icon, version pill, and project links.
pub fn show_about_dialog(parent: &gtk::ApplicationWindow) {
    let dlg = gtk::Window::builder()
        .title(tr("About Linux Paint"))
        .transient_for(parent)
        .modal(true)
        .default_width(480)
        .resizable(false)
        .build();

    let header = gtk::HeaderBar::new();
    header.set_show_title_buttons(true);
    header.set_title_widget(Some(&gtk::Label::new(Some(&tr("About Linux Paint")))));
    dlg.set_titlebar(Some(&header));

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 16);
    vbox.set_margin_top(22);
    vbox.set_margin_bottom(20);
    vbox.set_margin_start(24);
    vbox.set_margin_end(24);

    let hero = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    hero.set_valign(gtk::Align::Center);

    let icon_bytes = glib::Bytes::from_static(include_bytes!("../../../assets/linux-paint.png"));
    if let Ok(tex) = gdk::Texture::from_bytes(&icon_bytes) {
        let icon = gtk::Image::from_paintable(Some(&tex));
        icon.set_pixel_size(72);
        hero.append(&icon);
    }

    let title_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    title_col.set_valign(gtk::Align::Center);

    let name_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    name_row.set_valign(gtk::Align::Center);
    let name_lbl = gtk::Label::new(Some("Linux Paint"));
    name_lbl.add_css_class("about-title");
    name_lbl.set_xalign(0.0);
    let ver_badge = gtk::Label::new(Some(&format!("v{VERSION}")));
    ver_badge.add_css_class("about-badge");
    ver_badge.set_valign(gtk::Align::Center);
    name_row.append(&name_lbl);
    name_row.append(&ver_badge);

    let sub_lbl = gtk::Label::new(Some(&tr(
        "Native Linux image editor built in Rust and GTK4, adapting automatically to your desktop environment.",
    )));
    sub_lbl.set_xalign(0.0);
    sub_lbl.set_wrap(true);
    sub_lbl.add_css_class("dim-label");

    title_col.append(&name_row);
    title_col.append(&sub_lbl);
    hero.append(&title_col);
    vbox.append(&hero);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("about-card");
    let desc = gtk::Label::new(Some(&tr(
        "Fast, lightweight and 100% local — native Wayland/X11, adaptive desktop themes, multi-layer OpenRaster (.ora), 10 artistic brushes, and local ONNX AI (BiRefNet, MobileSAM, LaMa).",
    )));
    desc.set_xalign(0.0);
    desc.set_wrap(true);
    let attr = gtk::Label::new(Some(&tr(
        "Inspired by ClassicPaint • MIT License • Independent of Microsoft",
    )));
    attr.set_xalign(0.0);
    attr.set_wrap(true);
    attr.add_css_class("dim-label");
    card.append(&desc);
    card.append(&attr);
    vbox.append(&card);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let gh_link = gtk::LinkButton::with_label(
        "https://github.com/DjaboDev/Linux-Paint",
        &tr("Open on GitHub"),
    );
    let sp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    sp.set_hexpand(true);
    let close_btn = gtk::Button::with_label(&tr("Close"));
    close_btn.add_css_class("suggested-action");
    let d = dlg.clone();
    close_btn.connect_clicked(move |_| d.close());
    footer.append(&gh_link);
    footer.append(&sp);
    footer.append(&close_btn);
    vbox.append(&footer);

    let key = gtk::EventControllerKey::new();
    let d_esc = dlg.clone();
    key.connect_key_pressed(move |_, k, _, _| {
        if k == gdk::Key::Escape {
            d_esc.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    dlg.add_controller(key);

    dlg.set_child(Some(&vbox));
    dlg.present();
}
