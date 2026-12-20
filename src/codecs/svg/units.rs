//! Lengths: conversion of CSS units to user units (pixels at 96 dpi).

use core::str::FromStr;

use roxmltree::Node;

use super::attr::{Length, LengthUnit, parse_length};

pub(super) const DPI: f64 = 96.0;
const MM_PER_INCH: f64 = 25.4;
const CM_PER_INCH: f64 = 2.54;
const POINTS_PER_INCH: f64 = 72.0;
const PICAS_PER_INCH: f64 = 6.0;
/// Without font metrics the x-height is taken as half of the em.
const EX_TO_EM: f64 = 0.5;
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
    fn extent(self, axis: Axis) -> f64 {
        match axis {
            Axis::X => self.width,
            Axis::Y => self.height,
            Axis::Diagonal => f64::midpoint(self.width * self.width, self.height * self.height).sqrt(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Units {
    pub viewport: Viewport,
    pub font_size: f64,
    pub dpi: f64,
}

pub(super) fn parse(text: &str) -> Option<Length> {
    parse_length(text.trim())
}

impl Units {
    pub(super) fn resolve(self, length: Length, axis: Axis) -> f64 {
        let n = length.number;
        match length.unit {
            LengthUnit::None | LengthUnit::Px => n,
            LengthUnit::Em => n * self.font_size,
            LengthUnit::Ex => n * self.font_size * EX_TO_EM,
            LengthUnit::In => n * self.dpi,
            LengthUnit::Cm => n * self.dpi / CM_PER_INCH,
            LengthUnit::Mm => n * self.dpi / MM_PER_INCH,
            LengthUnit::Pt => n * self.dpi / POINTS_PER_INCH,
            LengthUnit::Pc => n * self.dpi / PICAS_PER_INCH,
            LengthUnit::Percent => self.viewport.extent(axis) * n / 100.0,
        }
    }

    pub(super) fn text(self, text: &str, axis: Axis) -> Option<f64> {
        parse(text).map(|l| self.resolve(l, axis))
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
