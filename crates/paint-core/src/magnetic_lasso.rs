//! Intelligent Scissors / Magnetic Lasso engine (Photoshop-style edge-snapping selection).
//!
//! Precomputes a multi-channel Sobel edge-cost map from the composited canvas and runs a fast
//! corridor-bounded A* shortest-path search in real time (< 2 ms per cursor move) so the lasso
//! curve hugs object boundaries automatically.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::image_buf::ImageBuffer;

/// Maximum internal dimension for the edge map so even 4K+ images stay 60 fps interactive.
const MAX_EDGE_MAP_DIM: u32 = 1400;

/// Precomputed edge-attraction field for a canvas image.
#[derive(Debug, Clone)]
pub struct MagneticEdgeMap {
    /// Original canvas dimensions.
    orig_w: u32,
    orig_h: u32,
    /// Internal working dimensions (<= MAX_EDGE_MAP_DIM).
    w: usize,
    h: usize,
    scale_x: f32,
    scale_y: f32,
    /// Normalized edge strength in `0.0..=1.0` (1.0 = sharpest edge).
    edge_strength: Vec<f32>,
    /// Traversal cost per pixel in `0.04..=1.0` (lower = stronger edge attraction).
    pixel_cost: Vec<f32>,
}

#[derive(Clone, Copy)]
struct HeapNode {
    f_score: f32,
    idx: usize,
}

impl PartialEq for HeapNode {
    fn eq(&self, other: &Self) -> bool {
        self.idx == other.idx
    }
}

impl Eq for HeapNode {}

impl PartialOrd for HeapNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by f_score
        other
            .f_score
            .partial_cmp(&self.f_score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| self.idx.cmp(&other.idx))
    }
}

impl MagneticEdgeMap {
    /// Builds an edge-cost field from `image` using multi-channel (RGBA) Sobel gradients.
    pub fn from_image(image: &ImageBuffer) -> Self {
        let orig_w = image.width().max(1);
        let orig_h = image.height().max(1);
        let max_dim = orig_w.max(orig_h);
        let (w, h) = if max_dim > MAX_EDGE_MAP_DIM {
            let s = MAX_EDGE_MAP_DIM as f32 / max_dim as f32;
            (
                ((orig_w as f32 * s).round() as u32).max(2) as usize,
                ((orig_h as f32 * s).round() as u32).max(2) as usize,
            )
        } else {
            (orig_w as usize, orig_h as usize)
        };
        let scale_x = w as f32 / orig_w as f32;
        let scale_y = h as f32 / orig_h as f32;

        // Sample RGBA at working resolution (nearest/bilinear fast grid)
        let data = image.data();
        let ow = orig_w as usize;
        let oh = orig_h as usize;
        let mut rgba = vec![0u8; w * h * 4];
        if w == ow && h == oh {
            rgba.copy_from_slice(data);
        } else {
            for y in 0..h {
                let sy = (((y as f32 + 0.5) / scale_y) as usize).min(oh - 1);
                let dst_row = y * w * 4;
                let src_row = sy * ow * 4;
                for x in 0..w {
                    let sx = (((x as f32 + 0.5) / scale_x) as usize).min(ow - 1);
                    let d = dst_row + x * 4;
                    let s = src_row + sx * 4;
                    rgba[d..d + 4].copy_from_slice(&data[s..s + 4]);
                }
            }
        }

        // Compute multi-channel Sobel gradient magnitude (max across R, G, B, A)
        let n = w * h;
        let mut grad = vec![0.0f32; n];
        let mut max_g = 0.0f32;

        if w >= 3 && h >= 3 {
            for y in 1..(h - 1) {
                let row_u = (y - 1) * w;
                let row_m = y * w;
                let row_d = (y + 1) * w;
                for x in 1..(w - 1) {
                    let ul = (row_u + x - 1) * 4;
                    let um = (row_u + x) * 4;
                    let ur = (row_u + x + 1) * 4;
                    let ml = (row_m + x - 1) * 4;
                    let mr = (row_m + x + 1) * 4;
                    let dl = (row_d + x - 1) * 4;
                    let dm = (row_d + x) * 4;
                    let dr = (row_d + x + 1) * 4;

                    let mut best = 0.0f32;
                    for ch in 0..4 {
                        let gx = -(rgba[ul + ch] as f32) + (rgba[ur + ch] as f32)
                            - 2.0 * (rgba[ml + ch] as f32)
                            + 2.0 * (rgba[mr + ch] as f32)
                            - (rgba[dl + ch] as f32)
                            + (rgba[dr + ch] as f32);
                        let gy = -(rgba[ul + ch] as f32) - 2.0 * (rgba[um + ch] as f32)
                            - (rgba[ur + ch] as f32)
                            + (rgba[dl + ch] as f32)
                            + 2.0 * (rgba[dm + ch] as f32)
                            + (rgba[dr + ch] as f32);
                        let mag = gx.hypot(gy);
                        if mag > best {
                            best = mag;
                        }
                    }
                    grad[row_m + x] = best;
                    if best > max_g {
                        max_g = best;
                    }
                }
            }
        }

        // Normalize gradient strength using a robust ceiling (capped by max_g)
        // so both subtle and high-contrast edges attract the lasso cleanly.
        let norm_div = if max_g > 1e-3 {
            max_g.clamp(40.0, 480.0)
        } else {
            1.0
        };
        let mut edge_strength = vec![0.0f32; n];
        let mut pixel_cost = vec![1.0f32; n];
        for i in 0..n {
            let s = (grad[i] / norm_div).clamp(0.0, 1.0);
            edge_strength[i] = s;
            // Steep reward for strong edges, keeping a small floor (0.04) so A* heuristic stays admissible
            let attract = s.powf(0.75);
            pixel_cost[i] = (1.0 - 0.96 * attract).clamp(0.04, 1.0);
        }

        Self {
            orig_w,
            orig_h,
            w,
            h,
            scale_x,
            scale_y,
            edge_strength,
            pixel_cost,
        }
    }

