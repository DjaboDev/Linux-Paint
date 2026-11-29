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
use crate::config::ThemeMode;
use crate::icons::{empty_swatch_texture, glyph_texture, swatch_texture};
use crate::theme::is_dark_theme;

/// Callbacks emitted by the ribbon to the main window.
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
    pub on_rulers: Rc<dyn Fn(bool)>,
    pub on_grid: Rc<dyn Fn(bool)>,
    pub on_statusbar: Rc<dyn Fn(bool)>,
    pub on_center_canvas: Rc<dyn Fn(bool)>,
    pub on_antialias: Rc<dyn Fn(bool)>,
    pub on_theme: Rc<dyn Fn(ThemeMode)>,
    pub on_layers_toggled: Rc<dyn Fn(bool)>,
    pub on_text_style_changed: Rc<dyn Fn(TextStyle)>,
}

type CustomSwatchEntry = (gtk::Button, gtk::Image, Rc<Cell<Option<Rgba>>>);

/// Responsive GTK4 ribbon with Home (including contextual inline Text controls) and View tabs.
pub struct Ribbon {
    pub root: gtk::Box,
    pub tab_home: gtk::ToggleButton,
    pub layers_btn: gtk::ToggleButton,
    pub text_controls: gtk::Box,
    pub tool_buttons: HashMap<Tool, gtk::ToggleButton>,
    pub brush_icon: gtk::Image,
    pub cut_btn: gtk::Button,
    pub copy_btn: gtk::Button,
    pub crop_btn: gtk::Button,
    pub outline_btn: gtk::MenuButton,
    pub fill_btn: gtk::MenuButton,
    pub size_btn: gtk::MenuButton,
    pub size_lbl: gtk::Label,
    pub size_scale: gtk::Scale,
    pub size_spin: gtk::SpinButton,
    pub color1_img: gtk::Image,
    pub color2_img: gtk::Image,
    pub active_color_slot: Rc<Cell<u8>>,
    pub custom_swatches: Vec<CustomSwatchEntry>,
    pub rulers_chk: gtk::CheckButton,
    pub grid_chk: gtk::CheckButton,
    pub default_font: String,
    svg_icons: Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    updating_ui: Rc<Cell<bool>>,
    last_synced_tool: Cell<Tool>,
}

impl Ribbon {
    pub fn new(
        cb: RibbonCallbacks,
        init_rulers: bool,
        init_grid: bool,
        init_status: bool,
        init_center_canvas: bool,
        init_aa: bool,
        init_theme: ThemeMode,
    ) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_vexpand(false);
        let updating_ui = Rc::new(Cell::new(false));
        let active_color_slot = Rc::new(Cell::new(1u8));
        let mut svg_icons: Vec<(gtk::Image, Rc<RefCell<String>>, u32)> = Vec::new();
        let mut tool_buttons: HashMap<Tool, gtk::ToggleButton> = HashMap::new();

        let fg_hex = "#eeeeec"; // refreshed via `refresh_icons` after realize/theme change

        let make_svg_image =
            |icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>, key: &str, size: u32| {
                let img = gtk::Image::from_paintable(Some(&glyph_texture(key, size, fg_hex)));
                img.set_pixel_size(size as i32);
                icons.push((img.clone(), Rc::new(RefCell::new(key.to_string())), size));
                img
            };

        // --- Tab strip (Home and View only; contextual Text controls live inline in Home) ---
        let tab_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        tab_bar.add_css_class("ribbon-tabs");

