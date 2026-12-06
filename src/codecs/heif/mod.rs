//! Pure-Rust HEIF/HEIC decoder.
//!
//! The crate is split into a codec-independent part (container, grid, alpha, transforms, colour conversion;
//! reused by `imgalifier-avif`) and the HEVC still-picture decoder behind the `hevc` feature.

#[cfg(feature = "heif")]
pub(crate) mod adapter;
mod container;
pub(crate) mod embed;
#[cfg(feature = "heif")]
pub(crate) mod encode;

/// The `nclx` colour information of the primary item.
pub(crate) fn raw_cicp(bytes: &[u8]) -> Option<crate::metadata::Cicp> {
    use container::{Colr, Container, Property};
    let c = Container::parse(bytes, error::Limits::default()).ok()?;
    let primary = c.primary().ok()?;
    c.find_property(primary, |p| match p {
        Property::Colr(Colr::Nclx {
            primaries,
            transfer,
            matrix,
            full_range,
        }) => Some(crate::metadata::Cicp {
            primaries: *primaries,
            transfer: *transfer,
            matrix: *matrix,
            full_range: *full_range,
        }),
        _ => None,
    })
}

/// EXIF, ICC and XMP of the primary item of a HEIF or AVIF file, for `crate::metadata`.
pub(crate) fn raw_metadata(bytes: &[u8]) -> Option<(Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>)> {
    use container::{Colr, Container, Property};
    let c = Container::parse(bytes, error::Limits::default()).ok()?;
    let primary = c.primary().ok()?;
    let icc = c.find_property(primary, |p| match p {
        Property::Colr(Colr::Icc(d)) => Some(d.clone()),
        _ => None,
    });
    let (mut exif, mut xmp) = (None, None);
    for item in &c.items {
        let Ok(data) = c.item_data(item) else { continue };
        match &item.item_type {
            b"Exif" if exif.is_none() && data.len() > 4 => {
                let offset = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as usize;
                exif = data.get(4usize.saturating_add(offset)..).map(<[u8]>::to_vec);
            }
            b"mime"
                if xmp.is_none()
                    && data
                        .windows(11)
                        .take(64)
                        .any(|w| w == b"<x:xmpmeta " || w.starts_with(b"<?xpacket")) =>
            {
                xmp = Some(data.to_vec());
            }
            _ => {}
        }
    }
    Some((exif, icc, xmp))
}
mod convert;
mod decode;
mod error;
mod image;
#[cfg(feature = "image")]
pub mod image_support;
#[cfg(feature = "jpeg2000")]
mod j2k;
#[cfg(feature = "jpeg")]
mod jpeg;
mod overlay;
mod reader;
mod transform;
mod uncompressed;

#[cfg(feature = "hevc")]
pub mod hevc;

pub use container::{
    AlphaTrack, Clap, Colr, ConstructionMethod, Container, Extent, FourCc, GridInfo, Item, OverlayInfo, Property,
    Sequence, SequenceSample, UncC, UncComponent,
};
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub use convert::{check_fast_path, yuv_to_rgba_reference};
pub use convert::{yuv_to_rgba, yuv_to_rgba_threaded, yuv_to_rgba16};
pub use decode::{CodecBackend, Decoder, ImageInfo, SequenceDecoder, SequenceFrames};
pub use error::{Error, Limits, Result};
pub use image::{ChromaFormat, ColorInfo, RgbaImage, RgbaImage16, YuvImage};
pub use transform::apply_transformative_properties;

/// Decodes the primary image of a HEIC/HEIF file to 8-bit RGBA.
#[cfg(feature = "hevc")]
pub fn decode_heic(data: &[u8]) -> Result<RgbaImage> {
    Decoder::new(data, hevc::HevcBackend::default(), Limits::default())?.decode_primary()
}

/// Reads size and format of the primary image of a HEIC/HEIF file without decoding it.
#[cfg(feature = "hevc")]
pub fn heic_info(data: &[u8]) -> Result<ImageInfo> {
    Decoder::new(data, hevc::HevcBackend::default(), Limits::default())?.info()
}

/// Registers the HEIC/HEIF decoder with the `image` crate for the `heic`, `heif` and `hif` extensions.
/// Returns false when another decoder already claimed one of them.
#[cfg(all(feature = "hevc", feature = "image"))]
pub fn register_decoding_hooks() -> bool {
    register_decoding_hooks_with(Limits::default())
}

