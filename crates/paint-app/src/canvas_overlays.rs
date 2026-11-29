//! Floating MS Paint 2026 canvas overlays:
//! 1. Left-edge vertical Size + Opacity sliders (with quick Hardness popover).
//! 2. Floating Thumbnail (`Miniatura`) overview preview card.

use std::cell::Cell;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use paint_core::i18n::tr;
use paint_core::{Document, ImageBuffer, Rgba, Tool};

use crate::icons::glyph_texture;
use crate::theme::is_dark_theme;

/// Callbacks emitted by the left vertical floating slider pill.
pub struct LeftSlidersCallbacks {
    pub on_width: Rc<dyn Fn(u32)>,
    pub on_opacity: Rc<dyn Fn(u8)>,
    pub on_hardness: Rc<dyn Fn(u8)>,
    pub on_tolerance: Rc<dyn Fn(u8)>,
}

/// Authentic MS Paint 2026 left-edge vertical floating slider pill:
/// Size slider (top) + Opacity slider (bottom) + compact Hardness popover at the base,
/// OR Fill Tolerance slider when the Bucket tool is active.
pub struct LeftToolSliders {
    pub container: gtk::Box,
    size_row: gtk::Box,
    size_scale: gtk::Scale,
    size_lbl: gtk::Label,
    opacity_section: gtk::Box,
    opacity_scale: gtk::Scale,
    opacity_lbl: gtk::Label,
    hardness_scale: gtk::Scale,
    hardness_lbl: gtk::Label,
    tolerance_section: gtk::Box,
    tolerance_scale: gtk::Scale,
    tolerance_lbl: gtk::Label,
    tolerance_pill_val: gtk::Label,
    icons: Vec<(gtk::Image, &'static str, u32)>,
    updating: Rc<Cell<bool>>,
    self_changing: Rc<Cell<bool>>,
}

impl LeftToolSliders {
    pub fn new(cb: LeftSlidersCallbacks) -> Self {
        let updating = Rc::new(Cell::new(false));
        let self_changing = Rc::new(Cell::new(false));
        let mut icons: Vec<(gtk::Image, &'static str, u32)> = Vec::new();
        let make_ico = |list: &mut Vec<(gtk::Image, &'static str, u32)>,
                        key: &'static str,
                        size: u32| {
            let img = gtk::Image::from_paintable(Some(&glyph_texture(key, size, "#e6e6e6")));
            img.set_pixel_size(size as i32);
            list.push((img.clone(), key, size));
            img
        };

        // Outer wrapper holds the vertical pill(s) aligned to the left-center of the workspace
        let container = gtk::Box::new(gtk::Orientation::Vertical, 8);
        container.set_halign(gtk::Align::Start);
        container.set_valign(gtk::Align::Center);
        container.set_hexpand(false);
        container.set_vexpand(false);

        // ---- Pill 1: Brush / Tool Size (exact MS Paint 2026 tall vertical slider!) ----
        let size_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        size_row.set_halign(gtk::Align::Start);

        let size_pill = gtk::Box::new(gtk::Orientation::Vertical, 4);
        size_pill.add_css_class("left-slider-pill");
        size_pill.set_halign(gtk::Align::Start);

        let size_ico = make_ico(&mut icons, "size_wave", 16);
        size_ico.set_tooltip_text(Some(&tr("Stroke width")));

        // Quadratic slider mapping [0..100] -> [1..200 px] with smooth 0.25 step so the thumb tracks the pointer 1:1
        let size_scale = gtk::Scale::with_range(gtk::Orientation::Vertical, 0.0, 100.0, 0.25);
        size_scale.add_css_class("left-slider-scale");
        size_scale.set_inverted(true);
        size_scale.set_has_origin(true);
        size_scale.set_increments(1.0, 1.0);
        size_scale.set_draw_value(false);
        size_scale.set_size_request(26, 186);
        size_scale.set_value(width_to_slider(4));
        size_scale.set_tooltip_text(Some(&format!("{}: 4 px", tr("Size"))));

        let size_lbl = gtk::Label::new(Some("4px"));
        size_lbl.add_css_class("left-slider-badge");
        size_lbl.set_valign(gtk::Align::Center);
        size_lbl.set_visible(false);
        let size_hide_gen = Rc::new(Cell::new(0u32));

        {
            let upd = updating.clone();
            let sc_flag = self_changing.clone();
            let on_w = cb.on_width.clone();
            let lbl = size_lbl.clone();
            let hide_seq = size_hide_gen.clone();
            size_scale.connect_value_changed(move |sc| {
                let px = slider_to_width(sc.value());
                sc.set_tooltip_text(Some(&format!("{}: {px} px", tr("Size"))));
                lbl.set_text(&format!("{px}px"));
                if !upd.get() {
                    lbl.set_visible(true);
                    let ticket = hide_seq.get().wrapping_add(1);
                    hide_seq.set(ticket);
                    let lbl_c = lbl.clone();
                    let seq_c = hide_seq.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
                        if seq_c.get() == ticket {
                            lbl_c.set_visible(false);
                        }
                    });
                    sc_flag.set(true);
                    on_w(px);
                    sc_flag.set(false);
                }
            });
        }

        size_pill.append(&size_ico);
        size_pill.append(&size_scale);
        size_row.append(&size_pill);
        size_row.append(&size_lbl);

        // ---- Pill 2: Opacity + Hardness quick button ----
        let opacity_section = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        opacity_section.set_halign(gtk::Align::Start);

        let opacity_pill = gtk::Box::new(gtk::Orientation::Vertical, 4);
        opacity_pill.add_css_class("left-slider-pill");
        opacity_pill.set_halign(gtk::Align::Start);

        let op_ico = make_ico(&mut icons, "opacity_drop", 16);
        op_ico.set_tooltip_text(Some(&tr("Opacity")));

        let opacity_scale = gtk::Scale::with_range(gtk::Orientation::Vertical, 1.0, 100.0, 1.0);
        opacity_scale.add_css_class("left-slider-scale");
        opacity_scale.set_inverted(true);
        opacity_scale.set_has_origin(true);
        opacity_scale.set_increments(1.0, 1.0);
        opacity_scale.set_draw_value(false);
        opacity_scale.set_size_request(26, 186);
        opacity_scale.set_value(100.0);
        opacity_scale.set_tooltip_text(Some(&format!("{}: 100%", tr("Opacity"))));

        let opacity_lbl = gtk::Label::new(Some("100%"));
        opacity_lbl.add_css_class("left-slider-badge");
        opacity_lbl.set_valign(gtk::Align::Center);
        opacity_lbl.set_visible(false);
        let op_hide_gen = Rc::new(Cell::new(0u32));

        {
            let upd = updating.clone();
            let sc_flag = self_changing.clone();
            let on_o = cb.on_opacity.clone();
            let lbl = opacity_lbl.clone();
            let hide_seq = op_hide_gen.clone();
            opacity_scale.connect_value_changed(move |sc| {
                let pct = sc.value().round().clamp(1.0, 100.0) as u8;
                sc.set_tooltip_text(Some(&format!("{}: {pct}%", tr("Opacity"))));
                lbl.set_text(&format!("{pct}%"));
                if !upd.get() {
                    lbl.set_visible(true);
                    let ticket = hide_seq.get().wrapping_add(1);
                    hide_seq.set(ticket);
                    let lbl_c = lbl.clone();
                    let seq_c = hide_seq.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
                        if seq_c.get() == ticket {
                            lbl_c.set_visible(false);
                        }
                    });
                    sc_flag.set(true);
                    on_o(pct);
                    sc_flag.set(false);
                }
            });
        }

