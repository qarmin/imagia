//! Values of animated attributes: interpolation and addition of numbers, number lists, lengths, transforms and colours.

use super::super::{
    attr::{LengthUnit, parse_color, parse_length},
    css_calc,
};

const DECIMALS: usize = 6;

/// Units that join a number; others (`s`, `h`) are also path commands.
const UNITS: [&str; 19] = [
    "px", "%", "em", "rem", "ex", "ch", "pt", "pc", "mm", "cm", "in", "deg", "grad", "rad", "turn", "vw", "vh", "vmin",
    "vmax",
];
const PIXELS: &str = "px";
const CALC: &str = "calc(";
const DEGREES: &str = "deg";

#[derive(Clone, Copy)]
struct Quantity {
    number: f64,
    unit: &'static str,
}

impl Quantity {
    fn degrees(self) -> Option<f64> {
        Some(match self.unit {
            DEGREES => self.number,
            "grad" => self.number * 0.9,
            "rad" => self.number.to_degrees(),
            "turn" => self.number * 360.0,
            _ => return None,
        })
    }
}

enum Token {
    Number(Quantity),
    Text(String),
}

fn is_separator(c: char) -> bool {
    c.is_whitespace() || c == ','
}

/// Numbers and what stands between them; plain separators between two numbers are left out, `1,2`, `1 2` and `1 , 2` are the same list.
fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let (mut at, mut text_start) = (0, 0);
    while at < bytes.len() {
        let after_number = at == text_start && matches!(out.last(), Some(Token::Number(_)));
        match number_end(bytes, at) {
            Some(end) if after_number || starts_number(bytes, at) => {
                let between = text.get(text_start..at).unwrap_or_default();
                if !between.chars().all(is_separator) {
                    out.push(Token::Text(between.to_owned()));
                }
                let number = text.get(at..end).and_then(|n| n.parse().ok()).unwrap_or(0.0);
                let unit = unit_at(text, end);
                out.push(Token::Number(Quantity { number, unit }));
                at = end + unit.len();
                text_start = at;
            }
            _ => at += 1,
        }
    }
    let rest = text.get(text_start..).unwrap_or_default();
    if !rest.chars().all(is_separator) {
        out.push(Token::Text(rest.to_owned()));
    }
    out
}

fn unit_at(text: &str, at: usize) -> &'static str {
    let rest = text.get(at..).unwrap_or_default();
    let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    let word = rest.get(..if rest.starts_with('%') { 1 } else { letters });
    UNITS
        .into_iter()
        .find(|unit| word.is_some_and(|w| w.eq_ignore_ascii_case(unit)))
        .unwrap_or_default()
}

/// Two numbers in one unit: a zero takes the unit of the other one, plain numbers are pixels, angles become degrees.
fn in_one_unit(a: Quantity, b: Quantity) -> Option<(f64, f64, &'static str)> {
    if a.unit == b.unit {
        return Some((a.number, b.number, a.unit));
    }
    if a.unit.is_empty() && a.number == 0.0 {
        return Some((0.0, b.number, b.unit));
    }
    if b.unit.is_empty() && b.number == 0.0 {
        return Some((a.number, 0.0, a.unit));
    }
    if [a.unit, b.unit].iter().all(|u| u.is_empty() || *u == PIXELS) {
        return Some((a.number, b.number, PIXELS));
    }
    Some((a.degrees()?, b.degrees()?, DEGREES))
}

/// A number does not start inside an identifier (`#12`, `ab1`); a single letter before it is a path command.
fn starts_number(bytes: &[u8], at: usize) -> bool {
    let Some(prev) = at.checked_sub(1).map(|i| bytes[i]) else {
        return true;
    };
    if prev == b'#' || prev == b'.' || prev.is_ascii_digit() {
        return false;
    }
    !(prev.is_ascii_alphabetic() && at >= 2 && bytes[at - 2].is_ascii_alphabetic())
}

