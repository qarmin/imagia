//! DICOM transfer syntaxes and frame-level coding: one frame of Pixel Data (a native frame or the
//! fragments of one encapsulated frame joined) to and from an `Image`. Parsing datasets is dicom-rs's job;
//! with the `dicom-rs` feature its pixel data codecs can be backed by these (see `dicom_rs`).

use alloc::borrow::Cow;

use crate::{ColorType, Encode, Error, Format, Image, Result, prelude::*};

pub mod palette;
pub mod window;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransferSyntax {
    ImplicitVrLittleEndian,
    ExplicitVrLittleEndian,
    ExplicitVrBigEndian,
    DeflatedExplicitVrLittleEndian,
    JpegBaseline,
    JpegExtended,
    /// Process 14, any predictor.
    JpegLossless,
    /// Process 14, predictor 1 (SV1).
    JpegLosslessSv1,
    JpegLsLossless,
    JpegLsNearLossless,
    Jpeg2000Lossless,
    Jpeg2000,
    Htj2kLossless,
    Htj2kLosslessRpcl,
    Htj2k,
    JpegXlLossless,
    JpegXlJpegRecompression,
    JpegXl,
    RleLossless,
    /// Encapsulated Uncompressed Explicit VR Little Endian: one native frame per fragment.
    EncapsulatedUncompressed,
    /// Deflated Image Frame Compression: each frame a deflate stream of the native frame.
    DeflatedImageFrame,
    /// JPEG 2000 Part 2 Multi-component Image Compression (Lossless Only).
    Jpeg2000Part2Lossless,
    /// JPEG 2000 Part 2 Multi-component Image Compression.
    Jpeg2000Part2,
    /// Retired JPEG processes (PS3.6 lists them as retired, files with them still exist): the process number
    /// pairs of the UID, all decoded by the DCT, hierarchical or lossless JPEG decoders.
    JpegRetired(RetiredJpeg),
}

/// The retired JPEG transfer syntaxes 1.2.840.10008.1.2.4.52 to .66 except .57 (`JpegLossless`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RetiredJpeg {
    /// .52 Extended (Process 3 & 5)
    Extended3And5,
    /// .53 Spectral Selection, Non-Hierarchical (Process 6 & 8)
    SpectralSelection6And8,
    /// .54 Spectral Selection, Non-Hierarchical (Process 7 & 9)
    SpectralSelection7And9,
    /// .55 Full Progression, Non-Hierarchical (Process 10 & 12)
    FullProgression10And12,
    /// .56 Full Progression, Non-Hierarchical (Process 11 & 13)
    FullProgression11And13,
    /// .58 Lossless, Non-Hierarchical (Process 15)
    Lossless15,
    /// .59 Extended, Hierarchical (Process 16 & 18)
    ExtendedHierarchical16And18,
    /// .60 Extended, Hierarchical (Process 17 & 19)
    ExtendedHierarchical17And19,
    /// .61 Spectral Selection, Hierarchical (Process 20 & 22)
    SpectralSelectionHierarchical20And22,
    /// .62 Spectral Selection, Hierarchical (Process 21 & 23)
    SpectralSelectionHierarchical21And23,
    /// .63 Full Progression, Hierarchical (Process 24 & 26)
    FullProgressionHierarchical24And26,
    /// .64 Full Progression, Hierarchical (Process 25 & 27)
    FullProgressionHierarchical25And27,
    /// .65 Lossless, Hierarchical (Process 28)
    LosslessHierarchical28,
    /// .66 Lossless, Hierarchical (Process 29)
    LosslessHierarchical29,
}

impl RetiredJpeg {
    pub const ALL: [Self; 14] = [
        Self::Extended3And5,
        Self::SpectralSelection6And8,
        Self::SpectralSelection7And9,
        Self::FullProgression10And12,
        Self::FullProgression11And13,
        Self::Lossless15,
        Self::ExtendedHierarchical16And18,
        Self::ExtendedHierarchical17And19,
        Self::SpectralSelectionHierarchical20And22,
        Self::SpectralSelectionHierarchical21And23,
        Self::FullProgressionHierarchical24And26,
        Self::FullProgressionHierarchical25And27,
        Self::LosslessHierarchical28,
        Self::LosslessHierarchical29,
    ];

