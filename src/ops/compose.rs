//! Resampling without a feature, free rotation and alpha compositing; all work on every bit depth through `u16`
//! samples.

use crate::{Error, Image, Result};

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidArgument(message.into())
}

impl Image {
    /// Nearest neighbour resampling with pixel-centre alignment (keeps hard edges, for pixel art and masks).
    pub fn resize_nearest(&self, width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(invalid(format!("empty target {width}x{height}")));
        }
        let c = self.channels();
        let (w, h) = (self.width() as usize, self.height() as usize);
        let (nw, nh) = (width as usize, height as usize);
        let total = nw
            .checked_mul(nh)
            .and_then(|p| p.checked_mul(c))
            .ok_or_else(|| invalid("target size overflows"))?;
        let source = self.samples_u16();
        let pick = |i: usize, new: usize, old: usize| ((2 * i + 1) * old / (2 * new)).min(old - 1);
        let mut out = Vec::with_capacity(total);
        for y in 0..nh {
            let sy = pick(y, nh, h);
            for x in 0..nw {
                let at = (sy * w + pick(x, nw, w)) * c;
                out.extend_from_slice(&source[at..at + c]);
            }
        }
        Self::from_samples(width, height, self.bits(), self.color(), out)
    }

    /// Rotates clockwise by `degrees` around the centre on a canvas of the same size, with bilinear sampling; what
    /// falls outside the source is `fill` (one value per channel, alpha included).
    pub fn rotate(&self, degrees: f32, fill: &[u16]) -> Result<Self> {
        let c = self.channels();
        if fill.len() != c {
            return Err(invalid(format!("{} fill values for {c} channels", fill.len())));
        }
        if !degrees.is_finite() {
            return Err(invalid("angle must be finite"));
        }
        let (w, h) = (self.width() as usize, self.height() as usize);
        let (cx, cy) = ((w as f32 - 1.0) / 2.0, (h as f32 - 1.0) / 2.0);
        let (sin, cos) = degrees.to_radians().sin_cos();
        let source = self.samples_u16();
        let mut out = Vec::with_capacity(source.len());
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let (sx, sy) = (cx + dx * cos + dy * sin, cy - dx * sin + dy * cos);
                if sx < -0.5 || sy < -0.5 || sx > w as f32 - 0.5 || sy > h as f32 - 0.5 {
                    out.extend_from_slice(fill);
                    continue;
                }
                let (sx, sy) = (sx.clamp(0.0, (w - 1) as f32), sy.clamp(0.0, (h - 1) as f32));
                let (x0, y0) = (sx.floor() as usize, sy.floor() as usize);
                let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
                for k in 0..c {
                    let at = |px: usize, py: usize| f32::from(source[(py * w + px) * c + k]);
                    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                    let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                    out.push((top * (1.0 - fy) + bottom * fy).round() as u16);
                }
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), out)
    }

    /// Alpha "over" compositing of `overlay` with its top left corner at (`x`, `y`) (may be partly or fully outside);
    /// both images need the same bit depth, the result keeps the colour type of `self`.
    pub fn composite_over(&self, overlay: &Image, x: i64, y: i64) -> Result<Self> {
        if self.bits() != overlay.bits() {
            return Err(invalid(format!(
                "bit depths {} and {} differ",
                self.bits(),
                overlay.bits()
            )));
        }
        let (w, h) = (self.width() as i64, self.height() as i64);
        let (ow, oh) = (overlay.width() as i64, overlay.height() as i64);
        let base = self.to_color(crate::ColorType::Rgba);
        let top = overlay.to_color(crate::ColorType::Rgba);
        let max = f32::from(self.max_value());
        let mut out = base.samples_u16();
        let over = top.samples_u16();
        for oy in 0..oh {
            for ox in 0..ow {
                let (bx, by) = (x + ox, y + oy);
                if bx < 0 || by < 0 || bx >= w || by >= h {
                    continue;
                }
                let o = &over[((oy * ow + ox) * 4) as usize..][..4];
                let b = &mut out[((by * w + bx) * 4) as usize..][..4];
                let (alpha_top, alpha_base) = (f32::from(o[3]) / max, f32::from(b[3]) / max);
                let alpha = alpha_top + alpha_base * (1.0 - alpha_top);
                for k in 0..3 {
                    let mixed = if alpha == 0.0 {
                        0.0
                    } else {
                        (f32::from(o[k]) * alpha_top + f32::from(b[k]) * alpha_base * (1.0 - alpha_top)) / alpha
                    };
                    b[k] = mixed.round().clamp(0.0, max) as u16;
                }
                b[3] = (alpha * max).round().clamp(0.0, max) as u16;
            }
        }
        let blended = Self::from_samples(self.width(), self.height(), self.bits(), crate::ColorType::Rgba, out)?;
        Ok(blended.to_color(self.color()))
    }
}
