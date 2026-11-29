use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use paint_core::color::DEFAULT_PALETTE;
use paint_core::i18n::tr;
use paint_core::{
    BrushStyle, EraserShape, FillStyle, OutlineStyle, Rgba, SelectionMode, ShapeKind, Tool,
};

use crate::canvas_widget::{TextAlign, TextStyle};
use crate::icons::{circle_swatch_texture, empty_circle_swatch_texture, glyph_texture};
use crate::theme::is_dark_theme;

/// Callbacks emitted by the Windows 11 Fluent toolbar to the main window.
pub struct RibbonCallbacks {
    pub on_tool: Rc<dyn Fn(Tool)>,
    pub on_brush_style: Rc<dyn Fn(BrushStyle)>,
    pub on_eraser_shape: Rc<dyn Fn(EraserShape)>,
    pub on_width: Rc<dyn Fn(u32)>,
    pub on_hardness: Rc<dyn Fn(u8)>,
    pub on_opacity: Rc<dyn Fn(u8)>,
    pub on_outline: Rc<dyn Fn(OutlineStyle)>,
    pub on_fill: Rc<dyn Fn(FillStyle)>,
    pub on_color: Rc<dyn Fn(Rgba, bool)>,
    pub on_edit_color: Rc<dyn Fn(bool)>,
    pub on_action: Rc<dyn Fn(&'static str)>,
    pub on_select_mode: Rc<dyn Fn(SelectionMode)>,
    pub on_transparent_sel: Rc<dyn Fn(bool)>,
    pub on_layers_toggled: Rc<dyn Fn(bool)>,
    pub on_text_style_changed: Rc<dyn Fn(TextStyle)>,
}

type CustomSwatchEntry = (gtk::Button, gtk::Image, Rc<Cell<Option<Rgba>>>);

/// Streamlined Windows 11 MS Paint Fluent toolbar:
/// Selection | Image | Tools | Brushes | Shapes | Size | Colors (circular!) | Layers (+ contextual Text/Shape options).
pub struct Ribbon {
    pub root: gtk::Box,
    pub layers_btn: gtk::ToggleButton,
    pub text_controls: gtk::Box,
    pub shape_style_controls: gtk::Box,
    pub tool_buttons: HashMap<Tool, gtk::ToggleButton>,
    pub brush_icon: gtk::Image,
    pub shapes_btn: gtk::MenuButton,
    pub crop_btn: gtk::Button,
    pub outline_btn: gtk::MenuButton,
    pub fill_btn: gtk::MenuButton,
    pub size_btn: gtk::MenuButton,
    pub size_scale: gtk::Scale,
    pub size_spin: gtk::SpinButton,
    pub color1_img: gtk::Image,
    pub color2_img: gtk::Image,
    pub active_color_slot: Rc<Cell<u8>>,
    pub custom_swatches: Vec<CustomSwatchEntry>,
    pub default_font: String,
    svg_icons: Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    updating_ui: Rc<Cell<bool>>,
}

impl Ribbon {
    pub fn new(cb: RibbonCallbacks) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_vexpand(false);
        let updating_ui = Rc::new(Cell::new(false));
        let active_color_slot = Rc::new(Cell::new(1u8));
        let mut svg_icons: Vec<(gtk::Image, Rc<RefCell<String>>, u32)> = Vec::new();
        let mut tool_buttons: HashMap<Tool, gtk::ToggleButton> = HashMap::new();

        let fg_hex = "#e6eaf2";

        let make_svg_image =
            |icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>, key: &str, size: u32| {
                let img = gtk::Image::from_paintable(Some(&glyph_texture(key, size, fg_hex)));
                img.set_pixel_size(size as i32);
                icons.push((img.clone(), Rc::new(RefCell::new(key.to_string())), size));
                img
            };

        let bar_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        bar_row.set_vexpand(false);
        bar_row.set_margin_start(4);
        bar_row.set_margin_end(4);

        // ======================= 1. SELECTION =======================
        let select_col = gtk::Box::new(gtk::Orientation::Vertical, 1);
        select_col.set_valign(gtk::Align::Center);
        let select_btn = gtk::ToggleButton::new();
        select_btn.add_css_class("flat");
        select_btn.add_css_class("ribbon-icon-split");
        select_btn.set_tooltip_text(Some(&tr("Select")));
        select_btn.set_child(Some(&make_svg_image(&mut svg_icons, "select", 22)));
        {
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            select_btn.connect_toggled(move |b| {
                if !upd.get() && b.is_active() {
                    on_tool(Tool::Select);
                }
            });
        }
        tool_buttons.insert(Tool::Select, select_btn.clone());

        let select_opts_btn = gtk::MenuButton::new();
        select_opts_btn.set_has_frame(false);
        select_opts_btn.add_css_class("ribbon-arrow-btn");
        select_opts_btn.set_icon_name("pan-down-symbolic");
        select_opts_btn.set_halign(gtk::Align::Center);
        select_opts_btn.set_tooltip_text(Some(&tr("Selection options")));
        let sel_pop = gtk::Popover::new();
        let sel_pop_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
        sel_pop_box.set_margin_top(6);
        sel_pop_box.set_margin_bottom(6);
        sel_pop_box.set_margin_start(6);
        sel_pop_box.set_margin_end(6);

        let rect_sel_btn = menu_item_btn(&tr("Rectangular selection"));
        let free_sel_btn = menu_item_btn(&tr("Free-form selection"));
        let obj_sel_btn = menu_item_btn(&tr("Object select (AI)"));
        let all_sel_btn = menu_item_btn(&tr("Select all"));
        let inv_sel_btn = menu_item_btn(&tr("Invert selection"));
        let del_sel_btn = menu_item_btn(&tr("Delete"));
        let transparent_sel_chk = gtk::CheckButton::with_label(&tr("Transparent selection"));