    pub const fn uid(self) -> &'static str {
        match self {
            Self::Extended3And5 => "1.2.840.10008.1.2.4.52",
            Self::SpectralSelection6And8 => "1.2.840.10008.1.2.4.53",
            Self::SpectralSelection7And9 => "1.2.840.10008.1.2.4.54",
            Self::FullProgression10And12 => "1.2.840.10008.1.2.4.55",
            Self::FullProgression11And13 => "1.2.840.10008.1.2.4.56",
            Self::Lossless15 => "1.2.840.10008.1.2.4.58",
            Self::ExtendedHierarchical16And18 => "1.2.840.10008.1.2.4.59",
            Self::ExtendedHierarchical17And19 => "1.2.840.10008.1.2.4.60",
            Self::SpectralSelectionHierarchical20And22 => "1.2.840.10008.1.2.4.61",
            Self::SpectralSelectionHierarchical21And23 => "1.2.840.10008.1.2.4.62",
            Self::FullProgressionHierarchical24And26 => "1.2.840.10008.1.2.4.63",
            Self::FullProgressionHierarchical25And27 => "1.2.840.10008.1.2.4.64",
            Self::LosslessHierarchical28 => "1.2.840.10008.1.2.4.65",
            Self::LosslessHierarchical29 => "1.2.840.10008.1.2.4.66",
        }
    }

    pub const fn is_lossless(self) -> bool {
        matches!(
            self,
            Self::Lossless15 | Self::LosslessHierarchical28 | Self::LosslessHierarchical29
        )
    }
}

impl TransferSyntax {
    pub const ALL: [Self; 23] = [
        Self::ImplicitVrLittleEndian,
        Self::ExplicitVrLittleEndian,
        Self::ExplicitVrBigEndian,
        Self::DeflatedExplicitVrLittleEndian,
        Self::JpegBaseline,
        Self::JpegExtended,
        Self::JpegLossless,
        Self::JpegLosslessSv1,
        Self::JpegLsLossless,
        Self::JpegLsNearLossless,
        Self::Jpeg2000Lossless,
        Self::Jpeg2000,
        Self::Htj2kLossless,
        Self::Htj2kLosslessRpcl,
        Self::Htj2k,
        Self::JpegXlLossless,
        Self::JpegXlJpegRecompression,
        Self::JpegXl,
        Self::RleLossless,
        Self::EncapsulatedUncompressed,
        Self::DeflatedImageFrame,
        Self::Jpeg2000Part2Lossless,
        Self::Jpeg2000Part2,
    ];

    pub const fn uid(self) -> &'static str {
        match self {
            Self::ImplicitVrLittleEndian => "1.2.840.10008.1.2",
            Self::ExplicitVrLittleEndian => "1.2.840.10008.1.2.1",
            Self::ExplicitVrBigEndian => "1.2.840.10008.1.2.2",
            Self::DeflatedExplicitVrLittleEndian => "1.2.840.10008.1.2.1.99",
            Self::JpegBaseline => "1.2.840.10008.1.2.4.50",
            Self::JpegExtended => "1.2.840.10008.1.2.4.51",
            Self::JpegLossless => "1.2.840.10008.1.2.4.57",
            Self::JpegLosslessSv1 => "1.2.840.10008.1.2.4.70",
            Self::JpegLsLossless => "1.2.840.10008.1.2.4.80",
            Self::JpegLsNearLossless => "1.2.840.10008.1.2.4.81",
            Self::Jpeg2000Lossless => "1.2.840.10008.1.2.4.90",
            Self::Jpeg2000 => "1.2.840.10008.1.2.4.91",
            Self::Htj2kLossless => "1.2.840.10008.1.2.4.201",
            Self::Htj2kLosslessRpcl => "1.2.840.10008.1.2.4.202",
            Self::Htj2k => "1.2.840.10008.1.2.4.203",
            Self::JpegXlLossless => "1.2.840.10008.1.2.4.110",
            Self::JpegXlJpegRecompression => "1.2.840.10008.1.2.4.111",
            Self::JpegXl => "1.2.840.10008.1.2.4.112",
            Self::RleLossless => "1.2.840.10008.1.2.5",
            Self::EncapsulatedUncompressed => "1.2.840.10008.1.2.1.98",
            Self::DeflatedImageFrame => "1.2.840.10008.1.2.8.1",
            Self::Jpeg2000Part2Lossless => "1.2.840.10008.1.2.4.92",
            Self::Jpeg2000Part2 => "1.2.840.10008.1.2.4.93",
            Self::JpegRetired(r) => r.uid(),
        }
    }

    /// Accepts the UID with DICOM's trailing NUL or space padding.
    pub fn from_uid(uid: &str) -> Option<Self> {
        let uid = uid.trim_end_matches(['\0', ' ']);
        Self::ALL
            .into_iter()
            .chain(RetiredJpeg::ALL.map(Self::JpegRetired))
            .find(|ts| ts.uid() == uid)
    }

    /// Pixel data are guaranteed lossless (lossy-capable syntaxes may still hold lossless data).
    pub const fn is_lossless(self) -> bool {
        match self {
            Self::JpegRetired(r) => r.is_lossless(),
            _ => !matches!(
                self,
                Self::JpegBaseline
                    | Self::JpegExtended
                    | Self::JpegLsNearLossless
                    | Self::Jpeg2000
                    | Self::Jpeg2000Part2
                    | Self::Htj2k
                    | Self::JpegXl
                    | Self::JpegXlJpegRecompression
            ),
        }
    }

    pub const fn is_encapsulated(self) -> bool {
        !matches!(
            self,
            Self::ImplicitVrLittleEndian
                | Self::ExplicitVrLittleEndian
                | Self::ExplicitVrBigEndian
                | Self::DeflatedExplicitVrLittleEndian
        )
    }

    /// The image format of one encapsulated frame.
    pub const fn format(self) -> Option<Format> {
        Some(match self {
            Self::JpegRetired(r) if r.is_lossless() => Format::JpegLossless,
            Self::JpegBaseline | Self::JpegExtended | Self::JpegRetired(_) => Format::Jpeg,
            Self::JpegLossless | Self::JpegLosslessSv1 => Format::JpegLossless,
            Self::JpegLsLossless | Self::JpegLsNearLossless => Format::JpegLs,
            Self::Jpeg2000Lossless | Self::Jpeg2000 | Self::Jpeg2000Part2Lossless | Self::Jpeg2000Part2 => {
                Format::Jpeg2000
            }
            Self::Htj2kLossless | Self::Htj2kLosslessRpcl | Self::Htj2k => Format::Htj2k,
            Self::JpegXlLossless | Self::JpegXlJpegRecompression | Self::JpegXl => Format::Jxl,
            Self::RleLossless => Format::Rle,
            _ => return None,
        })
    }

    /// What `encode_frame` writes for this syntax (Encapsulated Uncompressed and Deflated Image Frame are written
    /// without an `Encode`): lossy ones at quality 90 (JPEG-LS NEAR 2); JPEG Extended writes 8-bit
    /// images as baseline. Part 2 syntaxes get a Part 1 codestream; JPEG XL JPEG recompression and the retired syntaxes have none.
    pub const fn encoding(self) -> Option<Encode> {
        Some(match self {
            Self::JpegBaseline => Encode::JPEG_DEFAULT,
            Self::JpegLosslessSv1 | Self::JpegLossless => Encode::JPEG_LOSSLESS_SV1,
            Self::JpegExtended => Encode::Jpeg12 {
                quality: 90,
                subsampling: crate::Subsampling::S420,
            },
            Self::JpegLsLossless => Encode::JpegLs,
            Self::JpegLsNearLossless => Encode::JpegLsNear { near: 2 },
            Self::Jpeg2000Lossless | Self::Jpeg2000Part2Lossless => Encode::JPEG2000_DEFAULT,
            Self::Jpeg2000 | Self::Jpeg2000Part2 => Encode::Jpeg2000Lossy {
                quality: 90,
                resolutions: 6,
                codeblock: 64,
            },
            Self::Htj2kLossless => Encode::Htj2k {
                decompositions: 5,
                rpcl: false,
            },
            Self::Htj2kLosslessRpcl => Encode::Htj2k {
                decompositions: 5,
                rpcl: true,
            },
            Self::Htj2k => Encode::Htj2kLossy {
                quality: 90,
                decompositions: 5,
            },
            Self::JpegXlLossless => Encode::Jxl,
            Self::JpegXl => Encode::JxlLossy { quality: 90 },
            Self::RleLossless => Encode::Rle,
            _ => return None,
        })
    }
}

