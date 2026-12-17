use fast_image_resize::{
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
    images::{Image as FirImage, ImageRef},
};

use super::filters;
use crate::{ColorType, Error, Image, Pixels, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    Nearest,
    Box,
    Bilinear,
    CatmullRom,
    Gaussian,
    #[default]
    Lanczos3,
    Hamming,
    Mitchell,
    Lanczos2,
    Hermite,
    Quadratic,
    CubicBSpline,
    Robidoux,
    /// Truncated sinc, support 3.
    Sinc,
    /// Sinc windowed with Hann, Blackman, Bartlett, Welch, Cosine or Bohman, support 3 (`ImageMagick` names).
    Hann,
    Blackman,
    Bartlett,
    Welch,
    Cosine,
    Bohman,
}

impl Filter {
    pub(super) fn alg(self) -> ResizeAlg {
        match self {
            Self::Nearest => ResizeAlg::Nearest,
            Self::Box => ResizeAlg::Convolution(FilterType::Box),
            Self::Bilinear => ResizeAlg::Convolution(FilterType::Bilinear),
            Self::CatmullRom => ResizeAlg::Convolution(FilterType::CatmullRom),
            Self::Gaussian => ResizeAlg::Convolution(FilterType::Gaussian),
            Self::Lanczos3 => ResizeAlg::Convolution(FilterType::Lanczos3),
            Self::Hamming => ResizeAlg::Convolution(FilterType::Hamming),
            Self::Mitchell => ResizeAlg::Convolution(FilterType::Mitchell),
            Self::Lanczos2 => ResizeAlg::Convolution(filters::LANCZOS2.filter_type()),
            Self::Hermite => ResizeAlg::Convolution(filters::HERMITE.filter_type()),
            Self::Quadratic => ResizeAlg::Convolution(filters::QUADRATIC.filter_type()),
            Self::CubicBSpline => ResizeAlg::Convolution(filters::CUBIC_BSPLINE.filter_type()),
            Self::Robidoux => ResizeAlg::Convolution(filters::ROBIDOUX.filter_type()),
            Self::Sinc => ResizeAlg::Convolution(filters::SINC.filter_type()),
            Self::Hann => ResizeAlg::Convolution(filters::HANN.filter_type()),
            Self::Blackman => ResizeAlg::Convolution(filters::BLACKMAN.filter_type()),
            Self::Bartlett => ResizeAlg::Convolution(filters::BARTLETT.filter_type()),
            Self::Welch => ResizeAlg::Convolution(filters::WELCH.filter_type()),
            Self::Cosine => ResizeAlg::Convolution(filters::COSINE.filter_type()),
            Self::Bohman => ResizeAlg::Convolution(filters::BOHMAN.filter_type()),
        }
    }
}

const FULL_RANGE: u32 = u16::MAX as u32;

fn pixel_type(color: ColorType, wide: bool) -> PixelType {
    match (color, wide) {
        (ColorType::Gray, false) => PixelType::U8,
        (ColorType::GrayAlpha, false) => PixelType::U8x2,
        (ColorType::Rgb, false) => PixelType::U8x3,
        (ColorType::Rgba | ColorType::Cmyk, false) => PixelType::U8x4,
        (ColorType::Gray, true) => PixelType::U16,
        (ColorType::GrayAlpha, true) => PixelType::U16x2,
        (ColorType::Rgb, true) => PixelType::U16x3,
        (ColorType::Rgba | ColorType::Cmyk, true) => PixelType::U16x4,
    }
}

impl Image {
    /// Exact size. Images with alpha are resampled premultiplied, so transparent pixels do not bleed their colour.
    pub fn resize(&self, width: u32, height: u32, filter: Filter) -> Result<Self> {
        self.resize_region(None, width, height, filter)
    }

