//! Colour adjustments, sharpening and alpha premultiplication for [`FloatImage`], without clamping the samples.

use crate::{Error, FloatImage, Result, prelude::*};

const LUMA_WEIGHTS: [f32; 3] = [0.2126, 0.7152, 0.0722];
const RGB_CHANNELS: usize = 3;

impl FloatImage {
    fn map_colors(&self, mut f: impl FnMut(f32) -> f32) -> Result<Self> {
        let (c, colors) = (self.channels(), self.colors());
        let mut data = self.data().to_vec();
        for px in data.chunks_exact_mut(c) {
            px[..colors].iter_mut().for_each(|s| *s = f(*s));
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }

    /// Negative: every colour sample becomes `1 - sample` (alpha stays); values outside 0..1 go negative or above 1.
    pub fn invert(&self) -> Result<Self> {
        self.map_colors(|s| 1.0 - s)
    }

    /// `out = in ^ (1 / gamma)` on the colour samples; negative samples stay as they are, `gamma` above 1 brightens.
    pub fn gamma(&self, gamma: f32) -> Result<Self> {
        if !gamma.is_finite() || gamma <= 0.0 {
            return Err(Error::InvalidArgument(format!("gamma {gamma}")));
        }
        let exponent = 1.0 / gamma;
        self.map_colors(|s| if s > 0.0 { s.powf(exponent) } else { s })
    }

    /// Contrast around 0.5, then `brightness` is added; `contrast` 1 and `brightness` 0 change nothing.
    pub fn brightness_contrast(&self, brightness: f32, contrast: f32) -> Result<Self> {
        if !brightness.is_finite() || !contrast.is_finite() {
            return Err(Error::InvalidArgument("brightness and contrast must be finite".into()));
        }
        self.map_colors(|s| (s - 0.5) * contrast + 0.5 + brightness)
    }

    /// Colour saturation: 0 gives gray, 1 changes nothing, above 1 intensifies. Only RGB and RGBA images change.
    pub fn saturate(&self, factor: f32) -> Result<Self> {
        let (c, colors) = (self.channels(), self.colors());
        let mut data = self.data().to_vec();
        if colors == RGB_CHANNELS {
            for px in data.chunks_exact_mut(c) {
                let luma: f32 = px.iter().zip(LUMA_WEIGHTS).map(|(s, w)| s * w).sum();
                px[..RGB_CHANNELS]
                    .iter_mut()
                    .for_each(|s| *s = luma + (*s - luma) * factor);
            }
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }

    /// Unsharp mask: `original + amount * (original - gaussian_blur(sigma))` on the colour samples.
    pub fn sharpen(&self, sigma: f32, amount: f32) -> Result<Self> {
        let blurred = self.gaussian_blur(sigma)?;
        let (c, colors) = (self.channels(), self.colors());
        let mut data = self.data().to_vec();
        for (px, soft) in data.chunks_exact_mut(c).zip(blurred.data().chunks_exact(c)) {
            for (s, b) in px[..colors].iter_mut().zip(&soft[..colors]) {
                *s += amount * (*s - b);
            }
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }

    /// Multiplies the colour samples by alpha; images without alpha are returned as they are.
    pub fn premultiply_alpha(&self) -> Result<Self> {
        self.scale_by_alpha(|alpha| alpha)
    }

    /// Divides the colour samples by alpha (fully transparent pixels become black).
    pub fn unpremultiply_alpha(&self) -> Result<Self> {
        self.scale_by_alpha(|alpha| if alpha == 0.0 { 0.0 } else { alpha.recip() })
    }

    fn scale_by_alpha(&self, factor: impl Fn(f32) -> f32) -> Result<Self> {
        if !self.color().has_alpha() {
            return Ok(self.clone());
        }
        let (c, colors) = (self.channels(), self.colors());
        let mut data = self.data().to_vec();
        for px in data.chunks_exact_mut(c) {
            let scale = factor(px[colors]);
            px[..colors].iter_mut().for_each(|s| *s *= scale);
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }
}
