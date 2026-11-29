use crate::color::Rgba;
use crate::image_buf::ImageBuffer;

/// Default flood-fill tolerance (`0..=100%`), matching modern MS Paint's clean handling
/// of anti-aliased shape edges without leaking across outlines.
pub const DEFAULT_FILL_TOLERANCE: u8 = 22;

#[inline]
fn color_dist(a: [u8; 4], b: [u8; 4]) -> f32 {
    if a[3] == 0 && b[3] == 0 {
        return 0.0;
    }
    let dr = a[0] as f32 - b[0] as f32;
    let dg = a[1] as f32 - b[1] as f32;
    let db = a[2] as f32 - b[2] as f32;
    let da = (a[3] as f32 - b[3] as f32).abs();
    let rgb = ((dr * dr + dg * dg + db * db) / 3.0).sqrt();
    rgb.max(da)
}

#[inline]
fn matches_target(px: [u8; 4], target: [u8; 4], tol_dist: f32) -> bool {
    if tol_dist <= 0.0 {
        px == target || (px[3] == 0 && target[3] == 0)
    } else {
        color_dist(px, target) <= tol_dist
    }
}

/// Exact-color contiguous scanline flood fill (`tolerance = 0`).
/// Returns `true` if at least one pixel changed.
pub fn fill_region(image: &mut ImageBuffer, x: i32, y: i32, replacement: Rgba) -> bool {
    fill_region_with_tolerance(image, x, y, replacement, 0)
}

