use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::gdk;
use gtk::gio;
use gtk::prelude::*;
use paint_core::i18n::tr;
use paint_core::{ImageBuffer, Rgba, Tool};

use crate::ai_dialogs::{
    open_models_manager_dialog, open_object_select_dialog, open_smart_erase_dialog,
};
use crate::canvas_overlays::{LeftSlidersCallbacks, LeftToolSliders, ThumbnailPreview};
use crate::canvas_widget::CanvasWorkspace;
use crate::color_dialog::open_color_dialog;
use crate::config::{AppConfig, AppLanguage, ThemeMode, UiScale};
use crate::cutout_dialog::open_cutout_dialog;
use crate::dialogs;
use crate::icons::glyph_texture;
use crate::layers_panel::{LayersPanel, LayersPanelCallbacks};
use crate::ribbon::{Ribbon, RibbonCallbacks};
use crate::theme::{apply_theme_mode, apply_ui_scale, is_dark_theme, sync_fluent_palette};

pub const APP_ID: &str = "io.github.DjaboDev.LinuxPaint";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

type NextWindowAction = Box<dyn FnOnce(Rc<PaintAppWindow>)>;
type NextWindowActionCell = Rc<RefCell<Option<NextWindowAction>>>;

pub struct PaintAppWindow {
    pub window: gtk::ApplicationWindow,
    pub workspace: CanvasWorkspace,
    pub ribbon: Rc<Ribbon>,
    pub ribbon_reveal_strip: gtk::Box,
    pub left_sliders: Rc<LeftToolSliders>,
    pub thumbnail: Rc<ThumbnailPreview>,
    pub layers_panel: Rc<LayersPanel>,
    pub config: Rc<RefCell<AppConfig>>,
    pub title_label: gtk::Label,
    pub undo_btn: gtk::Button,
    pub redo_btn: gtk::Button,
    pub status_bar: gtk::Box,
    pub dim_lbl: gtk::Label,
    pub pos_lbl: gtk::Label,
    pub sel_group: gtk::Box,
    pub sel_sep: gtk::Separator,
    pub sel_lbl: gtk::Label,
    pub file_group: gtk::Box,
    pub file_sep: gtk::Separator,
    pub file_size_lbl: gtk::Label,
    pub zoom_lbl: gtk::Label,
    pub zoom_scale: gtk::Scale,
    pub file_pop: gtk::Popover,
    pub edit_pop: gtk::Popover,
    pub view_pop: gtk::Popover,
    pub recent_box: gtk::Box,
    pub rulers_chk_ico: gtk::Image,
    pub grid_chk_ico: gtk::Image,
    pub status_chk_ico: gtk::Image,
    pub thumb_chk_ico: gtk::Image,
    pub autohide_chk_ico: gtk::Image,
    pub center_chk_ico: gtk::Image,
    pub aa_chk_ico: gtk::Image,
    header_icons: Vec<(gtk::Image, &'static str, u32)>,
    last_draw_tool: Cell<Tool>,
}

impl PaintAppWindow {
    pub fn build(app: &gtk::Application, initial_file: Option<PathBuf>) -> Rc<Self> {
        Self::build_with_doc(app, initial_file, None)
    }

    pub fn build_with_doc(
        app: &gtk::Application,
        initial_file: Option<PathBuf>,
        carry_doc: Option<paint_core::Document>,
    ) -> Rc<Self> {
        let cfg = AppConfig::load();
        paint_core::i18n::set_language(cfg.language.into());
        apply_theme_mode(cfg.theme);
        apply_ui_scale(cfg.ui_scale);

        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title(format!("{} - Linux Paint", tr("Untitled")))
            .default_width(cfg.width.max(760))
            .default_height(cfg.height.max(480))
            .build();
        window.add_css_class("paint-window");
        if cfg.maximized {
            window.maximize();
        }

        let config = Rc::new(RefCell::new(cfg.clone()));

        let mut header_icons: Vec<(gtk::Image, &'static str, u32)> = Vec::new();
        let make_icon = |icons: &mut Vec<(gtk::Image, &'static str, u32)>,
                         key: &'static str,
                         size: u32| {
            let img = gtk::Image::from_paintable(Some(&glyph_texture(key, size, "#e6e6e6")));
            img.set_pixel_size(size as i32);
            icons.push((img.clone(), key, size));
            img
        };

        // ======================= ROW 1: COMPACT FLUENT TITLEBAR (26px) =======================
        let header = gtk::HeaderBar::new();
        header.add_css_class("paint-headerbar");
        header.set_show_title_buttons(true);

        let title_brand = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        title_brand.set_valign(gtk::Align::Center);
        let icon_bytes = glib::Bytes::from_static(include_bytes!("../../../assets/linux-paint.png"));
        if let Ok(tex) = gdk::Texture::from_bytes(&icon_bytes) {
            let app_ico = gtk::Image::from_paintable(Some(&tex));
            app_ico.set_pixel_size(16);
            title_brand.append(&app_ico);
        }
        let title_label = gtk::Label::new(Some(&format!("{} - Linux Paint", tr("Untitled"))));
        title_label.add_css_class("paint-title-text");
        title_brand.append(&title_label);
        header.pack_start(&title_brand);

        let empty_center = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header.set_title_widget(Some(&empty_center));
        window.set_titlebar(Some(&header));

        // ======================= ROW 2: COMPACT FLUENT MENU BAR (26px) =======================
        // File | Edit | View  |  Save  Export  Undo  Redo          [Settings ⚙]
        let menubar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        menubar.add_css_class("paint-menubar");
        menubar.set_vexpand(false);

        let make_menu_btn = |label: &str| {
            let btn = gtk::MenuButton::new();
            btn.set_has_frame(false);
            btn.add_css_class("paint-menu-btn");
            btn.set_child(Some(&gtk::Label::new(Some(&tr(label)))));
            let pop = gtk::Popover::new();
            pop.set_has_arrow(false);
            pop.set_autohide(false);
            pop.add_css_class("fluent-menu");
            pop.set_halign(gtk::Align::Start);
            let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 1);
            menu_box.set_size_request(238, -1);
            (btn, pop, menu_box)
        };

        let (file_btn, file_pop, file_menu_box) = make_menu_btn("File");
        let (edit_btn, edit_pop, edit_menu_box) = make_menu_btn("Edit");
        let (view_btn, view_pop, view_menu_box) = make_menu_btn("View");
        let recent_box = gtk::Box::new(gtk::Orientation::Vertical, 1);

        // Windows 11 MenuBar fluidity: hovering over a sibling top menu switches immediately when any menu is open!
        let top_menus = [
            (file_btn.clone(), file_pop.clone()),
            (edit_btn.clone(), edit_pop.clone()),
            (view_btn.clone(), view_pop.clone()),
        ];
        for (idx, (btn, pop)) in top_menus.iter().enumerate() {
            let others: Vec<gtk::Popover> = top_menus
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != idx)
                .map(|(_, (_, p))| p.clone())
                .collect();
            let my_pop = pop.clone();
            let motion = gtk::EventControllerMotion::new();
            motion.connect_enter(move |_, _, _| {
                if !my_pop.is_visible() && others.iter().any(|p| p.is_visible()) {
                    for p in &others {
                        if p.is_visible() {
                            p.popdown();
                        }
                    }
                    my_pop.popup();
                }
            });
            btn.add_controller(motion);

            let others_show: Vec<gtk::Popover> = top_menus
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != idx)
                .map(|(_, (_, p))| p.clone())
                .collect();
            pop.connect_show(move |_| {
                for p in &others_show {
                    if p.is_visible() {
                        p.popdown();
                    }
                }
            });
        }

        // Capture-phase click outside menubar / open top menu dismisses it cleanly (replaces autohide grab)
        {
            let click_dismiss = gtk::GestureClick::new();
            click_dismiss.set_propagation_phase(gtk::PropagationPhase::Capture);
            let win_c = window.clone();
            let menus_c = top_menus.clone();
            click_dismiss.connect_pressed(move |_, _, x, y| {
                let any_open = menus_c.iter().any(|(_, p)| p.is_visible());
                if !any_open {
                    return;
                }
                let inside = if let Some(picked) = win_c.pick(x, y, gtk::PickFlags::DEFAULT) {
                    menus_c.iter().any(|(b, p)| {
                        picked == *b.upcast_ref::<gtk::Widget>()
                            || picked.is_ancestor(b)
                            || picked == *p.upcast_ref::<gtk::Widget>()
                            || picked.is_ancestor(p)
                    })
                } else {
                    false
                };
                if !inside {
                    for (_, p) in &menus_c {
                        if p.is_visible() {
                            p.popdown();
                        }
                    }
                }
            });
            window.add_controller(click_dismiss);
        }

        let menubar_sep = gtk::Separator::new(gtk::Orientation::Vertical);
        menubar_sep.set_margin_start(3);
        menubar_sep.set_margin_end(3);
        menubar_sep.set_margin_top(4);
        menubar_sep.set_margin_bottom(4);

        let save_btn = gtk::Button::new();
        save_btn.add_css_class("flat");
        save_btn.add_css_class("paint-quick-btn");
        save_btn.set_focus_on_click(false);
        save_btn.set_tooltip_text(Some(&tr("Save (Ctrl+S)")));
        save_btn.set_child(Some(&make_icon(&mut header_icons, "save", 15)));

        let export_btn = gtk::Button::new();
        export_btn.add_css_class("flat");
        export_btn.add_css_class("paint-quick-btn");
        export_btn.set_focus_on_click(false);
        export_btn.set_tooltip_text(Some(&tr("Save as…")));
        export_btn.set_child(Some(&make_icon(&mut header_icons, "export", 15)));

        let undo_btn = gtk::Button::new();
        undo_btn.add_css_class("flat");
        undo_btn.add_css_class("paint-quick-btn");
        undo_btn.set_focus_on_click(false);
        undo_btn.set_tooltip_text(Some(&tr("Undo (Ctrl+Z)")));
        undo_btn.set_child(Some(&make_icon(&mut header_icons, "undo", 15)));
        undo_btn.set_sensitive(false);

        let redo_btn = gtk::Button::new();
        redo_btn.add_css_class("flat");
        redo_btn.add_css_class("paint-quick-btn");
        redo_btn.set_focus_on_click(false);
        redo_btn.set_tooltip_text(Some(&tr("Redo (Ctrl+Y)")));
        redo_btn.set_child(Some(&make_icon(&mut header_icons, "redo", 15)));
        redo_btn.set_sensitive(false);

        let menubar_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        menubar_spacer.set_hexpand(true);

        // Far-right Settings gear button (Windows 11 Paint style, no GNOME arrow!)
        let settings_btn = gtk::MenuButton::new();
        settings_btn.set_has_frame(false);
        settings_btn.add_css_class("paint-quick-btn");
        settings_btn.set_tooltip_text(Some(&tr("Settings")));
        settings_btn.set_child(Some(&make_icon(&mut header_icons, "settings", 15)));
        let settings_pop = gtk::Popover::new();
        settings_pop.set_has_arrow(false);
        settings_pop.add_css_class("fluent-menu");
        let settings_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        settings_box.set_margin_top(6);
        settings_box.set_margin_bottom(6);
        settings_box.set_margin_start(6);
        settings_box.set_margin_end(6);
        settings_box.set_size_request(218, -1);

        menubar.append(&file_btn);
        menubar.append(&edit_btn);
        menubar.append(&view_btn);
        menubar.append(&menubar_sep);
        menubar.append(&save_btn);
        menubar.append(&export_btn);
        menubar.append(&undo_btn);
        menubar.append(&redo_btn);
        menubar.append(&menubar_spacer);
        menubar.append(&settings_btn);

        // Workspace + Compact MS Paint 2026 Status Bar (26px)
        let workspace = CanvasWorkspace::new(cfg.show_rulers, cfg.center_canvas);
        {
            let mut st = workspace.state.borrow_mut();
            st.show_grid = cfg.show_grid;
            st.doc.antialias = cfg.antialias;
        }

