use std::cell::RefCell;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use paint_core::i18n::tr;
use paint_core::{BlendMode, Document, ImageBuffer, Rgba};

use crate::icons::glyph_texture;
use crate::theme::is_dark_theme;

/// Callbacks emitted by the floating Windows 11-style Layers card to the main window.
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
}

/// Sleek floating right-hand Layers card modeled directly on Windows 11 MS Paint:
/// `+` button at top, vertical stack of crisp checkerboard thumbnails, and a rich
/// right-click / `⋯` context menu with Hide, Duplicate, Merge down, Reorder, Opacity,
/// Blend mode, Rename, Flatten, and Delete.
pub struct LayersPanel {
    pub container: gtk::Box,
    list_box: gtk::Box,
    popovers: Rc<RefCell<Vec<gtk::Popover>>>,
    cb: Rc<LayersPanelCallbacks>,
}

impl LayersPanel {
    pub fn new(callbacks: LayersPanelCallbacks) -> Self {
        let cb = Rc::new(callbacks);
        let popovers: Rc<RefCell<Vec<gtk::Popover>>> = Rc::new(RefCell::new(Vec::new()));

        let container = gtk::Box::new(gtk::Orientation::Vertical, 6);
        container.add_css_class("layers-floating-card");
        container.set_halign(gtk::Align::End);
        container.set_valign(gtk::Align::Fill);
        container.set_hexpand(false);
        container.set_hexpand_set(true);
        container.set_vexpand(true);
        container.set_size_request(118, -1);
        container.set_visible(false);

        // Cleanly unparent any attached popovers before GTK finalizes parent buttons
        {
            let pops = popovers.clone();
            container.connect_destroy(move |_| {
                for p in pops.borrow_mut().drain(..) {
                    p.unparent();
                }
            });
        }

        // Top circular '+' button (1:1 with Windows 11 Paint Layers card!)
        let add_btn = gtk::Button::from_icon_name("list-add-symbolic");
        add_btn.add_css_class("flat");
        add_btn.add_css_class("layers-add-btn");
        add_btn.set_halign(gtk::Align::Center);
        add_btn.set_tooltip_text(Some(&tr("New layer")));
        add_btn.set_focus_on_click(false);
        {
            let cb_c = cb.clone();
            add_btn.connect_clicked(move |_| (cb_c.on_add)());
        }
        container.append(&add_btn);
        container.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // Scrollable vertical thumbnail stack
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        list_box.set_halign(gtk::Align::Center);
        list_box.set_margin_top(4);
        list_box.set_margin_bottom(6);

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_hexpand(false);
        scroll.set_hexpand_set(true);
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_vscrollbar_policy(gtk::PolicyType::Automatic);
        scroll.set_child(Some(&list_box));
        container.append(&scroll);

        Self {
            container,
            list_box,
            popovers,
            cb,
        }
    }

    pub fn set_visible_panel(&self, open: bool) {
        self.container.set_visible(open);
    }

    pub fn is_open(&self) -> bool {
        self.container.is_visible()
    }

