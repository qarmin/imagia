use super::rebuild;
use crate::{ColorType, Image, Pixels};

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
        let (src, max) = (self.color(), u32::from(self.max_value()));
        let mut out = Vec::with_capacity(self.pixel_count() * color.channels());
        for px in self.samples_u16().chunks_exact(src.channels()) {
            let (gray, rgb, alpha) = match src {
                ColorType::Gray => (u32::from(px[0]), [px[0]; 3], max as u16),
                ColorType::GrayAlpha => (u32::from(px[0]), [px[0]; 3], px[1]),
                ColorType::Rgb | ColorType::Rgba => {
                    let y = (299 * u32::from(px[0]) + 587 * u32::from(px[1]) + 114 * u32::from(px[2]) + 500) / 1000;
                    (
                        y,
                        [px[0], px[1], px[2]],
                        if src == ColorType::Rgba { px[3] } else { max as u16 },
                    )
                }
            };
            match color {
                ColorType::Gray => out.push(gray as u16),
                ColorType::GrayAlpha => out.extend([gray as u16, alpha]),
                ColorType::Rgb => out.extend(rgb),
                ColorType::Rgba => out.extend([rgb[0], rgb[1], rgb[2], alpha]),
            }
        }
        let shape = Self::new(
            self.width(),
            self.height(),
            self.bits(),
            color,
            match self.pixels() {
                Pixels::U8(_) => Pixels::U8(vec![0; out.len()]),
                Pixels::U16(_) => Pixels::U16(vec![0; out.len()]),
            },
        );
        shape.map_or_else(
            |_| self.clone(),
            |like| rebuild(&like, self.width(), self.height(), out),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
