use paint_core::ImageBuffer;

const INF: f32 = 1e20;

/// Exact 1D Felzenszwalb-Huttenlocher squared Euclidean distance transform
/// that also propagates the source coordinate/label of the nearest feature.
fn edt_1d_with_labels(
    f: &[f32],
    in_labels: &[u32],
    out_d: &mut [f32],
    out_labels: &mut [u32],
    v: &mut [usize],
    z: &mut [f32],
) {
    let n = f.len();
    let mut k: usize = 0;
    v[0] = 0;
    z[0] = -INF;
    z[1] = INF;

    for q in 1..n {
        if f[q] >= INF * 0.5 {
            continue;
        }
        let mut s;
        loop {
            let p = v[k];
            if f[p] >= INF * 0.5 {
                if k == 0 {
                    v[0] = q;
                    z[0] = -INF;
                    z[1] = INF;
                    break;
                }
                k -= 1;
                continue;
            }
            s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32))
                / (2.0 * (q as f32 - p as f32));
            if s <= z[k] {
                if k == 0 {
                    v[0] = q;
                    z[0] = -INF;
                    z[1] = INF;
                    break;
                }
                k -= 1;
            } else {
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = INF;
                break;
            }
        }
    }

    let mut kk = 0;
    for q in 0..n {
        while z[kk + 1] < q as f32 {
            kk += 1;
        }
        let p = v[kk];
        let diff = q as f32 - p as f32;
        out_d[q] = diff * diff + f[p];
        out_labels[q] = in_labels[p];
    }
}

/// Unmixes background color from soft edges using exact O(W*H) 2D distance transform with labels.
/// Only originally opaque pixels (`orig_a == 255`) with soft mask (`8 < mask < 245`) are adjusted.
pub fn reduce_color_halo(rgba: &ImageBuffer, mask: &[u8]) -> ImageBuffer {
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;
    let data = rgba.data();

    let mut has_edge = false;
    let mut has_bg = false;
    for i in 0..(w * h) {
        let m = mask[i];
        if m <= 8 {
            has_bg = true;
        } else if m < 245 && data[i * 4 + 3] == 255 {
            has_edge = true;
        }
        if has_edge && has_bg {
            break;
        }
    }
    if !has_edge || !has_bg {
        return rgba.clone();
    }

    let n = w * h;
    let mut dist = vec![INF; n];
    let mut labels = vec![0u32; n];
    for i in 0..n {
        if mask[i] <= 8 {
            dist[i] = 0.0;
            labels[i] = i as u32;
        }
    }

    // Pass 1: Horizontal
    let max_dim = w.max(h);
    let mut f = vec![0.0f32; max_dim];
    let mut l_in = vec![0u32; max_dim];
    let mut d_out = vec![0.0f32; max_dim];
    let mut l_out = vec![0u32; max_dim];
    let mut v = vec![0usize; max_dim];
    let mut z = vec![0.0f32; max_dim + 1];

    for y in 0..h {
        let row = y * w;
        f[..w].copy_from_slice(&dist[row..row + w]);
        l_in[..w].copy_from_slice(&labels[row..row + w]);
        edt_1d_with_labels(
            &f[..w],
            &l_in[..w],
            &mut d_out[..w],
            &mut l_out[..w],
            &mut v[..w],
            &mut z[..=w],
        );
        dist[row..row + w].copy_from_slice(&d_out[..w]);
        labels[row..row + w].copy_from_slice(&l_out[..w]);
    }

    // Pass 2: Vertical
    for x in 0..w {
        for y in 0..h {
            f[y] = dist[y * w + x];
            l_in[y] = labels[y * w + x];
        }
        edt_1d_with_labels(
            &f[..h],
            &l_in[..h],
            &mut d_out[..h],
            &mut l_out[..h],
            &mut v[..h],
            &mut z[..=h],
        );
        for y in 0..h {
            labels[y * w + x] = l_out[y];
        }
    }

    let mut out = rgba.clone();
    let out_data = out.data_mut();
    for i in 0..n {
        let m = mask[i];
        let off = i * 4;
        if m > 8 && m < 245 && data[off + 3] == 255 {
            let bg_idx = labels[i] as usize * 4;
            let alpha = (m as f32) / 255.0;
            let denom = alpha.max(0.04);
            let inv_a = 1.0 - alpha;
            for c in 0..3 {
                let orig = data[off + c] as f32;
                let near = data[bg_idx + c] as f32;
                let est = ((orig - inv_a * near) / denom).clamp(0.0, 255.0);
                out_data[off + c] = est.round() as u8;
            }
        }
    }

    out
}
