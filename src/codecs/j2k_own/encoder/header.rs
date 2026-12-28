//! Main header of the codestream and the quantisation steps it holds.

use super::rd;
use crate::prelude::*;

const GUARD_BITS: u32 = 3;

pub(super) struct Header<'a> {
    pub size: (usize, usize),
    pub tile: (usize, usize),
    pub components: usize,
    pub precision: u8,
    pub ht: bool,
    pub style: u8,
    pub order: u8,
    pub layers: u32,
    pub colour_transform: bool,
    pub levels: usize,
    pub cb_exp: usize,
    /// Exponents per resolution; `None` for precincts of the largest size.
    pub precinct_sizes: Option<&'a [(usize, usize)]>,
    pub reversible: bool,
    /// Exponent and mantissa of every band, see [`step_parameters`].
    pub steps: &'a [(u32, u32)],
}

/// Magnitude bit planes of a band with the given exponent and mantissa.
pub(super) fn max_planes((exponent, _): (u32, u32)) -> u32 {
    GUARD_BITS + exponent - 1
}

fn marker(out: &mut Vec<u8>, code: u8, body: &[u8]) {
    out.extend_from_slice(&[0xFF, code]);
    out.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(body);
}

/// How much the irreversible synthesis amplifies an error in a coefficient of band `band` (in the order of the QCD marker) as an L2 norm over the picture.
pub(super) fn band_norm(band: usize, levels: usize) -> f64 {
    let energy = match band.checked_sub(1) {
        None => rd::band_energy(levels, false, false, false),
        Some(detail) => {
            let orientation = detail % 3;
            rd::band_energy(levels - detail / 3, orientation != 1, orientation != 0, false)
        }
    };
    energy.sqrt()
}

/// QCD exponent and mantissa that give the quantisation step `step` for a band of the given gain (inverse of the decoder's formula).
pub(super) fn step_parameters(precision: u8, gain: u32, step: f32) -> (u32, u32) {
    let floor = step.log2().floor();
    let exponent = (i32::from(precision) + gain as i32 - floor as i32).clamp(0, 31);
    let mantissa = (((step / 2f32.powf(floor)) - 1.0) * 2048.0).round().clamp(0.0, 2047.0);
    (exponent as u32, mantissa as u32)
}

/// SOC, SIZ, CAP (HTJ2K only), COD and QCD.
pub(super) fn main_header(header: &Header) -> Vec<u8> {
    let mut out = vec![0xFF, 0x4F];
    let mut siz = if header.ht { vec![0x40, 0] } else { vec![0, 0] };
    for v in [header.size.0, header.size.1, 0, 0, header.tile.0, header.tile.1, 0, 0] {
        siz.extend_from_slice(&(v as u32).to_be_bytes());
    }
    siz.extend_from_slice(&(header.components as u16).to_be_bytes());
    for _ in 0..header.components {
        siz.extend_from_slice(&[header.precision - 1, 1, 1]);
    }
    marker(&mut out, 0x51, &siz);
    if header.ht {
        let magb = header.steps.iter().copied().map(max_planes).max().unwrap_or(0);
        let low = match magb {
            0..=8 => 0,
            9..=27 => magb - 8,
            _ => 13 + (magb >> 2),
        };
        let ccap = low as u16 | if header.reversible { 0 } else { 0x20 };
        let mut cap = 0x0002_0000_u32.to_be_bytes().to_vec();
        cap.extend_from_slice(&ccap.to_be_bytes());
        marker(&mut out, 0x50, &cap);
    }
    let mut cod = vec![
        u8::from(header.precinct_sizes.is_some()),
        header.order,
        0,
        header.layers as u8,
        u8::from(header.colour_transform),
        header.levels as u8,
        header.cb_exp as u8 - 2,
        header.cb_exp as u8 - 2,
        if header.ht { 0x40 } else { header.style },
        u8::from(header.reversible),
    ];
    if let Some(sizes) = header.precinct_sizes {
        cod.extend(sizes.iter().map(|&(x, y)| x as u8 | (y as u8) << 4));
    }
    marker(&mut out, 0x52, &cod);
    let mut qcd = vec![((GUARD_BITS as u8) << 5) | if header.reversible { 0 } else { 2 }];
    if header.reversible {
        qcd.extend(header.steps.iter().map(|&(e, _)| (e as u8) << 3));
    } else {
        for &(e, m) in header.steps {
            qcd.extend_from_slice(&(((e as u16) << 11) | m as u16).to_be_bytes());
        }
    }
    marker(&mut out, 0x5C, &qcd);
    out
}