        for b in [
            &rect_sel_btn,
            &free_sel_btn,
            &obj_sel_btn,
            &all_sel_btn,
            &inv_sel_btn,
            &del_sel_btn,
        ] {
            sel_pop_box.append(b);
        }
        sel_pop_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        sel_pop_box.append(&transparent_sel_chk);
        sel_pop.set_child(Some(&sel_pop_box));
        select_opts_btn.set_popover(Some(&sel_pop));

        {
            let f = cb.on_select_mode.clone();
            let p = sel_pop.clone();
            rect_sel_btn.connect_clicked(move |_| {
                f(SelectionMode::Rect);
                p.popdown();
            });
        }
        {
            let f = cb.on_select_mode.clone();
            let p = sel_pop.clone();
            free_sel_btn.connect_clicked(move |_| {
                f(SelectionMode::FreeForm);
                p.popdown();
            });
        }
        {
            let f = cb.on_action.clone();
            let p = sel_pop.clone();
            obj_sel_btn.connect_clicked(move |_| {
                f("object_select");
                p.popdown();
            });
        }
        {
            let f = cb.on_action.clone();
            let p = sel_pop.clone();
            all_sel_btn.connect_clicked(move |_| {
                f("select_all");
                p.popdown();
            });
        }
        {
            let f = cb.on_action.clone();
            let p = sel_pop.clone();
            inv_sel_btn.connect_clicked(move |_| {
                f("invert_selection");
                p.popdown();
            });
        }
        {
            let f = cb.on_action.clone();
            let p = sel_pop.clone();
            del_sel_btn.connect_clicked(move |_| {
                f("delete");
                p.popdown();
            });
        }
        {
            let f = cb.on_transparent_sel.clone();
            transparent_sel_chk.connect_toggled(move |c| f(c.is_active()));
        }

        select_col.append(&select_btn);
        select_col.append(&select_opts_btn);
        bar_row.append(&ribbon_group(&select_col, &tr("Selection")));

        // ======================= 2. IMAGE (Windows 11 compact icon grid + Cutout/Erase) =======================
        let img_body = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let img_grid = gtk::Grid::new();
        img_grid.set_row_spacing(3);
        img_grid.set_column_spacing(3);
        img_grid.set_valign(gtk::Align::Center);

        let crop_btn = icon_only_btn(&mut svg_icons, "crop", &tr("Crop"), 18, fg_hex);
        crop_btn.set_sensitive(false);
        {
            let f = cb.on_action.clone();
            crop_btn.connect_clicked(move |_| f("crop"));
        }

        let resize_btn = icon_only_btn(
            &mut svg_icons,
            "resize",
            &format!("{} (Ctrl+W)", tr("Resize and skew")),
            18,
            fg_hex,
        );
        {
            let f = cb.on_action.clone();
            resize_btn.connect_clicked(move |_| f("resize"));
        }

        let rotate_btn = gtk::MenuButton::new();
        rotate_btn.set_has_frame(false);
        rotate_btn.add_css_class("ribbon-tool-btn");
        rotate_btn.set_focus_on_click(false);
        rotate_btn.set_tooltip_text(Some(&tr("Rotate")));
        let rot_inner = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        rot_inner.append(&make_svg_image(&mut svg_icons, "rotate", 18));
        rot_inner.append(&dropdown_arrow(10));
        rotate_btn.set_child(Some(&rot_inner));
        let rot_pop = gtk::Popover::new();
        let rot_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        rot_box.set_margin_top(6);
        rot_box.set_margin_bottom(6);
        rot_box.set_margin_start(6);
        rot_box.set_margin_end(6);
        for (lbl, act) in [
            ("Rotate clockwise 90°", "rotate90"),
            ("Rotate counterclockwise 90°", "rotate270"),
            ("Rotate 180°", "rotate180"),
        ] {
            let b = menu_item_btn(&tr(lbl));
            let on_act = cb.on_action.clone();
            let p = rot_pop.clone();
            b.connect_clicked(move |_| {
                on_act(act);
                p.popdown();
            });
            rot_box.append(&b);
        }
        rot_pop.set_child(Some(&rot_box));
        rotate_btn.set_popover(Some(&rot_pop));

        let flip_btn = gtk::MenuButton::new();
        flip_btn.set_has_frame(false);
        flip_btn.add_css_class("ribbon-tool-btn");
        flip_btn.set_focus_on_click(false);
        flip_btn.set_tooltip_text(Some(&tr("Flip")));
        let flp_inner = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        flp_inner.append(&make_svg_image(&mut svg_icons, "flip_h", 18));
        flp_inner.append(&dropdown_arrow(10));
        flip_btn.set_child(Some(&flp_inner));
        let flp_pop = gtk::Popover::new();
        let flp_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        flp_box.set_margin_top(6);
        flp_box.set_margin_bottom(6);
        flp_box.set_margin_start(6);
        flp_box.set_margin_end(6);
        for (lbl, act) in [
            ("Flip horizontal", "flip_h"),
            ("Flip vertical", "flip_v"),
            ("Invert colors", "invert"),
        ] {
            let b = menu_item_btn(&tr(lbl));
            let on_act = cb.on_action.clone();
            let p = flp_pop.clone();
            b.connect_clicked(move |_| {
                on_act(act);
                p.popdown();
            });
            flp_box.append(&b);
        }
        flp_pop.set_child(Some(&flp_box));
        flip_btn.set_popover(Some(&flp_pop));

        img_grid.attach(&crop_btn, 0, 0, 1, 1);
        img_grid.attach(&rotate_btn, 1, 0, 1, 1);
        img_grid.attach(&resize_btn, 0, 1, 1, 1);
        img_grid.attach(&flip_btn, 1, 1, 1, 1);

