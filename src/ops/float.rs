//! Crop, flips, rotation (right angles and arbitrary), levels, blending, Gaussian blur and (with `resize`) resizing for [`FloatImage`], without clamping the samples.

use super::{
    compose::{RotateGeometry, expanded_size, rotate_samples},
    filter::gaussian_planes,
};
use crate::{Error, FloatImage, Result, ops::Orientation, prelude::*};

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidArgument(message.into())
}

impl FloatImage {
    fn remap(&self, width: u32, height: u32, from: impl Fn(usize, usize) -> (usize, usize)) -> Self {
        let (w, c) = (self.width() as usize, self.channels());
        let source = self.data();
        let mut data = Vec::with_capacity(width as usize * height as usize * c);
        for y in 0..height as usize {
            for x in 0..width as usize {
                let (sx, sy) = from(x, y);
                data.extend_from_slice(&source[(sy * w + sx) * c..(sy * w + sx + 1) * c]);
            }
        }
        Self::new(width, height, self.color(), data).expect("remap keeps the sample count")
    }

    /// Rotates clockwise by `degrees` around the centre on a canvas of the same size, with bilinear sampling; what falls outside the source is `fill` (one value per channel).
    pub fn rotate(&self, degrees: f32, fill: &[f32]) -> Result<Self> {
        self.rotate_onto(degrees, fill, (self.width(), self.height()))
    }

    /// Like [`FloatImage::rotate`] on a canvas grown to the bounding box of the rotated image.
    pub fn rotate_expand(&self, degrees: f32, fill: &[f32]) -> Result<Self> {
        if !degrees.is_finite() {
            return Err(invalid("angle must be finite"));
        }
        self.rotate_onto(degrees, fill, expanded_size(self.width(), self.height(), degrees))
    }

    fn rotate_onto(&self, degrees: f32, fill: &[f32], (out_w, out_h): (u32, u32)) -> Result<Self> {
        let c = self.channels();
        if fill.len() != c {
            return Err(invalid(format!("{} fill values for {c} channels", fill.len())));
        }
        if !degrees.is_finite() {
            return Err(invalid("angle must be finite"));
        }
        let (w, h) = (self.width() as usize, self.height() as usize);
        let total = (out_w as usize)
            .checked_mul(out_h as usize)
            .and_then(|p| p.checked_mul(c))
            .ok_or_else(|| invalid("rotated size overflows"))?;
        let geometry = RotateGeometry {
            source: (w, h, c),
            out: (out_w as usize, out_h as usize),
            centres: (
                ((w as f32 - 1.0) / 2.0, (h as f32 - 1.0) / 2.0),
                ((out_w as f32 - 1.0) / 2.0, (out_h as f32 - 1.0) / 2.0),
            ),
            sin_cos: super::compose::sin_cos_degrees(degrees),
        };
        let data = rotate_samples(self.data(), fill, &geometry, total, |v| v, |v| v);
        Self::new(out_w, out_h, self.color(), data)
    }

    pub fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Self> {
        if width == 0
            || height == 0
            || x.saturating_add(width) > self.width()
            || y.saturating_add(height) > self.height()
        {
            return Err(invalid(format!(
                "crop {width}x{height}+{x}+{y} outside {}x{}",
                self.width(),
                self.height()
            )));
        }
        Ok(self.remap(width, height, |cx, cy| (cx + x as usize, cy + y as usize)))
    }

    pub fn flip_horizontal(&self) -> Self {
        let w = self.width() as usize;
        self.remap(self.width(), self.height(), |x, y| (w - 1 - x, y))
    }

    pub fn flip_vertical(&self) -> Self {
        let h = self.height() as usize;
        self.remap(self.width(), self.height(), |x, y| (x, h - 1 - y))
    }

