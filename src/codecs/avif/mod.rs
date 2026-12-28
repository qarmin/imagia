//! Pure-Rust AVIF decoder: the HEIF container and pipeline come from `codecs::heif`, this module adds the AV1
//! still-picture backend (vendored rav1d).

pub(crate) mod adapter;
mod backend;
mod config;
#[cfg(feature = "avif-encode")]
pub(crate) mod enc;
#[cfg(feature = "avif-encode")]
pub(crate) mod grid;
#[cfg(feature = "avif-encode")]
mod mux;
#[cfg(feature = "avif-encode")]
mod mux_sequence;
#[cfg(feature = "avif-encode")]
mod planes;
#[cfg(feature = "avif-encode")]
pub(crate) mod sequence;

pub use backend::Av1Backend;
pub use config::Av1Config;

pub use crate::codecs::heif::{Decoder, Error, ImageInfo, Limits, Result, RgbaImage, YuvImage};

fn backend_for(limits: &Limits) -> Av1Backend {
    Av1Backend {
        max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
        ..Av1Backend::default()
    }
}

/// Decodes the primary image of an AVIF file to 8-bit RGBA.
pub fn decode_avif(data: &[u8]) -> Result<RgbaImage> {
    Decoder::new(data, backend_for(&Limits::default()), Limits::default())?.decode_primary()
}

/// Reads size and format of the primary image of an AVIF file without decoding it.
pub fn avif_info(data: &[u8]) -> Result<ImageInfo> {
    Decoder::new(data, backend_for(&Limits::default()), Limits::default())?.info()
}
