//! Neighbourhood filters, padding, flattening and histograms for [`FloatImage`].

use crate::{ColorType, Error, FloatImage, Result, prelude::*};

const SOBEL_X: [f32; 9] = [-1.0, 0.0, 1.0, -2.0, 0.0, 2.0, -1.0, 0.0, 1.0];
const SOBEL_Y: [f32; 9] = [-1.0, -2.0, -1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 1.0];
const SOBEL_SIZE: usize = 3;
const MAX_MEDIAN_RADIUS: usize = 64;

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidArgument(message.into())
}

fn colors_of(color: ColorType) -> usize {
    if color.has_alpha() {
        color.channels() - 1
    } else {
        color.channels()
    }
}

impl FloatImage {
    /// Adds a border of `fill` (one value per channel) around the image.
    pub fn pad(&self, left: u32, top: u32, right: u32, bottom: u32, fill: &[f32]) -> Result<Self> {
        let c = self.channels();
        if fill.len() != c {
            return Err(invalid(format!("{} fill values for {c} channels", fill.len())));
        }
        let width = self.width().checked_add(left).and_then(|w| w.checked_add(right));
        let height = self.height().checked_add(top).and_then(|h| h.checked_add(bottom));
        let (Some(width), Some(height)) = (width, height) else {
            return Err(invalid("padded size overflows"));
        };
        let total = (width as usize)
            .checked_mul(height as usize)
            .and_then(|p| p.checked_mul(c))
            .ok_or_else(|| invalid("padded size overflows"))?;
        let mut data: Vec<f32> = fill.iter().copied().cycle().take(total).collect();
        let row = self.width() as usize * c;
        for (y, line) in self.data().chunks_exact(row).enumerate() {
            let start = ((y + top as usize) * width as usize + left as usize) * c;
            data[start..start + row].copy_from_slice(line);
        }
        Self::new(width, height, self.color(), data)
    }

    /// Composites over an opaque `background` (one value per colour channel) and drops the alpha channel; images without alpha are returned as they are.
    pub fn flatten(&self, background: &[f32]) -> Result<Self> {
        if !self.color().has_alpha() {
            return Ok(self.clone());
        }
        let (c, colors) = (self.channels(), colors_of(self.color()));
        if background.len() != colors {
            return Err(invalid(format!(
                "{} background values for {colors} colour channels",
                background.len()
            )));
        }
        let mut data = Vec::with_capacity(self.data().len() / c * colors);
        for px in self.data().chunks_exact(c) {
            let alpha = px[colors];
            data.extend(
                px[..colors]
                    .iter()
                    .zip(background)
                    .map(|(s, b)| s * alpha + b * (1.0 - alpha)),
            );
        }
        let color = if colors == 1 { ColorType::Gray } else { ColorType::Rgb };
        Self::new(self.width(), self.height(), color, data)
    }

    /// Counts per colour channel (alpha is skipped) in `bins` equal bins over 0..1; samples outside the range land in the first or last bin, NaN is ignored.
    pub fn histogram(&self, bins: usize) -> Result<Vec<Vec<u64>>> {
        if bins == 0 {
            return Err(invalid("histogram needs at least one bin"));
        }
        let (c, colors) = (self.channels(), colors_of(self.color()));
        let mut counts = vec![vec![0u64; bins]; colors];
        let last = bins - 1;
        for px in self.data().chunks_exact(c) {
            for (channel, &s) in counts.iter_mut().zip(&px[..colors]) {
                if !s.is_nan() {
                    channel[((s.clamp(0.0, 1.0) * bins as f32) as usize).min(last)] += 1;
                }
            }
        }
        Ok(counts)
    }

    /// Median over a square window of side `2 * radius + 1` on every channel; the border is clamped.
    pub fn median(&self, radius: usize) -> Result<Self> {
        if radius > MAX_MEDIAN_RADIUS {
            return Err(invalid(format!("median radius {radius} above {MAX_MEDIAN_RADIUS}")));
        }
        let (w, h, c) = (self.width() as usize, self.height() as usize, self.channels());
        let source = self.data();
        let side = 2 * radius + 1;
        let mut window = Vec::with_capacity(side * side);
        let mut data = Vec::with_capacity(source.len());
        for y in 0..h {
            for x in 0..w {
                for ch in 0..c {
                    window.clear();
                    for wy in y.saturating_sub(radius)..=(y + radius).min(h - 1) {
                        for wx in x.saturating_sub(radius)..=(x + radius).min(w - 1) {
                            window.push(source[(wy * w + wx) * c + ch]);
                        }
                    }
                    let mid = window.len() / 2;
                    data.push(*window.select_nth_unstable_by(mid, f32::total_cmp).1);
                }
            }
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }

    /// Sobel gradient magnitude `sqrt(gx^2 + gy^2)` per colour channel; alpha is kept; the border is clamped.
    pub fn sobel(&self) -> Result<Self> {
        let (w, h, c) = (self.width() as usize, self.height() as usize, self.channels());
        let colors = colors_of(self.color());
        let source = self.data();
        let mut data = source.to_vec();
        let reach = SOBEL_SIZE / 2;
        for y in 0..h {
            for x in 0..w {
                for ch in 0..colors {
                    let (mut gx, mut gy) = (0.0f32, 0.0f32);
                    for ky in 0..SOBEL_SIZE {
                        let sy = (y + ky).saturating_sub(reach).min(h - 1);
                        for kx in 0..SOBEL_SIZE {
                            let sx = (x + kx).saturating_sub(reach).min(w - 1);
                            let s = source[(sy * w + sx) * c + ch];
                            gx += s * SOBEL_X[ky * SOBEL_SIZE + kx];
                            gy += s * SOBEL_Y[ky * SOBEL_SIZE + kx];
                        }
                    }
                    data[(y * w + x) * c + ch] = gx.hypot(gy);
                }
            }
        }
        Self::new(self.width(), self.height(), self.color(), data)
    }
}