/// Photometric Interpretation (0028,0004), as far as decoding depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Photometric {
    Monochrome1,
    Monochrome2,
    PaletteColor,
    Rgb,
    YbrFull,
    YbrFull422,
    YbrPartial420,
    YbrPartial422,
    YbrRct,
    YbrIct,
    /// Any other value (retired ones): decoded as the codestream says.
    Other,
}

impl Photometric {
    /// Whether native frames store the chroma at reduced resolution.
    const fn is_subsampled(self) -> bool {
        matches!(self, Self::YbrFull422 | Self::YbrPartial420 | Self::YbrPartial422)
    }

    /// Whether native frames hold luma and chroma samples.
    #[cfg(feature = "dicom-rs")]
    pub(crate) const fn is_ybr(self) -> bool {
        self.is_subsampled() || matches!(self, Self::YbrFull)
    }

    /// Accepts DICOM's trailing space padding.
    pub fn from_dicom(value: &str) -> Self {
        match value.trim_end_matches(['\0', ' ']) {
            "MONOCHROME1" => Self::Monochrome1,
            "MONOCHROME2" => Self::Monochrome2,
            "PALETTE COLOR" => Self::PaletteColor,
            "RGB" => Self::Rgb,
            "YBR_FULL" => Self::YbrFull,
            "YBR_FULL_422" => Self::YbrFull422,
            "YBR_PARTIAL_420" => Self::YbrPartial420,
            "YBR_PARTIAL_422" => Self::YbrPartial422,
            "YBR_RCT" => Self::YbrRct,
            "YBR_ICT" => Self::YbrIct,
            _ => Self::Other,
        }
    }

    /// MONOCHROME2 for one sample per pixel, RGB otherwise.
    pub const fn default_for(color: ColorType) -> Self {
        match color {
            ColorType::Gray | ColorType::GrayAlpha => Self::Monochrome2,
            _ => Self::Rgb,
        }
    }
}

