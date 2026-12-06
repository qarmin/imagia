use fast_image_resize::images::{Image as FirImage, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};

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
}

impl Filter {
    fn alg(self) -> ResizeAlg {
        match self {
            Self::Nearest => ResizeAlg::Nearest,
            Self::Box => ResizeAlg::Convolution(FilterType::Box),
            Self::Bilinear => ResizeAlg::Convolution(FilterType::Bilinear),
            Self::CatmullRom => ResizeAlg::Convolution(FilterType::CatmullRom),
            Self::Gaussian => ResizeAlg::Convolution(FilterType::Gaussian),
            Self::Lanczos3 => ResizeAlg::Convolution(FilterType::Lanczos3),
        }
    }
}

fn pixel_type(color: ColorType, wide: bool) -> PixelType {
    match (color, wide) {
        (ColorType::Gray, false) => PixelType::U8,
        (ColorType::GrayAlpha, false) => PixelType::U8x2,
        (ColorType::Rgb, false) => PixelType::U8x3,
        (ColorType::Rgba, false) => PixelType::U8x4,
        (ColorType::Gray, true) => PixelType::U16,
        (ColorType::GrayAlpha, true) => PixelType::U16x2,
        (ColorType::Rgb, true) => PixelType::U16x3,
        (ColorType::Rgba, true) => PixelType::U16x4,
    }
}

impl Image {
    /// Exact size; alpha is not premultiplied, so a transparent edge can bleed colour.
    pub fn resize(&self, width: u32, height: u32, filter: Filter) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidArgument("resize to an empty image".into()));
        }
        let wide = matches!(self.pixels(), Pixels::U16(_));
        let pt = pixel_type(self.color(), wide);
        let widened;
        let bytes: &[u8] = match self.pixels() {
            Pixels::U8(v) => v,
            Pixels::U16(v) => {
                widened = v.iter().flat_map(|s| s.to_ne_bytes()).collect::<Vec<u8>>();
                &widened
            }
        };
        let src =
            ImageRef::new(self.width(), self.height(), bytes, pt).map_err(|e| Error::InvalidArgument(e.to_string()))?;
        let mut dst = FirImage::new(width, height, pt);
        let options = ResizeOptions::new().resize_alg(filter.alg());
        Resizer::new()
            .resize(&src, &mut dst, &options)
            .map_err(|e| Error::InvalidArgument(e.to_string()))?;
        let out = dst.into_vec();
        let pixels = if wide {
            let max = self.max_value();
            Pixels::U16(
                out.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&p| u16::from_ne_bytes(p).min(max))
                    .collect(),
            )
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
        ] {
            let small = image.resize(5, 3, filter).unwrap();
            assert!(small.as_u8().unwrap().iter().all(|&v| v == 77), "{filter:?}");
        }
    }
}