        // Compact Hardness popover button at base of pill (Linux Paint superpower!)
        let hard_btn = gtk::MenuButton::new();
        hard_btn.set_has_frame(false);
        hard_btn.add_css_class("ribbon-small-btn");
        hard_btn.set_tooltip_text(Some(&tr("Hardness")));
        hard_btn.set_child(Some(&make_ico(&mut icons, "hardness", 15)));

        let hard_pop = gtk::Popover::new();
        hard_pop.set_has_arrow(false);
        hard_pop.add_css_class("fluent-menu");
        hard_pop.set_position(gtk::PositionType::Right);
        let hard_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        hard_box.set_margin_top(6);
        hard_box.set_margin_bottom(6);
        hard_box.set_margin_start(8);
        hard_box.set_margin_end(8);
        hard_box.set_size_request(185, -1);

        let hard_hdr = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let hard_title = gtk::Label::new(Some(&tr("Hardness")));
        hard_title.set_xalign(0.0);
        hard_title.set_hexpand(true);
        let hardness_lbl = gtk::Label::new(Some("100%"));
        hardness_lbl.add_css_class("dim-label");
        hard_hdr.append(&hard_title);
        hard_hdr.append(&hardness_lbl);

        let hardness_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        hardness_scale.add_css_class("fluent-zoom-scale");
        hardness_scale.set_draw_value(false);
        hardness_scale.set_value(100.0);
        {
            let upd = updating.clone();
            let sc_flag = self_changing.clone();
            let on_h = cb.on_hardness.clone();
            let lbl = hardness_lbl.clone();
            hardness_scale.connect_value_changed(move |sc| {
                let h = sc.value().round().clamp(0.0, 100.0) as u8;
                lbl.set_text(&format!("{h}%"));
                if !upd.get() {
                    sc_flag.set(true);
                    on_h(h);
                    sc_flag.set(false);
                }
            });
        }
        hard_box.append(&hard_hdr);
        hard_box.append(&hardness_scale);
        hard_pop.set_child(Some(&hard_box));
        hard_btn.set_popover(Some(&hard_pop));