/// What the Image Pixel module says about a frame: Columns, Rows, Bits Stored, Samples per Pixel (as `color`) and
/// Photometric Interpretation. Three-sample frames always come back as RGB: `YBR_FULL` and `YBR_FULL_422` are converted
/// (JPEG by its decoder, the lossless syntaxes with the full-range matrix), `YBR_RCT` and `YBR_ICT` by the JPEG 2000
/// component transform; an RGB JPEG without colour markers is not converted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameShape {
    pub width: u32,
    pub height: u32,
    pub bits_stored: u8,
    pub color: ColorType,
    pub photometric: Photometric,
    /// Planar Configuration (0028,0006) is 1: a native frame stores each sample plane after the other. Ignored for
    /// one sample per pixel and for the compressed syntaxes, which carry their own layout.
    pub planar: bool,
}

impl FrameShape {
    /// A frame with the photometric interpretation `Photometric::default_for(color)`.
    pub const fn new(width: u32, height: u32, bits_stored: u8, color: ColorType) -> Self {
        Self {
            width,
            height,
            bits_stored,
            color,
            photometric: Photometric::default_for(color),
            planar: false,
        }
    }
}

/// Decodes one frame. Native frames must have Bits Allocated 8 or 16 (a frame twice as long as Bits Stored asks for has 16); Explicit VR Big Endian samples are swapped.
/// A stream whose own precision is above Bits Stored (writers often put P = 16) comes back with
/// `bits_stored` when every sample fits. Signed JPEG 2000 and HTJ2K components come back as two's complement in
/// Bits Stored bits, as the other codecs store signed data.
pub fn decode_frame(ts: TransferSyntax, frame: &[u8], shape: FrameShape) -> Result<Image> {
    let image = match ts {
        TransferSyntax::ImplicitVrLittleEndian
        | TransferSyntax::ExplicitVrLittleEndian
        | TransferSyntax::DeflatedExplicitVrLittleEndian
        | TransferSyntax::EncapsulatedUncompressed => return decode_native(frame, shape),
        TransferSyntax::DeflatedImageFrame => return decode_native(&inflate_frame(frame, shape)?, shape),
        TransferSyntax::ExplicitVrBigEndian => return decode_native(&swap_16(frame, shape), shape),
        TransferSyntax::RleLossless => ybr_to_rgb(decode_rle(frame, shape)?, shape)?,
        _ => {
            let format = ts.format().ok_or_else(|| Error::unsupported("dicom", ts.uid()))?;
            let frame = trim_padding(frame);
            // A codestream larger than the header says is refused before anything is allocated for it.
            let limits = crate::Limits {
                max_side: shape.width.max(shape.height),
                max_pixels: u64::from(shape.width) * u64::from(shape.height),
                ..crate::Limits::default()
            };
            let decode = |bytes: &[u8]| crate::Decode::new(bytes).format(format).limits(limits).run();
            match format {
                Format::Jpeg => decode(mark_rgb_jpeg(frame, shape).as_deref().unwrap_or(frame))?,
                Format::Jpeg2000 | Format::Htj2k => {
                    let image = decode(frame)?;
                    match j2k_signed_precision(frame) {
                        Some(precision) => to_twos_complement(&image, precision, shape.bits_stored)?,
                        None => image,
                    }
                }
                _ => ybr_to_rgb(decode(frame)?, shape)?,
            }
        }
    };
    if image.width() != shape.width || image.height() != shape.height {
        return Err(Error::corrupt(
            "dicom",
            format!(
                "frame is {}x{}, header says {}x{}",
                image.width(),
                image.height(),
                shape.width,
                shape.height
            ),
        ));
    }
    Ok(retag(image, shape.bits_stored))
}

/// Big endian 16-bit samples to little endian; 8-bit frames are unchanged.
fn swap_16(frame: &[u8], shape: FrameShape) -> Cow<'_, [u8]> {
    if !has_wide_samples(frame, shape) {
        return Cow::Borrowed(frame);
    }
    let mut swapped = frame.to_vec();
    swapped
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .for_each(|pair| pair.reverse());
    Cow::Owned(swapped)
}

/// Planar Configuration 1 samples (all of one channel, then the next) as interleaved pixels.
fn interleave(data: &[u8], channels: usize, bytes: usize) -> Vec<u8> {
    let plane = (data.len() / channels).max(1);
    let mut out = vec![0u8; data.len()];
    for (channel, samples) in data.chunks_exact(plane).enumerate() {
        for (pixel, sample) in samples.chunks_exact(bytes).enumerate() {
            let at = (pixel * channels + channel) * bytes;
            out[at..at + bytes].copy_from_slice(sample);
        }
    }
    out
}

fn frame_len(shape: FrameShape, bytes_per_pixel: usize) -> Result<usize> {
    (shape.width as usize)
        .checked_mul(shape.height as usize)
        .and_then(|pixels| pixels.checked_mul(bytes_per_pixel))
        .ok_or_else(|| Error::corrupt("native", format!("a frame of {}x{} pixels", shape.width, shape.height)))
}