        let status_bar = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        status_bar.add_css_class("statusbar");
        status_bar.set_vexpand(false);
        status_bar.set_visible(cfg.show_statusbar);

        let pos_group = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        pos_group.set_valign(gtk::Align::Center);
        pos_group.append(&make_icon(&mut header_icons, "status_pos", 13));
        let pos_lbl = gtk::Label::new(Some(""));
        pos_lbl.set_width_chars(12);
        pos_lbl.set_xalign(0.0);
        pos_group.append(&pos_lbl);

        let sel_group = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        sel_group.set_valign(gtk::Align::Center);
        sel_group.append(&make_icon(&mut header_icons, "select", 12));
        let sel_lbl = gtk::Label::new(Some(""));
        sel_lbl.set_xalign(0.0);
        sel_group.append(&sel_lbl);
        sel_group.set_visible(false);

        let dim_group = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        dim_group.set_valign(gtk::Align::Center);
        dim_group.append(&make_icon(&mut header_icons, "status_dim", 13));
        let dim_lbl = gtk::Label::new(Some("800 × 500 px"));
        dim_lbl.set_xalign(0.0);
        dim_group.append(&dim_lbl);

        let file_group = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        file_group.set_valign(gtk::Align::Center);
        file_group.append(&make_icon(&mut header_icons, "status_file", 13));
        let file_size_lbl = gtk::Label::new(Some(""));
        file_size_lbl.set_xalign(0.0);
        file_group.append(&file_size_lbl);
        file_group.set_visible(false);

        let sp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        sp.set_hexpand(true);

        // Right side of statusbar (MS Paint 2026 exact order): Fit | [100% ▾] | 🔍− | slider | 🔍+
        let fit_btn = gtk::Button::new();
        fit_btn.add_css_class("flat");
        fit_btn.add_css_class("ribbon-small-btn");
        fit_btn.set_focus_on_click(false);
        fit_btn.set_tooltip_text(Some(&tr("Fit to window")));
        fit_btn.set_child(Some(&make_icon(&mut header_icons, "fit_screen", 14)));

        let zoom_menu_btn = gtk::MenuButton::new();
        zoom_menu_btn.set_has_frame(false);
        zoom_menu_btn.add_css_class("status-zoom-btn");
        let zm_inner = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let zoom_lbl = gtk::Label::new(Some("100%"));
        zoom_lbl.set_width_chars(4);
        zoom_lbl.set_xalign(1.0);
        zm_inner.append(&zoom_lbl);
        zm_inner.append(&make_icon(&mut header_icons, "chevron_down", 9));
        zoom_menu_btn.set_child(Some(&zm_inner));

        let zoom_pop = gtk::Popover::new();
        zoom_pop.set_has_arrow(false);
        zoom_pop.add_css_class("fluent-menu");
        let zoom_pop_box = gtk::Box::new(gtk::Orientation::Vertical, 1);
        zoom_pop_box.set_size_request(110, -1);

        let zoom_minus = gtk::Button::new();
        zoom_minus.add_css_class("flat");
        zoom_minus.add_css_class("ribbon-small-btn");
        zoom_minus.set_focus_on_click(false);
        zoom_minus.set_tooltip_text(Some(&tr("Zoom out")));
        zoom_minus.set_child(Some(&make_icon(&mut header_icons, "zoom_out", 14)));

        let zoom_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, -2.0, 3.0, 0.1);
        zoom_scale.add_css_class("fluent-zoom-scale");
        zoom_scale.set_draw_value(false);
        zoom_scale.set_value(0.0);
        zoom_scale.set_size_request(110, -1);

        let zoom_plus = gtk::Button::new();
        zoom_plus.add_css_class("flat");
        zoom_plus.add_css_class("ribbon-small-btn");
        zoom_plus.set_focus_on_click(false);
        zoom_plus.set_tooltip_text(Some(&tr("Zoom in")));
        zoom_plus.set_child(Some(&make_icon(&mut header_icons, "zoom_in", 14)));

        let make_sb_sep = || {
            let s = gtk::Separator::new(gtk::Orientation::Vertical);
            s.set_margin_top(4);
            s.set_margin_bottom(4);
            s
        };

        let sel_sep = make_sb_sep();
        sel_sep.set_visible(false);
        let file_sep = make_sb_sep();
        file_sep.set_visible(false);

        status_bar.append(&pos_group);
        status_bar.append(&make_sb_sep());
        status_bar.append(&dim_group);
        status_bar.append(&sel_sep);
        status_bar.append(&sel_group);
        status_bar.append(&file_sep);
        status_bar.append(&file_group);
        status_bar.append(&sp);
        status_bar.append(&fit_btn);
        status_bar.append(&zoom_menu_btn);
        status_bar.append(&zoom_minus);
        status_bar.append(&zoom_scale);
        status_bar.append(&zoom_plus);

        // Deferred self-reference cell so callbacks inside Ribbon, Sliders & menus reach `PaintAppWindow`
        let this_cell: Rc<RefCell<Option<Rc<Self>>>> = Rc::new(RefCell::new(None));

