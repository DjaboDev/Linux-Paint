use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use paint_core::color::DEFAULT_PALETTE;
use paint_core::i18n::tr;
use paint_core::{
    BrushStyle, EraserShape, FillStyle, OutlineStyle, Rgba, SelectionMode, ShapeKind, Tool,
};

use crate::canvas_widget::{TextAlign, TextStyle};
use crate::icons::{
    brush_preview_texture, circle_swatch_texture, empty_circle_swatch_texture, glyph_texture,
};
use crate::theme::is_dark_theme;

/// Callbacks emitted by the MS Paint 2026 Fluent Ribbon to the main window.
pub struct RibbonCallbacks {
    pub on_tool: Rc<dyn Fn(Tool)>,
    pub on_brush_style: Rc<dyn Fn(BrushStyle)>,
    pub on_eraser_shape: Rc<dyn Fn(EraserShape)>,
    pub on_fill_tolerance: Rc<dyn Fn(u8)>,
    pub on_outline: Rc<dyn Fn(OutlineStyle)>,
    pub on_fill: Rc<dyn Fn(FillStyle)>,
    pub on_color: Rc<dyn Fn(Rgba, bool)>,
    pub on_edit_color: Rc<dyn Fn(bool)>,
    pub on_action: Rc<dyn Fn(&'static str)>,
    pub on_select_mode: Rc<dyn Fn(SelectionMode)>,
    pub on_transparent_sel: Rc<dyn Fn(bool)>,
    pub on_layers_toggled: Rc<dyn Fn(bool)>,
    pub on_toggle_auto_hide: Rc<dyn Fn()>,
    pub on_text_style_changed: Rc<dyn Fn(TextStyle)>,
}

type CustomSwatchEntry = (gtk::Button, gtk::Image, Rc<Cell<Option<Rgba>>>);

/// Authentic MS Paint 2026 single-row Fluent Ribbon:
/// Selection (Select + Object Select) | Image (3×2 w/ Crop/RemoveBG, Rotate/Flip, Resize/SmartErase) |
/// Tools (3×2) | Brushes | Shapes (6×3 inline gallery + Outline/Fill) | Color (circular) | AI | Layers | Collapse (˅).
/// Also owns the floating contextual Text pill (`text_pill`) mounted over the canvas.
type BrushRowEntry = (gtk::Button, gtk::Box, gtk::Picture, BrushStyle);

pub struct Ribbon {
    pub root: gtk::Box,
    pub text_pill: gtk::Box,
    pub layers_btn: gtk::ToggleButton,
    pub tool_buttons: HashMap<Tool, gtk::ToggleButton>,
    pub crop_btn: gtk::Button,
    pub outline_btn: gtk::MenuButton,
    pub fill_btn: gtk::MenuButton,
    pub color1_img: gtk::Image,
    pub color2_img: gtk::Image,
    pub active_color_slot: Rc<Cell<u8>>,
    pub custom_swatches: Vec<CustomSwatchEntry>,
    pub default_font: String,
    shapes_scroll: gtk::ScrolledWindow,
    svg_icons: Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    select_icon_entry: (gtk::Image, Rc<RefCell<String>>, u32),
    brush_rows: Vec<BrushRowEntry>,
    updating_ui: Rc<Cell<bool>>,
}

impl Ribbon {
    pub fn new(cb: RibbonCallbacks) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_vexpand(false);
        let updating_ui = Rc::new(Cell::new(false));
        let active_color_slot = Rc::new(Cell::new(1u8));
        let mut svg_icons: Vec<(gtk::Image, Rc<RefCell<String>>, u32)> = Vec::new();
        let mut brush_rows: Vec<BrushRowEntry> = Vec::new();
        let mut tool_buttons: HashMap<Tool, gtk::ToggleButton> = HashMap::new();

        let fg_hex = "#e6e6e6";

        let make_svg_image =
            |icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>, key: &str, size: u32| {
                let img = gtk::Image::from_paintable(Some(&glyph_texture(key, size, fg_hex)));
                img.set_pixel_size(size as i32);
                icons.push((img.clone(), Rc::new(RefCell::new(key.to_string())), size));
                img
            };

        let bar_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar_row.set_vexpand(false);
        bar_row.set_margin_start(2);
        bar_row.set_margin_end(2);

        // ======================= 1. SELECTION =======================
        let sel_row = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        sel_row.set_valign(gtk::Align::Center);

        // Left: Select split button (dashed square + dropdown arrow below)
        let select_col = gtk::Box::new(gtk::Orientation::Vertical, 0);
        select_col.set_valign(gtk::Align::Center);
        let select_btn = gtk::ToggleButton::new();
        select_btn.add_css_class("flat");
        select_btn.add_css_class("ribbon-icon-split");
        select_btn.set_focus_on_click(false);
        select_btn.set_tooltip_text(Some(&tr("Select")));
        let select_icon_img = make_svg_image(&mut svg_icons, "select", 19);
        let select_icon_entry = svg_icons.last().unwrap().clone();
        select_btn.set_child(Some(&select_icon_img));
        {
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            select_btn.connect_toggled(move |_| {
                if !upd.get() {
                    on_tool(Tool::Select);
                }
            });
        }
        tool_buttons.insert(Tool::Select, select_btn.clone());

        let select_opts_btn = gtk::MenuButton::new();
        select_opts_btn.set_has_frame(false);
        select_opts_btn.add_css_class("ribbon-arrow-btn");
        select_opts_btn.set_halign(gtk::Align::Center);
        select_opts_btn.set_tooltip_text(Some(&tr("Selection options")));
        select_opts_btn.set_child(Some(&make_svg_image(&mut svg_icons, "chevron_down", 10)));

        let sel_pop = make_fluent_popover();
        let sel_pop_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        sel_pop_box.set_size_request(210, -1);

        let rect_sel_btn = fluent_menu_btn(
            &mut svg_icons,
            Some("select"),
            &tr("Rectangular selection"),
            None,
        );
        let free_sel_btn = fluent_menu_btn(
            &mut svg_icons,
            Some("polygon"),
            &tr("Free-form selection"),
            None,
        );
        let mag_sel_btn = fluent_menu_btn(
            &mut svg_icons,
            Some("magnetic_lasso"),
            &tr("Magnetic lasso"),
            None,
        );
        let sel_all_btn = fluent_menu_btn(
            &mut svg_icons,
            Some("select_all"),
            &tr("Select all"),
            Some("Ctrl+A"),
        );
        let inv_sel_btn = fluent_menu_btn(
            &mut svg_icons,
            Some("invert_sel"),
            &tr("Invert selection"),
            None,
        );
        let del_sel_btn = fluent_menu_btn(
            &mut svg_icons,
            Some("trash"),
            &tr("Delete"),
            Some("Del"),
        );

