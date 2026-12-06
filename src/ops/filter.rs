//! Neighbourhood filters, histogram equalisation, trimming and bilevel conversion; all work on every bit depth by
//! going through `u16` samples. Filters leave an alpha channel alone and clamp coordinates at the image edge.

use crate::{ColorType, Error, Image, Pixels, Result};

fn color_channels(image: &Image) -> usize {
    image.channels() - usize::from(image.color().has_alpha())
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidArgument(message.into())
}

impl Image {
    /// Convolution with an odd square `kernel` of `size` x `size` weights (row by row), divided by `divisor`.
    pub fn convolve(&self, kernel: &[f32], size: usize, divisor: f32) -> Result<Self> {
        if size == 0 || size.is_multiple_of(2) || kernel.len() != size * size {
            return Err(invalid(format!("{} kernel values for size {size}", kernel.len())));
        }
        if divisor == 0.0 || divisor.is_nan() {
            return Err(invalid("divisor must be non-zero"));
        }
        let (w, h, c, keep) = (
            self.width() as usize,
            self.height() as usize,
            self.channels(),
            color_channels(self),
        );
        let source = self.samples_u16();
        let max = f32::from(self.max_value());
        let half = (size / 2) as isize;
        let mut out = source.clone();
        for y in 0..h {
            for x in 0..w {
                for k in 0..keep {
                    let mut sum = 0f32;
                    for (i, weight) in kernel.iter().enumerate() {
                        let sx = (x as isize + (i % size) as isize - half).clamp(0, w as isize - 1) as usize;
                        let sy = (y as isize + (i / size) as isize - half).clamp(0, h as isize - 1) as usize;
                        sum += weight * f32::from(source[(sy * w + sx) * c + k]);
                    }
                    out[(y * w + x) * c + k] = (sum / divisor).round().clamp(0.0, max) as u16;
                }
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), out)
    }

    /// Mean of the `(2 * radius + 1)` square around every pixel.
    pub fn box_blur(&self, radius: usize) -> Result<Self> {
        let size = 2 * radius + 1;
        self.convolve(&vec![1.0; size * size], size, (size * size) as f32)
    }