    /// Resizes the fractional source box `(left, top, width, height)` in pixels to `width` x `height` in one pass
    /// (cover and smart crops without rounding the box to whole pixels).
    pub fn resize_crop(&self, source: (f64, f64, f64, f64), width: u32, height: u32, filter: Filter) -> Result<Self> {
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
            return Err(Error::InvalidArgument("resize to an empty image".into()));
        }
        let wide = matches!(self.pixels(), Pixels::U16(_));
        let pt = pixel_type(self.color(), wide);
        let widened;
        let max = u32::from(self.max_value());
        // the library premultiplies with 16-bit arithmetic, so alpha of a shallower picture has to span 0..=65535
        let stretch = wide && self.color().has_alpha() && max != u32::from(u16::MAX);
        let bytes: &[u8] = match self.pixels() {
            Pixels::U8(v) => v,
            Pixels::U16(v) => {
                widened = if stretch {
                    v.iter()
                        .flat_map(|&s| (((u32::from(s) * FULL_RANGE + max / 2) / max) as u16).to_ne_bytes())
                        .collect::<Vec<u8>>()
                } else {
                    v.iter().flat_map(|s| s.to_ne_bytes()).collect::<Vec<u8>>()
                };
                &widened
            }
        };
        let src =
            ImageRef::new(self.width(), self.height(), bytes, pt).map_err(|e| Error::InvalidArgument(e.to_string()))?;
        let mut dst = FirImage::new(width, height, pt);
        let mut options = ResizeOptions::new().resize_alg(filter.alg());
        if let Some((left, top, w, h)) = source {
            let inside = left >= 0.0
                && top >= 0.0
                && w > 0.0
                && h > 0.0
                && left + w <= f64::from(self.width())
                && top + h <= f64::from(self.height());
            if !inside {
                return Err(Error::InvalidArgument("source box outside the image".into()));
            }
            options = options.crop(left, top, w, h);
        }
        Resizer::new()
            .resize(&src, &mut dst, &options)
            .map_err(|e| Error::InvalidArgument(e.to_string()))?;
        let out = dst.into_vec();
        let pixels = if wide {
            let limit = self.max_value();
            let samples = out.as_chunks::<2>().0.iter().map(|&p| u16::from_ne_bytes(p));
            Pixels::U16(if stretch {
                samples
                    .map(|s| ((u32::from(s) * max + FULL_RANGE / 2) / FULL_RANGE) as u16)
                    .collect()
            } else {
                samples.map(|s| s.min(limit)).collect()
            })
        } else {
            Pixels::U8(out)
        };
        Self::new(width, height, self.bits(), self.color(), pixels)
    }

    /// Largest size that fits in `max_width` x `max_height`, aspect kept; never enlarges.
    pub fn resize_to_fit(&self, max_width: u32, max_height: u32, filter: Filter) -> Result<Self> {
        let scale =
            (f64::from(max_width) / f64::from(self.width())).min(f64::from(max_height) / f64::from(self.height()));
        if scale >= 1.0 {
            return Ok(self.clone());
        }
        let w = ((f64::from(self.width()) * scale).round() as u32).max(1);
        let h = ((f64::from(self.height()) * scale).round() as u32).max(1);
        self.resize(w, h, filter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_filter_keeps_a_flat_picture_flat() {
        let image = Image::from_u8(16, 16, ColorType::Gray, vec![77; 256]).unwrap();
        for filter in [
            Filter::Nearest,
            Filter::Box,
            Filter::Bilinear,
            Filter::CatmullRom,
            Filter::Gaussian,
            Filter::Lanczos3,
            Filter::Hamming,
            Filter::Mitchell,
            Filter::Lanczos2,
            Filter::Hermite,
            Filter::Quadratic,
            Filter::CubicBSpline,
            Filter::Robidoux,
            Filter::Sinc,
            Filter::Hann,
            Filter::Blackman,
            Filter::Bartlett,
            Filter::Welch,
            Filter::Cosine,
            Filter::Bohman,
        ] {
            let small = image.resize(5, 3, filter).unwrap();
            assert!(small.as_u8().unwrap().iter().all(|&v| v == 77), "{filter:?}");
        }
    }
}
