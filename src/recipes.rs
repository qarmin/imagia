use crate::{
    ColorType, Decode, Encode, Error, Format, Image, Result, Scale, decode_scaled, info,
    ops::{auto_window, window},
    prelude::*,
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
/// format allows: a JPEG gives its EXIF thumbnail when that is big enough and of the same shape, else shrinks in the
/// DCT domain, other formats are averaged down before the final resize (Lanczos3 with the `resize` feature, bilinear
/// without it). The orientation of the file is applied and the original size is reported. Samples keep their bit depth, see [`Image::to_gray8`] and [`Image::into_rgba8`] for 8-bit output.
pub fn thumbnail_image(bytes: &[u8], max_width: u32, max_height: u32) -> Result<Thumbnail> {
    thumbnail_of(bytes, None, max_width, max_height)
}

/// [`thumbnail_image`] for a file; camera RAW files are recognised by their extension and give their embedded picture.
#[cfg(feature = "std")]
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
    let exif_orients = matches!(format, Some(Format::Jpeg | Format::Png | Format::Webp | Format::Tiff));
    // decoders of these formats leave the pixels in the colour space of the embedded profile
    let profile_applies = exif_orients || matches!(format, Some(Format::Heif | Format::Avif));
    let meta = profile_applies.then(|| crate::metadata(bytes).ok()).flatten();
    let Some(header) = format.and_then(|format| crate::codecs::header_info(format, bytes)) else {
        // only a decode tells the size of this file, so it is decoded once and shrunk, not measured and decoded again
        let image = decode.run()?;
        let (width, height) = (image.width(), image.height());
        let target = fitted((width, height), (max_width, max_height));
        let scale = box_scale((width, height), target);
        let image = match scale.integer_factor() {
            Some(factor) if factor > 1 => crate::ops::downscale_box(&image, factor),
            _ => image,
        };
        let mut thumbnail = fit_to(image, target)?;
        thumbnail.original_width = width;
        thumbnail.original_height = height;
        thumbnail.image = in_srgb(thumbnail.image, meta.as_ref());
        return Ok(thumbnail);
    };
    let header = header?;
    let orientation = meta.as_ref().filter(|_| exif_orients).and_then(|m| m.orientation);
    let (width, height) = match orientation {
        Some(o) if o.swaps_sides() => (header.height, header.width),
        _ => (header.width, header.height),
    };
    // the decode only has to reach the size the thumbnail gets, not the box it must fit in
    let (target_width, target_height) = fitted((width, height), (max_width, max_height));
    if format == Some(Format::Jpeg)
        && let Some(embedded) = meta
            .as_ref()
            .and_then(|m| embedded_thumbnail(m, (width, height), fitted((width, height), (max_width, max_height))))
    {
        let mut thumbnail = fit(embedded, max_width, max_height)?;
        thumbnail.original_width = width;
        thumbnail.original_height = height;
        thumbnail.image = in_srgb(thumbnail.image, meta.as_ref());
        return Ok(thumbnail);
    }
    let scale = if format == Some(Format::Jpeg) {
        Scale::fitting(width, height, target_width, target_height)
    } else {
        box_scale((width, height), (target_width, target_height))
    };
    // the inks of a CMYK JPEG are gone once the decoder has made RGB of them, so its profile is applied while decoding
    let cmyk_profile = format == Some(Format::Jpeg)
        && header.channels == CMYK_CHANNELS
        && meta.as_ref().is_some_and(|m| m.icc.is_some());
    let image = decode.scale(scale).to_srgb(cmyk_profile).run()?;
    let mut thumbnail = fit_to(image, (target_width, target_height))?;
    thumbnail.original_width = width;
    thumbnail.original_height = height;
    thumbnail.image = in_srgb(thumbnail.image, meta.as_ref());
    Ok(thumbnail)
}