        let bg_btn = gtk::Button::new();
        bg_btn.add_css_class("flat");
        bg_btn.add_css_class("ribbon-icon-split");
        bg_btn.set_focus_on_click(false);
        bg_btn.set_valign(gtk::Align::Center);
        bg_btn.set_tooltip_text(Some(&tr("Remove background")));
        bg_btn.set_child(Some(&make_svg_image(&mut svg_icons, "background", 22)));
        {
            let on_act = cb.on_action.clone();
            bg_btn.connect_clicked(move |_| on_act("remove_background"));
        }

        let erase_ai_btn = gtk::Button::new();
        erase_ai_btn.add_css_class("flat");
        erase_ai_btn.add_css_class("ribbon-icon-split");
        erase_ai_btn.set_focus_on_click(false);
        erase_ai_btn.set_valign(gtk::Align::Center);
        erase_ai_btn.set_tooltip_text(Some(&tr("Smart erase (local AI)")));
        erase_ai_btn.set_child(Some(&make_svg_image(&mut svg_icons, "magic_eraser", 22)));
        {
            let on_act = cb.on_action.clone();
            erase_ai_btn.connect_clicked(move |_| on_act("smart_erase"));
        }

        img_body.append(&img_grid);
        img_body.append(&bg_btn);
        img_body.append(&erase_ai_btn);
        bar_row.append(&ribbon_group(&img_body, &tr("Image")));

        // ======================= 3. TOOLS (2x3 Fluent multicolor icons) =======================
        let tools_grid = gtk::Grid::new();
        tools_grid.set_row_spacing(3);
        tools_grid.set_column_spacing(4);
        tools_grid.set_valign(gtk::Align::Center);
        let six_tools = [
            (Tool::Pencil, "pencil", "Pencil", 0, 0),
            (Tool::Bucket, "bucket", "Bucket", 1, 0),
            (Tool::Text, "text", "Text", 2, 0),
            (Tool::Eraser, "eraser", "Eraser", 0, 1),
            (Tool::Picker, "picker", "Picker", 1, 1),
            (Tool::Magnifier, "magnifier", "Magnifier", 2, 1),
        ];
        for (tool, icon_key, tip, col, row) in six_tools {
            let b = gtk::ToggleButton::new();
            b.add_css_class("flat");
            b.add_css_class("ribbon-tool-btn-lg");
            b.set_tooltip_text(Some(&tr(tip)));
            b.set_child(Some(&make_svg_image(&mut svg_icons, icon_key, 20)));
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            b.connect_toggled(move |btn| {
                if !upd.get() && btn.is_active() {
                    on_tool(tool);
                }
            });
            tool_buttons.insert(tool, b.clone());

            if tool == Tool::Eraser {
                let e_pop = gtk::Popover::new();
                e_pop.set_parent(&b);
                let eb = gtk::Box::new(gtk::Orientation::Vertical, 2);
                for (lbl, shape) in [("Round", EraserShape::Round), ("Square", EraserShape::Square)]
                {
                    let opt = menu_item_btn(&tr(lbl));
                    let on_e = cb.on_eraser_shape.clone();
                    let p = e_pop.clone();
                    opt.connect_clicked(move |_| {
                        on_e(shape);
                        p.popdown();
                    });
                    eb.append(&opt);
                }
                e_pop.set_child(Some(&eb));
                let rclick = gtk::GestureClick::new();
                rclick.set_button(3);
                let p = e_pop.clone();
                rclick.connect_pressed(move |_, _, _, _| p.popup());
                b.add_controller(rclick);
            }
            tools_grid.attach(&b, col, row, 1, 1);
        }
        bar_row.append(&ribbon_group(&tools_grid, &tr("Tools")));

        // ======================= 4. BRUSHES =======================
        let brush_col = gtk::Box::new(gtk::Orientation::Vertical, 1);
        brush_col.set_valign(gtk::Align::Center);
        let brush_btn = gtk::ToggleButton::new();
        brush_btn.add_css_class("flat");
        brush_btn.add_css_class("ribbon-icon-split");
        brush_btn.set_active(true);
        brush_btn.set_tooltip_text(Some(&tr("Round brush")));
        let brush_icon = make_svg_image(&mut svg_icons, "brush_round", 24);
        brush_btn.set_child(Some(&brush_icon));
        {
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            brush_btn.connect_toggled(move |b| {
                if !upd.get() && b.is_active() {
                    on_tool(Tool::Brush);
                }
            });
        }
        tool_buttons.insert(Tool::Brush, brush_btn.clone());

        let brush_menu_btn = gtk::MenuButton::new();
        brush_menu_btn.set_has_frame(false);
        brush_menu_btn.add_css_class("ribbon-arrow-btn");
        brush_menu_btn.set_icon_name("pan-down-symbolic");
        brush_menu_btn.set_halign(gtk::Align::Center);
        brush_menu_btn.set_tooltip_text(Some(&tr("Brushes")));
        let b_pop = gtk::Popover::new();
        let b_grid = gtk::Grid::new();
        b_grid.set_row_spacing(3);
        b_grid.set_column_spacing(4);
        b_grid.set_margin_top(6);
        b_grid.set_margin_bottom(6);
        b_grid.set_margin_start(6);
        b_grid.set_margin_end(6);
        for (idx, style) in BrushStyle::ALL.iter().copied().enumerate() {
            let opt =
                small_icon_button(&mut svg_icons, style.icon_key(), &tr(style.label_key()), fg_hex);
            opt.set_halign(gtk::Align::Fill);
            let on_bs = cb.on_brush_style.clone();
            let p = b_pop.clone();
            opt.connect_clicked(move |_| {
                on_bs(style);
                p.popdown();
            });
            b_grid.attach(&opt, (idx % 2) as i32, (idx / 2) as i32, 1, 1);
        }
        b_pop.set_child(Some(&b_grid));
        brush_menu_btn.set_popover(Some(&b_pop));
        brush_col.append(&brush_btn);
        brush_col.append(&brush_menu_btn);
        bar_row.append(&ribbon_group(&brush_col, &tr("Brushes")));

