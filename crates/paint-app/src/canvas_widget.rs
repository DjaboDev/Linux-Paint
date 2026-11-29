use std::cell::{Cell, RefCell};
use std::rc::Rc;

use cairo::{Context, Format, ImageSurface, SurfacePattern};
use gtk::gdk;
use gtk::prelude::*;
use paint_core::{
    ActiveShape, BrushStyle, Document, EraserShape, ImageBuffer, MagneticEdgeMap, Rect, Rgba,
    SelectionMode, ShapeKind, Tool, MAX_PIXELS,
};

use crate::icons::tool_cursor_texture;
use crate::theme::is_dark_theme;

const MARGIN: f64 = 8.0;
const HANDLE_SIZE: f64 = 7.0;
const TEXT_GRIP_HEIGHT: i32 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone)]
pub struct TextStyle {
    pub family: String,
    pub size_pt: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub opaque_bg: bool,
    pub align: TextAlign,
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
            align: TextAlign::Left,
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
enum SelHandle {
    Nw,
    N,
    Ne,
    E,
    Se,
    S,
    Sw,
    W,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    Stroke { right: bool },
    Shape { right: bool },
    CurveStep,
    PolygonStep,
    MoveShape,
    ResizeShape { handle: SelHandle },
    SelectRect,
    SelectLasso,
    MoveSelection { orig_x: i32, orig_y: i32 },
    ResizeSelection { handle: SelHandle },
    ResizeCanvas { handle: SelHandle, orig_rect: Rect },
    TextRect,
}

#[derive(Debug, Clone)]
pub struct MagneticLassoState {
    pub edge_map: MagneticEdgeMap,
    pub anchors: Vec<(f32, f32)>,
    pub segments: Vec<Vec<(f32, f32)>>,
    pub live_segment: Vec<(f32, f32)>,
    pub cursor: (f32, f32),
    pub near_start: bool,
}

impl MagneticLassoState {
    fn total_confirmed_points(&self) -> Vec<(f32, f32)> {
        let mut pts = Vec::new();
        for seg in &self.segments {
            for &p in seg {
                if pts.last() != Some(&p) {
                    pts.push(p);
                }
            }
        }
        if pts.is_empty()
            && let Some(&first) = self.anchors.first()
        {
            pts.push(first);
        }
        pts
    }
}

pub struct CanvasState {
    pub doc: Document,
    pub zoom: f64,
    pub show_grid: bool,
    pub center_canvas: bool,
    pub pointer_doc: Option<(i32, i32)>,
    pub text_style: TextStyle,
    pub active_text: Option<ActiveText>,
    pub magnetic_lasso: Option<MagneticLassoState>,
    drag: DragMode,
    start_doc: (i32, i32),
    last_doc: (i32, i32),
    end_doc: (i32, i32),
    lasso_pts: Vec<(f32, f32)>,
    resize_preview: Option<Rect>,
    sel_resize_orig: Option<(Rect, ImageBuffer, Option<Vec<u8>>)>,
    shape_edit_orig: Option<ActiveShape>,
    cached_surface: Option<ImageSurface>,
    surface_dirty: bool,
}

impl CanvasState {
    pub fn new(center_canvas: bool) -> Self {
        Self {
            doc: Document::default(),
            zoom: 1.0,
            show_grid: false,
            center_canvas,
            pointer_doc: None,
            text_style: TextStyle::default(),
            active_text: None,
            magnetic_lasso: None,
            drag: DragMode::None,
            start_doc: (0, 0),
            last_doc: (0, 0),
            end_doc: (0, 0),
            lasso_pts: Vec::new(),
            resize_preview: None,
            sel_resize_orig: None,
            shape_edit_orig: None,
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

type ChangeCbSlot = Rc<RefCell<Option<Box<dyn Fn()>>>>;
type PointerCbSlot = Rc<RefCell<Option<Box<dyn Fn(Option<(i32, i32)>)>>>>;
type ZoomCbSlot = Rc<RefCell<Option<Box<dyn Fn(i32)>>>>;
type PickCbSlot = Rc<RefCell<Option<Box<dyn Fn(Rgba, bool)>>>>;
type ContextMenuCbSlot = Rc<RefCell<Option<Box<dyn Fn(f64, f64)>>>>;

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
    text_css: gtk::CssProvider,
    pub state: Rc<RefCell<CanvasState>>,
    on_change: ChangeCbSlot,
    on_pointer: PointerCbSlot,
    on_zoom: ZoomCbSlot,
    on_pick: PickCbSlot,
    on_context_menu: ContextMenuCbSlot,
    last_shift: Rc<Cell<bool>>,
    last_hover_widget: Rc<Cell<(f64, f64)>>,
}

impl CanvasWorkspace {
    pub fn new(show_rulers: bool, center_canvas: bool) -> Self {
        let state = Rc::new(RefCell::new(CanvasState::new(center_canvas)));
        let on_change: ChangeCbSlot = Rc::new(RefCell::new(None));
        let on_pointer: PointerCbSlot = Rc::new(RefCell::new(None));
        let on_zoom: ZoomCbSlot = Rc::new(RefCell::new(None));
        let on_pick: PickCbSlot = Rc::new(RefCell::new(None));
        let on_context_menu: ContextMenuCbSlot = Rc::new(RefCell::new(None));
        let last_shift = Rc::new(Cell::new(false));
        let last_hover_widget = Rc::new(Cell::new((MARGIN, MARGIN)));

        let text_css = gtk::CssProvider::new();
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &text_css,
                gtk::STYLE_PROVIDER_PRIORITY_USER,
            );
        }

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
        drawing_area.set_hexpand(true);
        drawing_area.set_vexpand(true);
        drawing_area.set_halign(gtk::Align::Fill);
        drawing_area.set_valign(gtk::Align::Fill);

        // Text overlay widget mounted directly in Overlay (positioned via start/top margins so
        // it NEVER intercepts pointer events outside the active text box!)
        // Includes a top move-grip bar and bottom-right resize handle, matching MS Paint.
        let text_frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text_frame.add_css_class("text-overlay-box");
        text_frame.set_halign(gtk::Align::Start);
        text_frame.set_valign(gtk::Align::Start);
        text_frame.set_visible(false);

        let text_grip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        text_grip.add_css_class("text-overlay-grip");
        text_grip.set_cursor_from_name(Some("move"));
        text_grip.set_tooltip_text(Some(&paint_core::i18n::tr("Drag border to move")));
        let grip_dots = gtk::Label::new(Some("⋯"));
        grip_dots.set_hexpand(true);
        grip_dots.set_halign(gtk::Align::Center);
        grip_dots.add_css_class("text-overlay-grip-dots");
        text_grip.append(&grip_dots);
        text_frame.append(&text_grip);

        let text_view = gtk::TextView::new();
        text_view.add_css_class("paint-text-view");
        text_view.set_wrap_mode(gtk::WrapMode::WordChar);
        text_view.set_hexpand(true);
        text_view.set_vexpand(true);
        text_view.set_top_margin(0);
        text_view.set_bottom_margin(0);
        text_view.set_left_margin(2);
        text_view.set_right_margin(2);

        let text_resize_grip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        text_resize_grip.add_css_class("text-overlay-resize");
        text_resize_grip.set_halign(gtk::Align::End);
        text_resize_grip.set_valign(gtk::Align::End);
        text_resize_grip.set_cursor_from_name(Some("nwse-resize"));

        let text_inner_overlay = gtk::Overlay::new();
        text_inner_overlay.set_hexpand(true);
        text_inner_overlay.set_vexpand(true);
        text_inner_overlay.set_child(Some(&text_view));
        text_inner_overlay.add_overlay(&text_resize_grip);
        text_frame.append(&text_inner_overlay);

        let canvas_overlay = gtk::Overlay::new();
        canvas_overlay.set_child(Some(&drawing_area));
        canvas_overlay.add_overlay(&text_frame);
        canvas_overlay.set_measure_overlay(&text_frame, false);

        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hexpand(true);
        scroll.set_vexpand(true);
        scroll.add_css_class("workspace-bg");
        scroll.set_child(Some(&canvas_overlay));

        // Floating resize badge in viewport overlay (non-interactive)
        let viewport_overlay = gtk::Overlay::new();
        viewport_overlay.set_child(Some(&scroll));
        let resize_badge = gtk::Label::new(None);
        resize_badge.add_css_class("resize-badge");
        resize_badge.set_halign(gtk::Align::End);
        resize_badge.set_valign(gtk::Align::End);
        resize_badge.set_margin_end(14);
        resize_badge.set_margin_bottom(14);
        resize_badge.set_can_target(false);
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
            text_css,
            state,
            on_change,
            on_pointer,
            on_zoom,
            on_pick,
            on_context_menu,
            last_shift,
            last_hover_widget,
        };

