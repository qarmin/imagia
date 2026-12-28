//! Filled images, pasting, resampling without a feature, free rotation and alpha compositing; all work on every bit
//! depth.

use crate::{ColorType, Error, Image, Pixels, Result, prelude::*};

const ROTATE_EXPAND_EPSILON: f64 = 1e-3;
const RIGHT_ANGLE: f32 = 90.0;

/// Sine and cosine of an angle in degrees, exactly 0 and +-1 at multiples of 90 so right angles sample on the pixel grid.
pub(super) fn sin_cos_degrees(degrees: f32) -> (f32, f32) {
    let quarters = degrees / RIGHT_ANGLE;
    if quarters.fract() != 0.0 {
        return degrees.to_radians().sin_cos();
    }
    match quarters.rem_euclid(4.0) as u8 {
        0 => (0.0, 1.0),
        1 => (1.0, 0.0),
        2 => (0.0, -1.0),
        _ => (-1.0, 0.0),
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidArgument(message.into())
}

/// The rows [`Image::paste`] copies, in samples.
struct Span {
    rows: usize,
    len: usize,
    to: usize,
    to_stride: usize,
    from: usize,
    from_stride: usize,
}

impl Span {
    fn copy<T: Copy>(&self, to: &mut [T], from: &[T]) {
        for row in 0..self.rows {
            let (t, f) = (self.to + row * self.to_stride, self.from + row * self.from_stride);
            to[t..t + self.len].copy_from_slice(&from[f..f + self.len]);
        }
    }
}

impl Image {
    /// An image with every pixel `pixel` (one value per channel), like `image::ImageBuffer::from_pixel`.
    pub fn filled(width: u32, height: u32, bits: u8, color: ColorType, pixel: &[u16]) -> Result<Self> {
        if pixel.len() != color.channels() {
            return Err(invalid(format!("{} values for a {color:?} pixel", pixel.len())));
        }
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| invalid("image size overflows"))?;
        Self::from_samples(width, height, bits, color, pixel.repeat(count))
    }

    /// An 8-bit RGBA image of one colour.
    pub fn filled_rgba8(width: u32, height: u32, rgba: [u8; 4]) -> Result<Self> {
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| invalid("image size overflows"))?;
        Self::from_u8(width, height, ColorType::Rgba, rgba.repeat(count))
    }

    /// Copies `source` into this image with its top left corner at (`x`, `y`), in place; parts outside are clipped.
    /// Samples are replaced, not blended (`image::imageops::replace`, the same as `overlay` for opaque images; see
    /// [`Image::composite_over`] for alpha). Both images need the same colour type and bit depth.
    pub fn paste(&mut self, source: &Self, x: i64, y: i64) -> Result<()> {
        if (self.color(), self.bits()) != (source.color(), source.bits()) {
            return Err(invalid(format!(
                "pasting {:?} {}-bit into {:?} {}-bit",
                source.color(),
                source.bits(),
                self.color(),
                self.bits()
            )));
        }
        let (w, h) = (i64::from(self.width()), i64::from(self.height()));
        let (sw, sh) = (i64::from(source.width()), i64::from(source.height()));
        let (x0, y0, x1, y1) = (
            x.max(0),
            y.max(0),
            x.saturating_add(sw).min(w),
            y.saturating_add(sh).min(h),
        );
        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }
        let c = self.channels();
        let span = Span {
            rows: (y1 - y0) as usize,
            len: (x1 - x0) as usize * c,
            to: (y0 as usize * w as usize + x0 as usize) * c,
            to_stride: w as usize * c,
            from: ((y0 - y) as usize * sw as usize + (x0 - x) as usize) * c,
            from_stride: sw as usize * c,
        };
        match (self.as_u8_mut(), source.as_u8()) {
            (Some(to), Some(from)) => span.copy(to, from),
            _ => {
                if let (Some(to), Some(from)) = (self.as_u16_mut(), source.as_u16()) {
                    span.copy(to, from);
                }
            }
        }
        Ok(())
    }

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
        self.rotate_onto(degrees, fill, (self.width(), self.height()))
    }

    /// Like [`Image::rotate`] on a canvas grown to the bounding box of the rotated image, so no corner is cut off.
    pub fn rotate_expand(&self, degrees: f32, fill: &[u16]) -> Result<Self> {
        if !degrees.is_finite() {
            return Err(invalid("angle must be finite"));
        }
        self.rotate_onto(degrees, fill, expanded_size(self.width(), self.height(), degrees))
    }

    fn rotate_onto(&self, degrees: f32, fill: &[u16], (out_w, out_h): (u32, u32)) -> Result<Self> {
        let c = self.channels();
        if fill.len() != c {
            return Err(invalid(format!("{} fill values for {c} channels", fill.len())));
        }
        if !degrees.is_finite() {
            return Err(invalid("angle must be finite"));
        }
        let (w, h) = (self.width() as usize, self.height() as usize);
        let (cx, cy) = ((w as f32 - 1.0) / 2.0, (h as f32 - 1.0) / 2.0);
        let (ocx, ocy) = ((out_w as f32 - 1.0) / 2.0, (out_h as f32 - 1.0) / 2.0);
        let (sin, cos) = sin_cos_degrees(degrees);
        let total = (out_w as usize)
            .checked_mul(out_h as usize)
            .and_then(|p| p.checked_mul(c))
            .ok_or_else(|| invalid("rotated size overflows"))?;
        let geometry = RotateGeometry {
            source: (w, h, c),
            out: (out_w as usize, out_h as usize),
            centres: ((cx, cy), (ocx, ocy)),
            sin_cos: (sin, cos),
        };
        let pixels = match self.pixels() {
            Pixels::U8(s) => {
                let fill: Vec<u8> = fill.iter().map(|&f| f.min(u16::from(u8::MAX)) as u8).collect();
                Pixels::U8(rotate_samples(s, &fill, &geometry, total, f32::from, |v| {
                    v.round() as u8
                }))
            }
            Pixels::U16(s) => Pixels::U16(rotate_samples(s, fill, &geometry, total, f32::from, |v| {
                v.round() as u16
            })),
        };
        Self::new(out_w, out_h, self.bits(), self.color(), pixels)
    }
}