        // ======================= 5. SHAPES (Compact Fluent dropdown matching Windows 11 Paint!) =======================
        let shapes_body = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        shapes_body.set_valign(gtk::Align::Center);

        let shapes_btn = gtk::MenuButton::new();
        shapes_btn.set_has_frame(false);
        shapes_btn.add_css_class("ribbon-icon-split");
        shapes_btn.set_focus_on_click(false);
        shapes_btn.set_tooltip_text(Some(&tr("Shapes")));
        let sh_btn_col = gtk::Box::new(gtk::Orientation::Vertical, 2);
        sh_btn_col.set_halign(gtk::Align::Center);
        sh_btn_col.append(&make_svg_image(&mut svg_icons, "shapes_group", 24));
        sh_btn_col.append(&dropdown_arrow(10));
        shapes_btn.set_child(Some(&sh_btn_col));

        let sh_pop = gtk::Popover::new();
        let sh_pop_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        sh_pop_box.set_margin_top(8);
        sh_pop_box.set_margin_bottom(8);
        sh_pop_box.set_margin_start(8);
        sh_pop_box.set_margin_end(8);
        let shapes_grid = gtk::Grid::new();
        shapes_grid.set_row_spacing(3);
        shapes_grid.set_column_spacing(3);
        for (i, &kind) in ShapeKind::GALLERY.iter().enumerate() {
            let b = gtk::ToggleButton::new();
            b.add_css_class("flat");
            b.add_css_class("ribbon-tool-btn-lg");
            b.set_tooltip_text(Some(&tr(kind.label_key())));
            b.set_child(Some(&make_svg_image(&mut svg_icons, kind.icon_key(), 18)));
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            let p = sh_pop.clone();
            b.connect_toggled(move |btn| {
                if !upd.get() && btn.is_active() {
                    on_tool(Tool::Shape(kind));
                    p.popdown();
                }
            });
            tool_buttons.insert(Tool::Shape(kind), b.clone());
            shapes_grid.attach(&b, (i % 6) as i32, (i / 6) as i32, 1, 1);
        }
        sh_pop_box.append(&shapes_grid);
        sh_pop.set_child(Some(&sh_pop_box));
        shapes_btn.set_popover(Some(&sh_pop));

        // Contextual Outline & Fill (appear cleanly right beside Shapes when Shape tool is active)
        let shape_style_controls = gtk::Box::new(gtk::Orientation::Vertical, 3);
        shape_style_controls.set_valign(gtk::Align::Center);
        shape_style_controls.set_visible(false);

        let outline_btn = gtk::MenuButton::new();
        outline_btn.set_has_frame(false);
        outline_btn.add_css_class("ribbon-small-btn");
        let ol_inner = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        ol_inner.append(&make_svg_image(&mut svg_icons, "outline", 14));
        ol_inner.append(&gtk::Label::new(Some(&tr("Outline"))));
        ol_inner.append(&dropdown_arrow(10));
        outline_btn.set_child(Some(&ol_inner));
        let ol_pop = gtk::Popover::new();
        let ol_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (lbl, style) in [
            ("No outline", OutlineStyle::None),
            ("Solid line", OutlineStyle::Solid),
            ("Dotted line", OutlineStyle::Dot),
            ("Dashed line", OutlineStyle::Dash),
            ("Dash-dot line", OutlineStyle::DashDot),
        ] {
            let opt = menu_item_btn(&tr(lbl));
            let f = cb.on_outline.clone();
            let p = ol_pop.clone();
            opt.connect_clicked(move |_| {
                f(style);
                p.popdown();
            });
            ol_box.append(&opt);
        }
        ol_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        for (lbl, style) in [
            ("Crayon", OutlineStyle::Crayon),
            ("Marker", OutlineStyle::Marker),
            ("Oil", OutlineStyle::Oil),
            ("Natural pencil", OutlineStyle::NaturalPencil),
            ("Watercolor", OutlineStyle::Watercolor),
        ] {
            let opt = menu_item_btn(&tr(lbl));
            let f = cb.on_outline.clone();
            let p = ol_pop.clone();
            opt.connect_clicked(move |_| {
                f(style);
                p.popdown();
            });
            ol_box.append(&opt);
        }
        ol_pop.set_child(Some(&ol_box));
        outline_btn.set_popover(Some(&ol_pop));

        let fill_btn = gtk::MenuButton::new();
        fill_btn.set_has_frame(false);
        fill_btn.add_css_class("ribbon-small-btn");
        let fl_inner = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        fl_inner.append(&make_svg_image(&mut svg_icons, "fill", 14));
        fl_inner.append(&gtk::Label::new(Some(&tr("Fill"))));
        fl_inner.append(&dropdown_arrow(10));
        fill_btn.set_child(Some(&fl_inner));
        let fl_pop = gtk::Popover::new();
        let fl_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (lbl, style) in [("No fill", FillStyle::None), ("Solid color", FillStyle::Solid)] {
            let opt = menu_item_btn(&tr(lbl));
            let f = cb.on_fill.clone();
            let p = fl_pop.clone();
            opt.connect_clicked(move |_| {
                f(style);
                p.popdown();
            });
            fl_box.append(&opt);
        }
        fl_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        for (lbl, style) in [
            ("Crayon", FillStyle::Crayon),
            ("Marker", FillStyle::Marker),
            ("Oil", FillStyle::Oil),
            ("Natural pencil", FillStyle::NaturalPencil),
            ("Watercolor", FillStyle::Watercolor),
        ] {
            let opt = menu_item_btn(&tr(lbl));
            let f = cb.on_fill.clone();
            let p = fl_pop.clone();
            opt.connect_clicked(move |_| {
                f(style);
                p.popdown();
            });
            fl_box.append(&opt);
        }
        fl_pop.set_child(Some(&fl_box));
        fill_btn.set_popover(Some(&fl_pop));