/// Whether a native frame stores 16-bit words: more than 8 bits stored, or up to 8 in words (Bits Allocated 16), which
/// shows in the length of the frame.
fn has_wide_samples(frame: &[u8], shape: FrameShape) -> bool {
    let samples = if shape.color == ColorType::Rgb && shape.photometric.is_subsampled() {
        subsampled_len(shape)
    } else {
        frame_len(shape, shape.color.channels())
    };
    shape.bits_stored > 8 || samples.is_ok_and(|n| n > 0 && frame.len() / 2 >= n)
}

/// Samples of a frame with subsampled chroma.
fn subsampled_len(shape: FrameShape) -> Result<usize> {
    let full = frame_len(shape, 3)?;
    Ok(if shape.photometric == Photometric::YbrPartial420 {
        full / 2
    } else {
        full / 3 * 2
    })
}

fn decode_native(frame: &[u8], shape: FrameShape) -> Result<Image> {
    if shape.color == ColorType::Rgb && shape.photometric.is_subsampled() {
        return decode_native_subsampled(frame, shape);
    }
    let wide = has_wide_samples(frame, shape);
    let bytes = if wide { 2 } else { 1 };
    let channels = shape.color.channels();
    let len = frame_len(shape, channels * bytes)?;
    let data = frame
        .get(..len)
        .ok_or_else(|| Error::corrupt("native", format!("{} bytes, {len} expected", frame.len())))?;
    let planar;
    let data = if shape.planar && channels > 1 {
        planar = interleave(data, channels, bytes);
        &planar
    } else {
        data
    };
    let image = Image::from_le_bytes(shape.width, shape.height, if wide { 16 } else { 8 }, shape.color, data)?;
    ybr_to_rgb(retag(image, shape.bits_stored), shape)
}

/// Native frames of the subsampled YBR photometrics (PS3.5 8.2.1): `YBR_FULL_422` and `YBR_PARTIAL_422` store Y1 Y2 Cb Cr
/// for each pair of pixels, `YBR_PARTIAL_420` stores Y1 Y2 Y3 Y4 Cb Cr for each 2x2 block (Y1 Y2 the upper row).
fn decode_native_subsampled(frame: &[u8], shape: FrameShape) -> Result<Image> {
    let (w, h) = (shape.width as usize, shape.height as usize);
    let quad = shape.photometric == Photometric::YbrPartial420;
    if !w.is_multiple_of(2) || (quad && !h.is_multiple_of(2)) {
        return Err(Error::corrupt(
            "native",
            "subsampled YBR frame with an odd number of columns or rows",
        ));
    }
    let wide = has_wide_samples(frame, shape);
    let len = subsampled_len(shape)?.saturating_mul(if wide { 2 } else { 1 });
    let data = frame
        .get(..len)
        .ok_or_else(|| Error::corrupt("native", format!("{} bytes, {len} expected", frame.len())))?;
    let samples: Vec<u16> = if wide {
        data.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect()
    } else {
        data.iter().map(|&b| u16::from(b)).collect()
    };
    let mut full = vec![0u16; w * h * 3];
    let mut put = |x: usize, y: usize, ycc: [u16; 3]| full[(y * w + x) * 3..][..3].copy_from_slice(&ycc);
    if quad {
        for (block, s) in samples.as_chunks::<6>().0.iter().enumerate() {
            let (x, y) = (block % (w / 2) * 2, block / (w / 2) * 2);
            let &[y1, y2, y3, y4, cb, cr] = s;
            put(x, y, [y1, cb, cr]);
            put(x + 1, y, [y2, cb, cr]);
            put(x, y + 1, [y3, cb, cr]);
            put(x + 1, y + 1, [y4, cb, cr]);
        }
    } else {
        for (pair, s) in samples.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (pair % (w / 2) * 2, pair / (w / 2));
            let &[y1, y2, cb, cr] = s;
            put(x, y, [y1, cb, cr]);
            put(x + 1, y, [y2, cb, cr]);
        }
    }
    let image = Image::from_samples(
        shape.width,
        shape.height,
        if wide { 16 } else { 8 },
        ColorType::Rgb,
        full,
    )?;
    let full_shape = FrameShape {
        photometric: if quad || shape.photometric == Photometric::YbrPartial422 {
            Photometric::YbrPartial422
        } else {
            Photometric::YbrFull
        },
        ..shape
    };
    ybr_to_rgb(retag(image, shape.bits_stored), full_shape)
}

/// Deflated Image Frame Compression: a raw deflate stream (RFC 1951), zlib-wrapped ones are accepted too.
#[cfg(feature = "dicom-rs")]
fn inflate_frame(frame: &[u8], shape: FrameShape) -> Result<Vec<u8>> {
    let limit = frame_len(shape, shape.color.channels() * size_of::<u16>())?.max(1);
    miniz_oxide::inflate::decompress_to_vec_with_limit(frame, limit)
        .or_else(|_| miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(frame, limit))
        .map_err(|e| Error::corrupt("deflate", format!("{e:?}")))
}

