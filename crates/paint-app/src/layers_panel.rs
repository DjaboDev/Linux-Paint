use std::cell::Cell;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use paint_core::i18n::tr;
use paint_core::{BlendMode, Document, ImageBuffer, Rgba};

use crate::icons::glyph_texture;
use crate::theme::is_dark_theme;

/// Callbacks emitted by the collapsible Layers side panel to the main window.
pub struct LayersPanelCallbacks {
    pub on_select: Rc<dyn Fn(usize)>,
    pub on_add: Rc<dyn Fn()>,
    pub on_duplicate: Rc<dyn Fn(usize)>,
    pub on_remove: Rc<dyn Fn(usize)>,
    pub on_move_up: Rc<dyn Fn(usize)>,
    pub on_move_down: Rc<dyn Fn(usize)>,
    pub on_merge_down: Rc<dyn Fn(usize)>,
    pub on_flatten: Rc<dyn Fn()>,
    pub on_toggle_visible: Rc<dyn Fn(usize, bool)>,
    pub on_opacity: Rc<dyn Fn(usize, u8)>,
    pub on_blend_mode: Rc<dyn Fn(usize, BlendMode)>,
    pub on_rename: Rc<dyn Fn(usize, String)>,
    pub on_close: Rc<dyn Fn()>,
}

/// Collapsible right-hand Layers panel inspired by Windows 11 MS Paint,
/// enhanced with per-layer opacity and blend modes.
pub struct LayersPanel {
    pub revealer: gtk::Revealer,
    list_box: gtk::Box,
    blend_dd: gtk::DropDown,
    opacity_scale: gtk::Scale,
    opacity_lbl: gtk::Label,
    up_btn: gtk::Button,
    down_btn: gtk::Button,
    dup_btn: gtk::Button,
    merge_btn: gtk::Button,
    flatten_btn: gtk::Button,
    del_btn: gtk::Button,
    cb: Rc<LayersPanelCallbacks>,
    active_idx: Rc<Cell<usize>>,
    updating_ui: Rc<Cell<bool>>,
}