        let tab_home = gtk::ToggleButton::with_label(&tr("Home"));
        let tab_view = gtk::ToggleButton::with_label(&tr("View"));
        tab_view.set_group(Some(&tab_home));
        tab_home.set_active(true);
        for t in [&tab_home, &tab_view] {
            t.add_css_class("flat");
            t.add_css_class("ribbon-tab-btn");
            t.set_focus_on_click(false);
            tab_bar.append(t);
        }
        root.append(&tab_bar);

        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::None);
        stack.set_vexpand(false);
        stack.set_vhomogeneous(true);

        // ======================= HOME TAB =======================
        let home_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        home_row.set_vexpand(false);
        home_row.set_margin_start(4);
        home_row.set_margin_end(4);

        // 1. Clipboard group
        let clip_body = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let paste_btn = gtk::Button::new();
        paste_btn.add_css_class("flat");
        paste_btn.add_css_class("ribbon-large-btn");
        paste_btn.set_valign(gtk::Align::Center);
        let p_inner = gtk::Box::new(gtk::Orientation::Vertical, 3);
        p_inner.set_halign(gtk::Align::Center);
        p_inner.set_valign(gtk::Align::Center);
        p_inner.append(&make_svg_image(&mut svg_icons, "paste", 22));
        p_inner.append(&gtk::Label::new(Some(&tr("Paste"))));
        paste_btn.set_child(Some(&p_inner));
        {
            let on_act = cb.on_action.clone();
            paste_btn.connect_clicked(move |_| on_act("paste"));
        }

        let clip_col = gtk::Box::new(gtk::Orientation::Vertical, 2);
        clip_col.set_valign(gtk::Align::Center);
        let cut_btn = small_icon_button(&mut svg_icons, "cut", &tr("Cut"), fg_hex);
        let copy_btn = small_icon_button(&mut svg_icons, "copy", &tr("Copy"), fg_hex);
        let paste_from_btn =
            small_icon_button(&mut svg_icons, "open", &tr("Paste from…"), fg_hex);
        cut_btn.set_sensitive(false);
        copy_btn.set_sensitive(false);
        {
            let on_act = cb.on_action.clone();
            cut_btn.connect_clicked(move |_| on_act("cut"));
        }
        {
            let on_act = cb.on_action.clone();
            copy_btn.connect_clicked(move |_| on_act("copy"));
        }
        {
            let on_act = cb.on_action.clone();
            paste_from_btn.connect_clicked(move |_| on_act("paste_from"));
        }
        clip_col.append(&cut_btn);
        clip_col.append(&copy_btn);
        clip_col.append(&paste_from_btn);
        clip_body.append(&paste_btn);
        clip_body.append(&clip_col);
        home_row.append(&ribbon_group(&clip_body, &tr("Clipboard")));

        // 2. Image group (Select + Crop / Resize / Rotate)
        let img_body = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let select_col = gtk::Box::new(gtk::Orientation::Vertical, 1);
        select_col.set_valign(gtk::Align::Center);
        let select_btn = gtk::ToggleButton::new();
        select_btn.add_css_class("flat");
        select_btn.add_css_class("ribbon-select-btn");
        select_btn.set_tooltip_text(Some(&tr("Select")));
        let s_inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
        s_inner.set_halign(gtk::Align::Center);
        s_inner.append(&make_svg_image(&mut svg_icons, "select", 20));
        s_inner.append(&gtk::Label::new(Some(&tr("Select"))));
        select_btn.set_child(Some(&s_inner));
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
        select_opts_btn.set_tooltip_text(Some(&tr("Selection")));
        let sel_pop = gtk::Popover::new();
        let sel_pop_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        sel_pop_box.set_margin_top(6);
        sel_pop_box.set_margin_bottom(6);
        sel_pop_box.set_margin_start(6);
        sel_pop_box.set_margin_end(6);

        let rect_sel_btn = gtk::Button::with_label(&tr("Rectangular selection"));
        let free_sel_btn = gtk::Button::with_label(&tr("Free-form selection"));
        let obj_sel_btn = gtk::Button::with_label(&tr("Object select (AI)"));
        let all_sel_btn = gtk::Button::with_label(&tr("Select all"));
        let inv_sel_btn = gtk::Button::with_label(&tr("Invert selection"));
        let del_sel_btn = gtk::Button::with_label(&tr("Delete"));
        let transparent_sel_chk = gtk::CheckButton::with_label(&tr("Transparent selection"));

        for b in [
            &rect_sel_btn,
            &free_sel_btn,
            &obj_sel_btn,
            &all_sel_btn,
            &inv_sel_btn,
            &del_sel_btn,
        ] {
            b.add_css_class("flat");
            b.set_halign(gtk::Align::Fill);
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

        let img_ops = gtk::Box::new(gtk::Orientation::Vertical, 2);
        img_ops.set_valign(gtk::Align::Center);
        let crop_btn = small_icon_button(&mut svg_icons, "crop", &tr("Crop"), fg_hex);
        crop_btn.set_sensitive(false);
        let resize_btn = small_icon_button(&mut svg_icons, "resize", &tr("Resize"), fg_hex);
        let rotate_btn = gtk::MenuButton::new();
        rotate_btn.set_has_frame(false);
        rotate_btn.add_css_class("ribbon-small-btn");
        let rot_inner = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        rot_inner.set_halign(gtk::Align::Start);
        rot_inner.append(&make_svg_image(&mut svg_icons, "rotate", 15));
        rot_inner.append(&gtk::Label::new(Some(&tr("Rotate"))));
        rot_inner.append(&dropdown_arrow(12));
        rotate_btn.set_child(Some(&rot_inner));
        let rot_pop = gtk::Popover::new();
        let rot_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (lbl, act) in [
            ("Rotate clockwise 90°", "rotate90"),
            ("Rotate 180°", "rotate180"),
            ("Rotate counterclockwise 90°", "rotate270"),
            ("Flip horizontal", "flip_h"),
            ("Flip vertical", "flip_v"),
            ("Invert colors", "invert"),
        ] {
            let b = gtk::Button::with_label(&tr(lbl));
            b.add_css_class("flat");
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

        {
            let f = cb.on_action.clone();
            crop_btn.connect_clicked(move |_| f("crop"));
        }
        {
            let f = cb.on_action.clone();
            resize_btn.connect_clicked(move |_| f("resize"));
        }
        img_ops.append(&crop_btn);
        img_ops.append(&resize_btn);
        img_ops.append(&rotate_btn);
        img_body.append(&select_col);
        img_body.append(&img_ops);
        home_row.append(&ribbon_group(&img_body, &tr("Image")));

        // 3. Tools group (2x3 grid + eraser shape menu)
        let tools_grid = gtk::Grid::new();
        tools_grid.set_row_spacing(4);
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
            b.set_child(Some(&make_svg_image(&mut svg_icons, icon_key, 18)));
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            b.connect_toggled(move |btn| {
                if !upd.get() && btn.is_active() {
                    on_tool(tool);
                }
            });
            tool_buttons.insert(tool, b.clone());

            if tool == Tool::Eraser {
                // Attach right-click popover for Round / Square eraser shape
                let e_pop = gtk::Popover::new();
                e_pop.set_parent(&b);
                let eb = gtk::Box::new(gtk::Orientation::Vertical, 2);
                for (lbl, shape) in [("Round", EraserShape::Round), ("Square", EraserShape::Square)]
                {
                    let opt = gtk::Button::with_label(&tr(lbl));
                    opt.add_css_class("flat");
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
        home_row.append(&ribbon_group(&tools_grid, &tr("Tools")));

        // 4. Brushes group (main toggle + popover for Round/Square/Airbrush)
        let brush_col = gtk::Box::new(gtk::Orientation::Vertical, 1);
        brush_col.set_valign(gtk::Align::Center);
        let brush_btn = gtk::ToggleButton::new();
        brush_btn.add_css_class("flat");
        brush_btn.add_css_class("ribbon-brush-btn");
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
            let opt = small_icon_button(&mut svg_icons, style.icon_key(), &tr(style.label_key()), fg_hex);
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
        home_row.append(&ribbon_group(&brush_col, &tr("Brushes")));

        // 5. Shapes group (3x8 gallery of all 24 shapes + Outline + Fill)
        let shapes_body = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let shapes_grid = gtk::Grid::new();
        shapes_grid.set_row_spacing(2);
        shapes_grid.set_column_spacing(2);
        for (i, &kind) in ShapeKind::GALLERY.iter().enumerate() {
            let b = gtk::ToggleButton::new();
            b.add_css_class("flat");
            b.add_css_class("ribbon-tool-btn");
            b.set_tooltip_text(Some(&tr(kind.label_key())));
            b.set_child(Some(&make_svg_image(&mut svg_icons, kind.icon_key(), 16)));
            let on_tool = cb.on_tool.clone();
            let upd = updating_ui.clone();
            b.connect_toggled(move |btn| {
                if !upd.get() && btn.is_active() {
                    on_tool(Tool::Shape(kind));
                }
            });
            tool_buttons.insert(Tool::Shape(kind), b.clone());
            shapes_grid.attach(&b, (i % 8) as i32, (i / 8) as i32, 1, 1);
        }

        let sf_col = gtk::Box::new(gtk::Orientation::Vertical, 3);
        sf_col.set_valign(gtk::Align::Center);
        let outline_btn = gtk::MenuButton::new();
        outline_btn.set_has_frame(false);
        outline_btn.add_css_class("ribbon-small-btn");
        outline_btn.set_sensitive(false);
        let ol_inner = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        ol_inner.set_halign(gtk::Align::Start);
        ol_inner.append(&make_svg_image(&mut svg_icons, "outline", 15));
        ol_inner.append(&gtk::Label::new(Some(&tr("Outline"))));
        ol_inner.append(&dropdown_arrow(12));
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
            let opt = gtk::Button::with_label(&tr(lbl));
            opt.add_css_class("flat");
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
            let opt = gtk::Button::with_label(&tr(lbl));
            opt.add_css_class("flat");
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
        fill_btn.set_sensitive(false);
        let fl_inner = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        fl_inner.set_halign(gtk::Align::Start);
        fl_inner.append(&make_svg_image(&mut svg_icons, "fill", 15));
        fl_inner.append(&gtk::Label::new(Some(&tr("Fill"))));
        fl_inner.append(&dropdown_arrow(12));
        fill_btn.set_child(Some(&fl_inner));
        let fl_pop = gtk::Popover::new();
        let fl_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        for (lbl, style) in [
            ("No fill", FillStyle::None),
            ("Solid color", FillStyle::Solid),
        ] {
            let opt = gtk::Button::with_label(&tr(lbl));
            opt.add_css_class("flat");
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
            let opt = gtk::Button::with_label(&tr(lbl));
            opt.add_css_class("flat");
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

        sf_col.append(&outline_btn);
        sf_col.append(&fill_btn);
        shapes_body.append(&shapes_grid);
        shapes_body.append(&sf_col);
        home_row.append(&ribbon_group(&shapes_body, &tr("Shapes")));

        // 6. Width & Hardness group
        let size_btn = gtk::MenuButton::new();
        size_btn.set_has_frame(false);
        size_btn.add_css_class("ribbon-large-btn");
        size_btn.set_valign(gtk::Align::Center);
        size_btn.set_tooltip_text(Some(&tr("Stroke width")));
        let sz_inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
        sz_inner.set_halign(gtk::Align::Center);
        sz_inner.set_valign(gtk::Align::Center);
        sz_inner.append(&make_svg_image(&mut svg_icons, "size", 22));
        let size_lbl = gtk::Label::new(Some("3 px"));
        sz_inner.append(&size_lbl);
        sz_inner.append(&dropdown_arrow(11));
        size_btn.set_child(Some(&sz_inner));

        let sz_pop = gtk::Popover::new();
        let sz_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        sz_box.set_margin_top(8);
        sz_box.set_margin_bottom(8);
        sz_box.set_margin_start(10);
        sz_box.set_margin_end(10);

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
        size_scale.set_size_request(150, -1);
        let size_spin = gtk::SpinButton::with_range(1.0, 200.0, 1.0);
        size_spin.set_value(3.0);
        custom_row.append(&size_scale);
        custom_row.append(&size_spin);
        sz_box.append(&gtk::Label::new(Some(&tr("Custom size (px):"))));
        sz_box.append(&custom_row);

        let hard_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let hardness_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        hardness_scale.set_value(100.0);
        hardness_scale.set_size_request(150, -1);
        let hardness_lbl = gtk::Label::new(Some("100%"));
        hardness_lbl.set_width_chars(4);
        hard_row.append(&hardness_scale);
        hard_row.append(&hardness_lbl);
        sz_box.append(&gtk::Label::new(Some(&tr("Edge hardness / falloff:"))));
        sz_box.append(&hard_row);

        let opac_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let opacity_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 1.0, 100.0, 1.0);
        opacity_scale.set_value(100.0);
        opacity_scale.set_size_request(150, -1);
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
        home_row.append(&ribbon_group(&size_btn, &tr("Width")));

        // 7. Colors group
        let (home_colors_body, color1_img, color2_img, custom_swatches) =
            build_colors_group(&cb, &active_color_slot, &mut svg_icons, fg_hex);
        home_row.append(&ribbon_group(&home_colors_body, &tr("Colors")));

        // 8. Cutout & Local AI group (Remove background + Smart erase)
        let ai_body = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let bg_btn = gtk::Button::new();
        bg_btn.add_css_class("flat");
        bg_btn.add_css_class("ribbon-large-btn");
        bg_btn.set_focus_on_click(false);
        bg_btn.set_valign(gtk::Align::Center);
        let bg_inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
        bg_inner.set_halign(gtk::Align::Center);
        bg_inner.set_valign(gtk::Align::Center);
        bg_inner.append(&make_svg_image(&mut svg_icons, "background", 22));
        let bg_lbl = gtk::Label::new(Some(&tr("Remove background")));
        bg_lbl.set_wrap(true);
        bg_lbl.set_justify(gtk::Justification::Center);
        bg_lbl.set_max_width_chars(10);
        bg_inner.append(&bg_lbl);
        bg_btn.set_child(Some(&bg_inner));
        {
            let on_act = cb.on_action.clone();
            bg_btn.connect_clicked(move |_| on_act("remove_background"));
        }

        let erase_btn = gtk::Button::new();
        erase_btn.add_css_class("flat");
        erase_btn.add_css_class("ribbon-large-btn");
        erase_btn.set_focus_on_click(false);
        erase_btn.set_valign(gtk::Align::Center);
        erase_btn.set_tooltip_text(Some(&tr("Smart erase (local AI)")));
        let er_inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
        er_inner.set_halign(gtk::Align::Center);
        er_inner.set_valign(gtk::Align::Center);
        er_inner.append(&make_svg_image(&mut svg_icons, "magic_eraser", 22));
        let er_lbl = gtk::Label::new(Some(&tr("Smart erase")));
        er_lbl.set_wrap(true);
        er_lbl.set_justify(gtk::Justification::Center);
        er_lbl.set_max_width_chars(10);
        er_inner.append(&er_lbl);
        erase_btn.set_child(Some(&er_inner));
        {
            let on_act = cb.on_action.clone();
            erase_btn.connect_clicked(move |_| on_act("smart_erase"));
        }

        ai_body.append(&bg_btn);
        ai_body.append(&erase_btn);
        home_row.append(&ribbon_group(&ai_body, &tr("Cutout")));

        // 9. Layers toggle group (matches Windows 11 MS Paint ribbon placement)
        let layers_btn = gtk::ToggleButton::new();
        layers_btn.add_css_class("flat");
        layers_btn.add_css_class("ribbon-large-btn");
        layers_btn.set_focus_on_click(false);
        layers_btn.set_valign(gtk::Align::Center);
        layers_btn.set_tooltip_text(Some(&format!("{} (Ctrl+Shift+L)", tr("Layers"))));
        let ly_inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
        ly_inner.set_halign(gtk::Align::Center);
        ly_inner.set_valign(gtk::Align::Center);
        ly_inner.append(&make_svg_image(&mut svg_icons, "layers", 22));
        ly_inner.append(&gtk::Label::new(Some(&tr("Layers"))));
        layers_btn.set_child(Some(&ly_inner));
        {
            let on_ly = cb.on_layers_toggled.clone();
            layers_btn.connect_toggled(move |b| on_ly(b.is_active()));
        }
        home_row.append(&ribbon_group(&layers_btn, &tr("Layers")));

        // 10. Contextual Text controls (appear inline right beside Layers when Text tool is active;
        // clicking outside the text box commits text automatically, just like MS Paint)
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
        font_dd.set_size_request(175, -1);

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

        // Wire inline text style updates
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

        home_row.append(&text_controls);

        let home_scroll = gtk::ScrolledWindow::new();
        home_scroll.set_vexpand(false);
        home_scroll.set_propagate_natural_height(true);
        home_scroll.set_vscrollbar_policy(gtk::PolicyType::Never);
        home_scroll.set_hscrollbar_policy(gtk::PolicyType::Automatic);
        home_scroll.add_css_class("ribbon-bar");
        home_scroll.set_child(Some(&home_row));
        stack.add_named(&home_scroll, Some("home"));

        // ======================= VIEW TAB =======================
        let view_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        view_row.set_vexpand(false);
        view_row.set_margin_start(4);
        view_row.set_margin_end(4);

        let zoom_body = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        for (lbl, act) in [
            ("Zoom in", "zoom_in"),
            ("Zoom out", "zoom_out"),
            ("100%", "actual_size"),
            ("Fit to window", "fit"),
        ] {
            let b = gtk::Button::new();
            b.add_css_class("flat");
            b.add_css_class("ribbon-large-btn");
            let inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
            inner.set_halign(gtk::Align::Center);
            inner.append(&make_svg_image(&mut svg_icons, "magnifier", 22));
            inner.append(&gtk::Label::new(Some(&tr(lbl))));
            b.set_child(Some(&inner));
            let on_act = cb.on_action.clone();
            b.connect_clicked(move |_| on_act(act));
            zoom_body.append(&b);
        }
        view_row.append(&ribbon_group(&zoom_body, "Zoom"));

        let show_col = gtk::Box::new(gtk::Orientation::Vertical, 1);
        let rulers_chk = gtk::CheckButton::with_label(&tr("Rulers"));
        rulers_chk.set_active(init_rulers);
        let grid_chk = gtk::CheckButton::with_label(&tr("Gridlines (400%+)"));
        grid_chk.set_active(init_grid);
        let status_chk = gtk::CheckButton::with_label(&tr("Status bar"));
        status_chk.set_active(init_status);
        let center_chk = gtk::CheckButton::with_label(&tr("Center canvas"));
        center_chk.set_active(init_center_canvas);
        {
            let f = cb.on_rulers.clone();
            rulers_chk.connect_toggled(move |c| f(c.is_active()));
        }
        {
            let f = cb.on_grid.clone();
            grid_chk.connect_toggled(move |c| f(c.is_active()));
        }
        {
            let f = cb.on_statusbar.clone();
            status_chk.connect_toggled(move |c| f(c.is_active()));
        }
        {
            let f = cb.on_center_canvas.clone();
            center_chk.connect_toggled(move |c| f(c.is_active()));
        }
        show_col.append(&rulers_chk);
        show_col.append(&grid_chk);
        show_col.append(&status_chk);
        show_col.append(&center_chk);
        view_row.append(&ribbon_group(&show_col, &tr("Show or hide")));

        let app_col = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let theme_dd = gtk::DropDown::from_strings(&[
            &tr("System theme"),
            &tr("Dark mode"),
            &tr("Light mode"),
        ]);
        theme_dd.set_selected(match init_theme {
            ThemeMode::System => 0,
            ThemeMode::Dark => 1,
            ThemeMode::Light => 2,
        });
        {
            let f = cb.on_theme.clone();
            theme_dd.connect_selected_notify(move |dd| {
                let mode = match dd.selected() {
                    1 => ThemeMode::Dark,
                    2 => ThemeMode::Light,
                    _ => ThemeMode::System,
                };
                f(mode);
            });
        }
        let aa_chk = gtk::CheckButton::with_label(&tr("Antialiasing"));
        aa_chk.set_active(init_aa);
        {
            let f = cb.on_antialias.clone();
            aa_chk.connect_toggled(move |c| f(c.is_active()));
        }
        app_col.append(&theme_dd);
        app_col.append(&aa_chk);
        view_row.append(&ribbon_group(&app_col, &tr("Appearance")));

        let view_scroll = gtk::ScrolledWindow::new();
        view_scroll.set_vexpand(false);
        view_scroll.set_propagate_natural_height(true);
        view_scroll.set_vscrollbar_policy(gtk::PolicyType::Never);
        view_scroll.set_hscrollbar_policy(gtk::PolicyType::Automatic);
        view_scroll.add_css_class("ribbon-bar");
        view_scroll.set_child(Some(&view_row));
        stack.add_named(&view_scroll, Some("view"));

        // Connect tab buttons to stack
        for (btn, name) in [(&tab_home, "home"), (&tab_view, "view")] {
            let s = stack.clone();
            btn.connect_toggled(move |b| {
                if b.is_active() {
                    s.set_visible_child_name(name);
                }
            });
        }

        // Keep canvas/text focus when clicking ribbon tool buttons
        for btn in tool_buttons.values() {
            btn.set_focus_on_click(false);
        }

        root.append(&stack);

        Self {
            root,
            tab_home,
            layers_btn,
            text_controls,
            tool_buttons,
            brush_icon,
            cut_btn,
            copy_btn,
            crop_btn,
            outline_btn,
            fill_btn,
            size_btn,
            size_lbl,
            size_scale,
            size_spin,
            color1_img,
            color2_img,
            active_color_slot,
            custom_swatches,
            rulers_chk,
            grid_chk,
            default_font,
            svg_icons,
            updating_ui,
            last_synced_tool: Cell::new(Tool::Brush),
        }
    }

    pub fn refresh_icons(&self) {
        let dark = is_dark_theme(&self.root);
        let color = if dark { "#eeeeec" } else { "#2e3436" };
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
        let color = if dark { "#eeeeec" } else { "#2e3436" };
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

        let prev_tool = self.last_synced_tool.replace(tool);
        let is_text = tool == Tool::Text;
        self.text_controls.set_visible(is_text);
        if is_text && prev_tool != Tool::Text {
            // Ensure Home tab is visible so the inline Text controls appear immediately
            self.tab_home.set_active(true);
        }

        self.cut_btn.set_sensitive(has_selection || is_text);
        self.copy_btn.set_sensitive(has_selection || is_text);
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
        self.size_lbl.set_text(&format!("{width} px"));
        self.updating_ui.set(false);
    }

    pub fn sync_colors(&self, primary: Rgba, secondary: Rgba) {
        self.color1_img
            .set_paintable(Some(&swatch_texture(primary, 26, 26)));
        self.color2_img
            .set_paintable(Some(&swatch_texture(secondary, 26, 26)));
    }

    pub fn add_custom_color(&self, color: Rgba) {
        // Slot 0 is the permanent Transparent swatch; custom colors fill 1..10
        let target = self
            .custom_swatches
            .iter()
            .skip(1)
            .find(|(_, _, cell)| cell.get().is_none())
            .or_else(|| self.custom_swatches.get(1));
        if let Some((btn, img, cell)) = target {
            cell.set(Some(color));
            img.set_paintable(Some(&swatch_texture(color, 18, 18)));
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

fn build_colors_group(
    cb: &RibbonCallbacks,
    active_color_slot: &Rc<Cell<u8>>,
    svg_icons: &mut Vec<(gtk::Image, Rc<RefCell<String>>, u32)>,
    fg_hex: &str,
) -> (gtk::Box, gtk::Image, gtk::Image, Vec<CustomSwatchEntry>) {
    let colors_body = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    colors_body.set_valign(gtk::Align::Center);

    let color1_img = gtk::Image::from_paintable(Some(&swatch_texture(Rgba::BLACK, 26, 26)));
    color1_img.set_pixel_size(26);
    let color1_btn = gtk::ToggleButton::new();
    color1_btn.add_css_class("flat");
    color1_btn.add_css_class("color-slot-btn");
    color1_btn.set_focus_on_click(false);
    color1_btn.set_valign(gtk::Align::Center);
    color1_btn.set_active(true);
    let c1_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
    c1_box.set_halign(gtk::Align::Center);
    c1_box.set_valign(gtk::Align::Center);
    c1_box.append(&color1_img);
    c1_box.append(&gtk::Label::new(Some(&tr("Color 1"))));
    color1_btn.set_child(Some(&c1_box));

    let color2_img = gtk::Image::from_paintable(Some(&swatch_texture(Rgba::WHITE, 26, 26)));
    color2_img.set_pixel_size(26);
    let color2_btn = gtk::ToggleButton::new();
    color2_btn.add_css_class("flat");
    color2_btn.add_css_class("color-slot-btn");
    color2_btn.set_focus_on_click(false);
    color2_btn.set_valign(gtk::Align::Center);
    color2_btn.set_group(Some(&color1_btn));
    let c2_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
    c2_box.set_halign(gtk::Align::Center);
    c2_box.set_valign(gtk::Align::Center);
    c2_box.append(&color2_img);
    c2_box.append(&gtk::Label::new(Some(&tr("Color 2"))));
    color2_btn.set_child(Some(&c2_box));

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

    let sw_grid = gtk::Grid::new();
    sw_grid.set_row_spacing(2);
    sw_grid.set_column_spacing(2);
    sw_grid.set_valign(gtk::Align::Center);

    let mut custom_swatches = Vec::new();
    for i in 0..30usize {
        let b = gtk::Button::new();
        b.add_css_class("flat");
        b.add_css_class("swatch-btn");
        b.set_focus_on_click(false);
        let col = DEFAULT_PALETTE
            .get(i)
            .copied()
            .or(if i == 20 { Some(Rgba::TRANSPARENT) } else { None });
        let cell = Rc::new(Cell::new(col));
        let tex = match col {
            Some(c) => swatch_texture(c, 18, 18),
            None => empty_swatch_texture(18, 18),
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

    let edit_colors_btn = gtk::Button::new();
    edit_colors_btn.add_css_class("flat");
    edit_colors_btn.add_css_class("ribbon-large-btn");
    edit_colors_btn.set_focus_on_click(false);
    edit_colors_btn.set_valign(gtk::Align::Center);
    let ec_inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
    ec_inner.set_halign(gtk::Align::Center);
    ec_inner.set_valign(gtk::Align::Center);
    let ec_img = gtk::Image::from_paintable(Some(&glyph_texture("colors", 22, fg_hex)));
    ec_img.set_pixel_size(22);
    svg_icons.push((ec_img.clone(), Rc::new(RefCell::new("colors".to_string())), 22));
    ec_inner.append(&ec_img);
    let ec_lbl = gtk::Label::new(Some(&tr("Edit colors")));
    ec_lbl.set_wrap(true);
    ec_lbl.set_justify(gtk::Justification::Center);
    ec_lbl.set_max_width_chars(8);
    ec_inner.append(&ec_lbl);
    edit_colors_btn.set_child(Some(&ec_inner));
    {
        let on_ec = cb.on_edit_color.clone();
        let slot = active_color_slot.clone();
        edit_colors_btn.connect_clicked(move |_| on_ec(slot.get() == 2));
    }

    colors_body.append(&color1_btn);
    colors_body.append(&color2_btn);
    colors_body.append(&sw_grid);
    colors_body.append(&edit_colors_btn);
    (colors_body, color1_img, color2_img, custom_swatches)
}

fn pick_default_font_index(families: &[String]) -> usize {
    for preferred in [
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
    img.set_opacity(0.72);
    img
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
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    row.set_halign(gtk::Align::Start);
    let img = gtk::Image::from_paintable(Some(&glyph_texture(key, 15, fg_hex)));
    img.set_pixel_size(15);
    svg_icons.push((img.clone(), Rc::new(RefCell::new(key.to_string())), 15));
    row.append(&img);
    row.append(&gtk::Label::new(Some(label)));
    b.set_child(Some(&row));
    b
}

fn list_system_fonts() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if let Some(display) = gdk::Display::default() {
        let _ = display;
    }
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
