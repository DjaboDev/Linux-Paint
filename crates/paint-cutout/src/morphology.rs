use paint_core::brushes::gaussian_kernel_1d;

fn ellipse_offsets(radius: i32) -> Vec<(i32, i32)> {
    let mut offsets = Vec::new();
    let r2 = radius * radius;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx * dx + dy * dy <= r2 {
                offsets.push((dx, dy));
            }
        }
    }
    offsets
}

pub fn dilate_ellipse(mask: &[u8], w: usize, h: usize, radius: i32) -> Vec<u8> {
    if radius <= 0 {
        return mask.to_vec();
    }
    let offsets = ellipse_offsets(radius);
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut max_v = 0u8;
            for &(dx, dy) in &offsets {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                    let v = mask[ny as usize * w + nx as usize];
                    if v > max_v {
                        max_v = v;
                        if max_v == 255 {
                            break;
                        }
                    }
                }
            }
            out[y * w + x] = max_v;
        }
    }
    out
}

pub fn erode_ellipse(mask: &[u8], w: usize, h: usize, radius: i32) -> Vec<u8> {
    if radius <= 0 {
        return mask.to_vec();
    }
    let offsets = ellipse_offsets(radius);
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut min_v = 255u8;
            for &(dx, dy) in &offsets {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                    let v = mask[ny as usize * w + nx as usize];
                    if v < min_v {
                        min_v = v;
                        if min_v == 0 {
                            break;
                        }
                    }
                }
            }
            out[y * w + x] = min_v;
        }
    }
    out
}

pub fn gaussian_blur_u8(mask: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    if radius == 0 || w == 0 || h == 0 {
        return mask.to_vec();
    }
    let ksize = (2 * radius + 1) as f32;
    let sigma = 0.3 * ((ksize - 1.0) * 0.5 - 1.0) + 0.8;
    let kernel = gaussian_kernel_1d(sigma.max(0.5), radius);

    let mut temp = vec![0.0f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = 0.0f32;
            for (ki, &kw) in kernel.iter().enumerate() {
                let sx = (x as isize + ki as isize - radius as isize)
                    .clamp(0, (w - 1) as isize) as usize;
                acc += mask[row + sx] as f32 * kw;
            }
            temp[row + x] = acc;
        }
    }

    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            for (ki, &kw) in kernel.iter().enumerate() {
                let sy = (y as isize + ki as isize - radius as isize)
                    .clamp(0, (h - 1) as isize) as usize;
                acc += temp[sy * w + x] * kw;
            }
            out[y * w + x] = acc.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Paints a circular brush stroke onto `target` (setting 255) and clears `other` (setting 0).
#[allow(clippy::too_many_arguments)]
pub fn paint_mask_line(
    target: &mut [u8],
    other: &mut [u8],
    w: usize,
    h: usize,
    start: (i32, i32),
    end: (i32, i32),
    brush_width: u32,
) {
    let radius = (brush_width.max(1) as f32) * 0.5;
    let r_ceil = radius.ceil() as i32;
    let r2 = if brush_width <= 1 { 0.25 } else { radius * radius };
    let dx = (end.0 - start.0) as f32;
    let dy = (end.1 - start.1) as f32;
    let steps = dx.hypot(dy).ceil().max(1.0) as usize;

    for i in 0..=steps {
        let t = if start == end {
            0.0
        } else {
            i as f32 / steps as f32
        };
        let cx = (start.0 as f32 + dx * t).round() as i32;
        let cy = (start.1 as f32 + dy * t).round() as i32;

        if brush_width <= 1 {
            if cx >= 0 && cy >= 0 && (cx as usize) < w && (cy as usize) < h {
                let idx = cy as usize * w + cx as usize;
                target[idx] = 255;
                other[idx] = 0;
            }
            continue;
        }

        let y0 = (cy - r_ceil).max(0) as usize;
        let y1 = (cy + r_ceil).min(h as i32 - 1).max(0) as usize;
        let x0 = (cx - r_ceil).max(0) as usize;
        let x1 = (cx + r_ceil).min(w as i32 - 1).max(0) as usize;
        for y in y0..=y1 {
            let oy = y as f32 - cy as f32;
            let row = y * w;
            for x in x0..=x1 {
                let ox = x as f32 - cx as f32;
                if ox * ox + oy * oy <= r2 {
                    target[row + x] = 255;
                    other[row + x] = 0;
                }
            }
        }
    }
}

/// Paints a circular brush stroke onto a single `mask` buffer with `value` (`0` or `255`).
pub fn paint_single_mask_line(
    mask: &mut [u8],
    w: usize,
    h: usize,
    start: (i32, i32),
    end: (i32, i32),
    brush_width: u32,
    value: u8,
) {
    let radius = (brush_width.max(1) as f32) * 0.5;
    let r_ceil = radius.ceil() as i32;
    let r2 = if brush_width <= 1 { 0.25 } else { radius * radius };
    let dx = (end.0 - start.0) as f32;
    let dy = (end.1 - start.1) as f32;
    let steps = dx.hypot(dy).ceil().max(1.0) as usize;

    for i in 0..=steps {
        let t = if start == end {
            0.0
        } else {
            i as f32 / steps as f32
        };
        let cx = (start.0 as f32 + dx * t).round() as i32;
        let cy = (start.1 as f32 + dy * t).round() as i32;

        let y0 = (cy - r_ceil).max(0) as usize;
        let y1 = (cy + r_ceil).min(h as i32 - 1).max(0) as usize;
        let x0 = (cx - r_ceil).max(0) as usize;
        let x1 = (cx + r_ceil).min(w as i32 - 1).max(0) as usize;
        for y in y0..=y1 {
            let oy = y as f32 - cy as f32;
            let row = y * w;
            for x in x0..=x1 {
                let ox = x as f32 - cx as f32;
                if ox * ox + oy * oy <= r2 {
                    mask[row + x] = value;
                }
            }
        }
    }
}
