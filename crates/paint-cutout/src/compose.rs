use paint_core::ImageBuffer;

use crate::halo::reduce_color_halo;
use crate::morphology::{dilate_ellipse, erode_ellipse, gaussian_blur_u8};

#[derive(Debug, Clone, Copy, Default)]
pub struct ComposeOptions {
    pub feather: usize,
    pub shift: i32,
    pub decontaminate: bool,
}

/// Composes final cutout RGBA image from `rgba` + `alpha` + explicit `keep`/`erase` masks.
/// Never turns originally transparent pixels opaque.
pub fn compose(
    rgba: &ImageBuffer,
    alpha: &[u8],
    keep: Option<&[u8]>,
    erase: Option<&[u8]>,
    options: ComposeOptions,
) -> ImageBuffer {
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;

    let mut mask = if options.shift > 0 {
        dilate_ellipse(alpha, w, h, options.shift)
    } else if options.shift < 0 {
        erode_ellipse(alpha, w, h, -options.shift)
    } else {
        alpha.to_vec()
    };

    if options.feather > 0 {
        mask = gaussian_blur_u8(&mask, w, h, options.feather);
    }

    if let Some(k) = keep {
        for (m, &kv) in mask.iter_mut().zip(k.iter()) {
            if kv > 0 {
                *m = 255;
            }
        }
    }
    if let Some(e) = erase {
        for (m, &ev) in mask.iter_mut().zip(e.iter()) {
            if ev > 0 {
                *m = 0;
            }
        }
    }

    let mut result = if options.decontaminate {
        reduce_color_halo(rgba, &mask)
    } else {
        rgba.clone()
    };

    let src_data = rgba.data();
    let dst_data = result.data_mut();
    for i in 0..(w * h) {
        let orig_a = src_data[i * 4 + 3] as u16;
        let m = mask[i] as u16;
        dst_data[i * 4 + 3] = ((orig_a * m + 127) / 255) as u8;
    }

    result
}
