//! `color-interpolation="linearRGB"`: gradient stops are subdivided so that interpolating in sRGB between them
//! approximates interpolation in linear light (the approach of resvg), and masks are converted to linear light.

use super::raster::Color;
use crate::sync::LazyLock;

const MAX_DEPTH: u8 = 8;
const TOLERANCE: f32 = 0.5 / 255.0;
/// Stops after the subdivision; a hostile gradient with thousands of stops is not subdivided any further.
const MAX_EXPANDED_STOPS: usize = 4096;
const SRGB_KNEE: f32 = 0.04045;
const LINEAR_KNEE: f32 = 0.003_130_8;

type Rgba = [f32; 4];

fn to_linear(c: Rgba) -> Rgba {
    let f = |v: f32| {
        if v <= SRGB_KNEE {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    [f(c[0]), f(c[1]), f(c[2]), c[3]]
}

fn to_srgb(c: Rgba) -> Rgba {
    let f = |v: f32| {
        if v <= LINEAR_KNEE {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    [f(c[0]), f(c[1]), f(c[2]), c[3]]
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    core::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

struct Span {
    linear: (Rgba, Rgba),
    positions: (f32, f32),
}

fn split(span: &Span, (t0, c0): (f32, Rgba), (t1, c1): (f32, Rgba), depth: u8, out: &mut Vec<(f32, Color)>) {
    let t = f32::midpoint(t0, t1);
    let exact = to_srgb(mix(span.linear.0, span.linear.1, t));
    let approx = mix(c0, c1, 0.5);
    let close = (0..3).all(|i| (exact[i] - approx[i]).abs() <= TOLERANCE);
    if close || depth == MAX_DEPTH || out.len() >= MAX_EXPANDED_STOPS {
        return;
    }
    split(span, (t0, c0), (t, exact), depth + 1, out);
    out.push((
        span.positions.0 + (span.positions.1 - span.positions.0) * t,
        Color::from_rgba(exact),
    ));
    split(span, (t, exact), (t1, c1), depth + 1, out);
}

pub(super) fn gradient_stops(stops: &[(f32, Color)]) -> Vec<(f32, Color)> {
    let mut out = Vec::with_capacity(stops.len());
    for pair in stops.windows(2) {
        let (c0, c1) = (pair[0].1.rgba(), pair[1].1.rgba());
        let positions = (pair[0].0, pair[1].0);
        out.push(pair[0]);
        if positions.0 < positions.1 {
            let span = Span {
                linear: (to_linear(c0), to_linear(c1)),
                positions,
            };
            split(&span, (0.0, c0), (1.0, c1), 0, &mut out);
        }
    }
    out.extend(stops.last().copied());
    out
}

static SRGB_TO_LINEAR: LazyLock<[u8; 256]> =
    LazyLock::new(|| core::array::from_fn(|i| (to_linear([i as f32 / 255.0, 0.0, 0.0, 1.0])[0] * 255.0).round() as u8));

/// Converts premultiplied RGBA8 from sRGB to linear light in place.
pub(super) fn mask_to_linear(data: &mut [u8]) {
    for px in data.as_chunks_mut::<4>().0 {
        if px[3] == 0 {
            continue;
        }
        let alpha = f32::from(px[3]) / 255.0;
        for c in &mut px[..3] {
            let straight = (f32::from(*c) / alpha + 0.5) as u8;
            *c = (f32::from(SRGB_TO_LINEAR[usize::from(straight)]) * alpha + 0.5) as u8;
        }
    }
}
