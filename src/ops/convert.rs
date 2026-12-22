use crate::{
    ColorType, Image, Pixels,
    image::{cmyk_to_rgb, rgb_to_cmyk},
    prelude::*,
};

/// Linear VOI window as DICOM defines it (PS3.3 C.11.2.1.2.1): `center` and `width` in stored sample values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub center: f64,
    pub width: f64,
}

/// Maps samples through `window` to 8 bits: below the window black, above it white.
pub fn window(image: &Image, window: Window) -> Image {
    let width = window.width.max(1.0);
    let low = window.center - 0.5 - (width - 1.0) / 2.0;
    let lut: Vec<u8> = (0..=u32::from(image.max_value()))
        .map(|v| {
            let x = f64::from(v);
            if x <= low {
                0
            } else if x > low + width - 1.0 {
                255
            } else {
                (((x - (window.center - 0.5)) / (width - 1.0) + 0.5) * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8
            }
        })
        .collect();
    let samples: Vec<u8> = image.samples_u16().into_iter().map(|s| lut[usize::from(s)]).collect();
    Image::new(image.width(), image.height(), 8, image.color(), Pixels::U8(samples)).unwrap_or_else(|_| image.clone())
}

/// Window spanning the 0.5th to 99.5th percentile of the colour samples (alpha ignored), for images without
/// a stored window such as raw sensor frames.
pub fn auto_window(image: &Image) -> Window {
    let c = image.channels();
    let colour = if image.color().has_alpha() { c - 1 } else { c };
    let mut histogram = vec![0_u64; usize::from(image.max_value()) + 1];
    let samples = image.samples_u16();
    for px in samples.chunks_exact(c) {
        for &s in &px[..colour] {
            histogram[usize::from(s)] += 1;
        }
    }
    let total: u64 = histogram.iter().sum();
    let at = |fraction: f64| {
        let target = (total as f64 * fraction) as u64;
        let mut seen = 0;
        histogram.iter().position(|&n| {
            seen += n;
            seen > target
        })
    };
    let low = at(0.005).unwrap_or(0) as f64;
    let high = at(0.995).unwrap_or(usize::from(image.max_value())) as f64;
    Window {
        center: (low + high + 1.0) / 2.0,
        width: (high - low + 1.0).max(2.0),
    }
}

/// Linear scaling of the full `bits` range to 8 bits; 8-bit images unchanged.
pub fn to_8bit(image: &Image) -> Image {
    if image.bits() == 8 {
        return image.clone();
    }
    let max = u32::from(image.max_value());
    let samples = image
        .samples_u16()
        .into_iter()
        .map(|s| ((u32::from(s) * 255 + max / 2) / max) as u8)
        .collect();
    Image::new(image.width(), image.height(), 8, image.color(), Pixels::U8(samples)).unwrap_or_else(|_| image.clone())
}

impl Image {
    /// Converts to `color`: gray from RGB is BT.601 luma, gray to RGB replicates, alpha is dropped or
    /// added as opaque.
    pub fn to_color(&self, color: ColorType) -> Self {
        if color == self.color() {
            return self.clone();
        }
        if self.bits() == 8
            && let Some(samples) = self.fast_color8(color)
        {
            return Self::from_u8(self.width(), self.height(), color, samples).unwrap_or_else(|_| self.clone());
        }
        let (from, max) = (self.color(), u32::from(self.max_value()));
        let pixels = match self.pixels() {
            Pixels::U8(v) => Pixels::U8(convert_color(v, from, color, max as u8, |s| s as u8)),
            Pixels::U16(v) => Pixels::U16(convert_color(v, from, color, max as u16, |s| s as u16)),
        };
        Self::new(self.width(), self.height(), self.bits(), color, pixels).unwrap_or_else(|_| self.clone())
    }
}

impl Image {
    /// The 8-bit conversions of `ops::pixels` with the same results as [`convert_color`]; `None` for gray with alpha.
    fn fast_color8(&self, color: ColorType) -> Option<Vec<u8>> {
        match color {
            ColorType::Gray => match self.to_gray8().into_pixels() {
                Pixels::U8(samples) => Some(samples),
                Pixels::U16(_) => None,
            },
            ColorType::Rgb => Some(self.to_rgb8()),
            ColorType::Rgba => {
                let mut out = vec![0; self.pixel_count() * 4];
                self.write_rgba8(&mut out).ok()?;
                Some(out)
            }
            ColorType::GrayAlpha | ColorType::Cmyk => None,
        }
    }
}

/// [`Image::to_color`] on samples as stored, so 8-bit images never widen to `u16`.
fn convert_color<T: Copy + Into<u32>>(
    samples: &[T],
    from: ColorType,
    to: ColorType,
    opaque: T,
    narrow: impl Fn(u32) -> T,
) -> Vec<T> {
    let max: u32 = opaque.into();
    let mut out = Vec::with_capacity(samples.len() / from.channels() * to.channels());
    for px in samples.chunks_exact(from.channels()) {
        let (gray, rgb, alpha) = match from {
            ColorType::Gray => (px[0], [px[0]; 3], opaque),
            ColorType::GrayAlpha => (px[0], [px[0]; 3], px[1]),
            ColorType::Cmyk => {
                let rgb = cmyk_to_rgb([px[0], px[1], px[2], px[3]].map(Into::into), max);
                let [r, g, b] = rgb;
                (
                    narrow((299 * r + 587 * g + 114 * b + 500) / 1000),
                    rgb.map(&narrow),
                    opaque,
                )
            }
            ColorType::Rgb | ColorType::Rgba => {
                let (r, g, b) = (px[0].into(), px[1].into(), px[2].into());
                (
                    narrow((299 * r + 587 * g + 114 * b + 500) / 1000),
                    [px[0], px[1], px[2]],
                    if from == ColorType::Rgba { px[3] } else { opaque },
                )
            }
        };
        match to {
            ColorType::Gray => out.push(gray),
            ColorType::GrayAlpha => out.extend([gray, alpha]),
            ColorType::Rgb => out.extend(rgb),
            ColorType::Rgba => out.extend([rgb[0], rgb[1], rgb[2], alpha]),
            ColorType::Cmyk => {
                let ink = rgb_to_cmyk(rgb.map(Into::into), max);
                out.extend(ink.map(&narrow));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_bit_shortcuts_match_the_general_conversion() {
        let colors = [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba];
        for from in colors {
            let samples: Vec<u8> = (0..7 * 3 * from.channels()).map(|i| (i * 37 % 256) as u8).collect();
            let image = Image::from_u8(7, 3, from, samples.clone()).unwrap();
            for to in colors {
                let general = convert_color(&samples, from, to, u8::MAX, |s| s as u8);
                assert_eq!(image.to_color(to).as_u8().unwrap(), general, "{from:?} to {to:?}");
            }
        }
    }

    #[test]
    fn window_maps_ends_and_middle() {
        let img = Image::from_u16(4, 1, 12, ColorType::Gray, vec![0, 1000, 2048, 4095]).unwrap();
        let out = window(
            &img,
            Window {
                center: 2048.0,
                width: 2048.0,
            },
        );
        let v = out.as_u8().unwrap();
        assert_eq!((v[0], v[3]), (0, 255));
        assert!((v[2] as i32 - 128).abs() <= 1);
    }

    #[test]
    fn colour_conversions_round_trip_gray() {
        let img = Image::from_u8(2, 1, ColorType::Gray, vec![10, 200]).unwrap();
        assert_eq!(img.to_color(ColorType::Rgb).to_color(ColorType::Gray), img);
        assert_eq!(
            img.to_color(ColorType::Rgba).as_u8().unwrap(),
            &[10, 10, 10, 255, 200, 200, 200, 255]
        );
    }
}
