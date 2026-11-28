use paint_core::ImageBuffer;

use crate::magic::border_alpha;
use crate::CutoutError;

const GC_BGD: u8 = 0;
const GC_FGD: u8 = 1;
const GC_PR_BGD: u8 = 2;
const GC_PR_FGD: u8 = 3;

const K_COMPONENTS: usize = 5;
const GAMMA: f64 = 50.0;

/// Pure-Rust deterministic GrabCut implementation (GMM + 8-neighbor Dinic min-cut).
/// Matches the contract of `cutout.py:grabcut_alpha` with zero OpenCV dependency.
pub fn grabcut_alpha(
    rgba: &ImageBuffer,
    alpha: Option<&[u8]>,
    keep: Option<&[u8]>,
    erase: Option<&[u8]>,
) -> Result<Vec<u8>, CutoutError> {
    let orig_w = rgba.width() as usize;
    let orig_h = rgba.height() as usize;
    if orig_w.min(orig_h) < 3 {
        return Err(CutoutError::TooSmall);
    }

    // Cap working resolution so interactive refinement stays responsive even on 4K images.
    let max_side = 512.0f64;
    let factor = (max_side / (orig_w.max(orig_h) as f64)).min(1.0);
    let w = ((orig_w as f64 * factor).round() as usize).max(3);
    let h = ((orig_h as f64 * factor).round() as usize).max(3);

    let small_rgba = downsample_rgba(rgba, w, h);
    let mut labels = vec![GC_PR_FGD; w * h];

    let all_opaque_alpha = alpha.map(|a| a.iter().all(|&v| v == 255)).unwrap_or(true);
    if all_opaque_alpha {
        let mut opaque_small = small_rgba.clone();
        for px in opaque_small.data_mut().chunks_exact_mut(4) {
            px[3] = 255;
        }
        let border = border_alpha(&opaque_small, 24);
        for (l, &b) in labels.iter_mut().zip(border.iter()) {
            if b == 0 {
                *l = GC_PR_BGD;
            }
        }
        for x in 0..w {
            labels[x] = GC_BGD;
            labels[(h - 1) * w + x] = GC_BGD;
        }
        for y in 0..h {
            labels[y * w] = GC_BGD;
            labels[y * w + (w - 1)] = GC_BGD;
        }
    } else if let Some(a) = alpha {
        let small_a = resize_u8_bilinear(a, orig_w, orig_h, w, h);
        for (l, &v) in labels.iter_mut().zip(small_a.iter()) {
            if v < 5 {
                *l = GC_BGD;
            } else if v < 128 {
                *l = GC_PR_BGD;
            } else if v > 250 {
                *l = GC_FGD;
            }
        }
    }

    // Transparent input pixels are definite background
    let small_orig_a = resize_channel_nearest(rgba.data(), 3, orig_w, orig_h, w, h);
    for (l, &a) in labels.iter_mut().zip(small_orig_a.iter()) {
        if a == 0 {
            *l = GC_BGD;
        }
    }

    // Apply user marks (max-pooled nearest so thin 1-px strokes survive downsampling)
    if let Some(k) = keep {
        let sk = resize_mask_max(k, orig_w, orig_h, w, h);
        for (l, &v) in labels.iter_mut().zip(sk.iter()) {
            if v > 0 {
                *l = GC_FGD;
            }
        }
    }
    if let Some(e) = erase {
        let se = resize_mask_max(e, orig_w, orig_h, w, h);
        for (l, &v) in labels.iter_mut().zip(se.iter()) {
            if v > 0 {
                *l = GC_BGD;
            }
        }
    }

    let has_bg = labels.iter().any(|&l| l == GC_BGD || l == GC_PR_BGD);
    let has_fg = labels.iter().any(|&l| l == GC_FGD || l == GC_PR_FGD);
    if !has_bg || !has_fg {
        return Err(CutoutError::MissingForegroundOrBackground);
    }

    let pixels: Vec<[f64; 3]> = small_rgba
        .data()
        .chunks_exact(4)
        .map(|px| [px[0] as f64, px[1] as f64, px[2] as f64])
        .collect();

    let beta = compute_beta(&pixels, w, h);
    let nweights = precompute_nweights(&pixels, w, h, beta);

    let mut bg_gmm = Gmm::fit(&pixels, &labels, false);
    let mut fg_gmm = Gmm::fit(&pixels, &labels, true);

    for _iter in 0..4 {
        let mut graph = GridGraph::new(w, h);
        for i in 0..(w * h) {
            let (source_cap, sink_cap) = match labels[i] {
                GC_BGD => (0.0, 9.0 * GAMMA + 1.0),
                GC_FGD => (9.0 * GAMMA + 1.0, 0.0),
                _ => {
                    let from_src = -bg_gmm.prob(pixels[i]).max(1e-12).ln();
                    let to_sink = -fg_gmm.prob(pixels[i]).max(1e-12).ln();
                    (from_src.clamp(0.0, 1e4), to_sink.clamp(0.0, 1e4))
                }
            };
            graph.add_t_link(i, source_cap, sink_cap);
        }
        for &(u, v, cap) in &nweights {
            graph.add_n_link(u, v, cap);
        }

        let in_source = graph.min_cut_source_side();
        for i in 0..(w * h) {
            if labels[i] == GC_PR_BGD || labels[i] == GC_PR_FGD {
                labels[i] = if in_source[i] { GC_PR_FGD } else { GC_PR_BGD };
            }
        }

        bg_gmm = Gmm::fit(&pixels, &labels, false);
        fg_gmm = Gmm::fit(&pixels, &labels, true);
    }

    let small_mask: Vec<u8> = labels
        .iter()
        .map(|&l| if l == GC_FGD || l == GC_PR_FGD { 255 } else { 0 })
        .collect();

    let mut result = resize_u8_bilinear(&small_mask, w, h, orig_w, orig_h);

    // Guarantee exact adherence to explicit original-resolution marks and original transparency
    for (i, out) in result.iter_mut().enumerate() {
        if rgba.data()[i * 4 + 3] == 0 {
            *out = 0;
        }
        if let Some(k) = keep
            && k[i] > 0
        {
            *out = 255;
        }
        if let Some(e) = erase
            && e[i] > 0
        {
            *out = 0;
        }
    }

    Ok(result)
}

