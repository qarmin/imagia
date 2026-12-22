//! CSS colours: hex notations, `rgb()`, `hsl()`, `hwb()`, the Color 4 functions of `color_modern` and the named colours.

use super::{color_modern, names::named, scan::Scanner};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

const OPAQUE: u8 = 255;

impl Color {
    pub(crate) const BLACK: Self = Self::rgb(0, 0, 0);

    const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha: OPAQUE,
        }
    }

    fn from_unit(red: f32, green: f32, blue: f32) -> Self {
        let byte = |v: f32| (v * 255.0).round() as u8;
        Self::rgb(byte(red), byte(green), byte(blue))
    }
}

fn hex_value(c: u8) -> u8 {
    char::from(c).to_digit(16).map_or(0, |d| d as u8)
}

fn short_hex(c: u8) -> u8 {
    let h = hex_value(c);
    (h << 4) | h
}

fn hex_pair(a: u8, b: u8) -> u8 {
    (hex_value(a) << 4) | hex_value(b)
}

fn hex_color(digits: &[u8]) -> Option<Color> {
    let mut color = Color::BLACK;
    match digits.len() {
        6 | 8 => {
            color.red = hex_pair(digits[0], digits[1]);
            color.green = hex_pair(digits[2], digits[3]);
            color.blue = hex_pair(digits[4], digits[5]);
            if digits.len() == 8 {
                color.alpha = hex_pair(digits[6], digits[7]);
            }
        }
        3 | 4 => {
            color.red = short_hex(digits[0]);
            color.green = short_hex(digits[1]);
            color.blue = short_hex(digits[2]);
            if digits.len() == 4 {
                color.alpha = short_hex(digits[3]);
            }
        }
        _ => return None,
    }
    Some(color)
}

/// An optional alpha after the colour components, separated by `/` or not.
fn alpha<'a>(s: &mut Scanner<'a>, read: impl Fn(&mut Scanner<'a>) -> Option<f64>) -> Option<u8> {
    s.skip_spaces();
    if s.starts_with(")") {
        return Some(OPAQUE);
    }
    if s.eat(b'/') {
        s.skip_spaces();
    }
    Some((read(s)? * 255.0).round() as u8)
}

fn rgb_function(s: &mut Scanner) -> Option<Color> {
    s.expect(b'(')?;
    let mut color = Color::BLACK;
    let first = s.number()?;
    if s.eat(b'%') {
        s.skip_spaces();
        s.list_separator();
        color.red = ((first / 100.0) * 255.0).round() as u8;
        color.green = (s.list_number_or_percent()? * 255.0).round() as u8;
        color.blue = (s.list_number_or_percent()? * 255.0).round() as u8;
    } else {
        s.skip_spaces();
        s.list_separator();
        color.red = first.round() as u8;
        color.green = s.list_number()?.round() as u8;
        color.blue = s.list_number()?.round() as u8;
    }
    color.alpha = alpha(s, Scanner::list_number_or_percent)?;
    s.skip_spaces();
    s.expect(b')')?;
    Some(color)
}

fn hue_to_rgb(t1: f32, t2: f32, mut hue: f32) -> f32 {
    if hue < 0.0 {
        hue += 6.0;
    }
    if hue >= 6.0 {
        hue -= 6.0;
    }
    if hue < 1.0 {
        (t2 - t1) * hue + t1
    } else if hue < 3.0 {
        t2
    } else if hue < 4.0 {
        (t2 - t1) * (4.0 - hue) + t1
    } else {
        t1
    }
}

/// `hue` in 0..6, `saturation` and `lightness` in 0..1 (CSS Color 3).
fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> (f32, f32, f32) {
    let t2 = if lightness <= 0.5 {
        lightness * (saturation + 1.0)
    } else {
        lightness + saturation - (lightness * saturation)
    };
    let t1 = lightness * 2.0 - t2;
    (
        hue_to_rgb(t1, t2, hue + 2.0),
        hue_to_rgb(t1, t2, hue),
        hue_to_rgb(t1, t2, hue - 2.0),
    )
}

fn degrees_to_sixths(degrees: f64) -> f32 {
    (((degrees % 360.0) + 360.0) % 360.0) as f32 / 60.0
}

fn hsl_function(s: &mut Scanner) -> Option<Color> {
    s.expect(b'(')?;
    let hue = degrees_to_sixths(s.list_angle_degrees()?);
    let saturation = s.list_number_or_percent()?.clamp(0.0, 1.0) as f32;
    let lightness = s.list_number_or_percent()?.clamp(0.0, 1.0) as f32;
    let (r, g, b) = hsl_to_rgb(hue, saturation, lightness);
    let mut color = Color::from_unit(r, g, b);
    color.alpha = alpha(s, Scanner::list_number_or_percent)?;
    s.skip_spaces();
    s.expect(b')')?;
    Some(color)
}

fn hwb_component(s: &mut Scanner) -> Option<f64> {
    let n = s.number()?;
    s.eat(b'%');
    Some(n / 100.0)
}

fn hwb_function(s: &mut Scanner) -> Option<Color> {
    s.expect(b'(')?;
    let hue = degrees_to_sixths(s.angle_degrees()?);
    let white = hwb_component(s)?.clamp(0.0, 1.0) as f32;
    let black = hwb_component(s)?.clamp(0.0, 1.0) as f32;
    let mut color = if white + black >= 1.0 {
        let gray = white / (white + black);
        Color::from_unit(gray, gray, gray)
    } else {
        let factor = 1.0 - white - black;
        let (r, g, b) = hsl_to_rgb(hue, 1.0, 0.5);
        Color::from_unit(r * factor + white, g * factor + white, b * factor + white)
    };
    s.skip_spaces();
    if s.eat(b'/') {
        color.alpha = (s.number_or_percent()? * 255.0).round() as u8;
    }
    s.skip_spaces();
    s.expect(b')')?;
    Some(color)
}

/// A colour at the cursor, without checking what follows it.
pub(crate) fn scan_color(s: &mut Scanner) -> Option<Color> {
    s.skip_spaces();
    if s.eat(b'#') {
        let digits = s.take_while(|c| c.is_ascii_hexdigit());
        return hex_color(digits.as_bytes());
    }
    let name = s
        .take_while(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        .to_ascii_lowercase();
    match name.as_str() {
        "rgb" | "rgba" => rgb_function(s),
        "hsl" | "hsla" => hsl_function(s),
        "hwb" => hwb_function(s),
        name if color_modern::FUNCTIONS.contains(&name) => color_modern::scan(name, s),
        _ => named(&name),
    }
}

/// A colour that fills the whole text (trailing spaces are tolerated, an ICC colour after it is not).
pub(crate) fn parse_color(text: &str) -> Option<Color> {
    let mut scanner = Scanner::new(text);
    let color = scan_color(&mut scanner)?;
    scanner.skip_spaces();
    scanner.at_end().then_some(color)
}
