//! Interactive local AI dialogs:
//! - Smart Erase (LaMa ONNX inpainting + fast harmonic diffusion fallback)
//! - Object Select (MobileSAM interactive point segmentation + GrabCut fallback)
//! - Local AI Model Cache Manager (BiRefNet, MobileSAM, LaMa)

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use cairo::{Format, ImageSurface};
use gtk::prelude::*;
use paint_core::i18n::tr;
use paint_core::ImageBuffer;
use paint_cutout::inpaint::fast_diffusion_inpaint;
#[cfg(feature = "ai")]
use paint_cutout::inpaint::lama_inpaint;
#[cfg(feature = "ai")]
use paint_cutout::models::download_group;
use paint_cutout::models::{
    delete_group, format_bytes, group_disk_bytes, group_ready, total_cache_bytes, ModelGroup,
};
use paint_cutout::morphology::paint_single_mask_line;
use paint_cutout::object_select::{fast_local_object_mask, SamPoint};
#[cfg(feature = "ai")]
use paint_cutout::object_select::{decode_points_mobilesam, encode_image_mobilesam, SamEmbedding};

use crate::config::{default_ai_providers, AiProviderConfig, AppConfig};

enum DownloadMsg {
    Progress(i32),
    Done(Result<(), String>),
}

type RefreshFnSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Opens the unified AI Hub dialog:
/// - Tab 1: Local ONNX models (BiRefNet, MobileSAM, LaMa — 100% offline & free).
/// - Tab 2: External Providers & MCP (optional Ollama, Claude, ChatGPT, Grok, MCP servers).
pub fn open_models_manager_dialog(
    parent: &gtk::ApplicationWindow,
    config: Rc<RefCell<AppConfig>>,
) {
    let dlg = gtk::Window::builder()
        .title(tr("AI Hub"))
        .transient_for(parent)
        .modal(true)
        .default_width(600)
        .default_height(520)
        .resizable(true)
        .build();

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 10);
    vbox.set_margin_top(14);
    vbox.set_margin_bottom(14);
    vbox.set_margin_start(16);
    vbox.set_margin_end(16);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_halign(gtk::Align::Center);
    vbox.append(&switcher);
    vbox.append(&stack);

    // ======================= TAB 1: LOCAL ONNX MODELS =======================
    let local_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    local_box.set_margin_top(6);

    let intro = gtk::Label::new(Some(&tr(
        "All models run 100% locally on this computer.",
    )));
    intro.set_xalign(0.0);
    intro.set_wrap(true);
    intro.add_css_class("dim-label");
    local_box.append(&intro);

    let rows_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let local_scroll = gtk::ScrolledWindow::new();
    local_scroll.set_vexpand(true);
    local_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    local_scroll.set_child(Some(&rows_box));
    local_box.append(&local_scroll);

    let total_lbl = gtk::Label::new(None);
    total_lbl.set_xalign(0.0);
    total_lbl.add_css_class("dim-label");
    local_box.append(&total_lbl);

    let cancel_flag = Arc::new(AtomicBool::new(false));
    let refresh_fn: RefreshFnSlot = Rc::new(RefCell::new(None));

    {
        let rows_c = rows_box.clone();
        let total_c = total_lbl.clone();
        let cancel_c = cancel_flag.clone();
        let rf_holder = refresh_fn.clone();
        let rebuild = Rc::new(move || {
            while let Some(child) = rows_c.first_child() {
                rows_c.remove(&child);
            }
            total_c.set_text(&format!(
                "{} {}",
                tr("Cache size:"),
                format_bytes(total_cache_bytes())
            ));

            for group in ModelGroup::ALL {
                let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
                card.add_css_class("ai-hub-card");

                let top_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                let info_col = gtk::Box::new(gtk::Orientation::Vertical, 2);
                info_col.set_hexpand(true);

                let title = gtk::Label::new(Some(&tr(group.title_key())));
                title.set_xalign(0.0);
                title.add_css_class("heading");
                let ready = group_ready(group);
                let status_str = if ready {
                    format!(
                        "{} • {} ({})",
                        group.model_display_name(),
                        tr("Downloaded"),
                        format_bytes(group_disk_bytes(group))
                    )
                } else {
                    format!(
                        "{} • {} (~{} MB)",
                        group.model_display_name(),
                        tr("Not downloaded"),
                        group.approx_mb()
                    )
                };
                let sub = gtk::Label::new(Some(&status_str));
                sub.set_xalign(0.0);
                sub.set_wrap(true);
                sub.add_css_class("dim-label");
                info_col.append(&title);
                info_col.append(&sub);

                let btn_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                btn_box.set_valign(gtk::Align::Center);
                let progress = gtk::ProgressBar::new();
                progress.set_visible(false);
                progress.set_show_text(true);

                if ready {
                    let del_btn = gtk::Button::with_label(&tr("Delete from cache"));
                    del_btn.add_css_class("destructive-action");
                    let rf = rf_holder.clone();
                    del_btn.connect_clicked(move |_| {
                        let _ = delete_group(group);
                        if let Some(f) = rf.borrow().as_ref() {
                            f();
                        }
                    });
                    btn_box.append(&del_btn);
                } else {
                    let dl_btn = gtk::Button::with_label(&tr("Download"));
                    dl_btn.add_css_class("suggested-action");
                    let prog_c = progress.clone();
                    let cancel_dl = cancel_c.clone();
                    let rf = rf_holder.clone();
                    let sub_c = sub.clone();
                    dl_btn.connect_clicked(move |b| {
                        b.set_sensitive(false);
                        prog_c.set_visible(true);
                        prog_c.set_fraction(0.0);
                        cancel_dl.store(false, Ordering::Relaxed);
                        let (tx, rx) = mpsc::channel::<DownloadMsg>();
                        let flag = cancel_dl.clone();
                        std::thread::spawn(move || {
                            #[cfg(feature = "ai")]
                            let res = download_group(
                                group,
                                |pct| {
                                    let _ = tx.send(DownloadMsg::Progress(pct));
                                },
                                &flag,
                            )
                            .map_err(|e| e.to_string());
                            #[cfg(not(feature = "ai"))]
                            let res: Result<(), String> =
                                Err("AI feature disabled in this build".into());
                            let _ = tx.send(DownloadMsg::Done(res));
                        });

                        let b_c = b.clone();
                        let p_c = prog_c.clone();
                        let rf_c = rf.clone();
                        let s_c = sub_c.clone();
                        glib::timeout_add_local(Duration::from_millis(80), move || {
                            while let Ok(msg) = rx.try_recv() {
                                match msg {
                                    DownloadMsg::Progress(pct) => {
                                        if pct < 0 {
                                            p_c.pulse();
                                        } else {
                                            p_c.set_fraction(pct as f64 / 100.0);
                                            p_c.set_text(Some(&format!("{pct}%")));
                                        }
                                    }
                                    DownloadMsg::Done(Ok(())) => {
                                        if let Some(f) = rf_c.borrow().as_ref() {
                                            f();
                                        }
                                        return glib::ControlFlow::Break;
                                    }
                                    DownloadMsg::Done(Err(err)) => {
                                        p_c.set_visible(false);
                                        b_c.set_sensitive(true);
                                        s_c.set_text(&err);
                                        return glib::ControlFlow::Break;
                                    }
                                }
                            }
                            glib::ControlFlow::Continue
                        });
                    });
                    btn_box.append(&dl_btn);
                }

                top_row.append(&info_col);
                top_row.append(&btn_box);
                card.append(&top_row);
                card.append(&progress);
                rows_c.append(&card);
            }
        });
        *refresh_fn.borrow_mut() = Some(rebuild.clone());
        rebuild();
    }
    stack.add_titled(&local_box, Some("local"), &tr("Local models"));

    // ======================= TAB 2: EXTERNAL PROVIDERS & MCP =======================
    let ext_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    ext_box.set_margin_top(6);

    let ext_intro = gtk::Label::new(Some(&tr(
        "Configure external providers (Ollama, OpenAI, Claude, Grok) or local MCP servers for optional integrations. No account or paid service is required.",
    )));
    ext_intro.set_xalign(0.0);
    ext_intro.set_wrap(true);
    ext_intro.add_css_class("dim-label");
    ext_box.append(&ext_intro);

    let providers_list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let providers_init: Vec<AiProviderConfig> = {
        let mut cfg = config.borrow_mut();
        if cfg.ai_providers.is_empty() {
            cfg.ai_providers = default_ai_providers();
        }
        cfg.ai_providers.clone()
    };

    type ProviderFieldWidgets = (
        AiProviderConfig,
        gtk::Switch,
        gtk::Entry,
        gtk::Entry,
        gtk::PasswordEntry,
    );
    let mut field_handles: Vec<ProviderFieldWidgets> = Vec::with_capacity(providers_init.len());

    for prov in providers_init {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        card.add_css_class("ai-hub-card");

        let hdr = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let name_lbl = gtk::Label::new(Some(&prov.name));
        name_lbl.set_xalign(0.0);
        name_lbl.set_hexpand(true);
        name_lbl.add_css_class("heading");
        let sw = gtk::Switch::new();
        sw.set_active(prov.enabled);
        sw.set_valign(gtk::Align::Center);
        hdr.append(&name_lbl);
        hdr.append(&sw);
        card.append(&hdr);

        let grid = gtk::Grid::new();
        grid.set_row_spacing(5);
        grid.set_column_spacing(8);

        let ep_lbl = gtk::Label::new(Some(&tr("Endpoint / Command")));
        ep_lbl.set_xalign(0.0);
        ep_lbl.add_css_class("dim-label");
        let ep_entry = gtk::Entry::new();
        ep_entry.set_text(&prov.endpoint);
        ep_entry.set_hexpand(true);

        let mod_lbl = gtk::Label::new(Some(&tr("Model")));
        mod_lbl.set_xalign(0.0);
        mod_lbl.add_css_class("dim-label");
        let mod_entry = gtk::Entry::new();
        mod_entry.set_text(&prov.model);
        mod_entry.set_hexpand(true);

        let key_lbl = gtk::Label::new(Some(&tr("API key (optional)")));
        key_lbl.set_xalign(0.0);
        key_lbl.add_css_class("dim-label");
        let key_entry = gtk::PasswordEntry::new();
        key_entry.set_show_peek_icon(true);
        key_entry.set_text(&prov.api_key);
        key_entry.set_hexpand(true);

        grid.attach(&ep_lbl, 0, 0, 1, 1);
        grid.attach(&ep_entry, 1, 0, 1, 1);
        grid.attach(&mod_lbl, 0, 1, 1, 1);
        grid.attach(&mod_entry, 1, 1, 1, 1);
        grid.attach(&key_lbl, 0, 2, 1, 1);
        grid.attach(&key_entry, 1, 2, 1, 1);
        card.append(&grid);

        providers_list.append(&card);
        field_handles.push((prov, sw, ep_entry, mod_entry, key_entry));
    }

    let ext_scroll = gtk::ScrolledWindow::new();
    ext_scroll.set_vexpand(true);
    ext_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    ext_scroll.set_child(Some(&providers_list));
    ext_box.append(&ext_scroll);

    let ext_footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let saved_lbl = gtk::Label::new(None);
    saved_lbl.set_xalign(0.0);
    saved_lbl.set_hexpand(true);
    saved_lbl.add_css_class("dim-label");
    let save_cfg_btn = gtk::Button::with_label(&tr("Save settings"));
    save_cfg_btn.add_css_class("suggested-action");
    {
        let cfg_c = config.clone();
        let sl = saved_lbl.clone();
        save_cfg_btn.connect_clicked(move |_| {
            let updated: Vec<AiProviderConfig> = field_handles
                .iter()
                .map(|(base, sw, ep, md, ky)| AiProviderConfig {
                    id: base.id.clone(),
                    name: base.name.clone(),
                    kind: base.kind.clone(),
                    endpoint: ep.text().trim().to_string(),
                    model: md.text().trim().to_string(),
                    api_key: ky.text().trim().to_string(),
                    enabled: sw.is_active(),
                })
                .collect();
            let mut cfg = cfg_c.borrow_mut();
            cfg.ai_providers = updated;
            cfg.save();
            sl.set_text(&tr("Settings saved."));
        });
    }
    ext_footer.append(&saved_lbl);
    ext_footer.append(&save_cfg_btn);
    ext_box.append(&ext_footer);

    stack.add_titled(&ext_box, Some("external"), &tr("External providers & MCP"));

    let close_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    close_row.set_halign(gtk::Align::End);
    let close_btn = gtk::Button::with_label(&tr("Close"));
    {
        let d = dlg.clone();
        let cf = cancel_flag.clone();
        close_btn.connect_clicked(move |_| {
            cf.store(true, Ordering::Relaxed);
            d.close();
        });
    }
    close_row.append(&close_btn);
    vbox.append(&close_row);

    {
        let cf = cancel_flag.clone();
        dlg.connect_close_request(move |_| {
            cf.store(true, Ordering::Relaxed);
            glib::Propagation::Proceed
        });
    }

    dlg.set_child(Some(&vbox));
    dlg.present();
}

