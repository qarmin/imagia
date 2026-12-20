//! Per-pixel and neighbourhood primitives on premultiplied RGBA8 planes. Every function computes only inside the
//! `area` it is given and reads its inputs as whole planes `width` pixels wide.

use super::{Area, CompositeOperator, TransferFunction};
use crate::codecs::svg::raster::BlendMode;

const CHANNELS: usize = 4;
const OPAQUE: u32 = 255;
const ALPHA: usize = 3;

fn div255(v: u32) -> u32 {
    let t = v + 128;
    (t + (t >> 8)) >> 8
}

#[inline(always)]
pub(super) fn flood(dst: &mut [u8], width: usize, area: Area, color: [u8; 4]) {
    for y in area.y0..area.y1 {
        for px in dst[area.row(y, width)].as_chunks_mut::<4>().0 {
            *px = color;
        }
    }
}

#[inline(always)]
pub(super) fn alpha(src: &[u8], dst: &mut [u8]) {
    for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
        *d = [0, 0, 0, s[ALPHA]];
    }
}

#[inline(always)]
pub(super) fn offset(src: &[u8], dst: &mut [u8], width: usize, height: usize, area: Area, dx: i64, dy: i64) {
    let from = (area.x0 as i64 - dx).max(0);
    let to = (area.x1 as i64 - dx).min(width as i64);
    if from >= to {
        return;
    }
    for y in area.y0..area.y1 {
        let sy = y as i64 - dy;
        if sy < 0 || sy >= height as i64 {
            continue;
        }
        let len = (to - from) as usize * CHANNELS;
        let s = (sy as usize * width + from as usize) * CHANNELS;
        let d = (y * width + (from + dx) as usize) * CHANNELS;
        dst[d..d + len].copy_from_slice(&src[s..s + len]);
    }
}

#[inline(always)]
pub(super) fn merge(srcs: &[&[u8]], dst: &mut [u8], width: usize, area: Area) {
    for y in area.y0..area.y1 {
        let range = area.row(y, width);
        for src in srcs {
            for (d, s) in dst[range.clone()]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src[range.clone()].as_chunks::<4>().0)
            {
                let inverse = OPAQUE - u32::from(s[ALPHA]);
                *d = core::array::from_fn(|c| (u32::from(s[c]) + div255(u32::from(d[c]) * inverse)) as u8);
            }
        }
    }
}

#[inline(always)]
pub(super) fn composite(src: &[u8], back: &[u8], dst: &mut [u8], width: usize, area: Area, op: CompositeOperator) {
    let compose = |s: &[u8; 4], b: &[u8; 4]| match op {
        CompositeOperator::Arithmetic(k) => arithmetic(*s, *b, k),
        _ => porter_duff(*s, *b, op),
    };
    let mut last = ([0u8; 4], [0u8; 4], compose(&[0; 4], &[0; 4]));
    for y in area.y0..area.y1 {
        let range = area.row(y, width);
        let rows = src[range.clone()]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(back[range.clone()].as_chunks::<4>().0);
        for ((s, b), d) in rows.zip(dst[range].as_chunks_mut::<4>().0.iter_mut()) {
            if (*s, *b) != (last.0, last.1) {
                last = (*s, *b, compose(s, b));
            }
            *d = last.2;
        }
    }
}

fn porter_duff(s: [u8; 4], b: [u8; 4], op: CompositeOperator) -> [u8; 4] {
    let (sa, ba) = (u32::from(s[ALPHA]), u32::from(b[ALPHA]));
    core::array::from_fn(|c| {
        let (cs, cb) = (u32::from(s[c]), u32::from(b[c]));
        let v = match op {
            CompositeOperator::In => div255(cs * ba),
            CompositeOperator::Out => div255(cs * (OPAQUE - ba)),
            CompositeOperator::Atop => div255(cs * ba + cb * (OPAQUE - sa)),
            CompositeOperator::Xor => div255(cs * (OPAQUE - ba) + cb * (OPAQUE - sa)),
            CompositeOperator::Lighter => cs + cb,
            _ => cs + div255(cb * (OPAQUE - sa)),
        };
        v.min(OPAQUE) as u8
    })
}