/// Contiguous scanline flood fill with configurable `tolerance` (`0..=100%`) and automatic
/// anti-aliased edge-seam re-compositing when `tolerance > 0`.
///
/// - At `tolerance == 0`: classic exact pixel-equality fill (ideal for crisp pixel art).
/// - At `tolerance > 0`: fills contiguous pixels within `tolerance%` of the clicked color AND
///   re-composites the 1-pixel anti-aliased boundary rim against its neighboring outline color so
///   anti-aliased shapes (triangles, circles, strokes) fill cleanly with zero white halo.
///
/// Returns `true` if at least one pixel changed.
pub fn fill_region_with_tolerance(
    image: &mut ImageBuffer,
    x: i32,
    y: i32,
    replacement: Rgba,
    tolerance: u8,
) -> bool {
    if !image.in_bounds(x, y) {
        return false;
    }
    let tol = tolerance.min(100);
    let tol_dist = (tol as f32 / 100.0) * 255.0;
    let target = image.get_pixel(x as u32, y as u32).to_array();
    let repl = replacement.to_array();
    if tol == 0 && target == repl {
        return false;
    }

    let w = image.width() as usize;
    let h = image.height() as usize;
    let src = image.data().to_vec();
    let mut filled = vec![0u8; w * h];
    let mut stack = Vec::with_capacity(256);
    stack.push((x as usize, y as usize));

    while let Some((sx, sy)) = stack.pop() {
        let row_px = sy * w;
        if filled[row_px + sx] != 0 {
            continue;
        }
        let px = [
            src[(row_px + sx) * 4],
            src[(row_px + sx) * 4 + 1],
            src[(row_px + sx) * 4 + 2],
            src[(row_px + sx) * 4 + 3],
        ];
        if !matches_target(px, target, tol_dist) {
            continue;
        }

        let mut left = sx;
        while left > 0 && filled[row_px + left - 1] == 0 {
            let off = (row_px + left - 1) * 4;
            if matches_target([src[off], src[off + 1], src[off + 2], src[off + 3]], target, tol_dist)
            {
                left -= 1;
            } else {
                break;
            }
        }
        let mut right = sx;
        while right + 1 < w && filled[row_px + right + 1] == 0 {
            let off = (row_px + right + 1) * 4;
            if matches_target([src[off], src[off + 1], src[off + 2], src[off + 3]], target, tol_dist)
            {
                right += 1;
            } else {
                break;
            }
        }

        for col in left..=right {
            filled[row_px + col] = 1;
        }

        for ny in [sy.wrapping_sub(1), sy + 1] {
            if ny >= h {
                continue;
            }
            let nrow_px = ny * w;
            let mut in_run = false;
            for col in left..=right {
                let off = (nrow_px + col) * 4;
                let ok = filled[nrow_px + col] == 0
                    && matches_target(
                        [src[off], src[off + 1], src[off + 2], src[off + 3]],
                        target,
                        tol_dist,
                    );
                if ok && !in_run {
                    stack.push((col, ny));
                }
                in_run = ok;
            }
        }
    }

    let data = image.data_mut();
    let mut changed = false;

    for (i, &is_filled) in filled.iter().enumerate() {
        if is_filled != 0 {
            let off = i * 4;
            if data[off..off + 4] != repl {
                data[off..off + 4].copy_from_slice(&repl);
                changed = true;
            }
        }
    }

    // Anti-aliased rim re-compositing (when tolerance > 0):
    // Eliminates the light/jagged fringe on anti-aliased shape outlines (triangles, ellipses,
    // curves, text) by decomposing each 1-px border pixel along the line between `target` and
    // its neighboring outline/wall color `W`, then substituting `target` with `replacement`.
    if tol > 0 {
        const N8: [(isize, isize); 8] = [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ];

        for y in 0..h {
            let row_px = y * w;
            for x in 0..w {
                let idx = row_px + x;
                if filled[idx] != 0 {
                    continue;
                }
                // Only inspect immediate 8-neighbors of the filled region
                let mut touches_fill = false;
                let mut best_wall: Option<[u8; 4]> = None;
                let mut best_wall_dist = 0.0f32;

                for (dx, dy) in N8 {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let nidx = ny as usize * w + nx as usize;
                    if filled[nidx] != 0 {
                        touches_fill = true;
                    } else {
                        let noff = nidx * 4;
                        let npx = [src[noff], src[noff + 1], src[noff + 2], src[noff + 3]];
                        let d = color_dist(npx, target);
                        if d > best_wall_dist {
                            best_wall_dist = d;
                            best_wall = Some(npx);
                        }
                    }
                }

                if !touches_fill {
                    continue;
                }
                let Some(wall) = best_wall else {
                    continue;
                };

                let off = idx * 4;
                let b = [src[off], src[off + 1], src[off + 2], src[off + 3]];
                let b_dist = color_dist(b, target);
                // Solid wall pixels (no further wall behind them) stay untouched
                if best_wall_dist <= b_dist + 6.0 {
                    continue;
                }

                // Project B onto segment target -> wall in RGBA space
                let mut v = [0.0f32; 4];
                let mut d = [0.0f32; 4];
                let mut len2 = 0.0f32;
                let mut dot = 0.0f32;
                for ch in 0..4 {
                    v[ch] = wall[ch] as f32 - target[ch] as f32;
                    d[ch] = b[ch] as f32 - target[ch] as f32;
                    len2 += v[ch] * v[ch];
                    dot += d[ch] * v[ch];
                }
                if len2 < 16.0 {
                    continue;
                }
                let t_wall = (dot / len2).clamp(0.0, 1.0);
                if t_wall >= 0.96 {
                    continue;
                }

                // Verify B truly lies on the anti-aliasing blend segment between target and wall
                let mut res2 = 0.0f32;
                for ch in 0..4 {
                    let diff = d[ch] - t_wall * v[ch];
                    res2 += diff * diff;
                }
                let residual = (res2 / 4.0).sqrt();
                if residual > 26.0 {
                    continue;
                }

                let inv = 1.0 - t_wall;
                let mut out = [0u8; 4];
                for ch in 0..4 {
                    out[ch] = (repl[ch] as f32 * inv + wall[ch] as f32 * t_wall)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
                if data[off..off + 4] != out {
                    data[off..off + 4].copy_from_slice(&out);
                    changed = true;
                }
            }
        }
    }

    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerance_eliminates_noisy_background_pixels() {
        let mut img = ImageBuffer::blank(30, 30, Rgba::rgb(250, 250, 250));
        // Sprinkle "dirty" near-white compression/noise pixels inside the background
        img.set_pixel(10, 10, Rgba::rgb(232, 236, 240));
        img.set_pixel(11, 10, Rgba::rgb(225, 228, 232));
        // Solid blue barrier at x = 20
        for y in 0..30 {
            img.set_pixel(20, y, Rgba::rgb(20, 40, 200));
        }

        // With tolerance = 0, dirty pixels are left behind
        let mut exact = img.clone();
        assert!(fill_region_with_tolerance(&mut exact, 5, 5, Rgba::rgb(0, 180, 0), 0));
        assert_eq!(exact.get_pixel(10, 10), Rgba::rgb(232, 236, 240));

        // With tolerance = 22%, dirty pixels are cleanly filled while blue wall stops the fill
        let mut tol_img = img;
        assert!(fill_region_with_tolerance(
            &mut tol_img,
            5,
            5,
            Rgba::rgb(0, 180, 0),
            22
        ));
        assert_eq!(tol_img.get_pixel(10, 10), Rgba::rgb(0, 180, 0));
        assert_eq!(tol_img.get_pixel(11, 10), Rgba::rgb(0, 180, 0));
        assert_eq!(tol_img.get_pixel(20, 10), Rgba::rgb(20, 40, 200));
        assert_eq!(tol_img.get_pixel(25, 10), Rgba::rgb(250, 250, 250));
    }
}