    pub fn orig_size(&self) -> (u32, u32) {
        (self.orig_w, self.orig_h)
    }

    #[inline]
    fn to_map(&self, pt: (f32, f32)) -> (i32, i32) {
        let mx = (pt.0 * self.scale_x)
            .round()
            .clamp(0.0, (self.w - 1) as f32) as i32;
        let my = (pt.1 * self.scale_y)
            .round()
            .clamp(0.0, (self.h - 1) as f32) as i32;
        (mx, my)
    }

    #[inline]
    fn to_orig(&self, mx: i32, my: i32) -> (f32, f32) {
        (
            (mx as f32 / self.scale_x).clamp(0.0, (self.orig_w.saturating_sub(1)) as f32),
            (my as f32 / self.scale_y).clamp(0.0, (self.orig_h.saturating_sub(1)) as f32),
        )
    }

    /// Gently snaps an anchor click to the strongest nearby edge within `radius_px` (in canvas px)
    /// if a meaningful edge (`strength >= 0.16`) exists nearby.
    pub fn snap_anchor(&self, pt: (f32, f32), radius_px: i32) -> (f32, f32) {
        let (cx, cy) = self.to_map(pt);
        let r = ((radius_px as f32 * self.scale_x.max(self.scale_y)).ceil() as i32).clamp(1, 14);
        let x0 = (cx - r).max(0);
        let y0 = (cy - r).max(0);
        let x1 = (cx + r).min(self.w as i32 - 1);
        let y1 = (cy + r).min(self.h as i32 - 1);

        let mut best_score = 0.0f32;
        let mut best_pt = (cx, cy);
        for y in y0..=y1 {
            let row = y as usize * self.w;
            for x in x0..=x1 {
                let d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
                if d2 > r * r {
                    continue;
                }
                let s = self.edge_strength[row + x as usize];
                if s < 0.16 {
                    continue;
                }
                // Prefer strong edges close to the actual cursor click
                let dist_pen = 1.0 + (d2 as f32).sqrt() * 0.08;
                let score = s / dist_pen;
                if score > best_score {
                    best_score = score;
                    best_pt = (x, y);
                }
            }
        }
        if best_score > 0.0 {
            self.to_orig(best_pt.0, best_pt.1)
        } else {
            (
                pt.0.clamp(0.0, (self.orig_w.saturating_sub(1)) as f32),
                pt.1.clamp(0.0, (self.orig_h.saturating_sub(1)) as f32),
            )
        }
    }

