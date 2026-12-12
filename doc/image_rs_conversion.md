# Conversion between `Image` and `image::DynamicImage`

Imagia has no feature for the `image` crate, so no dependency has to follow its releases. The conversion is short; copy it into your project and adjust it to your `image` version. They are free functions because a downstream crate cannot implement `From` between two foreign types. A 9-15 bit image becomes 16-bit (values unchanged).

```rust
use image::{DynamicImage, ImageBuffer};
use imagia::{ColorType, Error, Image, Pixels};

pub fn from_dynamic(img: DynamicImage) -> Result<Image, Error> {
    let (w, h) = (img.width(), img.height());
    match img {
        DynamicImage::ImageLuma8(b) => Image::from_u8(w, h, ColorType::Gray, b.into_raw()),
        DynamicImage::ImageLumaA8(b) => Image::from_u8(w, h, ColorType::GrayAlpha, b.into_raw()),
        DynamicImage::ImageRgb8(b) => Image::from_u8(w, h, ColorType::Rgb, b.into_raw()),
        DynamicImage::ImageRgba8(b) => Image::from_u8(w, h, ColorType::Rgba, b.into_raw()),
        DynamicImage::ImageLuma16(b) => Image::from_u16(w, h, 16, ColorType::Gray, b.into_raw()),
        DynamicImage::ImageLumaA16(b) => Image::from_u16(w, h, 16, ColorType::GrayAlpha, b.into_raw()),
        DynamicImage::ImageRgb16(b) => Image::from_u16(w, h, 16, ColorType::Rgb, b.into_raw()),
        DynamicImage::ImageRgba16(b) => Image::from_u16(w, h, 16, ColorType::Rgba, b.into_raw()),
        other => Image::from_u16(w, h, 16, ColorType::Rgba, other.into_rgba16().into_raw()),
    }
}

pub fn to_dynamic(img: Image) -> DynamicImage {
    let (w, h, color) = (img.width(), img.height(), img.color());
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
    .unwrap_or_else(|| DynamicImage::new_luma8(w, h))
}
```