        let trans_sel_active = Rc::new(Cell::new(false));
        let (trans_sel_btn, trans_sel_chk_ico) =
            fluent_menu_toggle_btn(&mut svg_icons, &tr("Transparent selection"), false);
        {
            let on_mode = cb.on_select_mode.clone();
            let p = sel_pop.clone();
            rect_sel_btn.connect_clicked(move |_| {
                p.popdown();
                on_mode(SelectionMode::Rect);
            });
        }
        {
            let on_mode = cb.on_select_mode.clone();
            let p = sel_pop.clone();
            free_sel_btn.connect_clicked(move |_| {
                p.popdown();
                on_mode(SelectionMode::FreeForm);
            });
        }
        {
            let on_mode = cb.on_select_mode.clone();
            let p = sel_pop.clone();
            mag_sel_btn.connect_clicked(move |_| {
                p.popdown();
                on_mode(SelectionMode::MagneticLasso);
            });
        }
        for (btn, act) in [
            (&sel_all_btn, "select_all"),
            (&inv_sel_btn, "invert_selection"),
            (&del_sel_btn, "delete"),
        ] {
            let a = cb.on_action.clone();
            let p = sel_pop.clone();
            btn.connect_clicked(move |_| {
                p.popdown();
                a(act);
            });
        }
        {
            let on_tr = cb.on_transparent_sel.clone();
            let flag = trans_sel_active.clone();
            let ico = trans_sel_chk_ico.clone();
            let p = sel_pop.clone();
            trans_sel_btn.connect_clicked(move |_| {
                let next = !flag.get();
                flag.set(next);
                ico.set_opacity(if next { 1.0 } else { 0.0 });
                p.popdown();
                on_tr(next);
            });
        }

        sel_pop_box.append(&rect_sel_btn);
        sel_pop_box.append(&free_sel_btn);
        sel_pop_box.append(&mag_sel_btn);
        sel_pop_box.append(&fluent_sep());
        sel_pop_box.append(&sel_all_btn);
        sel_pop_box.append(&inv_sel_btn);
        sel_pop_box.append(&del_sel_btn);
        sel_pop_box.append(&fluent_sep());
        sel_pop_box.append(&trans_sel_btn);
        sel_pop.set_child(Some(&sel_pop_box));
        select_opts_btn.set_popover(Some(&sel_pop));

        select_col.append(&select_btn);
        select_col.append(&select_opts_btn);

        // Right: Dedicated Object Select button (exact MS Paint 2026 Selection group!)
        let obj_sel_btn = gtk::Button::new();
        obj_sel_btn.add_css_class("flat");
        obj_sel_btn.add_css_class("ribbon-icon-split");
        obj_sel_btn.set_focus_on_click(false);
        obj_sel_btn.set_valign(gtk::Align::Center);
        obj_sel_btn.set_tooltip_text(Some(&tr("Object select (AI)")));
        obj_sel_btn.set_child(Some(&make_svg_image(&mut svg_icons, "object_select", 19)));
        {
            let a = cb.on_action.clone();
            obj_sel_btn.connect_clicked(move |_| a("object_select"));
        }

        sel_row.append(&select_col);
        sel_row.append(&obj_sel_btn);
        bar_row.append(&make_group(&tr("Selection"), &sel_row));

        // ======================= 2. IMAGE (compact 3×2 grid) =======================
        // Col 0: Crop (top) | Remove background (bottom — MS Paint 2026!)
        // Col 1: Rotate ▾ (top) | Flip ▾ (bottom)
        // Col 2: Resize & Skew (top) | Smart erase (bottom — user layout!)
        let img_grid = gtk::Grid::new();
        img_grid.set_row_spacing(2);
        img_grid.set_column_spacing(3);
        img_grid.set_valign(gtk::Align::Center);

        let crop_btn = gtk::Button::new();
        crop_btn.add_css_class("flat");
        crop_btn.add_css_class("ribbon-tool-btn");
        crop_btn.set_focus_on_click(false);
        crop_btn.set_sensitive(false);
        crop_btn.set_tooltip_text(Some(&tr("Crop")));
        crop_btn.set_child(Some(&make_svg_image(&mut svg_icons, "crop", 16)));
        {
            let a = cb.on_action.clone();
            crop_btn.connect_clicked(move |_| a("crop"));
        }

        let remove_bg_btn = gtk::Button::new();
        remove_bg_btn.add_css_class("flat");
        remove_bg_btn.add_css_class("ribbon-tool-btn");
        remove_bg_btn.set_focus_on_click(false);
        remove_bg_btn.set_tooltip_text(Some(&tr("Remove background")));
        remove_bg_btn.set_child(Some(&make_svg_image(&mut svg_icons, "background", 16)));
        {
            let a = cb.on_action.clone();
            remove_bg_btn.connect_clicked(move |_| a("remove_background"));
        }