    /// Computes the minimum-cost magnetic contour path from `start` to `end` in canvas coordinates.
    pub fn trace_segment(&self, start: (f32, f32), end: (f32, f32)) -> Vec<(f32, f32)> {
        let (sx, sy) = self.to_map(start);
        let (ex, ey) = self.to_map(end);
        if sx == ex && sy == ey {
            return vec![start];
        }

        let dist = ((ex - sx) as f32).hypot((ey - sy) as f32);
        // For huge straight jumps (> 420 map px), cap corridor tightly so latency stays < 4 ms
        let pad = if dist > 420.0 {
            18
        } else {
            ((dist * 0.35).ceil() as i32).clamp(18, 72)
        };

        let x0 = (sx.min(ex) - pad).max(0) as usize;
        let y0 = (sy.min(ey) - pad).max(0) as usize;
        let x1 = (sx.max(ex) + pad).min(self.w as i32 - 1) as usize;
        let y1 = (sy.max(ey) + pad).min(self.h as i32 - 1) as usize;

        let cw = x1 - x0 + 1;
        let ch = y1 - y0 + 1;
        let cn = cw * ch;

        let lsx = (sx as usize) - x0;
        let lsy = (sy as usize) - y0;
        let lex = (ex as usize) - x0;
        let ley = (ey as usize) - y0;
        let start_idx = lsy * cw + lsx;
        let goal_idx = ley * cw + lex;

        let mut g_score = vec![f32::INFINITY; cn];
        let mut parent = vec![u32::MAX; cn];
        let mut closed = vec![false; cn];
        let mut heap = BinaryHeap::with_capacity(cn.min(4096));

        const MIN_STEP_COST: f32 = 0.04;
        let heuristic = |lx: usize, ly: usize| -> f32 {
            let dx = (lx as f32 - lex as f32).abs();
            let dy = (ly as f32 - ley as f32).abs();
            // Octile distance * minimum possible step cost (admissible!)
            (dx.max(dy) + 0.41421356 * dx.min(dy)) * MIN_STEP_COST
        };

        g_score[start_idx] = 0.0;
        heap.push(HeapNode {
            f_score: heuristic(lsx, lsy),
            idx: start_idx,
        });

        const SQRT2: f32 = std::f32::consts::SQRT_2;
        const DIRS: [(isize, isize, f32); 8] = [
            (1, 0, 1.0),
            (-1, 0, 1.0),
            (0, 1, 1.0),
            (0, -1, 1.0),
            (1, 1, SQRT2),
            (-1, 1, SQRT2),
            (1, -1, SQRT2),
            (-1, -1, SQRT2),
        ];

        let mut expanded = 0usize;
        const MAX_EXPANSIONS: usize = 36_000;

        while let Some(node) = heap.pop() {
            let cur = node.idx;
            if cur == goal_idx {
                break;
            }
            if closed[cur] {
                continue;
            }
            closed[cur] = true;
            expanded += 1;
            if expanded > MAX_EXPANSIONS {
                return vec![start, end];
            }

            let lx = cur % cw;
            let ly = cur / cw;
            let cur_g = g_score[cur];

            for (dx, dy, step_len) in DIRS {
                let nx = lx as isize + dx;
                let ny = ly as isize + dy;
                if nx < 0 || ny < 0 || nx >= cw as isize || ny >= ch as isize {
                    continue;
                }
                let nux = nx as usize;
                let nuy = ny as usize;
                let nidx = nuy * cw + nux;
                if closed[nidx] {
                    continue;
                }
                let map_idx = (y0 + nuy) * self.w + (x0 + nux);
                let cost = self.pixel_cost[map_idx] * step_len;
                let tent_g = cur_g + cost;
                if tent_g < g_score[nidx] {
                    g_score[nidx] = tent_g;
                    parent[nidx] = cur as u32;
                    heap.push(HeapNode {
                        f_score: tent_g + heuristic(nux, nuy),
                        idx: nidx,
                    });
                }
            }
        }

        if parent[goal_idx] == u32::MAX {
            return vec![start, end];
        }

        // Reconstruct path from goal -> start, then reverse and simplify mildly
        let mut raw = Vec::new();
        let mut cur = goal_idx;
        while cur != u32::MAX as usize {
            let lx = cur % cw;
            let ly = cur / cw;
            raw.push(self.to_orig((x0 + lx) as i32, (y0 + ly) as i32));
            if cur == start_idx {
                break;
            }
            let prev = parent[cur];
            if prev == u32::MAX {
                break;
            }
            cur = prev as usize;
        }
        raw.reverse();
        if let Some(first) = raw.first_mut() {
            *first = start;
        }
        if let Some(last) = raw.last_mut() {
            *last = end;
        }

        // Keep path dense enough to follow every pixel corner cleanly without redundant collinear points
        simplify_collinear(&raw)
    }
}

