use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use paint_core::i18n::tr;
use paint_core::{BlendMode, Document};

use crate::canvas_overlays::render_thumbnail_texture;
use crate::icons::glyph_texture;
use crate::theme::is_dark_theme;

/// Callbacks emitted by the slim floating MS Paint 2026 Layers card to the main window.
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
    pub on_bg_fill_secondary: Rc<dyn Fn()>,
    pub on_bg_make_transparent: Rc<dyn Fn()>,
}

/// Slim floating right-hand Layers card modeled directly on MS Paint 2026 (`~86 px` wide):
/// circular `+` button at top, clean vertical stack of layer thumbnails (no text clutter),
/// Fluent right-click / `⋮` context menu (no GNOME arrow), and a Canvas Background quick tile at bottom.
pub struct LayersPanel {
    pub container: gtk::Box,
    list_box: gtk::Box,
    bg_pic: gtk::Picture,
    bg_toggle_lbl: gtk::Label,
    bg_toggle_visible_state: Rc<std::cell::Cell<bool>>,
    popovers: Rc<RefCell<Vec<gtk::Popover>>>,
    cb: Rc<LayersPanelCallbacks>,
}

impl LayersPanel {
    pub fn new(callbacks: LayersPanelCallbacks) -> Self {
        let cb = Rc::new(callbacks);
        let popovers: Rc<RefCell<Vec<gtk::Popover>>> = Rc::new(RefCell::new(Vec::new()));
        let bg_toggle_visible_state = Rc::new(std::cell::Cell::new(true));

        let container = gtk::Box::new(gtk::Orientation::Vertical, 6);
        container.add_css_class("layers-floating-card");
        container.set_halign(gtk::Align::End);
        container.set_valign(gtk::Align::Fill);
        container.set_hexpand(false);
        container.set_hexpand_set(true);
        container.set_vexpand(true);
        container.set_size_request(86, -1);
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

        // Top circular '+' button (1:1 with MS Paint 2026 Layers card)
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
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        list_box.set_halign(gtk::Align::Center);
        list_box.set_margin_top(2);
        list_box.set_margin_bottom(4);

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_hexpand(false);
        scroll.set_hexpand_set(true);
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_vscrollbar_policy(gtk::PolicyType::Automatic);
        scroll.set_child(Some(&list_box));
        container.append(&scroll);

        // Bottom Canvas Background quick tile (exact match to MS Paint 2026 `v1/f_026.png`!)
        container.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        let bg_btn = gtk::MenuButton::new();
        bg_btn.set_has_frame(false);
        bg_btn.add_css_class("layer-bg-tile-btn");
        bg_btn.set_halign(gtk::Align::Center);
        bg_btn.set_tooltip_text(Some(&tr("Canvas background")));

        let bg_pic = gtk::Picture::new();
        bg_pic.set_size_request(54, 36);
        bg_pic.set_can_shrink(true);
        bg_pic.set_content_fit(gtk::ContentFit::Contain);
        bg_pic.add_css_class("layer-thumb");
        bg_btn.set_child(Some(&bg_pic));

        let bg_pop = gtk::Popover::new();
        bg_pop.set_has_arrow(false);
        bg_pop.add_css_class("fluent-menu");
        bg_pop.set_position(gtk::PositionType::Left);
        let bg_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        bg_box.set_size_request(196, -1);

        let bg_hdr = gtk::Label::new(Some(&tr("Canvas background")));
        bg_hdr.set_xalign(0.0);
        bg_hdr.add_css_class("fluent-menu-header");
        bg_box.append(&bg_hdr);

        let bg_vis_btn = gtk::Button::new();
        bg_vis_btn.add_css_class("flat");
        bg_vis_btn.add_css_class("fluent-menu-item");
        let bg_toggle_lbl = gtk::Label::new(Some(&tr("Hide background")));
        bg_toggle_lbl.set_xalign(0.0);
        bg_vis_btn.set_child(Some(&bg_toggle_lbl));
        {
            let c = cb.clone();
            let p = bg_pop.clone();
            let st = bg_toggle_visible_state.clone();
            bg_vis_btn.connect_clicked(move |_| {
                p.popdown();
                let next = !st.get();
                (c.on_toggle_visible)(0, next);
            });
        }

        let bg_fill_btn = gtk::Button::with_label(&tr("Fill with Color 2"));
        bg_fill_btn.add_css_class("flat");
        bg_fill_btn.add_css_class("fluent-menu-item");
        if let Some(l) = bg_fill_btn.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
        {
            let c = cb.clone();
            let p = bg_pop.clone();
            bg_fill_btn.connect_clicked(move |_| {
                p.popdown();
                (c.on_bg_fill_secondary)();
            });
        }

        let bg_tr_btn = gtk::Button::with_label(&tr("Make background transparent"));
        bg_tr_btn.add_css_class("flat");
        bg_tr_btn.add_css_class("fluent-menu-item");
        if let Some(l) = bg_tr_btn.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
        {
            let c = cb.clone();
            let p = bg_pop.clone();
            bg_tr_btn.connect_clicked(move |_| {
                p.popdown();
                (c.on_bg_make_transparent)();
            });
        }

        bg_box.append(&bg_vis_btn);
        bg_box.append(&bg_fill_btn);
        bg_box.append(&bg_tr_btn);
        bg_pop.set_child(Some(&bg_box));
        bg_btn.set_popover(Some(&bg_pop));
        container.append(&bg_btn);

        Self {
            container,
            list_box,
            bg_pic,
            bg_toggle_lbl,
            bg_toggle_visible_state,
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
        let icon_color = if dark { "#e6e6e6" } else { "#242424" };

        // Sync bottom background preview tile
        if let Some(bg_layer) = doc.layers.first() {
            let bg_tex = render_thumbnail_texture(&bg_layer.image, 54, 36);
            self.bg_pic.set_paintable(Some(&bg_tex));
            self.bg_pic
                .set_opacity(if bg_layer.visible { 1.0 } else { 0.35 });
            self.bg_toggle_visible_state.set(bg_layer.visible);
            self.bg_toggle_lbl.set_text(&if bg_layer.visible {
                tr("Hide background")
            } else {
                tr("Show background")
            });
        }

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

            let thumb_tex = render_thumbnail_texture(&layer.image, 66, 46);
            let thumb_pic = gtk::Picture::for_paintable(&thumb_tex);
            thumb_pic.set_size_request(66, 46);
            thumb_pic.set_can_shrink(true);
            thumb_pic.set_content_fit(gtk::ContentFit::Contain);
            thumb_pic.add_css_class("layer-thumb");
            if !layer.visible {
                thumb_pic.set_opacity(0.36);
            }
            card_btn.set_child(Some(&thumb_pic));
            {
                let cb_c = self.cb.clone();
                card_btn.connect_clicked(move |_| (cb_c.on_select)(idx));
            }

            // Build Windows 11-style Fluent context menu popover (no GNOME arrow!)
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

            // Small eye indicator when hidden + compact high-contrast corner menu button
            let top_badges = gtk::Box::new(gtk::Orientation::Horizontal, 2);
            top_badges.set_halign(gtk::Align::End);
            top_badges.set_valign(gtk::Align::Start);
            top_badges.set_margin_top(4);
            top_badges.set_margin_end(4);

            if !layer.visible {
                let eye_btn = gtk::Button::new();
                eye_btn.add_css_class("flat");
                eye_btn.add_css_class("layer-card-menu-btn");
                eye_btn.set_focus_on_click(false);
                eye_btn.set_tooltip_text(Some(&tr("Show layer")));
                let eye_img =
                    gtk::Image::from_paintable(Some(&glyph_texture("eye_off", 12, "#f2f2f2")));
                eye_img.set_pixel_size(12);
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
    pop.set_has_arrow(false);
    pop.add_css_class("fluent-menu");
    pop.set_position(gtk::PositionType::Left);

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 2);
    vbox.set_size_request(196, -1);

    let make_row_btn = |icon_key: Option<&str>, sys_icon: Option<&str>, label: &str| {
        let b = gtk::Button::new();
        b.add_css_class("flat");
        b.add_css_class("fluent-menu-item");
        b.set_halign(gtk::Align::Fill);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        if let Some(k) = icon_key {
            let img = gtk::Image::from_paintable(Some(&glyph_texture(k, 14, icon_color)));
            img.set_pixel_size(14);
            row.append(&img);
        } else if let Some(s) = sys_icon {
            let img = gtk::Image::from_icon_name(s);
            img.set_pixel_size(14);
            row.append(&img);
        }
        let l = gtk::Label::new(Some(label));
        l.set_xalign(0.0);
        row.append(&l);
        b.set_child(Some(&row));
        b
    };

    // Hide / Show layer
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

    let dup_btn = make_row_btn(Some("copy"), None, &tr("Duplicate layer"));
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

    let flat_btn = make_row_btn(Some("layers"), None, &tr("Flatten layers"));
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

    let del_btn = make_row_btn(Some("trash"), None, &tr("Delete layer"));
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

    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.add_css_class("fluent-menu-sep");
    vbox.append(&sep);

    // Linux Paint exclusive controls: Per-layer Opacity + Blend Mode + Rename
    let op_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    op_row.set_margin_start(6);
    op_row.set_margin_end(6);
    let op_title = gtk::Label::new(Some(&tr("Opacity")));
    op_title.set_xalign(0.0);
    op_title.set_hexpand(true);
    let op_val = gtk::Label::new(Some(&format!("{opacity}%")));
    op_val.add_css_class("dim-label");
    op_row.append(&op_title);
    op_row.append(&op_val);
    vbox.append(&op_row);

    let op_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    op_scale.add_css_class("fluent-zoom-scale");
    op_scale.set_draw_value(false);
    op_scale.set_value(opacity as f64);
    op_scale.set_margin_start(4);
    op_scale.set_margin_end(4);
    {
        let c = cb.clone();
        let vl = op_val.clone();
        op_scale.connect_value_changed(move |sc| {
            let v = sc.value().round().clamp(0.0, 100.0) as u8;
            vl.set_text(&format!("{v}%"));
            (c.on_opacity)(idx, v);
        });
    }
    vbox.append(&op_scale);

    let blend_labels: Vec<String> = BlendMode::ALL.iter().map(|m| tr(m.label_key())).collect();
    let blend_refs: Vec<&str> = blend_labels.iter().map(|s| s.as_str()).collect();
    let blend_dd = gtk::DropDown::from_strings(&blend_refs);
    blend_dd.set_margin_start(4);
    blend_dd.set_margin_end(4);
    let sel_blend = BlendMode::ALL
        .iter()
        .position(|&m| m == blend_mode)
        .unwrap_or(0);
    blend_dd.set_selected(sel_blend as u32);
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
    ren_row.set_margin_start(4);
    ren_row.set_margin_end(4);
    ren_row.set_margin_bottom(2);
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
