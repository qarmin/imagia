//! `<length>` and `<angle>` values.

use super::scan::Scanner;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LengthUnit {
    None,
    Em,
    Ex,
    Px,
    In,
    Cm,
    Mm,
    Pt,
    Pc,
    Percent,
    Quarter,
    Rem,
    Ch,
    Vw,
    Vh,
    Vmin,
    Vmax,
}

const UNITS: [(&str, LengthUnit); 15] = [
    ("em", LengthUnit::Em),
    ("ex", LengthUnit::Ex),
    ("px", LengthUnit::Px),
    ("in", LengthUnit::In),
    ("cm", LengthUnit::Cm),
    ("mm", LengthUnit::Mm),
    ("pt", LengthUnit::Pt),
    ("pc", LengthUnit::Pc),
    ("Q", LengthUnit::Quarter),
    ("rem", LengthUnit::Rem),
    ("ch", LengthUnit::Ch),
    ("vw", LengthUnit::Vw),
    ("vh", LengthUnit::Vh),
    ("vmin", LengthUnit::Vmin),
    ("vmax", LengthUnit::Vmax),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Length {
    pub number: f64,
    pub unit: LengthUnit,
}

impl LengthUnit {
    /// The unit a CSS math function writes after a number, in lower case.
    pub(crate) fn of(suffix: &str) -> Option<Self> {
        match suffix {
            "" => Some(Self::None),
            "%" => Some(Self::Percent),
            _ => UNITS
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(suffix))
                .map(|(_, unit)| *unit),
        }
    }
}

impl Length {
    pub(crate) fn new(number: f64, unit: LengthUnit) -> Self {
        Self { number, unit }
    }
}

/// A length or a math function that comes to one where it is used.
#[derive(Clone, Copy)]
pub(crate) enum Measure<'a> {
    Length(Length),
    Math(&'a str),
}

impl<'a> Scanner<'a> {
    pub(crate) fn measure(&mut self) -> Option<Measure<'a>> {
        match self.function_text() {
            Some(text) => Some(Measure::Math(text)),
            None => self.length().map(Measure::Length),
        }
    }

    /// The text of a CSS function (`calc(...)`) that starts here, with its closing parenthesis.
    pub(crate) fn function_text(&mut self) -> Option<&'a str> {
        self.skip_spaces();
        let rest = self.rest();
        let name = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        if name == 0 || rest.as_bytes().get(name) != Some(&b'(') {
            return None;
        }
        let mut depth = 0usize;
        for (at, byte) in rest.bytes().enumerate().skip(name) {
            match byte {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                self.skip(at + 1);
                return rest.get(..=at);
            }
        }
        None
    }

    pub(crate) fn length(&mut self) -> Option<Length> {
        self.skip_spaces();
        let number = self.number()?;
        if self.at_end() {
            return Some(Length::new(number, LengthUnit::None));
        }
        if self.eat(b'%') {
            return Some(Length::new(number, LengthUnit::Percent));
        }
        for (suffix, unit) in UNITS {
            if self.starts_with(suffix) {
                self.skip(suffix.len());
                return Some(Length::new(number, unit));
            }
        }
        Some(Length::new(number, LengthUnit::None))
    }

    pub(crate) fn angle_degrees(&mut self) -> Option<f64> {
        self.skip_spaces();
        let n = self.number()?;
        const UNITS: [(&str, f64); 4] = [
            ("deg", 1.0),
            ("grad", 0.9),
            ("rad", 180.0 / core::f64::consts::PI),
            ("turn", 360.0),
        ];
        for (suffix, factor) in UNITS {
            if self.starts_with(suffix) {
                self.skip(suffix.len());
                return Some(n * factor);
            }
        }
        Some(n)
    }

    pub(crate) fn list_angle_degrees(&mut self) -> Option<f64> {
        if self.at_end() {
            return None;
        }
        let angle = self.angle_degrees()?;
        self.skip_spaces();
        self.list_separator();
        Some(angle)
    }
}

/// `<length>` that must fill the whole text (spaces around it are tolerated at the start only, as before).
pub(crate) fn parse_length(text: &str) -> Option<Length> {
    let mut scanner = Scanner::new(text);
    let length = scanner.length()?;
    scanner.at_end().then_some(length)
}

/// An `<angle>` in degrees that fills the whole text.
pub(crate) fn parse_angle(text: &str) -> Option<f64> {
    let mut scanner = Scanner::new(text);
    let angle = scanner.angle_degrees()?;
    scanner.at_end().then_some(angle)
}
