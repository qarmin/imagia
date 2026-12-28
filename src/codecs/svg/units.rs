//! Lengths: conversion of CSS units to user units (pixels at 96 dpi).

use core::str::FromStr;

use roxmltree::Node;

use super::{
    attr::{Length, LengthUnit, Measure, Scanner, parse_length},
    css_calc,
};

pub(super) const DPI: f64 = 96.0;
const MM_PER_INCH: f64 = 25.4;
const CM_PER_INCH: f64 = 2.54;
const POINTS_PER_INCH: f64 = 72.0;
const PICAS_PER_INCH: f64 = 6.0;
/// Without font metrics the x-height is taken as half of the em.
const EX_TO_EM: f64 = 0.5;
/// The advance of the digit zero, the fallback CSS gives for `ch`.
const CH_TO_EM: f64 = 0.5;
const QUARTERS_PER_INCH: f64 = MM_PER_INCH * 4.0;
const PERCENT: f64 = 100.0;
pub(super) const DEFAULT_FONT_SIZE: f64 = 12.0;

/// What `in`, `cm`, `mm`, `pt`, `pc` and the root font size depend on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Metrics {
    pub dpi: f64,
    pub font_size: f64,
    pub options: &'static super::options::SvgOptions,
    /// The moment SMIL animations are drawn at; kept out of the interned options so that frames do not leak one copy each.
    pub time: Option<f64>,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            dpi: DPI,
            font_size: DEFAULT_FONT_SIZE,
            options: &super::options::DEFAULT_OPTIONS,
            time: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Axis {
    X,
    Y,
    Diagonal,
}

/// The size percentages refer to: the nearest `viewBox`, or the viewport when there is none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Viewport {
    pub width: f64,
    pub height: f64,
}

impl Viewport {
    pub(super) fn extent(self, axis: Axis) -> f64 {
        match axis {
            Axis::X => self.width,
            Axis::Y => self.height,
            Axis::Diagonal => f64::midpoint(self.width * self.width, self.height * self.height).sqrt(),
        }
    }
}

/// What units refer to that mean the same length in the whole document.
#[derive(Clone, Copy, Debug)]
pub(super) struct Document {
    pub dpi: f64,
    /// The size of the picture, for `vw` and `vh`.
    pub size: Viewport,
    /// The font size of the root element (`rem`); `None` while that element itself is read, whose `rem` is the initial size.
    pub font_size: Option<f64>,
}

#[derive(Clone, Copy)]
pub(super) struct Units {
    pub viewport: Viewport,
    pub font_size: f64,
    pub document: Document,
}

pub(super) fn parse(text: &str) -> Option<Length> {
    parse_length(text.trim())
}

impl Units {
    pub(super) fn resolve(self, length: Length, axis: Axis) -> f64 {
        self.resolve_against(length, self.viewport.extent(axis))
    }

    /// The length with percentages of `whole`.
    pub(super) fn resolve_against(self, length: Length, whole: f64) -> f64 {
        let n = length.number;
        let Document { dpi, size, font_size } = self.document;
        match length.unit {
            LengthUnit::None | LengthUnit::Px => n,
            LengthUnit::Em => n * self.font_size,
            LengthUnit::Ex => n * self.font_size * EX_TO_EM,
            LengthUnit::In => n * dpi,
            LengthUnit::Cm => n * dpi / CM_PER_INCH,
            LengthUnit::Mm => n * dpi / MM_PER_INCH,
            LengthUnit::Pt => n * dpi / POINTS_PER_INCH,
            LengthUnit::Pc => n * dpi / PICAS_PER_INCH,
            LengthUnit::Quarter => n * dpi / QUARTERS_PER_INCH,
            LengthUnit::Percent => whole * n / PERCENT,
            LengthUnit::Rem => n * font_size.unwrap_or(self.font_size),
            LengthUnit::Ch => n * self.font_size * CH_TO_EM,
            LengthUnit::Vw => n * size.width / PERCENT,
            LengthUnit::Vh => n * size.height / PERCENT,
            LengthUnit::Vmin => n * size.width.min(size.height) / PERCENT,
            LengthUnit::Vmax => n * size.width.max(size.height) / PERCENT,
        }
    }

    pub(super) fn text(self, text: &str, axis: Axis) -> Option<f64> {
        self.text_against(text, self.viewport.extent(axis))
    }

    /// A length or a math function (`calc()`) with percentages of `whole`.
    pub(super) fn text_against(self, text: &str, whole: f64) -> Option<f64> {
        match parse(text) {
            Some(length) => Some(self.resolve_against(length, whole)),
            None => css_calc::evaluate(text, self, whole),
        }
    }

    pub(super) fn measure(self, measure: Measure<'_>, axis: Axis) -> Option<f64> {
        match measure {
            Measure::Length(length) => Some(self.resolve(length, axis)),
            Measure::Math(text) => self.text(text, axis),
        }
    }

    /// The next length or math function of a list or of the arguments of a function, with the separator after it.
    pub(super) fn next(self, s: &mut Scanner<'_>, axis: Axis) -> Option<f64> {
        let value = self.measure(s.measure()?, axis)?;
        s.skip_spaces();
        s.list_separator();
        Some(value)
    }

    /// The items of a length list; it ends after the first invalid item, which is `None`.
    pub(super) fn list(self, text: &str, axis: Axis) -> impl Iterator<Item = Option<f64>> + '_ {
        let mut scanner = Scanner::new(text);
        core::iter::from_fn(move || {
            if scanner.at_end() {
                return None;
            }
            let item = self.next(&mut scanner, axis);
            if item.is_none() {
                scanner.jump_to_end();
            }
            Some(item)
        })
    }

    pub(super) fn attr(self, node: Node, name: &str, axis: Axis) -> Option<f64> {
        node.attribute(name).and_then(|v| self.text(v, axis))
    }

    pub(super) fn attr_or(self, node: Node, name: &str, axis: Axis, default: f64) -> f64 {
        self.attr(node, name, axis).unwrap_or(default)
    }
}

/// A plain number or a percentage as a fraction (`50%` is 0.5).
pub(super) fn fraction(text: &str) -> Option<f64> {
    let text = text.trim();
    match text.strip_suffix('%') {
        Some(percent) => f64::from_str(percent.trim()).ok().map(|v| v / 100.0),
        None => f64::from_str(text).ok(),
    }
}

/// A length for `objectBoundingBox` units: numbers are fractions of the box, percentages too.
pub(super) fn bbox_fraction(text: &str) -> Option<f64> {
    let length = parse(text)?;
    Some(match length.unit {
        LengthUnit::Percent => length.number / 100.0,
        _ => length.number,
    })
}