        opacity_pill.append(&op_ico);
        opacity_pill.append(&opacity_scale);
        opacity_pill.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        opacity_pill.append(&hard_btn);
        opacity_section.append(&opacity_pill);
        opacity_section.append(&opacity_lbl);

        // ---- Pill 3: Bucket Fill Tolerance (0-100%, shown when Tool::Bucket is active) ----
        let tolerance_section = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        tolerance_section.set_halign(gtk::Align::Start);
        tolerance_section.set_visible(false);

        let tol_pill = gtk::Box::new(gtk::Orientation::Vertical, 4);
        tol_pill.add_css_class("left-slider-pill");
        tol_pill.set_halign(gtk::Align::Start);

        let tol_ico = make_ico(&mut icons, "bucket", 16);
        tol_ico.set_tooltip_text(Some(&tr("Fill tolerance")));

        let tolerance_scale = gtk::Scale::with_range(gtk::Orientation::Vertical, 0.0, 100.0, 1.0);
        tolerance_scale.add_css_class("left-slider-scale");
        tolerance_scale.set_inverted(true);
        tolerance_scale.set_has_origin(true);
        tolerance_scale.set_increments(1.0, 5.0);
        tolerance_scale.set_draw_value(false);
        tolerance_scale.set_size_request(26, 186);
        tolerance_scale.set_value(paint_core::flood_fill::DEFAULT_FILL_TOLERANCE as f64);
        tolerance_scale.set_tooltip_text(Some(&format!(
            "{}: {}%",
            tr("Tolerance"),
            paint_core::flood_fill::DEFAULT_FILL_TOLERANCE
        )));

        let tolerance_pill_val = gtk::Label::new(Some(&format!(
            "{}%",
            paint_core::flood_fill::DEFAULT_FILL_TOLERANCE
        )));
        tolerance_pill_val.add_css_class("ribbon-group-caption");
        tolerance_pill_val.set_halign(gtk::Align::Center);