        let dispatch_action: Rc<dyn Fn(&'static str)> = {
            let tc = this_cell.clone();
            Rc::new(move |action: &'static str| {
                if let Some(me) = tc.borrow().as_ref().cloned() {
                    me.handle_action(action);
                }
            })
        };

        // Populate zoom preset dropdown (`100% ▾`)
        for pct in [800, 400, 200, 100, 50, 25] {
            let b = gtk::Button::with_label(&format!("{pct}%"));
            b.add_css_class("flat");
            b.add_css_class("fluent-menu-item");
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_xalign(0.0);
            }
            let tc = this_cell.clone();
            let p = zoom_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                if let Some(me) = tc.borrow().as_ref().cloned() {
                    me.workspace.set_zoom_percent(pct);
                }
            });
            zoom_pop_box.append(&b);
        }
        zoom_pop.set_child(Some(&zoom_pop_box));
        zoom_menu_btn.set_popover(Some(&zoom_pop));

        // ======================= ROW 3: MS PAINT 2026 RIBBON =======================
        let ribbon = Rc::new(Ribbon::new(RibbonCallbacks {
            on_tool: {
                let tc = this_cell.clone();
                Rc::new(move |tool| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.set_tool(tool, true);
                    }
                })
            },
            on_brush_style: {
                let tc = this_cell.clone();
                Rc::new(move |style| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.state.borrow_mut().doc.brush_style = style;
                        me.set_tool(Tool::Brush, true);
                    }
                })
            },
            on_eraser_shape: {
                let tc = this_cell.clone();
                Rc::new(move |shape| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.state.borrow_mut().doc.eraser_shape = shape;
                        me.set_tool(Tool::Eraser, true);
                    }
                })
            },
            on_fill_tolerance: {
                let tc = this_cell.clone();
                Rc::new(move |tol| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.state.borrow_mut().doc.set_fill_tolerance(tol);
                        me.set_tool(Tool::Bucket, true);
                    }
                })
            },
            on_outline: {
                let tc = this_cell.clone();
                Rc::new(move |style| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        let refresh = {
                            let mut st = me.workspace.state.borrow_mut();
                            st.doc.outline_style = style;
                            if st.doc.has_active_shape() {
                                st.doc.refresh_active_shape();
                                true
                            } else {
                                false
                            }
                        };
                        if refresh {
                            me.workspace.redraw();
                        }
                    }
                })
            },
            on_fill: {
                let tc = this_cell.clone();
                Rc::new(move |style| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        let refresh = {
                            let mut st = me.workspace.state.borrow_mut();
                            if st.doc.tool == Tool::Bucket {
                                st.doc.bucket_fill = style.is_filled();
                            } else {
                                st.doc.fill_style = style;
                            }
                            if st.doc.has_active_shape() {
                                st.doc.refresh_active_shape();
                                true
                            } else {
                                false
                            }
                        };
                        if refresh {
                            me.workspace.redraw();
                        }
                    }
                })
            },
            on_color: {
                let tc = this_cell.clone();
                Rc::new(move |color, secondary| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.set_color(color, secondary);
                    }
                })
            },
            on_edit_color: {
                let tc = this_cell.clone();
                Rc::new(move |secondary| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.choose_color_dialog(secondary);
                    }
                })
            },
            on_action: dispatch_action.clone(),
            on_select_mode: {
                let tc = this_cell.clone();
                Rc::new(move |mode| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.magnetic_lasso_cancel();
                        me.workspace.state.borrow_mut().doc.selection_mode = mode;
                        let sf = me.config.borrow().ui_scale.factor();
                        me.ribbon.sync_selection_mode(mode, sf);
                        me.set_tool(Tool::Select, true);
                    }
                })
            },
            on_transparent_sel: {
                let tc = this_cell.clone();
                Rc::new(move |on| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.state.borrow_mut().doc.transparent_selection = on;
                        me.workspace.redraw();
                    }
                })
            },
            on_layers_toggled: {
                let tc = this_cell.clone();
                Rc::new(move |open| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.layers_panel.set_visible_panel(open);
                        me.thumbnail.set_layers_offset(open);
                        if open {
                            me.layers_panel.sync(&me.workspace.state.borrow().doc);
                        }
                    }
                })
            },
            on_toggle_auto_hide: {
                let tc = this_cell.clone();
                Rc::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.toggle_auto_hide_toolbar();
                    }
                })
            },
            on_text_style_changed: {
                let tc = this_cell.clone();
                Rc::new(move |style| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.state.borrow_mut().text_style = style;
                        me.workspace.apply_text_widget_style();
                        if me.workspace.state.borrow().active_text.is_some() {
                            me.workspace.text_view.grab_focus();
                        }
                    }
                })
            },
        }));

        // Reveal strip shown only when `auto_hide_toolbar` is enabled
        let ribbon_reveal_strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        ribbon_reveal_strip.add_css_class("ribbon-reveal-strip");
        let reveal_sp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        reveal_sp.set_hexpand(true);
        let reveal_btn = gtk::Button::new();
        reveal_btn.add_css_class("flat");
        reveal_btn.add_css_class("ribbon-collapse-btn");
        reveal_btn.set_focus_on_click(false);
        reveal_btn.set_tooltip_text(Some(&tr("Always show toolbar")));
        reveal_btn.set_child(Some(&make_icon(&mut header_icons, "chevron_down", 11)));
        {
            let tc = this_cell.clone();
            reveal_btn.connect_clicked(move |_| {
                if let Some(me) = tc.borrow().as_ref().cloned() {
                    me.toggle_auto_hide_toolbar();
                }
            });
        }
        ribbon_reveal_strip.append(&reveal_sp);
        ribbon_reveal_strip.append(&reveal_btn);
        ribbon.root.set_visible(!cfg.auto_hide_toolbar);
        ribbon_reveal_strip.set_visible(cfg.auto_hide_toolbar);

        // Sync initial font family with the floating text pill's sans-serif default
        workspace.state.borrow_mut().text_style.family = ribbon.default_font.clone();

        // ======================= LEFT VERTICAL SLIDERS & THUMBNAIL OVERLAYS =======================
        let left_sliders = Rc::new(LeftToolSliders::new(LeftSlidersCallbacks {
            on_width: {
                let tc = this_cell.clone();
                Rc::new(move |w| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.set_width(w);
                    }
                })
            },
            on_opacity: {
                let tc = this_cell.clone();
                Rc::new(move |o| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        let refresh = {
                            let mut st = me.workspace.state.borrow_mut();
                            st.doc.set_opacity(o);
                            if st.doc.has_active_shape() {
                                st.doc.refresh_active_shape();
                                true
                            } else {
                                false
                            }
                        };
                        if refresh {
                            me.workspace.redraw();
                        }
                    }
                })
            },
            on_hardness: {
                let tc = this_cell.clone();
                Rc::new(move |h| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        let refresh = {
                            let mut st = me.workspace.state.borrow_mut();
                            st.doc.set_hardness(h);
                            if st.doc.has_active_shape() {
                                st.doc.refresh_active_shape();
                                true
                            } else {
                                false
                            }
                        };
                        if refresh {
                            me.workspace.redraw();
                        }
                    }
                })
            },
            on_tolerance: {
                let tc = this_cell.clone();
                Rc::new(move |tol| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.state.borrow_mut().doc.set_fill_tolerance(tol);
                    }
                })
            },
        }));

        let thumbnail = Rc::new(ThumbnailPreview::new({
            let tc = this_cell.clone();
            Rc::new(move || {
                if let Some(me) = tc.borrow().as_ref().cloned() {
                    me.toggle_thumbnail();
                }
            })
        }));
        thumbnail.set_visible_card(cfg.show_thumbnail);

        // ======================= FLUENT MENU BUILDERS (ICONS + SHORTCUTS + ✓ TOGGLES) =======================
        let make_sep = || {
            let s = gtk::Separator::new(gtk::Orientation::Horizontal);
            s.add_css_class("fluent-menu-sep");
            s
        };

        let add_menu_btn = |icons: &mut Vec<(gtk::Image, &'static str, u32)>,
                            container: &gtk::Box,
                            icon_key: &'static str,
                            label: &str,
                            shortcut: Option<&str>,
                            act: &'static str,
                            pop: &gtk::Popover,
                            disp: &Rc<dyn Fn(&'static str)>| {
            let b = gtk::Button::new();
            b.add_css_class("flat");
            b.add_css_class("fluent-menu-item");
            b.set_halign(gtk::Align::Fill);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
            row.append(&make_icon(icons, icon_key, 15));
            let l = gtk::Label::new(Some(&tr(label)));
            l.set_xalign(0.0);
            l.set_hexpand(true);
            row.append(&l);
            if let Some(sc) = shortcut {
                let s = gtk::Label::new(Some(sc));
                s.add_css_class("fluent-menu-shortcut");
                row.append(&s);
            }
            b.set_child(Some(&row));
            let d = disp.clone();
            let p = pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                d(act);
            });
            container.append(&b);
        };

        let add_submenu_toggle = |icons: &mut Vec<(gtk::Image, &'static str, u32)>,
                                  container: &gtk::Box,
                                  icon_key: &'static str,
                                  label: &str,
                                  sub_content: &gtk::Box| {
            let rev = gtk::Revealer::new();
            rev.set_transition_type(gtk::RevealerTransitionType::SlideDown);
            rev.set_reveal_child(false);
            sub_content.set_margin_start(22);
            sub_content.set_margin_bottom(2);
            rev.set_child(Some(sub_content));

            let b = gtk::Button::new();
            b.add_css_class("flat");
            b.add_css_class("fluent-menu-item");
            b.set_halign(gtk::Align::Fill);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
            row.append(&make_icon(icons, icon_key, 15));
            let l = gtk::Label::new(Some(&tr(label)));
            l.set_xalign(0.0);
            l.set_hexpand(true);
            row.append(&l);
            row.append(&make_icon(icons, "chevron_right", 12));
            b.set_child(Some(&row));

            let r_c = rev.clone();
            b.connect_clicked(move |_| r_c.set_reveal_child(!r_c.reveals_child()));
            container.append(&b);
            container.append(&rev);
        };

        let add_check_item = |icons: &mut Vec<(gtk::Image, &'static str, u32)>,
                              container: &gtk::Box,
                              label: &str,
                              shortcut: Option<&str>,
                              active: bool,
                              pop: &gtk::Popover,
                              on_click: Box<dyn Fn()>| {
            let b = gtk::Button::new();
            b.add_css_class("flat");
            b.add_css_class("fluent-menu-item");
            b.set_halign(gtk::Align::Fill);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
            let chk = make_icon(icons, "check", 14);
            chk.set_opacity(if active { 1.0 } else { 0.0 });
            row.append(&chk);
            let l = gtk::Label::new(Some(&tr(label)));
            l.set_xalign(0.0);
            l.set_hexpand(true);
            row.append(&l);
            if let Some(sc) = shortcut {
                let s = gtk::Label::new(Some(sc));
                s.add_css_class("fluent-menu-shortcut");
                row.append(&s);
            }
            b.set_child(Some(&row));
            let p = pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                on_click();
            });
            container.append(&b);
            chk
        };

        // ---- Populate File Menu (1:1 with MS Paint 2026 screenshot!) ----
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "new",
            "New",
            Some("Ctrl+N"),
            "new",
            &file_pop,
            &dispatch_action,
        );
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "new",
            "New (Transparent)",
            Some("Ctrl+Shift+N"),
            "new_transparent",
            &file_pop,
            &dispatch_action,
        );
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "open",
            "Open…",
            Some("Ctrl+O"),
            "open",
            &file_pop,
            &dispatch_action,
        );
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "import_canvas",
            "Import to canvas",
            None,
            "paste_from",
            &file_pop,
            &dispatch_action,
        );
        add_submenu_toggle(
            &mut header_icons,
            &file_menu_box,
            "recent",
            "Recent",
            &recent_box,
        );
        file_menu_box.append(&make_sep());
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "save",
            "Save",
            Some("Ctrl+S"),
            "save",
            &file_pop,
            &dispatch_action,
        );

        // Save as > submenu (PNG, JPEG, BMP, GIF, WebP, Other format)
        let save_as_sub = gtk::Box::new(gtk::Orientation::Vertical, 1);
        for (lbl, act) in [
            ("PNG picture", "save_as_png"),
            ("JPEG picture", "save_as_jpg"),
            ("BMP picture", "save_as_bmp"),
            ("GIF picture", "save_as_gif"),
            ("WebP picture", "save_as_webp"),
            ("Other format…", "save_as"),
        ] {
            let b = gtk::Button::with_label(&tr(lbl));
            b.add_css_class("flat");
            b.add_css_class("fluent-menu-item");
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_xalign(0.0);
            }
            let d = dispatch_action.clone();
            let p = file_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                d(act);
            });
            save_as_sub.append(&b);
        }
        add_submenu_toggle(
            &mut header_icons,
            &file_menu_box,
            "save_as",
            "Save as",
            &save_as_sub,
        );

        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "save_project",
            "Save as project",
            Some("Ctrl+Shift+S"),
            "save_project",
            &file_pop,
            &dispatch_action,
        );
        file_menu_box.append(&make_sep());
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "print",
            "Print…",
            Some("Ctrl+P"),
            "print",
            &file_pop,
            &dispatch_action,
        );
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "folder",
            "Open containing folder",
            None,
            "open_folder",
            &file_pop,
            &dispatch_action,
        );
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "wallpaper",
            "Set as desktop background",
            None,
            "set_wallpaper",
            &file_pop,
            &dispatch_action,
        );
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "properties",
            "Image properties",
            Some("Ctrl+E"),
            "canvas_size",
            &file_pop,
            &dispatch_action,
        );
        file_menu_box.append(&make_sep());
        add_menu_btn(
            &mut header_icons,
            &file_menu_box,
            "exit",
            "Quit",
            Some("Ctrl+Q"),
            "quit",
            &file_pop,
            &dispatch_action,
        );
        file_pop.set_child(Some(&file_menu_box));
        file_btn.set_popover(Some(&file_pop));

        // ---- Populate Edit Menu (complete icons + shortcuts) ----
        for (ico, lbl, sc, act) in [
            ("undo", "Undo", Some("Ctrl+Z"), "undo"),
            ("redo", "Redo", Some("Ctrl+Y"), "redo"),
        ] {
            add_menu_btn(
                &mut header_icons,
                &edit_menu_box,
                ico,
                lbl,
                sc,
                act,
                &edit_pop,
                &dispatch_action,
            );
        }
        edit_menu_box.append(&make_sep());
        for (ico, lbl, sc, act) in [
            ("cut", "Cut", Some("Ctrl+X"), "cut"),
            ("copy", "Copy", Some("Ctrl+C"), "copy"),
            ("paste", "Paste", Some("Ctrl+V"), "paste"),
            ("import_canvas", "Paste from…", None, "paste_from"),
        ] {
            add_menu_btn(
                &mut header_icons,
                &edit_menu_box,
                ico,
                lbl,
                sc,
                act,
                &edit_pop,
                &dispatch_action,
            );
        }
        edit_menu_box.append(&make_sep());
        for (ico, lbl, sc, act) in [
            ("trash", "Delete", Some("Del"), "delete"),
            ("select_all", "Select all", Some("Ctrl+A"), "select_all"),
            ("invert_sel", "Invert selection", None, "invert_selection"),
        ] {
            add_menu_btn(
                &mut header_icons,
                &edit_menu_box,
                ico,
                lbl,
                sc,
                act,
                &edit_pop,
                &dispatch_action,
            );
        }
        edit_menu_box.append(&make_sep());
        for (ico, lbl, sc, act) in [
            ("crop", "Crop", Some("Ctrl+Shift+X"), "crop"),
            ("resize", "Resize and skew…", Some("Ctrl+W"), "resize"),
            ("rotate", "Rotate clockwise 90°", Some("Ctrl+]"), "rotate90"),
            ("flip_h", "Flip horizontal", Some("Ctrl+Shift+H"), "flip_h"),
            ("invert_colors", "Invert colors", Some("Ctrl+Shift+I"), "invert"),
            ("eraser", "Clear image", None, "clear"),
            ("bg_tile", "Clear to transparent", None, "clear_transparent"),
        ] {
            add_menu_btn(
                &mut header_icons,
                &edit_menu_box,
                ico,
                lbl,
                sc,
                act,
                &edit_pop,
                &dispatch_action,
            );
        }
        edit_pop.set_child(Some(&edit_menu_box));
        edit_btn.set_popover(Some(&edit_pop));

        // ---- Populate View Menu (icons + crisp ✓ toggles, 100% PT-BR!) ----
        for (ico, lbl, sc, act) in [
            ("zoom_in", "Zoom in", Some("Ctrl++"), "zoom_in"),
            ("zoom_out", "Zoom out", Some("Ctrl+-"), "zoom_out"),
            ("zoom_100", "100%", Some("Ctrl+0"), "actual_size"),
            ("fit_screen", "Fit to window", Some("Ctrl+1"), "fit"),
        ] {
            add_menu_btn(
                &mut header_icons,
                &view_menu_box,
                ico,
                lbl,
                sc,
                act,
                &view_pop,
                &dispatch_action,
            );
        }
        view_menu_box.append(&make_sep());

        let rulers_chk_ico = add_check_item(
            &mut header_icons,
            &view_menu_box,
            "Rulers",
            Some("Ctrl+R"),
            cfg.show_rulers,
            &view_pop,
            {
                let tc = this_cell.clone();
                Box::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.toggle_rulers();
                    }
                })
            },
        );
        let grid_chk_ico = add_check_item(
            &mut header_icons,
            &view_menu_box,
            "Gridlines",
            Some("Ctrl+G"),
            cfg.show_grid,
            &view_pop,
            {
                let tc = this_cell.clone();
                Box::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.toggle_grid();
                    }
                })
            },
        );
        let status_chk_ico = add_check_item(
            &mut header_icons,
            &view_menu_box,
            "Status bar",
            None,
            cfg.show_statusbar,
            &view_pop,
            {
                let tc = this_cell.clone();
                Box::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.toggle_statusbar();
                    }
                })
            },
        );
        let thumb_chk_ico = add_check_item(
            &mut header_icons,
            &view_menu_box,
            "Thumbnail",
            None,
            cfg.show_thumbnail,
            &view_pop,
            {
                let tc = this_cell.clone();
                Box::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.toggle_thumbnail();
                    }
                })
            },
        );
        let autohide_chk_ico = add_check_item(
            &mut header_icons,
            &view_menu_box,
            "Automatically hide toolbar",
            None,
            cfg.auto_hide_toolbar,
            &view_pop,
            {
                let tc = this_cell.clone();
                Box::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.toggle_auto_hide_toolbar();
                    }
                })
            },
        );
        view_menu_box.append(&make_sep());
        let center_chk_ico = add_check_item(
            &mut header_icons,
            &view_menu_box,
            "Center canvas",
            None,
            cfg.center_canvas,
            &view_pop,
            {
                let tc = this_cell.clone();
                Box::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.toggle_center_canvas();
                    }
                })
            },
        );
        let aa_chk_ico = add_check_item(
            &mut header_icons,
            &view_menu_box,
            "Smooth edges",
            None,
            cfg.antialias,
            &view_pop,
            {
                let tc = this_cell.clone();
                Box::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.toggle_antialias();
                    }
                })
            },
        );
        view_menu_box.append(&make_sep());
        add_menu_btn(
            &mut header_icons,
            &view_menu_box,
            "fullscreen",
            "Full screen",
            Some("F11"),
            "fullscreen",
            &view_pop,
            &dispatch_action,
        );
        view_pop.set_child(Some(&view_menu_box));
        view_btn.set_popover(Some(&view_pop));

        // ---- Populate Settings (⚙) Menu ----
        let theme_lbl = gtk::Label::new(Some(&tr("Theme")));
        theme_lbl.set_xalign(0.0);
        theme_lbl.add_css_class("fluent-menu-header");
        settings_box.append(&theme_lbl);

        let theme_labels = [tr("System theme"), tr("Dark mode"), tr("Light mode")];
        let theme_refs: Vec<&str> = theme_labels.iter().map(|s| s.as_str()).collect();
        let theme_drop = gtk::DropDown::from_strings(&theme_refs);
        theme_drop.set_selected(match cfg.theme {
            ThemeMode::System => 0,
            ThemeMode::Dark => 1,
            ThemeMode::Light => 2,
        });
        {
            let tc = this_cell.clone();
            theme_drop.connect_selected_notify(move |dd| {
                let mode = match dd.selected() {
                    1 => ThemeMode::Dark,
                    2 => ThemeMode::Light,
                    _ => ThemeMode::System,
                };
                if let Some(me) = tc.borrow().as_ref().cloned() {
                    apply_theme_mode(mode);
                    me.config.borrow_mut().theme = mode;
                    me.config.borrow().save();
                    let me_ref = me.clone();
                    glib::idle_add_local_once(move || {
                        me_ref.refresh_all_icons();
                    });
                }
            });
        }
        settings_box.append(&theme_drop);

        // Interface Scale selector (Default 100% / Medium 115% / Large 130%)
        let scale_lbl = gtk::Label::new(Some(&tr("Interface scale")));
        scale_lbl.set_xalign(0.0);
        scale_lbl.add_css_class("fluent-menu-header");
        settings_box.append(&scale_lbl);

        let scale_labels = [
            tr("Default (100%)"),
            tr("Medium (115%)"),
            tr("Large (130%)"),
        ];
        let scale_refs: Vec<&str> = scale_labels.iter().map(|s| s.as_str()).collect();
        let scale_drop = gtk::DropDown::from_strings(&scale_refs);
        scale_drop.set_selected(match cfg.ui_scale {
            UiScale::Default => 0,
            UiScale::Medium => 1,
            UiScale::Large => 2,
        });
        {
            let tc = this_cell.clone();
            scale_drop.connect_selected_notify(move |dd| {
                let sc = match dd.selected() {
                    1 => UiScale::Medium,
                    2 => UiScale::Large,
                    _ => UiScale::Default,
                };
                if let Some(me) = tc.borrow().as_ref().cloned() {
                    apply_ui_scale(sc);
                    me.config.borrow_mut().ui_scale = sc;
                    me.config.borrow().save();
                    let me_ref = me.clone();
                    glib::idle_add_local_once(move || {
                        me_ref.refresh_all_icons();
                    });
                }
            });
        }
        settings_box.append(&scale_drop);

        // Language selector (English default + Português (Brasil)) with seamless instant reload
        let lang_lbl = gtk::Label::new(Some(&tr("Language")));
        lang_lbl.set_xalign(0.0);
        lang_lbl.add_css_class("fluent-menu-header");
        settings_box.append(&lang_lbl);

        let lang_drop = gtk::DropDown::from_strings(&["English", "Português (Brasil)"]);
        lang_drop.set_selected(match cfg.language {
            AppLanguage::En => 0,
            AppLanguage::Pt => 1,
        });
        {
            let tc = this_cell.clone();
            let app_c = app.clone();
            let pop_c = settings_pop.clone();
            lang_drop.connect_selected_notify(move |dd| {
                let lang = if dd.selected() == 1 {
                    AppLanguage::Pt
                } else {
                    AppLanguage::En
                };
                if let Some(me) = tc.borrow().as_ref().cloned() {
                    if me.config.borrow().language == lang {
                        return;
                    }
                    me.workspace.commit_text();
                    {
                        let mut cfg = me.config.borrow_mut();
                        cfg.language = lang;
                        cfg.save();
                    }
                    paint_core::i18n::set_language(lang.into());
                    pop_c.popdown();
                    let carried = me.workspace.state.borrow().doc.clone();
                    // Close old window cleanly without unsaved prompt after opening the localized replacement
                    me.workspace.state.borrow_mut().doc.dirty = false;
                    let old_win = me.window.clone();
                    let app_re = app_c.clone();
                    glib::idle_add_local_once(move || {
                        let _ = PaintAppWindow::build_with_doc(&app_re, None, Some(carried));
                        old_win.close();
                    });
                }
            });
        }
        settings_box.append(&lang_drop);

        settings_box.append(&make_sep());
        for (ico, lbl, sc, act) in [
            ("properties", "Keyboard shortcuts…", Some("Ctrl+/"), "shortcuts"),
            ("document", "About Linux Paint", None, "about"),
        ] {
            add_menu_btn(
                &mut header_icons,
                &settings_box,
                ico,
                lbl,
                sc,
                act,
                &settings_pop,
                &dispatch_action,
            );
        }
        settings_pop.set_child(Some(&settings_box));
        settings_btn.set_popover(Some(&settings_pop));

        // ---- Canvas Right-Click Context Menu ----
        let canvas_ctx_pop = gtk::Popover::new();
        canvas_ctx_pop.set_has_arrow(false);
        canvas_ctx_pop.add_css_class("fluent-menu");
        canvas_ctx_pop.set_parent(&workspace.drawing_area);
        {
            let p_destroy = canvas_ctx_pop.clone();
            workspace
                .drawing_area
                .connect_destroy(move |_| p_destroy.unparent());
        }
        let ctx_box = gtk::Box::new(gtk::Orientation::Vertical, 1);
        ctx_box.set_size_request(210, -1);
        for (ico, lbl, sc, act) in [
            ("cut", "Cut", Some("Ctrl+X"), "cut"),
            ("copy", "Copy", Some("Ctrl+C"), "copy"),
            ("paste", "Paste", Some("Ctrl+V"), "paste"),
        ] {
            add_menu_btn(
                &mut header_icons,
                &ctx_box,
                ico,
                lbl,
                sc,
                act,
                &canvas_ctx_pop,
                &dispatch_action,
            );
        }
        ctx_box.append(&make_sep());
        for (ico, lbl, sc, act) in [
            ("crop", "Crop", Some("Ctrl+Shift+X"), "crop"),
            ("invert_sel", "Invert selection", None, "invert_selection"),
            ("invert_colors", "Invert colors", Some("Ctrl+Shift+I"), "invert"),
            ("resize", "Resize and skew…", Some("Ctrl+W"), "resize"),
            ("trash", "Delete", Some("Del"), "delete"),
        ] {
            add_menu_btn(
                &mut header_icons,
                &ctx_box,
                ico,
                lbl,
                sc,
                act,
                &canvas_ctx_pop,
                &dispatch_action,
            );
        }
        canvas_ctx_pop.set_child(Some(&ctx_box));

        // Slim floating right-hand Layers card (MS Paint 2026 overlay style)
        let layers_panel = Rc::new(LayersPanel::new(LayersPanelCallbacks {
            on_select: {
                let tc = this_cell.clone();
                Rc::new(move |idx| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.commit_text();
                        me.workspace.state.borrow_mut().doc.select_layer(idx);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_add: {
                let tc = this_cell.clone();
                Rc::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.commit_text();
                        me.workspace.state.borrow_mut().doc.add_layer(None);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_duplicate: {
                let tc = this_cell.clone();
                Rc::new(move |idx| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.commit_text();
                        me.workspace.state.borrow_mut().doc.duplicate_layer(idx);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_remove: {
                let tc = this_cell.clone();
                Rc::new(move |idx| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.commit_text();
                        me.workspace.state.borrow_mut().doc.remove_layer(idx);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_move_up: {
                let tc = this_cell.clone();
                Rc::new(move |idx| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.commit_text();
                        me.workspace.state.borrow_mut().doc.move_layer_up(idx);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_move_down: {
                let tc = this_cell.clone();
                Rc::new(move |idx| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.commit_text();
                        me.workspace.state.borrow_mut().doc.move_layer_down(idx);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_merge_down: {
                let tc = this_cell.clone();
                Rc::new(move |idx| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.commit_text();
                        me.workspace.state.borrow_mut().doc.merge_layer_down(idx);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_flatten: {
                let tc = this_cell.clone();
                Rc::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace.commit_text();
                        me.workspace.state.borrow_mut().doc.flatten_layers();
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_toggle_visible: {
                let tc = this_cell.clone();
                Rc::new(move |idx, visible| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace
                            .state
                            .borrow_mut()
                            .doc
                            .set_layer_visible(idx, visible);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_opacity: {
                let tc = this_cell.clone();
                Rc::new(move |idx, opacity| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace
                            .state
                            .borrow_mut()
                            .doc
                            .set_layer_opacity(idx, opacity);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_blend_mode: {
                let tc = this_cell.clone();
                Rc::new(move |idx, mode| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace
                            .state
                            .borrow_mut()
                            .doc
                            .set_layer_blend_mode(idx, mode);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_rename: {
                let tc = this_cell.clone();
                Rc::new(move |idx, name| {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.workspace
                            .state
                            .borrow_mut()
                            .doc
                            .rename_layer(idx, name);
                        me.sync_ui_state();
                    }
                })
            },
            on_bg_fill_secondary: {
                let tc = this_cell.clone();
                Rc::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        let mut st = me.workspace.state.borrow_mut();
                        let prev = st.doc.active_layer;
                        st.doc.select_layer(0);
                        let bg = st.doc.secondary;
                        st.doc.clear(bg);
                        st.doc.select_layer(prev);
                        drop(st);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
            on_bg_make_transparent: {
                let tc = this_cell.clone();
                Rc::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        let mut st = me.workspace.state.borrow_mut();
                        let prev = st.doc.active_layer;
                        st.doc.select_layer(0);
                        st.doc.clear(Rgba::TRANSPARENT);
                        st.doc.select_layer(prev);
                        drop(st);
                        me.workspace.redraw();
                        me.sync_ui_state();
                    }
                })
            },
        }));

        // Main vertical layout:
        // Menu Bar -> Compact Ribbon (+ reveal strip) -> Workspace Overlay (4 floating MS Paint 2026 cards) -> Compact Status Bar
        let workspace_overlay = gtk::Overlay::new();
        workspace_overlay.set_hexpand(true);
        workspace_overlay.set_vexpand(true);
        workspace_overlay.set_child(Some(&workspace.root));

        workspace_overlay.add_overlay(&ribbon.text_pill);
        workspace_overlay.set_measure_overlay(&ribbon.text_pill, false);

        workspace_overlay.add_overlay(&left_sliders.container);
        workspace_overlay.set_measure_overlay(&left_sliders.container, false);

        workspace_overlay.add_overlay(&thumbnail.container);
        workspace_overlay.set_measure_overlay(&thumbnail.container, false);

        workspace_overlay.add_overlay(&layers_panel.container);
        workspace_overlay.set_measure_overlay(&layers_panel.container, false);

        let main_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        main_box.append(&menubar);
        main_box.append(&ribbon.root);
        main_box.append(&ribbon_reveal_strip);
        main_box.append(&workspace_overlay);
        main_box.append(&status_bar);
        window.set_child(Some(&main_box));

        let me = Rc::new(Self {
            window: window.clone(),
            workspace: workspace.clone(),
            ribbon: ribbon.clone(),
            ribbon_reveal_strip,
            left_sliders: left_sliders.clone(),
            thumbnail: thumbnail.clone(),
            layers_panel: layers_panel.clone(),
            config,
            title_label,
            undo_btn: undo_btn.clone(),
            redo_btn: redo_btn.clone(),
            status_bar,
            dim_lbl,
            pos_lbl,
            sel_group,
            sel_sep,
            sel_lbl,
            file_group,
            file_sep,
            file_size_lbl,
            zoom_lbl,
            zoom_scale: zoom_scale.clone(),
            file_pop: file_pop.clone(),
            edit_pop: edit_pop.clone(),
            view_pop: view_pop.clone(),
            recent_box,
            rulers_chk_ico,
            grid_chk_ico,
            status_chk_ico,
            thumb_chk_ico,
            autohide_chk_ico,
            center_chk_ico,
            aa_chk_ico,
            header_icons,
            last_draw_tool: Cell::new(Tool::Brush),
        });
        *this_cell.borrow_mut() = Some(me.clone());

        // Quick-access buttons
        {
            let m = me.clone();
            save_btn.connect_clicked(move |_| m.handle_action("save"));
        }
        {
            let m = me.clone();
            export_btn.connect_clicked(move |_| m.handle_action("save_as"));
        }
        {
            let m = me.clone();
            undo_btn.connect_clicked(move |_| m.handle_action("undo"));
        }
        {
            let m = me.clone();
            redo_btn.connect_clicked(move |_| m.handle_action("redo"));
        }
        {
            let m = me.clone();
            fit_btn.connect_clicked(move |_| m.handle_action("fit"));
        }

        // Statusbar zoom controls
        {
            let m = me.clone();
            zoom_minus.connect_clicked(move |_| {
                let z = m.workspace.zoom_percent();
                m.workspace.set_zoom_percent((z - 25).max(25));
            });
        }
        {
            let m = me.clone();
            zoom_plus.connect_clicked(move |_| {
                let z = m.workspace.zoom_percent();
                m.workspace.set_zoom_percent((z + 25).min(800));
            });
        }
        let zoom_guard = Rc::new(Cell::new(false));
        {
            let m = me.clone();
            let g = zoom_guard.clone();
            zoom_scale.connect_value_changed(move |sc| {
                if !g.get() {
                    let pct = (100.0 * 2.0f64.powf(sc.value())).round().clamp(25.0, 800.0) as i32;
                    m.workspace.set_zoom_percent(pct);
                }
            });
        }

        // Workspace callbacks
        {
            let m = me.clone();
            workspace.connect_change(move || m.sync_ui_state());
        }
        {
            let m = me.clone();
            workspace.connect_pointer(move |pt| {
                if let Some((x, y)) = pt {
                    m.pos_lbl.set_text(&format!("{x}, {y} px"));
                } else {
                    m.pos_lbl.set_text("");
                }
                let sel_text = {
                    let st = m.workspace.state.borrow();
                    st.doc
                        .selection
                        .as_ref()
                        .filter(|s| !s.is_empty())
                        .map(|s| format!("{} × {} px", s.bounds.w, s.bounds.h))
                        .or_else(|| {
                            st.doc
                                .active_shape
                                .as_ref()
                                .map(|sh| sh.bounds())
                                .map(|b| format!("{} × {} px", b.w, b.h))
                        })
                        .unwrap_or_default()
                };
                let has_sel = !sel_text.is_empty();
                m.sel_lbl.set_text(&sel_text);
                m.sel_group.set_visible(has_sel);
                m.sel_sep.set_visible(has_sel);
            });
        }
        {
            let m = me.clone();
            let g = zoom_guard.clone();
            workspace.connect_zoom(move |pct| {
                g.set(true);
                let slider_v = ((pct as f64) / 100.0).log2().clamp(-2.0, 3.0);
                m.zoom_scale.set_value(slider_v);
                m.zoom_lbl.set_text(&format!("{pct}%"));
                g.set(false);
            });
        }
        {
            let m = me.clone();
            workspace.connect_pick(move |color, secondary| {
                m.set_color(color, secondary);
                let prev = m.last_draw_tool.get();
                if prev != Tool::Picker {
                    m.set_tool(prev, false);
                }
            });
        }
        {
            let ctx_pop = canvas_ctx_pop.clone();
            workspace.connect_context_menu(move |x, y| {
                ctx_pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                ctx_pop.popup();
            });
        }

        // Drag & Drop files onto window
        {
            let drop = gtk::DropTarget::new(gio::File::static_type(), gdk::DragAction::COPY);
            let m = me.clone();
            drop.connect_drop(move |_, val, _, _| {
                if let Ok(file) = val.get::<gio::File>()
                    && let Some(path) = file.path()
                {
                    m.confirm_unsaved_then(move |win| win.load_path(&path));
                    return true;
                }
                false
            });
            window.add_controller(drop);
        }

        // Global keyboard shortcuts
        me.setup_keyboard_shortcuts();

        // Save window geometry & confirm unsaved changes on close
        {
            let m = me.clone();
            let force_close = Rc::new(Cell::new(false));
            let fc = force_close.clone();
            window.connect_close_request(move |win| {
                if fc.get() {
                    m.save_window_state();
                    return glib::Propagation::Proceed;
                }
                if m.workspace.state.borrow().doc.dirty {
                    let fc2 = fc.clone();
                    let w2 = win.clone();
                    m.confirm_unsaved_then(move |_| {
                        fc2.set(true);
                        w2.close();
                    });
                    return glib::Propagation::Stop;
                }
                m.save_window_state();
                glib::Propagation::Proceed
            });
        }

        // Refresh symbolic icons once realized (so `is_dark_theme` sees the active GTK theme!)
        {
            let m = me.clone();
            window.connect_realize(move |_| {
                m.refresh_all_icons();
            });
        }

        me.rebuild_recent_menu();
        if let Some(doc) = carry_doc {
            me.workspace.state.borrow_mut().doc = doc;
            me.workspace.redraw();
        } else if let Some(p) = initial_file
            && p.is_file()
        {
            me.load_path(&p);
        }
        me.sync_ui_state();
        window.present();
        me.workspace.drawing_area.grab_focus();
        me
    }

    pub fn toggle_rulers(&self) {
        let next = {
            let mut cfg = self.config.borrow_mut();
            cfg.show_rulers = !cfg.show_rulers;
            cfg.save();
            cfg.show_rulers
        };
        self.workspace.set_rulers_visible(next);
        self.rulers_chk_ico
            .set_opacity(if next { 1.0 } else { 0.0 });
    }

    pub fn toggle_grid(&self) {
        let next = {
            let mut cfg = self.config.borrow_mut();
            cfg.show_grid = !cfg.show_grid;
            cfg.save();
            cfg.show_grid
        };
        self.workspace.state.borrow_mut().show_grid = next;
        self.grid_chk_ico.set_opacity(if next { 1.0 } else { 0.0 });
        self.workspace.queue_overlay_redraw();
    }

    pub fn toggle_statusbar(&self) {
        let next = {
            let mut cfg = self.config.borrow_mut();
            cfg.show_statusbar = !cfg.show_statusbar;
            cfg.save();
            cfg.show_statusbar
        };
        self.status_bar.set_visible(next);
        self.status_chk_ico
            .set_opacity(if next { 1.0 } else { 0.0 });
    }

    pub fn toggle_thumbnail(&self) {
        let next = {
            let mut cfg = self.config.borrow_mut();
            cfg.show_thumbnail = !cfg.show_thumbnail;
            cfg.save();
            cfg.show_thumbnail
        };
        self.thumbnail.set_visible_card(next);
        self.thumbnail
            .set_layers_offset(self.layers_panel.is_open());
        if next {
            self.thumbnail.sync(&self.workspace.state.borrow().doc);
        }
        self.thumb_chk_ico
            .set_opacity(if next { 1.0 } else { 0.0 });
    }

    pub fn toggle_auto_hide_toolbar(&self) {
        let next = {
            let mut cfg = self.config.borrow_mut();
            cfg.auto_hide_toolbar = !cfg.auto_hide_toolbar;
            cfg.save();
            cfg.auto_hide_toolbar
        };
        self.ribbon.root.set_visible(!next);
        self.ribbon_reveal_strip.set_visible(next);
        self.autohide_chk_ico
            .set_opacity(if next { 1.0 } else { 0.0 });
    }

    pub fn toggle_center_canvas(&self) {
        let next = {
            let mut cfg = self.config.borrow_mut();
            cfg.center_canvas = !cfg.center_canvas;
            cfg.save();
            cfg.center_canvas
        };
        self.workspace.set_center_canvas(next);
        self.center_chk_ico
            .set_opacity(if next { 1.0 } else { 0.0 });
    }

    pub fn toggle_antialias(&self) {
        let next = {
            let mut cfg = self.config.borrow_mut();
            cfg.antialias = !cfg.antialias;
            cfg.save();
            cfg.antialias
        };
        let refresh = {
            let mut st = self.workspace.state.borrow_mut();
            st.doc.antialias = next;
            if st.doc.has_active_shape() {
                st.doc.refresh_active_shape();
                true
            } else {
                false
            }
        };
        self.aa_chk_ico.set_opacity(if next { 1.0 } else { 0.0 });
        if refresh {
            self.workspace.redraw();
        }
    }

    pub fn refresh_all_icons(&self) {
        let (theme, ui_scale) = {
            let cfg = self.config.borrow();
            (cfg.theme, cfg.ui_scale)
        };
        let dark = match theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => is_dark_theme(&self.window),
        };
        sync_fluent_palette(dark);
        let color = if dark { "#e6e6e6" } else { "#242424" };
        let scale_factor = ui_scale.factor();
        for (img, key, size) in &self.header_icons {
            let scaled = ((*size as f32) * scale_factor).round().max(9.0) as u32;
            img.set_paintable(Some(&glyph_texture(key, scaled, color)));
            img.set_pixel_size(scaled as i32);
        }
        self.ribbon.refresh_icons(scale_factor);
        self.left_sliders.refresh_icons();
        self.thumbnail.refresh_icons();
        self.layers_panel.sync(&self.workspace.state.borrow().doc);
        self.workspace.queue_overlay_redraw();
    }

    fn save_window_state(&self) {
        let mut cfg = self.config.borrow_mut();
        cfg.maximized = self.window.is_maximized();
        if !cfg.maximized {
            let (w, h) = self.window.default_size();
            if w > 300 && h > 240 {
                cfg.width = w;
                cfg.height = h;
            }
        }
        cfg.save();
    }

    pub fn sync_ui_state(&self) {
        let (
            title,
            dirty,
            w,
            h,
            can_undo,
            can_redo,
            tool,
            brush,
            stroke_w,
            stroke_op,
            stroke_hard,
            fill_tol,
            has_sel,
            sel_text,
            file_sz,
            pri,
            sec,
        ) = {
            let st = self.workspace.state.borrow();
            let d = &st.doc;
            let name = d
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| tr("Untitled"));
            let sel_txt = d
                .selection
                .as_ref()
                .filter(|s| !s.is_empty())
                .map(|s| format!("{} × {} px", s.bounds.w, s.bounds.h))
                .or_else(|| {
                    d.active_shape
                        .as_ref()
                        .map(|sh| sh.bounds())
                        .map(|b| format!("{} × {} px", b.w, b.h))
                })
                .unwrap_or_default();
            let fsz = d
                .path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| paint_cutout::format_bytes(m.len()))
                .unwrap_or_default();
            (
                name,
                d.dirty,
                d.width(),
                d.height(),
                d.can_undo() || st.active_text.is_some(),
                d.can_redo(),
                d.tool,
                d.brush_style,
                d.stroke_width,
                d.stroke_opacity,
                d.hardness,
                d.fill_tolerance,
                d.has_selection(),
                sel_txt,
                fsz,
                d.primary,
                d.secondary,
            )
        };
        let star = if dirty { " *" } else { "" };
        self.title_label
            .set_text(&format!("{title}{star} - Linux Paint"));
        self.window
            .set_title(Some(&format!("{title}{star} - Linux Paint")));
        self.dim_lbl.set_text(&format!("{w} × {h} px"));
        let show_sel = !sel_text.is_empty();
        self.sel_lbl.set_text(&sel_text);
        self.sel_group.set_visible(show_sel);
        self.sel_sep.set_visible(show_sel);
        let show_file = !file_sz.is_empty();
        self.file_size_lbl.set_text(&file_sz);
        self.file_group.set_visible(show_file);
        self.file_sep.set_visible(show_file);
        self.undo_btn.set_sensitive(can_undo);
        self.redo_btn.set_sensitive(can_redo);
        self.ribbon.sync_tool(tool, brush, has_sel);
        self.ribbon.sync_colors(pri, sec);
        self.left_sliders
            .sync_tool(tool, stroke_w, stroke_op, stroke_hard, fill_tol);
        let st = self.workspace.state.borrow();
        self.layers_panel.sync(&st.doc);
        self.thumbnail.sync(&st.doc);
    }

    pub fn set_tool(&self, tool: Tool, commit: bool) {
        if commit {
            self.workspace.commit_text();
            self.workspace.magnetic_lasso_cancel();
            let mut st = self.workspace.state.borrow_mut();
            st.doc.commit_active_shape();
            st.doc.commit_selection();
        }
        if !matches!(tool, Tool::Picker | Tool::Magnifier) {
            self.last_draw_tool.set(tool);
        }
        self.workspace.state.borrow_mut().doc.tool = tool;
        self.workspace.update_cursor(None);
        self.workspace.redraw();
        self.sync_ui_state();
    }

    pub fn set_width(&self, width: u32) {
        let clamped = width.clamp(1, 200);
        let refresh = {
            let mut st = self.workspace.state.borrow_mut();
            st.doc.set_width(clamped);
            if st.doc.has_active_shape() {
                st.doc.refresh_active_shape();
                true
            } else {
                false
            }
        };
        self.left_sliders.sync_width(clamped);
        self.workspace.update_cursor(None);
        if refresh {
            self.workspace.redraw();
        }
    }

    pub fn set_color(&self, color: Rgba, secondary: bool) {
        let has_text = {
            let mut st = self.workspace.state.borrow_mut();
            if secondary {
                st.doc.secondary = color;
            } else {
                st.doc.primary = color;
                if let Some(at) = &mut st.active_text {
                    at.color = color;
                }
            }
            if st.doc.has_active_shape() {
                st.doc.refresh_active_shape();
            }
            st.active_text.is_some()
        };
        self.workspace.apply_text_widget_style();
        self.workspace.redraw();
        self.sync_ui_state();
        if has_text {
            self.workspace.text_view.grab_focus();
        }
    }

    pub fn handle_action(self: &Rc<Self>, action: &str) {
        match action {
            "new" => self.confirm_unsaved_then(|me| {
                me.workspace.cancel_text();
                let mut st = me.workspace.state.borrow_mut();
                st.doc
                    .set_image(ImageBuffer::blank(800, 500, Rgba::WHITE), false);
                st.doc.path = None;
                st.doc.dirty = false;
                drop(st);
                me.workspace.redraw();
                me.sync_ui_state();
            }),
            "new_transparent" => self.confirm_unsaved_then(|me| {
                me.workspace.cancel_text();
                let mut st = me.workspace.state.borrow_mut();
                st.doc
                    .set_image(ImageBuffer::blank(800, 500, Rgba::TRANSPARENT), false);
                st.doc.path = None;
                st.doc.dirty = false;
                drop(st);
                me.workspace.redraw();
                me.sync_ui_state();
            }),
            "open" => self.confirm_unsaved_then(|me| me.open_file_dialog()),
            "save" => self.save_file_flow(false, None, None),
            "save_as" => self.save_file_flow(true, None, None),
            "save_as_png" => self.save_file_flow(true, Some("png"), None),
            "save_as_jpg" => self.save_file_flow(true, Some("jpg"), None),
            "save_as_bmp" => self.save_file_flow(true, Some("bmp"), None),
            "save_as_gif" => self.save_file_flow(true, Some("gif"), None),
            "save_as_webp" => self.save_file_flow(true, Some("webp"), None),
            "save_project" => self.save_file_flow(true, Some("ora"), None),
            "open_folder" => self.open_containing_folder(),
            "set_wallpaper" => self.set_desktop_wallpaper(),
            "print" => self.print_image(),
            "quit" => self.window.close(),
            "undo" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.undo();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "redo" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.redo();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "copy" => {
                if self.workspace.state.borrow().active_text.is_some() {
                    if let Some(display) = gdk::Display::default() {
                        self.workspace
                            .text_view
                            .buffer()
                            .copy_clipboard(&display.clipboard());
                    }
                    return;
                }
                self.copy_to_clipboard();
            }
            "cut" => {
                if self.workspace.state.borrow().active_text.is_some() {
                    if let Some(display) = gdk::Display::default() {
                        self.workspace
                            .text_view
                            .buffer()
                            .cut_clipboard(&display.clipboard(), true);
                    }
                    return;
                }
                self.copy_to_clipboard();
                self.workspace.state.borrow_mut().doc.delete_selection();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "paste" => {
                if self.workspace.state.borrow().active_text.is_some() {
                    if let Some(display) = gdk::Display::default() {
                        self.workspace
                            .text_view
                            .buffer()
                            .paste_clipboard(&display.clipboard(), None, true);
                    }
                    return;
                }
                self.paste_from_clipboard();
            }
            "paste_from" => self.paste_from_file_dialog(),
            "select_all" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.select_all();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "deselect" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.commit_selection();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "invert_selection" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.invert_selection();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "delete" => {
                self.workspace.state.borrow_mut().doc.delete_selection();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "crop" => {
                self.workspace.commit_text();
                if self.workspace.state.borrow_mut().doc.crop_to_selection() {
                    self.workspace.redraw();
                    self.sync_ui_state();
                }
            }
            "resize" => self.open_resize_and_skew_dialog(),
            "canvas_size" => self.open_properties_dialog(),
            "rotate90" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.rotate_cw(90);
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "rotate180" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.rotate_cw(180);
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "rotate270" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.rotate_cw(270);
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "flip_h" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.flip_horizontal();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "flip_v" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.flip_vertical();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "invert" => {
                self.workspace.commit_text();
                self.workspace.state.borrow_mut().doc.invert_colors();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "clear" => {
                self.workspace.commit_text();
                let bg = {
                    let st = self.workspace.state.borrow();
                    st.doc.layer_bg_color(st.doc.active_layer)
                };
                self.workspace.state.borrow_mut().doc.clear(bg);
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "clear_transparent" => {
                self.workspace.commit_text();
                self.workspace
                    .state
                    .borrow_mut()
                    .doc
                    .clear(Rgba::TRANSPARENT);
                self.workspace.redraw();
                self.sync_ui_state();
            }
            "apply_text" => {
                self.workspace.commit_text();
                self.sync_ui_state();
            }
            "zoom_in" => {
                let z = self.workspace.zoom_percent();
                self.workspace.set_zoom_percent((z * 2).min(800));
            }
            "zoom_out" => {
                let z = self.workspace.zoom_percent();
                self.workspace.set_zoom_percent((z / 2).max(25));
            }
            "actual_size" => self.workspace.set_zoom_percent(100),
            "fit" => self.workspace.fit_to_viewport(),
            "remove_background" => {
                self.workspace.commit_text();
                let source = {
                    let mut st = self.workspace.state.borrow_mut();
                    st.doc.commit_active_shape();
                    st.doc.commit_selection();
                    st.doc.active_image().clone()
                };
                let me = self.clone();
                open_cutout_dialog(&self.window, source, move |result| {
                    me.workspace
                        .state
                        .borrow_mut()
                        .doc
                        .replace_active_layer_image(result);
                    me.workspace.redraw();
                    me.sync_ui_state();
                });
            }
            "smart_erase" => {
                self.workspace.commit_text();
                let (source, initial_mask) = {
                    let mut st = self.workspace.state.borrow_mut();
                    st.doc.commit_active_shape();
                    let w = st.doc.width() as usize;
                    let h = st.doc.height() as usize;
                    let pre_mask = st.doc.selection.as_ref().map(|sel| {
                        let mut m = vec![0u8; w * h];
                        let sb = sel.bounds;
                        for sy in 0..sb.h {
                            let cy = sb.y + sy;
                            if cy < 0 || cy as usize >= h {
                                continue;
                            }
                            for sx in 0..sb.w {
                                let cx = sb.x + sx;
                                if cx < 0 || cx as usize >= w {
                                    continue;
                                }
                                let inside = sel
                                    .mask
                                    .as_ref()
                                    .is_none_or(|sm| sm[(sy * sb.w + sx) as usize] > 127);
                                if inside {
                                    m[cy as usize * w + cx as usize] = 255;
                                }
                            }
                        }
                        m
                    });
                    st.doc.commit_selection();
                    (st.doc.active_image().clone(), pre_mask)
                };
                let me = self.clone();
                open_smart_erase_dialog(&self.window, source, initial_mask, move |result| {
                    me.workspace
                        .state
                        .borrow_mut()
                        .doc
                        .replace_active_layer_image(result);
                    me.workspace.redraw();
                    me.sync_ui_state();
                });
            }
            "object_select" => {
                self.workspace.commit_text();
                let source = {
                    let mut st = self.workspace.state.borrow_mut();
                    st.doc.commit_active_shape();
                    st.doc.commit_selection();
                    st.doc.active_image().clone()
                };
                let me1 = self.clone();
                let me2 = self.clone();
                open_object_select_dialog(
                    &self.window,
                    source,
                    move |mask| {
                        if me1.workspace.state.borrow_mut().doc.select_from_mask(&mask) {
                            me1.workspace.redraw();
                            me1.sync_ui_state();
                        }
                    },
                    move |erased| {
                        me2.workspace
                            .state
                            .borrow_mut()
                            .doc
                            .replace_active_layer_image(erased);
                        me2.workspace.redraw();
                        me2.sync_ui_state();
                    },
                );
            }
            "ai_models" => open_models_manager_dialog(&self.window, self.config.clone()),
            "toggle_layers" => {
                let open = !self.ribbon.layers_btn.is_active();
                self.ribbon.layers_btn.set_active(open);
            }
            "fullscreen" => {
                if self.window.is_fullscreen() {
                    self.window.unfullscreen();
                } else {
                    self.window.fullscreen();
                }
            }
            "shortcuts" => self.show_shortcuts_dialog(),
            "about" => self.show_about_dialog(),
            _ => {}
        }
    }

    fn setup_keyboard_shortcuts(self: &Rc<Self>) {
        let key_ctrl = gtk::EventControllerKey::new();
        let me = self.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            let alt = mods.contains(gdk::ModifierType::ALT_MASK);

            // When editing inside the canvas TextView, preserve standard text editing keys
            // (typing, arrows, Delete, Backspace, Ctrl+A/C/X/V/Z/Y).
            let typing_in_text = me.workspace.state.borrow().active_text.is_some()
                && me.workspace.text_view.has_focus();
            if typing_in_text {
                if !ctrl {
                    return glib::Propagation::Proceed;
                }
                if matches!(
                    key,
                    gdk::Key::a
                        | gdk::Key::A
                        | gdk::Key::c
                        | gdk::Key::C
                        | gdk::Key::x
                        | gdk::Key::X
                        | gdk::Key::v
                        | gdk::Key::V
                        | gdk::Key::z
                        | gdk::Key::Z
                        | gdk::Key::y
                        | gdk::Key::Y
                        | gdk::Key::Left
                        | gdk::Key::Right
                        | gdk::Key::Home
                        | gdk::Key::End
                        | gdk::Key::BackSpace
                        | gdk::Key::Delete
                ) {
                    return glib::Propagation::Proceed;
                }
            }

            if key == gdk::Key::F11 {
                if me.window.is_fullscreen() {
                    me.window.unfullscreen();
                } else {
                    me.window.fullscreen();
                }
                return glib::Propagation::Stop;
            }

            if ctrl {
                match key {
                    gdk::Key::n | gdk::Key::N => {
                        me.handle_action(if shift { "new_transparent" } else { "new" });
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::o | gdk::Key::O => {
                        me.handle_action("open");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::s | gdk::Key::S => {
                        me.handle_action(if shift { "save_project" } else { "save" });
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::p | gdk::Key::P => {
                        me.handle_action("print");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::z | gdk::Key::Z => {
                        me.handle_action(if shift { "redo" } else { "undo" });
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::y | gdk::Key::Y => {
                        me.handle_action("redo");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::c | gdk::Key::C => {
                        if shift {
                            me.choose_color_dialog(me.ribbon.active_color_slot.get() == 2);
                        } else {
                            me.handle_action("copy");
                        }
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::x | gdk::Key::X => {
                        me.handle_action(if shift { "crop" } else { "cut" });
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::v | gdk::Key::V => {
                        me.handle_action(if shift { "flip_v" } else { "paste" });
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::a | gdk::Key::A => {
                        me.handle_action("select_all");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::d | gdk::Key::D => {
                        me.handle_action("deselect");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::k | gdk::Key::K => {
                        me.handle_action("crop");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::e | gdk::Key::E => {
                        me.handle_action("canvas_size");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::r | gdk::Key::R => {
                        if shift {
                            me.handle_action("resize");
                        } else if alt {
                            me.handle_action("rotate180");
                        } else {
                            me.toggle_rulers();
                        }
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::g | gdk::Key::G => {
                        me.toggle_grid();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::h | gdk::Key::H if shift => {
                        me.handle_action("flip_h");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::i | gdk::Key::I if shift => {
                        me.handle_action("invert");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::bracketright => {
                        me.handle_action("rotate90");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::bracketleft => {
                        me.handle_action("rotate270");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => {
                        me.handle_action("zoom_in");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::minus | gdk::Key::KP_Subtract => {
                        me.handle_action("zoom_out");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::_0 => {
                        me.handle_action("actual_size");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::_1 => {
                        me.handle_action("fit");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::w | gdk::Key::W => {
                        me.handle_action("resize");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::l | gdk::Key::L if shift => {
                        me.handle_action("toggle_layers");
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::q | gdk::Key::Q => {
                        me.window.close();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::slash => {
                        me.handle_action("shortcuts");
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
                return glib::Propagation::Proceed;
            }

            // Unmodified / Shift shortcuts whenever focus is NOT inside a text-entry widget
            if is_text_input_focused(&me.window) {
                return glib::Propagation::Proceed;
            }
            match key {
                gdk::Key::bracketleft => {
                    let w = me.workspace.state.borrow().doc.stroke_width.saturating_sub(1);
                    me.set_width(w.max(1));
                    return glib::Propagation::Stop;
                }
                gdk::Key::bracketright => {
                    let w = me.workspace.state.borrow().doc.stroke_width + 1;
                    me.set_width(w.min(200));
                    return glib::Propagation::Stop;
                }
                gdk::Key::Return | gdk::Key::KP_Enter => {
                    if me.workspace.has_magnetic_lasso() {
                        me.workspace.magnetic_lasso_close();
                        me.sync_ui_state();
                        return glib::Propagation::Stop;
                    }
                    if me.workspace.state.borrow().doc.has_active_shape() {
                        me.workspace.state.borrow_mut().doc.commit_active_shape();
                        me.workspace.redraw();
                        me.sync_ui_state();
                        return glib::Propagation::Stop;
                    }
                }
                gdk::Key::Escape => {
                    let mut closed_menu = false;
                    for pop in [&me.file_pop, &me.edit_pop, &me.view_pop] {
                        if pop.is_visible() {
                            pop.popdown();
                            closed_menu = true;
                        }
                    }
                    if closed_menu {
                        return glib::Propagation::Stop;
                    }
                    if me.workspace.magnetic_lasso_cancel() {
                        return glib::Propagation::Stop;
                    }
                    if me.workspace.state.borrow().doc.has_active_shape() {
                        me.workspace.state.borrow_mut().doc.cancel_active_shape();
                        me.workspace.redraw();
                        me.sync_ui_state();
                        return glib::Propagation::Stop;
                    }
                    me.handle_action("deselect");
                    return glib::Propagation::Stop;
                }
                gdk::Key::Delete | gdk::Key::BackSpace => {
                    if me.workspace.magnetic_lasso_undo_anchor() {
                        return glib::Propagation::Stop;
                    }
                    if me.workspace.state.borrow().doc.has_active_shape() {
                        me.workspace.state.borrow_mut().doc.cancel_active_shape();
                        me.workspace.redraw();
                        me.sync_ui_state();
                        return glib::Propagation::Stop;
                    }
                    me.handle_action("delete");
                    return glib::Propagation::Stop;
                }
                gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down => {
                    let step = if shift { 10 } else { 1 };
                    let (dx, dy) = match key {
                        gdk::Key::Left => (-step, 0),
                        gdk::Key::Right => (step, 0),
                        gdk::Key::Up => (0, -step),
                        _ => (0, step),
                    };
                    if me.workspace.state.borrow().doc.has_active_shape() {
                        let mut st = me.workspace.state.borrow_mut();
                        if let Some(shape) = &mut st.doc.active_shape {
                            shape.translate(dx, dy);
                        }
                        st.doc.refresh_active_shape();
                        drop(st);
                        me.workspace.redraw();
                        return glib::Propagation::Stop;
                    }
                    if me.workspace.state.borrow().doc.has_selection() {
                        me.workspace.state.borrow_mut().doc.move_selection(dx, dy);
                        me.workspace.redraw();
                        me.sync_ui_state();
                        return glib::Propagation::Stop;
                    }
                }
                gdk::Key::s | gdk::Key::S => {
                    me.set_tool(Tool::Select, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::b | gdk::Key::B => {
                    me.set_tool(Tool::Brush, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::p | gdk::Key::P => {
                    me.set_tool(Tool::Pencil, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::f | gdk::Key::F => {
                    me.set_tool(Tool::Bucket, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::e | gdk::Key::E => {
                    me.set_tool(Tool::Eraser, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::i | gdk::Key::I => {
                    me.set_tool(Tool::Picker, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::z | gdk::Key::Z => {
                    me.set_tool(Tool::Magnifier, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::t | gdk::Key::T => {
                    me.set_tool(Tool::Text, true);
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
            glib::Propagation::Proceed
        });
        self.window.add_controller(key_ctrl);
    }

    // --- File I/O, Portal Dialogs, Clipboard, Print ---

    pub fn load_path(self: &Rc<Self>, path: &Path) {
        self.workspace.cancel_text();
        match self.workspace.state.borrow_mut().doc.load_file(path) {
            Ok(()) => {
                self.config.borrow_mut().remember_file(path);
                self.rebuild_recent_menu();
                self.workspace.redraw();
                self.sync_ui_state();
            }
            Err(err) => {
                self.show_alert(&tr("Cannot open"), &err.to_string());
            }
        }
    }

    fn open_file_dialog(self: &Rc<Self>) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&tr("Images")));
        for pat in [
            "*.png", "*.ora", "*.jpg", "*.jpeg", "*.bmp", "*.gif", "*.tif", "*.tiff", "*.webp",
        ] {
            filter.add_pattern(pat);
        }
        let ora_filter = gtk::FileFilter::new();
        ora_filter.set_name(Some(&tr("OpenRaster project (.ora)")));
        ora_filter.add_pattern("*.ora");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        filters.append(&ora_filter);

        let initial_dir = gio::File::for_path(self.config.borrow().effective_open_dir());
        let dialog = gtk::FileDialog::builder()
            .title(tr("Open image"))
            .initial_folder(&initial_dir)
            .filters(&filters)
            .build();

        let me = self.clone();
        dialog.open(Some(&self.window), gio::Cancellable::NONE, move |res| {
            if let Ok(file) = res
                && let Some(path) = file.path()
            {
                me.load_path(&path);
            }
        });
    }

    fn paste_from_file_dialog(self: &Rc<Self>) {
        let initial_dir = gio::File::for_path(self.config.borrow().effective_open_dir());
        let dialog = gtk::FileDialog::builder()
            .title(tr("Paste from image"))
            .initial_folder(&initial_dir)
            .build();

        let me = self.clone();
        dialog.open(Some(&self.window), gio::Cancellable::NONE, move |res| {
            if let Ok(file) = res
                && let Some(path) = file.path()
            {
                match ImageBuffer::load_from_path(&path) {
                    Ok(img) => {
                        if let Err(err) = me.workspace.state.borrow_mut().doc.paste_image(img) {
                            me.show_alert(&tr("Image too large"), &err.to_string());
                        } else {
                            me.workspace.redraw();
                            me.sync_ui_state();
                        }
                    }
                    Err(err) => me.show_alert(&tr("Cannot open"), &err.to_string()),
                }
            }
        });
    }

    fn save_file_flow(
        self: &Rc<Self>,
        save_as: bool,
        forced_ext: Option<&'static str>,
        after_save: Option<Box<dyn FnOnce(Rc<Self>)>>,
    ) {
        self.workspace.commit_text();
        let existing_path = self.workspace.state.borrow().doc.path.clone();
        if !save_as
            && forced_ext.is_none()
            && let Some(path) = existing_path
        {
            self.write_with_transparency_check(path, after_save);
            return;
        }

        let initial_dir = gio::File::for_path(self.config.borrow().effective_open_dir());
        let has_layers = self.workspace.state.borrow().doc.has_multiple_layers();
        let fallback_ext = forced_ext.unwrap_or(if has_layers { "ora" } else { "png" });
        let initial_name = match (&existing_path, forced_ext) {
            (Some(p), Some(ext)) => {
                let mut cloned = p.clone();
                cloned.set_extension(ext);
                cloned
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("Untitled.{ext}"))
            }
            (Some(p), None) => p
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("Untitled.{fallback_ext}")),
            (None, _) => format!("Untitled.{fallback_ext}"),
        };

        let dialog = gtk::FileDialog::builder()
            .title(tr("Save image"))
            .initial_folder(&initial_dir)
            .initial_name(&initial_name)
            .build();

        let me = self.clone();
        dialog.save(Some(&self.window), gio::Cancellable::NONE, move |res| {
            if let Ok(file) = res
                && let Some(mut path) = file.path()
            {
                if path.extension().is_none() {
                    path.set_extension(fallback_ext);
                }
                me.write_with_transparency_check(path, after_save);
            }
        });
    }

    fn open_containing_folder(&self) {
        let dir = self
            .workspace
            .state
            .borrow()
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| self.config.borrow().effective_open_dir());
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }

    fn set_desktop_wallpaper(&self) {
        let path_opt = self.workspace.state.borrow().doc.path.clone();
        let Some(path) = path_opt.filter(|p| p.is_file()) else {
            self.show_alert(
                &tr("Set as desktop background"),
                &tr("Save the image first to set it as desktop background."),
            );
            return;
        };
        let uri = format!("file://{}", path.display());
        let path_str = path.to_string_lossy().to_string();
        // Best-effort support across major Linux desktops (GNOME, KDE Plasma, Hyprland/swww, XFCE)
        let applied = std::process::Command::new("gsettings")
            .args(["set", "org.gnome.desktop.background", "picture-uri", &uri])
            .status()
            .is_ok_and(|s| s.success())
            && {
                let _ = std::process::Command::new("gsettings")
                    .args([
                        "set",
                        "org.gnome.desktop.background",
                        "picture-uri-dark",
                        &uri,
                    ])
                    .status();
                true
            };
        if !applied {
            let _ = std::process::Command::new("plasma-apply-wallpaperimage")
                .arg(&path_str)
                .status();
            let _ = std::process::Command::new("swww")
                .args(["img", &path_str])
                .status();
        }
        self.show_alert(
            &tr("Set as desktop background"),
            &tr("Desktop background updated."),
        );
    }

    fn write_with_transparency_check(
        self: &Rc<Self>,
        path: PathBuf,
        after_save: Option<Box<dyn FnOnce(Rc<Self>)>>,
    ) {
        let is_ora = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ora"));
        let (has_multi_layers, has_transp) = {
            let st = self.workspace.state.borrow();
            (st.doc.has_multiple_layers(), st.doc.has_transparency())
        };
        let warn_msg: Option<(String, String)> = if !is_ora && has_multi_layers {
            Some((
                tr("Multiple layers"),
                tr("This image has multiple layers. Saving in this format will flatten all visible layers into one image. To preserve layers, save as .ora. Continue?"),
            ))
        } else if !is_ora && ImageBuffer::is_opaque_format(&path) && has_transp {
            Some((
                tr("Format without transparency"),
                tr("This format replaces transparency with white. Continue? Save as PNG to preserve the cutout."),
            ))
        } else {
            None
        };

        if let Some((warn_title, warn_body)) = warn_msg {
            let dlg = gtk::Window::builder()
                .title(warn_title)
                .transient_for(&self.window)
                .modal(true)
                .default_width(430)
                .resizable(false)
                .build();
            let vbox = gtk::Box::new(gtk::Orientation::Vertical, 14);
            vbox.set_margin_top(18);
            vbox.set_margin_bottom(18);
            vbox.set_margin_start(18);
            vbox.set_margin_end(18);
            let msg = gtk::Label::new(Some(&warn_body));
            msg.set_wrap(true);
            vbox.append(&msg);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.set_halign(gtk::Align::End);
            let cancel = gtk::Button::with_label(&tr("Cancel"));
            let cont = gtk::Button::with_label(&tr("Continue"));
            cont.add_css_class("suggested-action");
            row.append(&cancel);
            row.append(&cont);
            vbox.append(&row);
            dlg.set_child(Some(&vbox));

            let d1 = dlg.clone();
            cancel.connect_clicked(move |_| d1.close());
            let me = self.clone();
            let d2 = dlg.clone();
            let after_cell = Rc::new(RefCell::new(after_save));
            cont.connect_clicked(move |_| {
                d2.close();
                if me.write_now(&path)
                    && let Some(cb) = after_cell.borrow_mut().take()
                {
                    cb(me.clone());
                }
            });
            dlg.present();
        } else if self.write_now(&path)
            && let Some(cb) = after_save
        {
            cb(self.clone());
        }
    }

    fn write_now(self: &Rc<Self>, path: &Path) -> bool {
        match self.workspace.state.borrow_mut().doc.save_file(path) {
            Ok(()) => {
                self.config.borrow_mut().remember_file(path);
                self.rebuild_recent_menu();
                self.sync_ui_state();
                true
            }
            Err(err) => {
                self.show_alert(&tr("Cannot save"), &err.to_string());
                false
            }
        }
    }

    fn confirm_unsaved_then<F: FnOnce(Rc<Self>) + 'static>(self: &Rc<Self>, next: F) {
        if !self.workspace.state.borrow().doc.dirty {
            next(self.clone());
            return;
        }
        let dlg = gtk::Window::builder()
            .title(tr("Unsaved image"))
            .transient_for(&self.window)
            .modal(true)
            .default_width(440)
            .resizable(false)
            .build();
        let vbox = gtk::Box::new(gtk::Orientation::Vertical, 16);
        vbox.set_margin_top(20);
        vbox.set_margin_bottom(18);
        vbox.set_margin_start(20);
        vbox.set_margin_end(20);

        let heading = gtk::Label::new(Some(&tr("Unsaved image")));
        heading.add_css_class("title-2");
        let body = gtk::Label::new(Some(&tr("Save changes before continuing?")));
        body.set_wrap(true);
        vbox.append(&heading);
        vbox.append(&body);

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_halign(gtk::Align::Center);
        let discard = gtk::Button::with_label(&tr("Discard changes"));
        discard.add_css_class("destructive-action");
        let cancel = gtk::Button::with_label(&tr("Cancel"));
        let save = gtk::Button::with_label(&tr("Save"));
        save.add_css_class("suggested-action");
        row.append(&discard);
        row.append(&cancel);
        row.append(&save);
        vbox.append(&row);
        dlg.set_child(Some(&vbox));

        let next_cell: NextWindowActionCell = Rc::new(RefCell::new(Some(Box::new(next))));

        let d1 = dlg.clone();
        cancel.connect_clicked(move |_| d1.close());
        {
            let me = self.clone();
            let d = dlg.clone();
            let nc = next_cell.clone();
            discard.connect_clicked(move |_| {
                d.close();
                if let Some(cb) = nc.borrow_mut().take() {
                    cb(me.clone());
                }
            });
        }
        {
            let me = self.clone();
            let d = dlg.clone();
            let nc = next_cell.clone();
            save.connect_clicked(move |_| {
                d.close();
                let cb = nc.borrow_mut().take();
                me.save_file_flow(false, None, cb);
            });
        }
        dlg.present();
    }

    fn choose_color_dialog(self: &Rc<Self>, secondary: bool) {
        let init = {
            let st = self.workspace.state.borrow();
            if secondary {
                st.doc.secondary
            } else {
                st.doc.primary
            }
        };
        let me = self.clone();
        open_color_dialog(&self.window, init, move |picked| {
            me.set_color(picked, secondary);
            me.ribbon.add_custom_color(picked);
        });
    }

    fn copy_to_clipboard(&self) {
        self.workspace.commit_text();
        let img = self
            .workspace
            .state
            .borrow()
            .doc
            .copy_selection_or_canvas();
        let bytes = glib::Bytes::from(img.data());
        let tex = gdk::MemoryTexture::new(
            img.width() as i32,
            img.height() as i32,
            gdk::MemoryFormat::R8g8b8a8,
            &bytes,
            (img.width() * 4) as usize,
        );
        if let Some(display) = gdk::Display::default() {
            display.clipboard().set_texture(&tex);
        }
    }

    fn paste_from_clipboard(self: &Rc<Self>) {
        let Some(display) = gdk::Display::default() else {
            return;
        };
        let me = self.clone();
        display
            .clipboard()
            .read_texture_async(gio::Cancellable::NONE, move |res| {
                if let Ok(Some(tex)) = res {
                    let w = tex.width() as u32;
                    let h = tex.height() as u32;
                    let mut downloader = gdk::TextureDownloader::new(&tex);
                    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
                    let (bytes, stride) = downloader.download_bytes();
                    let row_bytes = (w as usize) * 4;
                    let mut raw = vec![0u8; row_bytes * (h as usize)];
                    let src = bytes.as_ref();
                    for y in 0..(h as usize) {
                        let s0 = y * stride;
                        let d0 = y * row_bytes;
                        if s0 + row_bytes <= src.len() {
                            raw[d0..d0 + row_bytes].copy_from_slice(&src[s0..s0 + row_bytes]);
                        }
                    }
                    if let Ok(img) = ImageBuffer::from_rgba(w, h, raw) {
                        if let Err(err) = me.workspace.state.borrow_mut().doc.paste_image(img) {
                            me.show_alert(&tr("Image too large"), &err.to_string());
                        } else {
                            me.workspace.redraw();
                            me.sync_ui_state();
                        }
                    }
                }
            });
    }

    /// MS Paint-style Resize & Skew dialog (% or px, maintain aspect ratio, H/V skew in degrees).
    /// Applies ONLY to active selection if present, or to the full canvas otherwise.
    fn open_resize_and_skew_dialog(self: &Rc<Self>) {
        self.workspace.commit_text();
        let (cur_w, cur_h) = {
            let st = self.workspace.state.borrow();
            if let Some(sel) = &st.doc.selection
                && !sel.is_empty()
            {
                (sel.bounds.w.max(1) as u32, sel.bounds.h.max(1) as u32)
            } else {
                (st.doc.width(), st.doc.height())
            }
        };
        let me = self.clone();
        dialogs::open_resize_and_skew_dialog(&self.window, cur_w, cur_h, move |nw, nh, sk_h, sk_v| {
            if let Err(err) = me
                .workspace
                .state
                .borrow_mut()
                .doc
                .resize_and_skew(nw, nh, sk_h, sk_v)
            {
                me.show_alert(&tr("Image too large"), &err.to_string());
            } else {
                me.workspace.redraw();
                me.sync_ui_state();
            }
        });
    }

    /// MS Paint-style Image Properties dialog (`Ctrl+E`) with file info, px/cm/in units, and canvas resize.
    fn open_properties_dialog(self: &Rc<Self>) {
        self.workspace.commit_text();
        let (cur_w, cur_h, has_alpha, file_size_text) = {
            let st = self.workspace.state.borrow();
            let sz_txt = st
                .doc
                .path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| paint_cutout::format_bytes(m.len()))
                .unwrap_or_else(|| tr("Not saved yet"));
            (
                st.doc.width(),
                st.doc.height(),
                st.doc.has_transparency(),
                sz_txt,
            )
        };
        let me = self.clone();
        dialogs::open_properties_dialog(
            &self.window,
            cur_w,
            cur_h,
            has_alpha,
            file_size_text,
            move |nw, nh| {
                if let Err(err) = me
                    .workspace
                    .state
                    .borrow_mut()
                    .doc
                    .resize_document(nw, nh, false)
                {
                    me.show_alert(&tr("Image too large"), &err.to_string());
                } else {
                    me.workspace.redraw();
                    me.sync_ui_state();
                }
            },
        );
    }

    fn print_image(&self) {
        self.workspace.commit_text();
        let comp = self.workspace.state.borrow().doc.composite();
        let op = gtk::PrintOperation::new();
        op.set_n_pages(1);
        op.connect_draw_page(move |_, ctx, _| {
            let cr = ctx.cairo_context();
            let pw = ctx.width();
            let ph = ctx.height();
            let iw = comp.width() as f64;
            let ih = comp.height() as f64;
            let scale = (pw / iw).min(ph / ih);
            if let Ok(surf) = crate::canvas_widget::rgba_to_cairo_surface(&comp) {
                cr.save().ok();
                cr.scale(scale, scale);
                let _ = cr.set_source_surface(&surf, 0.0, 0.0);
                let _ = cr.paint();
                cr.restore().ok();
            }
        });
        let _ = op.run(gtk::PrintOperationAction::PrintDialog, Some(&self.window));
    }

    fn rebuild_recent_menu(self: &Rc<Self>) {
        while let Some(c) = self.recent_box.first_child() {
            self.recent_box.remove(&c);
        }
        let recents = self.config.borrow().recent_files.clone();
        if recents.is_empty() {
            let lbl = gtk::Label::new(Some(&tr("No recent pictures")));
            lbl.add_css_class("dim-label");
            lbl.set_xalign(0.0);
            self.recent_box.append(&lbl);
            return;
        }
        for path in recents {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("file");
            let b = gtk::Button::with_label(name);
            b.add_css_class("flat");
            b.add_css_class("fluent-menu-item");
            b.set_tooltip_text(path.to_str());
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_xalign(0.0);
            }
            let me = self.clone();
            let p = self.file_pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                let path_c = path.clone();
                me.confirm_unsaved_then(move |w| w.load_path(&path_c));
            });
            self.recent_box.append(&b);
        }
        let clear = gtk::Button::with_label(&tr("Clear list"));
        clear.add_css_class("flat");
        clear.add_css_class("fluent-menu-item");
        if let Some(l) = clear.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
        let me = self.clone();
        let p = self.file_pop.clone();
        clear.connect_clicked(move |_| {
            p.popdown();
            me.config.borrow_mut().clear_recent();
            me.rebuild_recent_menu();
        });
        self.recent_box.append(&clear);
    }

    fn show_alert(&self, title: &str, text: &str) {
        dialogs::show_alert(&self.window, title, text);
    }

    fn show_shortcuts_dialog(&self) {
        dialogs::show_shortcuts_dialog(&self.window);
    }

    fn show_about_dialog(&self) {
        dialogs::show_about_dialog(&self.window);
    }
}

fn is_text_input_focused(window: &gtk::ApplicationWindow) -> bool {
    let Some(w) = gtk::prelude::RootExt::focus(window) else {
        return false;
    };
    w.is::<gtk::TextView>()
        || w.is::<gtk::Entry>()
        || w.is::<gtk::Text>()
        || w.is::<gtk::SpinButton>()
        || w.is::<gtk::Editable>()
}
