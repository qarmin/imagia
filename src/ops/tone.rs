//! Exposure and tone mapping for [`FloatImage`]: the develop step from scene-linear floats to displayable 0..1 values.

use crate::{Error, FloatImage, Result, prelude::*};

const ACES_A: f32 = 2.51;
const ACES_B: f32 = 0.03;
const ACES_C: f32 = 2.43;
const ACES_D: f32 = 0.59;
const ACES_E: f32 = 0.14;
const LUMA_WEIGHTS: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// Curve that compresses scene-linear values to 0..1, see [`FloatImage::tone_map`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToneMap {
    /// `v / (1 + v)` on the luminance, colour ratios are kept.
    Reinhard,
    /// Extended Reinhard: `white` maps to 1, `v * (1 + v / white^2) / (1 + v)` on the luminance.
    ReinhardExtended { white: f32 },
    /// Narkowicz fit of the ACES filmic curve, per channel.
    Aces,
    /// Clamps to 0..1.
    Clamp,
}

fn aces(v: f32) -> f32 {
    let v = v.max(0.0);
    ((v * (ACES_A * v + ACES_B)) / (v * (ACES_C * v + ACES_D) + ACES_E)).clamp(0.0, 1.0)
}

impl FloatImage {
    /// Multiplies the colour samples by `2^stops` (alpha is kept); no clamping.
    pub fn exposure(&self, stops: f32) -> Result<Self> {
        if !stops.is_finite() {
            return Err(Error::InvalidArgument("exposure must be finite".into()));
        }
        let (gain, c) = (stops.exp2(), self.channels());
        let colors = self.colors();
        let mut data = self.data().to_vec();
        for px in data.chunks_exact_mut(c) {
            px[..colors].iter_mut().for_each(|s| *s *= gain);
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }

    /// Maps the colour samples to 0..1 with `curve` (alpha is kept); negative values become 0.
    pub fn tone_map(&self, curve: ToneMap) -> Result<Self> {
        if let ToneMap::ReinhardExtended { white } = curve
            && (!white.is_finite() || white <= 0.0)
        {
            return Err(Error::InvalidArgument(format!("white point {white}")));
        }
        let (c, colors) = (self.channels(), self.colors());
        let mut data = self.data().to_vec();
        for px in data.chunks_exact_mut(c) {
            let colour = &mut px[..colors];
            match curve {
                ToneMap::Clamp => colour.iter_mut().for_each(|s| *s = s.clamp(0.0, 1.0)),
                ToneMap::Aces => colour.iter_mut().for_each(|s| *s = aces(*s)),
                ToneMap::Reinhard => scale_by_luma(colour, |l| l / (1.0 + l)),
                ToneMap::ReinhardExtended { white } => {
                    let w2 = white * white;
                    scale_by_luma(colour, |l| (l * (1.0 + l / w2) / (1.0 + l)).min(1.0));
                }
            }
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }

    pub(super) fn colors(&self) -> usize {
        if self.color().has_alpha() {
            self.channels() - 1
        } else {
            self.channels()
        }
    }
}

fn scale_by_luma(colour: &mut [f32], map: impl Fn(f32) -> f32) {
    let luma = if colour.len() >= 3 {
        colour.iter().zip(LUMA_WEIGHTS).map(|(s, w)| s.max(0.0) * w).sum()
    } else {
        colour[0].max(0.0)
    };
    let scale = if luma > 0.0 { map(luma) / luma } else { 0.0 };
    for s in colour {
        *s = (s.max(0.0) * scale).clamp(0.0, 1.0);
    }
}