#[derive(Clone)]
struct GmmComponent {
    weight: f64,
    mean: [f64; 3],
    inv_cov: [[f64; 3]; 3],
    norm: f64,
}

struct Gmm {
    components: Vec<GmmComponent>,
}

impl Gmm {
    fn fit(pixels: &[[f64; 3]], labels: &[u8], foreground: bool) -> Self {
        let mut samples = Vec::new();
        for (i, &l) in labels.iter().enumerate() {
            let is_fg = l == GC_FGD || l == GC_PR_FGD;
            if is_fg == foreground {
                samples.push(pixels[i]);
            }
        }
        if samples.is_empty() {
            return Self {
                components: Vec::new(),
            };
        }

        // Deterministic initialization via luminance quantiles
        let k = K_COMPONENTS.min(samples.len());
        let mut sorted_idx: Vec<usize> = (0..samples.len()).collect();
        sorted_idx.sort_by(|&a, &b| {
            let la = 0.299 * samples[a][0] + 0.587 * samples[a][1] + 0.114 * samples[a][2];
            let lb = 0.299 * samples[b][0] + 0.587 * samples[b][1] + 0.114 * samples[b][2];
            la.total_cmp(&lb)
        });

        let mut centers = Vec::with_capacity(k);
        for c in 0..k {
            let pos = (c * samples.len() + samples.len() / (2 * k)).min(samples.len() - 1);
            centers.push(samples[sorted_idx[pos]]);
        }

        // 5 iterations of deterministic k-means
        let mut assign = vec![0usize; samples.len()];
        for _ in 0..5 {
            let mut sums = vec![[0.0f64; 3]; k];
            let mut counts = vec![0usize; k];
            for (si, &p) in samples.iter().enumerate() {
                let mut best_c = 0;
                let mut best_d = f64::MAX;
                for (ci, &ctr) in centers.iter().enumerate() {
                    let d = sq_dist3(p, ctr);
                    if d < best_d {
                        best_d = d;
                        best_c = ci;
                    }
                }
                assign[si] = best_c;
                sums[best_c][0] += p[0];
                sums[best_c][1] += p[1];
                sums[best_c][2] += p[2];
                counts[best_c] += 1;
            }
            for ci in 0..k {
                if counts[ci] > 0 {
                    let inv = 1.0 / counts[ci] as f64;
                    centers[ci] = [sums[ci][0] * inv, sums[ci][1] * inv, sums[ci][2] * inv];
                }
            }
        }

        // Build Gaussian parameters per cluster
        let total = samples.len() as f64;
        let mut components = Vec::with_capacity(k);
        for ci in 0..k {
            let mut count = 0usize;
            let mut mean = [0.0f64; 3];
            for (si, &p) in samples.iter().enumerate() {
                if assign[si] == ci {
                    mean[0] += p[0];
                    mean[1] += p[1];
                    mean[2] += p[2];
                    count += 1;
                }
            }
            if count == 0 {
                continue;
            }
            let inv_n = 1.0 / count as f64;
            mean = [mean[0] * inv_n, mean[1] * inv_n, mean[2] * inv_n];

            let mut cov = [[0.0f64; 3]; 3];
            for (si, &p) in samples.iter().enumerate() {
                if assign[si] == ci {
                    let d = [p[0] - mean[0], p[1] - mean[1], p[2] - mean[2]];
                    for r in 0..3 {
                        for c in 0..3 {
                            cov[r][c] += d[r] * d[c];
                        }
                    }
                }
            }
            for (r, row) in cov.iter_mut().enumerate() {
                for cell in row.iter_mut() {
                    *cell *= inv_n;
                }
                row[r] += 1.0; // Regularization prevents singular covariance on flat colors
            }

            let (det, inv_cov) = invert_3x3(cov);
            let weight = count as f64 / total;
            let norm = weight / det.max(1e-9).sqrt();
            components.push(GmmComponent {
                weight,
                mean,
                inv_cov,
                norm,
            });
        }

        Self { components }
    }

