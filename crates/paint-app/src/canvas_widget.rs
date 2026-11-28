use std::cell::{Cell, RefCell};
use std::rc::Rc;

use cairo::{Context, Format, ImageSurface, SurfacePattern};
use gtk::gdk;
use gtk::prelude::*;
use paint_core::{BrushStyle, Document, EraserShape, ImageBuffer, Rect, Rgba, SelectionMode, Tool, MAX_PIXELS};

use crate::icons::tool_cursor_texture;
use crate::theme::is_dark_theme;

const MARGIN: f64 = 8.0;
const HANDLE_SIZE: f64 = 7.0;

#[derive(Debug, Clone)]
pub struct TextStyle {
    pub family: String,
    pub size_pt: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub opaque_bg: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            family: "Sans".to_string(),
            size_pt: 18,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            opaque_bg: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActiveText {
    pub origin: (i32, i32),
    pub size: (i32, i32),
    pub color: Rgba,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    Stroke { right: bool },
    Shape { right: bool },
    SelectRect,
    SelectLasso,
    MoveSelection { orig_x: i32, orig_y: i32 },
    ResizeCanvas { horiz: bool, vert: bool, orig_w: u32, orig_h: u32 },
    TextRect,
}

pub struct CanvasState {
    pub doc: Document,
    pub zoom: f64,
    pub show_grid: bool,
    pub pointer_doc: Option<(i32, i32)>,
    pub text_style: TextStyle,
    pub active_text: Option<ActiveText>,
    drag: DragMode,
    start_doc: (i32, i32),
    last_doc: (i32, i32),
    end_doc: (i32, i32),
    lasso_pts: Vec<(f32, f32)>,
    resize_preview: Option<(u32, u32)>,
    cached_surface: Option<ImageSurface>,
    surface_dirty: bool,
}

impl CanvasState {
    pub fn new() -> Self {
        Self {
            doc: Document::default(),
            zoom: 1.0,
            show_grid: false,
            pointer_doc: None,
            text_style: TextStyle::default(),
            active_text: None,
            drag: DragMode::None,
            start_doc: (0, 0),
            last_doc: (0, 0),
            end_doc: (0, 0),
            lasso_pts: Vec::new(),
            resize_preview: None,
            cached_surface: None,
            surface_dirty: true,
        }
    }

    pub fn invalidate_surface(&mut self) {
        self.surface_dirty = true;
    }

    fn ensure_surface(&mut self) -> Option<&ImageSurface> {
        if !self.surface_dirty && self.cached_surface.is_some() {
            return self.cached_surface.as_ref();
        }
        let comp = self.doc.composite();
        self.cached_surface = rgba_to_cairo_surface(&comp).ok();
        self.surface_dirty = false;
        self.cached_surface.as_ref()
    }
}

/// Interactive canvas workspace with synchronized rulers, zoom-to-pointer, resize handles,
/// and Pango/Cairo interactive text overlay.
#[derive(Clone)]
pub struct CanvasWorkspace {
    pub root: gtk::Grid,
    pub scroll: gtk::ScrolledWindow,
    pub drawing_area: gtk::DrawingArea,
    pub h_ruler: gtk::DrawingArea,
    pub v_ruler: gtk::DrawingArea,
    pub corner_box: gtk::Box,
    pub resize_badge: gtk::Label,
    pub text_frame: gtk::Box,
    pub text_view: gtk::TextView,
    pub state: Rc<RefCell<CanvasState>>,
    on_change: Rc<RefCell<Option<Box<dyn Fn()>>>>,
    on_pointer: Rc<RefCell<Option<Box<dyn Fn(Option<(i32, i32)>)>>>>,
    on_zoom: Rc<RefCell<Option<Box<dyn Fn(i32)>>>>,
    on_pick: Rc<RefCell<Option<Box<dyn Fn(Rgba, bool)>>>>,
    last_shift: Rc<Cell<bool>>,
}

impl CanvasWorkspace {
    pub fn new(show_rulers: bool) -> Self {
        let state = Rc::new(RefCell::new(CanvasState::new()));
        let on_change: Rc<RefCell<Option<Box<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        let on_pointer: Rc<RefCell<Option<Box<dyn Fn(Option<(i32, i32)>)>>>> =
            Rc::new(RefCell::new(None));
        let on_zoom: Rc<RefCell<Option<Box<dyn Fn(i32)>>>> = Rc::new(RefCell::new(None));
        let on_pick: Rc<RefCell<Option<Box<dyn Fn(Rgba, bool)>>>> = Rc::new(RefCell::new(None));
        let last_shift = Rc::new(Cell::new(false));

        let root = gtk::Grid::new();
        root.set_hexpand(true);
        root.set_vexpand(true);

        let corner_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        corner_box.set_size_request(24, 22);
        corner_box.set_visible(show_rulers);

        let h_ruler = gtk::DrawingArea::new();
        h_ruler.set_content_height(22);
        h_ruler.set_hexpand(true);
        h_ruler.set_visible(show_rulers);

        let v_ruler = gtk::DrawingArea::new();
        v_ruler.set_content_width(24);
        v_ruler.set_vexpand(true);
        v_ruler.set_visible(show_rulers);

        let drawing_area = gtk::DrawingArea::new();
        drawing_area.set_focusable(true);
        drawing_area.set_can_focus(true);
        drawing_area.set_halign(gtk::Align::Start);
        drawing_area.set_valign(gtk::Align::Start);

        // Text overlay widget mounted in a Fixed inside an Overlay over the canvas
        let fixed_overlay = gtk::Fixed::new();
        fixed_overlay.set_can_target(true);

        let text_frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text_frame.add_css_class("text-overlay-box");
        text_frame.set_visible(false);

        let text_view = gtk::TextView::new();
        text_view.set_wrap_mode(gtk::WrapMode::WordChar);
        text_view.set_hexpand(true);
        text_view.set_vexpand(true);
        text_frame.append(&text_view);

        fixed_overlay.put(&text_frame, 0.0, 0.0);

        let canvas_overlay = gtk::Overlay::new();
        canvas_overlay.set_child(Some(&drawing_area));
        canvas_overlay.add_overlay(&fixed_overlay);
        canvas_overlay.set_measure_overlay(&fixed_overlay, false);

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.add_css_class("workspace-bg");
        scroll.set_child(Some(&canvas_overlay));

        // Floating resize badge in viewport overlay
        let viewport_overlay = gtk::Overlay::new();
        viewport_overlay.set_child(Some(&scroll));
        let resize_badge = gtk::Label::new(None);
        resize_badge.add_css_class("resize-badge");
        resize_badge.set_halign(gtk::Align::End);
        resize_badge.set_valign(gtk::Align::End);
        resize_badge.set_margin_end(14);
        resize_badge.set_margin_bottom(14);
        resize_badge.set_visible(false);
        viewport_overlay.add_overlay(&resize_badge);

        root.attach(&corner_box, 0, 0, 1, 1);
        root.attach(&h_ruler, 1, 0, 1, 1);
        root.attach(&v_ruler, 0, 1, 1, 1);
        root.attach(&viewport_overlay, 1, 1, 1, 1);

        let ws = Self {
            root,
            scroll,
            drawing_area,
            h_ruler,
            v_ruler,
            corner_box,
            resize_badge,
            text_frame,
            text_view,
            state,
            on_change,
            on_pointer,
            on_zoom,
            on_pick,
            last_shift,
        };

        ws.setup_drawing();
        ws.setup_rulers();
        ws.setup_events(fixed_overlay);
        ws.sync_canvas_size();
        ws
    }