    /// Separable Gaussian blur with the kernel cut at three standard deviations; the alpha channel is left as it is.
    pub fn gaussian_blur(&self, sigma: f32) -> Result<Self> {
        let (w, h, c) = (self.width() as usize, self.height() as usize, self.channels());
        let mut data = gaussian_planes(self.data(), w, h, c, sigma, 1)?;
        if self.color().has_alpha() {
            for (out, original) in data.chunks_exact_mut(c).zip(self.data().chunks_exact(c)) {
                out[c - 1] = original[c - 1];
            }
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }

    /// Convolution with an odd square `kernel` of `size` x `size` weights (row by row), divided by `divisor`, edges replicated and samples not clamped; the alpha channel is left as it is.
    pub fn convolve(&self, kernel: &[f32], size: usize, divisor: f32) -> Result<Self> {
        if size == 0 || size.is_multiple_of(2) || size.checked_mul(size) != Some(kernel.len()) {
            return Err(invalid(format!("{} kernel values for size {size}", kernel.len())));
        }
        if divisor == 0.0 || divisor.is_nan() {
            return Err(invalid("divisor must be non-zero"));
        }
        let (w, h, c) = (self.width() as usize, self.height() as usize, self.channels());
        let keep = if self.color().has_alpha() { c - 1 } else { c };
        let source = self.data();
        let half = (size / 2) as isize;
        let mut out = source.to_vec();
        for y in 0..h {
            for x in 0..w {
                for k in 0..keep {
                    let mut sum = 0f32;
                    for (i, weight) in kernel.iter().enumerate() {
                        let sx = (x as isize + (i % size) as isize - half).clamp(0, w as isize - 1) as usize;
                        let sy = (y as isize + (i / size) as isize - half).clamp(0, h as isize - 1) as usize;
                        sum += weight * source[(sy * w + sx) * c + k];
                    }
                    out[(y * w + x) * c + k] = sum / divisor;
                }
            }
        }
        Self::new(self.width(), self.height(), self.color(), out)
    }

    /// Clockwise.
    pub fn rotate90(&self) -> Self {
        let h = self.height() as usize;
        self.remap(self.height(), self.width(), |x, y| (y, h - 1 - x))
    }

    pub fn rotate180(&self) -> Self {
        let (w, h) = (self.width() as usize, self.height() as usize);
        self.remap(self.width(), self.height(), |x, y| (w - 1 - x, h - 1 - y))
    }

    /// Clockwise.
    pub fn rotate270(&self) -> Self {
        let w = self.width() as usize;
        self.remap(self.height(), self.width(), |x, y| (w - 1 - y, x))
    }

    /// Turns a picture stored with an EXIF orientation into how it should be displayed.
    pub fn apply_orientation(&self, orientation: Orientation) -> Self {
        let (width, height) = orientation.displayed(self.width(), self.height());
        let source = orientation.source(self.width() as usize, self.height() as usize);
        self.remap(width, height, source)
    }

    /// Stretches `black..white` to 0..1 and applies `gamma` (above 1 brightens) to the colour samples; values are not clamped
    /// above 1, below `black` they become 0.
    pub fn levels(&self, black: f32, white: f32, gamma: f32) -> Result<Self> {
        if !black.is_finite() || !white.is_finite() || black >= white || gamma <= 0.0 || gamma.is_nan() {
            return Err(invalid(format!("levels {black} {white} {gamma}")));
        }
        let (c, exponent) = (self.channels(), 1.0 / gamma);
        let colors = if self.color().has_alpha() { c - 1 } else { c };
        let mut data = self.data().to_vec();
        for px in data.chunks_exact_mut(c) {
            for s in &mut px[..colors] {
                *s = ((*s - black) / (white - black)).max(0.0).powf(exponent);
            }
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }

    /// Source-over compositing of `top` at `(x, y)` (may be partly or fully outside) on a copy of this image, straight alpha.
    /// Both images need the same colour type.
    pub fn blend_over(&self, top: &Self, x: i64, y: i64) -> Result<Self> {
        if top.color() != self.color() {
            return Err(invalid("blend_over needs the same colour type"));
        }
        let (c, w, h) = (self.channels(), i64::from(self.width()), i64::from(self.height()));
        let has_alpha = self.color().has_alpha();
        let colors = if has_alpha { c - 1 } else { c };
        let mut data = self.data().to_vec();
        for ty in 0..i64::from(top.height()) {
            for tx in 0..i64::from(top.width()) {
                let (dx, dy) = (x.saturating_add(tx), y.saturating_add(ty));
                if dx < 0 || dy < 0 || dx >= w || dy >= h {
                    continue;
                }
                let s = &top.data()[(ty as usize * top.width() as usize + tx as usize) * c..][..c];
                let d = &mut data[(dy as usize * w as usize + dx as usize) * c..][..c];
                let sa = if has_alpha { s[c - 1] } else { 1.0 };
                let da = if has_alpha { d[c - 1] } else { 1.0 };
                let out_a = sa + da * (1.0 - sa);
                for k in 0..colors {
                    d[k] = if out_a > 0.0 {
                        (s[k] * sa + d[k] * da * (1.0 - sa)) / out_a
                    } else {
                        0.0
                    };
                }
                if has_alpha {
                    d[c - 1] = out_a;
                }
            }
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }
}

#[cfg(feature = "resize")]
mod resize {
    use fast_image_resize::{
        PixelType, ResizeOptions, Resizer,
        images::{Image as FirImage, ImageRef},
    };

    use super::invalid;
    use crate::{ColorType, FloatImage, Result, ops::Filter};

    const fn pixel_type(color: ColorType) -> PixelType {
        match color {
            ColorType::Gray => PixelType::F32,
            ColorType::GrayAlpha => PixelType::F32x2,
            ColorType::Rgb => PixelType::F32x3,
            ColorType::Rgba | ColorType::Cmyk => PixelType::F32x4,
        }
    }

    impl FloatImage {
        /// Exact size. Images with alpha are resampled premultiplied; values outside 0..1 (HDR) are kept.
        pub fn resize(&self, width: u32, height: u32, filter: Filter) -> Result<Self> {
            self.resize_region(None, width, height, filter)
        }

        /// Resizes the fractional source box `(left, top, width, height)` in pixels, like `Image::resize_crop`.
        pub fn resize_crop(
            &self,
            source: (f64, f64, f64, f64),
            width: u32,
            height: u32,
            filter: Filter,
        ) -> Result<Self> {
            self.resize_region(Some(source), width, height, filter)
        }

        fn resize_region(
            &self,
            source: Option<(f64, f64, f64, f64)>,
            width: u32,
            height: u32,
            filter: Filter,
        ) -> Result<Self> {
            if width == 0 || height == 0 {
                return Err(invalid("resize to an empty image"));
            }
            let c = self.channels();
            super::super::sample_count(width, height, c * size_of::<f32>())?;
            let alpha = self.color().has_alpha();
            let mut samples = self.data().to_vec();
            if alpha {
                for px in samples.chunks_exact_mut(c) {
                    let a = px[c - 1];
                    px[..c - 1].iter_mut().for_each(|v| *v *= a);
                }
            }
            let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_ne_bytes()).collect();
            let pt = pixel_type(self.color());
            let src = ImageRef::new(self.width(), self.height(), &bytes, pt).map_err(|e| invalid(e.to_string()))?;
            let mut dst = FirImage::new(width, height, pt);
            // alpha is premultiplied above, so the resizer must not multiply it again (nor treat the K of CMYK as alpha)
            let mut options = ResizeOptions::new().resize_alg(filter.alg()).use_alpha(false);
            if let Some((left, top, w, h)) = source {
                let inside = left >= 0.0
                    && top >= 0.0
                    && w > 0.0
                    && h > 0.0
                    && left + w <= f64::from(self.width())
                    && top + h <= f64::from(self.height());
                if !inside {
                    return Err(invalid("source box outside the image"));
                }
                options = options.crop(left, top, w, h);
            }
            Resizer::new()
                .resize(&src, &mut dst, &options)
                .map_err(|e| invalid(e.to_string()))?;
            let mut data: Vec<f32> = dst
                .buffer()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&b| f32::from_ne_bytes(b))
                .collect();
            if alpha {
                for px in data.chunks_exact_mut(c) {
                    let a = px[c - 1];
                    if a > 0.0 {
                        px[..c - 1].iter_mut().for_each(|v| *v /= a);
                    }
                }
            }
            Self::new(width, height, self.color(), data)
        }
    }
}