    fn prob(&self, px: [f64; 3]) -> f64 {
        let mut sum = 0.0f64;
        for c in &self.components {
            if c.weight <= 0.0 {
                continue;
            }
            let d = [px[0] - c.mean[0], px[1] - c.mean[1], px[2] - c.mean[2]];
            let m = d[0] * (c.inv_cov[0][0] * d[0] + c.inv_cov[0][1] * d[1] + c.inv_cov[0][2] * d[2])
                + d[1] * (c.inv_cov[1][0] * d[0] + c.inv_cov[1][1] * d[1] + c.inv_cov[1][2] * d[2])
                + d[2] * (c.inv_cov[2][0] * d[0] + c.inv_cov[2][1] * d[1] + c.inv_cov[2][2] * d[2]);
            sum += c.norm * (-0.5 * m.max(0.0)).exp();
        }
        sum
    }
}

fn sq_dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dr = a[0] - b[0];
    let dg = a[1] - b[1];
    let db = a[2] - b[2];
    dr * dr + dg * dg + db * db
}

fn invert_3x3(m: [[f64; 3]; 3]) -> (f64, [[f64; 3]; 3]) {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    let inv_det = 1.0 / det.max(1e-9);
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]);
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c20 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let inv = [
        [c00 * inv_det, c10 * inv_det, c20 * inv_det],
        [c01 * inv_det, c11 * inv_det, c21 * inv_det],
        [c02 * inv_det, c12 * inv_det, c22 * inv_det],
    ];
    (det, inv)
}