impl LayersPanel {
    pub fn new(callbacks: LayersPanelCallbacks) -> Self {
        let cb = Rc::new(callbacks);
        let active_idx = Rc::new(Cell::new(0usize));
        let updating_ui = Rc::new(Cell::new(false));

        let revealer = gtk::Revealer::new();
        revealer.set_transition_type(gtk::RevealerTransitionType::SlideLeft);
        revealer.set_transition_duration(160);
        revealer.set_reveal_child(false);
        // Prevent child hexpand from propagating to the horizontal split box, and take 0px when closed!
        revealer.set_hexpand(false);
        revealer.set_hexpand_set(true);
        revealer.set_visible(false);

        let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
        panel.add_css_class("layers-panel");
        panel.set_size_request(248, -1);
        panel.set_hexpand(false);
        panel.set_hexpand_set(true);
        panel.set_vexpand(true);

        // Header bar
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        header.set_margin_top(8);
        header.set_margin_start(10);
        header.set_margin_end(8);
        let title = gtk::Label::new(Some(&tr("Layers")));
        title.add_css_class("heading");
        title.set_xalign(0.0);
        title.set_hexpand(true);

        let add_btn = gtk::Button::from_icon_name("list-add-symbolic");
        add_btn.add_css_class("flat");
        add_btn.set_tooltip_text(Some(&tr("New layer")));
        add_btn.set_focus_on_click(false);
        {
            let cb_c = cb.clone();
            add_btn.connect_clicked(move |_| (cb_c.on_add)());
        }

        let close_btn = gtk::Button::from_icon_name("window-close-symbolic");
        close_btn.add_css_class("flat");
        close_btn.set_tooltip_text(Some(&tr("Close")));
        close_btn.set_focus_on_click(false);
        {
            let cb_c = cb.clone();
            close_btn.connect_clicked(move |_| (cb_c.on_close)());
        }

        header.append(&title);
        header.append(&add_btn);
        header.append(&close_btn);
        panel.append(&header);

        // Active layer properties (Blend mode + Opacity)
        let props_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        props_box.set_margin_start(10);
        props_box.set_margin_end(10);

        let mode_labels: Vec<String> = BlendMode::ALL
            .iter()
            .map(|m| tr(m.label_key()))
            .collect();
        let mode_strs: Vec<&str> = mode_labels.iter().map(|s| s.as_str()).collect();
        let blend_dd = gtk::DropDown::from_strings(&mode_strs);
        blend_dd.set_tooltip_text(Some(&tr("Blend mode")));
        {
            let cb_c = cb.clone();
            let idx_c = active_idx.clone();
            let upd = updating_ui.clone();
            blend_dd.connect_selected_notify(move |dd| {
                if !upd.get() {
                    let mode = BlendMode::ALL
                        .get(dd.selected() as usize)
                        .copied()
                        .unwrap_or(BlendMode::Normal);
                    (cb_c.on_blend_mode)(idx_c.get(), mode);
                }
            });
        }

        let opac_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let opac_title = gtk::Label::new(Some(&tr("Opacity")));
        opac_title.add_css_class("dim-label");
        let opacity_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        opacity_scale.set_value(100.0);
        opacity_scale.set_hexpand(true);
        let opacity_lbl = gtk::Label::new(Some("100%"));
        opacity_lbl.set_width_chars(4);
        {
            let cb_c = cb.clone();
            let idx_c = active_idx.clone();
            let upd = updating_ui.clone();
            let lbl = opacity_lbl.clone();
            opacity_scale.connect_value_changed(move |sc| {
                let v = sc.value().round().clamp(0.0, 100.0) as u8;
                lbl.set_text(&format!("{v}%"));
                if !upd.get() {
                    (cb_c.on_opacity)(idx_c.get(), v);
                }
            });
        }
        opac_row.append(&opac_title);
        opac_row.append(&opacity_scale);
        opac_row.append(&opacity_lbl);

        props_box.append(&blend_dd);
        props_box.append(&opac_row);
        panel.append(&props_box);
        panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // Scrollable layer list (top-to-bottom display order)
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        list_box.set_margin_top(4);
        list_box.set_margin_bottom(6);
        list_box.set_margin_start(8);
        list_box.set_margin_end(8);

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_child(Some(&list_box));
        panel.append(&scroll);

        // Bottom actions toolbar
        panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        footer.set_halign(gtk::Align::Center);
        footer.set_margin_top(4);
        footer.set_margin_bottom(8);
        footer.set_margin_start(6);
        footer.set_margin_end(6);

        let make_foot_btn = |icon_name: &str, tip: &str| {
            let b = gtk::Button::from_icon_name(icon_name);
            b.add_css_class("flat");
            b.set_tooltip_text(Some(&tr(tip)));
            b.set_focus_on_click(false);
            b
        };

        let up_btn = make_foot_btn("go-up-symbolic", "Move up");
        let down_btn = make_foot_btn("go-down-symbolic", "Move down");
        let dup_btn = make_foot_btn("edit-copy-symbolic", "Duplicate layer");
        let merge_btn = make_foot_btn("view-more-horizontal-symbolic", "Merge down");
        let flatten_btn = make_foot_btn("object-select-symbolic", "Flatten layers");
        let del_btn = make_foot_btn("user-trash-symbolic", "Delete layer");

        // Use clearer symbolic icons where universally available in GTK4 icon themes
        merge_btn.set_icon_name("go-bottom-symbolic");
        flatten_btn.set_icon_name("view-paged-symbolic");

        {
            let cb_c = cb.clone();
            let idx_c = active_idx.clone();
            up_btn.connect_clicked(move |_| (cb_c.on_move_up)(idx_c.get()));
        }
        {
            let cb_c = cb.clone();
            let idx_c = active_idx.clone();
            down_btn.connect_clicked(move |_| (cb_c.on_move_down)(idx_c.get()));
        }
        {
            let cb_c = cb.clone();
            let idx_c = active_idx.clone();
            dup_btn.connect_clicked(move |_| (cb_c.on_duplicate)(idx_c.get()));
        }
        {
            let cb_c = cb.clone();
            let idx_c = active_idx.clone();
            merge_btn.connect_clicked(move |_| (cb_c.on_merge_down)(idx_c.get()));
        }
        {
            let cb_c = cb.clone();
            flatten_btn.connect_clicked(move |_| (cb_c.on_flatten)());
        }
        {
            let cb_c = cb.clone();
            let idx_c = active_idx.clone();
            del_btn.connect_clicked(move |_| (cb_c.on_remove)(idx_c.get()));
        }

        for b in [
            &up_btn,
            &down_btn,
            &dup_btn,
            &merge_btn,
            &flatten_btn,
            &del_btn,
        ] {
            footer.append(b);
        }
        panel.append(&footer);

        revealer.set_child(Some(&panel));

        Self {
            revealer,
            list_box,
            blend_dd,
            opacity_scale,
            opacity_lbl,
            up_btn,
            down_btn,
            dup_btn,
            merge_btn,
            flatten_btn,
            del_btn,
            cb,
            active_idx,
            updating_ui,
        }
    }

