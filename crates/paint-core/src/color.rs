/// Straight-alpha RGBA8 color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    pub const fn from_array(px: [u8; 4]) -> Self {
        Self {
            r: px[0],
            g: px[1],
            b: px[2],
            a: px[3],
        }
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.strip_prefix('#').unwrap_or(hex);
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::new(r, g, b, a))
            }
            _ => None,
        }
    }

    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn to_skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.r, self.g, self.b, self.a)
    }

    /// Porter-Duff SourceOver blending of `src` over `dst` in straight-alpha space.
    #[inline]
    pub fn blend_over(dst: Self, src: Self) -> Self {
        if src.a == 0 {
            return dst;
        }
        if src.a == 255 || dst.a == 0 {
            return src;
        }
        let sa = src.a as f32 / 255.0;
        let da = dst.a as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 0.0 {
            return Self::TRANSPARENT;
        }
        let inv = 1.0 - sa;
        let r = (src.r as f32 * sa + dst.r as f32 * da * inv) / out_a;
        let g = (src.g as f32 * sa + dst.g as f32 * da * inv) / out_a;
        let b = (src.b as f32 * sa + dst.b as f32 * da * inv) / out_a;
        Self {
            r: r.round().clamp(0.0, 255.0) as u8,
            g: g.round().clamp(0.0, 255.0) as u8,
            b: b.round().clamp(0.0, 255.0) as u8,
            a: (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }

    /// Porter-Duff DestinationOut: reduces destination alpha by `erase_alpha`.
    #[inline]
    pub fn destination_out(dst: Self, erase_alpha: u8) -> Self {
        if erase_alpha == 0 || dst.a == 0 {
            return dst;
        }
        if erase_alpha == 255 {
            return Self::TRANSPARENT;
        }
        let keep = 255u32 - erase_alpha as u32;
        let new_a = ((dst.a as u32 * keep + 127) / 255) as u8;
        if new_a == 0 {
            Self::TRANSPARENT
        } else {
            Self { a: new_a, ..dst }
        }
    }
}

/// Classic 20-color Paint palette (plus slot 21 = Transparent in the UI).
pub const DEFAULT_PALETTE: [Rgba; 20] = [
    Rgba::rgb(0x00, 0x00, 0x00),
    Rgba::rgb(0x7f, 0x7f, 0x7f),
    Rgba::rgb(0x88, 0x00, 0x15),
    Rgba::rgb(0xed, 0x1c, 0x24),
    Rgba::rgb(0xff, 0x7f, 0x27),
    Rgba::rgb(0xff, 0xf2, 0x00),
    Rgba::rgb(0x22, 0xb1, 0x4c),
    Rgba::rgb(0x00, 0xa2, 0xe8),
    Rgba::rgb(0x3f, 0x48, 0xcc),
    Rgba::rgb(0xa3, 0x49, 0xa4),
    Rgba::rgb(0xff, 0xff, 0xff),
    Rgba::rgb(0xc3, 0xc3, 0xc3),
    Rgba::rgb(0xb9, 0x7a, 0x57),
    Rgba::rgb(0xff, 0xae, 0xc9),
    Rgba::rgb(0xff, 0xc9, 0x0e),
    Rgba::rgb(0xef, 0xe4, 0xb0),
    Rgba::rgb(0xb5, 0xe6, 0x1d),
    Rgba::rgb(0x99, 0xd9, 0xea),
    Rgba::rgb(0x70, 0x92, 0xbe),
    Rgba::rgb(0xc8, 0xbf, 0xe7),
];