fn compute_beta(pixels: &[[f64; 3]], w: usize, h: usize) -> f64 {
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for y in 0..h {
        for x in 0..w {
            let p = pixels[y * w + x];
            if x + 1 < w {
                sum += sq_dist3(p, pixels[y * w + x + 1]);
                count += 1;
            }
            if y + 1 < h {
                sum += sq_dist3(p, pixels[(y + 1) * w + x]);
                count += 1;
            }
            if x + 1 < w && y + 1 < h {
                sum += sq_dist3(p, pixels[(y + 1) * w + x + 1]);
                count += 1;
            }
            if x > 0 && y + 1 < h {
                sum += sq_dist3(p, pixels[(y + 1) * w + x - 1]);
                count += 1;
            }
        }
    }
    if sum <= 1e-6 || count == 0 {
        0.0
    } else {
        1.0 / (2.0 * sum / count as f64)
    }
}

fn precompute_nweights(pixels: &[[f64; 3]], w: usize, h: usize, beta: f64) -> Vec<(usize, usize, f64)> {
    let mut edges = Vec::with_capacity(w * h * 4);
    let diag_gamma = GAMMA / std::f64::consts::SQRT_2;
    for y in 0..h {
        for x in 0..w {
            let u = y * w + x;
            let p = pixels[u];
            if x + 1 < w {
                let v = u + 1;
                edges.push((u, v, GAMMA * (-beta * sq_dist3(p, pixels[v])).exp()));
            }
            if y + 1 < h {
                let v = u + w;
                edges.push((u, v, GAMMA * (-beta * sq_dist3(p, pixels[v])).exp()));
            }
            if x + 1 < w && y + 1 < h {
                let v = u + w + 1;
                edges.push((u, v, diag_gamma * (-beta * sq_dist3(p, pixels[v])).exp()));
            }
            if x > 0 && y + 1 < h {
                let v = u + w - 1;
                edges.push((u, v, diag_gamma * (-beta * sq_dist3(p, pixels[v])).exp()));
            }
        }
    }
    edges
}

#[derive(Clone, Copy)]
struct Edge {
    to: u32,
    rev: u32,
    cap: f32,
}

/// Dinic max-flow/min-cut graph with flat adjacency lists for GrabCut.
struct GridGraph {
    src: usize,
    sink: usize,
    adj: Vec<Vec<Edge>>,
}

impl GridGraph {
    fn new(w: usize, h: usize) -> Self {
        let n = w * h;
        let src = n;
        let sink = n + 1;
        let mut adj = vec![Vec::new(); n + 2];
        for list in adj.iter_mut().take(n) {
            list.reserve(10);
        }
        Self { src, sink, adj }
    }

    fn add_dir_edge(&mut self, u: usize, v: usize, cap: f32, rev_cap: f32) {
        if cap <= 0.0 && rev_cap <= 0.0 {
            return;
        }
        let rev_u = self.adj[v].len() as u32;
        let rev_v = self.adj[u].len() as u32;
        self.adj[u].push(Edge {
            to: v as u32,
            rev: rev_u,
            cap,
        });
        self.adj[v].push(Edge {
            to: u as u32,
            rev: rev_v,
            cap: rev_cap,
        });
    }

    fn add_t_link(&mut self, node: usize, source_cap: f64, sink_cap: f64) {
        // Cancel common min(source_cap, sink_cap) immediately to dramatically speed up flow!
        let common = source_cap.min(sink_cap);
        let s_rem = (source_cap - common) as f32;
        let t_rem = (sink_cap - common) as f32;
        if s_rem > 1e-4 {
            self.add_dir_edge(self.src, node, s_rem, 0.0);
        }
        if t_rem > 1e-4 {
            self.add_dir_edge(node, self.sink, t_rem, 0.0);
        }
    }

    fn add_n_link(&mut self, u: usize, v: usize, cap: f64) {
        let c = cap as f32;
        if c > 1e-4 {
            self.add_dir_edge(u, v, c, c);
        }
    }

