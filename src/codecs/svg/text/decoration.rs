//! `text-decoration-style`: the outline of one decoration line over a run of the given width.

use super::resolve::length_of;
use crate::codecs::svg::{
    attr::LengthUnit,
    props::Props,
    raster::PathBuilder,
    units::{Axis, Units},
};

/// `text-decoration-thickness` or `text-underline-offset`: `auto` and `from-font` take the font's value.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Extent {
    #[default]
    Auto,
    Px(f32),
    Em(f32),
}

const PERCENT: f32 = 100.0;

impl Extent {
    pub(super) fn of(props: &Props, name: &str, units: &Units) -> Self {
        let Some(text) = props.get(name) else {
            return Self::Auto;
        };
        let Some(length) = length_of(text) else {
            return units
                .text_against(text, units.font_size)
                .map_or(Self::Auto, |v| Self::Px(v as f32));
        };
        match length.unit {
            LengthUnit::Em => Self::Em(length.number as f32),
            LengthUnit::Percent => Self::Em(length.number as f32 / PERCENT),
            LengthUnit::None => Self::Auto,
            _ => Self::Px(units.resolve(length, Axis::X) as f32),
        }
    }

    pub(super) fn resolve(self, auto: f32, size: f32) -> f32 {
        match self {
            Self::Auto => auto,
            Self::Px(px) => px,
            Self::Em(em) => em * size,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum LineStyle {
    #[default]
    Solid,
    Double,
    Dotted,
    Dashed,
    Wavy,
}

const DASH_LENGTH: f32 = 3.0;
const DASH_PERIOD: f32 = 5.0;
const DOT_PERIOD: f32 = 2.0;
const WAVE_LENGTH: f32 = 4.0;
const WAVE_AMPLITUDE: f32 = 1.0;
const DOUBLE_GAP: f32 = 2.0;
const MAX_PIECES: usize = 20_000;

impl LineStyle {
    fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "solid" => Self::Solid,
            "double" => Self::Double,
            "dotted" => Self::Dotted,
            "dashed" => Self::Dashed,
            "wavy" => Self::Wavy,
            _ => return None,
        })
    }

    /// `text-decoration-style` wins over a style word of the `text-decoration` shorthand.
    pub(super) fn of(props: &Props) -> Self {
        props
            .get("text-decoration-style")
            .and_then(|v| Self::parse(v.trim()))
            .or_else(|| {
                props
                    .get("text-decoration")
                    .and_then(|v| v.split_whitespace().find_map(Self::parse))
            })
            .unwrap_or_default()
    }

    /// Adds the shapes of one run starting at `x = 0` on a centre line at `y = 0`.
    pub(super) fn add_run(self, builder: &mut PathBuilder, width: f32, t: f32) -> bool {
        match self {
            Self::Solid => push_rect(builder, 0.0, -t / 2.0, width, t),
            Self::Double => {
                let a = push_rect(builder, 0.0, -t / 2.0 - t * DOUBLE_GAP / 2.0, width, t);
                let b = push_rect(builder, 0.0, -t / 2.0 + t * DOUBLE_GAP / 2.0, width, t);
                a && b
            }
            Self::Dotted => Self::pieces(width, t * DOT_PERIOD, t, |x, w| push_rect(builder, x, -t / 2.0, w, t)),
            Self::Dashed => Self::pieces(width, t * DASH_PERIOD, t * DASH_LENGTH, |x, w| {
                push_rect(builder, x, -t / 2.0, w, t)
            }),
            Self::Wavy => Self::wave(builder, width, t),
        }
    }

    fn pieces(width: f32, period: f32, length: f32, mut add: impl FnMut(f32, f32) -> bool) -> bool {
        let count = ((width / period).ceil() as usize).min(MAX_PIECES);
        let mut any = false;
        for i in 0..count {
            let x = period * i as f32;
            any |= add(x, length.min(width - x));
        }
        any
    }

    /// A band of the given thickness along a chain of quadratic arcs, one per half wave.
    fn wave(builder: &mut PathBuilder, width: f32, t: f32) -> bool {
        let half = t * WAVE_LENGTH / 2.0;
        let amplitude = t * WAVE_AMPLITUDE;
        let count = ((width / half).ceil().max(1.0) as usize).min(MAX_PIECES);
        let at = |i: usize| (half * i as f32).min(width);
        let side = |i: usize| if i.is_multiple_of(2) { -1.0 } else { 1.0 };
        let (lo, hi) = (-t / 2.0, t / 2.0);
        builder.move_to(0.0, lo);
        for i in 0..count {
            let (x0, x1) = (at(i), at(i + 1));
            builder.quad_to(f32::midpoint(x0, x1), lo + side(i) * amplitude * 2.0, x1, lo);
        }
        builder.line_to(at(count), hi);
        for i in (0..count).rev() {
            let (x0, x1) = (at(i), at(i + 1));
            builder.quad_to(f32::midpoint(x0, x1), hi + side(i) * amplitude * 2.0, x0, hi);
        }
        builder.close();
        true
    }
}

fn push_rect(builder: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32) -> bool {
    if !(w > 0.0 && h > 0.0) {
        return false;
    }
    builder.move_to(x, y);
    builder.line_to(x + w, y);
    builder.line_to(x + w, y + h);
    builder.line_to(x, y + h);
    builder.close();
    true
}
