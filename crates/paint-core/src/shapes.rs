use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, StrokeDash, Transform,
};

use crate::brushes::feather_premultiplied;
use crate::color::Rgba;
use crate::image_buf::ImageBuffer;
use crate::selection::Rect;
use crate::tools::{OutlineStyle, ShapeKind};

#[derive(Debug, Clone, Copy)]
pub struct ShapeParams {
    pub kind: ShapeKind,
    pub start: (i32, i32),
    pub end: (i32, i32),
    pub shift: bool,
    pub outline_style: OutlineStyle,
    pub fill: bool,
    pub outline_color: Rgba,
    pub fill_color: Rgba,
    pub stroke_width: u32,
    pub hardness: u8,
    pub antialias: bool,
}

/// Renders a shape onto a local RGBA buffer and returns `(offset_x, offset_y, layer)`.
/// This allows non-destructive live preview during dragging without copying the whole canvas!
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

    let width = params.stroke_width.clamp(1, 200) as f32;
    let hardness = params.hardness.min(100) as f32;
    let sigma = width * 0.5 * (1.0 - hardness / 100.0);
    let margin = (width / 2.0 + 3.0 * sigma + 3.0).ceil() as i32;

    let extra_y = if params.kind == ShapeKind::Curve {
        (rh * 0.7).ceil() as i32
    } else {
        0
    };

    let raw_bounds = Rect::from_points(
        left.floor() as i32 - margin,
        top.floor() as i32 - margin - extra_y,
        right.ceil() as i32 + margin,
        bottom.ceil() as i32 + margin + extra_y,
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

    let mut pixmap = Pixmap::new(region.w as u32, region.h as u32)?;
    let tx = -region.x as f32;
    let ty = -region.y as f32;
    let transform = Transform::from_translate(tx, ty);

    let (path, fill_rule) = build_shape_path(params.kind, a, b, left, top, rw, rh)?;

    // Fill (for closed shapes)
    if params.fill && !matches!(params.kind, ShapeKind::Line | ShapeKind::Curve) {
        let mut paint = Paint::default();
        paint.set_color(params.fill_color.to_skia());
        paint.anti_alias = params.antialias;
        pixmap.fill_path(&path, &paint, fill_rule, transform, None);
    }

    // Outline stroke
    if params.outline_style != OutlineStyle::None {
        let mut paint = Paint::default();
        paint.set_color(params.outline_color.to_skia());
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
            OutlineStyle::None | OutlineStyle::Solid => None,
            OutlineStyle::Dot => StrokeDash::new(vec![unit, unit * 2.0], 0.0),
            OutlineStyle::Dash => StrokeDash::new(vec![unit * 4.0, unit * 2.0], 0.0),
            OutlineStyle::DashDot => {
                StrokeDash::new(vec![unit * 4.0, unit * 2.0, unit, unit * 2.0], 0.0)
            }
        };

        pixmap.stroke_path(&path, &paint, &stroke, transform, None);
    }

    let mut layer = ImageBuffer::from_skia_pixmap(&pixmap);
    if sigma > 0.01 {
        layer = feather_premultiplied(&layer, sigma);
    }

    Some((region.x, region.y, layer))
}

fn apply_shift_constrain(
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
    if kind == ShapeKind::Line {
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
            // Continuous outline with integrated tail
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
            // Single continuous closed oval callout contour with integrated bottom-left tail
            // (no internal overlapping lines cutting through the bubble).
            let bh = (h * 0.76).max(1.0);
            let rx = (w * 0.5).max(0.5);
            let ry = (bh * 0.5).max(0.5);
            let ocx = l + rx;
            let ocy = t + ry;
            let steps = 48usize;
            // Trace clockwise from tail exit (~132°) around the top/right back to tail entry (~112°)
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
            // Clean continuous scalloped cloud contour + two small thought bubbles (no internal circles!)
            let bh = (h * 0.72).max(1.0);
            let bcx = l + w * 0.5;
            let bcy = t + bh * 0.52;
            let lobes: [(f32, f32, f32); 8] = [
                (0.0, 0.25, 1.0),
                (0.125, 0.22, 1.0),
                (0.25, 0.24, 1.0),
                (0.375, 0.22, 1.0),
                (0.5, 0.25, 1.0),
                (0.625, 0.22, 1.0),
                (0.75, 0.24, 1.0),
                (0.875, 0.22, 1.0),
            ];
            let n = lobes.len();
            let mut started = false;
            for i in 0..n {
                let a0 = (i as f32) * TAU / (n as f32);
                let a1 = ((i + 1) as f32) * TAU / (n as f32);
                let am = (a0 + a1) * 0.5;
                let rx_in = w * 0.36;
                let ry_in = bh * 0.36;
                let rx_out = w * (0.48 + (lobes[i].1 - 0.22) * 0.8);
                let ry_out = bh * (0.48 + (lobes[i].1 - 0.22) * 0.8);
                let p0 = (bcx + a0.cos() * rx_in, bcy + a0.sin() * ry_in);
                let pm = (bcx + am.cos() * rx_out, bcy + am.sin() * ry_out);
                let p1 = (bcx + a1.cos() * rx_in, bcy + a1.sin() * ry_in);
                let c1 = (
                    p0.0 * 0.35 + pm.0 * 0.65 + (am - a0).cos() * 0.0,
                    p0.1 * 0.35 + pm.1 * 0.65,
                );
                let c2 = (p1.0 * 0.35 + pm.0 * 0.65, p1.1 * 0.35 + pm.1 * 0.65);
                if !started {
                    pb.move_to(p0.0, p0.1);
                    started = true;
                }
                pb.cubic_to(
                    bcx + (a0 + (a1 - a0) * 0.25).cos() * rx_out * 1.06,
                    bcy + (a0 + (a1 - a0) * 0.25).sin() * ry_out * 1.06,
                    bcx + (a0 + (a1 - a0) * 0.75).cos() * rx_out * 1.06,
                    bcy + (a0 + (a1 - a0) * 0.75).sin() * ry_out * 1.06,
                    p1.0,
                    p1.1,
                );
                let _ = (c1, c2);
            }
            pb.close();

            // Two classic thought-callout trailing dots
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