        let tolerance_lbl = gtk::Label::new(Some(&format!(
            "{}%",
            paint_core::flood_fill::DEFAULT_FILL_TOLERANCE
        )));
        tolerance_lbl.add_css_class("left-slider-badge");
        tolerance_lbl.set_valign(gtk::Align::Center);
        tolerance_lbl.set_visible(false);
        let tol_hide_gen = Rc::new(Cell::new(0u32));

        {
            let upd = updating.clone();
            let sc_flag = self_changing.clone();
            let on_t = cb.on_tolerance.clone();
            let lbl = tolerance_lbl.clone();
            let pval = tolerance_pill_val.clone();
            let hide_seq = tol_hide_gen.clone();
            tolerance_scale.connect_value_changed(move |sc| {
                let tol = sc.value().round().clamp(0.0, 100.0) as u8;
                sc.set_tooltip_text(Some(&format!("{}: {tol}%", tr("Tolerance"))));
                lbl.set_text(&format!("{tol}%"));
                pval.set_text(&format!("{tol}%"));
                if !upd.get() {
                    lbl.set_visible(true);
                    let ticket = hide_seq.get().wrapping_add(1);
                    hide_seq.set(ticket);
                    let lbl_c = lbl.clone();
                    let seq_c = hide_seq.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
                        if seq_c.get() == ticket {
                            lbl_c.set_visible(false);
                        }
                    });
                    sc_flag.set(true);
                    on_t(tol);
                    sc_flag.set(false);
                }
            });
        }

        tol_pill.append(&tol_ico);
        tol_pill.append(&tolerance_scale);
        tol_pill.append(&tolerance_pill_val);
        tolerance_section.append(&tol_pill);
        tolerance_section.append(&tolerance_lbl);

        container.append(&size_row);
        container.append(&opacity_section);
        container.append(&tolerance_section);

        Self {
            container,
            size_row,
            size_scale,
            size_lbl,
            opacity_section,
            opacity_scale,
            opacity_lbl,
            hardness_scale,
            hardness_lbl,
            tolerance_section,
            tolerance_scale,
            tolerance_lbl,
            tolerance_pill_val,
            icons,
            updating,
            self_changing,
        }
    }

    pub fn sync_tool(&self, tool: Tool, width: u32, opacity: u8, hardness: u8, tolerance: u8) {
        let is_bucket = matches!(tool, Tool::Bucket);
        let is_stroke = matches!(
            tool,
            Tool::Brush | Tool::Pencil | Tool::Eraser | Tool::Shape(_)
        );
        self.container.set_visible(is_stroke || is_bucket);
        self.size_row.set_visible(is_stroke);
        self.opacity_section
            .set_visible(is_stroke && !matches!(tool, Tool::Eraser));
        self.tolerance_section.set_visible(is_bucket);

        if self.self_changing.get() {
            return;
        }
        self.updating.set(true);
        self.size_scale.set_value(width_to_slider(width));
        self.size_lbl.set_text(&format!("{width}px"));
        self.opacity_scale.set_value(opacity as f64);
        self.opacity_lbl.set_text(&format!("{opacity}%"));
        self.hardness_scale.set_value(hardness as f64);
        self.hardness_lbl.set_text(&format!("{hardness}%"));
        self.tolerance_scale.set_value(tolerance as f64);
        self.tolerance_lbl.set_text(&format!("{tolerance}%"));
        self.tolerance_pill_val.set_text(&format!("{tolerance}%"));
        self.updating.set(false);
    }

    pub fn sync_width(&self, width: u32) {
        if self.self_changing.get() {
            return;
        }
        self.updating.set(true);
        self.size_scale.set_value(width_to_slider(width));
        self.size_lbl.set_text(&format!("{width}px"));
        self.updating.set(false);
    }

    pub fn refresh_icons(&self) {
        let dark = is_dark_theme(&self.container);
        let fg = if dark { "#e6e6e6" } else { "#242424" };
        for (img, key, size) in &self.icons {
            img.set_paintable(Some(&glyph_texture(key, *size, fg)));
        }
    }
}