        // Rotate dropdown
        let rot_btn = gtk::MenuButton::new();
        rot_btn.set_has_frame(false);
        rot_btn.add_css_class("ribbon-tool-btn");
        rot_btn.set_tooltip_text(Some(&tr("Rotate")));
        let rot_inner = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        rot_inner.append(&make_svg_image(&mut svg_icons, "rotate", 16));
        rot_inner.append(&make_svg_image(&mut svg_icons, "chevron_down", 9));
        rot_btn.set_child(Some(&rot_inner));
        let rot_pop = make_fluent_popover();
        let rot_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (lbl, act) in [
            ("Rotate clockwise 90°", "rotate90"),
            ("Rotate counterclockwise 90°", "rotate270"),
            ("Rotate 180°", "rotate180"),
        ] {
            let b = fluent_menu_btn(&mut svg_icons, Some("rotate"), &tr(lbl), None);
            let a = cb.on_action.clone();
            let p = rot_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                a(act);
            });
            rot_box.append(&b);
        }
        rot_pop.set_child(Some(&rot_box));
        rot_btn.set_popover(Some(&rot_pop));

        // Flip dropdown
        let flip_btn = gtk::MenuButton::new();
        flip_btn.set_has_frame(false);
        flip_btn.add_css_class("ribbon-tool-btn");
        flip_btn.set_tooltip_text(Some(&tr("Flip")));
        let flip_inner = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        flip_inner.append(&make_svg_image(&mut svg_icons, "flip_h", 16));
        flip_inner.append(&make_svg_image(&mut svg_icons, "chevron_down", 9));
        flip_btn.set_child(Some(&flip_inner));
        let flip_pop = make_fluent_popover();
        let flip_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (lbl, act) in [
            ("Flip horizontal", "flip_h"),
            ("Flip vertical", "flip_v"),
        ] {
            let b = fluent_menu_btn(&mut svg_icons, Some("flip_h"), &tr(lbl), None);
            let a = cb.on_action.clone();
            let p = flip_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                a(act);
            });
            flip_box.append(&b);
        }
        flip_pop.set_child(Some(&flip_box));
        flip_btn.set_popover(Some(&flip_pop));

        // Resize & Skew
        let resize_btn = gtk::Button::new();
        resize_btn.add_css_class("flat");
        resize_btn.add_css_class("ribbon-tool-btn");
        resize_btn.set_focus_on_click(false);
        resize_btn.set_tooltip_text(Some(&tr("Resize and skew")));
        resize_btn.set_child(Some(&make_svg_image(&mut svg_icons, "resize", 16)));
        {
            let a = cb.on_action.clone();
            resize_btn.connect_clicked(move |_| a("resize"));
        }

        // Smart Erase (directly below Resize as requested!)
        let smart_erase_btn = gtk::Button::new();
        smart_erase_btn.add_css_class("flat");
        smart_erase_btn.add_css_class("ribbon-tool-btn");
        smart_erase_btn.set_focus_on_click(false);
        smart_erase_btn.set_tooltip_text(Some(&tr("Smart erase (local AI)")));
        smart_erase_btn.set_child(Some(&make_svg_image(&mut svg_icons, "magic_eraser", 16)));
        {
            let a = cb.on_action.clone();
            smart_erase_btn.connect_clicked(move |_| a("smart_erase"));
        }

        img_grid.attach(&crop_btn, 0, 0, 1, 1);
        img_grid.attach(&remove_bg_btn, 0, 1, 1, 1);
        img_grid.attach(&rot_btn, 1, 0, 1, 1);
        img_grid.attach(&flip_btn, 1, 1, 1, 1);
        img_grid.attach(&resize_btn, 2, 0, 1, 1);
        img_grid.attach(&smart_erase_btn, 2, 1, 1, 1);
        bar_row.append(&make_group(&tr("Image"), &img_grid));

        // ======================= 3. TOOLS (compact 3×2 colorful Fluent icons) =======================
        let tools_grid = gtk::Grid::new();
        tools_grid.set_row_spacing(2);
        tools_grid.set_column_spacing(3);
        tools_grid.set_valign(gtk::Align::Center);
        let tools_spec = [
            (Tool::Pencil, "pencil", "Pencil", 0, 0),
            (Tool::Bucket, "bucket", "Bucket", 1, 0),
            (Tool::Text, "text", "Text", 2, 0),
            (Tool::Eraser, "eraser", "Eraser", 0, 1),
            (Tool::Picker, "picker", "Picker", 1, 1),
            (Tool::Magnifier, "magnifier", "Magnifier", 2, 1),
        ];
        for (tool, icon_key, tip, col, row) in tools_spec {
            let b = gtk::ToggleButton::new();
            b.add_css_class("flat");
            b.add_css_class("ribbon-tool-btn");
            b.set_focus_on_click(false);
            b.set_tooltip_text(Some(&tr(tip)));
            b.set_child(Some(&make_svg_image(&mut svg_icons, icon_key, 17)));
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            b.connect_toggled(move |_| {
                if !upd.get() {
                    on_tool(tool);
                }
            });
            if tool == Tool::Bucket {
                let tol_pop = make_fluent_popover();
                let tol_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
                for (lbl, val) in [
                    (tr("Exact (0%)"), 0u8),
                    ("15%".to_string(), 15),
                    (tr("Default (22%)"), 22),
                    ("40%".to_string(), 40),
                    ("65%".to_string(), 65),
                    ("85%".to_string(), 85),
                ] {
                    let mb = fluent_menu_btn(&mut svg_icons, Some("bucket"), &lbl, None);
                    let on_tol = cb.on_fill_tolerance.clone();
                    let p = tol_pop.clone();
                    mb.connect_clicked(move |_| {
                        p.popdown();
                        on_tol(val);
                    });
                    tol_box.append(&mb);
                }
                tol_pop.set_child(Some(&tol_box));
                tol_pop.set_parent(&b);
                let pop_destroy = tol_pop.clone();
                b.connect_destroy(move |_| pop_destroy.unparent());
                let rclick = gtk::GestureClick::new();
                rclick.set_button(3);
                rclick.connect_pressed(move |_, _, _, _| tol_pop.popup());
                b.add_controller(rclick);
            }
            if tool == Tool::Eraser {
                let er_pop = make_fluent_popover();
                let er_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
                for (lbl, shape) in [
                    ("Round", EraserShape::Round),
                    ("Square", EraserShape::Square),
                ] {
                    let mb = fluent_menu_btn(&mut svg_icons, Some("eraser"), &tr(lbl), None);
                    let on_er = cb.on_eraser_shape.clone();
                    let p = er_pop.clone();
                    mb.connect_clicked(move |_| {
                        p.popdown();
                        on_er(shape);
                    });
                    er_box.append(&mb);
                }
                er_pop.set_child(Some(&er_box));
                er_pop.set_parent(&b);
                let pop_destroy = er_pop.clone();
                b.connect_destroy(move |_| pop_destroy.unparent());
                let rclick = gtk::GestureClick::new();
                rclick.set_button(3);
                rclick.connect_pressed(move |_, _, _, _| er_pop.popup());
                b.add_controller(rclick);
            }
            tool_buttons.insert(tool, b.clone());
            tools_grid.attach(&b, col, row, 1, 1);
        }
        bar_row.append(&make_group(&tr("Tools"), &tools_grid));

        // ======================= 4. BRUSHES (vertical icon + wavy stroke previews) =======================
        let brush_col = gtk::Box::new(gtk::Orientation::Vertical, 0);
        brush_col.set_valign(gtk::Align::Center);
        let brush_btn = gtk::ToggleButton::new();
        brush_btn.add_css_class("flat");
        brush_btn.add_css_class("ribbon-icon-split");
        brush_btn.set_focus_on_click(false);
        brush_btn.set_tooltip_text(Some(&tr("Brushes")));
        let brush_icon = make_svg_image(&mut svg_icons, "brush_v", 20);
        brush_btn.set_child(Some(&brush_icon));
        {
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            brush_btn.connect_toggled(move |_| {
                if !upd.get() {
                    on_tool(Tool::Brush);
                }
            });
        }
        tool_buttons.insert(Tool::Brush, brush_btn.clone());

        let brush_drop = gtk::MenuButton::new();
        brush_drop.set_has_frame(false);
        brush_drop.add_css_class("ribbon-arrow-btn");
        brush_drop.set_halign(gtk::Align::Center);
        brush_drop.set_tooltip_text(Some(&tr("Brush style")));
        brush_drop.set_child(Some(&make_svg_image(&mut svg_icons, "chevron_down", 10)));
        let brush_pop = make_fluent_popover();
        let brush_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        brush_box.set_size_request(290, -1);
        for style in BrushStyle::ALL {
            let b = gtk::Button::new();
            b.add_css_class("flat");
            b.add_css_class("brush-menu-item");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);

            // Windows 11 active blue vertical indicator pill on the left edge
            let indicator = gtk::Box::new(gtk::Orientation::Vertical, 0);
            indicator.add_css_class("brush-active-pill");
            indicator.set_valign(gtk::Align::Center);
            indicator.set_opacity(if style == BrushStyle::Round { 1.0 } else { 0.0 });

            let lbl = gtk::Label::new(Some(&tr(style.label_key())));
            lbl.set_xalign(0.0);
            lbl.set_hexpand(true);

            // Large 104×28 real-engine wavy stroke preview (1:1 with MS Paint 2026!)
            let tex = brush_preview_texture(style, 104, 28, fg_hex);
            let prev = gtk::Picture::for_paintable(&tex);
            prev.set_size_request(104, 28);
            prev.set_can_shrink(false);
            prev.set_content_fit(gtk::ContentFit::Contain);
            prev.set_valign(gtk::Align::Center);

            row.append(&indicator);
            row.append(&lbl);
            row.append(&prev);
            b.set_child(Some(&row));

            if style == BrushStyle::Round {
                b.add_css_class("brush-menu-item-active");
            }
            brush_rows.push((b.clone(), indicator, prev, style));

            let on_b = cb.on_brush_style.clone();
            let p = brush_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                on_b(style);
            });
            brush_box.append(&b);
        }
        brush_pop.set_child(Some(&brush_box));
        brush_drop.set_popover(Some(&brush_pop));
        brush_col.append(&brush_btn);
        brush_col.append(&brush_drop);
        bar_row.append(&make_group(&tr("Brushes"), &brush_col));

        // ======================= 5. SHAPES (authentic 6×3 inline gallery + Outline/Fill) =======================
        let shapes_row = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        shapes_row.set_valign(gtk::Align::Center);

        let shapes_grid = gtk::Grid::new();
        shapes_grid.set_row_spacing(1);
        shapes_grid.set_column_spacing(2);
        for (i, kind) in ShapeKind::ALL.iter().enumerate() {
            let b = gtk::ToggleButton::new();
            b.add_css_class("flat");
            b.add_css_class("shape-mini-btn");
            b.set_focus_on_click(false);
            b.set_tooltip_text(Some(&tr(kind.label_key())));
            b.set_child(Some(&make_svg_image(&mut svg_icons, kind.icon_key(), 13)));
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            let k = *kind;
            b.connect_toggled(move |_| {
                if !upd.get() {
                    on_tool(Tool::Shape(k));
                }
            });
            tool_buttons.insert(Tool::Shape(*kind), b.clone());
            shapes_grid.attach(&b, (i % 6) as i32, (i / 6) as i32, 1, 1);
        }

        let shapes_scroll = gtk::ScrolledWindow::new();
        shapes_scroll.add_css_class("shapes-gallery-box");
        shapes_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        shapes_scroll.set_vscrollbar_policy(gtk::PolicyType::Automatic);
        shapes_scroll.set_min_content_width(156);
        shapes_scroll.set_max_content_width(156);
        shapes_scroll.set_min_content_height(64);
        shapes_scroll.set_max_content_height(64);
        shapes_scroll.set_child(Some(&shapes_grid));
        shapes_row.append(&shapes_scroll);

        // Stacked Outline ▾ and Fill ▾ controls right next to the shapes box (exact MS Paint 2026!)
        let style_col = gtk::Box::new(gtk::Orientation::Vertical, 2);
        style_col.set_valign(gtk::Align::Center);

        let outline_btn = gtk::MenuButton::new();
        outline_btn.set_has_frame(false);
        outline_btn.add_css_class("ribbon-small-btn");
        outline_btn.set_tooltip_text(Some(&tr("Outline")));
        let out_in = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        out_in.append(&make_svg_image(&mut svg_icons, "outline", 14));
        out_in.append(&make_svg_image(&mut svg_icons, "chevron_down", 9));
        outline_btn.set_child(Some(&out_in));
        let out_pop = make_fluent_popover();
        let out_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for style in OutlineStyle::ALL {
            let b = fluent_menu_btn(&mut svg_icons, None, &tr(style.label_key()), None);
            let on_o = cb.on_outline.clone();
            let p = out_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                on_o(style);
            });
            out_box.append(&b);
        }
        out_pop.set_child(Some(&out_box));
        outline_btn.set_popover(Some(&out_pop));

        let fill_btn = gtk::MenuButton::new();
        fill_btn.set_has_frame(false);
        fill_btn.add_css_class("ribbon-small-btn");
        fill_btn.set_tooltip_text(Some(&tr("Fill")));
        let fill_in = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        fill_in.append(&make_svg_image(&mut svg_icons, "fill", 14));
        fill_in.append(&make_svg_image(&mut svg_icons, "chevron_down", 9));
        fill_btn.set_child(Some(&fill_in));
        let fill_pop = make_fluent_popover();
        let fill_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for style in FillStyle::ALL {
            let b = fluent_menu_btn(&mut svg_icons, None, &tr(style.label_key()), None);
            let on_f = cb.on_fill.clone();
            let p = fill_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                on_f(style);
            });
            fill_box.append(&b);
        }
        fill_pop.set_child(Some(&fill_box));
        fill_btn.set_popover(Some(&fill_pop));

        style_col.append(&outline_btn);
        style_col.append(&fill_btn);
        shapes_row.append(&style_col);
        bar_row.append(&make_group(&tr("Shapes"), &shapes_row));

        // ======================= 6. COLORS (compact circular MS Paint 2026 palette) =======================
        let colors_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        colors_row.set_valign(gtk::Align::Center);

        let slots_col = gtk::Box::new(gtk::Orientation::Vertical, 3);
        slots_col.set_valign(gtk::Align::Center);

        let c1_btn = gtk::ToggleButton::new();
        c1_btn.add_css_class("flat");
        c1_btn.add_css_class("color-circle-slot");
        c1_btn.set_focus_on_click(false);
        c1_btn.set_active(true);
        c1_btn.set_tooltip_text(Some(&tr("Color 1")));
        let color1_img = gtk::Image::from_paintable(Some(&circle_swatch_texture(Rgba::BLACK, 20)));
        color1_img.set_pixel_size(20);
        c1_btn.set_child(Some(&color1_img));

        let c2_btn = gtk::ToggleButton::new();
        c2_btn.add_css_class("flat");
        c2_btn.add_css_class("color-circle-slot");
        c2_btn.set_focus_on_click(false);
        c2_btn.set_group(Some(&c1_btn));
        c2_btn.set_tooltip_text(Some(&tr("Color 2")));
        let color2_img = gtk::Image::from_paintable(Some(&circle_swatch_texture(Rgba::WHITE, 20)));
        color2_img.set_pixel_size(20);
        c2_btn.set_child(Some(&color2_img));

        {
            let slot = active_color_slot.clone();
            c1_btn.connect_toggled(move |b| {
                if b.is_active() {
                    slot.set(1);
                }
            });
        }
        {
            let slot = active_color_slot.clone();
            c2_btn.connect_toggled(move |b| {
                if b.is_active() {
                    slot.set(2);
                }
            });
        }

        // Double-click Color 1 / Color 2 to open Edit Colors
        for (btn, sec) in [(&c1_btn, false), (&c2_btn, true)] {
            let dbl = gtk::GestureClick::new();
            dbl.set_button(1);
            let on_ed = cb.on_edit_color.clone();
            dbl.connect_pressed(move |_, n_press, _, _| {
                if n_press == 2 {
                    on_ed(sec);
                }
            });
            btn.add_controller(dbl);
        }

        slots_col.append(&c1_btn);
        slots_col.append(&c2_btn);
        colors_row.append(&slots_col);

        // 10×3 compact circular swatch grid (15px circles!)
        let sw_grid = gtk::Grid::new();
        sw_grid.set_row_spacing(2);
        sw_grid.set_column_spacing(2);
        sw_grid.set_valign(gtk::Align::Center);
        for (i, &col) in DEFAULT_PALETTE.iter().enumerate() {
            let b = make_circle_swatch_btn(
                col,
                active_color_slot.clone(),
                cb.on_color.clone(),
            );
            sw_grid.attach(&b, (i % 10) as i32, (i / 10) as i32, 1, 1);
        }

        // Row 2, Col 0: quick transparent circle swatch
        let tr_btn = make_circle_swatch_btn(
            Rgba::TRANSPARENT,
            active_color_slot.clone(),
            cb.on_color.clone(),
        );
        tr_btn.set_tooltip_text(Some(&tr("Transparent (Alpha 0)")));
        sw_grid.attach(&tr_btn, 0, 2, 1, 1);

        // Row 2, Col 1..9: 9 custom empty circular color slots
        let mut custom_swatches: Vec<CustomSwatchEntry> = Vec::with_capacity(9);
        for i in 1..10 {
            let cell = Rc::new(Cell::new(None::<Rgba>));
            let b = gtk::Button::new();
            b.add_css_class("flat");
            b.add_css_class("swatch-circle-btn");
            b.set_focus_on_click(false);
            let img = gtk::Image::from_paintable(Some(&empty_circle_swatch_texture(15)));
            img.set_pixel_size(15);
            b.set_child(Some(&img));
            {
                let c = cell.clone();
                let slot = active_color_slot.clone();
                let on_col = cb.on_color.clone();
                let on_ed = cb.on_edit_color.clone();
                b.connect_clicked(move |_| {
                    let sec = slot.get() == 2;
                    if let Some(rgba) = c.get() {
                        on_col(rgba, sec);
                    } else {
                        on_ed(sec);
                    }
                });
            }
            {
                let rclick = gtk::GestureClick::new();
                rclick.set_button(3);
                let c = cell.clone();
                let on_col = cb.on_color.clone();
                rclick.connect_pressed(move |_, _, _, _| {
                    if let Some(rgba) = c.get() {
                        on_col(rgba, true);
                    }
                });
                b.add_controller(rclick);
            }
            sw_grid.attach(&b, i, 2, 1, 1);
            custom_swatches.push((b, img, cell));
        }
        colors_row.append(&sw_grid);

        // Rainbow Color Wheel + badge button
        let edit_col_btn = gtk::Button::new();
        edit_col_btn.add_css_class("flat");
        edit_col_btn.add_css_class("ribbon-icon-split");
        edit_col_btn.set_focus_on_click(false);
        edit_col_btn.set_valign(gtk::Align::Center);
        edit_col_btn.set_tooltip_text(Some(&tr("Edit colors")));
        edit_col_btn.set_child(Some(&make_svg_image(&mut svg_icons, "colors", 22)));
        {
            let slot = active_color_slot.clone();
            let on_ed = cb.on_edit_color.clone();
            edit_col_btn.connect_clicked(move |_| on_ed(slot.get() == 2));
        }
        colors_row.append(&edit_col_btn);
        bar_row.append(&make_group(&tr("Colors"), &colors_row));

        // ======================= 7. AI HUB (Copilot slot — Local ONNX + External/MCP) =======================
        let ai_btn = gtk::MenuButton::new();
        ai_btn.set_has_frame(false);
        ai_btn.add_css_class("fluent-ai-btn");
        ai_btn.set_valign(gtk::Align::Center);
        ai_btn.set_tooltip_text(Some(&tr("AI Hub")));
        let ai_inner = gtk::Box::new(gtk::Orientation::Vertical, 1);
        ai_inner.set_halign(gtk::Align::Center);
        ai_inner.append(&make_svg_image(&mut svg_icons, "ai_spark", 20));
        ai_inner.append(&make_svg_image(&mut svg_icons, "chevron_down", 9));
        ai_btn.set_child(Some(&ai_inner));

        let ai_pop = make_fluent_popover();
        let ai_pop_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        ai_pop_box.set_size_request(218, -1);

        let local_hdr = gtk::Label::new(Some(&tr("Local tools")));
        local_hdr.set_xalign(0.0);
        local_hdr.add_css_class("fluent-menu-header");
        ai_pop_box.append(&local_hdr);

        for (icon_key, lbl, act) in [
            ("background", "Remove background", "remove_background"),
            ("object_select", "Object select (AI)", "object_select"),
            ("magic_eraser", "Smart erase", "smart_erase"),
        ] {
            let b = fluent_menu_btn(&mut svg_icons, Some(icon_key), &tr(lbl), None);
            let a = cb.on_action.clone();
            let p = ai_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                a(act);
            });
            ai_pop_box.append(&b);
        }
        ai_pop_box.append(&fluent_sep());
        let hub_btn = fluent_menu_btn(&mut svg_icons, Some("settings"), &tr("AI Hub…"), None);
        {
            let a = cb.on_action.clone();
            let p = ai_pop.clone();
            hub_btn.connect_clicked(move |_| {
                p.popdown();
                a("ai_models");
            });
        }
        ai_pop_box.append(&hub_btn);
        ai_pop.set_child(Some(&ai_pop_box));
        ai_btn.set_popover(Some(&ai_pop));
        bar_row.append(&make_group(&tr("AI"), &ai_btn));

        // ======================= 8. LAYERS =======================
        let layers_btn = gtk::ToggleButton::new();
        layers_btn.add_css_class("flat");
        layers_btn.add_css_class("fluent-layers-btn");
        layers_btn.set_focus_on_click(false);
        layers_btn.set_valign(gtk::Align::Center);
        layers_btn.set_tooltip_text(Some(&format!("{} (Ctrl+Shift+L)", tr("Layers"))));
        layers_btn.set_child(Some(&make_svg_image(&mut svg_icons, "layers", 19)));
        {
            let on_l = cb.on_layers_toggled.clone();
            layers_btn.connect_toggled(move |tb| on_l(tb.is_active()));
        }
        bar_row.append(&make_group(&tr("Layers"), &layers_btn));

        // Expanding spacer + tiny right-edge Auto-Hide Toolbar chevron (˅) like MS Paint 2026!
        let end_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        end_spacer.set_hexpand(true);
        bar_row.append(&end_spacer);

        let collapse_btn = gtk::Button::new();
        collapse_btn.add_css_class("flat");
        collapse_btn.add_css_class("ribbon-collapse-btn");
        collapse_btn.set_focus_on_click(false);
        collapse_btn.set_valign(gtk::Align::End);
        collapse_btn.set_margin_bottom(3);
        collapse_btn.set_margin_end(4);
        collapse_btn.set_tooltip_text(Some(&tr("Automatically hide toolbar")));
        collapse_btn.set_child(Some(&make_svg_image(&mut svg_icons, "chevron_up", 11)));
        {
            let on_hide = cb.on_toggle_auto_hide.clone();
            collapse_btn.connect_clicked(move |_| on_hide());
        }
        bar_row.append(&collapse_btn);

        let ribbon_strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        ribbon_strip.add_css_class("ribbon-bar");
        ribbon_strip.set_vexpand(false);
        ribbon_strip.append(&bar_row);
        root.append(&ribbon_strip);

        // ======================= FLOATING CONTEXTUAL TEXT PILL =======================
        // Mounted directly over the canvas in `window.rs` (just like MS Paint 2026 `v2/f_060.png`!)
        let (text_pill, default_font) =
            build_floating_text_pill(&mut svg_icons, cb.on_text_style_changed.clone());

        Self {
            root,
            text_pill,
            layers_btn,
            tool_buttons,
            crop_btn,
            outline_btn,
            fill_btn,
            color1_img,
            color2_img,
            active_color_slot,
            custom_swatches,
            default_font,
            shapes_scroll,
            svg_icons,
            select_icon_entry,
            brush_rows,
            updating_ui,
        }
    }

    pub fn sync_selection_mode(&self, mode: SelectionMode, scale_factor: f32) {
        let key = match mode {
            SelectionMode::Rect => "select",
            SelectionMode::FreeForm => "polygon",
            SelectionMode::MagneticLasso => "magnetic_lasso",
        };
        if self.select_icon_entry.1.borrow().as_str() == key {
            return;
        }
        *self.select_icon_entry.1.borrow_mut() = key.to_string();
        let dark = is_dark_theme(&self.root);
        let fg = if dark { "#e6e6e6" } else { "#242424" };
        let scaled = ((self.select_icon_entry.2 as f32) * scale_factor)
            .round()
            .max(12.0) as u32;
        self.select_icon_entry
            .0
            .set_paintable(Some(&glyph_texture(key, scaled, fg)));
        self.select_icon_entry.0.set_pixel_size(scaled as i32);
    }

    pub fn refresh_icons(&self, scale_factor: f32) {
        let dark = is_dark_theme(&self.root);
        let fg = if dark { "#e6e6e6" } else { "#242424" };
        for (img, key, base_size) in &self.svg_icons {
            let scaled = ((*base_size as f32) * scale_factor).round().max(9.0) as u32;
            img.set_paintable(Some(&glyph_texture(&key.borrow(), scaled, fg)));
            img.set_pixel_size(scaled as i32);
        }
        // Keep all 3 rows × 6 columns of Shapes unclipped across Default / Medium / Large UI scales
        let sw = (156.0 * scale_factor).round() as i32;
        let sh = (64.0 * scale_factor).round() as i32;
        self.shapes_scroll.set_min_content_width(sw);
        self.shapes_scroll.set_max_content_width(sw);
        self.shapes_scroll.set_min_content_height(sh);
        self.shapes_scroll.set_max_content_height(sh);
        for (_, _, pic, style) in &self.brush_rows {
            let tex = brush_preview_texture(*style, 104, 28, fg);
            pic.set_paintable(Some(&tex));
        }
    }

    pub fn sync_tool(&self, tool: Tool, brush: BrushStyle, has_selection: bool) {
        self.updating_ui.set(true);
        for (&t, btn) in &self.tool_buttons {
            let want = t == tool;
            if btn.is_active() != want {
                btn.set_active(want);
            }
        }
        for (btn, indicator, _, style) in &self.brush_rows {
            let active = *style == brush;
            indicator.set_opacity(if active { 1.0 } else { 0.0 });
            if active {
                btn.add_css_class("brush-menu-item-active");
            } else {
                btn.remove_css_class("brush-menu-item-active");
            }
        }
        let is_shape = matches!(tool, Tool::Shape(_));
        self.outline_btn.set_sensitive(is_shape);
        self.fill_btn
            .set_sensitive(is_shape || tool == Tool::Bucket);
        self.crop_btn.set_sensitive(has_selection);
        self.text_pill.set_visible(tool == Tool::Text);
        self.updating_ui.set(false);
    }

    pub fn sync_colors(&self, primary: Rgba, secondary: Rgba) {
        self.color1_img
            .set_paintable(Some(&circle_swatch_texture(primary, 20)));
        self.color2_img
            .set_paintable(Some(&circle_swatch_texture(secondary, 20)));
    }

    pub fn add_custom_color(&self, color: Rgba) {
        for (btn, img, cell) in &self.custom_swatches {
            if cell.get() == Some(color) {
                return;
            }
            if cell.get().is_none() {
                cell.set(Some(color));
                img.set_paintable(Some(&circle_swatch_texture(color, 15)));
                btn.set_tooltip_text(Some(&color.to_hex()));
                return;
            }
        }
        if let Some((btn, img, cell)) = self.custom_swatches.first() {
            cell.set(Some(color));
            img.set_paintable(Some(&circle_swatch_texture(color, 15)));
            btn.set_tooltip_text(Some(&color.to_hex()));
        }
    }
}