    pub fn set_visible_panel(&self, open: bool) {
        if open {
            self.revealer.set_visible(true);
            self.revealer.set_reveal_child(true);
        } else {
            self.revealer.set_reveal_child(false);
            self.revealer.set_visible(false);
        }
    }

    pub fn is_open(&self) -> bool {
        self.revealer.is_visible() && self.revealer.reveals_child()
    }

    /// Rebuilds the layer stack thumbnails and syncs active-layer controls.
    pub fn sync(&self, doc: &Document) {
        self.updating_ui.set(true);
        let active = doc.active_layer.min(doc.layers.len().saturating_sub(1));
        self.active_idx.set(active);

        if let Some(layer) = doc.layers.get(active) {
            let mode_pos = BlendMode::ALL
                .iter()
                .position(|&m| m == layer.blend_mode)
                .unwrap_or(0);
            self.blend_dd.set_selected(mode_pos as u32);
            self.opacity_scale.set_value(layer.opacity as f64);
            self.opacity_lbl.set_text(&format!("{}%", layer.opacity));
        }

        let count = doc.layers.len();
        self.up_btn.set_sensitive(active + 1 < count);
        self.down_btn.set_sensitive(active > 0);
        self.merge_btn.set_sensitive(active > 0);
        self.flatten_btn.set_sensitive(count > 1);
        self.del_btn.set_sensitive(count > 1);
        self.dup_btn.set_sensitive(count > 0);

        // Only rebuild thumbnails when the panel is open (keeps single-layer drawing zero-cost!)
        if !self.is_open() {
            self.updating_ui.set(false);
            return;
        }

        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        let dark = is_dark_theme(&self.revealer);
        let icon_color = if dark { "#eeeeec" } else { "#2e3436" };

        // Render top-to-bottom (highest z-order at the top of the panel)
        for (idx, layer) in doc.layers.iter().enumerate().rev() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            row.add_css_class("layer-row");
            if idx == active {
                row.add_css_class("layer-row-active");
            }

            // Select button containing thumbnail + name + metadata
            let select_btn = gtk::Button::new();
            select_btn.add_css_class("flat");
            select_btn.set_hexpand(true);
            select_btn.set_focus_on_click(false);
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);

            let thumb_tex = layer_thumbnail_texture(&layer.image, 44, 32);
            let thumb_img = gtk::Image::from_paintable(Some(&thumb_tex));
            thumb_img.set_pixel_size(44);
            thumb_img.add_css_class("layer-thumb");

            let text_col = gtk::Box::new(gtk::Orientation::Vertical, 1);
            text_col.set_valign(gtk::Align::Center);
            text_col.set_hexpand(true);
            let name_lbl = gtk::Label::new(Some(&layer.name));
            name_lbl.set_xalign(0.0);
            name_lbl.set_ellipsize(pango::EllipsizeMode::End);
            let meta_text = if layer.blend_mode == BlendMode::Normal {
                format!("{}%", layer.opacity)
            } else {
                format!("{} • {}%", tr(layer.blend_mode.label_key()), layer.opacity)
            };
            let meta_lbl = gtk::Label::new(Some(&meta_text));
            meta_lbl.set_xalign(0.0);
            meta_lbl.add_css_class("dim-label");
            meta_lbl.add_css_class("caption");
            text_col.append(&name_lbl);
            text_col.append(&meta_lbl);

            inner.append(&thumb_img);
            inner.append(&text_col);
            select_btn.set_child(Some(&inner));
            {
                let cb_c = self.cb.clone();
                select_btn.connect_clicked(move |_| (cb_c.on_select)(idx));
            }

