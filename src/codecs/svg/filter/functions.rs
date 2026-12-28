//! The `filter` property: a list of `url()` references and CSS filter functions (the grammar of svgtypes).

use super::{
    Filter, Input, Node, Primitive, Subregion, TransferFunction,
    matrices::{self},
};
use crate::codecs::svg::{
    attr::{Color, Length, LengthUnit, Measure, Scanner, scan_color},
    build::Scope,
    tree::Rect,
    units::Axis,
};

const CURRENT_COLOR: &str = "currentColor";
const NONE: &str = "none";
const ZERO: Measure<'static> = Measure::Length(Length {
    number: 0.0,
    unit: LengthUnit::None,
});

#[derive(Clone, Copy)]
pub(super) enum Function<'t> {
    Blur(Measure<'t>),
    DropShadow {
        /// `None` for `currentColor` and for a missing colour.
        color: Option<Color>,
        dx: Measure<'t>,
        dy: Measure<'t>,
        std_dev: Measure<'t>,
    },
    Brightness(f32),
    Contrast(f32),
    Grayscale(f32),
    HueRotate(f32),
    Invert(f32),
    Opacity(f32),
    Sepia(f32),
    Saturate(f32),
    Url(&'t str),
}

/// The items of a `filter` property; `None` for a value that does not parse (the whole property is then ignored).
pub(super) fn parse_list(text: &str) -> Option<Vec<Function<'_>>> {
    let mut s = Scanner::new(text);
    s.skip_spaces();
    if s.starts_with(NONE) {
        s.skip(NONE.len());
        s.skip_spaces();
        return s.at_end().then(Vec::new);
    }
    let mut out = Vec::new();
    while !s.at_end() {
        out.push(item(&mut s)?);
        s.skip_spaces();
    }
    Some(out)
}

fn item<'t>(s: &mut Scanner<'t>) -> Option<Function<'t>> {
    let name = s.take_while(|c| c.is_ascii_alphanumeric() || c == b'-');
    s.skip_spaces();
    s.expect(b'(')?;
    s.skip_spaces();
    let empty = s.peek() == Some(b')');
    let function = match name {
        "blur" => Function::Blur(if empty { ZERO } else { positive_length(s)? }),
        "drop-shadow" => drop_shadow(s)?,
        "hue-rotate" => Function::HueRotate(if empty { 0.0 } else { angle(s)? }),
        "brightness" => Function::Brightness(amount(s)?),
        "contrast" => Function::Contrast(amount(s)?),
        "grayscale" => Function::Grayscale(amount(s)?),
        "invert" => Function::Invert(amount(s)?),
        "opacity" => Function::Opacity(amount(s)?),
        "saturate" => Function::Saturate(amount(s)?),
        "sepia" => Function::Sepia(amount(s)?),
        "url" => {
            s.expect(b'#')?;
            let id = s.take_while(|c| c != b' ' && c != b')');
            if id.is_empty() {
                return None;
            }
            Function::Url(id)
        }
        _ => return None,
    };
    s.skip_spaces();
    s.expect(b')')?;
    Some(function)
}

fn amount(s: &mut Scanner) -> Option<f32> {
    if s.peek() == Some(b')') {
        return Some(1.0);
    }
    let n = s.number_or_percent()?;
    (!n.is_sign_negative()).then_some(n as f32)
}

fn length<'t>(s: &mut Scanner<'t>) -> Option<Measure<'t>> {
    s.measure()
        .filter(|m| !matches!(m, Measure::Length(l) if l.unit == LengthUnit::Percent))
}

fn positive_length<'t>(s: &mut Scanner<'t>) -> Option<Measure<'t>> {
    length(s).filter(|m| !matches!(m, Measure::Length(l) if l.number.is_sign_negative()))
}

fn angle(s: &mut Scanner) -> Option<f32> {
    s.skip_spaces();
    let before = *s;
    let degrees = s.angle_degrees()?;
    let mut digits = before;
    let number = digits.number()?;
    let has_unit = s.rest().len() != digits.rest().len();
    (has_unit || number == 0.0).then_some(degrees as f32)
}

fn color_at(s: &mut Scanner) -> Option<Color> {
    let mut trial = *s;
    let color = scan_color(&mut trial)?;
    *s = trial;
    Some(color)
}