fn number_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut at = start;
    if matches!(bytes.get(at), Some(b'+' | b'-')) {
        at += 1;
    }
    let digits_from = at;
    while bytes.get(at).is_some_and(u8::is_ascii_digit) {
        at += 1;
    }
    let mut digits = at - digits_from;
    if bytes.get(at) == Some(&b'.') {
        let frac_from = at + 1;
        let mut end = frac_from;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if digits > 0 || end > frac_from {
            digits += end - frac_from;
            at = end;
        }
    }
    if digits == 0 {
        return None;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let mut exp = at + 1;
        if matches!(bytes.get(exp), Some(b'+' | b'-')) {
            exp += 1;
        }
        let exp_from = exp;
        while bytes.get(exp).is_some_and(u8::is_ascii_digit) {
            exp += 1;
        }
        if exp > exp_from {
            at = exp;
        }
    }
    Some(at)
}

fn format_number(value: f64) -> String {
    let text = format!("{value:.DECIMALS$}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-" || trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Whether the two are lengths that only a math function can add up (`10px` and `50%`, or a math function already).
fn need_math(a: &str, b: &str) -> bool {
    let unit = |text: &str| parse_length(text).map(|l| l.unit);
    match (css_calc::is_function(a), css_calc::is_function(b)) {
        (true, true) => true,
        (true, false) => unit(b).is_some(),
        (false, true) => unit(a).is_some(),
        (false, false) => matches!(
            (unit(a), unit(b)),
            (Some(a), Some(b)) if a != b && a != LengthUnit::None && b != LengthUnit::None
        ),
    }
}

fn combine(a: &str, b: &str, f: impl Fn(f64, f64) -> f64) -> Option<String> {
    let (ta, tb) = (tokens(a), tokens(b));
    if ta.len() != tb.len() || !ta.iter().any(|t| matches!(t, Token::Number(_))) {
        return None;
    }
    let mut out = String::new();
    let mut after_number = false;
    for (x, y) in ta.iter().zip(&tb) {
        match (x, y) {
            (Token::Number(x), Token::Number(y)) => {
                let (x, y, unit) = in_one_unit(*x, *y)?;
                if after_number {
                    out.push(' ');
                }
                out.push_str(&format_number(f(x, y)));
                out.push_str(unit);
            }
            (Token::Text(x), Token::Text(y)) if x.trim_matches(is_separator) == y.trim_matches(is_separator) => {
                out.push_str(x);
            }
            _ => return None,
        }
        after_number = matches!(x, Token::Number(_));
    }
    Some(out)
}

const LINEAR_THRESHOLD: f64 = 0.04045;
const LINEAR_SLOPE: f64 = 12.92;
const LINEAR_OFFSET: f64 = 0.055;
const LINEAR_SCALE: f64 = 1.055;
const LINEAR_GAMMA: f64 = 2.4;

fn to_linear(byte: f64) -> f64 {
    let v = byte / 255.0;
    if v <= LINEAR_THRESHOLD {
        v / LINEAR_SLOPE
    } else {
        ((v + LINEAR_OFFSET) / LINEAR_SCALE).powf(LINEAR_GAMMA)
    }
}

fn from_linear(v: f64) -> f64 {
    let s = if v <= LINEAR_THRESHOLD / LINEAR_SLOPE {
        v * LINEAR_SLOPE
    } else {
        LINEAR_SCALE * v.powf(1.0 / LINEAR_GAMMA) - LINEAR_OFFSET
    };
    s * 255.0
}

/// Colours combined channel by channel with `f`, in linear light when `linear` is set.
fn color_text(a: &str, b: &str, linear: bool, f: impl Fn(f64, f64) -> f64) -> Option<String> {
    let (a, b) = (parse_color(a)?, parse_color(b)?);
    let channel = |x: u8, y: u8| {
        let value = if linear {
            from_linear(f(to_linear(f64::from(x)), to_linear(f64::from(y))))
        } else {
            f(f64::from(x), f64::from(y))
        };
        value.round().clamp(0.0, 255.0) as u8
    };
    let (r, g, bl, al) = (
        channel(a.red, b.red),
        channel(a.green, b.green),
        channel(a.blue, b.blue),
        channel(a.alpha, b.alpha),
    );
    let al = if linear {
        (f(f64::from(a.alpha), f64::from(b.alpha))).round().clamp(0.0, 255.0) as u8
    } else {
        al
    };
    Some(if al == u8::MAX {
        format!("rgb({r},{g},{bl})")
    } else {
        format!("rgba({r},{g},{bl},{})", format_number(f64::from(al) / 255.0))
    })
}

fn weighted(a: &str, b: &str, t: f64) -> String {
    format!("calc({a} * {} + {b} * {})", format_number(1.0 - t), format_number(t))
}

/// The value `t` of the way from `a` to `b` (0 to 1); numbers and colours are interpolated, anything else switches halfway.
pub(in crate::codecs::svg) fn lerp(a: &str, b: &str, t: f64, linear: bool) -> String {
    let mix = |x: f64, y: f64| x + (y - x) * t;
    let (a, b) = (a.trim(), b.trim());
    if css_calc::is_function(a) || css_calc::is_function(b) {
        return if need_math(a, b) {
            weighted(a, b, t)
        } else {
            if t < 0.5 { a } else { b }.to_owned()
        };
    }
    color_text(a, b, linear, mix)
        .or_else(|| combine(a, b, mix))
        .or_else(|| need_math(a, b).then(|| weighted(a, b, t)))
        .unwrap_or_else(|| if t < 0.5 { a } else { b }.to_owned())
}

/// `base` plus `delta` (numbers, lists and colours); `None` when the two do not have the same shape.
pub(super) fn add(base: &str, delta: &str) -> Option<String> {
    let (base, delta) = (base.trim(), delta.trim());
    let is_math = css_calc::is_function(base) || css_calc::is_function(delta);
    let plain = (!is_math)
        .then(|| color_text(base, delta, false, |x, y| x + y).or_else(|| combine(base, delta, |x, y| x + y)))
        .flatten();
    plain.or_else(|| {
        need_math(base, delta).then(|| {
            // a repeated sum must not nest deeper with every term
            let terms = base
                .strip_prefix(CALC)
                .and_then(|b| b.strip_suffix(')'))
                .unwrap_or(base);
            format!("{CALC}{terms} + {delta})")
        })
    })
}

/// A cubic Bezier easing `(x1, y1, x2, y2)` of the progress `x`.
pub(in crate::codecs::svg) fn spline([x1, y1, x2, y2]: [f64; 4], x: f64) -> f64 {
    let bezier = |a: f64, b: f64, t: f64| 3.0 * a * (1.0 - t).powi(2) * t + 3.0 * b * (1.0 - t) * t * t + t.powi(3);
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = f64::midpoint(low, high);
        if bezier(x1, x2, mid) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    bezier(y1, y2, f64::midpoint(low, high))
}

/// The items of a list separated by semicolons, which may also end with one.
pub(super) fn list(text: &str) -> Vec<&str> {
    let text = text.trim();
    text.strip_suffix(';')
        .unwrap_or(text)
        .split(';')
        .map(str::trim)
        .collect()
}

/// The numbers of a value, for transforms and lists.
pub(super) fn numbers(text: &str) -> Vec<f64> {
    tokens(text)
        .into_iter()
        .filter_map(|t| match t {
            Token::Number(n) => Some(n.number),
            Token::Text(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{add, lerp};

    #[test]
    fn numbers_interpolate_across_separators_and_units() {
        let half = |a, b| lerp(a, b, 0.5, false);
        assert_eq!(half("0 0", "10,20"), "5 10");
        assert_eq!(
            half("M10-5l.5.5", "M20 5L.5 1.5"),
            "M20 5L.5 1.5",
            "different commands switch"
        );
        assert_eq!(half("M10-5l.5.5", "M20 5l1.5 1.5"), "M15 0l1 1");
        assert_eq!(half("0", "50%"), "25%");
        assert_eq!(half("10", "20px"), "15px");
        assert_eq!(half("translate(10px,0)", "translate(20px, 4px)"), "translate(15px 2px)");
        assert_eq!(half("0.5turn", "0deg"), "90deg");
        assert_eq!(half("auto 0deg", "auto 90deg"), "auto 45deg");
        assert_eq!(half("1em", "2px"), "calc(1em * 0.5 + 2px * 0.5)");
        assert_eq!(
            half("calc(1em + 1px)", "2px"),
            "calc(calc(1em + 1px) * 0.5 + 2px * 0.5)"
        );
        assert_eq!(half("0.2", "50%"), "50%", "a fraction and a percentage are no lengths");
        assert_eq!(add("1em", "2%").as_deref(), Some("calc(1em + 2%)"));
        assert_eq!(add("calc(1em + 2%)", "2%").as_deref(), Some("calc(1em + 2% + 2%)"));
        assert_eq!(add("1 2", "3,4").as_deref(), Some("4 6"));
    }
}
