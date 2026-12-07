//! Clean-room camera raw decoder, written from published format documents (see `doc/raw_own.md` for the rules and the
//! document list). Status: DNG (uncompressed, lossless JPEG, Deflate, lossy JPEG linear raw, tiles and strips,
//! levels, CFA and calibration tags) with bilinear demosaicing and the DNG colour model. Other makers are detected and
//! reported as unsupported, so the `raw` feature (rawler) can handle them.

mod bayer;
mod canon;
mod canon_sraw;
mod color;
mod cr3;
mod crx;
mod crx_wavelet;
mod develop;
mod dng;
mod fuji;
mod generic;
mod makers;
mod minolta;
mod mosaic;
mod nikon;
mod olympus;
mod opcodes;
mod kodak;
mod panasonic;
mod panasonic_v8;
mod pentax;
mod preview_fit;
mod samples;
mod sony;
mod sony_arw1;
mod tiff;

pub use develop::Tone;
pub use makers::{Maker, detect};
pub use mosaic::{Calibration, Cfa, RawMosaic};
pub use opcodes::{GainGrid, Opcode, OpcodeArea};

use super::DecodeOptions;
use crate::{Error, Image, Limits, Result};

const CODEC: &str = "raw-own";

fn corrupt(message: impl std::fmt::Display) -> Error {
    Error::corrupt(CODEC, message)
}

fn unsupported(message: impl std::fmt::Display) -> Error {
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
        Maker::KodakDcr => {
            let tiff = tiff::Tiff::parse(bytes)?;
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
        other => Err(unsupported(format!("{} is not decoded yet", other.name()))),
    }
}

fn decode_mosaic_with(bytes: &[u8], options: &DecodeOptions) -> Result<RawMosaic> {
    let maker = detect(bytes).ok_or_else(|| corrupt("not a camera raw file"))?;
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
        mosaic.preview_matrix = candidates
            .into_iter()
            .find_map(|jpeg| preview_fit::estimate(&mosaic, jpeg));
    }
    Ok(mosaic)
}

/// Decodes the sensor data of a camera raw file without developing it. Only DNG is supported so far.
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

/// Decodes and develops a raw file (or returns its embedded JPEG with `raw_preview`); with `need_colour`, a maker file without a colour matrix and without a usable embedded JPEG to estimate
/// one from is reported as unsupported, so `RawBackend::Auto` can hand it to `rawler`.
pub(crate) fn decode_checked(bytes: &[u8], options: &DecodeOptions, need_colour: bool) -> Result<Image> {
    let maker = detect(bytes).ok_or_else(|| corrupt("not a camera raw file"))?;
    let orientation = |image: Image, value: u16| match crate::ops::Orientation::from_exif(value) {
        Some(o) if options.orient => image.apply_orientation(o),
        _ => image,
    };
    if options.raw_preview
        && let Some((jpeg, value)) = preview(bytes, maker)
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
    let mosaic = decode_mosaic_with(bytes, options)?;
    if need_colour && mosaic.calibrations.is_empty() && mosaic.preview_matrix.is_none() {
        return Err(unsupported(format!("{} file without colour data", maker.name())));
    }
    let image = develop::develop(&mosaic, Tone::Srgb, options.threads)?;
    Ok(orientation(image, mosaic.orientation))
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
