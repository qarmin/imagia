//! Thumbnails and auxiliary pictures (depth maps, gain maps, ...) stored next to the primary image of a HEIC or AVIF file.

use crate::{Error, Image, Result, prelude::*};

/// An auxiliary picture and the URN of its `auxC` property (for example `urn:mpeg:mpegB:cicp:systems:auxiliary:depth`).
#[derive(Debug, Clone)]
pub struct AuxiliaryImage {
    pub kind: String,
    pub image: Image,
}

#[allow(unused_variables, reason = "which codecs exist depends on the enabled features")]
fn extras(bytes: &[u8]) -> Result<(Vec<Image>, Vec<AuxiliaryImage>)> {
    let options = crate::codecs::DecodeOptions {
        scale: crate::Scale::Full,
        limits: crate::Limits::default(),
        threads: 0,
        partial: false,
        ..Default::default()
    };
    match crate::Format::detect(bytes).ok_or(Error::UnknownFormat)? {
        #[cfg(feature = "heif")]
        crate::Format::Heif => {
            let limits = crate::codecs::heif::Limits {
                max_pixels: options.limits.max_pixels,
                max_threads: 1,
                ..Default::default()
            };
            let decoder = crate::codecs::heif::Decoder::new(
                bytes,
                crate::codecs::heif::hevc::HevcBackend {
                    threads: 1,
                    ..Default::default()
                },
                limits,
            )
            .map_err(|e| Error::corrupt("heif", e))?;
            crate::codecs::heif::extras_of(&decoder, &options)
        }
        #[cfg(feature = "avif")]
        crate::Format::Avif => {
            let limits = crate::codecs::avif::adapter::limits(&options);
            let backend = crate::codecs::avif::Av1Backend {
                max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
                ..Default::default()
            };
            let decoder =
                crate::codecs::avif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt("avif", e))?;
            crate::codecs::heif::extras_of(&decoder, &options)
        }
        other => Err(Error::unsupported(
            "auxiliary",
            format!("thumbnails and auxiliary images in {other:?} files"),
        )),
    }
}

/// The thumbnails of the primary image of a HEIC or AVIF file, in file order (usually none or one).
pub fn decode_thumbnails(bytes: &[u8]) -> Result<Vec<Image>> {
    Ok(extras(bytes)?.0)
}

/// The auxiliary pictures of the primary image of a HEIC or AVIF file other than its alpha plane.
pub fn decode_auxiliary_images(bytes: &[u8]) -> Result<Vec<AuxiliaryImage>> {
    Ok(extras(bytes)?.1)
}