        shape_style_controls.append(&outline_btn);
        shape_style_controls.append(&fill_btn);

        shapes_body.append(&shapes_btn);
        shapes_body.append(&shape_style_controls);
        bar_row.append(&ribbon_group(&shapes_body, &tr("Shapes")));

        // ======================= 6. SIZE / HARDNESS / OPACITY =======================
        let size_btn = gtk::MenuButton::new();
        size_btn.set_has_frame(false);
        size_btn.add_css_class("ribbon-icon-split");
        size_btn.set_focus_on_click(false);
        size_btn.set_valign(gtk::Align::Center);
        size_btn.set_tooltip_text(Some(&tr("Stroke width")));
        let sz_inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
        sz_inner.set_halign(gtk::Align::Center);
        sz_inner.append(&make_svg_image(&mut svg_icons, "size_wave", 24));
        sz_inner.append(&dropdown_arrow(10));
        size_btn.set_child(Some(&sz_inner));

        let sz_pop = gtk::Popover::new();
        let sz_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        sz_box.set_margin_top(10);
        sz_box.set_margin_bottom(10);
        sz_box.set_margin_start(12);
        sz_box.set_margin_end(12);

        let presets_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        for preset in [1u32, 3, 5, 8, 12, 20, 32] {
            let b = gtk::Button::with_label(&format!("{preset}"));
            let on_w = cb.on_width.clone();
            b.connect_clicked(move |_| on_w(preset));
            presets_row.append(&b);
        }
        sz_box.append(&gtk::Label::new(Some(&tr("Stroke width"))));
        sz_box.append(&presets_row);

        let custom_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let size_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, 200.0, 1.0);
        size_scale.set_value(3.0);
        size_scale.set_size_request(155, -1);
        let size_spin = gtk::SpinButton::with_range(1.0, 200.0, 1.0);
        size_spin.set_value(3.0);
        custom_row.append(&size_scale);
        custom_row.append(&size_spin);
        sz_box.append(&gtk::Label::new(Some(&tr("Custom size (px):"))));
        sz_box.append(&custom_row);

        let hard_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let hardness_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        hardness_scale.set_value(100.0);
        hardness_scale.set_size_request(155, -1);
        let hardness_lbl = gtk::Label::new(Some("100%"));
        hardness_lbl.set_width_chars(4);
        hard_row.append(&hardness_scale);
        hard_row.append(&hardness_lbl);
        sz_box.append(&gtk::Label::new(Some(&tr("Edge hardness / falloff:"))));
        sz_box.append(&hard_row);