        ws.setup_drawing();
        ws.setup_rulers();
        ws.setup_text_overlay_gestures(&canvas_overlay);
        ws.setup_events();
        ws.sync_canvas_size();
        {
            let ws_r = ws.clone();
            ws.drawing_area.connect_resize(move |_, _, _| {
                ws_r.update_text_overlay_geometry();
                ws_r.h_ruler.queue_draw();
                ws_r.v_ruler.queue_draw();
            });
        }
        ws
    }

    pub fn sheet_origin(&self) -> (f64, f64) {
        let st = self.state.borrow();
        sheet_origin_for(&st, self.drawing_area.width(), self.drawing_area.height())
    }

    pub fn set_center_canvas(&self, center: bool) {
        self.state.borrow_mut().center_canvas = center;
        self.update_text_overlay_geometry();
        self.queue_overlay_redraw();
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

    pub fn connect_context_menu<F: Fn(f64, f64) + 'static>(&self, f: F) {
        *self.on_context_menu.borrow_mut() = Some(Box::new(f));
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

    /// Zooms while keeping `doc_pt` anchored at `vp_pt` inside the scrolled viewport.
    pub fn set_zoom_at(&self, percent: i32, doc_pt: (f64, f64), vp_pt: (f64, f64)) {
        self.set_zoom_percent(percent);
        let ws = self.clone();
        glib::idle_add_local_once(move || {
            let (ox, oy) = ws.sheet_origin();
            let new_zoom = ws.state.borrow().zoom;
            let target_x = (ox + doc_pt.0 * new_zoom - vp_pt.0).max(0.0);
            let target_y = (oy + doc_pt.1 * new_zoom - vp_pt.1).max(0.0);
            let h_adj = ws.scroll.hadjustment();
            let v_adj = ws.scroll.vadjustment();
            let max_x = (h_adj.upper() - h_adj.page_size()).max(0.0);
            let max_y = (v_adj.upper() - v_adj.page_size()).max(0.0);
            h_adj.set_value(target_x.clamp(0.0, max_x));
            v_adj.set_value(target_y.clamp(0.0, max_y));
        });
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
        let origin = self.sheet_origin();
        let st = self.state.borrow();
        if let Some((wx, wy)) = widget_pos
            && let Some(sh) = selection_handle_at(&st, origin, wx, wy)
                .or_else(|| active_shape_handle_at(&st, origin, wx, wy))
                .or_else(|| resize_handle_at(&st, origin, wx, wy))
        {
            let name = match sh {
                SelHandle::Nw | SelHandle::Se => "nwse-resize",
                SelHandle::Ne | SelHandle::Sw => "nesw-resize",
                SelHandle::E | SelHandle::W => "ew-resize",
                SelHandle::N | SelHandle::S => "ns-resize",
            };
            self.drawing_area.set_cursor_from_name(Some(name));
            return;
        }

        if let Some((wx, wy)) = widget_pos {
            let (dx, dy) = widget_to_doc(&st, origin, wx, wy);
            if st.doc.tool == Tool::Select
                && st.doc.selection.as_ref().is_some_and(|s| s.bounds.contains(dx, dy))
            {
                self.drawing_area.set_cursor_from_name(Some("move"));
                return;
            }
            if st
                .doc
                .active_shape
                .as_ref()
                .is_some_and(|s| s.is_editable_box() && s.bounds().contains(dx, dy))
            {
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
        let (style, zoom, color, secondary) = {
            let st = self.state.borrow();
            let color = st
                .active_text
                .as_ref()
                .map(|t| t.color)
                .unwrap_or(st.doc.primary);
            (st.text_style.clone(), st.zoom, color, st.doc.secondary)
        };

        let bg_css = if style.opaque_bg {
            format!(
                "background: {}; background-color: {};",
                secondary.to_hex(),
                secondary.to_hex()
            )
        } else {
            "background: none; background-color: transparent;".to_string()
        };

        let px_size = ((style.size_pt as f64 * 96.0 / 72.0) * zoom).round().max(6.0) as i32;
        let weight = if style.bold { "700" } else { "400" };
        let fstyle = if style.italic { "italic" } else { "normal" };
        let family = style.family.replace('"', "");
        let fg_hex = color.to_hex();
        let css = format!(
            "textview.paint-text-view, textview.paint-text-view > text {{ font-family: \"{family}\"; font-size: {px_size}px; font-weight: {weight}; font-style: {fstyle}; color: {fg_hex}; caret-color: {fg_hex}; {bg_css} }}"
        );
        self.text_css.load_from_string(&css);
        self.text_view.set_justification(match style.align {
            TextAlign::Left => gtk::Justification::Left,
            TextAlign::Center => gtk::Justification::Center,
            TextAlign::Right => gtk::Justification::Right,
        });
        self.apply_text_buffer_tags(&style);
    }

    fn apply_text_buffer_tags(&self, style: &TextStyle) {
        let buf = self.text_view.buffer();
        let table = buf.tag_table();
        let tag = table.lookup("paint-deco").unwrap_or_else(|| {
            let t = gtk::TextTag::new(Some("paint-deco"));
            table.add(&t);
            t
        });
        tag.set_underline(if style.underline {
            pango::Underline::Single
        } else {
            pango::Underline::None
        });
        tag.set_strikethrough(style.strikethrough);
        let start = buf.start_iter();
        let end = buf.end_iter();
        buf.apply_tag(&tag, &start, &end);
    }

    pub fn update_text_overlay_geometry(&self) {
        let (ox, oy) = self.sheet_origin();
        let st = self.state.borrow();
        let Some(at) = &st.active_text else {
            return;
        };
        let x = (ox + at.origin.0 as f64 * st.zoom).round().max(0.0) as i32;
        let y = (oy + at.origin.1 as f64 * st.zoom - TEXT_GRIP_HEIGHT as f64)
            .round()
            .max(0.0) as i32;
        let w = (at.size.0 as f64 * st.zoom).round().max(32.0) as i32;
        let h = (at.size.1 as f64 * st.zoom).round().max(24.0) as i32 + TEXT_GRIP_HEIGHT;
        drop(st);

        self.text_frame.set_margin_start(x);
        self.text_frame.set_margin_top(y);
        self.text_frame.set_size_request(w, h);
    }

    fn setup_text_overlay_gestures(&self, canvas_overlay: &gtk::Overlay) {
        // Attach a single Capture-phase GestureDrag to the FIXED (non-moving) `canvas_overlay`.
        // Because `canvas_overlay` never moves while the text box moves or resizes, `(ox, oy)`
        // stays 100% locked 1:1 to the mouse cursor with zero jitter, AND claiming the sequence
        // prevents `drawing_area` from ever seeing the drag or creating a ghost/duplicate box!
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum TextBoxDrag {
            None,
            Move { orig_x: i32, orig_y: i32 },
            Resize { orig_w: i32, orig_h: i32 },
        }

        let overlay_drag = gtk::GestureDrag::new();
        overlay_drag.set_button(1);
        overlay_drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        let drag_state = Rc::new(Cell::new(TextBoxDrag::None));

        {
            let ws = self.clone();
            let ds = drag_state.clone();
            overlay_drag.connect_drag_begin(move |g, x, y| {
                let (sox, soy) = ws.sheet_origin();
                let st = ws.state.borrow();
                let Some(at) = &st.active_text else {
                    ds.set(TextBoxDrag::None);
                    g.set_state(gtk::EventSequenceState::Denied);
                    return;
                };
                let fx = (sox + at.origin.0 as f64 * st.zoom).round().max(0.0);
                let fy = (soy + at.origin.1 as f64 * st.zoom - TEXT_GRIP_HEIGHT as f64)
                    .round()
                    .max(0.0);
                let fw = (at.size.0 as f64 * st.zoom).round().max(32.0);
                let fh = (at.size.1 as f64 * st.zoom).round().max(24.0) + TEXT_GRIP_HEIGHT as f64;

                // 1. Bottom-right resize handle hit test
                if x >= fx + fw - 14.0
                    && x <= fx + fw + 6.0
                    && y >= fy + fh - 14.0
                    && y <= fy + fh + 6.0
                {
                    ds.set(TextBoxDrag::Resize {
                        orig_w: at.size.0,
                        orig_h: at.size.1,
                    });
                    g.set_state(gtk::EventSequenceState::Claimed);
                    return;
                }

                // 2. Top drag bar OR outer 5px dashed border hit test -> Move
                let in_outer =
                    x >= fx - 4.0 && x <= fx + fw + 4.0 && y >= fy - 4.0 && y <= fy + fh + 4.0;
                let in_text_interior = x > fx + 5.0
                    && x < fx + fw - 5.0
                    && y > fy + TEXT_GRIP_HEIGHT as f64 + 2.0
                    && y < fy + fh - 5.0;
                if in_outer && !in_text_interior {
                    ds.set(TextBoxDrag::Move {
                        orig_x: at.origin.0,
                        orig_y: at.origin.1,
                    });
                    g.set_state(gtk::EventSequenceState::Claimed);
                    return;
                }

                // Inside TextView text area or outside the text box -> let child handle normally
                ds.set(TextBoxDrag::None);
                g.set_state(gtk::EventSequenceState::Denied);
            });
        }

        {
            let ws = self.clone();
            let ds = drag_state.clone();
            overlay_drag.connect_drag_update(move |_, ox, oy| {
                match ds.get() {
                    TextBoxDrag::None => return,
                    TextBoxDrag::Move { orig_x, orig_y } => {
                        let mut st = ws.state.borrow_mut();
                        let zoom = st.zoom;
                        let iw = st.doc.width() as i32;
                        let ih = st.doc.height() as i32;
                        if let Some(at) = &mut st.active_text {
                            let max_x = (iw - 16).max(0);
                            let max_y = (ih - 16).max(0);
                            let nx = (orig_x + (ox / zoom).round() as i32).clamp(0, max_x);
                            let ny = (orig_y + (oy / zoom).round() as i32).clamp(0, max_y);
                            at.origin = (nx, ny);
                        }
                    }
                    TextBoxDrag::Resize { orig_w, orig_h } => {
                        let mut st = ws.state.borrow_mut();
                        let zoom = st.zoom;
                        let iw = st.doc.width() as i32;
                        let ih = st.doc.height() as i32;
                        if let Some(at) = &mut st.active_text {
                            let max_w = (iw - at.origin.0).max(24);
                            let max_h = (ih - at.origin.1).max(20);
                            let nw = (orig_w + (ox / zoom).round() as i32).clamp(24, max_w);
                            let nh = (orig_h + (oy / zoom).round() as i32).clamp(20, max_h);
                            at.size = (nw, nh);
                        }
                    }
                }
                ws.update_text_overlay_geometry();
            });
        }

        {
            let ws = self.clone();
            let ds = drag_state.clone();
            overlay_drag.connect_drag_end(move |_, _, _| {
                if ds.replace(TextBoxDrag::None) != TextBoxDrag::None {
                    ws.text_view.grab_focus();
                }
            });
        }

        {
            let ds = drag_state.clone();
            overlay_drag.connect_cancel(move |_, _| {
                ds.set(TextBoxDrag::None);
            });
        }

        canvas_overlay.add_controller(overlay_drag);

        // Keep underline/strikethrough tags applied and auto-grow height as user types
        let ws_buf = self.clone();
        self.text_view.buffer().connect_changed(move |buf| {
            let style = ws_buf.state.borrow().text_style.clone();
            ws_buf.apply_text_buffer_tags(&style);
            let lines = buf.line_count().max(1);
            let line_h = ((style.size_pt as f64 * 96.0 / 72.0) * 1.45).ceil() as i32;
            let need_h = lines * line_h + 10;
            let mut changed = false;
            {
                let mut st = ws_buf.state.borrow_mut();
                let ih = st.doc.height() as i32;
                if let Some(at) = &mut st.active_text {
                    let max_h = (ih - at.origin.1).max(24);
                    if need_h > at.size.1 && at.size.1 < max_h {
                        at.size.1 = need_h.min(max_h);
                        changed = true;
                    }
                }
            }
            if changed {
                ws_buf.update_text_overlay_geometry();
            }
        });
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

        if let Some(rendered) =
            render_text_layer(&text, at.size, at.color, secondary, &style, antialias)
        {
            let mut st = self.state.borrow_mut();
            st.doc
                .blit_onto_active_layer(&rendered, at.origin.0, at.origin.1);
            st.invalidate_surface();
        }

        self.drawing_area.grab_focus();
        self.drawing_area.queue_draw();
        self.emit_change();
    }

    pub fn has_magnetic_lasso(&self) -> bool {
        self.state.borrow().magnetic_lasso.is_some()
    }

    pub fn magnetic_lasso_cancel(&self) -> bool {
        let had = self.state.borrow_mut().magnetic_lasso.take().is_some();
        if had {
            self.queue_overlay_redraw();
        }
        had
    }

    pub fn magnetic_lasso_undo_anchor(&self) -> bool {
        let changed = {
            let mut st = self.state.borrow_mut();
            if let Some(ml) = &mut st.magnetic_lasso {
                if ml.anchors.len() <= 1 {
                    st.magnetic_lasso = None;
                } else {
                    ml.anchors.pop();
                    ml.segments.pop();
                    let last = *ml.anchors.last().unwrap();
                    ml.live_segment = ml.edge_map.trace_segment(last, ml.cursor);
                    ml.near_start = false;
                }
                true
            } else {
                false
            }
        };
        if changed {
            self.queue_overlay_redraw();
        }
        changed
    }

    pub fn magnetic_lasso_close(&self) -> bool {
        let closed = {
            let mut st = self.state.borrow_mut();
            let Some(ml) = st.magnetic_lasso.take() else {
                return false;
            };
            let mut pts = ml.total_confirmed_points();
            if let (Some(&first), Some(&last)) = (ml.anchors.first(), ml.anchors.last()) {
                // If user only placed 1 anchor and pressed Enter/double-clicked while dragging, include live segment
                if ml.segments.is_empty() && ml.live_segment.len() >= 2 {
                    for &p in &ml.live_segment {
                        if pts.last() != Some(&p) {
                            pts.push(p);
                        }
                    }
                    if let Some(&tip) = ml.live_segment.last() {
                        let closing = ml.edge_map.trace_segment(tip, first);
                        for &p in &closing {
                            if pts.last() != Some(&p) {
                                pts.push(p);
                            }
                        }
                    }
                } else if first != last {
                    let closing = ml.edge_map.trace_segment(last, first);
                    for &p in &closing {
                        if pts.last() != Some(&p) {
                            pts.push(p);
                        }
                    }
                }
            }
            if pts.len() >= 3 {
                st.doc.select_lasso(&pts);
                st.invalidate_surface();
                true
            } else {
                false
            }
        };
        self.queue_overlay_redraw();
        if closed {
            self.emit_change();
        }
        true
    }

    fn setup_drawing(&self) {
        let state = self.state.clone();
        self.drawing_area.set_draw_func(move |area, cr, aw, ah| {
            let mut st = state.borrow_mut();
            let zoom = st.zoom;
            let iw = st.doc.width() as f64;
            let ih = st.doc.height() as f64;
            let (ox, oy) = sheet_origin_for(&st, aw, ah);

            cr.save().ok();
            cr.translate(ox, oy);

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

            // High-contrast selection outline (white under-stroke + blue dashed over-stroke)
            if let Some(sel) = &st.doc.selection
                && !sel.is_empty()
            {
                let rx = sel.bounds.x as f64;
                let ry = sel.bounds.y as f64;
                let rw = sel.bounds.w as f64;
                let rh = sel.bounds.h as f64;
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
                cr.set_line_width(1.4 / zoom);
                cr.set_dash(&[], 0.0);
                cr.rectangle(rx, ry, rw, rh);
                let _ = cr.stroke();
                cr.set_source_rgb(0.16, 0.48, 0.90);
                cr.set_line_width(1.4 / zoom);
                cr.set_dash(&[4.0 / zoom, 3.0 / zoom], 0.0);
                cr.rectangle(rx, ry, rw, rh);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }

            // Staged editable shape dashed bounding box (matches MS Paint editable shapes)
            if let Some(shape) = &st.doc.active_shape
                && shape.is_editable_box()
            {
                let b = shape.bounds();
                let rx = b.x as f64;
                let ry = b.y as f64;
                let rw = b.w.max(1) as f64;
                let rh = b.h.max(1) as f64;
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
                cr.set_line_width(1.4 / zoom);
                cr.set_dash(&[], 0.0);
                cr.rectangle(rx, ry, rw, rh);
                let _ = cr.stroke();
                cr.set_source_rgb(0.16, 0.48, 0.90);
                cr.set_line_width(1.4 / zoom);
                cr.set_dash(&[4.0 / zoom, 3.0 / zoom], 0.0);
                cr.rectangle(rx, ry, rw, rh);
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

            // Selection OR staged-shape resize handles (8 crisp handles in widget space)
            let box_bounds = st
                .doc
                .selection
                .as_ref()
                .filter(|s| !s.is_empty())
                .map(|s| s.bounds)
                .or_else(|| {
                    st.doc
                        .active_shape
                        .as_ref()
                        .filter(|s| s.is_editable_box())
                        .map(|s| s.bounds())
                });
            if let Some(bounds) = box_bounds {
                let sx = bounds.x as f64 * zoom;
                let sy = bounds.y as f64 * zoom;
                let s_w = bounds.w as f64 * zoom;
                let s_h = bounds.h as f64 * zoom;
                let half = HANDLE_SIZE * 0.5;
                for (hx, hy) in [
                    (sx, sy),
                    (sx + s_w * 0.5, sy),
                    (sx + s_w, sy),
                    (sx + s_w, sy + s_h * 0.5),
                    (sx + s_w, sy + s_h),
                    (sx + s_w * 0.5, sy + s_h),
                    (sx, sy + s_h),
                    (sx, sy + s_h * 0.5),
                ] {
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    cr.rectangle(hx - half, hy - half, HANDLE_SIZE, HANDLE_SIZE);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgb(0.16, 0.48, 0.90);
                    cr.set_line_width(1.2);
                    let _ = cr.stroke();
                }
            }

            // Open polygon start-vertex snap ring so the user can clearly see where to close it
            if let Some(shape) = &st.doc.active_shape
                && shape.kind == ShapeKind::Polygon
                && !shape.polygon_closed
                && let Some(&(px0, py0)) = shape.polygon_pts.first()
            {
                let cx = px0 as f64 * zoom;
                let cy = py0 as f64 * zoom;
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.arc(cx, cy, 5.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill_preserve();
                cr.set_source_rgb(0.16, 0.48, 0.90);
                cr.set_line_width(1.5);
                let _ = cr.stroke();
            }

            // Active Magnetic Lasso (Intelligent Scissors) live contour, anchors & close ring
            if let Some(ml) = &st.magnetic_lasso {
                let confirmed = ml.total_confirmed_points();
                if confirmed.len() >= 2 {
                    cr.new_path();
                    cr.move_to(confirmed[0].0 as f64 * zoom, confirmed[0].1 as f64 * zoom);
                    for &(px, py) in &confirmed[1..] {
                        cr.line_to(px as f64 * zoom, py as f64 * zoom);
                    }
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.85);
                    cr.set_line_width(2.6);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    cr.set_line_width(1.4);
                    cr.set_dash(&[4.0, 3.0], 0.0);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                }

                if ml.live_segment.len() >= 2 {
                    cr.new_path();
                    cr.move_to(
                        ml.live_segment[0].0 as f64 * zoom,
                        ml.live_segment[0].1 as f64 * zoom,
                    );
                    for &(px, py) in &ml.live_segment[1..] {
                        cr.line_to(px as f64 * zoom, py as f64 * zoom);
                    }
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.78);
                    cr.set_line_width(2.6);
                    let _ = cr.stroke_preserve();
                    cr.set_source_rgb(0.38, 0.80, 1.0);
                    cr.set_line_width(1.5);
                    let _ = cr.stroke();
                }

                // Anchor fastening squares
                for (idx, &(ax, ay)) in ml.anchors.iter().enumerate() {
                    let sx = ax as f64 * zoom;
                    let sy = ay as f64 * zoom;
                    if idx == 0 && ml.near_start {
                        // Photoshop-style close-loop ring on starting anchor
                        cr.set_source_rgba(0.38, 0.80, 1.0, 0.28);
                        cr.arc(sx, sy, 8.5, 0.0, std::f64::consts::TAU);
                        let _ = cr.fill();
                        cr.set_source_rgb(1.0, 1.0, 1.0);
                        cr.arc(sx, sy, 6.0, 0.0, std::f64::consts::TAU);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgb(0.0, 0.55, 0.95);
                        cr.set_line_width(1.8);
                        let _ = cr.stroke();
                    } else {
                        let s = if idx == 0 { 6.0 } else { 4.6 };
                        cr.set_source_rgb(1.0, 1.0, 1.0);
                        cr.rectangle(sx - s * 0.5, sy - s * 0.5, s, s);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgb(0.0, 0.48, 0.90);
                        cr.set_line_width(1.2);
                        let _ = cr.stroke();
                    }
                }
            }

            // All 8 canvas resize handles (centered cleanly on all 4 corners and 4 edge midpoints)
            let sw = iw * zoom;
            let sh = ih * zoom;
            let half = HANDLE_SIZE * 0.5;
            let dark = is_dark_theme(area);
            for (hx, hy) in [
                (0.0, 0.0),
                (sw * 0.5, 0.0),
                (sw, 0.0),
                (sw, sh * 0.5),
                (sw, sh),
                (sw * 0.5, sh),
                (0.0, sh),
                (0.0, sh * 0.5),
            ] {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.rectangle(hx - half, hy - half, HANDLE_SIZE, HANDLE_SIZE);
                let _ = cr.fill_preserve();
                if dark {
                    cr.set_source_rgb(0.45, 0.55, 0.65);
                } else {
                    cr.set_source_rgb(0.35, 0.42, 0.50);
                }
                cr.set_line_width(1.0);
                let _ = cr.stroke();
            }

            // Live resize preview rectangle (supports expanding/cropping from all 8 handles)
            if let Some(pr) = st.resize_preview {
                let rx = pr.x as f64 * zoom;
                let ry = pr.y as f64 * zoom;
                let rw = pr.w as f64 * zoom;
                let rh = pr.h as f64 * zoom;
                cr.set_source_rgb(0.08, 0.08, 0.08);
                cr.set_line_width(2.5);
                cr.rectangle(rx, ry, rw, rh);
                let _ = cr.stroke();
                cr.set_source_rgb(0.56, 0.78, 1.0);
                cr.set_line_width(1.5);
                cr.set_dash(&[5.0, 4.0], 0.0);
                cr.rectangle(rx, ry, rw, rh);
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
        let da_h = self.drawing_area.clone();
        self.h_ruler.set_draw_func(move |area, cr, w, h| {
            let st = state_h.borrow();
            let (ox, _) = sheet_origin_for(&st, da_h.width(), da_h.height());
            draw_ruler(
                area,
                cr,
                RulerLayout {
                    w,
                    h,
                    vertical: false,
                    zoom: st.zoom,
                    origin: ox - h_adj_c.value(),
                    pointer: st.pointer_doc,
                },
            );
        });

        // Vertical ruler
        let state_v = self.state.clone();
        let v_adj_c = v_adj.clone();
        let da_v = self.drawing_area.clone();
        self.v_ruler.set_draw_func(move |area, cr, w, h| {
            let st = state_v.borrow();
            let (_, oy) = sheet_origin_for(&st, da_v.width(), da_v.height());
            draw_ruler(
                area,
                cr,
                RulerLayout {
                    w,
                    h,
                    vertical: true,
                    zoom: st.zoom,
                    origin: oy - v_adj_c.value(),
                    pointer: st.pointer_doc,
                },
            );
        });
    }

    fn setup_events(&self) {
        // Primary drag/click gesture for Left (1) and Right (3) buttons.
        // Using `GestureDrag` guarantees continuous pointer updates & reliable release
        // even when dragging canvas resize handles or shapes outside the sheet bounds.
        let drag_ctrl = gtk::GestureDrag::new();
        drag_ctrl.set_button(0);
        let drag_start = Rc::new(Cell::new((0.0f64, 0.0f64)));

        let ws_press = self.clone();
        let start_b = drag_start.clone();
        drag_ctrl.connect_drag_begin(move |gesture, x, y| {
            let btn = gesture.current_button();
            if btn != 1 && btn != 3 {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            start_b.set((x, y));
            let shift = gesture
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK);
            ws_press.last_shift.set(shift);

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

            let origin = ws_press.sheet_origin();
            let mut st = ws_press.state.borrow_mut();

            // 0. Right-click context menu on Select tool or inside an active selection (matches Windows 11 Paint)
            if right {
                if st.magnetic_lasso.is_some() {
                    drop(st);
                    ws_press.magnetic_lasso_undo_anchor();
                    return;
                }
                let pt = widget_to_doc(&st, origin, x, y);
                let in_sel = st
                    .doc
                    .selection
                    .as_ref()
                    .is_some_and(|s| !s.is_empty() && s.bounds.contains(pt.0, pt.1));
                if st.doc.tool == Tool::Select || in_sel {
                    drop(st);
                    if let Some(cb) = ws_press.on_context_menu.borrow().as_ref() {
                        cb(x, y);
                    }
                    return;
                }
            }

            // 1. Check active selection resize handles first
            if !right
                && let Some(handle) = selection_handle_at(&st, origin, x, y)
            {
                st.doc.lift_selection();
                if let Some(sel) = &st.doc.selection
                    && let Some(flt) = &sel.floating
                {
                    let orig_bounds = sel.bounds;
                    st.sel_resize_orig = Some((orig_bounds, flt.clone(), sel.mask.clone()));
                    st.drag = DragMode::ResizeSelection { handle };
                    st.start_doc = widget_to_doc(&st, origin, x, y);
                    st.invalidate_surface();
                    drop(st);
                    ws_press
                        .resize_badge
                        .set_text(&format!("{} × {} px", orig_bounds.w, orig_bounds.h));
                    ws_press.resize_badge.set_visible(true);
                    ws_press.queue_overlay_redraw();
                    return;
                }
            }

            // 1b. Check active staged shape resize handles
            if !right
                && let Some(handle) = active_shape_handle_at(&st, origin, x, y)
                && let Some(shape) = st.doc.active_shape.clone()
            {
                let ob = shape.bounds();
                st.shape_edit_orig = Some(shape);
                st.drag = DragMode::ResizeShape { handle };
                st.start_doc = widget_to_doc(&st, origin, x, y);
                drop(st);
                ws_press
                    .resize_badge
                    .set_text(&format!("{} × {} px", ob.w, ob.h));
                ws_press.resize_badge.set_visible(true);
                ws_press.queue_overlay_redraw();
                return;
            }

            // 2. Check all 8 canvas resize handles
            if !right
                && let Some(handle) = resize_handle_at(&st, origin, x, y)
            {
                st.doc.commit_active_shape();
                st.doc.commit_selection();
                let orig_rect = st.doc.rect();
                st.start_doc = widget_to_doc(&st, origin, x, y);
                st.drag = DragMode::ResizeCanvas { handle, orig_rect };
                st.resize_preview = Some(orig_rect);
                drop(st);
                ws_press
                    .resize_badge
                    .set_text(&format!("{} × {} px", orig_rect.w, orig_rect.h));
                ws_press.resize_badge.set_visible(true);
                ws_press.queue_overlay_redraw();
                return;
            }

            let pt = widget_to_doc(&st, origin, x, y);
            if !st.doc.in_bounds(pt.0, pt.1) {
                return;
            }
            st.start_doc = pt;
            st.last_doc = pt;
            st.end_doc = pt;

            match st.doc.tool {
                Tool::Select => {
                    if st.doc.selection_mode == SelectionMode::MagneticLasso {
                        // If a Magnetic Lasso path is already open, click appends anchor or closes loop
                        if st.magnetic_lasso.is_some() {
                            let near_start = st
                                .magnetic_lasso
                                .as_ref()
                                .is_some_and(|ml| ml.near_start);
                            if near_start {
                                drop(st);
                                ws_press.magnetic_lasso_close();
                                return;
                            }
                            if let Some(ml) = &mut st.magnetic_lasso {
                                let raw = (pt.0 as f32, pt.1 as f32);
                                let snapped = ml.edge_map.snap_anchor(raw, 6);
                                let prev = *ml.anchors.last().unwrap();
                                let seg = ml.edge_map.trace_segment(prev, snapped);
                                ml.segments.push(seg);
                                ml.anchors.push(snapped);
                                ml.live_segment.clear();
                                ml.cursor = snapped;
                                ml.near_start = false;
                            }
                            drop(st);
                            ws_press.queue_overlay_redraw();
                            return;
                        }
                    }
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
                        if st.doc.selection_mode == SelectionMode::MagneticLasso {
                            let comp = st.doc.composite();
                            let edge_map = MagneticEdgeMap::from_image(&comp);
                            let start = edge_map.snap_anchor((pt.0 as f32, pt.1 as f32), 7);
                            st.magnetic_lasso = Some(MagneticLassoState {
                                edge_map,
                                anchors: vec![start],
                                segments: Vec::new(),
                                live_segment: Vec::new(),
                                cursor: start,
                                near_start: false,
                            });
                            drop(st);
                            ws_press.queue_overlay_redraw();
                            return;
                        } else if st.doc.selection_mode == SelectionMode::FreeForm {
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
                    let picked = st.doc.sample_composite_pixel(pt.0 as u32, pt.1 as u32);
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
                    let vp_w = ws_press.scroll.width().max(1) as f64;
                    let vp_h = ws_press.scroll.height().max(1) as f64;
                    ws_press.set_zoom_at(next, (pt.0 as f64, pt.1 as f64), (vp_w * 0.5, vp_h * 0.5));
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
                    // If clicking inside a staged editable shape box, drag to move it!
                    if !right
                        && st
                            .doc
                            .active_shape
                            .as_ref()
                            .is_some_and(|s| s.is_editable_box() && s.bounds().contains(pt.0, pt.1))
                    {
                        st.shape_edit_orig = st.doc.active_shape.clone();
                        st.drag = DragMode::MoveShape;
                    } else if kind == ShapeKind::Curve {
                        let in_curve_steps = st
                            .doc
                            .active_shape
                            .as_ref()
                            .is_some_and(|s| s.kind == ShapeKind::Curve && s.curve_stage < 3);
                        if !in_curve_steps {
                            st.doc.commit_active_shape();
                        }
                        st.doc.curve_begin_or_step(pt, right, shift);
                        st.drag = DragMode::CurveStep;
                        st.invalidate_surface();
                    } else if kind == ShapeKind::Polygon {
                        let in_poly = st
                            .doc
                            .active_shape
                            .as_ref()
                            .is_some_and(|s| s.kind == ShapeKind::Polygon && !s.polygon_closed);
                        if !in_poly {
                            st.doc.commit_active_shape();
                        }
                        let closed = st.doc.polygon_begin_or_add(pt, right);
                        st.drag = if closed {
                            DragMode::None
                        } else {
                            DragMode::PolygonStep
                        };
                        st.invalidate_surface();
                    } else {
                        st.doc.commit_active_shape();
                        st.drag = DragMode::Shape { right };
                        st.doc.update_shape_preview(kind, pt, pt, right, shift);
                        st.invalidate_surface();
                    }
                }
            }
            drop(st);
            ws_press.drawing_area.queue_draw();
            ws_press.emit_change();
        });

        let ws_upd = self.clone();
        let start_u = drag_start.clone();
        drag_ctrl.connect_drag_update(move |gesture, ox, oy| {
            let (sx, sy) = start_u.get();
            let x = sx + ox;
            let y = sy + oy;
            let shift = gesture
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK);
            ws_upd.last_shift.set(shift);

            let origin = ws_upd.sheet_origin();
            let mut st = ws_upd.state.borrow_mut();
            let pt = widget_to_doc(&st, origin, x, y);
            st.pointer_doc = Some(pt);

            match st.drag {
                DragMode::None => {
                    drop(st);
                    return;
                }
                DragMode::ResizeSelection { handle } => {
                    if let Some((orig_bounds, orig_flt, orig_mask)) = st.sel_resize_orig.clone() {
                        let new_bounds = compute_resized_selection_bounds(
                            orig_bounds,
                            handle,
                            pt,
                            st.start_doc,
                            shift,
                        );
                        let nw = new_bounds.w.max(1) as u32;
                        let nh = new_bounds.h.max(1) as u32;
                        if (nw as usize).saturating_mul(nh as usize) <= MAX_PIXELS
                            && let Ok(scaled) = orig_flt.resize_scaled(nw, nh)
                        {
                            let new_mask = orig_mask.as_ref().map(|om| {
                                let ow = orig_bounds.w.max(1) as usize;
                                let oh = orig_bounds.h.max(1) as usize;
                                let mut nm = vec![0u8; (nw as usize) * (nh as usize)];
                                for my in 0..(nh as usize) {
                                    let sy = ((my as f32 + 0.5) * oh as f32 / nh as f32)
                                        .floor()
                                        .clamp(0.0, (oh - 1) as f32)
                                        as usize;
                                    for mx in 0..(nw as usize) {
                                        let sx = ((mx as f32 + 0.5) * ow as f32 / nw as f32)
                                            .floor()
                                            .clamp(0.0, (ow - 1) as f32)
                                            as usize;
                                        nm[my * nw as usize + mx] = om[sy * ow + sx];
                                    }
                                }
                                nm
                            });
                            if let Some(sel) = &mut st.doc.selection {
                                sel.bounds = new_bounds;
                                sel.floating = Some(scaled);
                                sel.mask = new_mask;
                                st.doc.dirty = true;
                                st.invalidate_surface();
                            }
                            ws_upd
                                .resize_badge
                                .set_text(&format!("{nw} × {nh} px"));
                        }
                    }
                    st.last_doc = pt;
                }
                DragMode::ResizeCanvas { handle, orig_rect } => {
                    let next_rect = compute_resized_selection_bounds(
                        orig_rect,
                        handle,
                        pt,
                        st.start_doc,
                        shift,
                    );
                    let nw = next_rect.w.max(1) as u32;
                    let nh = next_rect.h.max(1) as u32;
                    if (nw as usize).saturating_mul(nh as usize) <= MAX_PIXELS {
                        st.resize_preview = Some(next_rect);
                        ws_upd.resize_badge.set_text(&format!("{nw} × {nh} px"));
                        let req_w = (nw.max(orig_rect.w as u32) as f64 * st.zoom).round() as i32
                            + (MARGIN * 2.0) as i32
                            + 24;
                        let req_h = (nh.max(orig_rect.h as u32) as f64 * st.zoom).round() as i32
                            + (MARGIN * 2.0) as i32
                            + 24;
                        drop(st);
                        if req_w > ws_upd.drawing_area.content_width() {
                            ws_upd.drawing_area.set_content_width(req_w);
                        }
                        if req_h > ws_upd.drawing_area.content_height() {
                            ws_upd.drawing_area.set_content_height(req_h);
                        }
                        ws_upd.queue_overlay_redraw();
                        if let Some(cb) = ws_upd.on_pointer.borrow().as_ref() {
                            cb(Some(pt));
                        }
                        return;
                    }
                    drop(st);
                    ws_upd.queue_overlay_redraw();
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
                DragMode::CurveStep => {
                    st.doc.curve_drag(pt, shift);
                    st.invalidate_surface();
                    st.last_doc = pt;
                }
                DragMode::PolygonStep => {
                    st.doc.polygon_drag(pt);
                    st.invalidate_surface();
                    st.last_doc = pt;
                }
                DragMode::MoveShape => {
                    let dx = pt.0 - st.start_doc.0;
                    let dy = pt.1 - st.start_doc.1;
                    if let Some(orig) = st.shape_edit_orig.clone() {
                        let mut moved = orig;
                        moved.translate(dx, dy);
                        st.doc.active_shape = Some(moved);
                        st.doc.refresh_active_shape();
                        st.invalidate_surface();
                    }
                    st.last_doc = pt;
                }
                DragMode::ResizeShape { handle } => {
                    if let Some(orig) = st.shape_edit_orig.clone() {
                        let new_bounds = compute_resized_selection_bounds(
                            orig.bounds(),
                            handle,
                            pt,
                            st.start_doc,
                            shift,
                        );
                        let mut resized = orig.clone();
                        resized.resize_from(&orig, new_bounds);
                        st.doc.active_shape = Some(resized);
                        st.doc.refresh_active_shape();
                        st.invalidate_surface();
                        ws_upd
                            .resize_badge
                            .set_text(&format!("{} × {} px", new_bounds.w, new_bounds.h));
                    }
                    st.last_doc = pt;
                }
                DragMode::SelectRect => {
                    let start = st.start_doc;
                    let r = Rect::from_points(start.0, start.1, pt.0, pt.1);
                    if let Some(clipped) = r.intersect(st.doc.rect()) {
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
            ws_upd.queue_overlay_redraw();
            if let Some(cb) = ws_upd.on_pointer.borrow().as_ref() {
                cb(Some(pt));
            }
        });

        let ws_rel = self.clone();
        let start_e = drag_start.clone();
        drag_ctrl.connect_drag_end(move |_gesture, ox, oy| {
            let (sx, sy) = start_e.get();
            let x = sx + ox;
            let y = sy + oy;
            let mut st = ws_rel.state.borrow_mut();
            let drag = st.drag;
            st.drag = DragMode::None;
            match drag {
                DragMode::None => return,
                DragMode::Stroke { .. } => {
                    st.doc.end_stroke();
                }
                DragMode::Shape { .. } => {
                    // Keep the shape staged in `doc.active_shape` so the user can move, resize,
                    // or restyle (color/width/outline/fill/opacity/hardness) live before committing!
                    // Only discard if it was a zero-size stray click.
                    let tiny = st
                        .doc
                        .active_shape
                        .as_ref()
                        .is_some_and(|s| s.start == s.end);
                    if tiny {
                        st.doc.cancel_active_shape();
                    }
                    st.invalidate_surface();
                }
                DragMode::CurveStep => {
                    st.doc.curve_release();
                    st.invalidate_surface();
                }
                DragMode::PolygonStep => {
                    st.invalidate_surface();
                }
                DragMode::MoveShape => {
                    st.shape_edit_orig = None;
                }
                DragMode::ResizeShape { .. } => {
                    st.shape_edit_orig = None;
                    ws_rel.resize_badge.set_visible(false);
                }
                DragMode::SelectLasso => {
                    let pts = std::mem::take(&mut st.lasso_pts);
                    st.doc.select_lasso(&pts);
                }
                DragMode::ResizeCanvas { orig_rect, .. } => {
                    let preview = st.resize_preview.take();
                    ws_rel.resize_badge.set_visible(false);
                    if let Some(next_rect) = preview
                        && next_rect != orig_rect
                    {
                        let _ = st.doc.resize_canvas_rect(next_rect);
                        st.invalidate_surface();
                    }
                }
                DragMode::TextRect => {
                    let origin = sheet_origin_for(
                        &st,
                        ws_rel.drawing_area.width(),
                        ws_rel.drawing_area.height(),
                    );
                    let start = st.start_doc;
                    let end = widget_to_doc(&st, origin, x, y);
                    drop(st);
                    ws_rel.begin_text_box(start, end);
                    return;
                }
                DragMode::ResizeSelection { .. } => {
                    st.sel_resize_orig = None;
                    ws_rel.resize_badge.set_visible(false);
                }
                DragMode::SelectRect => {
                    // Single click without dragging deselects cleanly instead of creating a 1x1 box
                    if st
                        .doc
                        .selection
                        .as_ref()
                        .is_some_and(|s| s.bounds.w <= 1 && s.bounds.h <= 1)
                    {
                        st.doc.selection = None;
                    }
                }
                DragMode::MoveSelection { .. } => {}
            }
            drop(st);
            ws_rel.sync_canvas_size();
            ws_rel.drawing_area.queue_draw();
            ws_rel.emit_change();
        });

        let ws_cancel = self.clone();
        drag_ctrl.connect_cancel(move |_, _| {
            let mut st = ws_cancel.state.borrow_mut();
            let prev = st.drag;
            st.drag = DragMode::None;
            st.resize_preview = None;
            st.sel_resize_orig = None;
            st.lasso_pts.clear();
            if matches!(prev, DragMode::Stroke { .. }) {
                st.doc.end_stroke();
            } else if matches!(prev, DragMode::Shape { .. }) {
                st.doc.commit_shape_preview();
                st.invalidate_surface();
            }
            drop(st);
            ws_cancel.resize_badge.set_visible(false);
            ws_cancel.sync_canvas_size();
            ws_cancel.queue_overlay_redraw();
        });

        self.drawing_area.add_controller(drag_ctrl);

        // Double-click closes an open multi-click Polygon or Magnetic Lasso cleanly
        let dbl_click = gtk::GestureClick::new();
        dbl_click.set_button(1);
        let ws_dbl = self.clone();
        dbl_click.connect_pressed(move |_, n_press, _, _| {
            if n_press == 2 {
                if ws_dbl.has_magnetic_lasso() {
                    ws_dbl.magnetic_lasso_close();
                    return;
                }
                let closed = {
                    let mut st = ws_dbl.state.borrow_mut();
                    if st
                        .doc
                        .active_shape
                        .as_ref()
                        .is_some_and(|s| s.kind == ShapeKind::Polygon && !s.polygon_closed)
                    {
                        st.doc.polygon_close();
                        st.invalidate_surface();
                        true
                    } else {
                        false
                    }
                };
                if closed {
                    ws_dbl.queue_overlay_redraw();
                    ws_dbl.emit_change();
                }
            }
        });
        self.drawing_area.add_controller(dbl_click);

        // Hover pointer motion (cursor shape, ruler crosshairs, statusbar coords, live Magnetic Lasso)
        let motion = gtk::EventControllerMotion::new();
        let ws_move = self.clone();
        motion.connect_motion(move |ctrl, x, y| {
            let shift = ctrl
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK);
            ws_move.last_shift.set(shift);

            if ws_move.state.borrow().drag != DragMode::None {
                return;
            }
            ws_move.last_hover_widget.set((x, y));
            ws_move.update_cursor(Some((x, y)));

            let origin = ws_move.sheet_origin();
            let mut st = ws_move.state.borrow_mut();
            let pt = widget_to_doc(&st, origin, x, y);
            st.pointer_doc = Some(pt);

            let mut need_overlay = false;
            let zoom = st.zoom;
            if let Some(ml) = &mut st.magnetic_lasso {
                let raw = (pt.0 as f32, pt.1 as f32);
                ml.cursor = raw;
                let first = ml.anchors[0];
                let last = *ml.anchors.last().unwrap();
                let close_radius = (11.0 / zoom as f32).clamp(5.0, 22.0);
                let dist_to_start = (raw.0 - first.0).hypot(raw.1 - first.1);
                let can_close = ml.anchors.len() >= 3
                    || (ml.anchors.len() == 2 && (last.0 - first.0).hypot(last.1 - first.1) >= 14.0);
                if can_close && dist_to_start <= close_radius {
                    ml.near_start = true;
                    ml.live_segment = ml.edge_map.trace_segment(last, first);
                } else {
                    ml.near_start = false;
                    let target = ml.edge_map.snap_anchor(raw, 5);
                    let live = ml.edge_map.trace_segment(last, target);
                    // Photoshop-style auto-fastening: drop an intermediate anchor smoothly on long sweeps
                    let auto_span = (62.0 / zoom.clamp(0.5, 2.5) as f32).clamp(30.0, 96.0);
                    let seg_len: f32 = live
                        .windows(2)
                        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
                        .sum();
                    if seg_len >= auto_span && live.len() >= 6 {
                        let split = (live.len() * 3) / 4;
                        let anchor_pt = live[split];
                        ml.segments.push(live[..=split].to_vec());
                        ml.anchors.push(anchor_pt);
                        ml.live_segment = ml.edge_map.trace_segment(anchor_pt, target);
                    } else {
                        ml.live_segment = live;
                    }
                }
                need_overlay = true;
            }
            drop(st);
            if need_overlay {
                ws_move.queue_overlay_redraw();
            }
            ws_move.h_ruler.queue_draw();
            ws_move.v_ruler.queue_draw();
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
            let (doc_anchor, vp_anchor) = {
                let (wx, wy) = ws_scroll.last_hover_widget.get();
                let (sox, soy) = ws_scroll.sheet_origin();
                let st = ws_scroll.state.borrow();
                let doc_pt = ((wx - sox) / st.zoom, (wy - soy) / st.zoom);
                let vp_x = (wx - ws_scroll.scroll.hadjustment().value())
                    .clamp(0.0, ws_scroll.scroll.width().max(1) as f64);
                let vp_y = (wy - ws_scroll.scroll.vadjustment().value())
                    .clamp(0.0, ws_scroll.scroll.height().max(1) as f64);
                (doc_pt, (vp_x, vp_y))
            };
            ws_scroll.set_zoom_at(next, doc_anchor, vp_anchor);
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

fn sheet_origin_for(st: &CanvasState, da_w: i32, da_h: i32) -> (f64, f64) {
    if !st.center_canvas {
        return (MARGIN, MARGIN);
    }
    let sw = st.doc.width() as f64 * st.zoom;
    let sh = st.doc.height() as f64 * st.zoom;
    let ox = ((da_w as f64 - sw) * 0.5).floor().max(MARGIN);
    let oy = ((da_h as f64 - sh) * 0.5).floor().max(MARGIN);
    (ox, oy)
}

fn widget_to_doc(st: &CanvasState, origin: (f64, f64), wx: f64, wy: f64) -> (i32, i32) {
    (
        ((wx - origin.0) / st.zoom).floor() as i32,
        ((wy - origin.1) / st.zoom).floor() as i32,
    )
}

fn active_shape_handle_at(
    st: &CanvasState,
    origin: (f64, f64),
    wx: f64,
    wy: f64,
) -> Option<SelHandle> {
    let shape = st.doc.active_shape.as_ref()?;
    if !shape.is_editable_box() {
        return None;
    }
    bounds_handle_at(shape.bounds(), st.zoom, origin, wx, wy)
}

fn selection_handle_at(
    st: &CanvasState,
    origin: (f64, f64),
    wx: f64,
    wy: f64,
) -> Option<SelHandle> {
    let sel = st.doc.selection.as_ref()?;
    if sel.is_empty() {
        return None;
    }
    bounds_handle_at(sel.bounds, st.zoom, origin, wx, wy)
}

fn bounds_handle_at(
    bounds: Rect,
    zoom: f64,
    origin: (f64, f64),
    wx: f64,
    wy: f64,
) -> Option<SelHandle> {
    let sx = origin.0 + bounds.x as f64 * zoom;
    let sy = origin.1 + bounds.y as f64 * zoom;
    let sw = bounds.w as f64 * zoom;
    let sh = bounds.h as f64 * zoom;
    let tol = 7.0;
    let pts = [
        (sx, sy, SelHandle::Nw),
        (sx + sw, sy, SelHandle::Ne),
        (sx + sw, sy + sh, SelHandle::Se),
        (sx, sy + sh, SelHandle::Sw),
        (sx + sw * 0.5, sy, SelHandle::N),
        (sx + sw, sy + sh * 0.5, SelHandle::E),
        (sx + sw * 0.5, sy + sh, SelHandle::S),
        (sx, sy + sh * 0.5, SelHandle::W),
    ];
    for (hx, hy, handle) in pts {
        if (wx - hx).abs() <= tol && (wy - hy).abs() <= tol {
            return Some(handle);
        }
    }
    None
}

fn compute_resized_selection_bounds(
    orig: Rect,
    handle: SelHandle,
    cur: (i32, i32),
    start: (i32, i32),
    keep_aspect: bool,
) -> Rect {
    let dx = cur.0 - start.0;
    let dy = cur.1 - start.1;
    let mut left = orig.x;
    let mut top = orig.y;
    let mut right = orig.right();
    let mut bottom = orig.bottom();

    match handle {
        SelHandle::Nw => {
            left = (orig.x + dx).min(right - 1);
            top = (orig.y + dy).min(bottom - 1);
        }
        SelHandle::N => {
            top = (orig.y + dy).min(bottom - 1);
        }
        SelHandle::Ne => {
            right = (orig.right() + dx).max(left + 1);
            top = (orig.y + dy).min(bottom - 1);
        }
        SelHandle::E => {
            right = (orig.right() + dx).max(left + 1);
        }
        SelHandle::Se => {
            right = (orig.right() + dx).max(left + 1);
            bottom = (orig.bottom() + dy).max(top + 1);
        }
        SelHandle::S => {
            bottom = (orig.bottom() + dy).max(top + 1);
        }
        SelHandle::Sw => {
            left = (orig.x + dx).min(right - 1);
            bottom = (orig.bottom() + dy).max(top + 1);
        }
        SelHandle::W => {
            left = (orig.x + dx).min(right - 1);
        }
    }

    let mut w = (right - left).max(1);
    let mut h = (bottom - top).max(1);
    if keep_aspect
        && matches!(
            handle,
            SelHandle::Nw | SelHandle::Ne | SelHandle::Se | SelHandle::Sw
        )
    {
        let ratio = orig.w.max(1) as f64 / orig.h.max(1) as f64;
        if (w as f64 / orig.w.max(1) as f64) >= (h as f64 / orig.h.max(1) as f64) {
            h = ((w as f64 / ratio).round() as i32).max(1);
        } else {
            w = ((h as f64 * ratio).round() as i32).max(1);
        }
        if matches!(handle, SelHandle::Nw | SelHandle::Sw) {
            left = right - w;
        }
        if matches!(handle, SelHandle::Nw | SelHandle::Ne) {
            top = bottom - h;
        }
    }
    Rect::new(left, top, w, h)
}

fn resize_handle_at(
    st: &CanvasState,
    origin: (f64, f64),
    wx: f64,
    wy: f64,
) -> Option<SelHandle> {
    bounds_handle_at(st.doc.rect(), st.zoom, origin, wx, wy)
}

struct RulerLayout {
    w: i32,
    h: i32,
    vertical: bool,
    zoom: f64,
    origin: f64,
    pointer: Option<(i32, i32)>,
}

fn draw_ruler(area: &gtk::DrawingArea, cr: &Context, layout: RulerLayout) {
    let RulerLayout {
        w,
        h,
        vertical,
        zoom,
        origin,
        pointer,
    } = layout;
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
        layout.set_alignment(match style.align {
            TextAlign::Left => pango::Alignment::Left,
            TextAlign::Center => pango::Alignment::Center,
            TextAlign::Right => pango::Alignment::Right,
        });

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
