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
use crate::canvas_widget::CanvasWorkspace;
use crate::color_dialog::open_color_dialog;
use crate::config::AppConfig;
use crate::cutout_dialog::open_cutout_dialog;
use crate::dialogs;
use crate::icons::glyph_texture;
use crate::layers_panel::{LayersPanel, LayersPanelCallbacks};
use crate::ribbon::{Ribbon, RibbonCallbacks};
use crate::theme::{apply_theme_mode, is_dark_theme};

pub const APP_ID: &str = "io.github.DjaboDev.LinuxPaint";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

type NextWindowAction = Box<dyn FnOnce(Rc<PaintAppWindow>)>;
type NextWindowActionCell = Rc<RefCell<Option<NextWindowAction>>>;

pub struct PaintAppWindow {
    pub window: gtk::ApplicationWindow,
    pub workspace: CanvasWorkspace,
    pub ribbon: Rc<Ribbon>,
    pub layers_panel: Rc<LayersPanel>,
    pub layers_toggle_btn: gtk::ToggleButton,
    pub config: Rc<RefCell<AppConfig>>,
    pub title_label: gtk::Label,
    pub undo_btn: gtk::Button,
    pub redo_btn: gtk::Button,
    pub status_bar: gtk::Box,
    pub dim_lbl: gtk::Label,
    pub pos_lbl: gtk::Label,
    pub sel_lbl: gtk::Label,
    pub zoom_lbl: gtk::Label,
    pub zoom_scale: gtk::Scale,
    pub file_pop: gtk::Popover,
    pub recent_box: gtk::Box,
    header_icons: Vec<(gtk::Image, &'static str, u32)>,
    last_draw_tool: Cell<Tool>,
}

impl PaintAppWindow {
    pub fn build(app: &gtk::Application, initial_file: Option<PathBuf>) -> Rc<Self> {
        let cfg = AppConfig::load();
        apply_theme_mode(cfg.theme);

        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title(format!("{} — Linux Paint", tr("Untitled")))
            .default_width(cfg.width.max(720))
            .default_height(cfg.height.max(460))
            .build();
        if cfg.maximized {
            window.maximize();
        }

        let config = Rc::new(RefCell::new(cfg.clone()));

        // Native GTK4 HeaderBar — respects GNOME, KDE, Hyprland/Omarchy decoration layout!
        let header = gtk::HeaderBar::new();
        header.set_show_title_buttons(true);

        let mut header_icons: Vec<(gtk::Image, &'static str, u32)> = Vec::new();
        let make_hicon = |icons: &mut Vec<(gtk::Image, &'static str, u32)>, key: &'static str| {
            let img = gtk::Image::from_paintable(Some(&glyph_texture(key, 18, "#eeeeec")));
            img.set_pixel_size(18);
            icons.push((img.clone(), key, 18));
            img
        };

        // File menu button
        let file_btn = gtk::MenuButton::new();
        file_btn.set_has_frame(false);
        let file_inner = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        file_inner.append(&make_hicon(&mut header_icons, "document"));
        file_inner.append(&gtk::Label::new(Some(&tr("File"))));
        let file_arrow = gtk::Image::from_icon_name("pan-down-symbolic");
        file_arrow.set_pixel_size(12);
        file_arrow.set_opacity(0.75);
        file_inner.append(&file_arrow);
        file_btn.set_child(Some(&file_inner));
        let file_pop = gtk::Popover::new();
        let file_menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        file_menu_box.set_margin_top(6);
        file_menu_box.set_margin_bottom(6);
        file_menu_box.set_margin_start(6);
        file_menu_box.set_margin_end(6);

        let recent_box = gtk::Box::new(gtk::Orientation::Vertical, 2);

        // Quick header actions: Save, Undo, Redo
        let save_btn = gtk::Button::new();
        save_btn.add_css_class("flat");
        save_btn.set_tooltip_text(Some(&tr("Save (Ctrl+S)")));
        save_btn.set_child(Some(&make_hicon(&mut header_icons, "save")));

        let undo_btn = gtk::Button::new();
        undo_btn.add_css_class("flat");
        undo_btn.set_tooltip_text(Some(&tr("Undo (Ctrl+Z)")));
        undo_btn.set_child(Some(&make_hicon(&mut header_icons, "undo")));
        undo_btn.set_sensitive(false);

        let redo_btn = gtk::Button::new();
        redo_btn.add_css_class("flat");
        redo_btn.set_tooltip_text(Some(&tr("Redo (Ctrl+Y)")));
        redo_btn.set_child(Some(&make_hicon(&mut header_icons, "redo")));
        redo_btn.set_sensitive(false);

        header.pack_start(&file_btn);
        header.pack_start(&save_btn);
        header.pack_start(&undo_btn);
        header.pack_start(&redo_btn);

        let title_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        title_box.set_valign(gtk::Align::Center);
        let title_label = gtk::Label::new(Some(&tr("Untitled")));
        title_label.add_css_class("title");
        let sub_label = gtk::Label::new(Some("Linux Paint"));
        sub_label.add_css_class("subtitle");
        title_box.append(&title_label);
        title_box.append(&sub_label);
        header.set_title_widget(Some(&title_box));

        // Right hamburger menu button + Layers toggle button (matching Windows 11 MS Paint)
        let menu_btn = gtk::MenuButton::new();
        menu_btn.set_has_frame(false);
        menu_btn.set_icon_name("open-menu-symbolic");
        menu_btn.set_tooltip_text(Some(&tr("Main menu")));
        let main_pop = gtk::Popover::new();
        let main_menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        main_menu_box.set_margin_top(6);
        main_menu_box.set_margin_bottom(6);
        main_menu_box.set_margin_start(6);
        main_menu_box.set_margin_end(6);
        header.pack_end(&menu_btn);

        let layers_toggle_btn = gtk::ToggleButton::new();
        layers_toggle_btn.add_css_class("flat");
        layers_toggle_btn.set_focus_on_click(false);
        layers_toggle_btn.set_tooltip_text(Some(&format!("{} (Ctrl+Shift+L)", tr("Layers"))));
        let l_inner = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        l_inner.append(&make_hicon(&mut header_icons, "layers"));
        l_inner.append(&gtk::Label::new(Some(&tr("Layers"))));
        layers_toggle_btn.set_child(Some(&l_inner));
        header.pack_end(&layers_toggle_btn);

        window.set_titlebar(Some(&header));

        // Workspace + status bar
        let workspace = CanvasWorkspace::new(cfg.show_rulers, cfg.center_canvas);
        {
            let mut st = workspace.state.borrow_mut();
            st.show_grid = cfg.show_grid;
            st.doc.antialias = cfg.antialias;
        }

        let status_bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        status_bar.add_css_class("statusbar");
        status_bar.set_vexpand(false);
        status_bar.set_visible(cfg.show_statusbar);
        let dim_lbl = gtk::Label::new(Some("354 × 408 px"));
        let pos_lbl = gtk::Label::new(Some(""));
        pos_lbl.set_width_chars(14);
        let sel_lbl = gtk::Label::new(Some(""));
        let sp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        sp.set_hexpand(true);
        let zoom_lbl = gtk::Label::new(Some("100%"));
        zoom_lbl.set_width_chars(5);
        let zoom_minus = gtk::Button::with_label("−");
        zoom_minus.add_css_class("flat");
        let zoom_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 25.0, 800.0, 25.0);
        zoom_scale.set_value(100.0);
        zoom_scale.set_size_request(130, -1);
        let zoom_plus = gtk::Button::with_label("+");
        zoom_plus.add_css_class("flat");

        for w in [
            dim_lbl.upcast_ref::<gtk::Widget>(),
            pos_lbl.upcast_ref(),
            sel_lbl.upcast_ref(),
            sp.upcast_ref(),
            zoom_lbl.upcast_ref(),
            zoom_minus.upcast_ref(),
            zoom_scale.upcast_ref(),
            zoom_plus.upcast_ref(),
        ] {
            status_bar.append(w);
        }

        // Deferred self-reference cell so callbacks inside Ribbon can reach `PaintAppWindow`
        let this_cell: Rc<RefCell<Option<Rc<Self>>>> = Rc::new(RefCell::new(None));

        let dispatch_action: Rc<dyn Fn(&'static str)> = {
            let tc = this_cell.clone();
            Rc::new(move |action: &'static str| {
                if let Some(me) = tc.borrow().as_ref().cloned() {
                    me.handle_action(action);
                }
            })
        };

        let ribbon = Rc::new(Ribbon::new(
            RibbonCallbacks {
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
                on_width: {
                    let tc = this_cell.clone();
                    Rc::new(move |w| {
                        if let Some(me) = tc.borrow().as_ref().cloned() {
                            me.set_width(w);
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
                            me.workspace.state.borrow_mut().doc.selection_mode = mode;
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
                on_rulers: {
                    let tc = this_cell.clone();
                    Rc::new(move |show| {
                        if let Some(me) = tc.borrow().as_ref().cloned() {
                            me.workspace.set_rulers_visible(show);
                            me.config.borrow_mut().show_rulers = show;
                        }
                    })
                },
                on_grid: {
                    let tc = this_cell.clone();
                    Rc::new(move |show| {
                        if let Some(me) = tc.borrow().as_ref().cloned() {
                            me.workspace.state.borrow_mut().show_grid = show;
                            me.config.borrow_mut().show_grid = show;
                            me.workspace.queue_overlay_redraw();
                        }
                    })
                },
                on_statusbar: {
                    let tc = this_cell.clone();
                    Rc::new(move |show| {
                        if let Some(me) = tc.borrow().as_ref().cloned() {
                            me.status_bar.set_visible(show);
                            me.config.borrow_mut().show_statusbar = show;
                        }
                    })
                },
                on_center_canvas: {
                    let tc = this_cell.clone();
                    Rc::new(move |center| {
                        if let Some(me) = tc.borrow().as_ref().cloned() {
                            me.workspace.set_center_canvas(center);
                            me.config.borrow_mut().center_canvas = center;
                            me.config.borrow().save();
                        }
                    })
                },
                on_antialias: {
                    let tc = this_cell.clone();
                    Rc::new(move |on| {
                        if let Some(me) = tc.borrow().as_ref().cloned() {
                            let refresh = {
                                let mut st = me.workspace.state.borrow_mut();
                                st.doc.antialias = on;
                                if st.doc.has_active_shape() {
                                    st.doc.refresh_active_shape();
                                    true
                                } else {
                                    false
                                }
                            };
                            me.config.borrow_mut().antialias = on;
                            if refresh {
                                me.workspace.redraw();
                            }
                        }
                    })
                },
                on_theme: {
                    let tc = this_cell.clone();
                    Rc::new(move |mode| {
                        if let Some(me) = tc.borrow().as_ref().cloned() {
                            apply_theme_mode(mode);
                            me.config.borrow_mut().theme = mode;
                            me.config.borrow().save();
                            let me_ref = me.clone();
                            glib::idle_add_local_once(move || {
                                me_ref.refresh_all_icons();
                            });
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
            },
            cfg.show_rulers,
            cfg.show_grid,
            cfg.show_statusbar,
            cfg.center_canvas,
            cfg.antialias,
            cfg.theme,
        ));

        // Sync initial font family with the ribbon's sans-serif default
        workspace.state.borrow_mut().text_style.family = ribbon.default_font.clone();

        // Populate File popover menu
        let add_menu_btn = |container: &gtk::Box,
                            label: &str,
                            act: &'static str,
                            pop: &gtk::Popover,
                            disp: &Rc<dyn Fn(&'static str)>| {
            let b = gtk::Button::with_label(&tr(label));
            b.add_css_class("flat");
            b.set_halign(gtk::Align::Fill);
            if let Some(lbl) = b.child().and_downcast::<gtk::Label>() {
                lbl.set_xalign(0.0);
            }
            let d = disp.clone();
            let p = pop.clone();
            b.connect_clicked(move |_| {
                p.popdown();
                d(act);
            });
            container.append(&b);
        };

        for (lbl, act) in [
            ("New", "new"),
            ("New (Transparent)", "new_transparent"),
            ("Open…", "open"),
            ("Save", "save"),
            ("Save as…", "save_as"),
            ("Print…", "print"),
        ] {
            add_menu_btn(&file_menu_box, lbl, act, &file_pop, &dispatch_action);
        }
        file_menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let rec_lbl = gtk::Label::new(Some(&tr("Recent pictures")));
        rec_lbl.set_xalign(0.0);
        rec_lbl.add_css_class("dim-label");
        file_menu_box.append(&rec_lbl);
        file_menu_box.append(&recent_box);
        file_menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        add_menu_btn(&file_menu_box, "Quit", "quit", &file_pop, &dispatch_action);
        file_pop.set_child(Some(&file_menu_box));
        file_btn.set_popover(Some(&file_pop));

        // Populate Main hamburger menu
        for (lbl, act) in [
            ("Resize…", "resize"),
            ("Properties…", "canvas_size"),
            ("Clear image", "clear"),
            ("Clear to transparent", "clear_transparent"),
            ("Local AI models…", "ai_models"),
            ("Keyboard shortcuts…", "shortcuts"),
            ("About Linux Paint", "about"),
        ] {
            add_menu_btn(&main_menu_box, lbl, act, &main_pop, &dispatch_action);
        }
        main_pop.set_child(Some(&main_menu_box));
        menu_btn.set_popover(Some(&main_pop));

        // Collapsible right-hand Layers panel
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
            on_close: {
                let tc = this_cell.clone();
                Rc::new(move || {
                    if let Some(me) = tc.borrow().as_ref().cloned() {
                        me.layers_toggle_btn.set_active(false);
                    }
                })
            },
        }));

        // Main vertical layout (ribbon + horizontal split [canvas | collapsible layers panel] + status bar)
        let center_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        center_row.set_hexpand(true);
        center_row.set_vexpand(true);
        center_row.append(&workspace.root);
        center_row.append(&layers_panel.revealer);

        let main_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        main_box.append(&ribbon.root);
        main_box.append(&center_row);
        main_box.append(&status_bar);
        window.set_child(Some(&main_box));

        let me = Rc::new(Self {
            window: window.clone(),
            workspace: workspace.clone(),
            ribbon: ribbon.clone(),
            layers_panel: layers_panel.clone(),
            layers_toggle_btn: layers_toggle_btn.clone(),
            config,
            title_label,
            undo_btn: undo_btn.clone(),
            redo_btn: redo_btn.clone(),
            status_bar,
            dim_lbl,
            pos_lbl,
            sel_lbl,
            zoom_lbl,
            zoom_scale: zoom_scale.clone(),
            file_pop: file_pop.clone(),
            recent_box,
            header_icons,
            last_draw_tool: Cell::new(Tool::Brush),
        });
        *this_cell.borrow_mut() = Some(me.clone());

        // Header buttons
        {
            let m = me.clone();
            save_btn.connect_clicked(move |_| m.handle_action("save"));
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
            layers_toggle_btn.connect_toggled(move |btn| {
                m.layers_panel.set_visible_panel(btn.is_active());
                if btn.is_active() {
                    m.layers_panel.sync(&m.workspace.state.borrow().doc);
                }
            });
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
                    m.workspace.set_zoom_percent(sc.value().round() as i32);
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
                m.sel_lbl.set_text(&sel_text);
            });
        }
        {
            let m = me.clone();
            let g = zoom_guard.clone();
            workspace.connect_zoom(move |pct| {
                g.set(true);
                m.zoom_scale.set_value(pct as f64);
                m.zoom_lbl.set_text(&format!("{pct}%"));
                g.set(false);
            });
        }
        {
            let m = me.clone();
            workspace.connect_pick(move |color, secondary| {
                m.set_color(color, secondary);
                // Match MS Paint: return to previous drawing tool after picking a color
                let prev = m.last_draw_tool.get();
                if prev != Tool::Picker {
                    m.set_tool(prev, false);
                }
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
        me.sync_ui_state();
        if let Some(p) = initial_file
            && p.is_file()
        {
            me.load_path(&p);
        }
        window.present();
        me
    }

    pub fn refresh_all_icons(&self) {
        let dark = is_dark_theme(&self.window);
        let color = if dark { "#eeeeec" } else { "#2e3436" };
        for (img, key, size) in &self.header_icons {
            img.set_paintable(Some(&glyph_texture(key, *size, color)));
        }
        self.ribbon.refresh_icons();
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
        let (title, dirty, w, h, can_undo, can_redo, tool, brush, has_sel, pri, sec) = {
            let st = self.workspace.state.borrow();
            let d = &st.doc;
            let name = d
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| tr("Untitled"));
            (
                name,
                d.dirty,
                d.width(),
                d.height(),
                d.can_undo() || st.active_text.is_some(),
                d.can_redo(),
                d.tool,
                d.brush_style,
                d.has_selection(),
                d.primary,
                d.secondary,
            )
        };
        let star = if dirty { " *" } else { "" };
        self.title_label.set_text(&format!("{title}{star}"));
        self.window
            .set_title(Some(&format!("{title}{star} — Linux Paint")));
        self.dim_lbl.set_text(&format!("{w} × {h} px"));
        self.undo_btn.set_sensitive(can_undo);
        self.redo_btn.set_sensitive(can_redo);
        self.ribbon.sync_tool(tool, brush, has_sel);
        self.ribbon.sync_colors(pri, sec);
        self.layers_panel.sync(&self.workspace.state.borrow().doc);
    }

    pub fn set_tool(&self, tool: Tool, commit: bool) {
        if commit {
            self.workspace.commit_text();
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
        self.ribbon.sync_width(clamped);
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
                st.doc.set_image(ImageBuffer::blank(354, 408, Rgba::WHITE), false);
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
                    .set_image(ImageBuffer::blank(354, 408, Rgba::TRANSPARENT), false);
                st.doc.path = None;
                st.doc.dirty = false;
                drop(st);
                me.workspace.redraw();
                me.sync_ui_state();
            }),
            "open" => self.confirm_unsaved_then(|me| me.open_file_dialog()),
            "save" => self.save_file_flow(false, None),
            "save_as" => self.save_file_flow(true, None),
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
                let bg = self.workspace.state.borrow().doc.secondary;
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
                let source = self.workspace.state.borrow().doc.active_image().clone();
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
                let source = self.workspace.state.borrow().doc.active_image().clone();
                let me = self.clone();
                open_smart_erase_dialog(&self.window, source, move |result| {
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
                let source = self.workspace.state.borrow().doc.active_image().clone();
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
            "ai_models" => open_models_manager_dialog(&self.window),
            "toggle_layers" => {
                let open = !self.layers_toggle_btn.is_active();
                self.layers_toggle_btn.set_active(open);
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
                        me.handle_action(if shift { "save_as" } else { "save" });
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
                            let cur = me.ribbon.rulers_chk.is_active();
                            me.ribbon.rulers_chk.set_active(!cur);
                        }
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::g | gdk::Key::G => {
                        let cur = me.ribbon.grid_chk.is_active();
                        me.ribbon.grid_chk.set_active(!cur);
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
                    if me.workspace.state.borrow().doc.has_active_shape() {
                        me.workspace.state.borrow_mut().doc.commit_active_shape();
                        me.workspace.redraw();
                        me.sync_ui_state();
                        return glib::Propagation::Stop;
                    }
                }
                gdk::Key::Escape => {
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

    fn save_file_flow(self: &Rc<Self>, save_as: bool, after_save: Option<Box<dyn FnOnce(Rc<Self>)>>) {
        self.workspace.commit_text();
        let existing_path = self.workspace.state.borrow().doc.path.clone();
        if !save_as && let Some(path) = existing_path {
            self.write_with_transparency_check(path, after_save);
            return;
        }

        let initial_dir = gio::File::for_path(self.config.borrow().effective_open_dir());
        let has_layers = self.workspace.state.borrow().doc.has_multiple_layers();
        let default_name = if has_layers {
            "Untitled.ora"
        } else {
            "Untitled.png"
        };
        let initial_name = existing_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or(default_name);

        let dialog = gtk::FileDialog::builder()
            .title(tr("Save image"))
            .initial_folder(&initial_dir)
            .initial_name(initial_name)
            .build();

        let me = self.clone();
        dialog.save(Some(&self.window), gio::Cancellable::NONE, move |res| {
            if let Ok(file) = res
                && let Some(mut path) = file.path()
            {
                if path.extension().is_none() {
                    path.set_extension(if has_layers { "ora" } else { "png" });
                }
                me.write_with_transparency_check(path, after_save);
            }
        });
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
                me.save_file_flow(false, cb);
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
