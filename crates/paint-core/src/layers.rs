use crate::color::Rgba;
use crate::image_buf::ImageBuffer;

/// Supported per-layer blend modes (compatible with OpenRaster `composite-op` attributes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
}

impl BlendMode {
    pub const ALL: [Self; 4] = [Self::Normal, Self::Multiply, Self::Screen, Self::Overlay];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Screen => "Screen",
            Self::Overlay => "Overlay",
        }
    }

    pub fn ora_composite_op(self) -> &'static str {
        match self {
            Self::Normal => "svg:src-over",
            Self::Multiply => "svg:multiply",
            Self::Screen => "svg:screen",
            Self::Overlay => "svg:overlay",
        }
    }

    pub fn from_ora_composite_op(op: &str) -> Self {
        match op.trim() {
            "svg:multiply" => Self::Multiply,
            "svg:screen" => Self::Screen,
            "svg:overlay" => Self::Overlay,
            _ => Self::Normal,
        }
    }
}

/// Single raster layer inside a multi-layer document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    /// Layer opacity percentage (`0..=100`).
    pub opacity: u8,
    pub blend_mode: BlendMode,
    pub image: ImageBuffer,
}

impl Layer {
    pub fn new(id: u64, name: impl Into<String>, image: ImageBuffer) -> Self {
        Self {
            id,
            name: name.into(),
            visible: true,
            opacity: 100,
            blend_mode: BlendMode::Normal,
            image,
        }
    }

    pub fn byte_len(&self) -> usize {
        self.image.byte_len()
    }
}

/// Composites `src` onto `dst` in-place using `blend_mode` and `opacity` (`0..=100`).
/// Both images are expected to have identical dimensions; overlapping area is blended.
pub fn composite_layer_onto(
    dst: &mut ImageBuffer,
    src: &ImageBuffer,
    opacity: u8,
    blend_mode: BlendMode,
) {
    if opacity == 0 {
        return;
    }
    let op = opacity.min(100) as f32 / 100.0;
    let w = dst.width().min(src.width()) as usize;
    let h = dst.height().min(src.height()) as usize;
    let dst_w = dst.width() as usize;
    let src_w = src.width() as usize;
    let dst_data = dst.data_mut();
    let src_data = src.data();

    for y in 0..h {
        let d_row = y * dst_w * 4;
        let s_row = y * src_w * 4;
        for x in 0..w {
            let si = s_row + x * 4;
            let raw_sa = src_data[si + 3];
            if raw_sa == 0 {
                continue;
            }
            let sa = (raw_sa as f32 / 255.0) * op;
            if sa <= 0.0 {
                continue;
            }
            let di = d_row + x * 4;
            let da = dst_data[di + 3] as f32 / 255.0;

            let sr = src_data[si] as f32 / 255.0;
            let sg = src_data[si + 1] as f32 / 255.0;
            let sb = src_data[si + 2] as f32 / 255.0;

            if da <= 0.0 {
                dst_data[di] = src_data[si];
                dst_data[di + 1] = src_data[si + 1];
                dst_data[di + 2] = src_data[si + 2];
                dst_data[di + 3] = (sa * 255.0).round().clamp(0.0, 255.0) as u8;
                continue;
            }

            let dr = dst_data[di] as f32 / 255.0;
            let dg = dst_data[di + 1] as f32 / 255.0;
            let db = dst_data[di + 2] as f32 / 255.0;

            let (br, bg, bb) = match blend_mode {
                BlendMode::Normal => (sr, sg, sb),
                BlendMode::Multiply => (dr * sr, dg * sg, db * sb),
                BlendMode::Screen => (
                    1.0 - (1.0 - dr) * (1.0 - sr),
                    1.0 - (1.0 - dg) * (1.0 - sg),
                    1.0 - (1.0 - db) * (1.0 - sb),
                ),
                BlendMode::Overlay => (
                    overlay_channel(dr, sr),
                    overlay_channel(dg, sg),
                    overlay_channel(db, sb),
                ),
            };

            // W3C Compositing and Blending Level 1 formula:
            // C_r = (1 - a_s) * a_b * C_b + (1 - a_b) * a_s * C_s + a_b * a_s * B(C_b, C_s)
            // a_r = a_s + a_b * (1 - a_s)
            let out_a = sa + da * (1.0 - sa);
            if out_a <= 1e-6 {
                dst_data[di..di + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let w_dst = (1.0 - sa) * da;
            let w_src = (1.0 - da) * sa;
            let w_blend = da * sa;
            let or = (w_dst * dr + w_src * sr + w_blend * br) / out_a;
            let og = (w_dst * dg + w_src * sg + w_blend * bg) / out_a;
            let ob = (w_dst * db + w_src * sb + w_blend * bb) / out_a;

            dst_data[di] = (or * 255.0).round().clamp(0.0, 255.0) as u8;
            dst_data[di + 1] = (og * 255.0).round().clamp(0.0, 255.0) as u8;
            dst_data[di + 2] = (ob * 255.0).round().clamp(0.0, 255.0) as u8;
            dst_data[di + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[inline]
fn overlay_channel(dst: f32, src: f32) -> f32 {
    if dst <= 0.5 {
        2.0 * dst * src
    } else {
        1.0 - 2.0 * (1.0 - dst) * (1.0 - src)
    }
}

/// Composites a bottom-to-top slice of layers into a single flat RGBA `ImageBuffer`.
pub fn blend_layers(width: u32, height: u32, layers: &[Layer]) -> ImageBuffer {
    if layers.len() == 1 {
        let l = &layers[0];
        if !l.visible || l.opacity == 0 {
            return ImageBuffer::blank(width, height, Rgba::TRANSPARENT);
        }
        if l.opacity == 100 && l.blend_mode == BlendMode::Normal {
            return l.image.clone();
        }
    }

    let mut out = ImageBuffer::blank(width, height, Rgba::TRANSPARENT);
    for layer in layers {
        if !layer.visible || layer.opacity == 0 {
            continue;
        }
        composite_layer_onto(&mut out, &layer.image, layer.opacity, layer.blend_mode);
    }
    out
}