fn arithmetic(s: [u8; 4], b: [u8; 4], [k1, k2, k3, k4]: [f32; 4]) -> [u8; 4] {
    let formula = |i1: u8, i2: u8| {
        let (i1, i2) = (f32::from(i1), f32::from(i2));
        k1 / 255.0 * i1 * i2 + k2 * i1 + k3 * i2 + k4 * 255.0
    };
    let alpha = formula(s[ALPHA], b[ALPHA]).clamp(0.0, 255.0);
    let color = |c: usize| formula(s[c], b[c]).clamp(0.0, alpha);
    [color(0), color(1), color(2), alpha].map(|v| (v + 0.5) as u8)
}

#[inline(always)]
pub(super) fn blend(src: &[u8], back: &[u8], dst: &mut [u8], width: usize, area: Area, mode: BlendMode) {
    let unit = |p: &[u8; 4]| p.map(|v| f32::from(v) / 255.0);
    let mix = |s: &[u8; 4], b: &[u8; 4]| -> [u8; 4] {
        let mixed = mode.blend(unit(s), unit(b));
        let alpha = mixed[ALPHA].clamp(0.0, 1.0);
        core::array::from_fn(|c| {
            let limit = if c == ALPHA { 1.0 } else { alpha };
            (mixed[c].clamp(0.0, limit) * 255.0 + 0.5) as u8
        })
    };
    let mut last = ([0u8; 4], [0u8; 4], mix(&[0; 4], &[0; 4]));
    for y in area.y0..area.y1 {
        let range = area.row(y, width);
        let rows = src[range.clone()]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(back[range.clone()].as_chunks::<4>().0);
        for ((s, b), d) in rows.zip(dst[range].as_chunks_mut::<4>().0.iter_mut()) {
            if (*s, *b) != (last.0, last.1) {
                last = (*s, *b, mix(s, b));
            }
            *d = last.2;
        }
    }
}

#[inline(always)]
pub(super) fn color_matrix(src: &[u8], dst: &mut [u8], width: usize, area: Area, m: &[f32; 20]) {
    let apply = |s: &[u8; 4]| -> [u8; 4] {
        let alpha = f32::from(s[ALPHA]) / 255.0;
        let straight = if s[ALPHA] == u8::MAX {
            [0, 1, 2].map(|c| f32::from(s[c]) / 255.0)
        } else if alpha > 0.0 {
            [0, 1, 2].map(|c| f32::from(s[c]) / 255.0 / alpha)
        } else {
            [0.0; 3]
        };
        let [r, g, b] = straight;
        let row = |i: usize| {
            (m[i * 5] * r + m[i * 5 + 1] * g + m[i * 5 + 2] * b + m[i * 5 + 3] * alpha + m[i * 5 + 4]).clamp(0.0, 1.0)
        };
        let a = row(3);
        [row(0) * a, row(1) * a, row(2) * a, a].map(|v| (v * 255.0 + 0.5) as u8)
    };
    let mut last = ([0u8; 4], apply(&[0; 4]));
    for y in area.y0..area.y1 {
        let range = area.row(y, width);
        for (s, d) in src[range.clone()]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst[range].as_chunks_mut::<4>().0)
        {
            if last.0 != *s {
                last = (*s, apply(s));
            }
            *d = last.1;
        }
    }
}

