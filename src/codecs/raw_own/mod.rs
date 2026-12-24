//! Clean-room camera raw decoder, written from published format documents (see `docs/FORMATS.md` for the rules and the
//! document list). DNG and the maker formats listed there are decoded and developed (bilinear or Malvar-He-Cutler
//! demosaicing, the DNG colour model); makers and variants that are not decoded yet are reported as unsupported.

mod adjust;
mod bayer;
mod canon;
mod canon_sraw;
mod color;
mod cr3;
mod crx;
mod crx_wavelet;
mod develop;
mod dng;
mod edge_demosaic;
mod fuji;
mod generic;
mod kodak;
mod kodak_dcr;
mod makers;
mod minolta;
mod mosaic;
mod nikon;
mod olympus;
mod opcodes;
mod panasonic;
mod panasonic_v8;
mod pentax;
mod phase_one;
mod preview_fit;
mod samples;
mod sony;
mod sony_arw1;
mod superccd;
mod tiff;
mod warp;

pub use adjust::Adjust;
pub use develop::Tone;
pub use makers::{Maker, detect};
pub use mosaic::{Calibration, Cfa, RawMosaic, SensorLayout};
pub use opcodes::{GainGrid, Opcode, OpcodeArea};

use super::DecodeOptions;
use crate::{Error, Image, Limits, Result};

const CODEC: &str = "raw";

fn corrupt(message: impl core::fmt::Display) -> Error {
    Error::corrupt(CODEC, message)
}

fn unsupported(message: impl core::fmt::Display) -> Error {
    Error::unsupported(CODEC, message)
}

fn decode_sensor(bytes: &[u8], maker: Maker, options: &DecodeOptions) -> Result<RawMosaic> {
    match maker {
        Maker::Dng => dng::decode(&tiff::Tiff::parse(bytes)?, options),
        Maker::CanonCr2 => canon::decode(&tiff::Tiff::parse(bytes)?, options),
        Maker::SonyArw => sony::decode(&tiff::Tiff::parse(bytes)?, options),
        Maker::NikonNef => nikon::decode(&tiff::Tiff::parse(bytes)?, options),
        Maker::MinoltaMrw => minolta::decode(bytes, options),
        Maker::FujiRaf => fuji::decode(bytes, options),
        Maker::PentaxPef => pentax::decode(&tiff::Tiff::parse(bytes)?, options),
        Maker::PanasonicRw2 => panasonic::decode(&tiff::Tiff::parse(bytes)?, options),
        Maker::OlympusOrf => olympus::decode(&tiff::Tiff::parse(bytes)?, options),
        Maker::CanonCr3 => cr3::decode(bytes, options),
        Maker::PhaseOneIiq => phase_one::decode(bytes, options),
        Maker::KodakDcr => {
            let tiff = tiff::Tiff::parse(bytes)?;
            if kodak_dcr::is_dcr(&tiff) {
                return kodak_dcr::decode(&tiff, options);
            }
            kodak::decode(&tiff, options).or_else(|e| match e {
                crate::Error::Unsupported { .. } => generic::decode(&tiff, maker, options).map_err(|_| e),
                other => Err(other),
            })
        }
        Maker::MamiyaMef
        | Maker::Hasselblad3fr
        | Maker::EpsonErf
        | Maker::LeafMos
        | Maker::SamsungSrw
        | Maker::OtherTiff => generic::decode(&tiff::Tiff::parse(bytes)?, maker, options),
        Maker::CanonCrw => Err(unsupported("Canon CRW is not decoded yet")),
    }
}

