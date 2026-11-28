use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, StrokeDash, Transform,
};

use crate::brushes::{feather_premultiplied, media_texture_factor};
use crate::color::Rgba;
use crate::image_buf::ImageBuffer;
use crate::selection::Rect;
use crate::tools::{FillStyle, MediaTexture, OutlineStyle, ShapeKind};

#[derive(Debug, Clone, Copy)]
pub struct ShapeParams {
    pub kind: ShapeKind,
    pub start: (i32, i32),
    pub end: (i32, i32),
    pub shift: bool,
    pub outline_style: OutlineStyle,
    pub fill_style: FillStyle,
    pub outline_color: Rgba,
    pub fill_color: Rgba,
    pub stroke_width: u32,
    pub hardness: u8,
    pub opacity: u8,
    pub antialias: bool,
}

/// Applies Shift aspect/angle constraint for shape drag endpoints.
pub fn apply_shift_constrain(
    kind: ShapeKind,
    a: (i32, i32),
    b: (i32, i32),
    shift: bool,
) -> ((i32, i32), (i32, i32)) {
    if !shift {
        return (a, b);
    }
    let dx = (b.0 - a.0) as f32;
    let dy = (b.1 - a.1) as f32;
    if matches!(kind, ShapeKind::Line | ShapeKind::Curve) {
        let radius = dx.hypot(dy);
        let angle = (dy.atan2(dx) / FRAC_PI_4).round() * FRAC_PI_4;
        let nb = (
            a.0 + (radius * angle.cos()).round() as i32,
            a.1 + (radius * angle.sin()).round() as i32,
        );
        (a, nb)
    } else {
        let length = (b.0 - a.0).abs().max((b.1 - a.1).abs());
        let nb = (
            a.0 + if b.0 >= a.0 { length } else { -length },
            a.1 + if b.1 >= a.1 { length } else { -length },
        );
        (a, nb)
    }
}

/// Renders a standard shape onto a local RGBA buffer and returns `(offset_x, offset_y, layer)`.
/// This allows non-destructive live preview & restyling without copying the whole canvas.
pub fn render_shape_layer(
    canvas_rect: Rect,
    params: ShapeParams,
) -> Option<(i32, i32, ImageBuffer)> {
    let (a, b) = apply_shift_constrain(params.kind, params.start, params.end, params.shift);
    let left = a.0.min(b.0) as f32;
    let top = a.1.min(b.1) as f32;
    let right = a.0.max(b.0) as f32;
    let bottom = a.1.max(b.1) as f32;
    let rw = right - left;
    let rh = bottom - top;

    let extra_y = if params.kind == ShapeKind::Curve {
        (rh * 0.7).ceil() as i32 + 18
    } else {
        0
    };

    let raw_bounds = Rect::from_points(
        left.floor() as i32,
        top.floor() as i32 - extra_y,
        right.ceil() as i32,
        bottom.ceil() as i32 + extra_y,
    );

    let (path, fill_rule) = build_shape_path(params.kind, a, b, left, top, rw, rh)?;
    let allow_fill = !matches!(params.kind, ShapeKind::Line | ShapeKind::Curve);
    render_path_layer(canvas_rect, raw_bounds, &path, fill_rule, allow_fill, params)
}

/// Renders an explicit MS Paint 3-step cubic Bezier curve (`p0 -> c1, c2 -> p1`).
pub fn render_bezier_curve_layer(
    canvas_rect: Rect,
    p0: (i32, i32),
    c1: (i32, i32),
    c2: (i32, i32),
    p1: (i32, i32),
    params: ShapeParams,
) -> Option<(i32, i32, ImageBuffer)> {
    let mut pb = PathBuilder::new();
    pb.move_to(p0.0 as f32, p0.1 as f32);
    pb.cubic_to(
        c1.0 as f32,
        c1.1 as f32,
        c2.0 as f32,
        c2.1 as f32,
        p1.0 as f32,
        p1.1 as f32,
    );
    let path = pb.finish()?;

    let min_x = p0.0.min(c1.0).min(c2.0).min(p1.0);
    let max_x = p0.0.max(c1.0).max(c2.0).max(p1.0);
    let min_y = p0.1.min(c1.1).min(c2.1).min(p1.1);
    let max_y = p0.1.max(c1.1).max(c2.1).max(p1.1);
    let raw_bounds = Rect::from_points(min_x, min_y, max_x, max_y);

    render_path_layer(canvas_rect, raw_bounds, &path, FillRule::EvenOdd, false, params)
}