fn drop_shadow<'t>(s: &mut Scanner<'t>) -> Option<Function<'t>> {
    if s.peek() == Some(b')') {
        return None;
    }
    let mut color = color_at(s);
    let mut current = false;
    if color.is_some() {
        s.skip_spaces();
    } else if s.starts_with(CURRENT_COLOR) {
        s.skip(CURRENT_COLOR.len());
        current = true;
        s.skip_spaces();
    }
    let dx = length(s)?;
    s.skip_spaces();
    let dy = length(s)?;
    s.skip_spaces();
    let mut std_dev = ZERO;
    let mut trial = *s;
    if let Some(v) = positive_length(&mut trial) {
        std_dev = v;
        *s = trial;
        s.skip_spaces();
    }
    if color.is_none() && !current {
        if let Some(c) = color_at(s) {
            color = Some(c);
            s.skip_spaces();
        } else if s.starts_with(CURRENT_COLOR) {
            s.skip(CURRENT_COLOR.len());
        }
    }
    Some(Function::DropShadow { color, dx, dy, std_dev })
}

/// Content a blur or a shadow spreads over, as a fraction of the bounding box on each side.
const SPREAD_REGION: [f32; 4] = [-0.5, -0.5, 2.0, 2.0];
const DEFAULT_REGION: [f32; 4] = [-0.1, -0.1, 1.2, 1.2];

fn rgb_transfer(f: &TransferFunction) -> [TransferFunction; 4] {
    [f.clone(), f.clone(), f.clone(), TransferFunction::Identity]
}

fn primitive_of(function: Function<'_>, scope: &Scope) -> Primitive {
    let units = scope.units();
    let user = |m: Measure, axis| units.measure(m, axis).unwrap_or(0.0) as f32;
    match function {
        Function::Blur(l) => {
            let s = user(l, Axis::X).max(0.0);
            Primitive::GaussianBlur { std_dev: [s, s] }
        }
        Function::DropShadow { color, dx, dy, std_dev } => {
            let c = color.unwrap_or(scope.style.color);
            let s = user(std_dev, Axis::X).max(0.0);
            Primitive::DropShadow {
                dx: user(dx, Axis::X),
                dy: user(dy, Axis::Y),
                std_dev: [s, s],
                color: [c.red, c.green, c.blue, c.alpha].map(|v| f32::from(v) / 255.0),
            }
        }
        Function::Brightness(a) => Primitive::ComponentTransfer(rgb_transfer(&TransferFunction::Linear {
            slope: a,
            intercept: 0.0,
        })),
        Function::Contrast(a) => Primitive::ComponentTransfer(rgb_transfer(&TransferFunction::Linear {
            slope: a,
            intercept: -(0.5 * a) + 0.5,
        })),
        Function::Invert(a) => {
            let a = a.min(1.0);
            Primitive::ComponentTransfer(rgb_transfer(&TransferFunction::Table(vec![a, 1.0 - a])))
        }
        Function::Opacity(a) => {
            let [r, g, b, _] = rgb_transfer(&TransferFunction::Identity);
            Primitive::ComponentTransfer([r, g, b, TransferFunction::Table(vec![0.0, a.min(1.0)])])
        }
        Function::Grayscale(a) => Primitive::ColorMatrix(matrices::grayscale(a)),
        Function::Sepia(a) => Primitive::ColorMatrix(matrices::sepia(a)),
        Function::HueRotate(degrees) => Primitive::ColorMatrix(matrices::hue_rotate(degrees)),
        Function::Saturate(a) => Primitive::ColorMatrix(matrices::saturate(a)),
        Function::Url(_) => Primitive::ColorMatrix(matrices::IDENTITY),
    }
}

/// A one-primitive filter for a CSS function applied to an element with the object bounding box `bbox`.
pub(super) fn filter_of(function: Function<'_>, scope: &Scope, bbox: Rect) -> Filter {
    let [x, y, w, h] = match function {
        Function::Blur(_) | Function::DropShadow { .. } => SPREAD_REGION,
        _ => DEFAULT_REGION,
    };
    Filter {
        region: Rect {
            x: bbox.x + x * bbox.width,
            y: bbox.y + y * bbox.height,
            width: w * bbox.width,
            height: h * bbox.height,
        },
        nodes: vec![Node {
            primitive: primitive_of(function, scope),
            inputs: vec![Input::SourceGraphic],
            subregion: Subregion::default(),
            linear_rgb: false,
        }],
    }
}
