use crate::color::Rgba;
use crate::image_buf::ImageBuffer;

/// Exact-color contiguous scanline flood fill in pure Rust.
/// Returns `true` if at least one pixel changed.
pub fn fill_region(image: &mut ImageBuffer, x: i32, y: i32, replacement: Rgba) -> bool {
    if !image.in_bounds(x, y) {
        return false;
    }
    let target = image.get_pixel(x as u32, y as u32).to_array();
    let repl = replacement.to_array();
    if target == repl {
        return false;
    }

    let w = image.width() as usize;
    let h = image.height() as usize;
    let data = image.data_mut();
    let mut stack = Vec::with_capacity(256);
    stack.push((x as usize, y as usize));

    while let Some((sx, sy)) = stack.pop() {
        let row_base = sy * w * 4;
        if data[row_base + sx * 4..row_base + sx * 4 + 4] != target {
            continue;
        }
        let mut left = sx;
        while left > 0 {
            let off = row_base + (left - 1) * 4;
            if data[off..off + 4] == target {
                left -= 1;
            } else {
                break;
            }
        }
        let mut right = sx;
        while right + 1 < w {
            let off = row_base + (right + 1) * 4;
            if data[off..off + 4] == target {
                right += 1;
            } else {
                break;
            }
        }

        for col in left..=right {
            let off = row_base + col * 4;
            data[off..off + 4].copy_from_slice(&repl);
        }

        for ny in [sy.wrapping_sub(1), sy + 1] {
            if ny >= h {
                continue;
            }
            let nrow_base = ny * w * 4;
            let mut in_run = false;
            for col in left..=right {
                let off = nrow_base + col * 4;
                let matches = data[off..off + 4] == target;
                if matches && !in_run {
                    stack.push((col, ny));
                }
                in_run = matches;
            }
        }
    }

    true
}