        let opac_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let opacity_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, 100.0, 1.0);
        opacity_scale.set_value(100.0);
        opacity_scale.set_size_request(155, -1);
        let opacity_lbl = gtk::Label::new(Some("100%"));
        opacity_lbl.set_width_chars(4);
        opac_row.append(&opacity_scale);
        opac_row.append(&opacity_lbl);
        sz_box.append(&gtk::Label::new(Some(&tr("Opacity:"))));
        sz_box.append(&opac_row);

        {
            let on_w = cb.on_width.clone();
            let upd = updating_ui.clone();
            size_scale.connect_value_changed(move |sc| {
                if !upd.get() {
                    on_w(sc.value().round() as u32);
                }
            });
        }
        {
            let on_w = cb.on_width.clone();
            let upd = updating_ui.clone();
            size_spin.connect_value_changed(move |sp| {
                if !upd.get() {
                    on_w(sp.value().round() as u32);
                }
            });
        }
        {
            let on_h = cb.on_hardness.clone();
            let lbl = hardness_lbl.clone();
            let upd = updating_ui.clone();
            hardness_scale.connect_value_changed(move |sc| {
                let v = sc.value().round() as u8;
                lbl.set_text(&format!("{v}%"));
                if !upd.get() {
                    on_h(v);
                }
            });
        }
        {
            let on_o = cb.on_opacity.clone();
            let lbl = opacity_lbl.clone();
            let upd = updating_ui.clone();
            opacity_scale.connect_value_changed(move |sc| {
                let v = sc.value().round().clamp(1.0, 100.0) as u8;
                lbl.set_text(&format!("{v}%"));
                if !upd.get() {
                    on_o(v);
                }
            });
        }

        sz_pop.set_child(Some(&sz_box));
        size_btn.set_popover(Some(&sz_pop));
        bar_row.append(&ribbon_group(&size_btn, &tr("Size")));

        // ======================= 7. COLORS (Circular Windows 11 Fluent palette!) =======================
        let (colors_body, color1_img, color2_img, custom_swatches) =
            build_circular_colors_group(&cb, &active_color_slot, &mut svg_icons, fg_hex);
        bar_row.append(&ribbon_group(&colors_body, &tr("Colors")));

        // ======================= 8. LAYERS (Sleek bordered square toggle like Windows 11 Paint!) =======================
        let layers_btn = gtk::ToggleButton::new();
        layers_btn.add_css_class("flat");
        layers_btn.add_css_class("fluent-layers-btn");
        layers_btn.set_focus_on_click(false);
        layers_btn.set_valign(gtk::Align::Center);
        layers_btn.set_halign(gtk::Align::Center);
        layers_btn.set_tooltip_text(Some(&format!("{} (Ctrl+Shift+L)", tr("Layers"))));
        layers_btn.set_child(Some(&make_svg_image(&mut svg_icons, "layers", 24)));
        {
            let on_ly = cb.on_layers_toggled.clone();
            layers_btn.connect_toggled(move |b| on_ly(b.is_active()));
        }
        bar_row.append(&ribbon_group(&layers_btn, &tr("Layers")));

        // ======================= 9. CONTEXTUAL INLINE TEXT CONTROLS (no Apply button!) =======================
        let text_controls = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        text_controls.set_vexpand(false);
        text_controls.set_visible(false);

        let font_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let families = list_system_fonts();
        let default_font_idx = pick_default_font_index(&families);
        let default_font = families
            .get(default_font_idx)
            .cloned()
            .unwrap_or_else(|| "Sans".to_string());
        let family_strs: Vec<&str> = families.iter().map(|s| s.as_str()).collect();
        let font_dd = gtk::DropDown::from_strings(&family_strs);
        font_dd.set_selected(default_font_idx as u32);
        font_dd.set_enable_search(true);
        font_dd.set_size_request(165, -1);

        let style_row = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        let font_size_spin = gtk::SpinButton::with_range(6.0, 500.0, 1.0);
        font_size_spin.set_value(18.0);
        let bold_btn = gtk::ToggleButton::with_label("B");
        let italic_btn = gtk::ToggleButton::with_label("I");
        let under_btn = gtk::ToggleButton::with_label("U");
        let strike_btn = gtk::ToggleButton::with_label("S");
        bold_btn.set_tooltip_text(Some(&tr("Bold")));
        italic_btn.set_tooltip_text(Some(&tr("Italic")));
        under_btn.set_tooltip_text(Some(&tr("Underline")));
        strike_btn.set_tooltip_text(Some(&tr("Strikethrough")));
        for b in [&bold_btn, &italic_btn, &under_btn, &strike_btn] {
            b.add_css_class("ribbon-tool-btn");
            b.set_focus_on_click(false);
        }

        let align_left_btn = gtk::ToggleButton::new();
        align_left_btn.set_child(Some(&make_svg_image(&mut svg_icons, "align_left", 15)));
        align_left_btn.set_tooltip_text(Some(&tr("Align left")));
        align_left_btn.set_active(true);

        let align_center_btn = gtk::ToggleButton::new();
        align_center_btn.set_child(Some(&make_svg_image(&mut svg_icons, "align_center", 15)));
        align_center_btn.set_tooltip_text(Some(&tr("Align center")));
        align_center_btn.set_group(Some(&align_left_btn));

        let align_right_btn = gtk::ToggleButton::new();
        align_right_btn.set_child(Some(&make_svg_image(&mut svg_icons, "align_right", 15)));
        align_right_btn.set_tooltip_text(Some(&tr("Align right")));
        align_right_btn.set_group(Some(&align_left_btn));

        for b in [&align_left_btn, &align_center_btn, &align_right_btn] {
            b.add_css_class("flat");
            b.add_css_class("ribbon-tool-btn");
            b.set_focus_on_click(false);
        }

        style_row.append(&font_size_spin);
        style_row.append(&bold_btn);
        style_row.append(&italic_btn);
        style_row.append(&under_btn);
        style_row.append(&strike_btn);
        style_row.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        style_row.append(&align_left_btn);
        style_row.append(&align_center_btn);
        style_row.append(&align_right_btn);
        font_col.append(&font_dd);
        font_col.append(&style_row);
        text_controls.append(&ribbon_group(&font_col, &tr("Font")));

        let bg_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let opaque_btn = gtk::ToggleButton::with_label(&tr("Opaque"));
        let transp_btn = gtk::ToggleButton::with_label(&tr("Transparent"));
        opaque_btn.add_css_class("ribbon-small-btn");
        transp_btn.add_css_class("ribbon-small-btn");
        opaque_btn.set_focus_on_click(false);
        transp_btn.set_focus_on_click(false);
        transp_btn.set_group(Some(&opaque_btn));
        transp_btn.set_active(true);
        bg_col.append(&opaque_btn);
        bg_col.append(&transp_btn);
        text_controls.append(&ribbon_group(&bg_col, &tr("Background")));

        let emit_text = {
            let fams = Rc::new(families);
            let fdd = font_dd.clone();
            let fsp = font_size_spin.clone();
            let bb = bold_btn.clone();
            let ib = italic_btn.clone();
            let ub = under_btn.clone();
            let sb = strike_btn.clone();
            let ob = opaque_btn.clone();
            let ac = align_center_btn.clone();
            let ar = align_right_btn.clone();
            let cb_t = cb.on_text_style_changed.clone();
            Rc::new(move || {
                let fam = fams
                    .get(fdd.selected() as usize)
                    .cloned()
                    .unwrap_or_else(|| "Sans".to_string());
                let align = if ac.is_active() {
                    TextAlign::Center
                } else if ar.is_active() {
                    TextAlign::Right
                } else {
                    TextAlign::Left
                };
                cb_t(TextStyle {
                    family: fam,
                    size_pt: fsp.value().round() as i32,
                    bold: bb.is_active(),
                    italic: ib.is_active(),
                    underline: ub.is_active(),
                    strikethrough: sb.is_active(),
                    opaque_bg: ob.is_active(),
                    align,
                });
            })
        };
        {
            let e = emit_text.clone();
            font_dd.connect_selected_notify(move |_| e());
        }
        {
            let e = emit_text.clone();
            font_size_spin.connect_value_changed(move |_| e());
        }
        for b in [
            &bold_btn,
            &italic_btn,
            &under_btn,
            &strike_btn,
            &opaque_btn,
            &transp_btn,
            &align_left_btn,
            &align_center_btn,
            &align_right_btn,
        ] {
            let e = emit_text.clone();
            b.connect_toggled(move |_| e());
        }

        bar_row.append(&text_controls);

        for btn in tool_buttons.values() {
            btn.set_focus_on_click(false);
        }

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(false);
        scroll.set_propagate_natural_height(true);
        scroll.set_vscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_hscrollbar_policy(gtk::PolicyType::Automatic);
        scroll.add_css_class("ribbon-bar");
        scroll.set_child(Some(&bar_row));
        root.append(&scroll);

        Self {
            root,
            layers_btn,
            text_controls,
            shape_style_controls,
            tool_buttons,
            brush_icon,
            shapes_btn,
            crop_btn,
            outline_btn,
            fill_btn,
            size_btn,
            size_scale,
            size_spin,
            color1_img,
            color2_img,
            active_color_slot,
            custom_swatches,
            default_font,
            svg_icons,
            updating_ui,
        }
    }

    pub fn refresh_icons(&self) {
        let dark = is_dark_theme(&self.root);
        let color = if dark { "#e6eaf2" } else { "#242933" };
        for (img, key, size) in &self.svg_icons {
            img.set_paintable(Some(&glyph_texture(&key.borrow(), *size, color)));
        }
    }

    pub fn sync_tool(&self, tool: Tool, brush_style: BrushStyle, has_selection: bool) {
        self.updating_ui.set(true);
        for (&t, btn) in &self.tool_buttons {
            btn.set_active(t == tool);
        }
        let bkey = brush_style.icon_key();
        let dark = is_dark_theme(&self.root);
        let color = if dark { "#e6eaf2" } else { "#242933" };
        self.brush_icon
            .set_paintable(Some(&glyph_texture(bkey, 24, color)));
        if let Some(btn) = self.tool_buttons.get(&Tool::Brush) {
            btn.set_tooltip_text(Some(&tr(brush_style.label_key())));
        }
        if let Some((_, key_cell, _)) = self
            .svg_icons
            .iter()
            .find(|(img, _, _)| img == &self.brush_icon)
        {
            *key_cell.borrow_mut() = bkey.to_string();
        }

        let is_text = tool == Tool::Text;
        let is_shape = tool.is_shape();
        self.text_controls.set_visible(is_text);
        self.shape_style_controls.set_visible(is_shape);
        if is_shape {
            self.shapes_btn.add_css_class("suggested-action");
        } else {
            self.shapes_btn.remove_css_class("suggested-action");
        }

        self.crop_btn.set_sensitive(has_selection);
        self.outline_btn.set_sensitive(tool.supports_outline());
        self.fill_btn.set_sensitive(tool.supports_fill());
        self.size_btn.set_sensitive(tool.supports_width());
        self.updating_ui.set(false);
    }

    pub fn sync_width(&self, width: u32) {
        self.updating_ui.set(true);
        self.size_scale.set_value(width as f64);
        self.size_spin.set_value(width as f64);
        self.size_btn
            .set_tooltip_text(Some(&format!("{}: {} px", tr("Stroke width"), width)));
        self.updating_ui.set(false);
    }

    pub fn sync_colors(&self, primary: Rgba, secondary: Rgba) {
        self.color1_img
            .set_paintable(Some(&circle_swatch_texture(primary, 24)));
        self.color2_img
            .set_paintable(Some(&circle_swatch_texture(secondary, 24)));
    }

    pub fn add_custom_color(&self, color: Rgba) {
        let target = self
            .custom_swatches
            .iter()
            .skip(1)
            .find(|(_, _, cell)| cell.get().is_none())
            .or_else(|| self.custom_swatches.get(1));
        if let Some((btn, img, cell)) = target {
            cell.set(Some(color));
            img.set_paintable(Some(&circle_swatch_texture(color, 18)));
            btn.set_sensitive(true);
            let tip = if color.a == 255 {
                color.to_hex()
            } else {
                format!("{} (alpha: {})", color.to_hex(), color.a)
            };
            btn.set_tooltip_text(Some(&tip));
        }
    }
}

