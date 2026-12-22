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
}

const UNITS: [(&str, LengthUnit); 8] = [
    ("em", LengthUnit::Em),
    ("ex", LengthUnit::Ex),
    ("px", LengthUnit::Px),
    ("in", LengthUnit::In),
    ("cm", LengthUnit::Cm),
    ("mm", LengthUnit::Mm),
    ("pt", LengthUnit::Pt),
    ("pc", LengthUnit::Pc),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Length {
    pub number: f64,
    pub unit: LengthUnit,
}

impl Length {
    pub(crate) fn new(number: f64, unit: LengthUnit) -> Self {
        Self { number, unit }
    }
}

impl Scanner<'_> {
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

    pub(crate) fn list_length(&mut self) -> Option<Length> {
        if self.at_end() {
            return None;
        }
        let length = self.length()?;
        self.skip_spaces();
        self.list_separator();
        Some(length)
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

/// The items of a length list; the iteration stops at the first invalid item.
pub(crate) fn length_list(text: &str) -> impl Iterator<Item = Option<Length>> + '_ {
    let mut scanner = Scanner::new(text);
    core::iter::from_fn(move || {
        if scanner.at_end() {
            return None;
        }
        let item = scanner.list_length();
        if item.is_none() {
            scanner.jump_to_end();
        }
        Some(item)
    })
}