/// The piecewise linear segments of a transfer function over 0..=1.
fn regions(f: &TransferFunction) -> Vec<[f32; 2]> {
    match f {
        TransferFunction::Identity => vec![[0.0, 1.0]],
        TransferFunction::Table(v) | TransferFunction::Discrete(v) if v.is_empty() => vec![[0.0, 1.0]],
        TransferFunction::Table(v) if v.len() == 1 => vec![[v[0], v[0]]],
        TransferFunction::Table(v) => v.windows(2).map(|p| [p[0], p[1]]).collect(),
        TransferFunction::Discrete(v) => v.iter().map(|&x| [x, x]).collect(),
        TransferFunction::Linear { slope, intercept } => vec![[*intercept, slope + intercept]],
        TransferFunction::Gamma {
            amplitude,
            exponent,
            offset,
        } => {
            let gamma = |i: u32| amplitude * (i as f32 / 255.0).powf(*exponent) + offset;
            (0..255).map(|i| [gamma(i), gamma(i + 1)]).collect()
        }
    }
}

fn remap(regions: &[[f32; 2]], t: f32) -> f32 {
    let count = regions.len() as f32;
    let position = t * count;
    let region = position.min(count - 1.0).floor().max(0.0);
    let [start, end] = regions[region as usize];
    (position - region).mul_add(end - start, start)
}

#[inline(always)]
pub(super) fn component_transfer(src: &[u8], dst: &mut [u8], width: usize, area: Area, f: &[TransferFunction; 4]) {
    let regions = [0, 1, 2, 3].map(|i| regions(&f[i]));
    let alpha_lut: Vec<f32> = (0..=255)
        .map(|a| remap(&regions[ALPHA], a as f32 / 255.0).clamp(0.0, 1.0))
        .collect();
    let opaque_alpha = alpha_lut[usize::from(u8::MAX)];
    let opaque_lut: [[u8; 256]; 3] = core::array::from_fn(|c| {
        core::array::from_fn(|v| {
            ((remap(&regions[c], v as f32 / 255.0).clamp(0.0, 1.0) * opaque_alpha) * 255.0 + 0.5) as u8
        })
    });
    let opaque_out_alpha = (opaque_alpha * 255.0 + 0.5) as u8;
    let mut last = ([0u8; 4], [0u8; 4]);
    let mut have_last = false;
    for y in area.y0..area.y1 {
        let range = area.row(y, width);
        for (s, d) in src[range.clone()]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst[range].as_chunks_mut::<4>().0)
        {
            if s[ALPHA] == u8::MAX {
                *d = [
                    opaque_lut[0][usize::from(s[0])],
                    opaque_lut[1][usize::from(s[1])],
                    opaque_lut[2][usize::from(s[2])],
                    opaque_out_alpha,
                ];
                continue;
            }
            if have_last && last.0 == *s {
                *d = last.1;
                continue;
            }
            let a = alpha_lut[usize::from(s[ALPHA])];
            let divisor = f32::from(s[ALPHA].max(1));
            let color = |c: usize| remap(&regions[c], f32::from(s[c]) / divisor).clamp(0.0, 1.0) * a;
            *d = [color(0), color(1), color(2), a].map(|v| (v * 255.0 + 0.5) as u8);
            last = (*s, *d);
            have_last = true;
        }
    }
}

#[inline(always)]
pub(super) fn tile(src: &[u8], dst: &mut [u8], width: usize, height: usize, area: Area, cell: [i64; 4]) {
    let [cx0, cy0, cx1, cy1] = cell;
    let (cw, ch) = (cx1 - cx0, cy1 - cy0);
    if cw <= 0 || ch <= 0 {
        return;
    }
    let wrap = |v: i64, start: i64, len: i64| start + (v - start).rem_euclid(len);
    for y in area.y0..area.y1 {
        let sy = wrap(y as i64, cy0, ch);
        if sy < 0 || sy >= height as i64 {
            continue;
        }
        let source = &src[sy as usize * width * CHANNELS..][..width * CHANNELS];
        let out = &mut dst[area.row(y, width)];
        for (x, px) in (area.x0..area.x1).zip(out.as_chunks_mut::<4>().0) {
            let sx = wrap(x as i64, cx0, cw);
            if (0..width as i64).contains(&sx) {
                px.copy_from_slice(&source[sx as usize * CHANNELS..][..CHANNELS]);
            }
        }
    }
}