            // Inline rename button via lightweight popover
            let rename_btn = gtk::MenuButton::new();
            rename_btn.set_has_frame(false);
            rename_btn.set_icon_name("document-edit-symbolic");
            rename_btn.set_tooltip_text(Some(&tr("Rename layer")));
            rename_btn.set_valign(gtk::Align::Center);
            rename_btn.set_focus_on_click(false);
            let ren_pop = gtk::Popover::new();
            let ren_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            ren_box.set_margin_top(6);
            ren_box.set_margin_bottom(6);
            ren_box.set_margin_start(6);
            ren_box.set_margin_end(6);
            let ren_entry = gtk::Entry::new();
            ren_entry.set_text(&layer.name);
            let ren_ok = gtk::Button::with_label("OK");
            ren_ok.add_css_class("suggested-action");
            {
                let cb_c = self.cb.clone();
                let ent = ren_entry.clone();
                let pop = ren_pop.clone();
                ren_ok.connect_clicked(move |_| {
                    (cb_c.on_rename)(idx, ent.text().to_string());
                    pop.popdown();
                });
            }
            {
                let cb_c = self.cb.clone();
                let pop = ren_pop.clone();
                ren_entry.connect_activate(move |ent| {
                    (cb_c.on_rename)(idx, ent.text().to_string());
                    pop.popdown();
                });
            }
            ren_box.append(&ren_entry);
            ren_box.append(&ren_ok);
            ren_pop.set_child(Some(&ren_box));
            rename_btn.set_popover(Some(&ren_pop));

            // Visibility eye toggle
            let vis_btn = gtk::Button::new();
            vis_btn.add_css_class("flat");
            vis_btn.set_valign(gtk::Align::Center);
            vis_btn.set_focus_on_click(false);
            vis_btn.set_tooltip_text(Some(&tr("Layer visibility")));
            let eye_key = if layer.visible { "eye" } else { "eye_off" };
            let eye_img = gtk::Image::from_paintable(Some(&glyph_texture(eye_key, 16, icon_color)));
            eye_img.set_pixel_size(16);
            if !layer.visible {
                eye_img.set_opacity(0.45);
            }
            vis_btn.set_child(Some(&eye_img));
            {
                let cb_c = self.cb.clone();
                let next_vis = !layer.visible;
                vis_btn.connect_clicked(move |_| (cb_c.on_toggle_visible)(idx, next_vis));
            }

            row.append(&select_btn);
            row.append(&rename_btn);
            row.append(&vis_btn);
            self.list_box.append(&row);
        }

        self.updating_ui.set(false);
    }
}

/// Renders a crisp checkerboard-backed thumbnail of a layer into a `gdk::MemoryTexture`.
fn layer_thumbnail_texture(img: &ImageBuffer, tw: u32, th: u32) -> gdk::MemoryTexture {
    let w = tw.max(1) as usize;
    let h = th.max(1) as usize;
    let iw = img.width().max(1) as f32;
    let ih = img.height().max(1) as f32;
    let scale = (w as f32 / iw).min(h as f32 / ih);
    let draw_w = (iw * scale).round().max(1.0) as usize;
    let draw_h = (ih * scale).round().max(1.0) as usize;
    let ox = (w.saturating_sub(draw_w)) / 2;
    let oy = (h.saturating_sub(draw_h)) / 2;

    let mut data = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let bg = if ((x / 4) + (y / 4)) % 2 == 0 {
                Rgba::rgb(0xdd, 0xdd, 0xdd)
            } else {
                Rgba::rgb(0xaa, 0xaa, 0xaa)
            };
            let pixel = if x >= ox && x < ox + draw_w && y >= oy && y < oy + draw_h {
                let sx = (((x - ox) as f32 + 0.5) * iw / draw_w as f32)
                    .floor()
                    .clamp(0.0, iw - 1.0) as u32;
                let sy = (((y - oy) as f32 + 0.5) * ih / draw_h as f32)
                    .floor()
                    .clamp(0.0, ih - 1.0) as u32;
                Rgba::blend_over(bg, img.get_pixel(sx, sy))
            } else {
                Rgba::new(0, 0, 0, 0)
            };
            let off = (y * w + x) * 4;
            data[off] = pixel.r;
            data[off + 1] = pixel.g;
            data[off + 2] = pixel.b;
            data[off + 3] = pixel.a;
        }
    }
    let bytes = glib::Bytes::from_owned(data);
    gdk::MemoryTexture::new(
        tw as i32,
        th as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        w * 4,
    )
}