#[cfg(not(feature = "dicom-rs"))]
fn inflate_frame(_frame: &[u8], _shape: FrameShape) -> Result<Vec<u8>> {
    Err(Error::FeatureDisabled {
        what: "decoding Deflated Image Frame Compression",
        feature: "dicom-rs",
    })
}

/// A copy of an RGB-labelled three-component JPEG with an Adobe APP14 segment (transform 0) before its frame header,
/// so the decoder does not apply YCbCr to RGB; `None` when the stream itself says what it holds (JFIF, a complete
/// Adobe segment or the component identifiers `R`, `G`, `B`) or the frame is not RGB.
fn mark_rgb_jpeg(data: &[u8], shape: FrameShape) -> Option<Vec<u8>> {
    if shape.photometric != Photometric::Rgb || shape.color != ColorType::Rgb {
        return None;
    }
    let mut at = 2;
    while let (Some(&0xFF), Some(&marker)) = (data.get(at), data.get(at + 1)) {
        if marker == 0xFF {
            at += 1;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([*data.get(at + 2)?, *data.get(at + 3)?]));
        let body = data.get(at + 4..at + 2 + len)?;
        match marker {
            0xE0 if body.starts_with(b"JFIF") => return None,
            0xEE if body.starts_with(b"Adobe") && body.len() >= 12 => return None,
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let ids: Vec<u8> = body.get(6..)?.chunks(3).map(|c| c[0]).collect();
                if ids == b"RGB" || ids == b"rgb" {
                    return None;
                }
                let mut out = Vec::with_capacity(data.len() + 16);
                out.extend_from_slice(&data[..at]);
                out.extend_from_slice(&[0xFF, 0xEE, 0, 14]);
                out.extend_from_slice(b"Adobe\0\x64\0\0\0\0\0");
                out.extend_from_slice(&data[at..]);
                return Some(out);
            }
            0xDA | 0xD9 => return None,
            _ => {}
        }
        at += 2 + len;
    }
    None
}

/// `YBR_FULL` and `YBR_PARTIAL` samples of the lossless syntaxes (and native frames) to RGB with the matrices of
/// PS3.3 C.7.6.3.1.2; partial range puts Y in 16 to 235 and Cb, Cr in 16 to 240 (scaled for deeper samples).
fn ybr_to_rgb(image: Image, shape: FrameShape) -> Result<Image> {
    let partial = match shape.photometric {
        // Lossless JPEG, JPEG-LS and RLE codestreams labelled YBR_FULL_422 hold full-size chroma (PS3.5 8.2.1).
        Photometric::YbrFull | Photometric::YbrFull422 if image.channels() == 3 => false,
        Photometric::YbrPartial420 | Photometric::YbrPartial422 if image.channels() == 3 => true,
        _ => return Ok(image),
    };
    let (bits, max) = (image.bits(), i32::from(crate::max_value(image.bits())));
    let half = f64::from(1u32 << (bits - 1));
    let scale = f64::from(1u32 << bits.saturating_sub(8));
    let samples: Vec<u16> = image
        .samples_u16()
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|&[y, cb, cr]| {
            let (y, cb, cr) = (f64::from(y), f64::from(cb) - half, f64::from(cr) - half);
            let rgb = if partial {
                let y = 1.1644 * (y - 16.0 * scale);
                [y + 1.5960 * cr, y - 0.3917 * cb - 0.8129 * cr, y + 2.0172 * cb]
            } else {
                [y + 1.402 * cr, y - 0.344_136 * cb - 0.714_136 * cr, y + 1.772 * cb]
            };
            rgb.map(|v| (v.round() as i32).clamp(0, max) as u16)
        })
        .collect();
    Image::from_samples(image.width(), image.height(), bits, ColorType::Rgb, samples)
}

/// Precision of the first component of a JPEG 2000 codestream when it is signed (SIZ `Ssiz` bit 7).
fn j2k_signed_precision(data: &[u8]) -> Option<u8> {
    let at = data.windows(4).position(|w| w == [0xFF, 0x4F, 0xFF, 0x51])? + 2;
    let ssiz = *data.get(at + 40)?;
    (ssiz & 0x80 != 0).then_some((ssiz & 0x7F) + 1)
}

/// The JPEG 2000 decoders give signed samples shifted by 2^(precision - 1); DICOM stores them as two's complement in
/// Bits Stored bits (in `precision` bits when a value does not fit there).
fn to_twos_complement(image: &Image, precision: u8, bits_stored: u8) -> Result<Image> {
    let shift = 1i32 << (precision - 1);
    let values: Vec<i32> = image.samples_u16().into_iter().map(|v| i32::from(v) - shift).collect();
    let fits = |bits: u8| {
        let half = 1i32 << (bits - 1);
        values.iter().all(|v| (-half..half).contains(v))
    };
    let bits = if (2..=16).contains(&bits_stored) && fits(bits_stored) {
        bits_stored
    } else {
        precision
    };
    let mask = i32::from(crate::max_value(bits));
    let samples = values.into_iter().map(|v| (v & mask) as u16).collect();
    Image::from_samples(image.width(), image.height(), bits, image.color(), samples)
}

