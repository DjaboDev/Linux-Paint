use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use cairo::ImageSurface;
use gtk::prelude::*;
use paint_core::i18n::tr;
use paint_core::ImageBuffer;
use paint_cutout::{
    border_alpha, compose, grabcut_alpha, magic_region, paint_mask_line, ComposeOptions,
};

use crate::canvas_widget::{make_checker_pattern, rgba_to_cairo_surface};
use crate::theme::is_dark_theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CutoutMode {
    Magic,
    Keep,
    Erase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewBg {
    Checker,
    White,
    Dark,
}

enum JobMessage {
    Progress(i32),
    Done(JobOutcome),
    Error(String),
}

enum JobOutcome {
    ModelDownloaded,
    Alpha(Vec<u8>),
    MagicMask(Vec<u8>),
}

struct CutoutState {
    rgba: ImageBuffer,
    alpha: Vec<u8>,
    keep: Vec<u8>,
    erase: Vec<u8>,
    history: Vec<(Vec<u8>, Vec<u8>, Vec<u8>)>,
    history_bytes: usize,
    output: ImageBuffer,
    output_surface: Option<ImageSurface>,
    original_surface: Option<ImageSurface>,
    marks_surface: Option<ImageSurface>,
    mode: CutoutMode,
    bg: PreviewBg,
    show_original: bool,
    show_marks: bool,
    feather: usize,
    shift: i32,
    halo: bool,
    tolerance: u8,
    contiguous: bool,
    brush_px: u32,
    /// `None` means true 100% (1:1); `Some(factor)` means `fit * factor`.
    preview_zoom: Option<f64>,
    pan: (f64, f64),
    pan_anchor: Option<(f64, f64)>,
    last_stroke_pt: Option<(i32, i32)>,
    cursor_pos: Option<(f64, f64)>,
    bounds: (f64, f64, f64, f64),
    scale: f64,
    busy: bool,
    closing: bool,
    cancel_flag: Option<Arc<AtomicBool>>,
}

impl CutoutState {
    fn new(rgba: ImageBuffer) -> Self {
        let n = (rgba.width() * rgba.height()) as usize;
        let alpha = vec![255u8; n];
        let keep = vec![0u8; n];
        let erase = vec![0u8; n];
        let original_surface = rgba_to_cairo_surface(&rgba).ok();
        let output = rgba.clone();
        let output_surface = original_surface.clone();
        Self {
            rgba,
            alpha,
            keep,
            erase,
            history: Vec::new(),
            history_bytes: 0,
            output,
            output_surface,
            original_surface,
            marks_surface: None,
            mode: CutoutMode::Magic,
            bg: PreviewBg::Checker,
            show_original: false,
            show_marks: true,
            feather: 0,
            shift: 0,
            halo: true,
            tolerance: 24,
            contiguous: true,
            brush_px: 30,
            preview_zoom: Some(1.0),
            pan: (0.0, 0.0),
            pan_anchor: None,
            last_stroke_pt: None,
            cursor_pos: None,
            bounds: (0.0, 0.0, 1.0, 1.0),
            scale: 1.0,
            busy: false,
            closing: false,
            cancel_flag: None,
        }
    }

    fn snapshot(&mut self) {
        let entry = (self.alpha.clone(), self.keep.clone(), self.erase.clone());
        let bytes = entry.0.len() * 3;
        self.history.push(entry);
        self.history_bytes += bytes;
        while self.history.len() > 1
            && (self.history.len() > 12 || self.history_bytes > 128 * 1024 * 1024)
        {
            let old = self.history.remove(0);
            self.history_bytes = self.history_bytes.saturating_sub(old.0.len() * 3);
        }
    }

    /// Recomputes preview output. When `fast_drag` is true, skips expensive halo decontamination
    /// during mouse movement and runs full halo cleanup on mouse release — keeping strokes 60 FPS!
    fn refresh(&mut self, fast_drag: bool) {
        let opts = ComposeOptions {
            feather: self.feather,
            shift: self.shift,
            decontaminate: self.halo && !fast_drag,
        };
        self.output = compose(
            &self.rgba,
            &self.alpha,
            Some(&self.keep),
            Some(&self.erase),
            opts,
        );
        self.output_surface = rgba_to_cairo_surface(&self.output).ok();
        self.rebuild_marks_surface();
    }

    fn rebuild_marks_surface(&mut self) {
        let w = self.rgba.width();
        let h = self.rgba.height();
        let n = (w * h) as usize;
        let mut data = vec![0u8; n * 4];
        for i in 0..n {
            if self.keep[i] > 0 {
                let off = i * 4;
                data[off] = 70;
                data[off + 1] = 220;
                data[off + 2] = 130;
                data[off + 3] = 100;
            } else if self.erase[i] > 0 {
                let off = i * 4;
                data[off] = 240;
                data[off + 1] = 80;
                data[off + 2] = 100;
                data[off + 3] = 100;
            }
        }
        if let Ok(buf) = ImageBuffer::from_rgba(w, h, data) {
            self.marks_surface = rgba_to_cairo_surface(&buf).ok();
        }
    }

    fn image_point(&self, wx: f64, wy: f64) -> Option<(i32, i32)> {
        let (bx, by, bw, bh) = self.bounds;
        if wx < bx || wy < by || wx >= bx + bw || wy >= by + bh || self.scale <= 0.0 {
            return None;
        }
        let ix = ((wx - bx) / self.scale).floor() as i32;
        let iy = ((wy - by) / self.scale).floor() as i32;
        Some((
            ix.clamp(0, self.rgba.width() as i32 - 1),
            iy.clamp(0, self.rgba.height() as i32 - 1),
        ))
    }
}

/// Opens the non-destructive local background removal dialog.
pub fn open_cutout_dialog<F>(parent: &gtk::ApplicationWindow, source: ImageBuffer, on_apply: F)
where
    F: Fn(ImageBuffer) + 'static,
{
    let dialog = gtk::Window::builder()
        .title(tr("Remove background"))
        .transient_for(parent)
        .modal(true)
        .default_width(1080)
        .default_height(780)
        .build();

    let header = gtk::HeaderBar::new();
    let cancel_btn = gtk::Button::with_label(&tr("Cancel"));
    let apply_btn = gtk::Button::with_label(&tr("Apply cutout"));
    apply_btn.add_css_class("suggested-action");
    header.pack_start(&cancel_btn);
    header.pack_end(&apply_btn);
    dialog.set_titlebar(Some(&header));

    let state = Rc::new(RefCell::new(CutoutState::new(source)));
    state.borrow_mut().refresh(false);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_margin_top(10);
    root.set_margin_bottom(10);
    root.set_margin_start(12);
    root.set_margin_end(12);

    let notice = gtk::Label::new(Some(&tr(
        "1. Detect the background or click it with magic selection.  2. Correct with Keep / Remove.  3. Review and apply.",
    )));
    notice.set_xalign(0.0);
    notice.set_wrap(true);
    root.append(&notice);

    // Row 1: Detection & history actions
    let actions_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let detect_border_btn = gtk::Button::with_label(&tr("Detect from edges"));
    #[cfg(feature = "ai")]
    let ai_label = if paint_cutout::ai::model_exists() {
        tr("Detect with AI")
    } else {
        tr("Download AI model")
    };
    #[cfg(not(feature = "ai"))]
    let ai_label = tr("Detect with AI");
    let ai_btn = gtk::Button::with_label(&ai_label);
    #[cfg(not(feature = "ai"))]
    ai_btn.set_sensitive(false);
    let refine_btn = gtk::Button::with_label(&tr("Refine with markings"));
    let undo_btn = gtk::Button::with_label(&tr("Undo adjustment"));
    undo_btn.set_sensitive(false);
    let reset_btn = gtk::Button::with_label(&tr("Reset"));
    let spacer1 = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer1.set_hexpand(true);
    let original_chk = gtk::CheckButton::with_label(&tr("Show original"));

    for w in [
        detect_border_btn.upcast_ref::<gtk::Widget>(),
        ai_btn.upcast_ref(),
        refine_btn.upcast_ref(),
        undo_btn.upcast_ref(),
        reset_btn.upcast_ref(),
        spacer1.upcast_ref(),
        original_chk.upcast_ref(),
    ] {
        actions_row.append(w);
    }
    root.append(&actions_row);

    // Row 2: Tools & brush/tolerance controls
    let tools_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let magic_btn = gtk::ToggleButton::with_label(&tr("Magic selection"));
    let keep_btn = gtk::ToggleButton::with_label(&tr("Keep"));
    let erase_btn = gtk::ToggleButton::with_label(&tr("Remove"));
    keep_btn.set_group(Some(&magic_btn));
    erase_btn.set_group(Some(&magic_btn));
    magic_btn.set_active(true);

    let tol_lbl = gtk::Label::new(Some(&tr("Tolerance")));
    let tol_spin = gtk::SpinButton::with_range(0.0, 120.0, 1.0);
    tol_spin.set_value(24.0);
    let contig_chk = gtk::CheckButton::with_label(&tr("Connected region"));
    contig_chk.set_active(true);

    let brush_lbl = gtk::Label::new(Some(&tr("Brush (px)")));
    let brush_spin = gtk::SpinButton::with_range(1.0, 500.0, 1.0);
    brush_spin.set_value(30.0);

    let spacer2 = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer2.set_hexpand(true);
    let marks_chk = gtk::CheckButton::with_label(&tr("Show markings"));
    marks_chk.set_active(true);

    for w in [
        magic_btn.upcast_ref::<gtk::Widget>(),
        keep_btn.upcast_ref(),
        erase_btn.upcast_ref(),
        tol_lbl.upcast_ref(),
        tol_spin.upcast_ref(),
        contig_chk.upcast_ref(),
        brush_lbl.upcast_ref(),
        brush_spin.upcast_ref(),
        spacer2.upcast_ref(),
        marks_chk.upcast_ref(),
    ] {
        tools_row.append(w);
    }
    root.append(&tools_row);

    // Preview canvas
    let view = gtk::DrawingArea::new();
    view.set_hexpand(true);
    view.set_vexpand(true);
    view.set_content_width(480);
    view.set_content_height(340);
    view.set_cursor_from_name(Some("crosshair"));
    root.append(&view);

    // Row 3: Background preview, zoom, edge adjustments
    let bottom_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let bg_checker = gtk::Button::with_label(&tr("Transparency"));
    let bg_white = gtk::Button::with_label(&tr("White"));
    let bg_dark = gtk::Button::with_label(&tr("Dark"));
    let zoom_btn = gtk::Button::with_label(&tr("Zoom 100% / Fit"));
    let halo_chk = gtk::CheckButton::with_label(&tr("Reduce halo"));
    halo_chk.set_active(true);

    let spacer3 = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer3.set_hexpand(true);

    let feather_lbl = gtk::Label::new(Some(&tr("Feather edge")));
    let feather_spin = gtk::SpinButton::with_range(0.0, 20.0, 1.0);
    let shift_lbl = gtk::Label::new(Some(&tr("Expand / contract")));
    let shift_spin = gtk::SpinButton::with_range(-20.0, 20.0, 1.0);

    for w in [
        bg_checker.upcast_ref::<gtk::Widget>(),
        bg_white.upcast_ref(),
        bg_dark.upcast_ref(),
        zoom_btn.upcast_ref(),
        halo_chk.upcast_ref(),
        spacer3.upcast_ref(),
        feather_lbl.upcast_ref(),
        feather_spin.upcast_ref(),
        shift_lbl.upcast_ref(),
        shift_spin.upcast_ref(),
    ] {
        bottom_row.append(w);
    }
    root.append(&bottom_row);

    let status_lbl = gtk::Label::new(Some(&tr(
        "The original image changes only when you click Apply.",
    )));
    status_lbl.set_xalign(0.0);
    status_lbl.set_wrap(true);
    root.append(&status_lbl);

    let progress_bar = gtk::ProgressBar::new();
    progress_bar.set_visible(false);
    root.append(&progress_bar);

    dialog.set_child(Some(&root));

    // Shared helper to toggle busy state across interactive controls
    let set_busy = {
        let state = state.clone();
        let detect_border_btn = detect_border_btn.clone();
        let ai_btn = ai_btn.clone();
        let refine_btn = refine_btn.clone();
        let reset_btn = reset_btn.clone();
        let undo_btn = undo_btn.clone();
        let feather_spin = feather_spin.clone();
        let shift_spin = shift_spin.clone();
        let halo_chk = halo_chk.clone();
        let original_chk = original_chk.clone();
        let apply_btn = apply_btn.clone();
        let progress_bar = progress_bar.clone();
        Rc::new(move |busy: bool| {
            state.borrow_mut().busy = busy;
            detect_border_btn.set_sensitive(!busy);
            #[cfg(feature = "ai")]
            ai_btn.set_sensitive(!busy);
            refine_btn.set_sensitive(!busy);
            reset_btn.set_sensitive(!busy);
            undo_btn.set_sensitive(!busy && !state.borrow().history.is_empty());
            feather_spin.set_sensitive(!busy);
            shift_spin.set_sensitive(!busy);
            halo_chk.set_sensitive(!busy);
            original_chk.set_sensitive(!busy);
            apply_btn.set_sensitive(!busy);
            progress_bar.set_visible(busy);
            if busy {
                progress_bar.set_fraction(0.0);
            }
        })
    };

    // Helper to launch background job safely via std::thread + async_channel
    let start_job = {
        let state = state.clone();
        let set_busy = set_busy.clone();
        let status_lbl = status_lbl.clone();
        let progress_bar = progress_bar.clone();
        let ai_btn = ai_btn.clone();
        let original_chk = original_chk.clone();
        let view = view.clone();
        let dialog = dialog.clone();
        Rc::new(
            move |is_download: bool,
                  work: Box<
                dyn FnOnce(Box<dyn Fn(i32) + Send>, Arc<AtomicBool>) -> Result<JobOutcome, String>
                    + Send,
            >| {
                if state.borrow().busy {
                    return;
                }
                original_chk.set_active(false);
                let cancel = Arc::new(AtomicBool::new(false));
                state.borrow_mut().cancel_flag = Some(cancel.clone());
                set_busy(true);
                if !is_download {
                    status_lbl.set_text(&tr(
                        "Processing locally… you can cancel without changing the image.",
                    ));
                }

                let (tx, rx) = async_channel::unbounded::<JobMessage>();
                let tx_prog = tx.clone();
                std::thread::spawn(move || {
                    let progress_cb: Box<dyn Fn(i32) + Send> = Box::new(move |pct| {
                        let _ = tx_prog.send_blocking(JobMessage::Progress(pct));
                    });
                    match work(progress_cb, cancel) {
                        Ok(outcome) => {
                            let _ = tx.send_blocking(JobMessage::Done(outcome));
                        }
                        Err(msg) => {
                            let _ = tx.send_blocking(JobMessage::Error(msg));
                        }
                    }
                });

                let state = state.clone();
                let set_busy = set_busy.clone();
                let status_lbl = status_lbl.clone();
                let progress_bar = progress_bar.clone();
                let ai_btn = ai_btn.clone();
                let view = view.clone();
                let dialog = dialog.clone();
                glib::spawn_future_local(async move {
                    while let Ok(msg) = rx.recv().await {
                        match msg {
                            JobMessage::Progress(pct) => {
                                if pct >= 0 {
                                    progress_bar.set_fraction((pct as f64 / 100.0).clamp(0.0, 1.0));
                                } else {
                                    progress_bar.pulse();
                                }
                            }
                            JobMessage::Done(outcome) => {
                                let should_close = {
                                    let mut st = state.borrow_mut();
                                    st.cancel_flag = None;
                                    if st.closing {
                                        true
                                    } else {
                                        match outcome {
                                            JobOutcome::ModelDownloaded => {
                                                ai_btn.set_label(&tr("Detect with AI"));
                                                status_lbl.set_text(&tr(
                                                    "Model ready. Click Detect with AI to create a preview.",
                                                ));
                                            }
                                            JobOutcome::Alpha(alpha) => {
                                                st.snapshot();
                                                st.alpha = alpha;
                                                st.refresh(false);
                                                status_lbl.set_text(&tr(
                                                    "Preview ready. Check white and dark backgrounds; mark Keep / Remove, then use Refine.",
                                                ));
                                            }
                                            JobOutcome::MagicMask(region) => {
                                                st.snapshot();
                                                for (a, &m) in st.alpha.iter_mut().zip(region.iter())
                                                {
                                                    if m > 0 {
                                                        *a = 0;
                                                    }
                                                }
                                                st.refresh(false);
                                                status_lbl.set_text(&tr(
                                                    "Preview ready. Check white and dark backgrounds; mark Keep / Remove, then use Refine.",
                                                ));
                                            }
                                        }
                                        false
                                    }
                                };
                                set_busy(false);
                                view.queue_draw();
                                if should_close {
                                    dialog.close();
                                }
                                break;
                            }
                            JobMessage::Error(err) => {
                                let should_close = {
                                    let mut st = state.borrow_mut();
                                    st.cancel_flag = None;
                                    if !st.closing {
                                        status_lbl.set_text(&format!(
                                            "{}{}",
                                            tr("Could not finish: "),
                                            err
                                        ));
                                    }
                                    st.closing
                                };
                                set_busy(false);
                                if should_close {
                                    dialog.close();
                                }
                                break;
                            }
                        }
                    }
                });
            },
        )
    };

    // Draw preview view
    {
        let state = state.clone();
        view.set_draw_func(move |area, cr, w, h| {
            let mut st = state.borrow_mut();
            let dark = is_dark_theme(area);
            if dark {
                cr.set_source_rgb(0.10, 0.10, 0.10);
            } else {
                cr.set_source_rgb(0.85, 0.85, 0.85);
            }
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            let _ = cr.fill();

            let iw = st.rgba.width() as f64;
            let ih = st.rgba.height() as f64;
            let fit = ((w as f64 - 24.0) / iw).min((h as f64 - 24.0) / ih).max(0.05);
            let scale = match st.preview_zoom {
                None => 1.0,
                Some(z) => fit * z,
            };
            st.scale = scale;
            let dw = iw * scale;
            let dh = ih * scale;
            let bx = (w as f64 - dw) * 0.5 + st.pan.0;
            let by = (h as f64 - dh) * 0.5 + st.pan.1;
            st.bounds = (bx, by, dw, dh);

            cr.save().ok();
            cr.rectangle(bx, by, dw, dh);
            cr.clip();

            match st.bg {
                PreviewBg::Checker => {
                    if let Ok(pat) = make_checker_pattern() {
                        let _ = cr.set_source(&pat);
                        let _ = cr.paint();
                    }
                }
                PreviewBg::White => {
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    let _ = cr.paint();
                }
                PreviewBg::Dark => {
                    cr.set_source_rgb(0.09, 0.09, 0.09);
                    let _ = cr.paint();
                }
            }

            cr.translate(bx, by);
            cr.scale(scale, scale);

            let surf = if st.show_original {
                st.original_surface.as_ref()
            } else {
                st.output_surface.as_ref()
            };
            if let Some(s) = surf {
                let _ = cr.set_source_surface(s, 0.0, 0.0);
                let _ = cr.paint();
            }
            if st.show_marks
                && !st.show_original
                && let Some(ms) = st.marks_surface.as_ref()
            {
                let _ = cr.set_source_surface(ms, 0.0, 0.0);
                let _ = cr.paint();
            }
            cr.restore().ok();

            if !st.show_original
                && st.mode != CutoutMode::Magic
                && let Some((cx, cy)) = st.cursor_pos
            {
                let r = (st.brush_px as f64 * scale * 0.5).max(2.0);
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_line_width(2.0);
                cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
                cr.set_source_rgb(0.07, 0.07, 0.07);
                cr.set_line_width(1.0);
                cr.arc(cx, cy, r + 2.0, 0.0, std::f64::consts::TAU);
                let _ = cr.stroke();
            }
        });
    }

    // Mouse interaction on preview canvas (left = magic/keep/erase, middle = pan, wheel = zoom)
    {
        let drag = gtk::GestureDrag::new();
        drag.set_button(0);
        let drag_start = Rc::new(std::cell::Cell::new((0.0f64, 0.0f64)));

        let st_p = state.clone();
        let sj_p = start_job.clone();
        let view_p = view.clone();
        let undo_p = undo_btn.clone();
        let start_b = drag_start.clone();
        drag.connect_drag_begin(move |g, x, y| {
            let btn = g.current_button();
            if btn != 1 && btn != 2 {
                return;
            }
            g.set_state(gtk::EventSequenceState::Claimed);
            start_b.set((x, y));
            if btn == 2 {
                st_p.borrow_mut().pan_anchor = Some((x, y));
                return;
            }
            let (busy, show_orig, mode, pt, rgba, tol, contig) = {
                let st = st_p.borrow();
                (
                    st.busy,
                    st.show_original,
                    st.mode,
                    st.image_point(x, y),
                    st.rgba.clone(),
                    st.tolerance,
                    st.contiguous,
                )
            };
            if busy || show_orig {
                return;
            }
            let Some(point) = pt else {
                return;
            };
            if mode == CutoutMode::Magic {
                sj_p(
                    false,
                    Box::new(move |_, _| {
                        magic_region(&rgba, point, tol, contig)
                            .map(JobOutcome::MagicMask)
                            .map_err(|e| e.to_string())
                    }),
                );
            } else {
                let mut st = st_p.borrow_mut();
                st.snapshot();
                let w = st.rgba.width() as usize;
                let h = st.rgba.height() as usize;
                let brush = st.brush_px;
                let keep_mode = mode == CutoutMode::Keep;
                let CutoutState {
                    ref mut keep,
                    ref mut erase,
                    ..
                } = *st;
                if keep_mode {
                    paint_mask_line(keep, erase, w, h, point, point, brush);
                } else {
                    paint_mask_line(erase, keep, w, h, point, point, brush);
                }
                st.last_stroke_pt = Some(point);
                st.refresh(true);
                undo_p.set_sensitive(!st.history.is_empty());
                drop(st);
                view_p.queue_draw();
            }
        });

        let st_u = state.clone();
        let view_u = view.clone();
        let start_u = drag_start.clone();
        drag.connect_drag_update(move |_, ox, oy| {
            let (sx, sy) = start_u.get();
            let x = sx + ox;
            let y = sy + oy;
            let mut st = st_u.borrow_mut();
            if let Some((ax, ay)) = st.pan_anchor {
                st.pan.0 += x - ax;
                st.pan.1 += y - ay;
                st.pan_anchor = Some((x, y));
                drop(st);
                view_u.queue_draw();
                return;
            }
            st.cursor_pos = Some((x, y));
            if let Some(prev) = st.last_stroke_pt
                && let Some(point) = st.image_point(x, y)
            {
                let w = st.rgba.width() as usize;
                let h = st.rgba.height() as usize;
                let brush = st.brush_px;
                let keep_mode = st.mode == CutoutMode::Keep;
                let CutoutState {
                    ref mut keep,
                    ref mut erase,
                    ..
                } = *st;
                if keep_mode {
                    paint_mask_line(keep, erase, w, h, prev, point, brush);
                } else {
                    paint_mask_line(erase, keep, w, h, prev, point, brush);
                }
                st.last_stroke_pt = Some(point);
                st.refresh(true);
            }
            drop(st);
            view_u.queue_draw();
        });

        let st_r = state.clone();
        let view_r = view.clone();
        drag.connect_drag_end(move |g, _, _| {
            let btn = g.current_button();
            if btn == 2 {
                st_r.borrow_mut().pan_anchor = None;
                return;
            }
            let mut st = st_r.borrow_mut();
            if st.last_stroke_pt.take().is_some() {
                // Full high-quality refresh (including halo removal) when stroke ends
                st.refresh(false);
                drop(st);
                view_r.queue_draw();
            }
        });
        view.add_controller(drag);

        let motion = gtk::EventControllerMotion::new();
        let st_m = state.clone();
        let view_m = view.clone();
        motion.connect_motion(move |_, x, y| {
            let mut st = st_m.borrow_mut();
            if st.pan_anchor.is_some() || st.last_stroke_pt.is_some() {
                return;
            }
            st.cursor_pos = Some((x, y));
            drop(st);
            view_m.queue_draw();
        });
        let st_l = state.clone();
        let view_l = view.clone();
        motion.connect_leave(move |_| {
            st_l.borrow_mut().cursor_pos = None;
            view_l.queue_draw();
        });
        view.add_controller(motion);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let st_s = state.clone();
        let view_s = view.clone();
        scroll.connect_scroll(move |_, _, dy| {
            let mut st = st_s.borrow_mut();
            let iw = st.rgba.width() as f64;
            let ih = st.rgba.height() as f64;
            let fit = ((view_s.width() as f64 - 24.0) / iw)
                .min((view_s.height() as f64 - 24.0) / ih)
                .max(0.05);
            let z = st.preview_zoom.unwrap_or(1.0 / fit);
            let next = if dy < 0.0 { z * 1.2 } else { z / 1.2 };
            st.preview_zoom = Some(next.clamp(0.25, 20.0));
            drop(st);
            view_s.queue_draw();
            glib::Propagation::Stop
        });
        view.add_controller(scroll);
    }

    // Wire buttons & controls
    {
        let st = state.clone();
        let sj = start_job.clone();
        detect_border_btn.connect_clicked(move |_| {
            let (rgba, tol) = {
                let s = st.borrow();
                (s.rgba.clone(), s.tolerance)
            };
            sj(
                false,
                Box::new(move |_, _| Ok(JobOutcome::Alpha(border_alpha(&rgba, tol)))),
            );
        });
    }

    #[cfg(feature = "ai")]
    {
        let st = state.clone();
        let sj = start_job.clone();
        let status = status_lbl.clone();
        ai_btn.connect_clicked(move |_| {
            if !paint_cutout::ai::model_exists() {
                status.set_text(&tr(
                    "Downloading local model (~220 MB). After download, images are processed on this computer.",
                ));
                sj(
                    true,
                    Box::new(move |progress, cancel| {
                        paint_cutout::ai::download_model(progress, &cancel)
                            .map(|_| JobOutcome::ModelDownloaded)
                            .map_err(|e| e.to_string())
                    }),
                );
            } else {
                let rgba = st.borrow().rgba.clone();
                sj(
                    false,
                    Box::new(move |_, _| {
                        paint_cutout::ai::ai_alpha(&rgba)
                            .map(JobOutcome::Alpha)
                            .map_err(|e| e.to_string())
                    }),
                );
            }
        });
    }

    {
        let st = state.clone();
        let sj = start_job.clone();
        refine_btn.connect_clicked(move |_| {
            let (rgba, alpha, keep, erase) = {
                let s = st.borrow();
                (s.rgba.clone(), s.alpha.clone(), s.keep.clone(), s.erase.clone())
            };
            sj(
                false,
                Box::new(move |_, _| {
                    grabcut_alpha(&rgba, Some(&alpha), Some(&keep), Some(&erase))
                        .map(JobOutcome::Alpha)
                        .map_err(|e| e.to_string())
                }),
            );
        });
    }

    {
        let st = state.clone();
        let view = view.clone();
        let undo_b = undo_btn.clone();
        undo_btn.connect_clicked(move |_| {
            let mut s = st.borrow_mut();
            if let Some((a, k, e)) = s.history.pop() {
                s.history_bytes = s.history_bytes.saturating_sub(a.len() * 3);
                s.alpha = a;
                s.keep = k;
                s.erase = e;
                s.refresh(false);
                undo_b.set_sensitive(!s.history.is_empty());
                drop(s);
                view.queue_draw();
            }
        });
    }

    {
        let st = state.clone();
        let view = view.clone();
        let undo_b = undo_btn.clone();
        reset_btn.connect_clicked(move |_| {
            let mut s = st.borrow_mut();
            s.snapshot();
            s.alpha.fill(255);
            s.keep.fill(0);
            s.erase.fill(0);
            s.refresh(false);
            undo_b.set_sensitive(!s.history.is_empty());
            drop(s);
            view.queue_draw();
        });
    }

    for (btn, mode) in [
        (&magic_btn, CutoutMode::Magic),
        (&keep_btn, CutoutMode::Keep),
        (&erase_btn, CutoutMode::Erase),
    ] {
        let st = state.clone();
        let orig = original_chk.clone();
        let view = view.clone();
        btn.connect_toggled(move |b| {
            if b.is_active() {
                orig.set_active(false);
                let mut s = st.borrow_mut();
                s.mode = mode;
                s.last_stroke_pt = None;
                drop(s);
                view.queue_draw();
            }
        });
    }

    {
        let st = state.clone();
        let view = view.clone();
        original_chk.connect_toggled(move |c| {
            let mut s = st.borrow_mut();
            s.show_original = c.is_active();
            s.last_stroke_pt = None;
            drop(s);
            view.set_cursor_from_name(Some(if c.is_active() { "default" } else { "crosshair" }));
            view.queue_draw();
        });
    }

    {
        let st = state.clone();
        let view = view.clone();
        marks_chk.connect_toggled(move |c| {
            st.borrow_mut().show_marks = c.is_active();
            view.queue_draw();
        });
    }

    {
        let st = state.clone();
        tol_spin.connect_value_changed(move |sp| {
            st.borrow_mut().tolerance = sp.value() as u8;
        });
    }
    {
        let st = state.clone();
        contig_chk.connect_toggled(move |c| {
            st.borrow_mut().contiguous = c.is_active();
        });
    }
    {
        let st = state.clone();
        let view = view.clone();
        brush_spin.connect_value_changed(move |sp| {
            st.borrow_mut().brush_px = sp.value() as u32;
            view.queue_draw();
        });
    }

    for (btn, bg) in [
        (&bg_checker, PreviewBg::Checker),
        (&bg_white, PreviewBg::White),
        (&bg_dark, PreviewBg::Dark),
    ] {
        let st = state.clone();
        let view = view.clone();
        btn.connect_clicked(move |_| {
            st.borrow_mut().bg = bg;
            view.queue_draw();
        });
    }

    {
        let st = state.clone();
        let view = view.clone();
        zoom_btn.connect_clicked(move |_| {
            let mut s = st.borrow_mut();
            s.preview_zoom = if s.preview_zoom.is_none() {
                Some(1.0)
            } else {
                None
            };
            s.pan = (0.0, 0.0);
            drop(s);
            view.queue_draw();
        });
    }

    {
        let st = state.clone();
        let view = view.clone();
        feather_spin.connect_value_changed(move |sp| {
            let mut s = st.borrow_mut();
            s.feather = sp.value() as usize;
            s.refresh(false);
            drop(s);
            view.queue_draw();
        });
    }
    {
        let st = state.clone();
        let view = view.clone();
        shift_spin.connect_value_changed(move |sp| {
            let mut s = st.borrow_mut();
            s.shift = sp.value() as i32;
            s.refresh(false);
            drop(s);
            view.queue_draw();
        });
    }
    {
        let st = state.clone();
        let view = view.clone();
        halo_chk.connect_toggled(move |c| {
            let mut s = st.borrow_mut();
            s.halo = c.is_active();
            s.refresh(false);
            drop(s);
            view.queue_draw();
        });
    }

    // Apply & safe cancel
    {
        let st = state.clone();
        let dlg = dialog.clone();
        apply_btn.connect_clicked(move |_| {
            let output = {
                let mut s = st.borrow_mut();
                if s.busy {
                    return;
                }
                s.refresh(false);
                s.output.clone()
            };
            on_apply(output);
            dlg.close();
        });
    }

    {
        let st = state.clone();
        let dlg = dialog.clone();
        let status = status_lbl.clone();
        cancel_btn.connect_clicked(move |_| {
            let mut s = st.borrow_mut();
            if s.busy {
                s.closing = true;
                if let Some(flag) = &s.cancel_flag {
                    flag.store(true, Ordering::Relaxed);
                }
                status.set_text(&tr("Cancelling… waiting for the local task to finish."));
                return;
            }
            drop(s);
            dlg.close();
        });
    }

    {
        let st = state.clone();
        let status = status_lbl.clone();
        dialog.connect_close_request(move |_| {
            let mut s = st.borrow_mut();
            if s.busy {
                s.closing = true;
                if let Some(flag) = &s.cancel_flag {
                    flag.store(true, Ordering::Relaxed);
                }
                status.set_text(&tr("Cancelling… waiting for the local task to finish."));
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }

    dialog.present();
}
