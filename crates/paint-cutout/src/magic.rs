use std::collections::HashMap;

use paint_core::ImageBuffer;

use crate::CutoutError;

/// Selects pixels matching the seed color within `tolerance` (L-infinity RGB distance).
/// Returns a byte mask of length `width * height` (`255` = selected, `0` = not selected).
pub fn magic_region(
    rgba: &ImageBuffer,
    seed: (i32, i32),
    tolerance: u8,
    contiguous: bool,
) -> Result<Vec<u8>, CutoutError> {
    if !rgba.in_bounds(seed.0, seed.1) {
        return Err(CutoutError::OutOfBounds);
    }
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;
    let data = rgba.data();
    let seed_px = rgba.get_pixel(seed.0 as u32, seed.1 as u32);
    let tol = tolerance as i16;
    let sr = seed_px.r as i16;
    let sg = seed_px.g as i16;
    let sb = seed_px.b as i16;

    let matches = |idx: usize| -> bool {
        let off = idx * 4;
        (data[off] as i16 - sr).abs() <= tol
            && (data[off + 1] as i16 - sg).abs() <= tol
            && (data[off + 2] as i16 - sb).abs() <= tol
    };

    let mut mask = vec![0u8; w * h];
    if !contiguous {
        for (idx, m) in mask.iter_mut().enumerate() {
            if matches(idx) {
                *m = 255;
            }
        }
        return Ok(mask);
    }

    // Fast 4-connected scanline flood fill (equivalent to cv2.FLOODFILL_FIXED_RANGE).
    let mut stack = Vec::with_capacity(256);
    stack.push((seed.0 as usize, seed.1 as usize));

    while let Some((sx, sy)) = stack.pop() {
        let row = sy * w;
        if mask[row + sx] != 0 || !matches(row + sx) {
            continue;
        }
        let mut left = sx;
        while left > 0 && mask[row + left - 1] == 0 && matches(row + left - 1) {
            left -= 1;
        }
        let mut right = sx;
        while right + 1 < w && mask[row + right + 1] == 0 && matches(row + right + 1) {
            right += 1;
        }
        for col in left..=right {
            mask[row + col] = 255;
        }
        for ny in [sy.wrapping_sub(1), sy + 1] {
            if ny >= h {
                continue;
            }
            let nrow = ny * w;
            let mut in_run = false;
            for col in left..=right {
                let ok = mask[nrow + col] == 0 && matches(nrow + col);
                if ok && !in_run {
                    stack.push((col, ny));
                }
                in_run = ok;
            }
        }
    }

    Ok(mask)
}

/// Infers the dominant opaque border color and flood-fills connected border regions matching it.
/// Preserves subjects touching the boundary as well as already-transparent pixels.
pub fn border_alpha(rgba: &ImageBuffer, tolerance: u8) -> Vec<u8> {
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;
    let data = rgba.data();

    let mut erased: Vec<bool> = data.chunks_exact(4).map(|px| px[3] == 0).collect();

    // Gather opaque border pixels
    let mut opaque_border = Vec::with_capacity(2 * (w + h));
    for x in 0..w {
        for y in [0, h.saturating_sub(1)] {
            let off = (y * w + x) * 4;
            if data[off + 3] > 0 {
                opaque_border.push([data[off], data[off + 1], data[off + 2]]);
            }
        }
    }
    for y in 0..h {
        for x in [0, w.saturating_sub(1)] {
            let off = (y * w + x) * 4;
            if data[off + 3] > 0 {
                opaque_border.push([data[off], data[off + 1], data[off + 2]]);
            }
        }
    }

    if opaque_border.is_empty() {
        return erased.into_iter().map(|e| if e { 0 } else { 255 }).collect();
    }

    let step = (tolerance as u16 + 1).max(8);
    let mut bins: HashMap<(u8, u8, u8), usize> = HashMap::new();
    for &[r, g, b] in &opaque_border {
        let key = ((r as u16 / step) as u8, (g as u16 / step) as u8, (b as u16 / step) as u8);
        *bins.entry(key).or_insert(0) += 1;
    }

    let dominant_bin = bins
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(k, _)| k)
        .unwrap();

    let mut rs = Vec::new();
    let mut gs = Vec::new();
    let mut bs = Vec::new();
    for &[r, g, b] in &opaque_border {
        let key = ((r as u16 / step) as u8, (g as u16 / step) as u8, (b as u16 / step) as u8);
        if key == dominant_bin {
            rs.push(r);
            gs.push(g);
            bs.push(b);
        }
    }
    let bg = [median_u8(&mut rs), median_u8(&mut gs), median_u8(&mut bs)];
    let tol = tolerance as i16;

    // 5 evenly spaced seeds along each of the 4 edges
    let mut seeds = Vec::with_capacity(20);
    for i in 0..5 {
        let x = if w <= 1 { 0 } else { (i * (w - 1)) / 4 };
        let y = if h <= 1 { 0 } else { (i * (h - 1)) / 4 };
        seeds.push((x, 0));
        seeds.push((x, h - 1));
        seeds.push((0, y));
        seeds.push((w - 1, y));
    }

    for (sx, sy) in seeds {
        let idx = sy * w + sx;
        if erased[idx] {
            continue;
        }
        let off = idx * 4;
        let dist = (data[off] as i16 - bg[0] as i16)
            .abs()
            .max((data[off + 1] as i16 - bg[1] as i16).abs())
            .max((data[off + 2] as i16 - bg[2] as i16).abs());
        if dist <= tol
            && let Ok(region) = magic_region(rgba, (sx as i32, sy as i32), tolerance, true)
        {
            for (e, &m) in erased.iter_mut().zip(region.iter()) {
                if m > 0 {
                    *e = true;
                }
            }
        }
    }

    erased.into_iter().map(|e| if e { 0 } else { 255 }).collect()
}

fn median_u8(vals: &mut [u8]) -> u8 {
    vals.sort_unstable();
    let mid = vals.len() / 2;
    if vals.len() % 2 == 1 {
        vals[mid]
    } else {
        ((vals[mid - 1] as u16 + vals[mid] as u16) / 2) as u8
    }
}
