//! `transform`, `transform-origin`, `viewBox` and `preserveAspectRatio`.

use super::{
    length::{Length, LengthUnit},
    scan::Scanner,
};

/// The matrix `[a c e; b d f]` of an SVG transform list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct TransformMatrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl TransformMatrix {
    const IDENTITY: Self = Self::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

    const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    #[allow(clippy::suspicious_operation_groupings, reason = "matrix product")]
    fn then(&self, o: &Self) -> Self {
        Self {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            e: self.a * o.e + self.c * o.f + self.e,
            f: self.b * o.e + self.d * o.f + self.f,
        }
    }

    fn rotation(degrees: f64) -> Self {
        let (b, a) = degrees.to_radians().sin_cos();
        Self::new(a, b, -b, a, 0.0, 0.0)
    }
}

fn transform_item(s: &mut Scanner, ts: &mut TransformMatrix) -> Option<()> {
    let name = s.take_while(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_');
    s.skip_spaces();
    s.expect(b'(')?;
    let item = match name {
        "matrix" => {
            let mut v = [0.0; 6];
            for slot in &mut v {
                *slot = s.list_number()?;
            }
            TransformMatrix::new(v[0], v[1], v[2], v[3], v[4], v[5])
        }
        "translate" => {
            let x = s.list_px()?;
            s.skip_spaces();
            let y = if s.peek() == Some(b')') { 0.0 } else { s.list_px()? };
            TransformMatrix::new(1.0, 0.0, 0.0, 1.0, x, y)
        }
        "translate3d" => {
            let (x, y) = (s.list_px()?, s.list_px()?);
            s.list_px()?;
            TransformMatrix::new(1.0, 0.0, 0.0, 1.0, x, y)
        }
        "translateZ" => {
            s.list_px()?;
            TransformMatrix::IDENTITY
        }
        "scale3d" => {
            let (x, y) = (s.list_number()?, s.list_number()?);
            s.list_number()?;
            TransformMatrix::new(x, 0.0, 0.0, y, 0.0, 0.0)
        }
        "scaleZ" => {
            s.list_number()?;
            TransformMatrix::IDENTITY
        }
        "rotateZ" => TransformMatrix::rotation(s.list_angle_degrees()?),
        "translateX" => TransformMatrix::new(1.0, 0.0, 0.0, 1.0, s.list_px()?, 0.0),
        "translateY" => TransformMatrix::new(1.0, 0.0, 0.0, 1.0, 0.0, s.list_px()?),
        "scaleX" => TransformMatrix::new(s.list_number()?, 0.0, 0.0, 1.0, 0.0, 0.0),
        "scaleY" => TransformMatrix::new(1.0, 0.0, 0.0, s.list_number()?, 0.0, 0.0),
        "scale" => {
            let x = s.list_number()?;
            s.skip_spaces();
            let y = if s.peek() == Some(b')') { x } else { s.list_number()? };
            TransformMatrix::new(x, 0.0, 0.0, y, 0.0, 0.0)
        }
        "rotate" => {
            let angle = s.list_angle_degrees()?;
            s.skip_spaces();
            if s.peek() == Some(b')') {
                TransformMatrix::rotation(angle)
            } else {
                let (cx, cy) = (s.list_number()?, s.list_number()?);
                TransformMatrix::new(1.0, 0.0, 0.0, 1.0, cx, cy)
                    .then(&TransformMatrix::rotation(angle))
                    .then(&TransformMatrix::new(1.0, 0.0, 0.0, 1.0, -cx, -cy))
            }
        }
        "skewX" => TransformMatrix::new(1.0, 0.0, s.list_angle_degrees()?.to_radians().tan(), 1.0, 0.0, 0.0),
        "skewY" => TransformMatrix::new(1.0, s.list_angle_degrees()?.to_radians().tan(), 0.0, 1.0, 0.0, 0.0),
        "skew" => {
            let x = s.list_angle_degrees()?;
            s.skip_spaces();
            let y = if s.peek() == Some(b')') {
                0.0
            } else {
                s.list_angle_degrees()?
            };
            TransformMatrix::new(1.0, y.to_radians().tan(), x.to_radians().tan(), 1.0, 0.0, 0.0)
        }
        _ => return None,
    };
    s.skip_spaces();
    s.expect(b')')?;
    s.skip_spaces();
    s.list_separator();
    *ts = ts.then(&item);
    Some(())
}

/// `None` when any item of the list is invalid; an empty list is the identity.
pub(crate) fn parse_transform(text: &str) -> Option<TransformMatrix> {
    let mut s = Scanner::new(text);
    let mut ts = TransformMatrix::IDENTITY;
    loop {
        s.skip_spaces();
        if s.at_end() {
            return Some(ts);
        }
        transform_item(&mut s, &mut ts)?;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Keyword {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

const KEYWORDS: [(&str, Keyword); 5] = [
    ("left", Keyword::Left),
    ("right", Keyword::Right),
    ("top", Keyword::Top),
    ("bottom", Keyword::Bottom),
    ("center", Keyword::Center),
];

impl Keyword {
    fn horizontal(self) -> bool {
        matches!(self, Self::Center | Self::Left | Self::Right)
    }

    fn vertical(self) -> bool {
        matches!(self, Self::Center | Self::Top | Self::Bottom)
    }

    fn length(self) -> Length {
        let percent = match self {
            Self::Left | Self::Top => 0.0,
            Self::Right | Self::Bottom => 100.0,
            Self::Center => 50.0,
        };
        Length::new(percent, LengthUnit::Percent)
    }
}

#[derive(Clone, Copy)]
enum Position {
    Length(Length),
    Keyword(Keyword),
}

impl Position {
    fn horizontal(self) -> bool {
        matches!(self, Self::Length(_)) || matches!(self, Self::Keyword(k) if k.horizontal())
    }

    fn vertical(self) -> bool {
        matches!(self, Self::Length(_)) || matches!(self, Self::Keyword(k) if k.vertical())
    }

    fn is_centre_or_length(self) -> bool {
        matches!(self, Self::Length(_) | Self::Keyword(Keyword::Center))
    }

    fn length(self) -> Length {
        match self {
            Self::Length(l) => l,
            Self::Keyword(k) => k.length(),
        }
    }
}

fn position(s: &mut Scanner) -> Option<Position> {
    s.skip_spaces();
    for (name, keyword) in KEYWORDS {
        if s.starts_with(name) {
            s.skip(name.len());
            return Some(Position::Keyword(keyword));
        }
    }
    s.length().map(Position::Length)
}

/// The horizontal and vertical offsets of `transform-origin` (the z offset is validated and dropped).
pub(crate) fn parse_transform_origin(text: &str) -> Option<(Length, Length)> {
    let mut s = Scanner::new(text);
    s.skip_spaces();
    if s.at_end() {
        return None;
    }
    let first = position(&mut s)?;
    let mut second = None;
    let mut third = None;
    if !s.at_end() {
        s.skip_spaces();
        s.list_separator();
        second = Some(position(&mut s)?);
    }
    if !s.at_end() {
        s.skip_spaces();
        s.list_separator();
        third = Some(s.length()?);
    }
    s.skip_spaces();
    if !s.at_end() {
        return None;
    }
    let centre = Keyword::Center.length();
    let Some(second) = second else {
        return Some(if first.horizontal() {
            (first.length(), centre)
        } else {
            (centre, first.length())
        });
    };
    if third.is_some_and(|z| z.unit == LengthUnit::Percent) {
        return None;
    }
    let neutral = first.is_centre_or_length() && second.is_centre_or_length();
    let in_order = first.horizontal() && second.vertical();
    if neutral || in_order {
        Some((first.length(), second.length()))
    } else if first.vertical() && second.horizontal() {
        Some((second.length(), first.length()))
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct ViewBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub(crate) fn parse_view_box(text: &str) -> Option<ViewBox> {
    let mut s = Scanner::new(text);
    let (x, y) = (s.list_number()?, s.list_number()?);
    let (w, h) = (s.list_number()?, s.list_number()?);
    (w > 0.0 && h > 0.0).then_some(ViewBox { x, y, w, h })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Align {
    None,
    XMinYMin,
    XMidYMin,
    XMaxYMin,
    XMinYMid,
    XMidYMid,
    XMaxYMid,
    XMinYMax,
    XMidYMax,
    XMaxYMax,
}

const ALIGNS: [(&str, Align); 10] = [
    ("none", Align::None),
    ("xMinYMin", Align::XMinYMin),
    ("xMidYMin", Align::XMidYMin),
    ("xMaxYMin", Align::XMaxYMin),
    ("xMinYMid", Align::XMinYMid),
    ("xMidYMid", Align::XMidYMid),
    ("xMaxYMid", Align::XMaxYMid),
    ("xMinYMax", Align::XMinYMax),
    ("xMidYMax", Align::XMidYMax),
    ("xMaxYMax", Align::XMaxYMax),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AspectRatio {
    pub align: Align,
    pub slice: bool,
}

impl Default for AspectRatio {
    fn default() -> Self {
        Self {
            align: Align::XMidYMid,
            slice: false,
        }
    }
}

const DEFER: &str = "defer";
const MEET: &str = "meet";
const SLICE: &str = "slice";

pub(crate) fn parse_aspect_ratio(text: &str) -> Option<AspectRatio> {
    let mut s = Scanner::new(text);
    s.skip_spaces();
    if s.starts_with(DEFER) {
        s.skip(DEFER.len());
        s.expect(b' ')?;
        s.skip_spaces();
    }
    let word = |s: &mut Scanner<'_>| {
        s.take_while(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            .to_owned()
    };
    let align_word = word(&mut s);
    let align = ALIGNS.iter().find(|(name, _)| *name == align_word)?.1;
    s.skip_spaces();
    let mut slice = false;
    if !s.at_end() {
        match word(&mut s).as_str() {
            MEET | "" => {}
            SLICE => slice = true,
            _ => return None,
        }
    }
    Some(AspectRatio { align, slice })
}