fn build_circular_colors_group(
    cb: &RibbonCallbacks,
    active_color_slot: &Rc<Cell<u8>>,
    svg_icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    fg_hex: &str,
) -> (gtk::Box, gtk::Image, gtk::Image, Vec<CustomSwatchEntry>) {
    let colors_body = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    colors_body.set_valign(gtk::Align::Center);

    // Stacked circular Color 1 / Color 2 slots (matching Windows 11 MS Paint!)
    let active_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    active_col.set_valign(gtk::Align::Center);

    let color1_img = gtk::Image::from_paintable(Some(&circle_swatch_texture(Rgba::BLACK, 24)));
    color1_img.set_pixel_size(24);
    let color1_btn = gtk::ToggleButton::new();
    color1_btn.add_css_class("flat");
    color1_btn.add_css_class("color-circle-slot");
    color1_btn.set_focus_on_click(false);
    color1_btn.set_active(true);
    color1_btn.set_tooltip_text(Some(&tr("Color 1")));
    color1_btn.set_child(Some(&color1_img));

    let color2_img = gtk::Image::from_paintable(Some(&circle_swatch_texture(Rgba::WHITE, 24)));
    color2_img.set_pixel_size(24);
    let color2_btn = gtk::ToggleButton::new();
    color2_btn.add_css_class("flat");
    color2_btn.add_css_class("color-circle-slot");
    color2_btn.set_focus_on_click(false);
    color2_btn.set_group(Some(&color1_btn));
    color2_btn.set_tooltip_text(Some(&tr("Color 2")));
    color2_btn.set_child(Some(&color2_img));

    {
        let slot = active_color_slot.clone();
        color1_btn.connect_toggled(move |b| {
            if b.is_active() {
                slot.set(1);
            }
        });
    }
    {
        let slot = active_color_slot.clone();
        color2_btn.connect_toggled(move |b| {
            if b.is_active() {
                slot.set(2);
            }
        });
    }
    active_col.append(&color1_btn);
    active_col.append(&color2_btn);

    // 10×3 circular swatch grid
    let sw_grid = gtk::Grid::new();
    sw_grid.set_row_spacing(2);
    sw_grid.set_column_spacing(3);
    sw_grid.set_valign(gtk::Align::Center);

    let mut custom_swatches = Vec::new();
    for i in 0..30usize {
        let b = gtk::Button::new();
        b.add_css_class("flat");
        b.add_css_class("swatch-circle-btn");
        b.set_focus_on_click(false);
        let col = DEFAULT_PALETTE
            .get(i)
            .copied()
            .or(if i == 20 { Some(Rgba::TRANSPARENT) } else { None });
        let cell = Rc::new(Cell::new(col));
        let tex = match col {
            Some(c) => circle_swatch_texture(c, 18),
            None => empty_circle_swatch_texture(18),
        };
        let img = gtk::Image::from_paintable(Some(&tex));
        img.set_pixel_size(18);
        b.set_child(Some(&img));
        if let Some(c) = col {
            if i == 20 {
                b.set_tooltip_text(Some(&tr("Transparent (Alpha 0)")));
            } else {
                b.set_tooltip_text(Some(&c.to_hex()));
            }
        } else {
            b.set_sensitive(false);
        }

        {
            let cell_l = cell.clone();
            let on_c = cb.on_color.clone();
            let slot = active_color_slot.clone();
            b.connect_clicked(move |_| {
                if let Some(c) = cell_l.get() {
                    on_c(c, slot.get() == 2);
                }
            });
        }
        {
            let rclick = gtk::GestureClick::new();
            rclick.set_button(3);
            let cell_r = cell.clone();
            let on_c = cb.on_color.clone();
            rclick.connect_pressed(move |_, _, _, _| {
                if let Some(c) = cell_r.get() {
                    on_c(c, true);
                }
            });
            b.add_controller(rclick);
        }

        if i >= 20 {
            custom_swatches.push((b.clone(), img, cell));
        }
        sw_grid.attach(&b, (i % 10) as i32, (i / 10) as i32, 1, 1);
    }

    // Vibrant rainbow wheel + badge button for Edit Colors
    let edit_colors_btn = gtk::Button::new();
    edit_colors_btn.add_css_class("flat");
    edit_colors_btn.add_css_class("ribbon-tool-btn-lg");
    edit_colors_btn.set_focus_on_click(false);
    edit_colors_btn.set_valign(gtk::Align::Center);
    edit_colors_btn.set_tooltip_text(Some(&tr("Edit colors")));
    let ec_img = gtk::Image::from_paintable(Some(&glyph_texture("colors", 28, fg_hex)));
    ec_img.set_pixel_size(28);
    svg_icons.push((ec_img.clone(), Rc::new(RefCell::new("colors".to_string())), 28));
    edit_colors_btn.set_child(Some(&ec_img));
    {
        let on_ec = cb.on_edit_color.clone();
        let slot = active_color_slot.clone();
        edit_colors_btn.connect_clicked(move |_| on_ec(slot.get() == 2));
    }

    colors_body.append(&active_col);
    colors_body.append(&sw_grid);
    colors_body.append(&edit_colors_btn);
    (colors_body, color1_img, color2_img, custom_swatches)
}

