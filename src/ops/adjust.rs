//! Per-pixel adjustments and canvas changes; all work on every bit depth by going through `u16` samples.

use crate::{ColorType, Error, Image, Pixels, Result, prelude::*};

fn color_channels(image: &Image) -> usize {
    image.channels() - usize::from(image.color().has_alpha())
}

struct PadLayout {
    size: (usize, usize),
    offset: (usize, usize),
    padded_width: usize,
    channels: usize,
}

fn pad_samples<T: Copy>(source: &[T], fill: &[T], layout: &PadLayout, total: usize) -> Vec<T> {
    let (w, h) = layout.size;
    let (c, nw) = (layout.channels, layout.padded_width);
    let mut out = Vec::with_capacity(total);
    for _ in 0..total / c {
        out.extend_from_slice(fill);
    }
    for y in 0..h {
        let at = ((y + layout.offset.1) * nw + layout.offset.0) * c;
        out[at..at + w * c].copy_from_slice(&source[y * w * c..(y + 1) * w * c]);
    }
    out
}

impl Image {
    fn map_color_samples(&self, f: impl Fn(u16) -> u16) -> Self {
        let (c, keep) = (self.channels(), color_channels(self));
        let mut samples = self.samples_u16();
        for px in samples.chunks_exact_mut(c) {
            for s in &mut px[..keep] {
                *s = f(*s);
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), samples)
            .unwrap_or_else(|_| self.clone())
    }

    /// Negative: every colour sample becomes `max - sample`, alpha stays.
    pub fn invert(&self) -> Self {
        let max = self.max_value();
        self.map_color_samples(|s| max - s)
    }

    /// `out = in ^ (1 / gamma)` on the normalised colour samples; `gamma` above 1 brightens.
    pub fn gamma(&self, gamma: f32) -> Self {
        let max = f32::from(self.max_value());
        let exponent = 1.0 / gamma.max(f32::MIN_POSITIVE);
        self.map_color_samples(|s| ((f32::from(s) / max).powf(exponent) * max).round().clamp(0.0, max) as u16)
    }

    /// `brightness` is added (in fractions of the full range, -1 to 1) after the contrast is applied around mid gray;
    /// `contrast` 1 changes nothing.
    pub fn brightness_contrast(&self, brightness: f32, contrast: f32) -> Self {
        let max = f32::from(self.max_value());
        self.map_color_samples(|s| {
            (((f32::from(s) / max - 0.5) * contrast + 0.5 + brightness) * max)
                .round()
                .clamp(0.0, max) as u16
        })
    }

    /// Composites over an opaque background colour (as many values as the colour channels, in the image's own range);
    /// images without alpha are returned as they are.
    pub fn flatten(&self, background: &[u16]) -> Result<Self> {
        if !self.color().has_alpha() {
            return Ok(self.clone());
        }
        let keep = color_channels(self);
        if background.len() != keep {
            return Err(Error::InvalidArgument(format!(
                "{} background values for {keep} channels",
                background.len()
            )));
        }
        let max = u32::from(self.max_value());
        let c = self.channels();
        let mut out = Vec::with_capacity(self.pixel_count() * keep);
        for px in self.samples_u16().chunks_exact(c) {
            let alpha = u32::from(px[keep]);
            for (s, bg) in px[..keep].iter().zip(background) {
                out.push(((u32::from(*s) * alpha + u32::from(*bg) * (max - alpha) + max / 2) / max) as u16);
            }
        }
        let color = if keep == 1 { ColorType::Gray } else { ColorType::Rgb };
        Self::from_samples(self.width(), self.height(), self.bits(), color, out)
    }

    /// Levels: the input range from `black` to `white` (fractions of the full range) is stretched to the full range,
    /// then `gamma` is applied (above 1 brightens).
    pub fn levels(&self, black: f32, white: f32, gamma: f32) -> Result<Self> {
        let in_range = |v: f32| (0.0..=1.0).contains(&v);
        if !in_range(black) || !in_range(white) || black >= white || gamma <= 0.0 || gamma.is_nan() {
            return Err(Error::InvalidArgument(format!("levels {black} {white} {gamma}")));
        }
        let max = f32::from(self.max_value());
        let exponent = 1.0 / gamma;
        Ok(self.map_color_samples(|s| {
            let v = ((f32::from(s) / max - black) / (white - black)).clamp(0.0, 1.0);
            (v.powf(exponent) * max).round().clamp(0.0, max) as u16
        }))
    }