/// Opens the interactive Smart Erase dialog (paint over unwanted object -> LaMa ONNX local erase).
/// If `initial_mask` is provided (for example from an active canvas selection), it pre-fills the mask.
pub fn open_smart_erase_dialog<F: Fn(ImageBuffer) + 'static>(
    parent: &gtk::ApplicationWindow,
    source: ImageBuffer,
    initial_mask: Option<Vec<u8>>,
    on_apply: F,
) {
    let dlg = gtk::Window::builder()
        .title(tr("Smart erase (local AI)"))
        .transient_for(parent)
        .modal(true)
        .default_width(880)
        .default_height(640)
        .build();

    let w = source.width() as usize;
    let h = source.height() as usize;

    struct State {
        source: ImageBuffer,
        working: ImageBuffer,
        result: Option<ImageBuffer>,
        mask: Vec<u8>,
        brush_radius: i32,
        show_original: bool,
        busy: bool,
        last_pt: Option<(i32, i32)>,
        hover_widget: Option<(f64, f64)>,
        paint_value: u8,
    }

    let mask = initial_mask
        .filter(|m| m.len() == w * h)
        .unwrap_or_else(|| vec![0u8; w * h]);
    let state = Rc::new(RefCell::new(State {
        source: source.clone(),
        working: source.clone(),
        result: None,
        mask,
        brush_radius: 26,
        show_original: false,
        busy: false,
        last_pt: None,
        hover_widget: None,
        paint_value: 255,
    }));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let on_apply = Rc::new(on_apply);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(14);
    root.set_margin_end(14);

    // Top controls bar
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let hint = gtk::Label::new(Some(&tr(
        "Paint over the object to remove and click Erase with AI.",
    )));
    hint.set_xalign(0.0);
    hint.set_hexpand(true);
    hint.set_wrap(true);
    top.append(&hint);

    let dl_btn = gtk::Button::with_label(&format!(
        "{} (~{} MB)",
        tr("Download AI model"),
        ModelGroup::SmartErase.approx_mb()
    ));
    dl_btn.set_visible(!group_ready(ModelGroup::SmartErase));
    top.append(&dl_btn);
    root.append(&top);

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let brush_lbl = gtk::Label::new(Some(&tr("Brush (px)")));
    let brush_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 4.0, 96.0, 1.0);
    brush_scale.set_value(26.0);
    brush_scale.set_size_request(130, -1);
    let clear_btn = gtk::Button::with_label(&tr("Clear mask"));
    let orig_chk = gtk::CheckButton::with_label(&tr("Show original"));
    let erase_btn = gtk::Button::with_label(&tr("Erase with AI"));
    erase_btn.add_css_class("suggested-action");

    bar.append(&brush_lbl);
    bar.append(&brush_scale);
    bar.append(&clear_btn);
    bar.append(&orig_chk);
    let sp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    sp.set_hexpand(true);
    bar.append(&sp);
    bar.append(&erase_btn);
    root.append(&bar);

    let progress = gtk::ProgressBar::new();
    progress.set_visible(false);
    progress.set_show_text(true);
    root.append(&progress);

    // Drawing preview canvas
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_cursor_from_name(Some("crosshair"));
    {
        let st_c = state.clone();
        area.set_draw_func(move |_, cr, aw, ah| {
            let st = st_c.borrow();
            let img = if st.show_original {
                &st.source
            } else {
                st.result.as_ref().unwrap_or(&st.working)
            };
            let (ox, oy, scale) = fit_rect(img.width(), img.height(), aw, ah);
            draw_image_buffer(cr, img, ox, oy, scale);

            // Overlay painted red mask when painting or viewing original
            if st.mask.iter().any(|&v| v > 127) && (st.result.is_none() || st.show_original) {
                draw_mask_overlay(
                    cr,
                    &st.mask,
                    img.width(),
                    img.height(),
                    ox,
                    oy,
                    scale,
                    (235, 55, 65, 130),
                );
            }

            // Live circular brush size ring under pointer
            if let Some((hx, hy)) = st.hover_widget {
                let r = (st.brush_radius as f64 * scale).max(3.0);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.75);
                cr.set_line_width(2.2);
                cr.arc(hx, hy, r, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.92);
                cr.set_line_width(1.2);
                cr.arc(hx, hy, r, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
            }
        });
    }

    // Track pointer hover for live circular brush preview
    {
        let motion = gtk::EventControllerMotion::new();
        let st_m = state.clone();
        let a_m = area.clone();
        motion.connect_motion(move |_, x, y| {
            st_m.borrow_mut().hover_widget = Some((x, y));
            a_m.queue_draw();
        });
        let st_l = state.clone();
        let a_l = area.clone();
        motion.connect_leave(move |_| {
            st_l.borrow_mut().hover_widget = None;
            a_l.queue_draw();
        });
        area.add_controller(motion);
    }

    // Paint drag gesture on mask (Left = paint red mask, Right = erase from mask)
    let drag = gtk::GestureDrag::new();
    drag.set_button(0);
    let drag_start = Rc::new(RefCell::new((0.0f64, 0.0f64)));
    {
        let st_c = state.clone();
        let a_c = area.clone();
        let ds = drag_start.clone();
        drag.connect_drag_begin(move |g, x, y| {
            let btn = g.current_button();
            if btn != 1 && btn != 3 {
                return;
            }
            *ds.borrow_mut() = (x, y);
            let mut st = st_c.borrow_mut();
            if st.busy {
                return;
            }
            // If user already ran an erase and starts painting again, chain onto the erased result!
            if let Some(prev_res) = st.result.take() {
                st.working = prev_res;
                st.mask.fill(0);
            }
            st.paint_value = if btn == 3 { 0 } else { 255 };
            let (ox, oy, scale) =
                fit_rect(st.working.width(), st.working.height(), a_c.width(), a_c.height());
            let pt = (
                ((x - ox) / scale).floor() as i32,
                ((y - oy) / scale).floor() as i32,
            );
            let width = (st.brush_radius.max(1) * 2) as u32;
            let iw = st.working.width() as usize;
            let ih = st.working.height() as usize;
            let val = st.paint_value;
            paint_single_mask_line(&mut st.mask, iw, ih, pt, pt, width, val);
            st.last_pt = Some(pt);
            st.hover_widget = Some((x, y));
            drop(st);
            a_c.queue_draw();
        });
    }
    {
        let st_c = state.clone();
        let a_c = area.clone();
        let ds = drag_start.clone();
        drag.connect_drag_update(move |_, dx, dy| {
            let (sx, sy) = *ds.borrow();
            let mut st = st_c.borrow_mut();
            if st.busy || st.last_pt.is_none() {
                return;
            }
            let (ox, oy, scale) =
                fit_rect(st.source.width(), st.source.height(), a_c.width(), a_c.height());
            let pt = (
                ((sx + dx - ox) / scale).floor() as i32,
                ((sy + dy - oy) / scale).floor() as i32,
            );
            let prev = st.last_pt.unwrap_or(pt);
            let width = (st.brush_radius.max(1) * 2) as u32;
            let iw = st.source.width() as usize;
            let ih = st.source.height() as usize;
            let val = st.paint_value;
            paint_single_mask_line(&mut st.mask, iw, ih, prev, pt, width, val);
            st.last_pt = Some(pt);
            st.hover_widget = Some((sx + dx, sy + dy));
            drop(st);
            a_c.queue_draw();
        });
    }
    {
        let st_c = state.clone();
        drag.connect_drag_end(move |_, _, _| {
            st_c.borrow_mut().last_pt = None;
        });
    }
    area.add_controller(drag);

    let frame = gtk::Frame::new(None);
    frame.set_hexpand(true);
    frame.set_vexpand(true);
    frame.set_child(Some(&area));
    root.append(&frame);

    // Footer buttons
    let status_lbl = gtk::Label::new(Some(&tr(
        "The original image changes only when you click Apply.",
    )));
    status_lbl.set_xalign(0.0);
    status_lbl.set_wrap(true);
    status_lbl.set_hexpand(true);
    status_lbl.add_css_class("dim-label");

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.append(&status_lbl);
    let cancel_btn = gtk::Button::with_label(&tr("Cancel"));
    let apply_btn = gtk::Button::with_label(&tr("Apply"));
    apply_btn.add_css_class("suggested-action");
    apply_btn.set_sensitive(false);
    footer.append(&cancel_btn);
    footer.append(&apply_btn);
    root.append(&footer);

    // Wire brush / clear / original
    {
        let st_c = state.clone();
        brush_scale.connect_value_changed(move |sc| {
            st_c.borrow_mut().brush_radius = sc.value().round() as i32;
        });
    }
    {
        let st_c = state.clone();
        let a_c = area.clone();
        let ab = apply_btn.clone();
        clear_btn.connect_clicked(move |_| {
            let mut st = st_c.borrow_mut();
            st.mask.fill(0);
            st.working = st.source.clone();
            st.result = None;
            ab.set_sensitive(false);
            drop(st);
            a_c.queue_draw();
        });
    }
    {
        let st_c = state.clone();
        let a_c = area.clone();
        orig_chk.connect_toggled(move |c| {
            st_c.borrow_mut().show_original = c.is_active();
            a_c.queue_draw();
        });
    }

    // Download LaMa button
    {
        let prog = progress.clone();
        let status = status_lbl.clone();
        let cf = cancel_flag.clone();
        dl_btn.connect_clicked(move |b| {
            b.set_sensitive(false);
            prog.set_visible(true);
            prog.set_fraction(0.0);
            cf.store(false, Ordering::Relaxed);
            status.set_text(&tr(
                "Downloading local model (~220 MB). After download, images are processed on this computer.",
            ));
            let (tx, rx) = mpsc::channel::<DownloadMsg>();
            let flag = cf.clone();
            std::thread::spawn(move || {
                #[cfg(feature = "ai")]
                let res = download_group(
                    ModelGroup::SmartErase,
                    |pct| {
                        let _ = tx.send(DownloadMsg::Progress(pct));
                    },
                    &flag,
                )
                .map_err(|e| e.to_string());
                #[cfg(not(feature = "ai"))]
                let res: Result<(), String> = Err("AI feature disabled".into());
                let _ = tx.send(DownloadMsg::Done(res));
            });
            let b_c = b.clone();
            let p_c = prog.clone();
            let s_c = status.clone();
            glib::timeout_add_local(Duration::from_millis(80), move || {
                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        DownloadMsg::Progress(pct) => {
                            if pct < 0 {
                                p_c.pulse();
                            } else {
                                p_c.set_fraction(pct as f64 / 100.0);
                                p_c.set_text(Some(&format!("{pct}%")));
                            }
                        }
                        DownloadMsg::Done(Ok(())) => {
                            p_c.set_visible(false);
                            b_c.set_visible(false);
                            s_c.set_text(&tr("Model ready. Click Detect with AI to create a preview."));
                            return glib::ControlFlow::Break;
                        }
                        DownloadMsg::Done(Err(err)) => {
                            p_c.set_visible(false);
                            b_c.set_sensitive(true);
                            s_c.set_text(&err);
                            return glib::ControlFlow::Break;
                        }
                    }
                }
                glib::ControlFlow::Continue
            });
        });
    }

    // Run Erase (LaMa ONNX if downloaded, else instant harmonic diffusion fallback)
    {
        let st_c = state.clone();
        let prog = progress.clone();
        let status = status_lbl.clone();
        let a_c = area.clone();
        let ab = apply_btn.clone();
        let orig_c = orig_chk.clone();
        erase_btn.connect_clicked(move |b| {
            let (src, mask) = {
                let mut st = st_c.borrow_mut();
                if st.busy {
                    return;
                }
                if !st.mask.iter().any(|&v| v > 127) {
                    status.set_text(&tr(
                        "Paint over the object to remove and click Erase with AI.",
                    ));
                    return;
                }
                st.busy = true;
                st.show_original = false;
                (st.working.clone(), st.mask.clone())
            };
            orig_c.set_active(false);
            b.set_sensitive(false);
            ab.set_sensitive(false);
            prog.set_visible(true);
            prog.pulse();
            status.set_text(&tr(
                "Processing locally… you can cancel without changing the image.",
            ));

            let (tx, rx) = mpsc::channel::<Result<ImageBuffer, String>>();
            std::thread::spawn(move || {
                let res = {
                    #[cfg(feature = "ai")]
                    if group_ready(ModelGroup::SmartErase) {
                        lama_inpaint(&src, &mask).map_err(|e| e.to_string())
                    } else {
                        fast_diffusion_inpaint(&src, &mask).map_err(|e| e.to_string())
                    }
                    #[cfg(not(feature = "ai"))]
                    fast_diffusion_inpaint(&src, &mask).map_err(|e| e.to_string())
                };
                let _ = tx.send(res);
            });

            let b_c = b.clone();
            let p_c = prog.clone();
            let s_c = status.clone();
            let st_r = st_c.clone();
            let area_r = a_c.clone();
            let ab_r = ab.clone();
            glib::timeout_add_local(Duration::from_millis(60), move || {
                p_c.pulse();
                if let Ok(res) = rx.try_recv() {
                    p_c.set_visible(false);
                    b_c.set_sensitive(true);
                    let mut st = st_r.borrow_mut();
                    st.busy = false;
                    match res {
                        Ok(img) => {
                            st.result = Some(img);
                            ab_r.set_sensitive(true);
                            s_c.set_text(&tr(
                                "The original image changes only when you click Apply.",
                            ));
                        }
                        Err(err) => {
                            s_c.set_text(&err);
                        }
                    }
                    drop(st);
                    area_r.queue_draw();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        });
    }

    // Cancel / Apply
    {
        let d = dlg.clone();
        let cf = cancel_flag.clone();
        cancel_btn.connect_clicked(move |_| {
            cf.store(true, Ordering::Relaxed);
            d.close();
        });
    }
    {
        let d = dlg.clone();
        let st_c = state.clone();
        let cb = on_apply.clone();
        apply_btn.connect_clicked(move |_| {
            if let Some(res) = st_c.borrow().result.clone() {
                cb(res);
                d.close();
            }
        });
    }

    dlg.set_child(Some(&root));
    dlg.present();
}

/// Opens the interactive Object Select dialog (MobileSAM click-to-select + GrabCut fallback).
/// User can either apply the mask as an active canvas selection OR directly smart-erase it!
pub fn open_object_select_dialog<FS, FE>(
    parent: &gtk::ApplicationWindow,
    source: ImageBuffer,
    on_select_mask: FS,
    on_erase_result: FE,
) where
    FS: Fn(Vec<u8>) + 'static,
    FE: Fn(ImageBuffer) + 'static,
{
    let dlg = gtk::Window::builder()
        .title(tr("Object select (local AI)"))
        .transient_for(parent)
        .modal(true)
        .default_width(880)
        .default_height(640)
        .build();

    struct State {
        source: ImageBuffer,
        points: Vec<SamPoint>,
        mask: Option<Vec<u8>>,
        #[cfg(feature = "ai")]
        embedding: Option<SamEmbedding>,
        busy: bool,
    }

    let state = Rc::new(RefCell::new(State {
        source: source.clone(),
        points: Vec::new(),
        mask: None,
        #[cfg(feature = "ai")]
        embedding: None,
        busy: false,
    }));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let on_select_mask = Rc::new(on_select_mask);
    let on_erase_result = Rc::new(on_erase_result);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(14);
    root.set_margin_end(14);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let hint = gtk::Label::new(Some(&tr(
        "Click on the object to select (right-click excludes areas).",
    )));
    hint.set_xalign(0.0);
    hint.set_hexpand(true);
    hint.set_wrap(true);
    top.append(&hint);

    let dl_btn = gtk::Button::with_label(&format!(
        "{} (~{} MB)",
        tr("Download AI model"),
        ModelGroup::ObjectSelect.approx_mb()
    ));
    dl_btn.set_visible(!group_ready(ModelGroup::ObjectSelect));
    let clear_btn = gtk::Button::with_label(&tr("Clear points"));
    top.append(&dl_btn);
    top.append(&clear_btn);
    root.append(&top);

    let progress = gtk::ProgressBar::new();
    progress.set_visible(false);
    progress.set_show_text(true);
    root.append(&progress);

    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_cursor_from_name(Some("crosshair"));
    {
        let st_c = state.clone();
        area.set_draw_func(move |_, cr, aw, ah| {
            let st = st_c.borrow();
            let (ox, oy, scale) = fit_rect(st.source.width(), st.source.height(), aw, ah);
            draw_image_buffer(cr, &st.source, ox, oy, scale);

            if let Some(mask) = &st.mask {
                draw_mask_overlay(
                    cr,
                    mask,
                    st.source.width(),
                    st.source.height(),
                    ox,
                    oy,
                    scale,
                    (40, 130, 240, 120),
                );
            }

            // Draw positive (green) and negative (red) click markers
            for p in &st.points {
                let px = ox + p.x as f64 * scale;
                let py = oy + p.y as f64 * scale;
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.arc(px, py, 6.5, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
                if p.positive {
                    cr.set_source_rgb(0.15, 0.78, 0.32);
                } else {
                    cr.set_source_rgb(0.90, 0.22, 0.24);
                }
                cr.arc(px, py, 4.5, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
        });
    }

    let frame = gtk::Frame::new(None);
    frame.set_hexpand(true);
    frame.set_vexpand(true);
    frame.set_child(Some(&area));
    root.append(&frame);

    let status_lbl = gtk::Label::new(Some(&tr(
        "The original image changes only when you click Apply.",
    )));
    status_lbl.set_xalign(0.0);
    status_lbl.set_wrap(true);
    status_lbl.set_hexpand(true);
    status_lbl.add_css_class("dim-label");

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.append(&status_lbl);
    let cancel_btn = gtk::Button::with_label(&tr("Cancel"));
    let erase_obj_btn = gtk::Button::with_label(&tr("Erase selected object"));
    erase_obj_btn.set_sensitive(false);
    let apply_sel_btn = gtk::Button::with_label(&tr("Apply selection"));
    apply_sel_btn.add_css_class("suggested-action");
    apply_sel_btn.set_sensitive(false);
    footer.append(&cancel_btn);
    footer.append(&erase_obj_btn);
    footer.append(&apply_sel_btn);
    root.append(&footer);

    // Click handler (Left = positive point, Right = negative point)
    let click = gtk::GestureClick::new();
    click.set_button(0);
    {
        let st_c = state.clone();
        let a_c = area.clone();
        let prog = progress.clone();
        let status = status_lbl.clone();
        let apply_b = apply_sel_btn.clone();
        let erase_b = erase_obj_btn.clone();
        click.connect_pressed(move |g, _, x, y| {
            let btn = g.current_button();
            if btn != 1 && btn != 3 {
                return;
            }
            let positive = btn == 1;
            let (src, pts, existing_emb) = {
                let mut st = st_c.borrow_mut();
                if st.busy {
                    return;
                }
                let (ox, oy, scale) =
                    fit_rect(st.source.width(), st.source.height(), a_c.width(), a_c.height());
                let ix = ((x - ox) / scale) as f32;
                let iy = ((y - oy) / scale) as f32;
                if ix < 0.0
                    || iy < 0.0
                    || ix >= st.source.width() as f32
                    || iy >= st.source.height() as f32
                {
                    return;
                }
                st.points.push(SamPoint {
                    x: ix,
                    y: iy,
                    positive,
                });
                st.busy = true;
                #[cfg(feature = "ai")]
                let emb = st.embedding.clone();
                #[cfg(not(feature = "ai"))]
                let emb: Option<()> = None;
                (st.source.clone(), st.points.clone(), emb)
            };
            a_c.queue_draw();
            prog.set_visible(true);
            prog.pulse();
            status.set_text(&tr(
                "Processing locally… you can cancel without changing the image.",
            ));

            #[cfg(feature = "ai")]
            type SelectOut = Result<(Vec<u8>, Option<SamEmbedding>), String>;
            #[cfg(not(feature = "ai"))]
            type SelectOut = Result<(Vec<u8>, Option<()>), String>;

            let (tx, rx) = mpsc::channel::<SelectOut>();
            std::thread::spawn(move || {
                let res: SelectOut = {
                    #[cfg(feature = "ai")]
                    if group_ready(ModelGroup::ObjectSelect) {
                        let emb_res = match existing_emb {
                            Some(e) => Ok(e),
                            None => encode_image_mobilesam(&src).map_err(|e| e.to_string()),
                        };
                        match emb_res {
                            Ok(emb) => decode_points_mobilesam(&emb, &pts)
                                .map(|m| (m, Some(emb)))
                                .map_err(|e| e.to_string()),
                            Err(e) => Err(e),
                        }
                    } else {
                        fast_local_object_mask(&src, &pts)
                            .map(|m| (m, None))
                            .map_err(|e| e.to_string())
                    }
                    #[cfg(not(feature = "ai"))]
                    {
                        let _ = existing_emb;
                        fast_local_object_mask(&src, &pts)
                            .map(|m| (m, None))
                            .map_err(|e| e.to_string())
                    }
                };
                let _ = tx.send(res);
            });

            let st_r = st_c.clone();
            let area_r = a_c.clone();
            let p_r = prog.clone();
            let s_r = status.clone();
            let ab_r = apply_b.clone();
            let eb_r = erase_b.clone();
            glib::timeout_add_local(Duration::from_millis(40), move || {
                p_r.pulse();
                if let Ok(res) = rx.try_recv() {
                    p_r.set_visible(false);
                    let mut st = st_r.borrow_mut();
                    st.busy = false;
                    match res {
                        Ok((mask, new_emb)) => {
                            #[cfg(feature = "ai")]
                            if let Some(e) = new_emb {
                                st.embedding = Some(e);
                            }
                            #[cfg(not(feature = "ai"))]
                            let _ = new_emb;
                            let has_any = mask.iter().any(|&v| v > 127);
                            st.mask = Some(mask);
                            ab_r.set_sensitive(has_any);
                            eb_r.set_sensitive(has_any);
                            s_r.set_text(&tr(
                                "The original image changes only when you click Apply.",
                            ));
                        }
                        Err(err) => s_r.set_text(&err),
                    }
                    drop(st);
                    area_r.queue_draw();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        });
    }
    area.add_controller(click);

    // Clear points
    {
        let st_c = state.clone();
        let a_c = area.clone();
        let ab = apply_sel_btn.clone();
        let eb = erase_obj_btn.clone();
        clear_btn.connect_clicked(move |_| {
            let mut st = st_c.borrow_mut();
            st.points.clear();
            st.mask = None;
            ab.set_sensitive(false);
            eb.set_sensitive(false);
            drop(st);
            a_c.queue_draw();
        });
    }

    // Download MobileSAM
    {
        let prog = progress.clone();
        let status = status_lbl.clone();
        let cf = cancel_flag.clone();
        dl_btn.connect_clicked(move |b| {
            b.set_sensitive(false);
            prog.set_visible(true);
            prog.set_fraction(0.0);
            cf.store(false, Ordering::Relaxed);
            let (tx, rx) = mpsc::channel::<DownloadMsg>();
            let flag = cf.clone();
            std::thread::spawn(move || {
                #[cfg(feature = "ai")]
                let res = download_group(
                    ModelGroup::ObjectSelect,
                    |pct| {
                        let _ = tx.send(DownloadMsg::Progress(pct));
                    },
                    &flag,
                )
                .map_err(|e| e.to_string());
                #[cfg(not(feature = "ai"))]
                let res: Result<(), String> = Err("AI feature disabled".into());
                let _ = tx.send(DownloadMsg::Done(res));
            });
            let b_c = b.clone();
            let p_c = prog.clone();
            let s_c = status.clone();
            glib::timeout_add_local(Duration::from_millis(80), move || {
                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        DownloadMsg::Progress(pct) => {
                            if pct < 0 {
                                p_c.pulse();
                            } else {
                                p_c.set_fraction(pct as f64 / 100.0);
                                p_c.set_text(Some(&format!("{pct}%")));
                            }
                        }
                        DownloadMsg::Done(Ok(())) => {
                            p_c.set_visible(false);
                            b_c.set_visible(false);
                            s_c.set_text(&tr(
                                "Click on the object to select (right-click excludes areas).",
                            ));
                            return glib::ControlFlow::Break;
                        }
                        DownloadMsg::Done(Err(err)) => {
                            p_c.set_visible(false);
                            b_c.set_sensitive(true);
                            s_c.set_text(&err);
                            return glib::ControlFlow::Break;
                        }
                    }
                }
                glib::ControlFlow::Continue
            });
        });
    }

    // Apply selection button
    {
        let d = dlg.clone();
        let st_c = state.clone();
        let cb = on_select_mask.clone();
        apply_sel_btn.connect_clicked(move |_| {
            if let Some(mask) = st_c.borrow().mask.clone() {
                cb(mask);
                d.close();
            }
        });
    }

    // Erase selected object button (runs LaMa if ready else fast harmonic diffusion)
    {
        let d = dlg.clone();
        let st_c = state.clone();
        let prog = progress.clone();
        let status = status_lbl.clone();
        let cb = on_erase_result.clone();
        erase_obj_btn.connect_clicked(move |b| {
            let (src, mask) = {
                let mut st = st_c.borrow_mut();
                if st.busy {
                    return;
                }
                let Some(mask) = st.mask.clone() else {
                    return;
                };
                st.busy = true;
                (st.source.clone(), mask)
            };
            b.set_sensitive(false);
            prog.set_visible(true);
            prog.pulse();
            status.set_text(&tr(
                "Processing locally… you can cancel without changing the image.",
            ));
            let (tx, rx) = mpsc::channel::<Result<ImageBuffer, String>>();
            std::thread::spawn(move || {
                let res = {
                    #[cfg(feature = "ai")]
                    if group_ready(ModelGroup::SmartErase) {
                        lama_inpaint(&src, &mask).map_err(|e| e.to_string())
                    } else {
                        fast_diffusion_inpaint(&src, &mask).map_err(|e| e.to_string())
                    }
                    #[cfg(not(feature = "ai"))]
                    fast_diffusion_inpaint(&src, &mask).map_err(|e| e.to_string())
                };
                let _ = tx.send(res);
            });
            let d_c = d.clone();
            let cb_c = cb.clone();
            let p_c = prog.clone();
            let s_c = status.clone();
            let st_r = st_c.clone();
            let b_c = b.clone();
            glib::timeout_add_local(Duration::from_millis(60), move || {
                p_c.pulse();
                if let Ok(res) = rx.try_recv() {
                    p_c.set_visible(false);
                    st_r.borrow_mut().busy = false;
                    match res {
                        Ok(img) => {
                            cb_c(img);
                            d_c.close();
                        }
                        Err(err) => {
                            b_c.set_sensitive(true);
                            s_c.set_text(&err);
                        }
                    }
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        });
    }

    // Cancel
    {
        let d = dlg.clone();
        let cf = cancel_flag.clone();
        cancel_btn.connect_clicked(move |_| {
            cf.store(true, Ordering::Relaxed);
            d.close();
        });
    }

    dlg.set_child(Some(&root));
    dlg.present();
}

// --- Shared Cairo preview helpers ---

fn fit_rect(iw: u32, ih: u32, aw: i32, ah: i32) -> (f64, f64, f64) {
    let pad = 12.0;
    let vw = (aw as f64 - pad * 2.0).max(16.0);
    let vh = (ah as f64 - pad * 2.0).max(16.0);
    let scale = (vw / iw.max(1) as f64).min(vh / ih.max(1) as f64).min(8.0);
    let dw = iw as f64 * scale;
    let dh = ih as f64 * scale;
    let ox = ((aw as f64 - dw) * 0.5).floor();
    let oy = ((ah as f64 - dh) * 0.5).floor();
    (ox, oy, scale)
}

fn draw_image_buffer(cr: &cairo::Context, img: &ImageBuffer, ox: f64, oy: f64, scale: f64) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let dw = w as f64 * scale;
    let dh = h as f64 * scale;

    // Subtle transparency checkerboard behind images with alpha < 255
    if img.has_transparency() {
        cr.save().ok();
        cr.rectangle(ox, oy, dw, dh);
        cr.clip();
        let tile = 8.0;
        let cols = (dw / tile).ceil() as i32;
        let rows = (dh / tile).ceil() as i32;
        for row in 0..rows {
            for col in 0..cols {
                if (row + col) % 2 == 0 {
                    cr.set_source_rgb(0.92, 0.92, 0.92);
                } else {
                    cr.set_source_rgb(0.78, 0.78, 0.78);
                }
                cr.rectangle(ox + col as f64 * tile, oy + row as f64 * tile, tile, tile);
                let _ = cr.fill();
            }
        }
        cr.restore().ok();
    }

    let stride = Format::ARgb32.stride_for_width(w as u32).unwrap_or(w * 4);
    let mut argb = vec![0u8; (stride * h) as usize];
    for y in 0..h as usize {
        let row = y * stride as usize;
        for x in 0..w as usize {
            let s = (y * w as usize + x) * 4;
            let a = img.data()[s + 3] as u32;
            let r = (img.data()[s] as u32 * a + 127) / 255;
            let g = (img.data()[s + 1] as u32 * a + 127) / 255;
            let b = (img.data()[s + 2] as u32 * a + 127) / 255;
            let px = (a << 24) | (r << 16) | (g << 8) | b;
            argb[row + x * 4..row + x * 4 + 4].copy_from_slice(&px.to_ne_bytes());
        }
    }
    if let Ok(surf) = ImageSurface::create_for_data(argb, Format::ARgb32, w, h, stride) {
        cr.save().ok();
        cr.translate(ox, oy);
        cr.scale(scale, scale);
        let _ = cr.set_source_surface(&surf, 0.0, 0.0);
        let _ = cr.paint();
        cr.restore().ok();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_mask_overlay(
    cr: &cairo::Context,
    mask: &[u8],
    w: u32,
    h: u32,
    ox: f64,
    oy: f64,
    scale: f64,
    rgba: (u8, u8, u8, u8),
) {
    let wi = w as i32;
    let hi = h as i32;
    let stride = Format::ARgb32.stride_for_width(w).unwrap_or(wi * 4);
    let mut argb = vec![0u8; (stride * hi) as usize];
    let a = rgba.3 as u32;
    let r = (rgba.0 as u32 * a + 127) / 255;
    let g = (rgba.1 as u32 * a + 127) / 255;
    let b = (rgba.2 as u32 * a + 127) / 255;
    let fill_px = ((a << 24) | (r << 16) | (g << 8) | b).to_ne_bytes();

    for y in 0..hi as usize {
        let row = y * stride as usize;
        for x in 0..wi as usize {
            if mask.get(y * wi as usize + x).copied().unwrap_or(0) > 127 {
                argb[row + x * 4..row + x * 4 + 4].copy_from_slice(&fill_px);
            }
        }
    }
    if let Ok(surf) = ImageSurface::create_for_data(argb, Format::ARgb32, wi, hi, stride) {
        cr.save().ok();
        cr.translate(ox, oy);
        cr.scale(scale, scale);
        let _ = cr.set_source_surface(&surf, 0.0, 0.0);
        let _ = cr.paint();
        cr.restore().ok();
    }
}
