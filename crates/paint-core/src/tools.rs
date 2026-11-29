#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Select,
    Pencil,
    Brush,
    Bucket,
    Eraser,
    Picker,
    Magnifier,
    Text,
    Shape(ShapeKind),
}

impl Tool {
    pub fn is_shape(self) -> bool {
        matches!(self, Self::Shape(_))
    }

    pub fn supports_width(self) -> bool {
        matches!(
            self,
            Self::Pencil | Self::Brush | Self::Eraser | Self::Shape(_)
        )
    }

    pub fn supports_outline(self) -> bool {
        self.is_shape()
    }

    pub fn supports_fill(self) -> bool {
        matches!(self, Self::Bucket)
            || matches!(self, Self::Shape(kind) if !matches!(kind, ShapeKind::Line | ShapeKind::Curve))
    }
}

/// Complete MS Paint artistic brush collection plus square brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrushStyle {
    Round,
    Square,
    Airbrush,
    Calligraphy1,
    Calligraphy2,
    Oil,
    Crayon,
    Marker,
    NaturalPencil,
    Watercolor,
}

impl BrushStyle {
    pub const ALL: [Self; 10] = [
        Self::Round,
        Self::Square,
        Self::Calligraphy1,
        Self::Calligraphy2,
        Self::Airbrush,
        Self::Oil,
        Self::Crayon,
        Self::Marker,
        Self::NaturalPencil,
        Self::Watercolor,
    ];