    pub fn connect_change<F: Fn() + 'static>(&self, f: F) {
        *self.on_change.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_pointer<F: Fn(Option<(i32, i32)>) + 'static>(&self, f: F) {
        *self.on_pointer.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_zoom<F: Fn(i32) + 'static>(&self, f: F) {
        *self.on_zoom.borrow_mut() = Some(Box::new(f));
    }

    pub fn connect_pick<F: Fn(Rgba, bool) + 'static>(&self, f: F) {
        *self.on_pick.borrow_mut() = Some(Box::new(f));
    }

    fn emit_change(&self) {
        if let Some(cb) = self.on_change.borrow().as_ref() {
            cb();
        }
    }

    pub fn redraw(&self) {
        self.state.borrow_mut().invalidate_surface();
        self.sync_canvas_size();
        self.drawing_area.queue_draw();
        self.h_ruler.queue_draw();
        self.v_ruler.queue_draw();
    }

    pub fn queue_overlay_redraw(&self) {
        self.drawing_area.queue_draw();
        self.h_ruler.queue_draw();
        self.v_ruler.queue_draw();
    }

    pub fn sync_canvas_size(&self) {
        let st = self.state.borrow();
        let w = (st.doc.width() as f64 * st.zoom).round() as i32 + (MARGIN * 2.0) as i32 + 16;
        let h = (st.doc.height() as f64 * st.zoom).round() as i32 + (MARGIN * 2.0) as i32 + 16;
        self.drawing_area.set_content_width(w.max(64));
        self.drawing_area.set_content_height(h.max(64));
    }

    pub fn set_rulers_visible(&self, visible: bool) {
        self.corner_box.set_visible(visible);
        self.h_ruler.set_visible(visible);
        self.v_ruler.set_visible(visible);
    }

    pub fn set_zoom_percent(&self, percent: i32) {
        let clamped = percent.clamp(25, 800);
        {
            let mut st = self.state.borrow_mut();
            st.zoom = clamped as f64 / 100.0;
        }
        self.sync_canvas_size();
        self.update_text_overlay_geometry();
        self.update_cursor(None);
        self.queue_overlay_redraw();
        if let Some(cb) = self.on_zoom.borrow().as_ref() {
            cb(clamped);
        }
    }

    pub fn zoom_percent(&self) -> i32 {
        (self.state.borrow().zoom * 100.0).round() as i32
    }

    pub fn fit_to_viewport(&self) {
        let vw = (self.scroll.width() as f64 - 28.0).max(64.0);
        let vh = (self.scroll.height() as f64 - 28.0).max(64.0);
        let (iw, ih) = {
            let st = self.state.borrow();
            (st.doc.width() as f64, st.doc.height() as f64)
        };
        let pct = ((vw / iw).min(vh / ih) * 100.0).round() as i32;
        self.set_zoom_percent(pct.clamp(25, 800));
    }

    pub fn update_cursor(&self, widget_pos: Option<(f64, f64)>) {
        let st = self.state.borrow();
        if let Some((wx, wy)) = widget_pos
            && let Some((h, v)) = resize_handle_at(&st, wx, wy)
        {
            let name = match (h, v) {
                (true, true) => "nwse-resize",
                (true, false) => "ew-resize",
                _ => "ns-resize",
            };
            self.drawing_area.set_cursor_from_name(Some(name));
            return;
        }

        if st.doc.tool == Tool::Select
            && let Some((wx, wy)) = widget_pos
        {
            let (dx, dy) = widget_to_doc(&st, wx, wy);
            if st.doc.selection.as_ref().is_some_and(|s| s.bounds.contains(dx, dy)) {
                self.drawing_area.set_cursor_from_name(Some("move"));
                return;
            }
        }

        match st.doc.tool {
            Tool::Text => self.drawing_area.set_cursor_from_name(Some("text")),
            Tool::Brush | Tool::Pencil | Tool::Eraser => {
                let (size, square) = match st.doc.tool {
                    Tool::Pencil => (st.doc.stroke_width, true),
                    Tool::Eraser => (st.doc.stroke_width, st.doc.eraser_shape == EraserShape::Square),
                    Tool::Brush if st.doc.brush_style == BrushStyle::Airbrush => {
                        ((st.doc.stroke_width * 2).max(3) * 2, false)
                    }
                    Tool::Brush => (st.doc.stroke_width, st.doc.brush_style == BrushStyle::Square),
                    _ => (st.doc.stroke_width, false),
                };
                let px_size = (size as f64 * st.zoom).round() as u32;
                if px_size < 6 {
                    self.drawing_area.set_cursor_from_name(Some("crosshair"));
                } else {
                    let tex = tool_cursor_texture(px_size.min(126), square);
                    let hot = (tex.width() / 2).max(0);
                    let cursor = gdk::Cursor::from_texture(&tex, hot, hot, None);
                    self.drawing_area.set_cursor(Some(&cursor));
                }
            }
            Tool::Magnifier => self.drawing_area.set_cursor_from_name(Some("zoom-in")),
            _ => self.drawing_area.set_cursor_from_name(Some("crosshair")),
        }
    }

    // --- Interactive text box using Pango/Cairo ---

    pub fn begin_text_box(&self, start: (i32, i32), end: (i32, i32)) {
        let mut st = self.state.borrow_mut();
        let iw = st.doc.width() as i32;
        let ih = st.doc.height() as i32;
        let r = Rect::from_points(start.0, start.1, end.0, end.1);
        let (w, h) = if r.w < 12 || r.h < 12 {
            (220.min(iw), 48.min(ih))
        } else {
            (r.w.clamp(24, iw), r.h.clamp(24, ih))
        };
        let x = r.x.clamp(0, (iw - w).max(0));
        let y = r.y.clamp(0, (ih - h).max(0));
        let color = st.doc.primary;
        st.active_text = Some(ActiveText {
            origin: (x, y),
            size: (w, h),
            color,
        });
        drop(st);

        self.text_view.buffer().set_text("");
        self.apply_text_widget_style();
        self.update_text_overlay_geometry();
        self.text_frame.set_visible(true);
        self.text_view.grab_focus();
    }

    pub fn apply_text_widget_style(&self) {
        let st = self.state.borrow();
        let style = &st.text_style;
        let zoom = st.zoom;
        let color = st.active_text.as_ref().map(|t| t.color).unwrap_or(st.doc.primary);
        let bg = if style.opaque_bg {
            st.doc.secondary.to_hex()
        } else {
            "transparent".to_string()
        };
        if style.opaque_bg {
            self.text_frame.remove_css_class("text-overlay-transparent");
        } else {
            self.text_frame.add_css_class("text-overlay-transparent");
        }
        let px_size = ((style.size_pt as f64 * 96.0 / 72.0) * zoom).round().max(6.0) as i32;
        let weight = if style.bold { "700" } else { "400" };
        let fstyle = if style.italic { "italic" } else { "normal" };
        let family = style.family.replace('"', "");
        let css = format!(
            "textview, textview text {{ font-family: \"{family}\"; font-size: {px_size}px; font-weight: {weight}; font-style: {fstyle}; color: {}; background-color: {bg}; }}",
            color.to_hex()
        );
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&css);
        #[allow(deprecated)]
        self.text_view
            .style_context()
            .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_USER);
    }

    pub fn update_text_overlay_geometry(&self) {
        let st = self.state.borrow();
        let Some(at) = &st.active_text else {
            return;
        };
        let x = MARGIN + at.origin.0 as f64 * st.zoom;
        let y = MARGIN + at.origin.1 as f64 * st.zoom;
        let w = (at.size.0 as f64 * st.zoom).round().max(24.0) as i32;
        let h = (at.size.1 as f64 * st.zoom).round().max(24.0) as i32;
        drop(st);

        self.text_frame.set_size_request(w, h);
        if let Some(parent) = self.text_frame.parent().and_downcast::<gtk::Fixed>() {
            parent.move_(&self.text_frame, x, y);
        }
    }

    pub fn cancel_text(&self) {
        self.state.borrow_mut().active_text = None;
        self.text_frame.set_visible(false);
        self.drawing_area.grab_focus();
        self.queue_overlay_redraw();
    }

    pub fn commit_text(&self) {
        let active = self.state.borrow_mut().active_text.take();
        self.text_frame.set_visible(false);
        let Some(at) = active else {
            return;
        };
        let buf = self.text_view.buffer();
        let text = buf.text(&buf.start_iter(), &buf.end_iter(), false).to_string();
        if text.is_empty() {
            return;
        }

        let (style, secondary, antialias) = {
            let st = self.state.borrow();
            (st.text_style.clone(), st.doc.secondary, st.doc.antialias)
        };

        if let Some(rendered) = render_text_layer(&text, at.size, at.color, secondary, &style, antialias)
        {
            let mut st = self.state.borrow_mut();
            let rect = Rect::new(at.origin.0, at.origin.1, at.size.0, at.size.1);
            if let Some(clipped) = rect.intersect(st.doc.image.rect())
                && let Ok(patch) = st.doc.image.crop(clipped)
            {
                st.doc.history.push_patch(clipped, patch);
            } else {
                let full = st.doc.image.clone();
                st.doc.history.push_full(full);
            }
            st.doc.image.blit_over(&rendered, at.origin.0, at.origin.1);
            st.doc.dirty = true;
            st.invalidate_surface();
        }

        self.drawing_area.grab_focus();
        self.drawing_area.queue_draw();
        self.emit_change();
    }

    fn setup_drawing(&self) {
        let state = self.state.clone();
        self.drawing_area.set_draw_func(move |area, cr, _w, _h| {
            let mut st = state.borrow_mut();
            let zoom = st.zoom;
            let iw = st.doc.width() as f64;
            let ih = st.doc.height() as f64;

            cr.save().ok();
            cr.translate(MARGIN, MARGIN);

            // Soft drop shadow around canvas sheet
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.22);
            cr.rectangle(2.0, 2.0, iw * zoom, ih * zoom);
            let _ = cr.fill();

            // Checkerboard pattern (cached tile, zero loops)
            cr.save().ok();
            cr.rectangle(0.0, 0.0, iw * zoom, ih * zoom);
            cr.clip();
            if let Ok(pat) = make_checker_pattern() {
                let _ = cr.set_source(&pat);
                let _ = cr.paint();
            }

            // Document bitmap
            cr.scale(zoom, zoom);
            if let Some(surf) = st.ensure_surface() {
                let _ = cr.set_source_surface(surf, 0.0, 0.0);
                let filter = if zoom >= 2.0 {
                    cairo::Filter::Nearest
                } else {
                    cairo::Filter::Good
                };
                cr.source().set_filter(filter);
                let _ = cr.paint();
            }

            // Pixel grid at >= 400%
            if st.show_grid && zoom >= 4.0 {
                cr.set_source_rgba(0.55, 0.55, 0.55, 0.45);
                cr.set_line_width(1.0 / zoom);
                for x in 0..=st.doc.width() {
                    cr.move_to(x as f64, 0.0);
                    cr.line_to(x as f64, ih);
                }
                for y in 0..=st.doc.height() {
                    cr.move_to(0.0, y as f64);
                    cr.line_to(iw, y as f64);
                }
                let _ = cr.stroke();
            }

            // Selection outline
            if let Some(sel) = &st.doc.selection
                && !sel.is_empty()
            {
                cr.set_source_rgb(0.20, 0.52, 0.89);
                cr.set_line_width(1.2 / zoom);
                cr.set_dash(&[4.0 / zoom, 3.0 / zoom], 0.0);
                cr.rectangle(
                    sel.bounds.x as f64,
                    sel.bounds.y as f64,
                    sel.bounds.w as f64,
                    sel.bounds.h as f64,
                );
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }

            // Free-form lasso in progress
            if st.drag == DragMode::SelectLasso && st.lasso_pts.len() > 1 {
                cr.set_source_rgb(0.20, 0.52, 0.89);
                cr.set_line_width(1.2 / zoom);
                cr.set_dash(&[4.0 / zoom, 3.0 / zoom], 0.0);
                cr.move_to(st.lasso_pts[0].0 as f64, st.lasso_pts[0].1 as f64);
                for &(px, py) in &st.lasso_pts[1..] {
                    cr.line_to(px as f64, py as f64);
                }
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }

            // Text drag preview rectangle
            if st.drag == DragMode::TextRect {
                let r = Rect::from_points(st.start_doc.0, st.start_doc.1, st.end_doc.0, st.end_doc.1);
                cr.set_source_rgb(0.24, 0.50, 0.70);
                cr.set_line_width(1.0 / zoom);
                cr.set_dash(&[4.0 / zoom, 3.0 / zoom], 0.0);
                cr.rectangle(r.x as f64, r.y as f64, r.w as f64, r.h as f64);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }

            cr.restore().ok();

            // Canvas resize handles (in widget coordinates so size stays crisp)
            let sw = iw * zoom;
            let sh = ih * zoom;
            let dark = is_dark_theme(area);
            for (hx, hy) in [(sw, sh), (sw, sh * 0.5), (sw * 0.5, sh)] {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.rectangle(hx, hy, HANDLE_SIZE, HANDLE_SIZE);
                let _ = cr.fill_preserve();
                if dark {
                    cr.set_source_rgb(0.45, 0.55, 0.65);
                } else {
                    cr.set_source_rgb(0.35, 0.42, 0.50);
                }
                cr.set_line_width(1.0);
                let _ = cr.stroke();
            }

            // Live resize preview rectangle (extends smoothly outside original canvas)
            if let Some((pw, ph)) = st.resize_preview {
                let rw = pw as f64 * zoom;
                let rh = ph as f64 * zoom;
                cr.set_source_rgb(0.08, 0.08, 0.08);
                cr.set_line_width(2.5);
                cr.rectangle(0.0, 0.0, rw, rh);
                let _ = cr.stroke();
                cr.set_source_rgb(0.56, 0.78, 1.0);
                cr.set_line_width(1.5);
                cr.set_dash(&[5.0, 4.0], 0.0);
                cr.rectangle(0.0, 0.0, rw, rh);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }

            cr.restore().ok();
        });
    }

    fn setup_rulers(&self) {
        let h_adj = self.scroll.hadjustment();
        let v_adj = self.scroll.vadjustment();

        let hr = self.h_ruler.clone();
        h_adj.connect_value_changed(move |_| hr.queue_draw());
        let vr = self.v_ruler.clone();
        v_adj.connect_value_changed(move |_| vr.queue_draw());

        // Horizontal ruler
        let state_h = self.state.clone();
        let h_adj_c = h_adj.clone();
        self.h_ruler.set_draw_func(move |area, cr, w, h| {
            let st = state_h.borrow();
            draw_ruler(area, cr, w, h, false, st.zoom, MARGIN - h_adj_c.value(), st.pointer_doc);
        });

        // Vertical ruler
        let state_v = self.state.clone();
        let v_adj_c = v_adj.clone();
        self.v_ruler.set_draw_func(move |area, cr, w, h| {
            let st = state_v.borrow();
            draw_ruler(area, cr, w, h, true, st.zoom, MARGIN - v_adj_c.value(), st.pointer_doc);
        });
    }

    fn setup_events(&self, _fixed_overlay: gtk::Fixed) {
        // Mouse press/release for both Left (1) and Right (3) buttons
        let click = gtk::GestureClick::new();
        click.set_button(0);

        let ws_press = self.clone();
        click.connect_pressed(move |gesture, _n_press, x, y| {
            let btn = gesture.current_button();
            if btn != 1 && btn != 3 {
                return;
            }
            let right = btn == 3;
            ws_press.drawing_area.grab_focus();

            // Commit active text if clicking outside
            let had_text = ws_press.state.borrow().active_text.is_some();
            if had_text {
                ws_press.commit_text();
                if ws_press.state.borrow().doc.tool == Tool::Text {
                    return;
                }
            }

            let mut st = ws_press.state.borrow_mut();

            // Check canvas resize handles first
            if !right
                && let Some((horiz, vert)) = resize_handle_at(&st, x, y)
            {
                st.doc.commit_selection();
                let orig_w = st.doc.width();
                let orig_h = st.doc.height();
                st.drag = DragMode::ResizeCanvas {
                    horiz,
                    vert,
                    orig_w,
                    orig_h,
                };
                st.resize_preview = Some((orig_w, orig_h));
                drop(st);
                ws_press
                    .resize_badge
                    .set_text(&format!("{orig_w} × {orig_h} px"));
                ws_press.resize_badge.set_visible(true);
                ws_press.queue_overlay_redraw();
                return;
            }

            let pt = widget_to_doc(&st, x, y);
            if !st.doc.image.in_bounds(pt.0, pt.1) {
                return;
            }
            st.start_doc = pt;
            st.last_doc = pt;
            st.end_doc = pt;

            match st.doc.tool {
                Tool::Select => {
                    let inside_sel = st
                        .doc
                        .selection
                        .as_ref()
                        .is_some_and(|s| s.bounds.contains(pt.0, pt.1));
                    if inside_sel {
                        st.doc.lift_selection();
                        let (ox, oy) = st
                            .doc
                            .selection
                            .as_ref()
                            .map(|s| (s.bounds.x, s.bounds.y))
                            .unwrap_or((0, 0));
                        st.drag = DragMode::MoveSelection {
                            orig_x: ox,
                            orig_y: oy,
                        };
                        st.invalidate_surface();
                    } else {
                        st.doc.commit_selection();
                        if st.doc.selection_mode == SelectionMode::FreeForm {
                            st.lasso_pts.clear();
                            st.lasso_pts.push((pt.0 as f32, pt.1 as f32));
                            st.drag = DragMode::SelectLasso;
                        } else {
                            st.doc.select_rect(Rect::new(pt.0, pt.1, 1, 1));
                            st.drag = DragMode::SelectRect;
                        }
                        st.invalidate_surface();
                    }
                }
                Tool::Picker => {
                    let picked = st.doc.image.get_pixel(pt.0 as u32, pt.1 as u32);
                    drop(st);
                    if let Some(cb) = ws_press.on_pick.borrow().as_ref() {
                        cb(picked, right);
                    }
                    return;
                }
                Tool::Magnifier => {
                    let next = if right {
                        (st.zoom * 50.0).round() as i32
                    } else {
                        (st.zoom * 200.0).round() as i32
                    };
                    drop(st);
                    ws_press.set_zoom_percent(next);
                    return;
                }
                Tool::Bucket => {
                    if st.doc.bucket_fill_at(pt.0, pt.1, right) {
                        st.invalidate_surface();
                    }
                }
                Tool::Text => {
                    st.doc.commit_selection();
                    st.drag = DragMode::TextRect;
                }
                Tool::Pencil | Tool::Brush | Tool::Eraser => {
                    st.doc.begin_stroke(pt, right);
                    st.drag = DragMode::Stroke { right };
                    st.invalidate_surface();
                }
                Tool::Shape(kind) => {
                    st.doc.commit_selection();
                    st.drag = DragMode::Shape { right };
                    let shift = ws_press.last_shift.get();
                    st.doc.update_shape_preview(kind, pt, pt, right, shift);
                    st.invalidate_surface();
                }
            }
            drop(st);
            ws_press.drawing_area.queue_draw();
            ws_press.emit_change();
        });

        let ws_rel = self.clone();
        click.connect_released(move |_gesture, _n_press, x, y| {
            let mut st = ws_rel.state.borrow_mut();
            let drag = st.drag;
            st.drag = DragMode::None;
            match drag {
                DragMode::None => return,
                DragMode::Stroke { .. } => {
                    st.doc.end_stroke();
                }
                DragMode::Shape { .. } => {
                    st.doc.commit_shape_preview();
                    st.invalidate_surface();
                }
                DragMode::SelectLasso => {
                    let pts = std::mem::take(&mut st.lasso_pts);
                    st.doc.select_lasso(&pts);
                }
                DragMode::ResizeCanvas { orig_w, orig_h, .. } => {
                    let preview = st.resize_preview.take();
                    ws_rel.resize_badge.set_visible(false);
                    if let Some((nw, nh)) = preview
                        && (nw, nh) != (orig_w, orig_h)
                    {
                        let _ = st.doc.resize_document(nw, nh, false);
                        st.invalidate_surface();
                    }
                }
                DragMode::TextRect => {
                    let start = st.start_doc;
                    let end = widget_to_doc(&st, x, y);
                    drop(st);
                    ws_rel.begin_text_box(start, end);
                    return;
                }
                DragMode::SelectRect | DragMode::MoveSelection { .. } => {}
            }
            drop(st);
            ws_rel.sync_canvas_size();
            ws_rel.drawing_area.queue_draw();
            ws_rel.emit_change();
        });

        self.drawing_area.add_controller(click);

        // Pointer motion
        let motion = gtk::EventControllerMotion::new();
        let ws_move = self.clone();
        motion.connect_motion(move |ctrl, x, y| {
            let shift = ctrl
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK);
            ws_move.last_shift.set(shift);

            ws_move.update_cursor(Some((x, y)));

            let mut st = ws_move.state.borrow_mut();
            let pt = widget_to_doc(&st, x, y);
            st.pointer_doc = Some(pt);

            match st.drag {
                DragMode::None => {
                    drop(st);
                    ws_move.h_ruler.queue_draw();
                    ws_move.v_ruler.queue_draw();
                    if let Some(cb) = ws_move.on_pointer.borrow().as_ref() {
                        cb(Some(pt));
                    }
                    return;
                }
                DragMode::ResizeCanvas {
                    horiz,
                    vert,
                    orig_w,
                    orig_h,
                } => {
                    let nw = if horiz {
                        ((x - MARGIN) / st.zoom).round().max(1.0) as u32
                    } else {
                        orig_w
                    };
                    let nh = if vert {
                        ((y - MARGIN) / st.zoom).round().max(1.0) as u32
                    } else {
                        orig_h
                    };
                    if (nw as usize).saturating_mul(nh as usize) <= MAX_PIXELS {
                        st.resize_preview = Some((nw, nh));
                        ws_move.resize_badge.set_text(&format!("{nw} × {nh} px"));
                    }
                    drop(st);
                    ws_move.queue_overlay_redraw();
                    return;
                }
                DragMode::Stroke { right } => {
                    let prev = st.last_doc;
                    st.doc.continue_stroke(prev, pt, right);
                    st.last_doc = pt;
                    st.invalidate_surface();
                }
                DragMode::Shape { right } => {
                    if let Tool::Shape(kind) = st.doc.tool {
                        let start = st.start_doc;
                        st.doc.update_shape_preview(kind, start, pt, right, shift);
                        st.invalidate_surface();
                    }
                    st.last_doc = pt;
                }
                DragMode::SelectRect => {
                    let start = st.start_doc;
                    let r = Rect::from_points(start.0, start.1, pt.0, pt.1);
                    if let Some(clipped) = r.intersect(st.doc.image.rect()) {
                        st.doc.selection = Some(paint_core::Selection::rectangular(clipped));
                    }
                    st.last_doc = pt;
                }
                DragMode::SelectLasso => {
                    let cx = pt.0.clamp(0, st.doc.width() as i32) as f32;
                    let cy = pt.1.clamp(0, st.doc.height() as i32) as f32;
                    st.lasso_pts.push((cx, cy));
                    st.last_doc = pt;
                }
                DragMode::MoveSelection { orig_x, orig_y } => {
                    let dx = pt.0 - st.start_doc.0;
                    let dy = pt.1 - st.start_doc.1;
                    if let Some(sel) = &mut st.doc.selection {
                        sel.bounds.x = orig_x + dx;
                        sel.bounds.y = orig_y + dy;
                        st.doc.dirty = true;
                        st.invalidate_surface();
                    }
                    st.last_doc = pt;
                }
                DragMode::TextRect => {
                    st.end_doc = pt;
                    st.last_doc = pt;
                }
            }
            drop(st);
            ws_move.queue_overlay_redraw();
            if let Some(cb) = ws_move.on_pointer.borrow().as_ref() {
                cb(Some(pt));
            }
        });

        let ws_leave = self.clone();
        motion.connect_leave(move |_| {
            ws_leave.state.borrow_mut().pointer_doc = None;
            ws_leave.h_ruler.queue_draw();
            ws_leave.v_ruler.queue_draw();
            if let Some(cb) = ws_leave.on_pointer.borrow().as_ref() {
                cb(None);
            }
        });

        self.drawing_area.add_controller(motion);

        // Ctrl + Scroll wheel zoom anchored on cursor
        let scroll_ctrl =
            gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let ws_scroll = self.clone();
        scroll_ctrl.connect_scroll(move |ctrl, _dx, dy| {
            let state = ctrl.current_event_state();
            if !state.contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            const LEVELS: &[i32] = &[25, 50, 100, 200, 300, 400, 500, 600, 700, 800];
            let current = ws_scroll.zoom_percent();
            let next = if dy < 0.0 {
                LEVELS.iter().copied().find(|&l| l > current).unwrap_or(800)
            } else {
                LEVELS
                    .iter()
                    .rev()
                    .copied()
                    .find(|&l| l < current)
                    .unwrap_or(25)
            };
            ws_scroll.set_zoom_percent(next);
            glib::Propagation::Stop
        });
        self.scroll.add_controller(scroll_ctrl);

        // TextView keyboard shortcuts: Ctrl+Enter commits, Escape cancels
        let tv_key = gtk::EventControllerKey::new();
        let ws_tv = self.clone();
        tv_key.connect_key_pressed(move |_, key, _, mods| {
            if key == gdk::Key::Escape {
                ws_tv.cancel_text();
                return glib::Propagation::Stop;
            }
            if mods.contains(gdk::ModifierType::CONTROL_MASK)
                && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
            {
                ws_tv.commit_text();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.text_view.add_controller(tv_key);
    }
}

fn widget_to_doc(st: &CanvasState, wx: f64, wy: f64) -> (i32, i32) {
    (
        ((wx - MARGIN) / st.zoom).floor() as i32,
        ((wy - MARGIN) / st.zoom).floor() as i32,
    )
}

fn resize_handle_at(st: &CanvasState, wx: f64, wy: f64) -> Option<(bool, bool)> {
    let sw = MARGIN + st.doc.width() as f64 * st.zoom;
    let sh = MARGIN + st.doc.height() as f64 * st.zoom;
    let handles = [
        (sw, sh, (true, true)),
        (sw, MARGIN + st.doc.height() as f64 * st.zoom * 0.5, (true, false)),
        (MARGIN + st.doc.width() as f64 * st.zoom * 0.5, sh, (false, true)),
    ];
    for (hx, hy, axes) in handles {
        if wx >= hx - 3.0 && wx <= hx + HANDLE_SIZE + 4.0 && wy >= hy - 3.0 && wy <= hy + HANDLE_SIZE + 4.0 {
            return Some(axes);
        }
    }
    None
}

fn draw_ruler(
    area: &gtk::DrawingArea,
    cr: &Context,
    w: i32,
    h: i32,
    vertical: bool,
    zoom: f64,
    origin: f64,
    pointer: Option<(i32, i32)>,
) {
    let dark = is_dark_theme(area);
    let (bg, border, tick_col, ptr_col) = if dark {
        ((0.15, 0.15, 0.15), (0.24, 0.24, 0.24), (0.62, 0.62, 0.62), (0.21, 0.52, 0.89))
    } else {
        ((0.93, 0.93, 0.93), (0.76, 0.76, 0.76), (0.38, 0.38, 0.38), (0.85, 0.35, 0.35))
    };

    cr.set_source_rgb(bg.0, bg.1, bg.2);
    cr.rectangle(0.0, 0.0, w as f64, h as f64);
    let _ = cr.fill();

    cr.set_source_rgb(border.0, border.1, border.2);
    cr.set_line_width(1.0);
    if vertical {
        cr.move_to(w as f64 - 0.5, 0.0);
        cr.line_to(w as f64 - 0.5, h as f64);
    } else {
        cr.move_to(0.0, h as f64 - 0.5);
        cr.line_to(w as f64, h as f64 - 0.5);
    }
    let _ = cr.stroke();

    let mut step = 10i32;
    while (step as f64) * zoom < 7.0 {
        step *= 2;
    }
    let length = if vertical { h as f64 } else { w as f64 };
    let first = ((-origin / zoom / step as f64).floor() as i32) * step;
    let last = (((length - origin) / zoom).ceil() as i32) + step;

    cr.set_source_rgb(tick_col.0, tick_col.1, tick_col.2);
    cr.set_font_size(9.0);
    let mut val = first;
    while val <= last {
        let px = (origin + val as f64 * zoom).round() + 0.5;
        let major = val % (step * 10) == 0;
        let mid = val % (step * 5) == 0;
        let tick = if major { 9.0 } else if mid { 6.0 } else { 3.5 };
        if vertical {
            cr.move_to(w as f64 - tick, px);
            cr.line_to(w as f64, px);
            let _ = cr.stroke();
            if major {
                cr.save().ok();
                cr.translate(10.0, px + 3.0);
                cr.rotate(-std::f64::consts::FRAC_PI_2);
                let _ = cr.show_text(&val.to_string());
                cr.restore().ok();
            }
        } else {
            cr.move_to(px, h as f64 - tick);
            cr.line_to(px, h as f64);
            let _ = cr.stroke();
            if major {
                cr.move_to(px + 2.5, 10.0);
                let _ = cr.show_text(&val.to_string());
            }
        }
        val += step;
    }

    if let Some((px_doc, py_doc)) = pointer {
        let pos = (origin + (if vertical { py_doc } else { px_doc }) as f64 * zoom).round() + 0.5;
        cr.set_source_rgb(ptr_col.0, ptr_col.1, ptr_col.2);
        cr.set_line_width(1.2);
        if vertical {
            cr.move_to(0.0, pos);
            cr.line_to(w as f64, pos);
        } else {
            cr.move_to(pos, 0.0);
            cr.line_to(pos, h as f64);
        }
        let _ = cr.stroke();
    }
}

pub fn make_checker_pattern() -> Result<SurfacePattern, cairo::Error> {
    let tile = ImageSurface::create(Format::Rgb24, 16, 16)?;
    {
        let cr = Context::new(&tile)?;
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.rectangle(0.0, 0.0, 16.0, 16.0);
        cr.fill()?;
        cr.set_source_rgb(0.88, 0.89, 0.91);
        cr.rectangle(8.0, 0.0, 8.0, 8.0);
        cr.rectangle(0.0, 8.0, 8.0, 8.0);
        cr.fill()?;
    }
    let pat = SurfacePattern::create(&tile);
    pat.set_extend(cairo::Extend::Repeat);
    Ok(pat)
}

/// Converts a straight-alpha RGBA8 `ImageBuffer` into a Cairo ARGB32 premultiplied `ImageSurface`.
pub fn rgba_to_cairo_surface(img: &ImageBuffer) -> Result<ImageSurface, cairo::Error> {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let mut surface = ImageSurface::create(Format::ARgb32, w, h)?;
    let stride = surface.stride() as usize;
    {
        let mut dst = surface.data().map_err(|_| cairo::Error::SurfaceFinished)?;
        let src = img.data();
        let row_pixels = img.width() as usize;
        for y in 0..(img.height() as usize) {
            let srow = y * row_pixels * 4;
            let drow = y * stride;
            for x in 0..row_pixels {
                let s = srow + x * 4;
                let d = drow + x * 4;
                let a = src[s + 3] as u16;
                let r = ((src[s] as u16 * a + 127) / 255) as u8;
                let g = ((src[s + 1] as u16 * a + 127) / 255) as u8;
                let b = ((src[s + 2] as u16 * a + 127) / 255) as u8;
                // Cairo ARgb32 on little-endian is BGRA in memory
                dst[d] = b;
                dst[d + 1] = g;
                dst[d + 2] = r;
                dst[d + 3] = a as u8;
            }
        }
    }
    Ok(surface)
}

/// Renders text onto an RGBA8 `ImageBuffer` using Pango + Cairo for native Linux typography.
fn render_text_layer(
    text: &str,
    size: (i32, i32),
    fg: Rgba,
    bg: Rgba,
    style: &TextStyle,
    antialias: bool,
) -> Option<ImageBuffer> {
    let w = size.0.max(1);
    let h = size.1.max(1);
    let mut surface = ImageSurface::create(Format::ARgb32, w, h).ok()?;
    {
        let cr = Context::new(&surface).ok()?;
        if style.opaque_bg {
            cr.set_source_rgba(
                bg.r as f64 / 255.0,
                bg.g as f64 / 255.0,
                bg.b as f64 / 255.0,
                bg.a as f64 / 255.0,
            );
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            let _ = cr.fill();
        }
        let mut fo = cairo::FontOptions::new().ok()?;
        fo.set_antialias(if antialias {
            cairo::Antialias::Gray
        } else {
            cairo::Antialias::None
        });
        cr.set_font_options(&fo);

        let layout = pangocairo::functions::create_layout(&cr);
        layout.set_width(w * pango::SCALE);
        layout.set_wrap(pango::WrapMode::WordChar);

        let mut desc = pango::FontDescription::new();
        desc.set_family(&style.family);
        desc.set_size(style.size_pt.max(1) * pango::SCALE);
        desc.set_weight(if style.bold {
            pango::Weight::Bold
        } else {
            pango::Weight::Normal
        });
        desc.set_style(if style.italic {
            pango::Style::Italic
        } else {
            pango::Style::Normal
        });
        layout.set_font_description(Some(&desc));

        let attrs = pango::AttrList::new();
        if style.underline {
            attrs.insert(pango::AttrInt::new_underline(pango::Underline::Single));
        }
        if style.strikethrough {
            attrs.insert(pango::AttrInt::new_strikethrough(true));
        }
        layout.set_attributes(Some(&attrs));
        layout.set_text(text);

        cr.set_source_rgba(
            fg.r as f64 / 255.0,
            fg.g as f64 / 255.0,
            fg.b as f64 / 255.0,
            fg.a as f64 / 255.0,
        );
        pangocairo::functions::show_layout(&cr, &layout);
    }

    let stride = surface.stride() as usize;
    let data = surface.data().ok()?;
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..(h as usize) {
        let srow = y * stride;
        let drow = y * (w as usize) * 4;
        for x in 0..(w as usize) {
            let s = srow + x * 4;
            let d = drow + x * 4;
            let a = data[s + 3];
            if a == 0 {
                continue;
            } else if a == 255 {
                out[d] = data[s + 2];
                out[d + 1] = data[s + 1];
                out[d + 2] = data[s];
                out[d + 3] = 255;
            } else {
                let af = a as f32;
                out[d] = ((data[s + 2] as f32 * 255.0 / af).round().clamp(0.0, 255.0)) as u8;
                out[d + 1] = ((data[s + 1] as f32 * 255.0 / af).round().clamp(0.0, 255.0)) as u8;
                out[d + 2] = ((data[s] as f32 * 255.0 / af).round().clamp(0.0, 255.0)) as u8;
                out[d + 3] = a;
            }
        }
    }
    ImageBuffer::from_rgba(w as u32, h as u32, out).ok()
}
