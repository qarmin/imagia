//! Conversions to and from image-rs. A 9-15 bit image becomes 16-bit there (values unchanged).

use image::{DynamicImage, ImageBuffer};

use crate::{ColorType, Error, Image, Pixels, Result};

impl TryFrom<DynamicImage> for Image {
    type Error = Error;

    fn try_from(img: DynamicImage) -> Result<Self> {
        let (w, h) = (img.width(), img.height());
        match img {
            DynamicImage::ImageLuma8(b) => Self::from_u8(w, h, ColorType::Gray, b.into_raw()),
            DynamicImage::ImageLumaA8(b) => Self::from_u8(w, h, ColorType::GrayAlpha, b.into_raw()),
            DynamicImage::ImageRgb8(b) => Self::from_u8(w, h, ColorType::Rgb, b.into_raw()),
            DynamicImage::ImageRgba8(b) => Self::from_u8(w, h, ColorType::Rgba, b.into_raw()),
            DynamicImage::ImageLuma16(b) => Self::from_u16(w, h, 16, ColorType::Gray, b.into_raw()),
            DynamicImage::ImageLumaA16(b) => Self::from_u16(w, h, 16, ColorType::GrayAlpha, b.into_raw()),
            DynamicImage::ImageRgb16(b) => Self::from_u16(w, h, 16, ColorType::Rgb, b.into_raw()),
            DynamicImage::ImageRgba16(b) => Self::from_u16(w, h, 16, ColorType::Rgba, b.into_raw()),
            other => Self::from_u16(w, h, 16, ColorType::Rgba, other.into_rgba16().into_raw()),
        }
    }
}

impl From<Image> for DynamicImage {
    fn from(img: Image) -> Self {
        let (w, h, color) = (img.width(), img.height(), img.color());
        let fallback = || Self::new_luma8(w, h);
        match img.into_pixels() {
            Pixels::U8(v) => match color {
                ColorType::Gray => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageLuma8),
                ColorType::GrayAlpha => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageLumaA8),
                ColorType::Rgb => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageRgb8),
                ColorType::Rgba => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageRgba8),
            },
            Pixels::U16(v) => match color {
                ColorType::Gray => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageLuma16),
                ColorType::GrayAlpha => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageLumaA16),
                ColorType::Rgb => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageRgb16),
                ColorType::Rgba => ImageBuffer::from_raw(w, h, v).map(DynamicImage::ImageRgba16),
            },
        }
        .unwrap_or_else(fallback)
    }
}