/// Renders an MS Paint multi-click polygon (open polyline while adding vertices, closed when done).
pub fn render_polygon_layer(
    canvas_rect: Rect,
    points: &[(i32, i32)],
    closed: bool,
    params: ShapeParams,
) -> Option<(i32, i32, ImageBuffer)> {
    if points.len() < 2 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(points[0].0 as f32, points[0].1 as f32);
    let mut min_x = points[0].0;
    let mut max_x = points[0].0;
    let mut min_y = points[0].1;
    let mut max_y = points[0].1;
    for &(x, y) in &points[1..] {
        pb.line_to(x as f32, y as f32);
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    if closed && points.len() >= 3 {
        pb.close();
    }
    let path = pb.finish()?;
    let raw_bounds = Rect::from_points(min_x, min_y, max_x, max_y);

    render_path_layer(
        canvas_rect,
        raw_bounds,
        &path,
        FillRule::EvenOdd,
        closed && points.len() >= 3,
        params,
    )
}

fn render_path_layer(
    canvas_rect: Rect,
    path_bounds: Rect,
    path: &Path,
    fill_rule: FillRule,
    allow_fill: bool,
    params: ShapeParams,
) -> Option<(i32, i32, ImageBuffer)> {
    let width = params.stroke_width.clamp(1, 200) as f32;
    let hardness = params.hardness.min(100) as f32;
    let sigma = width * 0.5 * (1.0 - hardness / 100.0);
    let margin = (width / 2.0 + 3.0 * sigma + 4.0).ceil() as i32;

    let raw_bounds = Rect::new(
        path_bounds.x - margin,
        path_bounds.y - margin,
        path_bounds.w + margin * 2,
        path_bounds.h + margin * 2,
    );

    // Clip against an expanded canvas rect so feathered shapes extending outside the canvas
    // don't produce an artificial faded edge along the canvas boundary.
    let expanded_canvas = Rect::new(
        canvas_rect.x - margin,
        canvas_rect.y - margin,
        canvas_rect.w + margin * 2,
        canvas_rect.h + margin * 2,
    );
    let region = raw_bounds.intersect(expanded_canvas)?;
    if region.w <= 0 || region.h <= 0 {
        return None;
    }

    let w_u = region.w as u32;
    let h_u = region.h as u32;
    let transform = Transform::from_translate(-region.x as f32, -region.y as f32);

    let opacity_scale = params.opacity.clamp(1, 100) as f32 / 100.0;
    let scale_alpha = |c: Rgba| -> Rgba {
        Rgba::new(
            c.r,
            c.g,
            c.b,
            ((c.a as f32) * opacity_scale).round().clamp(0.0, 255.0) as u8,
        )
    };

    let do_fill = allow_fill && params.fill_style.is_filled();
    let do_stroke = params.outline_style != OutlineStyle::None;
    let fill_tex = params.fill_style.texture();
    let stroke_tex = params.outline_style.texture();

    let mut layer = if fill_tex.is_none() && stroke_tex.is_none() {
        // Fast single-pixmap path for untextured shapes
        let mut pixmap = Pixmap::new(w_u, h_u)?;
        if do_fill {
            let mut paint = Paint::default();
            paint.set_color(scale_alpha(params.fill_color).to_skia());
            paint.anti_alias = params.antialias;
            pixmap.fill_path(path, &paint, fill_rule, transform, None);
        }
        if do_stroke {
            stroke_path_with_style(&mut pixmap, path, transform, params, scale_alpha(params.outline_color));
        }
        ImageBuffer::from_skia_pixmap(&pixmap)
    } else {
        // Separate fill & outline passes so each can receive its own artistic MediaTexture
        let mut out = ImageBuffer::blank(w_u, h_u, Rgba::TRANSPARENT);
        if do_fill {
            let mut fill_pm = Pixmap::new(w_u, h_u)?;
            let mut paint = Paint::default();
            paint.set_color(scale_alpha(params.fill_color).to_skia());
            paint.anti_alias = params.antialias;
            fill_pm.fill_path(path, &paint, fill_rule, transform, None);
            let mut fill_buf = ImageBuffer::from_skia_pixmap(&fill_pm);
            if let Some(tex) = fill_tex {
                apply_media_texture(&mut fill_buf, region.x, region.y, tex);
            }
            out.blit_over(&fill_buf, 0, 0);
        }
        if do_stroke {
            let mut stroke_pm = Pixmap::new(w_u, h_u)?;
            stroke_path_with_style(
                &mut stroke_pm,
                path,
                transform,
                params,
                scale_alpha(params.outline_color),
            );
            let mut stroke_buf = ImageBuffer::from_skia_pixmap(&stroke_pm);
            if let Some(tex) = stroke_tex {
                apply_media_texture(&mut stroke_buf, region.x, region.y, tex);
            }
            out.blit_over(&stroke_buf, 0, 0);
        }
        out
    };

    if sigma > 0.01 {
        layer = feather_premultiplied(&layer, sigma);
    }

    Some((region.x, region.y, layer))
}

fn stroke_path_with_style(
    pixmap: &mut Pixmap,
    path: &Path,
    transform: Transform,
    params: ShapeParams,
    color: Rgba,
) {
    let width = params.stroke_width.clamp(1, 200) as f32;
    let mut paint = Paint::default();
    paint.set_color(color.to_skia());
    paint.anti_alias = params.antialias;

    let mut stroke = Stroke {
        width,
        line_cap: if params.kind == ShapeKind::Line {
            LineCap::Square
        } else {
            LineCap::Butt
        },
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    let unit = width.max(1.0);
    stroke.dash = match params.outline_style {
        OutlineStyle::Dot => StrokeDash::new(vec![unit, unit * 2.0], 0.0),
        OutlineStyle::Dash => StrokeDash::new(vec![unit * 4.0, unit * 2.0], 0.0),
        OutlineStyle::DashDot => {
            StrokeDash::new(vec![unit * 4.0, unit * 2.0, unit, unit * 2.0], 0.0)
        }
        _ => None,
    };

    pixmap.stroke_path(path, &paint, &stroke, transform, None);
}

fn apply_media_texture(buf: &mut ImageBuffer, offset_x: i32, offset_y: i32, tex: MediaTexture) {
    let w = buf.width() as usize;
    let h = buf.height() as usize;
    let data = buf.data_mut();
    for y in 0..h {
        let py = offset_y + y as i32;
        let row = y * w * 4;
        for x in 0..w {
            let idx = row + x * 4;
            let a = data[idx + 3];
            if a == 0 {
                continue;
            }
            let factor = media_texture_factor(tex, offset_x + x as i32, py);
            data[idx + 3] = ((a as f32) * factor).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn build_shape_path(
    kind: ShapeKind,
    a: (i32, i32),
    b: (i32, i32),
    l: f32,
    t: f32,
    w: f32,
    h: f32,
) -> Option<(Path, FillRule)> {
    let mut pb = PathBuilder::new();
    let r = l + w;
    let bt = t + h;
    let cx = l + w * 0.5;
    let cy = t + h * 0.5;
    let fill_rule = FillRule::EvenOdd;

    match kind {
        ShapeKind::Line => {
            pb.move_to(a.0 as f32, a.1 as f32);
            pb.line_to(b.0 as f32, b.1 as f32);
        }
        ShapeKind::Curve => {
            let dx = (b.0 - a.0) as f32;
            let dy = (b.1 - a.1) as f32;
            pb.move_to(a.0 as f32, a.1 as f32);
            pb.cubic_to(
                a.0 as f32 + dx * 0.3,
                a.1 as f32 - dy.abs().max(24.0) * 0.65,
                b.0 as f32 - dx * 0.3,
                b.1 as f32 + dy.abs().max(24.0) * 0.65,
                b.0 as f32,
                b.1 as f32,
            );
        }
        ShapeKind::Rectangle => {
            if let Some(rect) = tiny_skia::Rect::from_xywh(l, t, w.max(0.5), h.max(0.5)) {
                pb.push_rect(rect);
            }
        }
        ShapeKind::RoundedRect => {
            push_rounded_rect(&mut pb, l, t, w.max(0.5), h.max(0.5), 12.0);
        }
        ShapeKind::Ellipse => {
            if let Some(rect) = tiny_skia::Rect::from_xywh(l, t, w.max(0.5), h.max(0.5)) {
                pb.push_oval(rect);
            }
        }
        ShapeKind::Triangle => {
            push_polygon(&mut pb, &[(cx, t), (r, bt), (l, bt)]);
        }
        ShapeKind::RightTriangle => {
            push_polygon(&mut pb, &[(l, t), (r, bt), (l, bt)]);
        }
        ShapeKind::Trapezoid => {
            push_polygon(
                &mut pb,
                &[(l + w * 0.25, t), (r - w * 0.25, t), (r, bt), (l, bt)],
            );
        }
        ShapeKind::Diamond => {
            push_polygon(&mut pb, &[(cx, t), (r, cy), (cx, bt), (l, cy)]);
        }
        ShapeKind::Pentagon
        | ShapeKind::Hexagon
        | ShapeKind::Star4
        | ShapeKind::Star5
        | ShapeKind::Star6 => {
            let (n, star) = match kind {
                ShapeKind::Pentagon => (5, false),
                ShapeKind::Hexagon => (6, false),
                ShapeKind::Star4 => (8, true),
                ShapeKind::Star5 => (10, true),
                ShapeKind::Star6 => (12, true),
                _ => unreachable!(),
            };
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let theta = -FRAC_PI_2 + (i as f32) * TAU / (n as f32);
                let rad = if star && i % 2 == 1 { 0.42 } else { 1.0 };
                pts.push((
                    cx + theta.cos() * (w * 0.5) * rad,
                    cy + theta.sin() * (h * 0.5) * rad,
                ));
            }
            push_polygon(&mut pb, &pts);
        }
        ShapeKind::Polygon => {
            push_polygon(
                &mut pb,
                &[
                    (l + w * 0.25, t),
                    (r - w * 0.2, t),
                    (r - w * 0.4, cy),
                    (r, cy),
                    (r, bt),
                    (l, bt),
                ],
            );
        }
        ShapeKind::ArrowRight
        | ShapeKind::ArrowLeft
        | ShapeKind::ArrowUp
        | ShapeKind::ArrowDown => {
            let pts = match kind {
                ShapeKind::ArrowRight => [
                    (l, t + h * 0.3),
                    (l + w * 0.6, t + h * 0.3),
                    (l + w * 0.6, t),
                    (r, cy),
                    (l + w * 0.6, bt),
                    (l + w * 0.6, t + h * 0.7),
                    (l, t + h * 0.7),
                ],
                ShapeKind::ArrowLeft => [
                    (r, t + h * 0.3),
                    (r - w * 0.6, t + h * 0.3),
                    (r - w * 0.6, t),
                    (l, cy),
                    (r - w * 0.6, bt),
                    (r - w * 0.6, t + h * 0.7),
                    (r, t + h * 0.7),
                ],
                ShapeKind::ArrowUp => [
                    (l + w * 0.3, bt),
                    (l + w * 0.3, bt - h * 0.6),
                    (l, bt - h * 0.6),
                    (cx, t),
                    (r, bt - h * 0.6),
                    (l + w * 0.7, bt - h * 0.6),
                    (l + w * 0.7, bt),
                ],
                ShapeKind::ArrowDown => [
                    (l + w * 0.3, t),
                    (l + w * 0.3, t + h * 0.6),
                    (l, t + h * 0.6),
                    (cx, bt),
                    (r, t + h * 0.6),
                    (l + w * 0.7, t + h * 0.6),
                    (l + w * 0.7, t),
                ],
                _ => unreachable!(),
            };
            push_polygon(&mut pb, &pts);
        }
        ShapeKind::Speech => {
            let bh = h * 0.75;
            let body_bt = t + bh;
            let rx = 4.0f32.min(w * 0.25).min(bh * 0.25);
            pb.move_to(l + rx, t);
            pb.line_to(r - rx, t);
            pb.quad_to(r, t, r, t + rx);
            pb.line_to(r, body_bt - rx);
            pb.quad_to(r, body_bt, r - rx, body_bt);
            pb.line_to(l + w * 0.45, body_bt);
            pb.line_to(l + w * 0.2, bt);
            pb.line_to(l + w * 0.25, body_bt);
            pb.line_to(l + rx, body_bt);
            pb.quad_to(l, body_bt, l, body_bt - rx);
            pb.line_to(l, t + rx);
            pb.quad_to(l, t, l + rx, t);
            pb.close();
        }
        ShapeKind::OvalSpeech => {
            let bh = (h * 0.76).max(1.0);
            let rx = (w * 0.5).max(0.5);
            let ry = (bh * 0.5).max(0.5);
            let ocx = l + rx;
            let ocy = t + ry;
            let steps = 48usize;
            let start_deg = 132.0f32.to_radians();
            let end_deg = (360.0 + 112.0f32).to_radians();
            pb.move_to(ocx + rx * start_deg.cos(), ocy + ry * start_deg.sin());
            for i in 1..=steps {
                let ang = start_deg + (end_deg - start_deg) * (i as f32 / steps as f32);
                pb.line_to(ocx + rx * ang.cos(), ocy + ry * ang.sin());
            }
            pb.line_to(l + w * 0.18, bt);
            pb.close();
        }
        ShapeKind::Cloud => {
            let bh = (h * 0.72).max(1.0);
            let bcx = l + w * 0.5;
            let bcy = t + bh * 0.52;
            let lobes: [f32; 8] = [0.25, 0.22, 0.24, 0.22, 0.25, 0.22, 0.24, 0.22];
            let n = lobes.len();
            for (i, &lobe) in lobes.iter().enumerate() {
                let a0 = (i as f32) * TAU / (n as f32);
                let a1 = ((i + 1) as f32) * TAU / (n as f32);
                let rx_in = w * 0.36;
                let ry_in = bh * 0.36;
                let rx_out = w * (0.48 + (lobe - 0.22) * 0.8);
                let ry_out = bh * (0.48 + (lobe - 0.22) * 0.8);
                let p0 = (bcx + a0.cos() * rx_in, bcy + a0.sin() * ry_in);
                let p1 = (bcx + a1.cos() * rx_in, bcy + a1.sin() * ry_in);
                if i == 0 {
                    pb.move_to(p0.0, p0.1);
                }
                pb.cubic_to(
                    bcx + (a0 + (a1 - a0) * 0.25).cos() * rx_out * 1.06,
                    bcy + (a0 + (a1 - a0) * 0.25).sin() * ry_out * 1.06,
                    bcx + (a0 + (a1 - a0) * 0.75).cos() * rx_out * 1.06,
                    bcy + (a0 + (a1 - a0) * 0.75).sin() * ry_out * 1.06,
                    p1.0,
                    p1.1,
                );
            }
            pb.close();

            let d1 = (w.min(bh) * 0.14).max(2.0);
            let d2 = (w.min(bh) * 0.08).max(1.5);
            if let Some(o1) = tiny_skia::Rect::from_xywh(
                l + w * 0.26 - d1 * 0.5,
                t + h * 0.78 - d1 * 0.5,
                d1,
                d1,
            ) {
                pb.push_oval(o1);
            }
            if let Some(o2) = tiny_skia::Rect::from_xywh(
                l + w * 0.16 - d2 * 0.5,
                t + h * 0.92 - d2 * 0.5,
                d2,
                d2,
            ) {
                pb.push_oval(o2);
            }
        }
        ShapeKind::Heart => {
            // Smooth symmetric classic heart contour (matches MS Paint Heart)
            let w = w.max(1.0);
            let h = h.max(1.0);
            pb.move_to(cx, bt);
            pb.cubic_to(
                l + w * 0.04,
                t + h * 0.66,
                l,
                t + h * 0.34,
                l + w * 0.12,
                t + h * 0.14,
            );
            pb.cubic_to(
                l + w * 0.24,
                t - h * 0.02,
                l + w * 0.44,
                t + h * 0.04,
                cx,
                t + h * 0.26,
            );
            pb.cubic_to(
                l + w * 0.56,
                t + h * 0.04,
                l + w * 0.76,
                t - h * 0.02,
                l + w * 0.88,
                t + h * 0.14,
            );
            pb.cubic_to(r, t + h * 0.34, l + w * 0.96, t + h * 0.66, cx, bt);
            pb.close();
        }
        ShapeKind::Lightning => {
            // Classic MS Paint 11-point lightning bolt
            push_polygon(
                &mut pb,
                &[
                    (l + w * 0.39, t),
                    (l + w * 0.65, t),
                    (l + w * 0.53, t + h * 0.34),
                    (l + w * 0.82, t + h * 0.34),
                    (l + w * 0.62, t + h * 0.60),
                    (r, t + h * 0.60),
                    (l + w * 0.24, bt),
                    (l + w * 0.42, t + h * 0.66),
                    (l + w * 0.14, t + h * 0.66),
                    (l + w * 0.34, t + h * 0.40),
                    (l, t + h * 0.40),
                ],
            );
        }
    }

    pb.finish().map(|path| (path, fill_rule))
}

fn push_polygon(pb: &mut PathBuilder, pts: &[(f32, f32)]) {
    if let Some(&(x0, y0)) = pts.first() {
        pb.move_to(x0, y0);
        for &(x, y) in &pts[1..] {
            pb.line_to(x, y);
        }
        pb.close();
    }
}

fn push_rounded_rect(pb: &mut PathBuilder, l: f32, t: f32, w: f32, h: f32, radius: f32) {
    let r = radius.min(w * 0.5).min(h * 0.5);
    let right = l + w;
    let bottom = t + h;
    pb.move_to(l + r, t);
    pb.line_to(right - r, t);
    pb.quad_to(right, t, right, t + r);
    pb.line_to(right, bottom - r);
    pb.quad_to(right, bottom, right - r, bottom);
    pb.line_to(l + r, bottom);
    pb.quad_to(l, bottom, l, bottom - r);
    pb.line_to(l, t + r);
    pb.quad_to(l, t, l + r, t);
    pb.close();
}
