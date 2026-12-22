//! HTJ2K (JPEG 2000 part 15, ITU-T T.814) through the own codec in `j2k_own`: the same codestream, wavelet and packet
//! code as JPEG 2000 with the high-throughput block coder (`ht_dec`, `ht_enc`) in place of the MQ coder. The encoder
//! writes cleanup passes only (with `encode_refined` also one significance propagation and one magnitude refinement pass), 64x64 blocks, reversible 5/3 (or irreversible 9/7 with a quality) and RCT/ICT for colour.

use super::{DecodeOptions, j2k_own::encoder::Profile};
use crate::{Image, Result, prelude::*};

/// Lossless when `quality` is `None`, otherwise irreversible with the quantisation step of `j2k::step_for_quality`.
pub(crate) fn encode(
    image: &Image,
    decompositions: u8,
    rpcl: bool,
    quality: Option<u8>,
    threads: usize,
) -> Result<Vec<u8>> {
    encode_tiled(image, decompositions, rpcl, quality, 0, 1, threads)
}

/// [`encode`] with the significance propagation and magnitude refinement passes (needs a `quality`).
pub(crate) fn encode_refined(
    image: &Image,
    decompositions: u8,
    quality: u8,
    two_layers: bool,
    threads: usize,
) -> Result<Vec<u8>> {
    super::j2k::encode_profile(
        image,
        decompositions.saturating_add(1),
        64,
        threads,
        Some(quality),
        Profile {
            ht: true,
            ht_refine: true,
            layers: if two_layers { 2 } else { 1 },
            ..Profile::default()
        },
    )
}

/// [`encode`] in square tiles of `tile` samples (0: one tile), every tile in `parts` tile-parts.
pub(crate) fn encode_tiled(
    image: &Image,
    decompositions: u8,
    rpcl: bool,
    quality: Option<u8>,
    tile: u32,
    parts: u8,
    threads: usize,
) -> Result<Vec<u8>> {
    super::j2k::encode_profile(
        image,
        decompositions.saturating_add(1),
        64,
        threads,
        quality,
        Profile {
            ht: true,
            rpcl,
            tile,
            tile_parts: u32::from(parts),
            ..Profile::default()
        },
    )
}

/// [`encode`] with precincts of `2^precinct` samples and a progression `order` (0 to 4).
pub(crate) fn encode_precincts(
    image: &Image,
    decompositions: u8,
    precinct: u8,
    tile: u32,
    order: u8,
    quality: Option<u8>,
    threads: usize,
) -> Result<Vec<u8>> {
    super::j2k::encode_profile(
        image,
        decompositions.saturating_add(1),
        64,
        threads,
        quality,
        Profile {
            ht: true,
            tile,
            order,
            precinct,
            ..Profile::default()
        },
    )
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    super::j2k::decode(bytes, options)
}