/// The thumbnail in sRGB when the file embeds an ICC profile that describes its pixels (an Adobe RGB or Display P3
/// photo looks washed out otherwise); converted after shrinking, so it costs little. A thumbnail is shown and saved
/// without a profile, so sRGB is what every viewer assumes. Profiles that do not fit (CMYK inks already turned to
/// RGB by the decoder, a gray profile on colour pixels) leave it as decoded, and so does an sRGB profile. A CMYK JPEG's profile is applied by the decoder instead (`Decode::to_srgb`).
fn in_srgb(image: Image, meta: Option<&crate::Metadata>) -> Image {
    match meta.and_then(|m| m.icc.as_deref()) {
        Some(icc) if !matches!(crate::ColourSpace::from_icc(icc), Ok(crate::ColourSpace::Srgb)) => {
            crate::to_srgb(&image, icc).unwrap_or(image)
        }
        _ => image,
    }
}

const CMYK_CHANNELS: usize = 4;

/// Largest relative difference between the aspect ratios of the EXIF thumbnail and the picture; cameras that store a
/// 4:3 thumbnail of a 3:2 picture pad it with black bars, which must not end up in the file manager.
const EMBEDDED_ASPECT_TOLERANCE: f64 = 0.01;

/// The upright EXIF thumbnail (IFD1) when it is at least `target` in both sides and has the shape of the picture
/// (`upright` is its displayed size): decoding it is about a hundred times cheaper than shrinking a 12 MP photo.
fn embedded_thumbnail(meta: &crate::Metadata, upright: (u32, u32), target: (u32, u32)) -> Option<Image> {
    let exif = crate::meta::Exif::parse(meta.exif.as_deref()?).ok()?;
    let bytes = exif.thumbnail()?;
    let header = info(bytes).ok()?;
    if header.format != Format::Jpeg {
        return None;
    }
    let (width, height) = match meta.orientation {
        Some(o) if o.swaps_sides() => (header.height, header.width),
        _ => (header.width, header.height),
    };
    let aspect = |(w, h): (u32, u32)| f64::from(w) / f64::from(h.max(1));
    let shape_differs = (aspect((width, height)) / aspect(upright) - 1.0).abs() > EMBEDDED_ASPECT_TOLERANCE;
    if width < target.0 || height < target.1 || shape_differs {
        return None;
    }
    let image = Decode::new(bytes).format(Format::Jpeg).run().ok()?;
    Some(match meta.orientation {
        Some(o) => image.apply_orientation(o),
        None => image,
    })
}

/// The size `fit` gives a picture of `size` in the box `max` (aspect kept, never enlarged).
fn fitted(size: (u32, u32), max: (u32, u32)) -> (u32, u32) {
    let scale = (f64::from(max.0) / f64::from(size.0)).min(f64::from(max.1) / f64::from(size.1));
    if scale >= 1.0 {
        return size;
    }
    let side = |s: u32| ((f64::from(s) * scale).round() as u32).max(1);
    (side(size.0), side(size.1))
}

/// How much larger than the thumbnail a box-averaged decode stays, so that Lanczos makes the last step of at least
/// this factor (Pillow's `reducing_gap` default); box averaging alone is softer and aliases more.
const REDUCING_GAP: u32 = 2;

/// The integer scale for formats that shrink by averaging blocks (all but JPEG, whose DCT scaling filters well).
fn box_scale((width, height): (u32, u32), (target_width, target_height): (u32, u32)) -> Scale {
    let gap = |side: u32| side.saturating_mul(REDUCING_GAP);
    Scale::fitting_integer(width, height, gap(target_width), gap(target_height))
}

fn fit(image: Image, max_width: u32, max_height: u32) -> Result<Thumbnail> {
    let size = fitted((image.width(), image.height()), (max_width, max_height));
    fit_to(image, size)
}

/// `image` resized to exactly `(w, h)`, the size fitted from the original picture (a scaled decode can round its
/// sides so that fitting it again would give a pixel more or less).
fn fit_to(image: Image, (w, h): (u32, u32)) -> Result<Thumbnail> {
    let (original_width, original_height) = (image.width(), image.height());
    let image = if (w, h) == (original_width, original_height) {
        image
    } else {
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