fn slider_to_width(v: f64) -> u32 {
    let t = (v / 100.0).clamp(0.0, 1.0);
    (1.0 + 199.0 * t * t).round().clamp(1.0, 200.0) as u32
}

fn width_to_slider(w: u32) -> f64 {
    let t = ((w.clamp(1, 200) as f64 - 1.0) / 199.0).clamp(0.0, 1.0);
    t.sqrt() * 100.0
}

/// Floating Thumbnail (`Miniatura`) overview card shown when `View → Thumbnail` is enabled.
/// Especially handy when zoomed into fine pixel detail.
pub struct ThumbnailPreview {
    pub container: gtk::Box,
    picture: gtk::Picture,
    close_img: gtk::Image,
}

impl ThumbnailPreview {
    pub fn new(on_close: Rc<dyn Fn()>) -> Self {
        let container = gtk::Box::new(gtk::Orientation::Vertical, 4);
        container.add_css_class("thumbnail-floating-card");
        container.set_halign(gtk::Align::End);
        container.set_valign(gtk::Align::End);
        container.set_hexpand(false);
        container.set_vexpand(false);
        container.set_visible(false);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let title = gtk::Label::new(Some(&tr("Thumbnail")));
        title.add_css_class("thumbnail-header-lbl");
        title.set_xalign(0.0);
        title.set_hexpand(true);

        let close_btn = gtk::Button::new();
        close_btn.add_css_class("flat");
        close_btn.add_css_class("ribbon-collapse-btn");
        close_btn.set_focus_on_click(false);
        close_btn.set_tooltip_text(Some(&tr("Close")));
        let close_img = gtk::Image::from_paintable(Some(&glyph_texture("exit", 11, "#e6e6e6")));
        close_img.set_pixel_size(11);
        close_btn.set_child(Some(&close_img));
        close_btn.connect_clicked(move |_| on_close());

        header.append(&title);
        header.append(&close_btn);

        let picture = gtk::Picture::new();
        picture.set_size_request(164, 110);
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.add_css_class("layer-thumb");

        container.append(&header);
        container.append(&picture);

        Self {
            container,
            picture,
            close_img,
        }
    }

    pub fn set_visible_card(&self, show: bool) {
        self.container.set_visible(show);
    }

    pub fn set_layers_offset(&self, layers_open: bool) {
        self.container
            .set_margin_end(if layers_open { 108 } else { 12 });
    }

    pub fn sync(&self, doc: &Document) {
        if !self.container.is_visible() {
            return;
        }
        let comp = doc.composite();
        let tex = render_thumbnail_texture(&comp, 164, 110);
        self.picture.set_paintable(Some(&tex));
    }

    pub fn refresh_icons(&self) {
        let dark = is_dark_theme(&self.container);
        let fg = if dark { "#e6e6e6" } else { "#242424" };
        self.close_img
            .set_paintable(Some(&glyph_texture("exit", 11, fg)));
    }
}

/// Renders a crisp aspect-fitted checkerboard-backed thumbnail into a `gdk::MemoryTexture`.
pub fn render_thumbnail_texture(img: &ImageBuffer, tw: u32, th: u32) -> gdk::MemoryTexture {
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
            if x >= ox && x < ox + draw_w && y >= oy && y < oy + draw_h {
                let bg = if ((x / 5) + (y / 5)) % 2 == 0 {
                    Rgba::rgb(0x4a, 0x4a, 0x4a)
                } else {
                    Rgba::rgb(0x36, 0x36, 0x36)
                };
                let sx = (((x - ox) as f32 + 0.5) * iw / draw_w as f32)
                    .floor()
                    .clamp(0.0, iw - 1.0) as u32;
                let sy = (((y - oy) as f32 + 0.5) * ih / draw_h as f32)
                    .floor()
                    .clamp(0.0, ih - 1.0) as u32;
                let pixel = Rgba::blend_over(bg, img.get_pixel(sx, sy));
                let off = (y * w + x) * 4;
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