    /// Rebuilds the crisp top-to-bottom thumbnail stack when the floating card is visible.
    pub fn sync(&self, doc: &Document) {
        if !self.is_open() {
            return;
        }
        for p in self.popovers.borrow_mut().drain(..) {
            p.unparent();
        }
        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        let active = doc.active_layer.min(doc.layers.len().saturating_sub(1));
        let count = doc.layers.len();
        let dark = is_dark_theme(&self.container);
        let icon_color = if dark { "#e6eaf2" } else { "#242933" };

        // Top-to-bottom display order (highest z-order at top)
        for (idx, layer) in doc.layers.iter().enumerate().rev() {
            let card_overlay = gtk::Overlay::new();

            let card_btn = gtk::Button::new();
            card_btn.add_css_class("flat");
            card_btn.add_css_class("layer-card-btn");
            if idx == active {
                card_btn.add_css_class("layer-card-active");
            }
            card_btn.set_focus_on_click(false);
            card_btn.set_tooltip_text(Some(&format!(
                "{} • {}% ({})",
                layer.name,
                layer.opacity,
                tr(layer.blend_mode.label_key())
            )));

            let inner = gtk::Box::new(gtk::Orientation::Vertical, 4);
            let thumb_tex = layer_thumbnail_texture(&layer.image, 86, 56);
            let thumb_pic = gtk::Picture::for_paintable(&thumb_tex);
            thumb_pic.set_size_request(86, 56);
            thumb_pic.set_can_shrink(true);
            thumb_pic.set_content_fit(gtk::ContentFit::Contain);
            thumb_pic.add_css_class("layer-thumb");
            if !layer.visible {
                thumb_pic.set_opacity(0.38);
            }

            let name_lbl = gtk::Label::new(Some(&layer.name));
            name_lbl.add_css_class("layer-card-badge");
            name_lbl.set_max_width_chars(12);
            name_lbl.set_ellipsize(pango::EllipsizeMode::End);

            inner.append(&thumb_pic);
            inner.append(&name_lbl);
            card_btn.set_child(Some(&inner));
            {
                let cb_c = self.cb.clone();
                card_btn.connect_clicked(move |_| (cb_c.on_select)(idx));
            }

            // Build Windows 11-style context menu popover (attached to card + triggered by right-click or ⋯)
            let pop = build_layer_context_popover(
                idx,
                count,
                layer.visible,
                layer.opacity,
                layer.blend_mode,
                &layer.name,
                &self.cb,
                icon_color,
            );
            pop.set_parent(&card_btn);
            self.popovers.borrow_mut().push(pop.clone());

            let rclick = gtk::GestureClick::new();
            rclick.set_button(3);
            {
                let pop_c = pop.clone();
                rclick.connect_pressed(move |_, _, _, _| pop_c.popup());
            }
            card_btn.add_controller(rclick);

            card_overlay.set_child(Some(&card_btn));

            // Small eye indicator when hidden + high-contrast corner menu trigger
            let top_badges = gtk::Box::new(gtk::Orientation::Horizontal, 2);
            top_badges.set_halign(gtk::Align::End);
            top_badges.set_valign(gtk::Align::Start);
            top_badges.set_margin_top(6);
            top_badges.set_margin_end(6);

            if !layer.visible {
                let eye_btn = gtk::Button::new();
                eye_btn.add_css_class("flat");
                eye_btn.add_css_class("layer-card-menu-btn");
                eye_btn.set_focus_on_click(false);
                eye_btn.set_tooltip_text(Some(&tr("Show layer")));
                let eye_img =
                    gtk::Image::from_paintable(Some(&glyph_texture("eye_off", 13, "#eef2f8")));
                eye_img.set_pixel_size(13);
                eye_btn.set_child(Some(&eye_img));
                let cb_c = self.cb.clone();
                eye_btn.connect_clicked(move |_| (cb_c.on_toggle_visible)(idx, true));
                top_badges.append(&eye_btn);
            }

            let dots_btn = gtk::Button::from_icon_name("view-more-symbolic");
            dots_btn.add_css_class("flat");
            dots_btn.add_css_class("layer-card-menu-btn");
            dots_btn.set_focus_on_click(false);
            {
                let pop_c = pop.clone();
                dots_btn.connect_clicked(move |_| pop_c.popup());
            }
            top_badges.append(&dots_btn);
            card_overlay.add_overlay(&top_badges);

            self.list_box.append(&card_overlay);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_layer_context_popover(
    idx: usize,
    count: usize,
    visible: bool,
    opacity: u8,
    blend_mode: BlendMode,
    name: &str,
    cb: &Rc<LayersPanelCallbacks>,
    icon_color: &str,
) -> gtk::Popover {
    let pop = gtk::Popover::new();
    pop.set_position(gtk::PositionType::Left);
    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 3);
    vbox.set_margin_top(8);
    vbox.set_margin_bottom(8);
    vbox.set_margin_start(8);
    vbox.set_margin_end(8);
    vbox.set_size_request(195, -1);

    let make_row_btn = |icon_key: Option<&str>, sys_icon: Option<&str>, label: &str| {
        let b = gtk::Button::new();
        b.add_css_class("flat");
        b.set_halign(gtk::Align::Fill);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        if let Some(k) = icon_key {
            let img = gtk::Image::from_paintable(Some(&glyph_texture(k, 15, icon_color)));
            img.set_pixel_size(15);
            row.append(&img);
        } else if let Some(s) = sys_icon {
            let img = gtk::Image::from_icon_name(s);
            img.set_pixel_size(15);
            row.append(&img);
        }
        let l = gtk::Label::new(Some(label));
        l.set_xalign(0.0);
        row.append(&l);
        b.set_child(Some(&row));
        b
    };

    // Hide / Show layer (matches Windows 11 Paint context menu top item!)
    let vis_lbl = if visible {
        tr("Hide layer")
    } else {
        tr("Show layer")
    };
    let vis_btn = make_row_btn(Some(if visible { "eye_off" } else { "eye" }), None, &vis_lbl);
    {
        let c = cb.clone();
        let p = pop.clone();
        vis_btn.connect_clicked(move |_| {
            p.popdown();
            (c.on_toggle_visible)(idx, !visible);
        });
    }
    vbox.append(&vis_btn);

    let dup_btn = make_row_btn(None, Some("edit-copy-symbolic"), &tr("Duplicate layer"));
    {
        let c = cb.clone();
        let p = pop.clone();
        dup_btn.connect_clicked(move |_| {
            p.popdown();
            (c.on_duplicate)(idx);
        });
    }
    vbox.append(&dup_btn);

    let merge_btn = make_row_btn(None, Some("go-bottom-symbolic"), &tr("Merge down"));
    merge_btn.set_sensitive(idx > 0);
    {
        let c = cb.clone();
        let p = pop.clone();
        merge_btn.connect_clicked(move |_| {
            p.popdown();
            (c.on_merge_down)(idx);
        });
    }
    vbox.append(&merge_btn);

    let up_btn = make_row_btn(None, Some("go-up-symbolic"), &tr("Move up"));
    up_btn.set_sensitive(idx + 1 < count);
    {
        let c = cb.clone();
        let p = pop.clone();
        up_btn.connect_clicked(move |_| {
            p.popdown();
            (c.on_move_up)(idx);
        });
    }
    vbox.append(&up_btn);

    let down_btn = make_row_btn(None, Some("go-down-symbolic"), &tr("Move down"));
    down_btn.set_sensitive(idx > 0);
    {
        let c = cb.clone();
        let p = pop.clone();
        down_btn.connect_clicked(move |_| {
            p.popdown();
            (c.on_move_down)(idx);
        });
    }
    vbox.append(&down_btn);

    let flat_btn = make_row_btn(None, Some("view-paged-symbolic"), &tr("Flatten layers"));
    flat_btn.set_sensitive(count > 1);
    {
        let c = cb.clone();
        let p = pop.clone();
        flat_btn.connect_clicked(move |_| {
            p.popdown();
            (c.on_flatten)();
        });
    }
    vbox.append(&flat_btn);

    let del_btn = make_row_btn(None, Some("user-trash-symbolic"), &tr("Delete layer"));
    del_btn.set_sensitive(count > 1);
    {
        let c = cb.clone();
        let p = pop.clone();
        del_btn.connect_clicked(move |_| {
            p.popdown();
            (c.on_remove)(idx);
        });
    }
    vbox.append(&del_btn);

    // Compact advanced controls (Opacity, Blend mode, Rename — Linux Paint power bonus!)
    vbox.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    let op_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let op_lbl = gtk::Label::new(Some(&format!("{opacity}%")));
    op_lbl.set_width_chars(4);
    let op_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    op_scale.set_value(opacity as f64);
    op_scale.set_hexpand(true);
    {
        let c = cb.clone();
        let l = op_lbl.clone();
        op_scale.connect_value_changed(move |sc| {
            let v = sc.value().round().clamp(0.0, 100.0) as u8;
            l.set_text(&format!("{v}%"));
            (c.on_opacity)(idx, v);
        });
    }
    op_row.append(&gtk::Label::new(Some(&tr("Opacity"))));
    op_row.append(&op_scale);
    op_row.append(&op_lbl);
    vbox.append(&op_row);

    let mode_labels: Vec<String> = BlendMode::ALL.iter().map(|m| tr(m.label_key())).collect();
    let mode_strs: Vec<&str> = mode_labels.iter().map(|s| s.as_str()).collect();
    let blend_dd = gtk::DropDown::from_strings(&mode_strs);
    let cur_pos = BlendMode::ALL
        .iter()
        .position(|&m| m == blend_mode)
        .unwrap_or(0);
    blend_dd.set_selected(cur_pos as u32);
    {
        let c = cb.clone();
        blend_dd.connect_selected_notify(move |dd| {
            let m = BlendMode::ALL
                .get(dd.selected() as usize)
                .copied()
                .unwrap_or(BlendMode::Normal);
            (c.on_blend_mode)(idx, m);
        });
    }
    vbox.append(&blend_dd);

    let ren_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let ren_entry = gtk::Entry::new();
    ren_entry.set_text(name);
    ren_entry.set_hexpand(true);
    let ren_ok = gtk::Button::with_label("OK");
    {
        let c = cb.clone();
        let ent = ren_entry.clone();
        let p = pop.clone();
        ren_ok.connect_clicked(move |_| {
            (c.on_rename)(idx, ent.text().to_string());
            p.popdown();
        });
    }
    {
        let c = cb.clone();
        let p = pop.clone();
        ren_entry.connect_activate(move |ent| {
            (c.on_rename)(idx, ent.text().to_string());
            p.popdown();
        });
    }
    ren_row.append(&ren_entry);
    ren_row.append(&ren_ok);
    vbox.append(&ren_row);

    pop.set_child(Some(&vbox));
    pop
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
            let off = (y * w + x) * 4;
            if x >= ox && x < ox + draw_w && y >= oy && y < oy + draw_h {
                let bg = if ((x / 5) + (y / 5)) % 2 == 0 {
                    Rgba::rgb(0x45, 0x4b, 0x57)
                } else {
                    Rgba::rgb(0x32, 0x37, 0x42)
                };
                let sx = (((x - ox) as f32 + 0.5) * iw / draw_w as f32)
                    .floor()
                    .clamp(0.0, iw - 1.0) as u32;
                let sy = (((y - oy) as f32 + 0.5) * ih / draw_h as f32)
                    .floor()
                    .clamp(0.0, ih - 1.0) as u32;
                let pixel = Rgba::blend_over(bg, img.get_pixel(sx, sy));
                data[off] = pixel.r;
                data[off + 1] = pixel.g;
                data[off + 2] = pixel.b;
                data[off + 3] = 255;
            }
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