    /// Separable Gaussian blur with the kernel cut at three standard deviations. The alpha channel is left as it is.
    pub fn gaussian_blur(&self, sigma: f32) -> Result<Self> {
        if sigma <= 0.0 || sigma.is_nan() {
            return Err(invalid("sigma must be positive"));
        }
        let radius = (sigma * 3.0).ceil() as isize;
        let mut weights: Vec<f32> = (-radius..=radius)
            .map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp())
            .collect();
        let total: f32 = weights.iter().sum();
        for v in &mut weights {
            *v /= total;
        }
        let (w, h, c, keep) = (
            self.width() as usize,
            self.height() as usize,
            self.channels(),
            color_channels(self),
        );
        let max = f32::from(self.max_value());
        let mut current: Vec<f32> = self.samples_u16().iter().map(|&v| f32::from(v)).collect();
        for horizontal in [true, false] {
            let mut next = current.clone();
            for y in 0..h {
                for x in 0..w {
                    for k in 0..keep {
                        let mut sum = 0f32;
                        for (i, weight) in weights.iter().enumerate() {
                            let offset = i as isize - radius;
                            let (sx, sy) = if horizontal {
                                ((x as isize + offset).clamp(0, w as isize - 1) as usize, y)
                            } else {
                                (x, (y as isize + offset).clamp(0, h as isize - 1) as usize)
                            };
                            sum += weight * current[(sy * w + sx) * c + k];
                        }
                        next[(y * w + x) * c + k] = sum;
                    }
                }
            }
            current = next;
        }
        let samples = current.iter().map(|v| v.round().clamp(0.0, max) as u16).collect();
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), samples)
    }

    /// Unsharp mask: `original + amount * (original - gaussian_blur(sigma))`.
    pub fn sharpen(&self, sigma: f32, amount: f32) -> Result<Self> {
        let blurred = self.gaussian_blur(sigma)?.samples_u16();
        let (c, keep) = (self.channels(), color_channels(self));
        let max = f32::from(self.max_value());
        let mut samples = self.samples_u16();
        for (px, soft) in samples.chunks_exact_mut(c).zip(blurred.chunks_exact(c)) {
            for k in 0..keep {
                let (original, blur) = (f32::from(px[k]), f32::from(soft[k]));
                px[k] = (original + amount * (original - blur)).round().clamp(0.0, max) as u16;
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), samples)
    }

    /// Median of every colour channel over the `(2 * radius + 1)` square (alpha stays), good against salt and pepper noise.
    pub fn median_filter(&self, radius: usize) -> Result<Self> {
        if radius == 0 {
            return Ok(self.clone());
        }
        let (w, h, c, keep) = (
            self.width() as usize,
            self.height() as usize,
            self.channels(),
            color_channels(self),
        );
        let source = self.samples_u16();
        let r = radius as isize;
        let mut out = source.clone();
        let mut window: Vec<u16> = Vec::with_capacity((2 * radius + 1).pow(2));
        for y in 0..h {
            for x in 0..w {
                for k in 0..keep {
                    window.clear();
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let sx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                            let sy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                            window.push(source[(sy * w + sx) * c + k]);
                        }
                    }
                    window.sort_unstable();
                    out[(y * w + x) * c + k] = window[window.len() / 2];
                }
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), out)
    }

    /// Edge strength: the Sobel gradient magnitude of the luminance as a gray image of the same depth (clamped).
    pub fn sobel(&self) -> Result<Self> {
        let (w, h) = (self.width() as usize, self.height() as usize);
        let gray = self.to_color(ColorType::Gray);
        let c = gray.channels();
        let luma: Vec<f32> = gray.samples_u16().iter().step_by(c).map(|&v| f32::from(v)).collect();
        let max = f32::from(self.max_value());
        let at =
            |x: isize, y: isize| luma[(y.clamp(0, h as isize - 1) as usize) * w + x.clamp(0, w as isize - 1) as usize];
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h as isize {
            for x in 0..w as isize {
                let gx = -at(x - 1, y - 1) - 2.0 * at(x - 1, y) - at(x - 1, y + 1)
                    + at(x + 1, y - 1)
                    + 2.0 * at(x + 1, y)
                    + at(x + 1, y + 1);
                let gy = -at(x - 1, y - 1) - 2.0 * at(x, y - 1) - at(x + 1, y - 1)
                    + at(x - 1, y + 1)
                    + 2.0 * at(x, y + 1)
                    + at(x + 1, y + 1);
                out.push(gx.hypot(gy).round().clamp(0.0, max) as u16);
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), ColorType::Gray, out)
    }

    /// Histogram equalisation of every colour channel separately (alpha stays); flat channels are left alone.
    pub fn equalize(&self) -> Self {
        let (c, keep) = (self.channels(), color_channels(self));
        let max = u64::from(self.max_value());
        let total = self.pixel_count() as u64;
        let histogram = self.histogram();
        let tables: Vec<Vec<u16>> = histogram[..keep]
            .iter()
            .map(|counts| {
                let mut seen = 0u64;
                let cdf: Vec<u64> = counts
                    .iter()
                    .map(|&n| {
                        seen += n;
                        seen
                    })
                    .collect();
                let first = cdf.iter().copied().find(|&v| v > 0).unwrap_or(0);
                (0..counts.len())
                    .map(|v| {
                        if total == first {
                            return v as u16;
                        }
                        let scaled = (cdf[v].saturating_sub(first)) as f64 / (total - first) as f64 * max as f64;
                        scaled.round() as u16
                    })
                    .collect()
            })
            .collect();
        let mut samples = self.samples_u16();
        for px in samples.chunks_exact_mut(c) {
            for k in 0..keep {
                px[k] = tables[k][usize::from(px[k])];
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), samples)
            .unwrap_or_else(|_| self.clone())
    }

    /// Crops away the border whose pixels all differ from the top left pixel by at most `tolerance` in every channel.
    pub fn trim(&self, tolerance: u16) -> Result<Self> {
        let (w, h, c) = (self.width() as usize, self.height() as usize, self.channels());
        let samples = self.samples_u16();
        let reference = &samples[..c];
        let differs = |x: usize, y: usize| {
            samples[(y * w + x) * c..][..c]
                .iter()
                .zip(reference)
                .any(|(&a, &b)| a.abs_diff(b) > tolerance)
        };
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if differs(x, y) {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if x1 == 0 {
            return Err(invalid("the image is uniform, nothing is left after trimming"));
        }
        self.crop(x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32)
    }

    /// One channel (colour or alpha, in storage order) as a gray image.
    pub fn extract_channel(&self, index: usize) -> Result<Self> {
        let c = self.channels();
        if index >= c {
            return Err(invalid(format!("channel {index} of {c}")));
        }
        let samples = self.samples_u16().into_iter().skip(index).step_by(c).collect();
        Self::from_samples(self.width(), self.height(), self.bits(), ColorType::Gray, samples)
    }

    fn luma_levels(&self) -> Vec<f32> {
        let gray = self.to_color(ColorType::Gray);
        let c = gray.channels();
        let max = f32::from(gray.max_value());
        gray.samples_u16()
            .iter()
            .step_by(c)
            .map(|&v| f32::from(v) / max)
            .collect()
    }

    /// 1-bit gray image: 1 where the luminance (0 to 1) is at least `level`.
    pub fn threshold(&self, level: f32) -> Result<Self> {
        let bits = self.luma_levels().iter().map(|&v| u8::from(v >= level)).collect();
        Self::new(self.width(), self.height(), 1, ColorType::Gray, Pixels::U8(bits))
    }

    /// 1-bit gray image by Floyd-Steinberg error diffusion of the luminance.
    pub fn dither_bilevel(&self) -> Result<Self> {
        let (w, h) = (self.width() as usize, self.height() as usize);
        let mut levels = self.luma_levels();
        let mut bits = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let old = levels[y * w + x];
                let new = if old >= 0.5 { 1.0 } else { 0.0 };
                bits[y * w + x] = new as u8;
                let error = old - new;
                let mut spread = |dx: isize, dy: usize, weight: f32| {
                    let nx = x as isize + dx;
                    if (0..w as isize).contains(&nx) && y + dy < h {
                        levels[(y + dy) * w + nx as usize] += error * weight;
                    }
                };
                spread(1, 0, 7.0 / 16.0);
                spread(-1, 1, 3.0 / 16.0);
                spread(0, 1, 5.0 / 16.0);
                spread(1, 1, 1.0 / 16.0);
            }
        }
        Self::new(self.width(), self.height(), 1, ColorType::Gray, Pixels::U8(bits))
    }
}
