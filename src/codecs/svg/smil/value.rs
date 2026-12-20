//! Values of animated attributes: interpolation and addition of numbers, number lists, lengths, transforms and colours.

use super::super::attr::parse_color;

const DECIMALS: usize = 6;

enum Token {
    Number(f64),
    Text(String),
}

fn tokens(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let (mut at, mut text_start) = (0, 0);
    while at < bytes.len() {
        match number_end(bytes, at) {
            Some(end) if starts_number(bytes, at) => {
                if text_start < at {
                    out.push(Token::Text(text.get(text_start..at).unwrap_or_default().to_owned()));
                }
                out.push(Token::Number(
                    text.get(at..end).and_then(|n| n.parse().ok()).unwrap_or(0.0),
                ));
                at = end;
                text_start = end;
            }
            _ => at += 1,
        }
    }
    if text_start < bytes.len() {
        out.push(Token::Text(text.get(text_start..).unwrap_or_default().to_owned()));
    }
    out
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

fn combine(a: &str, b: &str, f: impl Fn(f64, f64) -> f64) -> Option<String> {
    let (ta, tb) = (tokens(a), tokens(b));
    if ta.len() != tb.len() || !ta.iter().any(|t| matches!(t, Token::Number(_))) {
        return None;
    }
    let mut out = String::new();
    for (x, y) in ta.iter().zip(&tb) {
        match (x, y) {
            (Token::Number(x), Token::Number(y)) => out.push_str(&format_number(f(*x, *y))),
            (Token::Text(x), Token::Text(y)) if x.trim() == y.trim() => out.push_str(x),
            _ => return None,
        }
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

/// The value `t` of the way from `a` to `b` (0 to 1); numbers and colours are interpolated, anything else switches halfway.
pub(in crate::codecs::svg) fn lerp(a: &str, b: &str, t: f64, linear: bool) -> String {
    let mix = |x: f64, y: f64| x + (y - x) * t;
    color_text(a, b, linear, mix)
        .or_else(|| combine(a, b, mix))
        .unwrap_or_else(|| if t < 0.5 { a } else { b }.to_owned())
}

/// `base` plus `delta` (numbers, lists and colours); `None` when the two do not have the same shape.
pub(super) fn add(base: &str, delta: &str) -> Option<String> {
    color_text(base, delta, false, |x, y| x + y).or_else(|| combine(base, delta, |x, y| x + y))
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

/// The numbers of a value, for transforms and lists.
pub(super) fn numbers(text: &str) -> Vec<f64> {
    tokens(text)
        .into_iter()
        .filter_map(|t| match t {
            Token::Number(n) => Some(n),
            Token::Text(_) => None,
        })
        .collect()
}