/// Builds the floating Windows 11 2026 Text Formatting Pill (`[Font ▾] [Size] | [B][I][U][S] | [L][C][R] | [☑ Background fill]`).
fn build_floating_text_pill(
    svg_icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    on_text_style_changed: Rc<dyn Fn(TextStyle)>,
) -> (gtk::Box, String) {
    let pill = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    pill.add_css_class("text-floating-pill");
    pill.set_halign(gtk::Align::Center);
    pill.set_valign(gtk::Align::Start);
    pill.set_visible(false);

    let font_families = list_system_font_families();
    let default_font_idx = pick_default_sans_font(&font_families);
    let default_font = font_families
        .get(default_font_idx)
        .cloned()
        .unwrap_or_else(|| "Sans".to_string());
    let font_refs: Vec<&str> = font_families.iter().map(|s| s.as_str()).collect();
    let font_drop = gtk::DropDown::from_strings(&font_refs);
    font_drop.set_selected(default_font_idx as u32);
    font_drop.set_size_request(146, -1);

    let font_size = gtk::SpinButton::with_range(6.0, 200.0, 1.0);
    font_size.set_value(18.0);
    font_size.set_width_chars(3);

    let bold_btn = gtk::ToggleButton::with_label("B");
    bold_btn.add_css_class("flat");
    bold_btn.add_css_class("ribbon-small-btn");
    bold_btn.set_focus_on_click(false);
    bold_btn.set_tooltip_text(Some(&tr("Bold")));

    let italic_btn = gtk::ToggleButton::with_label("I");
    italic_btn.add_css_class("flat");
    italic_btn.add_css_class("ribbon-small-btn");
    italic_btn.set_focus_on_click(false);
    italic_btn.set_tooltip_text(Some(&tr("Italic")));

    let under_btn = gtk::ToggleButton::with_label("U");
    under_btn.add_css_class("flat");
    under_btn.add_css_class("ribbon-small-btn");
    under_btn.set_focus_on_click(false);
    under_btn.set_tooltip_text(Some(&tr("Underline")));

    let strike_btn = gtk::ToggleButton::with_label("S");
    strike_btn.add_css_class("flat");
    strike_btn.add_css_class("ribbon-small-btn");
    strike_btn.set_focus_on_click(false);
    strike_btn.set_tooltip_text(Some(&tr("Strikethrough")));

    let make_ico = |icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>, key: &str| {
        let img = gtk::Image::from_paintable(Some(&glyph_texture(key, 14, "#e6e6e6")));
        img.set_pixel_size(14);
        icons.push((img.clone(), Rc::new(RefCell::new(key.to_string())), 14));
        img
    };

    let align_left_btn = gtk::ToggleButton::new();
    align_left_btn.add_css_class("flat");
    align_left_btn.add_css_class("ribbon-small-btn");
    align_left_btn.set_focus_on_click(false);
    align_left_btn.set_active(true);
    align_left_btn.set_tooltip_text(Some(&tr("Align left")));
    align_left_btn.set_child(Some(&make_ico(svg_icons, "align_left")));

    let align_center_btn = gtk::ToggleButton::new();
    align_center_btn.add_css_class("flat");
    align_center_btn.add_css_class("ribbon-small-btn");
    align_center_btn.set_focus_on_click(false);
    align_center_btn.set_group(Some(&align_left_btn));
    align_center_btn.set_tooltip_text(Some(&tr("Align center")));
    align_center_btn.set_child(Some(&make_ico(svg_icons, "align_center")));

    let align_right_btn = gtk::ToggleButton::new();
    align_right_btn.add_css_class("flat");
    align_right_btn.add_css_class("ribbon-small-btn");
    align_right_btn.set_focus_on_click(false);
    align_right_btn.set_group(Some(&align_left_btn));
    align_right_btn.set_tooltip_text(Some(&tr("Align right")));
    align_right_btn.set_child(Some(&make_ico(svg_icons, "align_right")));

    let bg_fill_chk = gtk::CheckButton::with_label(&tr("Background fill"));
    bg_fill_chk.set_active(false);
    bg_fill_chk.set_focus_on_click(false);

    let text_style_state = Rc::new(RefCell::new(TextStyle {
        family: default_font.clone(),
        ..TextStyle::default()
    }));
    let emit_style = {
        let st = text_style_state.clone();
        let fams = Rc::new(font_families);
        let fd = font_drop.clone();
        let fs = font_size.clone();
        let bb = bold_btn.clone();
        let ib = italic_btn.clone();
        let ub = under_btn.clone();
        let sb = strike_btn.clone();
        let al_c = align_center_btn.clone();
        let al_r = align_right_btn.clone();
        let bgc = bg_fill_chk.clone();
        Rc::new(move || {
            let mut s = st.borrow_mut();
            s.family = fams
                .get(fd.selected() as usize)
                .cloned()
                .unwrap_or_else(|| "Sans".to_string());
            s.size_pt = fs.value().round() as i32;
            s.bold = bb.is_active();
            s.italic = ib.is_active();
            s.underline = ub.is_active();
            s.strikethrough = sb.is_active();
            s.align = if al_c.is_active() {
                TextAlign::Center
            } else if al_r.is_active() {
                TextAlign::Right
            } else {
                TextAlign::Left
            };
            s.opaque_bg = bgc.is_active();
            let snapshot = s.clone();
            drop(s);
            on_text_style_changed(snapshot);
        })
    };

    {
        let e = emit_style.clone();
        font_drop.connect_selected_notify(move |_| e());
    }
    {
        let e = emit_style.clone();
        font_size.connect_value_changed(move |_| e());
    }
    for tb in [&bold_btn, &italic_btn, &under_btn, &strike_btn] {
        let e = emit_style.clone();
        tb.connect_toggled(move |_| e());
    }
    for tb in [&align_left_btn, &align_center_btn, &align_right_btn] {
        let e = emit_style.clone();
        tb.connect_toggled(move |b| {
            if b.is_active() {
                e();
            }
        });
    }
    {
        let e = emit_style.clone();
        bg_fill_chk.connect_toggled(move |_| e());
    }

    let make_vsep = || {
        let s = gtk::Separator::new(gtk::Orientation::Vertical);
        s.set_margin_top(3);
        s.set_margin_bottom(3);
        s
    };

    pill.append(&font_drop);
    pill.append(&font_size);
    pill.append(&make_vsep());
    pill.append(&bold_btn);
    pill.append(&italic_btn);
    pill.append(&under_btn);
    pill.append(&strike_btn);
    pill.append(&make_vsep());
    pill.append(&align_left_btn);
    pill.append(&align_center_btn);
    pill.append(&align_right_btn);
    pill.append(&make_vsep());
    pill.append(&bg_fill_chk);

    (pill, default_font)
}