fn simplify_collinear(pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len());
    out.push(pts[0]);
    for i in 1..(pts.len() - 1) {
        let a = *out.last().unwrap();
        let b = pts[i];
        let c = pts[i + 1];
        let cross = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if cross.abs() > 0.05 {
            out.push(b);
        }
    }
    out.push(*pts.last().unwrap());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;

    #[test]
    fn magnetic_lasso_hugs_high_contrast_object_corner() {
        // Dark background with a crisp bright square [30..90, 30..90]
        let mut img = ImageBuffer::blank(120, 120, Rgba::rgb(20, 20, 25));
        for y in 30..90 {
            for x in 30..90 {
                img.set_pixel(x, y, Rgba::rgb(240, 200, 60));
            }
        }
        let map = MagneticEdgeMap::from_image(&img);

        // Anchor slightly inside/outside edge snaps right onto the boundary (x≈30)
        let snapped = map.snap_anchor((27.0, 55.0), 6);
        assert!(
            (snapped.0 - 30.0).abs() <= 1.5,
            "expected anchor to snap to x=30, got {:?}",
            snapped
        );

        // Tracing from left edge (30, 60) to top edge (60, 30) should hug the top-left corner (30, 30)
        // rather than cutting diagonally through (45, 45)!
        let path = map.trace_segment((30.0, 60.0), (60.0, 30.0));
        assert!(path.len() >= 3);
        let min_dist_to_corner = path
            .iter()
            .map(|&(x, y)| (x - 30.0).hypot(y - 30.0))
            .fold(f32::INFINITY, f32::min);
        assert!(
            min_dist_to_corner <= 3.0,
            "expected magnetic path to hug corner (30,30), closest distance was {:.2}",
            min_dist_to_corner
        );
    }

    #[test]
    fn magnetic_lasso_on_uniform_canvas_returns_valid_segment() {
        let img = ImageBuffer::blank(80, 80, Rgba::WHITE);
        let map = MagneticEdgeMap::from_image(&img);
        let path = map.trace_segment((10.0, 10.0), (60.0, 40.0));
        assert!(path.len() >= 2);
        assert_eq!(*path.first().unwrap(), (10.0, 10.0));
        assert_eq!(*path.last().unwrap(), (60.0, 40.0));
    }
}
