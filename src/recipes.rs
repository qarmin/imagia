use crate::{
    ColorType, Decode, Encode, Error, Format, Image, Result, Scale, decode_scaled, info,
    ops::{auto_window, window},
};

/// JPEG thumbnail whose sides are both at least `min_side` (unless the image is smaller), from any format
/// imagia decodes. JPEG input shrinks in the DCT domain (the smallest M/8 that keeps the sides), everything else is averaged
/// down by the same factors after decoding. Images above 8 bits are windowed to the 0.5-99.5 percentile
/// range, alpha is dropped.
pub fn thumbnail(bytes: &[u8], min_side: u32, quality: u8) -> Result<Vec<u8>> {
    let header = info(bytes)?;
    let scale = if header.format == Format::Jpeg {
        Scale::largest_keeping(header.width, header.height, min_side)
    } else {
        Scale::fitting_integer(header.width, header.height, min_side, min_side)
    };
    let image = decode_scaled(bytes, scale)?;
    displayable(image).encode(Encode::Jpeg {
        quality,
        subsampling: crate::Subsampling::S420,
    })
}

/// 8-bit gray or RGB, as a lossy JPEG needs.
fn displayable(image: Image) -> Image {
    let image = if image.bits() > 8 {
        window(&image, auto_window(&image))
    } else {
        image
    };
    match image.color() {
        ColorType::GrayAlpha => image.to_color(ColorType::Gray),
        ColorType::Rgba => image.to_color(ColorType::Rgb),
        _ => image,
    }
}

/// Decodes `bytes` (any supported format) and encodes it as `to`. A lossy target gets an 8-bit image
/// (windowed like `thumbnail`), a lossless one the samples as they are.
pub fn transcode(bytes: &[u8], to: Encode) -> Result<Vec<u8>> {
    let image = crate::decode(bytes)?;
    let image = if matches!(to.format(), Format::Jpeg) {
        displayable(image)
    } else {
        image
    };
    image.encode(to)
}

/// A decoded thumbnail and the size of the picture it was made from.
#[derive(Debug, Clone)]
pub struct Thumbnail {
    pub image: Image,
    /// Width of the original picture after the EXIF orientation was applied.
    pub original_width: u32,
    /// Height of the original picture after the EXIF orientation was applied.
    pub original_height: u32,
}

/// An upright picture that fits in `max_width` x `max_height` (aspect kept, never enlarged), decoded as cheaply as the
/// format allows: JPEG shrinks in the DCT domain, other formats are averaged down before the final resize (Lanczos3
/// with the `resize` feature, bilinear without it). The orientation of the file is applied and the original size is
/// reported. Samples keep their bit depth, see [`Image::to_gray8`] and [`Image::into_rgba8`] for 8-bit output.
pub fn thumbnail_image(bytes: &[u8], max_width: u32, max_height: u32) -> Result<Thumbnail> {
    thumbnail_of(bytes, None, max_width, max_height)
}

/// [`thumbnail_image`] for a file; camera RAW files are recognised by their extension and give their embedded picture.
pub fn thumbnail_file(path: impl AsRef<std::path::Path>, max_width: u32, max_height: u32) -> Result<Thumbnail> {
    let path = path.as_ref();
    let bytes = crate::read_file(path, crate::Limits::default().max_bytes)?;
    let format = Format::detect(&bytes).or_else(|| Format::from_extension(path.extension()?.to_str()?));
    thumbnail_of(&bytes, format, max_width, max_height).map_err(|e| Error::File {
        path: path.display().to_string(),
        message: e.to_string(),
        kind: e.kind(),
    })
}

fn thumbnail_of(bytes: &[u8], format: Option<Format>, max_width: u32, max_height: u32) -> Result<Thumbnail> {
    if max_width == 0 || max_height == 0 {
        return Err(Error::InvalidArgument("thumbnail of zero size".into()));
    }
    let format = format.or_else(|| Format::detect(bytes));
    let is_raw = format == Some(Format::Raw);
    let mut decode = Decode::new(bytes).orient(true).raw_preview(true);
    if let Some(format) = format {
        decode = decode.format(format);
    }
    if is_raw {
        let image = decode.run()?;
        return fit(image, max_width, max_height);
    }
    let header = info(bytes)?;
    let exif_orients = matches!(format, Some(Format::Jpeg | Format::Png | Format::Webp | Format::Tiff));
    let orientation = exif_orients
        .then(|| crate::metadata(bytes).ok().and_then(|m| m.orientation))
        .flatten();
    let (width, height) = match orientation {
        Some(o) if o.swaps_sides() => (header.height, header.width),
        _ => (header.width, header.height),
    };
    let (target_width, target_height) = (max_width.min(width), max_height.min(height));
    let scale = if format == Some(Format::Jpeg) {
        Scale::fitting(width, height, target_width, target_height)
    } else {
        Scale::fitting_integer(width, height, target_width, target_height)
    };
    let image = decode.scale(scale).run()?;
    let mut thumbnail = fit(image, max_width, max_height)?;
    thumbnail.original_width = width;
    thumbnail.original_height = height;
    Ok(thumbnail)
}

fn fit(image: Image, max_width: u32, max_height: u32) -> Result<Thumbnail> {
    let (original_width, original_height) = (image.width(), image.height());
    let scale =
        (f64::from(max_width) / f64::from(original_width)).min(f64::from(max_height) / f64::from(original_height));
    let image = if scale >= 1.0 {
        image
    } else {
        let w = ((f64::from(original_width) * scale).round() as u32).max(1);
        let h = ((f64::from(original_height) * scale).round() as u32).max(1);
        #[cfg(feature = "resize")]
        let resized = image.resize(w, h, crate::ops::Filter::Lanczos3)?;
        #[cfg(not(feature = "resize"))]
        let resized = image.resize_bilinear(w, h)?;
        resized
    };
    Ok(Thumbnail {
        image,
        original_width,
        original_height,
    })
}