fn make_fluent_popover() -> gtk::Popover {
    let pop = gtk::Popover::new();
    pop.set_has_arrow(false);
    pop.add_css_class("fluent-menu");
    pop
}

fn fluent_sep() -> gtk::Separator {
    let s = gtk::Separator::new(gtk::Orientation::Horizontal);
    s.add_css_class("fluent-menu-sep");
    s
}

fn fluent_menu_btn(
    svg_icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    icon_key: Option<&str>,
    label: &str,
    shortcut: Option<&str>,
) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("flat");
    b.add_css_class("fluent-menu-item");
    b.set_halign(gtk::Align::Fill);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    if let Some(key) = icon_key {
        let img = gtk::Image::from_paintable(Some(&glyph_texture(key, 15, "#e6e6e6")));
        img.set_pixel_size(15);
        svg_icons.push((img.clone(), Rc::new(RefCell::new(key.to_string())), 15));
        row.append(&img);
    }
    let lbl = gtk::Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    row.append(&lbl);
    if let Some(sc) = shortcut {
        let s = gtk::Label::new(Some(sc));
        s.add_css_class("fluent-menu-shortcut");
        row.append(&s);
    }
    b.set_child(Some(&row));
    b
}

fn fluent_menu_toggle_btn(
    svg_icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    label: &str,
    active: bool,
) -> (gtk::Button, gtk::Image) {
    let b = gtk::Button::new();
    b.add_css_class("flat");
    b.add_css_class("fluent-menu-item");
    b.set_halign(gtk::Align::Fill);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let chk = gtk::Image::from_paintable(Some(&glyph_texture("check", 14, "#e6e6e6")));
    chk.set_pixel_size(14);
    chk.set_opacity(if active { 1.0 } else { 0.0 });
    svg_icons.push((chk.clone(), Rc::new(RefCell::new("check".to_string())), 14));
    row.append(&chk);
    let lbl = gtk::Label::new(Some(label));
    lbl.set_xalign(0.0);
    lbl.set_hexpand(true);
    row.append(&lbl);
    b.set_child(Some(&row));
    (b, chk)
}