/// Encodes one frame for `ts`; native syntaxes give little-endian bytes.
pub fn encode_frame(ts: TransferSyntax, image: &Image) -> Result<Vec<u8>> {
    if !ts.is_encapsulated() {
        return Ok(image.to_le_bytes());
    }
    let how = match (ts, image.bits()) {
        (TransferSyntax::EncapsulatedUncompressed, _) => return Ok(pad_even(image.to_le_bytes())),
        (TransferSyntax::DeflatedImageFrame, _) => return deflate_frame(&image.to_le_bytes()).map(pad_even),
        (TransferSyntax::JpegExtended, ..=8) => Encode::JPEG_DEFAULT,
        (TransferSyntax::JpegExtended, 9..=11 | 13..) => {
            return Err(Error::unsupported("dicom", "JPEG Extended needs 8 or 12 bits"));
        }
        _ => ts
            .encoding()
            .ok_or_else(|| Error::unsupported("dicom", format!("encoding to {}", ts.uid())))?,
    };
    Ok(pad_even(image.encode(how)?))
}

fn pad_even(mut out: Vec<u8>) -> Vec<u8> {
    if out.len() % 2 == 1 {
        out.push(0);
    }
    out
}

#[cfg(feature = "dicom-rs")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "same signature as the version without the feature"
)]
fn deflate_frame(bytes: &[u8]) -> Result<Vec<u8>> {
    Ok(miniz_oxide::deflate::compress_to_vec(bytes, 6))
}

#[cfg(not(feature = "dicom-rs"))]
fn deflate_frame(_bytes: &[u8]) -> Result<Vec<u8>> {
    Err(Error::FeatureDisabled {
        what: "encoding Deflated Image Frame Compression",
        feature: "dicom-rs",
    })
}

#[cfg(feature = "rle")]
fn decode_rle(frame: &[u8], shape: FrameShape) -> Result<Image> {
    crate::Limits::default().check(shape.width, shape.height, shape.color.channels(), size_of::<u16>())?;
    crate::codecs::rle::decode(frame, shape.width, shape.height, shape.bits_stored, shape.color)
}

#[cfg(not(feature = "rle"))]
fn decode_rle(_frame: &[u8], _shape: FrameShape) -> Result<Image> {
    Err(Error::FeatureDisabled {
        what: "decoding RLE",
        feature: "rle",
    })
}

/// Encapsulated fragments are padded to even length with one zero byte after the end marker.
fn trim_padding(frame: &[u8]) -> &[u8] {
    match frame {
        [rest @ .., 0xFF, 0xD9, 0] => &frame[..rest.len() + 2],
        _ => frame,
    }
}

