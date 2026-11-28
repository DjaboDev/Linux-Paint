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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrushStyle {
    Round,
    Square,
    Airbrush,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EraserShape {
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OutlineStyle {
    None,
    Solid,
    Dot,
    Dash,
    DashDot,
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
}

impl ShapeKind {
    /// Shapes displayed in the 3x7 ribbon gallery (21 shapes, matching v0.4.1).
    pub const GALLERY: [Self; 21] = [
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
    ];

    /// All shapes supported by the rasterizer, including Trapezoid.
    pub const ALL: [Self; 22] = [
        Self::Line,
        Self::Curve,
        Self::Ellipse,
        Self::Rectangle,
        Self::RoundedRect,
        Self::Polygon,
        Self::Triangle,
        Self::RightTriangle,
        Self::Trapezoid,
        Self::Diamond,
        Self::Pentagon,
        Self::Hexagon,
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
    ];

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
        }
    }
}