    pub fn icon_key(self) -> &'static str {
        match self {
            Self::Round => "brush_round",
            Self::Square => "brush_square",
            Self::Airbrush => "brush_airbrush",
            Self::Calligraphy1 => "brush_calligraphy1",
            Self::Calligraphy2 => "brush_calligraphy2",
            Self::Oil => "brush_oil",
            Self::Crayon => "brush_crayon",
            Self::Marker => "brush_marker",
            Self::NaturalPencil => "brush_natural_pencil",
            Self::Watercolor => "brush_watercolor",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Round => "Round brush",
            Self::Square => "Square brush",
            Self::Airbrush => "Airbrush",
            Self::Calligraphy1 => "Calligraphy brush 1",
            Self::Calligraphy2 => "Calligraphy brush 2",
            Self::Oil => "Oil brush",
            Self::Crayon => "Crayon",
            Self::Marker => "Marker",
            Self::NaturalPencil => "Natural pencil",
            Self::Watercolor => "Watercolor brush",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EraserShape {
    Round,
    Square,
}

/// Procedural surface textures shared between artistic brushes, shape outlines, and shape fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaTexture {
    Crayon,
    Marker,
    Oil,
    NaturalPencil,
    Watercolor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutlineStyle {
    None,
    Solid,
    Dot,
    Dash,
    DashDot,
    Crayon,
    Marker,
    Oil,
    NaturalPencil,
    Watercolor,
}

impl OutlineStyle {
    pub const ALL: [Self; 10] = [
        Self::None,
        Self::Solid,
        Self::Dot,
        Self::Dash,
        Self::DashDot,
        Self::Crayon,
        Self::Marker,
        Self::Oil,
        Self::NaturalPencil,
        Self::Watercolor,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::None => "No outline",
            Self::Solid => "Solid line",
            Self::Dot => "Dotted line",
            Self::Dash => "Dashed line",
            Self::DashDot => "Dash-dot line",
            Self::Crayon => "Crayon",
            Self::Marker => "Marker",
            Self::Oil => "Oil",
            Self::NaturalPencil => "Natural pencil",
            Self::Watercolor => "Watercolor",
        }
    }

    pub fn texture(self) -> Option<MediaTexture> {
        match self {
            Self::Crayon => Some(MediaTexture::Crayon),
            Self::Marker => Some(MediaTexture::Marker),
            Self::Oil => Some(MediaTexture::Oil),
            Self::NaturalPencil => Some(MediaTexture::NaturalPencil),
            Self::Watercolor => Some(MediaTexture::Watercolor),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FillStyle {
    None,
    Solid,
    Crayon,
    Marker,
    Oil,
    NaturalPencil,
    Watercolor,
}

impl FillStyle {
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Solid,
        Self::Crayon,
        Self::Marker,
        Self::Oil,
        Self::NaturalPencil,
        Self::Watercolor,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::None => "No fill",
            Self::Solid => "Solid color",
            Self::Crayon => "Crayon",
            Self::Marker => "Marker",
            Self::Oil => "Oil",
            Self::NaturalPencil => "Natural pencil",
            Self::Watercolor => "Watercolor",
        }
    }

    pub fn is_filled(self) -> bool {
        self != Self::None
    }

    pub fn texture(self) -> Option<MediaTexture> {
        match self {
            Self::Crayon => Some(MediaTexture::Crayon),
            Self::Marker => Some(MediaTexture::Marker),
            Self::Oil => Some(MediaTexture::Oil),
            Self::NaturalPencil => Some(MediaTexture::NaturalPencil),
            Self::Watercolor => Some(MediaTexture::Watercolor),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShapeKind {
    Line,
    Curve,
    Ellipse,
    Rectangle,
    RoundedRect,
    Polygon,
    Triangle,
    RightTriangle,
    Trapezoid,
    Diamond,
    Pentagon,
    Hexagon,
    ArrowRight,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    Star4,
    Star5,
    Star6,
    Speech,
    OvalSpeech,
    Cloud,
    Heart,
    Lightning,
}

impl ShapeKind {
    /// Complete 24-shape gallery (all 23 MS Paint shapes + Trapezoid, arranged 3×8 in ribbon).
    pub const GALLERY: [Self; 24] = [
        Self::Line,
        Self::Curve,
        Self::Ellipse,
        Self::Rectangle,
        Self::RoundedRect,
        Self::Polygon,
        Self::Triangle,
        Self::RightTriangle,
        Self::Diamond,
        Self::Pentagon,
        Self::Hexagon,
        Self::Trapezoid,
        Self::ArrowRight,
        Self::ArrowLeft,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::Star4,
        Self::Star5,
        Self::Star6,
        Self::Speech,
        Self::OvalSpeech,
        Self::Cloud,
        Self::Heart,
        Self::Lightning,
    ];

    /// All shapes supported by the rasterizer.
    pub const ALL: [Self; 24] = Self::GALLERY;

    pub fn icon_key(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Curve => "curve",
            Self::Ellipse => "ellipse",
            Self::Rectangle => "rectangle",
            Self::RoundedRect => "rounded",
            Self::Polygon => "polygon",
            Self::Triangle => "triangle",
            Self::RightTriangle => "righttriangle",
            Self::Trapezoid => "trapezoid",
            Self::Diamond => "diamond",
            Self::Pentagon => "pentagon",
            Self::Hexagon => "hexagon",
            Self::ArrowRight => "arrow",
            Self::ArrowLeft => "arrowleft",
            Self::ArrowUp => "arrowup",
            Self::ArrowDown => "arrowdown",
            Self::Star4 => "star4",
            Self::Star5 => "star",
            Self::Star6 => "star6",
            Self::Speech => "speech",
            Self::OvalSpeech => "ovalspeech",
            Self::Cloud => "cloud",
            Self::Heart => "heart",
            Self::Lightning => "lightning",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Curve => "Curve",
            Self::Ellipse => "Ellipse",
            Self::Rectangle => "Rectangle",
            Self::RoundedRect => "Rounded",
            Self::Polygon => "Polygon",
            Self::Triangle => "Triangle",
            Self::RightTriangle => "Right triangle",
            Self::Trapezoid => "Trapezoid",
            Self::Diamond => "Diamond",
            Self::Pentagon => "Pentagon",
            Self::Hexagon => "Hexagon",
            Self::ArrowRight => "Right arrow",
            Self::ArrowLeft => "Left arrow",
            Self::ArrowUp => "Up arrow",
            Self::ArrowDown => "Down arrow",
            Self::Star4 => "4-point star",
            Self::Star5 => "5-point star",
            Self::Star6 => "6-point star",
            Self::Speech => "Speech bubble",
            Self::OvalSpeech => "Oval callout",
            Self::Cloud => "Cloud callout",
            Self::Heart => "Heart",
            Self::Lightning => "Lightning bolt",
        }
    }
}