    /// Colour saturation: 0 gives gray, 1 changes nothing, above 1 intensifies. Only RGB and RGBA images change.
    pub fn saturate(&self, factor: f32) -> Self {
        if color_channels(self) != 3 {
            return self.clone();
        }
        let (c, max) = (self.channels(), f32::from(self.max_value()));
        let mut samples = self.samples_u16();
        for px in samples.chunks_exact_mut(c) {
            let luma = 0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]);
            for s in &mut px[..3] {
                *s = (luma + (f32::from(*s) - luma) * factor).round().clamp(0.0, max) as u16;
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), samples)
            .unwrap_or_else(|_| self.clone())
    }

    /// Multiplies the colour samples by alpha.
    pub fn premultiply_alpha(&self) -> Self {
        if !self.color().has_alpha() {
            return self.clone();
        }
        let (keep, c, max) = (color_channels(self), self.channels(), u32::from(self.max_value()));
        let mut samples = self.samples_u16();
        for px in samples.chunks_exact_mut(c) {
            let alpha = u32::from(px[keep]);
            for s in &mut px[..keep] {
                *s = ((u32::from(*s) * alpha + max / 2) / max) as u16;
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), samples)
            .unwrap_or_else(|_| self.clone())
    }

    /// Divides the colour samples by alpha (fully transparent pixels become black).
    pub fn unpremultiply_alpha(&self) -> Self {
        if !self.color().has_alpha() {
            return self.clone();
        }
        let (keep, c, max) = (color_channels(self), self.channels(), u32::from(self.max_value()));
        let mut samples = self.samples_u16();
        for px in samples.chunks_exact_mut(c) {
            let alpha = u32::from(px[keep]);
            for s in &mut px[..keep] {
                *s = (u32::from(*s) * max + alpha / 2)
                    .checked_div(alpha)
                    .map_or(0, |v| v.min(max) as u16);
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), samples)
            .unwrap_or_else(|_| self.clone())
    }

    /// Grows the canvas by the given margins, filled with `fill` (one value per channel, alpha included).
    pub fn pad(&self, left: u32, top: u32, right: u32, bottom: u32, fill: &[u16]) -> Result<Self> {
        let c = self.channels();
        if fill.len() != c {
            return Err(Error::InvalidArgument(format!(
                "{} fill values for {c} channels",
                fill.len()
            )));
        }
        let new_w = self.width().checked_add(left).and_then(|v| v.checked_add(right));
        let new_h = self.height().checked_add(top).and_then(|v| v.checked_add(bottom));
        let (Some(new_w), Some(new_h)) = (new_w, new_h) else {
            return Err(Error::InvalidArgument("padded size overflows".into()));
        };
        let (w, h) = (self.width() as usize, self.height() as usize);
        let (nw, nh) = (new_w as usize, new_h as usize);
        let total = nw
            .checked_mul(nh)
            .and_then(|p| p.checked_mul(c))
            .ok_or_else(|| Error::InvalidArgument("padded size overflows".into()))?;
        let layout = PadLayout {
            size: (w, h),
            offset: (left as usize, top as usize),
            padded_width: nw,
            channels: c,
        };
        let pixels = match self.pixels() {
            Pixels::U8(source) => {
                let fill: Vec<u8> = fill.iter().map(|&v| u8::try_from(v).unwrap_or(u8::MAX)).collect();
                Pixels::U8(pad_samples(source, &fill, &layout, total))
            }
            Pixels::U16(source) => Pixels::U16(pad_samples(source, fill, &layout, total)),
        };
        Self::new(new_w, new_h, self.bits(), self.color(), pixels)
    }

    /// Per channel counts of every sample value: `channels()` vectors of `max_value() + 1` entries.
    pub fn histogram(&self) -> Vec<Vec<u64>> {
        let c = self.channels();
        let mut counts = vec![vec![0u64; usize::from(self.max_value()) + 1]; c];
        for px in self.samples_u16().chunks_exact(c) {
            for (k, &s) in px.iter().enumerate() {
                counts[k][usize::from(s)] += 1;
            }
        }
        counts
    }

    /// Bilinear resampling with pixel-centre alignment; no feature needed (for quality use `resize`). Shrinking by
    /// more than 2x aliases, shrink with `downscale_box` first.
    pub fn resize_bilinear(&self, width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidArgument(format!("empty target {width}x{height}")));
        }
        let c = self.channels();
        let (w, h) = (self.width() as usize, self.height() as usize);
        let (nw, nh) = (width as usize, height as usize);
        let total = nw
            .checked_mul(nh)
            .and_then(|p| p.checked_mul(c))
            .ok_or_else(|| Error::InvalidArgument("target size overflows".into()))?;
        let source = self.samples_u16();
        let axis = |n: usize, old: usize| -> Vec<(usize, usize, f32)> {
            (0..n)
                .map(|i| {
                    let at = ((i as f32 + 0.5) * old as f32 / n as f32 - 0.5).clamp(0.0, (old - 1) as f32);
                    let low = at.floor() as usize;
                    (low, (low + 1).min(old - 1), at - low as f32)
                })
                .collect()
        };
        let (xs, ys) = (axis(nw, w), axis(nh, h));
        let mut out = Vec::with_capacity(total);
        for &(y0, y1, fy) in &ys {
            for &(x0, x1, fx) in &xs {
                for k in 0..c {
                    let at = |x: usize, y: usize| f32::from(source[(y * w + x) * c + k]);
                    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                    let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                    out.push((top * (1.0 - fy) + bottom * fy).round() as u16);
                }
            }
        }
        Self::from_samples(width, height, self.bits(), self.color(), out)
    }

    /// Rescales the samples to `bits` bits per sample (1 to 16), rounding to nearest: `v * new_max / old_max`.
    pub fn convert_bits(&self, bits: u8) -> Result<Self> {
        if !(1..=16).contains(&bits) {
            return Err(Error::InvalidArgument(format!("{bits} bits per sample")));
        }
        if bits == self.bits() {
            return Ok(self.clone());
        }
        let (old_max, new_max) = (u32::from(self.max_value()), u32::from(crate::image::max_value(bits)));
        let samples = self
            .samples_u16()
            .iter()
            .map(|&v| ((u32::from(v) * new_max + old_max / 2) / old_max) as u16)
            .collect();
        Self::from_samples(self.width(), self.height(), bits, self.color(), samples)
    }
}
