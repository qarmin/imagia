use core::ops::Range;
use std::sync::{Mutex, PoisonError};

use fast_image_resize::{
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
    images::{Image as FirImage, ImageRef},
};
use zerocopy::{FromBytes, Immutable, IntoBytes};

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

/// Scales every sample from 0..=`from` to 0..=`to`.
fn rescale<T: Copy + Into<u32> + TryFrom<u32>>(samples: &[T], from: u32, to: u32) -> Vec<T> {
    samples
        .iter()
        .map(|&s| T::try_from((s.into() * to + from / 2) / from).unwrap_or(s))
        .collect()
}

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

type SourceBox = (f64, f64, f64, f64);

/// Resamples output rows `rows` of a `width` x `height` result; the source box of the band is the matching slice of `region`.
struct Band<'a> {
    src: &'a ImageRef<'a>,
    pt: PixelType,
    alg: ResizeAlg,
    region: SourceBox,
    width: u32,
    height: u32,
    mul_div_alpha: bool,
}

impl Band<'_> {
    fn resample(&self, rows: Range<u32>, out: &mut [u8]) -> Result<()> {
        let (left, top, w, h) = self.region;
        let step = h / f64::from(self.height);
        let mut dst = FirImage::from_slice_u8(self.width, rows.end - rows.start, out, self.pt)
            .map_err(|e| Error::InvalidArgument(e.to_string()))?;
        let band_top = top + step * f64::from(rows.start);
        // step * height can round past h, and the resizer rejects a crop box that ends a hair below the image
        let band_bottom = if rows.end == self.height {
            top + h
        } else {
            (top + step * f64::from(rows.end)).min(top + h)
        };
        let options = ResizeOptions::new()
            .resize_alg(self.alg)
            .use_alpha(self.mul_div_alpha)
            .crop(left, band_top, w, band_bottom - band_top);
        Resizer::new()
            .resize(self.src, &mut dst, &options)
            .map_err(|e| Error::InvalidArgument(e.to_string()))
    }
}

impl Band<'_> {
    fn fill<T: IntoBytes + FromBytes + Immutable + Send>(
        &self,
        out: &mut [T],
        row_samples: usize,
        threads: usize,
    ) -> Result<()> {
        let rows_per_band = crate::threading::rows_per_band(self.height as usize, threads);
        let failure = Mutex::new(None);
        crate::threading::for_each_chunk_mut(out, rows_per_band * row_samples, threads, |n, chunk| {
            let first = (n * rows_per_band) as u32;
            let rows = first..first + (chunk.len() / row_samples) as u32;
            if let Err(e) = self.resample(rows, chunk.as_mut_bytes()) {
                *failure.lock().unwrap_or_else(PoisonError::into_inner) = Some(e);
            }
        });
        failure
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .map_or(Ok(()), Err)
    }
}

impl Image {
    /// Exact size. Images with alpha are resampled premultiplied, so transparent pixels do not bleed their colour.
    pub fn resize(&self, width: u32, height: u32, filter: Filter) -> Result<Self> {
        self.resize_region(None, width, height, filter, 1)
    }

    /// [`Image::resize`] of a picture whose colour is already multiplied by its alpha: every channel is resampled as it is.
    pub fn resize_premultiplied(&self, width: u32, height: u32, filter: Filter) -> Result<Self> {
        self.resize_band(None, width, height, filter, 1, false)
    }

    /// [`Image::resize`] with the output rows spread over up to `threads` threads (0 = all cores); each band is rounded on its own, so samples may differ from one pass by a level or two.
    pub fn resize_threads(&self, width: u32, height: u32, filter: Filter, threads: usize) -> Result<Self> {
        self.resize_region(None, width, height, filter, threads)
    }

    /// Resizes the fractional source box `(left, top, width, height)` in pixels to `width` x `height` in one pass
    /// (cover and smart crops without rounding the box to whole pixels).
    pub fn resize_crop(&self, source: SourceBox, width: u32, height: u32, filter: Filter) -> Result<Self> {
        self.resize_region(Some(source), width, height, filter, 1)
    }

    /// [`Image::resize_crop`] with the output rows spread over up to `threads` threads (0 = all cores); rounding as in [`Image::resize_threads`].
    pub fn resize_crop_threads(
        &self,
        source: SourceBox,
        width: u32,
        height: u32,
        filter: Filter,
        threads: usize,
    ) -> Result<Self> {
        self.resize_region(Some(source), width, height, filter, threads)
    }

    fn resize_region(
        &self,
        source: Option<SourceBox>,
        width: u32,
        height: u32,
        filter: Filter,
        threads: usize,
    ) -> Result<Self> {
        self.resize_band(source, width, height, filter, threads, self.color().has_alpha())
    }