pub(super) struct RotateGeometry {
    pub(super) source: (usize, usize, usize),
    pub(super) out: (usize, usize),
    pub(super) centres: ((f32, f32), (f32, f32)),
    pub(super) sin_cos: (f32, f32),
}

pub(super) fn expanded_size(width: u32, height: u32, degrees: f32) -> (u32, u32) {
    let (sin, cos) = sin_cos_degrees(degrees);
    let (w, h) = (f64::from(width), f64::from(height));
    let (sin, cos) = (f64::from(sin).abs(), f64::from(cos).abs());
    let fit = |extent: f64| ((extent - ROTATE_EXPAND_EPSILON).ceil().max(1.0)) as u32;
    (fit(w * cos + h * sin), fit(w * sin + h * cos))
}

pub(super) fn rotate_samples<T: Copy>(
    source: &[T],
    fill: &[T],
    geometry: &RotateGeometry,
    total: usize,
    to_f32: impl Fn(T) -> f32,
    from_f32: impl Fn(f32) -> T,
) -> Vec<T> {
    let (w, h, c) = geometry.source;
    let (out_w, out_h) = geometry.out;
    let ((cx, cy), (ocx, ocy)) = geometry.centres;
    let (sin, cos) = geometry.sin_cos;
    let mut out = Vec::with_capacity(total);
    for y in 0..out_h {
        for x in 0..out_w {
            let (dx, dy) = (x as f32 - ocx, y as f32 - ocy);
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
                let at = |px: usize, py: usize| to_f32(source[(py * w + px) * c + k]);
                let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                out.push(from_f32(top * (1.0 - fy) + bottom * fy));
            }
        }
    }
    out
}