fn retag(image: Image, bits_stored: u8) -> Image {
    if bits_stored >= image.bits() || bits_stored == 0 {
        return image;
    }
    let max = crate::max_value(bits_stored);
    let (w, h, c) = (image.width(), image.height(), image.color());
    let samples = image.samples_u16();
    if samples.iter().any(|&s| s > max) {
        return image;
    }
    Image::from_samples(w, h, bits_stored, c, samples).unwrap_or(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_ybr_full_422_pairs_share_chroma() {
        let shape = FrameShape {
            photometric: Photometric::YbrFull422,
            ..FrameShape::new(4, 1, 8, ColorType::Rgb)
        };
        let frame = [10, 200, 128, 128, 100, 100, 128, 255];
        let image = decode_frame(TransferSyntax::ExplicitVrLittleEndian, &frame, shape).unwrap();
        // Cr 255 adds 1.402 * 127 to red and takes 0.714136 * 127 from green
        assert_eq!(
            image.samples_u16(),
            vec![10, 10, 10, 200, 200, 200, 255, 9, 100, 255, 9, 100]
        );
        let odd = FrameShape { width: 3, ..shape };
        decode_frame(TransferSyntax::ExplicitVrLittleEndian, &frame, odd).unwrap_err();
    }

    #[test]
    fn native_ybr_partial_420_shares_chroma_per_block() {
        let shape = FrameShape {
            photometric: Photometric::YbrPartial420,
            ..FrameShape::new(2, 2, 8, ColorType::Rgb)
        };
        let gray = decode_frame(
            TransferSyntax::ExplicitVrLittleEndian,
            &[16, 126, 180, 235, 128, 128],
            shape,
        )
        .unwrap();
        assert_eq!(
            gray.samples_u16(),
            vec![0, 0, 0, 128, 128, 128, 191, 191, 191, 255, 255, 255]
        );
        let tall = FrameShape { height: 3, ..shape };
        decode_frame(TransferSyntax::ExplicitVrLittleEndian, &[0; 12], tall).unwrap_err();
        let short = decode_frame(TransferSyntax::ExplicitVrLittleEndian, &[0; 5], shape);
        short.unwrap_err();
    }

    #[test]
    fn planar_native_frames_are_interleaved() {
        let shape = FrameShape {
            planar: true,
            ..FrameShape::new(2, 1, 8, ColorType::Rgb)
        };
        let frame = [1, 2, 10, 20, 100, 200];
        let image = decode_frame(TransferSyntax::ExplicitVrLittleEndian, &frame, shape).unwrap();
        assert_eq!(image.samples_u16(), vec![1, 10, 100, 2, 20, 200]);
        let wide = FrameShape {
            planar: true,
            ..FrameShape::new(1, 2, 16, ColorType::Rgb)
        };
        let frame: Vec<u8> = [1u16, 2, 10, 20, 100, 200]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        let image = decode_frame(TransferSyntax::ExplicitVrLittleEndian, &frame, wide).unwrap();
        assert_eq!(image.samples_u16(), vec![1, 10, 100, 2, 20, 200]);
    }

    #[test]
    fn eight_stored_bits_in_sixteen_bit_words() {
        let gray = FrameShape::new(2, 2, 8, ColorType::Gray);
        for (ts, frame) in [
            (TransferSyntax::ExplicitVrLittleEndian, [7, 0, 9, 0, 255, 0, 1, 0]),
            (TransferSyntax::ExplicitVrBigEndian, [0, 7, 0, 9, 0, 255, 0, 1]),
        ] {
            let image = decode_frame(ts, &frame, gray).unwrap();
            assert_eq!((image.bits(), image.samples_u16()), (8, vec![7, 9, 255, 1]));
        }
        let ybr = FrameShape {
            photometric: Photometric::YbrFull422,
            ..FrameShape::new(2, 1, 8, ColorType::Rgb)
        };
        let frame = [10, 0, 200, 0, 128, 0, 128, 0];
        let image = decode_frame(TransferSyntax::ExplicitVrLittleEndian, &frame, ybr).unwrap();
        assert_eq!(image.samples_u16(), vec![10, 10, 10, 200, 200, 200]);
    }

    #[test]
    fn frames_of_impossible_or_no_size_do_not_panic() {
        for photometric in [Photometric::Rgb, Photometric::YbrFull422, Photometric::YbrPartial420] {
            for (width, height) in [(u32::MAX - 1, u32::MAX - 1), (0, 0), (0, 2)] {
                let shape = FrameShape {
                    photometric,
                    planar: true,
                    ..FrameShape::new(width, height, 16, ColorType::Rgb)
                };
                decode_frame(TransferSyntax::ExplicitVrLittleEndian, &[0; 64], shape).unwrap_err();
                #[cfg(feature = "rle")]
                {
                    let mut header = [0; 64];
                    header[0] = 6;
                    decode_frame(TransferSyntax::RleLossless, &header, shape).unwrap_err();
                }
            }
        }
    }

    #[test]
    fn big_endian_native_frames_are_swapped() {
        let shape = FrameShape::new(2, 1, 16, ColorType::Gray);
        let image = decode_frame(TransferSyntax::ExplicitVrBigEndian, &[0x01, 0x02, 0xFF, 0x00], shape).unwrap();
        assert_eq!(image.samples_u16(), vec![0x0102, 0xFF00]);
        let bytes = FrameShape::new(2, 1, 8, ColorType::Gray);
        let image = decode_frame(TransferSyntax::ExplicitVrBigEndian, &[7, 9], bytes).unwrap();
        assert_eq!(image.samples_u16(), vec![7, 9]);
    }

    #[test]
    fn native_ybr_partial_422_pairs() {
        let shape = FrameShape {
            photometric: Photometric::YbrPartial422,
            ..FrameShape::new(2, 1, 8, ColorType::Rgb)
        };
        let image = decode_frame(TransferSyntax::ExplicitVrLittleEndian, &[16, 235, 128, 240], shape).unwrap();
        // Cr 240 adds 1.596 * 112 to red
        assert_eq!(image.samples_u16(), vec![179, 0, 0, 255, 164, 255]);
    }

    #[test]
    fn uids_round_trip() {
        for ts in TransferSyntax::ALL
            .into_iter()
            .chain(RetiredJpeg::ALL.map(TransferSyntax::JpegRetired))
        {
            assert_eq!(TransferSyntax::from_uid(ts.uid()), Some(ts));
        }
        assert_eq!(
            TransferSyntax::from_uid("1.2.840.10008.1.2.4.80\0"),
            Some(TransferSyntax::JpegLsLossless)
        );
    }

    #[cfg(feature = "dicom-rs")]
    #[test]
    fn deflated_image_frames_are_inflated() {
        let native: Vec<u8> = (0..60_u8).collect();
        let shape = FrameShape::new(6, 5, 16, ColorType::Gray);
        let expected = decode_frame(TransferSyntax::ExplicitVrLittleEndian, &native, shape).unwrap();
        for deflated in [
            miniz_oxide::deflate::compress_to_vec(&native, 6),
            miniz_oxide::deflate::compress_to_vec_zlib(&native, 6),
        ] {
            assert_eq!(
                decode_frame(TransferSyntax::DeflatedImageFrame, &deflated, shape).unwrap(),
                expected
            );
        }
    }
}