fn decode_mosaic_with(bytes: &[u8], options: &DecodeOptions) -> Result<RawMosaic> {
    let maker = detect(bytes).ok_or_else(|| corrupt("not a camera raw file").with_kind(crate::ErrorKind::BadHeader))?;
    let mut mosaic = decode_sensor(bytes, maker, options)?;
    if mosaic.calibrations.is_empty() && mosaic.preview_matrix.is_none() {
        let candidates = match maker {
            Maker::FujiRaf => fuji::preview(bytes).into_iter().collect(),
            Maker::CanonCr3 => cr3::jpegs(bytes),
            Maker::OlympusOrf => tiff::Tiff::parse(bytes)
                .map(|t| olympus::previews(&t))
                .unwrap_or_default(),
            _ => tiff::Tiff::parse(bytes)
                .map(|t| dng::preview_jpegs(&t))
                .unwrap_or_default(),
        };
        let mut candidates: Vec<&[u8]> = candidates;
        preview_fit::order_candidates(&mut candidates);
        mosaic.previews.limits = options.limits;
        mosaic.previews.jpegs = candidates.into_iter().map(<[u8]>::to_vec).collect();
    }
    Ok(mosaic)
}

/// Decodes the sensor data of a camera raw file without developing it.
pub fn decode_mosaic(bytes: &[u8]) -> Result<RawMosaic> {
    decode_mosaic_limited(bytes, Limits::default())
}

/// [`decode_mosaic`] with size limits of the caller (untrusted files).
pub fn decode_mosaic_limited(bytes: &[u8], limits: Limits) -> Result<RawMosaic> {
    decode_mosaic_with(
        bytes,
        &DecodeOptions {
            limits,
            ..DecodeOptions::default()
        },
    )
}

impl RawMosaic {
    /// Levels, demosaicing, camera colour to sRGB; the result is 16-bit RGB of the default crop.
    pub fn develop(&self, tone: Tone) -> Result<Image> {
        develop::develop(self, tone, 0)
    }
}

/// Decodes and develops a raw file (or returns its embedded JPEG with `raw_preview`).
pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let maker = detect(bytes).ok_or_else(|| corrupt("not a camera raw file").with_kind(crate::ErrorKind::BadHeader))?;
    let orientation = |image: Image, value: u16| match crate::ops::Orientation::from_exif(value) {
        Some(o) if options.orient => image.apply_orientation(o),
        _ => image,
    };
    if options.raw_preview
        && let Some((jpeg, value)) = preview(bytes, maker)
        && long_edge_at_least(jpeg, options.raw_preview_min_long_edge)
    {
        let jpeg_options = DecodeOptions {
            raw_preview: false,
            ..*options
        };
        if let Ok((image, _)) = super::jpeg::decode(jpeg, &jpeg_options) {
            return Ok(orientation(image, value));
        }
    }
    if !maker.is_decoded() {
        return Err(unsupported(format!("{} is not decoded yet", maker.name())));
    }
    #[cfg(feature = "tiff")]
    if maker.is_generic() && tiff::Tiff::parse(bytes).is_ok_and(|t| !generic::has_raw_directory(&t)) {
        return super::tiff::decode(bytes, options);
    }
    let mosaic = decode_mosaic_with(bytes, options)?;
    let image = develop::develop(&mosaic, Tone::Srgb, options.threads)?;
    Ok(orientation(image, mosaic.orientation))
}

fn long_edge_at_least(jpeg: &[u8], min: u32) -> bool {
    min == 0 || crate::info(jpeg).is_ok_and(|info| info.width.max(info.height) >= min)
}

/// The embedded JPEG rendering of a raw file with the EXIF orientation of the file; found for every TIFF based maker
/// and for CR3 even where the sensor data is not decoded.
fn preview(bytes: &[u8], maker: Maker) -> Option<(&[u8], u16)> {
    match maker {
        Maker::CanonCr3 => return cr3::preview(bytes),
        Maker::FujiRaf => return fuji::preview(bytes).map(|jpeg| (jpeg, 1)),
        _ => {}
    }
    let tiff = tiff::Tiff::parse(bytes).ok()?;
    let jpeg = match maker {
        Maker::OlympusOrf => olympus::previews(&tiff).into_iter().next()?,
        _ => dng::preview_jpeg(&tiff)?,
    };
    let value = tiff
        .first_ifd()
        .ok()
        .and_then(|i| i.get(274).and_then(|e| tiff.uints(e).first().copied()));
    Some((jpeg, value.and_then(|v| u16::try_from(v).ok()).unwrap_or(1)))
}