    fn min_cut_source_side(&mut self) -> Vec<bool> {
        let total_nodes = self.adj.len();
        let mut level = vec![-1i32; total_nodes];
        let mut queue = std::collections::VecDeque::with_capacity(total_nodes);
        let mut it = vec![0usize; total_nodes];

        // Iterative Dinic BFS + DFS
        loop {
            level.fill(-1);
            queue.clear();
            level[self.src] = 0;
            queue.push_back(self.src);
            while let Some(u) = queue.pop_front() {
                if u == self.sink {
                    break;
                }
                let next_lvl = level[u] + 1;
                for e in &self.adj[u] {
                    let v = e.to as usize;
                    if e.cap > 1e-4 && level[v] < 0 {
                        level[v] = next_lvl;
                        queue.push_back(v);
                    }
                }
            }
            if level[self.sink] < 0 {
                break;
            }
            it.fill(0);
            while self.dfs(self.src, f32::MAX, &level, &mut it) > 1e-4 {}
        }

        // Nodes reachable from `src` in residual graph belong to the foreground side
        let mut reachable = vec![false; self.src];
        queue.clear();
        let mut vis = vec![false; total_nodes];
        vis[self.src] = true;
        queue.push_back(self.src);
        while let Some(u) = queue.pop_front() {
            for e in &self.adj[u] {
                let v = e.to as usize;
                if e.cap > 1e-4 && !vis[v] {
                    vis[v] = true;
                    if v < self.src {
                        reachable[v] = true;
                    }
                    queue.push_back(v);
                }
            }
        }
        reachable
    }

    fn dfs(&mut self, u: usize, pushed: f32, level: &[i32], it: &mut [usize]) -> f32 {
        if u == self.sink || pushed <= 1e-4 {
            return pushed;
        }
        while it[u] < self.adj[u].len() {
            let idx = it[u];
            let e = self.adj[u][idx];
            let v = e.to as usize;
            if e.cap > 1e-4 && level[v] == level[u] + 1 {
                let tr = self.dfs(v, pushed.min(e.cap), level, it);
                if tr > 1e-4 {
                    self.adj[u][idx].cap -= tr;
                    let rev = e.rev as usize;
                    self.adj[v][rev].cap += tr;
                    return tr;
                }
            }
            it[u] += 1;
        }
        0.0
    }
}

fn downsample_rgba(rgba: &ImageBuffer, dst_w: usize, dst_h: usize) -> ImageBuffer {
    if rgba.width() as usize == dst_w && rgba.height() as usize == dst_h {
        return rgba.clone();
    }
    rgba.resize_scaled(dst_w as u32, dst_h as u32)
        .unwrap_or_else(|_| rgba.clone())
}

fn resize_u8_bilinear(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    let mut out = vec![0u8; dw * dh];
    let x_scale = sw as f32 / dw as f32;
    let y_scale = sh as f32 / dh as f32;
    for y in 0..dh {
        let fy = ((y as f32 + 0.5) * y_scale - 0.5).clamp(0.0, (sh - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - y0 as f32;
        for x in 0..dw {
            let fx = ((x as f32 + 0.5) * x_scale - 0.5).clamp(0.0, (sw - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = fx - x0 as f32;

            let v00 = src[y0 * sw + x0] as f32;
            let v10 = src[y0 * sw + x1] as f32;
            let v01 = src[y1 * sw + x0] as f32;
            let v11 = src[y1 * sw + x1] as f32;
            let top = v00 * (1.0 - wx) + v10 * wx;
            let bot = v01 * (1.0 - wx) + v11 * wx;
            out[y * dw + x] = (top * (1.0 - wy) + bot * wy).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn resize_channel_nearest(
    rgba: &[u8],
    channel: usize,
    sw: usize,
    sh: usize,
    dw: usize,
    dh: usize,
) -> Vec<u8> {
    let mut out = vec![0u8; dw * dh];
    for y in 0..dh {
        let sy = (y * sh / dh).min(sh - 1);
        for x in 0..dw {
            let sx = (x * sw / dw).min(sw - 1);
            out[y * dw + x] = rgba[(sy * sw + sx) * 4 + channel];
        }
    }
    out
}

fn resize_mask_max(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    let mut out = vec![0u8; dw * dh];
    for sy in 0..sh {
        let dy = (sy * dh / sh).min(dh - 1);
        let srow = sy * sw;
        let drow = dy * dw;
        for sx in 0..sw {
            if src[srow + sx] > 0 {
                let dx = (sx * dw / sw).min(dw - 1);
                out[drow + dx] = 255;
            }
        }
    }
    out
}