fn pick_default_font_index(families: &[String]) -> usize {
    for preferred in [
        "Segoe UI",
        "Adwaita Sans",
        "Cantarell",
        "Noto Sans",
        "DejaVu Sans",
        "Liberation Sans",
        "Ubuntu",
        "Sans",
    ] {
        if let Some(idx) = families.iter().position(|f| f.eq_ignore_ascii_case(preferred)) {
            return idx;
        }
    }
    0
}

fn ribbon_group(body: &impl IsA<gtk::Widget>, caption: &str) -> gtk::Box {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 2);
    outer.add_css_class("ribbon-group");
    outer.set_vexpand(false);
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.set_vexpand(true);
    holder.set_valign(gtk::Align::Fill);
    body.set_valign(gtk::Align::Center);
    body.set_vexpand(true);
    holder.append(body);
    outer.append(&holder);
    let lbl = gtk::Label::new(Some(caption));
    lbl.add_css_class("ribbon-group-caption");
    lbl.set_halign(gtk::Align::Center);
    outer.append(&lbl);
    outer
}

fn dropdown_arrow(size: i32) -> gtk::Image {
    let img = gtk::Image::from_icon_name("pan-down-symbolic");
    img.set_pixel_size(size);
    img.set_opacity(0.70);
    img
}

fn menu_item_btn(label: &str) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.add_css_class("flat");
    b.set_halign(gtk::Align::Fill);
    if let Some(l) = b.child().and_downcast::<gtk::Label>() {
        l.set_xalign(0.0);
    }
    b
}

fn icon_only_btn(
    svg_icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    key: &str,
    tip: &str,
    size: u32,
    fg_hex: &str,
) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("flat");
    b.add_css_class("ribbon-tool-btn");
    b.set_focus_on_click(false);
    b.set_tooltip_text(Some(tip));
    let img = gtk::Image::from_paintable(Some(&glyph_texture(key, size, fg_hex)));
    img.set_pixel_size(size as i32);
    svg_icons.push((img.clone(), Rc::new(RefCell::new(key.to_string())), size));
    b.set_child(Some(&img));
    b
}

fn small_icon_button(
    svg_icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    key: &str,
    label: &str,
    fg_hex: &str,
) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("flat");
    b.add_css_class("ribbon-small-btn");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.set_halign(gtk::Align::Start);
    let img = gtk::Image::from_paintable(Some(&glyph_texture(key, 16, fg_hex)));
    img.set_pixel_size(16);
    svg_icons.push((img.clone(), Rc::new(RefCell::new(key.to_string())), 16));
    row.append(&img);
    row.append(&gtk::Label::new(Some(label)));
    b.set_child(Some(&row));
    b
}

fn list_system_fonts() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let _ = gdk::Display::default();
    let font_map = pangocairo::FontMap::default();
    for fam in font_map.list_families() {
        names.push(fam.name().to_string());
    }
    names.sort_unstable();
    names.dedup();
    if names.is_empty() {
        names.push("Sans".to_string());
    }
    names
}
