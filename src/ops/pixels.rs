//! 8-bit pixel access for consumers that want plain bytes (hashing, thumbnails, GUI toolkits): conversions that scale
//! deeper samples to 0..=255 and never go through an intermediate `u16` buffer.

use alloc::borrow::Cow;

use crate::{
    ColorType, Error, Image, Pixels, Result,
    image::{cmyk_to_rgb, rgb_to_cmyk},
    prelude::*,
};

/// The weights that turn RGB into gray.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Luma {
    /// BT.601 (0.299, 0.587, 0.114), rounded to nearest.
    #[default]
    Bt601,
    /// Rec. 709 (0.2126, 0.7152, 0.0722), truncated, as the `image` crate does it.
    Bt709,
}

impl Luma {
    fn weigh(self, r: u8, g: u8, b: u8) -> u8 {
        let (r, g, b) = (u32::from(r), u32::from(g), u32::from(b));
        match self {
            Self::Bt601 => ((299 * r + 587 * g + 114 * b + 500) / 1000) as u8,
            Self::Bt709 => ((2126 * r + 7152 * g + 722 * b) / 10000) as u8,
        }
    }
}

impl Image {
    /// The samples as 8 bits, interleaved as stored; deeper and shallower samples (1-bit TIFF, 4-bit PNG) are scaled to
    /// the full 0..=255 range with rounding.
    fn samples8(&self) -> Cow<'_, [u8]> {
        match self.pixels() {
            Pixels::U8(v) if self.bits() == 8 => Cow::Borrowed(v),
            Pixels::U8(v) => {
                let max = u32::from(self.max_value());
                let table: [u8; 256] = core::array::from_fn(|s| (((s as u32).min(max) * 255 + max / 2) / max) as u8);
                Cow::Owned(v.iter().map(|&s| table[usize::from(s)]).collect())
            }
            Pixels::U16(v) => {
                let max = u32::from(self.max_value());
                Cow::Owned(
                    v.iter()
                        .map(|&s| ((u32::from(s) * 255 + max / 2) / max) as u8)
                        .collect(),
                )
            }
        }
    }

    /// 8-bit gray (BT.601 luma for colour images, alpha dropped), one byte per pixel.
    pub fn to_gray8(&self) -> Self {
        self.to_gray8_with(Luma::Bt601)
    }

    /// Like [`Image::to_gray8`] with the luma weights of `luma`.
    pub fn to_gray8_with(&self, luma: Luma) -> Self {
        let samples = self.samples8();
        let gray: Vec<u8> = match self.color() {
            ColorType::Gray => samples.into_owned(),
            ColorType::GrayAlpha => samples.as_chunks::<2>().0.iter().map(|p| p[0]).collect(),
            ColorType::Rgb | ColorType::Rgba => samples
                .chunks_exact(self.channels())
                .map(|p| luma.weigh(p[0], p[1], p[2]))
                .collect(),
            ColorType::Cmyk => self
                .to_rgb8()
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| luma.weigh(p[0], p[1], p[2]))
                .collect(),
        };
        Self::from_u8(self.width(), self.height(), ColorType::Gray, gray).unwrap_or_else(|_| self.clone())
    }

    /// RGBA with 8 bits per sample (gray replicated, opaque alpha added), consuming the image; an 8-bit RGBA image is
    /// returned without a copy.
    pub fn into_rgba8(self) -> Vec<u8> {
        if let (ColorType::Rgba, Pixels::U8(_), 8) = (self.color(), self.pixels(), self.bits()) {
            if let Pixels::U8(v) = self.into_pixels() {
                return v;
            }
            return Vec::new();
        }
        let mut out = vec![0u8; self.pixel_count() * 4];
        self.fill_rgba8(&mut out);
        out
    }

    /// Writes the pixels as RGBA8 into `out`, which must hold exactly `width * height * 4` bytes; one pass, so a GUI
    /// buffer can be filled directly.
    pub fn write_rgba8(&self, out: &mut [u8]) -> Result<()> {
        if out.len() != self.pixel_count() * 4 {
            return Err(Error::InvalidArgument(format!(
                "RGBA8 buffer of {} bytes for {} pixels",
                out.len(),
                self.pixel_count()
            )));
        }
        self.fill_rgba8(out);
        Ok(())
    }

    fn fill_rgba8(&self, out: &mut [u8]) {
        let samples = self.samples8();
        let pixels = out.as_chunks_mut::<4>().0.iter_mut();
        match self.color() {
            ColorType::Gray => {
                for (o, &g) in pixels.zip(samples.iter()) {
                    *o = [g, g, g, 255];
                }
            }
            ColorType::GrayAlpha => {
                for (o, p) in pixels.zip(samples.as_chunks::<2>().0) {
                    *o = [p[0], p[0], p[0], p[1]];
                }
            }
            ColorType::Rgb => {
                for (o, p) in pixels.zip(samples.as_chunks::<3>().0) {
                    *o = [p[0], p[1], p[2], 255];
                }
            }
            ColorType::Rgba => out.copy_from_slice(&samples),
            ColorType::Cmyk => {
                for (o, p) in pixels.zip(samples.as_chunks::<4>().0) {
                    let [r, g, b] = cmyk_to_rgb(p.map(u32::from), 255);
                    *o = [r as u8, g as u8, b as u8, 255];
                }
            }
        }
    }

    /// RGB with 8 bits per sample (gray replicated, alpha dropped).
    pub fn to_rgb8(&self) -> Vec<u8> {
        let samples = self.samples8();
        match self.color() {
            ColorType::Gray => samples.iter().flat_map(|&g| [g, g, g]).collect(),
            ColorType::GrayAlpha => samples
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[0], p[0]])
                .collect(),
            ColorType::Rgb => samples.into_owned(),
            ColorType::Rgba => samples
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect(),
            ColorType::Cmyk => samples
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| cmyk_to_rgb(p.map(u32::from), 255).map(|v| v as u8))
                .collect(),
        }
    }

    /// The pixel at (`x`, `y`) as RGBA8, `None` outside the image.
    pub fn pixel8(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width() || y >= self.height() {
            return None;
        }
        let channels = self.channels();
        let at = (y as usize * self.width() as usize + x as usize) * channels;
        let max = u32::from(self.max_value());
        let sample = |i: usize| -> u8 {
            let value = match self.pixels() {
                Pixels::U8(v) => u32::from(v[at + i]),
                Pixels::U16(v) => u32::from(v[at + i]),
            };
            ((value.min(max) * 255 + max / 2) / max) as u8
        };
        Some(match self.color() {
            ColorType::Gray => [sample(0), sample(0), sample(0), 255],
            ColorType::GrayAlpha => [sample(0), sample(0), sample(0), sample(1)],
            ColorType::Rgb => [sample(0), sample(1), sample(2), 255],
            ColorType::Rgba => [sample(0), sample(1), sample(2), sample(3)],
            ColorType::Cmyk => {
                let [r, g, b] = cmyk_to_rgb([sample(0), sample(1), sample(2), sample(3)].map(u32::from), 255);
                [r as u8, g as u8, b as u8, 255]
            }
        })
    }

    /// Width and height, like `image::GenericImageView::dimensions`.
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width(), self.height())
    }

    /// Sets the pixel at (`x`, `y`) from RGBA8 (the inverse of [`Image::pixel8`]: samples are scaled to the bit
    /// depth, colour types without colour get the BT.601 luma, those without alpha drop it); errors outside the image.
    pub fn put_pixel8(&mut self, x: u32, y: u32, rgba: [u8; 4]) -> Result<()> {
        if x >= self.width() || y >= self.height() {
            return Err(Error::InvalidArgument(format!(
                "pixel ({x}, {y}) outside {}x{}",
                self.width(),
                self.height()
            )));
        }
        let channels = self.channels();
        let at = (y as usize * self.width() as usize + x as usize) * channels;
        let max = u32::from(self.max_value());
        let scale = |v: u8| (u32::from(v) * max + 127) / 255;
        let luma = || u32::from(Luma::Bt601.weigh(rgba[0], rgba[1], rgba[2]));
        let [r, g, b, a] = rgba.map(scale);
        let gray = (luma() * max + 127) / 255;
        let values = match self.color() {
            ColorType::Gray => [gray, 0, 0, 0],
            ColorType::GrayAlpha => [gray, a, 0, 0],
            ColorType::Rgb => [r, g, b, 0],
            ColorType::Rgba => [r, g, b, a],
            ColorType::Cmyk => rgb_to_cmyk([r, g, b], max),
        };
        if let Some(v) = self.as_u8_mut() {
            v[at..at + channels]
                .iter_mut()
                .zip(values)
                .for_each(|(d, s)| *d = s as u8);
        } else if let Some(v) = self.as_u16_mut() {
            v[at..at + channels]
                .iter_mut()
                .zip(values)
                .for_each(|(d, s)| *d = s as u16);
        }
        Ok(())
    }

    /// Calls `f(x, y, samples)` once for every pixel in row order with its 8-bit samples as stored (1 to 4 values:
    /// gray, gray + alpha, RGB or RGBA).
    pub fn foreach_pixel8(&self, mut f: impl FnMut(u32, u32, &[u8])) {
        let samples = self.samples8();
        let width = self.width() as usize;
        if width == 0 {
            return;
        }
        for (y, row) in samples.chunks_exact(width * self.channels()).enumerate() {
            for (x, pixel) in row.chunks_exact(self.channels()).enumerate() {
                f(x as u32, y as u32, pixel);
            }
        }
    }

    /// Replaces every 8-bit sample `s` with `255 - other.saturating_sub(s)`; both images need the same size and layout.
    pub fn diff_inplace(&mut self, other: &Self) -> Result<()> {
        if (self.width(), self.height(), self.color()) != (other.width(), other.height(), other.color()) {
            return Err(Error::InvalidArgument(
                "images of different sizes or colour types".into(),
            ));
        }
        let (Some(a), Some(b)) = (self.as_u8_mut(), other.as_u8()) else {
            return Err(Error::InvalidArgument("diff needs 8-bit images".into()));
        };
        for (l, r) in a.iter_mut().zip(b) {
            *l = 255 - r.saturating_sub(*l);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba8_of_every_colour_type() {
        let gray = Image::from_u8(2, 1, ColorType::Gray, vec![10, 20]).unwrap();
        assert_eq!(gray.into_rgba8(), [10, 10, 10, 255, 20, 20, 20, 255]);
        let ga = Image::from_u8(1, 1, ColorType::GrayAlpha, vec![5, 6]).unwrap();
        assert_eq!(ga.into_rgba8(), [5, 5, 5, 6]);
        let rgb = Image::from_u16(1, 1, 12, ColorType::Rgb, vec![0, 2048, 4095]).unwrap();
        let mut out = [0u8; 4];
        rgb.write_rgba8(&mut out).unwrap();
        assert_eq!(out, [0, 128, 255, 255]);
        rgb.write_rgba8(&mut [0u8; 3]).unwrap_err();
    }

    #[test]
    fn samples_below_8_bits_are_scaled_to_the_full_range() {
        let bilevel = Image::new(2, 1, 1, ColorType::Gray, Pixels::U8(vec![0, 1])).unwrap();
        assert_eq!(bilevel.clone().into_rgba8(), [0, 0, 0, 255, 255, 255, 255, 255]);
        assert_eq!(bilevel.to_gray8().as_u8().unwrap(), [0, 255]);
        assert_eq!(bilevel.pixel8(1, 0), Some([255, 255, 255, 255]));
        let nibbles = Image::new(1, 1, 4, ColorType::Rgba, Pixels::U8(vec![0, 5, 10, 15])).unwrap();
        assert_eq!(nibbles.into_rgba8(), [0, 85, 170, 255]);
    }

    #[test]
    fn gray8_pixel8_and_foreach_agree() {
        let rgb = Image::from_u8(2, 1, ColorType::Rgb, vec![255, 0, 0, 0, 0, 255]).unwrap();
        let gray = rgb.to_gray8();
        assert_eq!(gray.as_u8().unwrap(), [76, 29]);
        assert_eq!(rgb.pixel8(1, 0), Some([0, 0, 255, 255]));
        assert_eq!(rgb.pixel8(2, 0), None);
        let mut seen = Vec::new();
        rgb.foreach_pixel8(|x, y, p| seen.push((x, y, p.to_vec())));
        assert_eq!(seen, [(0, 0, vec![255, 0, 0]), (1, 0, vec![0, 0, 255])]);
        assert_eq!(rgb.to_gray8_with(Luma::Bt709).as_u8().unwrap(), [54, 18]);
        assert_eq!(rgb.to_rgb8(), [255, 0, 0, 0, 0, 255]);
    }

    #[test]
    fn diff_inplace_matches_the_hasher_formula() {
        let mut a = Image::from_u8(1, 1, ColorType::Gray, vec![100]).unwrap();
        let b = Image::from_u8(1, 1, ColorType::Gray, vec![130]).unwrap();
        a.diff_inplace(&b).unwrap();
        assert_eq!(a.as_u8().unwrap(), [225]);
    }
}