/// Like [`register_decoding_hooks`] with custom limits, e.g. `max_threads: 1` when the caller already decodes many
/// files in parallel. The decoders are lazy: size and colour type come from the header, pixels are decoded in
/// `read_image` after `image::Limits` were applied. Files without an `ftyp` box (a JPEG named `.heic`) are passed to
/// the other decoders registered with `image`.
#[cfg(all(feature = "hevc", feature = "image"))]
pub fn register_decoding_hooks_with(limits: Limits) -> bool {
    fn info(data: &[u8], limits: Limits) -> Result<ImageInfo> {
        Decoder::new(data, hevc::HevcBackend::default(), limits)?.info()
    }
    fn decode(data: &[u8], limits: Limits) -> Result<RgbaImage> {
        Decoder::new(data, hevc::HevcBackend::default(), limits)?.decode_primary()
    }
    image_support::register(image_support::Format {
        name: "heic",
        extensions: &["heic", "heif", "hif"],
        brands: &[b"heic", b"heix", b"hevc", b"hevx", b"heim", b"heis", b"mif1", b"msf1"],
        limits,
        info,
        decode,
    })
}

/// Thumbnails and auxiliary pictures of a decoder's file as RGB `Image`s.
pub(crate) fn extras_of<B: CodecBackend>(
    decoder: &Decoder<'_, B>,
    options: &crate::codecs::DecodeOptions,
) -> crate::Result<(Vec<crate::Image>, Vec<crate::AuxiliaryImage>)> {
    let map = |e: Error| crate::Error::corrupt("heif", e);
    let convert = |p: RgbaImage| -> crate::Result<crate::Image> {
        options.limits.check(p.width, p.height, 4, 1)?;
        rgba8_to_image(p.width, p.height, p.data, false, false)
    };
    let thumbnails = decoder
        .decode_thumbnails()
        .map_err(map)?
        .into_iter()
        .map(convert)
        .collect::<crate::Result<Vec<_>>>()?;
    let auxiliary = decoder
        .decode_auxiliary_images()
        .map_err(map)?
        .into_iter()
        .map(|(kind, p)| {
            Ok(crate::AuxiliaryImage {
                kind,
                image: convert(p)?,
            })
        })
        .collect::<crate::Result<Vec<_>>>()?;
    Ok((thumbnails, auxiliary))
}

/// 8-bit RGBA samples as an `Image`: with or without alpha, and as gray when the codec said 4:0:0.
pub(crate) fn rgba8_to_image(
    width: u32,
    height: u32,
    data: Vec<u8>,
    alpha: bool,
    mono: bool,
) -> crate::Result<crate::Image> {
    use crate::ColorType::{Gray, GrayAlpha, Rgb, Rgba};
    let pixels = data.as_chunks::<4>().0.iter();
    let (color, samples): (_, Vec<u8>) = match (mono, alpha) {
        (false, true) => (Rgba, data),
        (false, false) => (Rgb, pixels.flat_map(|p| [p[0], p[1], p[2]]).collect()),
        (true, false) => (Gray, pixels.map(|p| p[0]).collect()),
        (true, true) => (GrayAlpha, pixels.flat_map(|p| [p[0], p[3]]).collect()),
    };
    crate::Image::from_u8(width, height, color, samples)
}

/// 16-bit RGBA samples as an `Image`, with the same reductions as [`rgba8_to_image`].
pub(crate) fn rgba16_to_image(
    width: u32,
    height: u32,
    data: Vec<u16>,
    alpha: bool,
    mono: bool,
) -> crate::Result<crate::Image> {
    use crate::ColorType::{Gray, GrayAlpha, Rgb, Rgba};
    let pixels = data.as_chunks::<4>().0.iter();
    let (color, samples): (_, Vec<u16>) = match (mono, alpha) {
        (false, true) => (Rgba, data),
        (false, false) => (Rgb, pixels.flat_map(|p| [p[0], p[1], p[2]]).collect()),
        (true, false) => (Gray, pixels.map(|p| p[0]).collect()),
        (true, true) => (GrayAlpha, pixels.flat_map(|p| [p[0], p[3]]).collect()),
    };
    crate::Image::from_u16(width, height, 16, color, samples)
}