    fn resize_band(
        &self,
        source: Option<SourceBox>,
        width: u32,
        height: u32,
        filter: Filter,
        threads: usize,
        mul_div_alpha: bool,
    ) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidArgument("resize to an empty image".into()));
        }
        let region = source.unwrap_or((0.0, 0.0, f64::from(self.width()), f64::from(self.height())));
        let (left, top, w, h) = region;
        let inside = left >= 0.0
            && top >= 0.0
            && w > 0.0
            && h > 0.0
            && left + w <= f64::from(self.width())
            && top + h <= f64::from(self.height());
        if !inside {
            return Err(Error::InvalidArgument("source box outside the image".into()));
        }
        let wide = matches!(self.pixels(), Pixels::U16(_));
        let pt = pixel_type(self.color(), wide);
        let max = u32::from(self.max_value());
        // the library premultiplies with the full range of the sample type, so alpha of a shallower picture has to span it
        let full = u32::from(if wide { u16::MAX } else { u16::from(u8::MAX) });
        let stretch = mul_div_alpha && max != full;
        let (stretched8, stretched16);
        let bytes: &[u8] = match self.pixels() {
            Pixels::U8(v) if stretch => {
                stretched8 = rescale(v, max, full);
                &stretched8
            }
            Pixels::U8(v) => v,
            Pixels::U16(v) if stretch => {
                stretched16 = rescale(v, max, full);
                stretched16.as_bytes()
            }
            Pixels::U16(v) => v.as_bytes(),
        };
        let src =
            ImageRef::new(self.width(), self.height(), bytes, pt).map_err(|e| Error::InvalidArgument(e.to_string()))?;
        let band = Band {
            src: &src,
            pt,
            alg: filter.alg(),
            region,
            width,
            height,
            mul_div_alpha,
        };
        let samples = super::sample_count(width, height, self.color().channels())?;
        let row_samples = samples / height as usize;
        let limit = self.max_value();
        let pixels = if wide {
            let mut out = vec![0u16; samples];
            band.fill(&mut out, row_samples, threads)?;
            if stretch {
                out = rescale(&out, full, max);
            } else if max != full {
                for s in &mut out {
                    *s = (*s).min(limit);
                }
            }
            Pixels::U16(out)
        } else {
            let mut out = vec![0u8; samples];
            band.fill(&mut out, row_samples, threads)?;
            if stretch {
                out = rescale(&out, full, max);
            } else if max != full {
                for s in &mut out {
                    *s = (*s).min(limit as u8);
                }
            }
            Pixels::U8(out)
        };
        Self::new(width, height, self.bits(), self.color(), pixels)
    }

    /// Largest size that fits in `max_width` x `max_height`, aspect kept; never enlarges.
    pub fn resize_to_fit(&self, max_width: u32, max_height: u32, filter: Filter) -> Result<Self> {
        self.resize_to_fit_threads(max_width, max_height, filter, 1)
    }

    /// [`Image::resize_to_fit`] on up to `threads` threads (0 = all cores), see [`Image::resize_threads`].
    pub fn resize_to_fit_threads(
        &self,
        max_width: u32,
        max_height: u32,
        filter: Filter,
        threads: usize,
    ) -> Result<Self> {
        let scale =
            (f64::from(max_width) / f64::from(self.width())).min(f64::from(max_height) / f64::from(self.height()));
        if scale >= 1.0 {
            return Ok(self.clone());
        }
        let w = ((f64::from(self.width()) * scale).round() as u32).max(1);
        let h = ((f64::from(self.height()) * scale).round() as u32).max(1);
        self.resize_threads(w, h, filter, threads)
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

    fn worst_difference(a: &Image, b: &Image) -> u32 {
        match (a.pixels(), b.pixels()) {
            (Pixels::U8(x), Pixels::U8(y)) => x.iter().zip(y).map(|(p, q)| u32::from(p.abs_diff(*q))).max().unwrap(),
            (Pixels::U16(x), Pixels::U16(y)) => x.iter().zip(y).map(|(p, q)| u32::from(p.abs_diff(*q))).max().unwrap(),
            _ => unreachable!(),
        }
    }

    #[test]
    fn heights_whose_step_rounds_past_the_source_resize() {
        // 250 / 229 * 229 is a hair above 250 in f64, which the resizer took for a crop box below the image
        for (w, h, out_w, out_h) in [(280, 250, 256, 229), (360, 250, 256, 178)] {
            let image = Image::from_u8(w, h, ColorType::Rgb, vec![100; (w * h * 3) as usize]).unwrap();
            for threads in [1, 3] {
                let resized = image.resize_threads(out_w, out_h, Filter::Lanczos3, threads).unwrap();
                assert_eq!((resized.width(), resized.height()), (out_w, out_h));
            }
        }
    }

    #[test]
    fn bands_differ_from_one_pass_by_rounding_only() {
        let rgb = Image::from_u8(
            61,
            47,
            ColorType::Rgb,
            (0..61 * 47 * 3).map(|i| (i * 7 % 251) as u8).collect(),
        )
        .unwrap();
        let gray16 = Image::from_u16(
            33,
            29,
            16,
            ColorType::Gray,
            (0..33 * 29).map(|i| (i * 97 % 65536) as u16).collect(),
        )
        .unwrap();
        for filter in [Filter::Nearest, Filter::Bilinear, Filter::Lanczos3, Filter::Box] {
            let tolerance = if filter == Filter::Nearest { 0 } else { 2 };
            for (w, h) in [(23, 31), (90, 70), (61, 13)] {
                let one = rgb.resize(w, h, filter).unwrap();
                let banded = rgb.resize_threads(w, h, filter, 4).unwrap();
                assert!(worst_difference(&one, &banded) <= tolerance, "{filter:?} {w}x{h}");
            }
            let source = (3.5, 2.25, 40.5, 30.0);
            let one = rgb.resize_crop(source, 25, 19, filter).unwrap();
            assert!(worst_difference(&one, &rgb.resize_crop_threads(source, 25, 19, filter, 3).unwrap()) <= tolerance);
            let one = gray16.resize(11, 17, filter).unwrap();
            assert!(worst_difference(&one, &gray16.resize_threads(11, 17, filter, 4).unwrap()) <= 64 * tolerance);
        }
    }
}