fn make_group(title: &str, content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let g = gtk::Box::new(gtk::Orientation::Vertical, 0);
    g.add_css_class("ribbon-group");
    g.set_vexpand(false);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top.set_vexpand(true);
    top.set_halign(gtk::Align::Center);
    top.set_valign(gtk::Align::Center);
    top.append(content);
    let cap = gtk::Label::new(Some(title));
    cap.add_css_class("ribbon-group-caption");
    cap.set_halign(gtk::Align::Center);
    g.append(&top);
    g.append(&cap);
    g
}

fn make_circle_swatch_btn(
    color: Rgba,
    active_slot: Rc<Cell<u8>>,
    on_color: Rc<dyn Fn(Rgba, bool)>,
) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("flat");
    b.add_css_class("swatch-circle-btn");
    b.set_focus_on_click(false);
    b.set_tooltip_text(Some(&color.to_hex()));
    let img = gtk::Image::from_paintable(Some(&circle_swatch_texture(color, 15)));
    img.set_pixel_size(15);
    b.set_child(Some(&img));

    {
        let on_c = on_color.clone();
        b.connect_clicked(move |_| on_c(color, active_slot.get() == 2));
    }
    {
        let rclick = gtk::GestureClick::new();
        rclick.set_button(3);
        rclick.connect_pressed(move |_, _, _, _| on_color(color, true));
        b.add_controller(rclick);
    }
    b
}

fn list_system_font_families() -> Vec<String> {
    let font_map = pangocairo::FontMap::default();
    let mut names: Vec<String> = font_map
        .list_families()
        .into_iter()
        .map(|f| f.name().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    names.sort_by_key(|a| a.to_lowercase());
    names.dedup();
    if names.is_empty() {
        names.push("Sans".to_string());
    }
    names
}

fn pick_default_sans_font(families: &[String]) -> usize {
    for pref in [
        "Segoe UI",
        "Calibri",
        "Sans",
        "Adwaita Sans",
        "Noto Sans",
        "DejaVu Sans",
        "Liberation Sans",
        "Ubuntu",
        "Cantarell",
    ] {
        if let Some(pos) = families.iter().position(|f| f.eq_ignore_ascii_case(pref)) {
            return pos;
        }
    }
    0
}
