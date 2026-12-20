//! CSS Color 4 functions: `lab()`, `lch()`, `oklab()`, `oklch()`, `color()`, `color-mix()` and `light-dark()`, converted to sRGB (out of gamut values are clipped).

use super::{color::Color, scan::Scanner};

const MAX_DEPTH: usize = 8;
const NONE: &str = "none";
const FULL: f64 = 100.0;

const LAB_AB_RANGE: f64 = 125.0;
const LCH_CHROMA_RANGE: f64 = 150.0;
const OKLAB_AB_RANGE: f64 = 0.4;
const KAPPA: f64 = 24389.0 / 27.0;
const EPSILON: f64 = 216.0 / 24389.0;
const D50: [f64; 3] = [0.964_22, 1.0, 0.825_21];

#[derive(Clone, Copy, Debug)]
struct Rgba {
    /// Linear light sRGB, not clipped.
    linear: [f64; 3],
    alpha: f64,
}

fn encode(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn decode(v: f64) -> f64 {
    let sign = v.signum();
    let v = v.abs();
    sign * if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn mul(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

const XYZ_D50_TO_LINEAR: [[f64; 3]; 3] = [
    [3.133_856_1, -1.616_866_7, -0.490_614_6],
    [-0.978_768_4, 1.916_141_5, 0.033_454_0],
    [0.071_945_3, -0.228_991_4, 1.405_242_7],
];
const LINEAR_TO_XYZ_D50: [[f64; 3]; 3] = [
    [0.436_074_7, 0.385_064_9, 0.143_080_4],
    [0.222_504_5, 0.716_878_6, 0.060_616_9],
    [0.013_932_2, 0.097_104_5, 0.714_173_3],
];
const XYZ_D65_TO_LINEAR: [[f64; 3]; 3] = [
    [3.240_970, -1.537_383, -0.498_611],
    [-0.969_244, 1.875_968, 0.041_555],
    [0.055_630, -0.203_977, 1.056_972],
];
const P3_TO_LINEAR: [[f64; 3]; 3] = [
    [1.224_940_2, -0.224_940_4, 0.0],
    [-0.042_056_9, 1.042_057_1, 0.0],
    [-0.019_637_6, -0.078_636_1, 1.098_273_5],
];

fn lab_to_linear([l, a, b]: [f64; 3]) -> [f64; 3] {
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (a / 500.0 + fy, fy - b / 200.0);
    let inverse = |t: f64| {
        if t.powi(3) > EPSILON {
            t.powi(3)
        } else {
            (116.0 * t - 16.0) / KAPPA
        }
    };
    let y = if l > KAPPA * EPSILON { fy.powi(3) } else { l / KAPPA };
    let xyz = [inverse(fx) * D50[0], y * D50[1], inverse(fz) * D50[2]];
    mul(XYZ_D50_TO_LINEAR, xyz)
}

fn linear_to_lab(linear: [f64; 3]) -> [f64; 3] {
    let xyz = mul(LINEAR_TO_XYZ_D50, linear);
    let f = |t: f64| {
        if t > EPSILON {
            t.cbrt()
        } else {
            (KAPPA * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (f(xyz[0] / D50[0]), f(xyz[1] / D50[1]), f(xyz[2] / D50[2]));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn oklab_to_linear([l, a, b]: [f64; 3]) -> [f64; 3] {
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
    let (l, m, s) = (l_.powi(3), m_.powi(3), s_.powi(3));
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    ]
}

fn linear_to_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn polar_to_rect([l, c, h]: [f64; 3]) -> [f64; 3] {
    let h = h.to_radians();
    [l, c * h.cos(), c * h.sin()]
}

fn rect_to_polar([l, a, b]: [f64; 3]) -> [f64; 3] {
    [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

/// Splits at top level spaces and commas (not inside parentheses).
fn words(text: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0usize, None);
    for (at, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        let separator = depth == 0 && (c.is_whitespace() || c == ',');
        match (start, separator) {
            (None, false) => start = Some(at),
            (Some(from), true) => {
                out.extend(text.get(from..at));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        out.extend(text.get(from..));
    }
    out
}

fn split_alpha(body: &str) -> (&str, Option<&str>) {
    let mut depth = 0usize;
    for (at, c) in body.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '/' if depth == 0 => return (body.get(..at).unwrap_or_default(), body.get(at + 1..).map(str::trim)),
            _ => {}
        }
    }
    (body, None)
}

fn amount(token: &str, percent_of: f64) -> Option<f64> {
    if token == NONE {
        return Some(0.0);
    }
    match token.strip_suffix('%') {
        Some(p) => Some(p.trim().parse::<f64>().ok()? / FULL * percent_of),
        None => token.parse().ok(),
    }
}

fn hue(token: &str) -> Option<f64> {
    if token == NONE {
        return Some(0.0);
    }
    let mut s = Scanner::new(token);
    let angle = s.angle_degrees()?;
    s.at_end().then_some(angle)
}

fn alpha_of(token: Option<&str>) -> Option<f64> {
    Some(match token {
        None => 1.0,
        Some(t) => amount(t, 1.0)?.clamp(0.0, 1.0),
    })
}

fn function(name: &str, body: &str, depth: usize) -> Option<Rgba> {
    let (main, alpha) = split_alpha(body);
    let alpha = alpha_of(alpha);
    let parts = words(main);
    let color = |linear| Some(Rgba { linear, alpha: alpha? });
    match (name, parts.as_slice()) {
        ("lab", [l, a, b]) => color(lab_to_linear([
            amount(l, FULL)?.clamp(0.0, FULL),
            amount(a, LAB_AB_RANGE)?,
            amount(b, LAB_AB_RANGE)?,
        ])),
        ("lch", [l, c, h]) => color(lab_to_linear(polar_to_rect([
            amount(l, FULL)?.clamp(0.0, FULL),
            amount(c, LCH_CHROMA_RANGE)?.max(0.0),
            hue(h)?,
        ]))),
        ("oklab", [l, a, b]) => color(oklab_to_linear([
            amount(l, 1.0)?.clamp(0.0, 1.0),
            amount(a, OKLAB_AB_RANGE)?,
            amount(b, OKLAB_AB_RANGE)?,
        ])),
        ("oklch", [l, c, h]) => color(oklab_to_linear(polar_to_rect([
            amount(l, 1.0)?.clamp(0.0, 1.0),
            amount(c, OKLAB_AB_RANGE)?.max(0.0),
            hue(h)?,
        ]))),
        ("color", [space, r, g, b]) => {
            let v = [amount(r, 1.0)?, amount(g, 1.0)?, amount(b, 1.0)?];
            let linear = match *space {
                "srgb" => v.map(decode),
                "srgb-linear" => v,
                "display-p3" => mul(P3_TO_LINEAR, v.map(decode)),
                "xyz" | "xyz-d65" => mul(XYZ_D65_TO_LINEAR, v),
                "xyz-d50" => mul(XYZ_D50_TO_LINEAR, v),
                _ => return None,
            };
            color(linear)
        }
        ("light-dark", [light, _]) => parse(light, depth + 1),
        ("color-mix", _) => mix(&parts, alpha, depth),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Space {
    Srgb,
    SrgbLinear,
    Lab,
    Lch,
    Oklab,
    Oklch,
}

impl Space {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "srgb" => Self::Srgb,
            "srgb-linear" => Self::SrgbLinear,
            "lab" => Self::Lab,
            "lch" => Self::Lch,
            "oklab" => Self::Oklab,
            "oklch" => Self::Oklch,
            _ => return None,
        })
    }

    fn polar(self) -> bool {
        matches!(self, Self::Lch | Self::Oklch)
    }

    fn express(self, linear: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Srgb => linear.map(encode),
            Self::SrgbLinear => linear,
            Self::Lab => linear_to_lab(linear),
            Self::Lch => rect_to_polar(linear_to_lab(linear)),
            Self::Oklab => linear_to_oklab(linear),
            Self::Oklch => rect_to_polar(linear_to_oklab(linear)),
        }
    }

    fn to_linear(self, v: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Srgb => v.map(decode),
            Self::SrgbLinear => v,
            Self::Lab => lab_to_linear(v),
            Self::Lch => lab_to_linear(polar_to_rect(v)),
            Self::Oklab => oklab_to_linear(v),
            Self::Oklch => oklab_to_linear(polar_to_rect(v)),
        }
    }
}

/// `color-mix(in <space>, <color> [<percentage>], <color> [<percentage>])`; hues take the shorter arc.
fn mix(parts: &[&str], alpha: Option<f64>, depth: usize) -> Option<Rgba> {
    let [keyword, space, rest @ ..] = parts else {
        return None;
    };
    let space = (*keyword == "in").then(|| Space::parse(space)).flatten()?;
    let mut inputs: Vec<(Rgba, Option<f64>)> = Vec::new();
    for part in rest {
        if let Some(percent) = part.strip_suffix('%') {
            inputs.last_mut()?.1 = Some(percent.trim().parse::<f64>().ok()?.clamp(0.0, FULL) / FULL);
        } else {
            inputs.push((parse(part, depth + 1)?, None));
        }
    }
    let [(first, p1), (second, p2)] = inputs.as_slice() else {
        return None;
    };
    let (w1, w2) = match (p1, p2) {
        (None, None) => (0.5, 0.5),
        (Some(a), None) => (*a, 1.0 - a),
        (None, Some(b)) => (1.0 - b, *b),
        (Some(a), Some(b)) => (*a, *b),
    };
    let total = w1 + w2;
    if total <= 0.0 {
        return None;
    }
    let (w1, w2) = (w1 / total, w2 / total);
    let (a, b) = (space.express(first.linear), space.express(second.linear));
    let mixed_alpha = first.alpha * w1 + second.alpha * w2;
    let premultiplied = |x: f64, y: f64| {
        if mixed_alpha > 0.0 {
            (x * first.alpha * w1 + y * second.alpha * w2) / mixed_alpha
        } else {
            0.0
        }
    };
    let mut out = [
        premultiplied(a[0], b[0]),
        premultiplied(a[1], b[1]),
        premultiplied(a[2], b[2]),
    ];
    if space.polar() {
        let (h1, mut h2) = (a[2], b[2]);
        if h2 - h1 > 180.0 {
            h2 -= 360.0;
        } else if h1 - h2 > 180.0 {
            h2 += 360.0;
        }
        out[2] = (h1 * w1 + h2 * w2).rem_euclid(360.0);
    }
    Some(Rgba {
        linear: space.to_linear(out),
        alpha: (mixed_alpha * alpha?).clamp(0.0, 1.0),
    })
}

fn parse(text: &str, depth: usize) -> Option<Rgba> {
    if depth > MAX_DEPTH {
        return None;
    }
    let text = text.trim();
    if let Some((name, rest)) = text.split_once('(') {
        let body = rest.strip_suffix(')')?;
        let name = name.trim().to_ascii_lowercase();
        if let Some(found) = function(&name, body, depth) {
            return Some(found);
        }
    }
    let color = super::color::parse_color(text)?;
    let [r, g, b] = [color.red, color.green, color.blue].map(|v| decode(f64::from(v) / 255.0));
    Some(Rgba {
        linear: [r, g, b],
        alpha: f64::from(color.alpha) / 255.0,
    })
}

fn into_color(rgba: Rgba) -> Color {
    let byte = |v: f64| (v * 255.0).round() as u8;
    let [r, g, b] = rgba.linear.map(|v| byte(encode(v)));
    Color {
        red: r,
        green: g,
        blue: b,
        alpha: byte(rgba.alpha),
    }
}

/// A function of this module at the cursor (`name` already read, the cursor at its `(`).
pub(super) fn scan(name: &str, s: &mut Scanner) -> Option<Color> {
    let rest = s.rest();
    let mut depth = 0usize;
    let mut end = None;
    for (at, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    end = Some(at);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end?;
    let body = rest.get(1..end)?;
    s.skip(end + 1);
    function(name, body, 0).map(into_color)
}

pub(super) const FUNCTIONS: [&str; 7] = ["lab", "lch", "oklab", "oklch", "color", "color-mix", "light-dark"];
