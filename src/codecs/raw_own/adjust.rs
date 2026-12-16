//! Exposure and tone mapping between demosaicing and the output curve of a developed picture.

use super::{RawMosaic, Tone, develop};
use crate::{FloatImage, Image, Result, ops::ToneMap};

/// Picture adjustments applied in linear light before the sRGB curve.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Adjust {
    /// Exposure compensation in stops (0 keeps the picture as shot).
    pub exposure_stops: f32,
    /// Curve compressing the exposed values to 0..1; without one they are clamped.
    pub tone_map: Option<ToneMap>,
}

impl RawMosaic {
    /// Like [`RawMosaic::develop`] with sRGB output, with `adjust` applied to the linear picture.
    pub fn develop_adjusted(&self, adjust: Adjust) -> Result<Image> {
        let linear = develop::develop(self, Tone::Linear, 0)?;
        let mut float = FloatImage::from_image(&linear).exposure(adjust.exposure_stops)?;
        float = float.tone_map(adjust.tone_map.unwrap_or(ToneMap::Clamp))?;
        let encoded = float
            .data()
            .iter()
            .map(|&v| develop::srgb_encode(f64::from(v)) as f32)
            .collect();
        FloatImage::new(float.width(), float.height(), float.color(), encoded)?.to_image(16)
    }
}
