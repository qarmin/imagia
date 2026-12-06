//! DICOM transfer syntaxes and frame-level coding: one frame of Pixel Data (a native frame or the
//! fragments of one encapsulated frame joined) to and from an `Image`. Parsing datasets is dicom-rs's job;
//! with the `dicom-rs` feature its pixel data codecs can be backed by these (see `dicom_rs`).

use crate::{ColorType, Encode, Error, Format, Image, Result};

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
}

impl TransferSyntax {
    pub const ALL: [Self; 19] = [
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
        }
    }

    /// Accepts the UID with DICOM's trailing NUL or space padding.
    pub fn from_uid(uid: &str) -> Option<Self> {
        let uid = uid.trim_end_matches(['\0', ' ']);
        Self::ALL.into_iter().find(|ts| ts.uid() == uid)
    }

    /// Pixel data are guaranteed lossless (lossy-capable syntaxes may still hold lossless data).
    pub const fn is_lossless(self) -> bool {
        !matches!(
            self,
            Self::JpegBaseline
                | Self::JpegExtended
                | Self::JpegLsNearLossless
                | Self::Jpeg2000
                | Self::Htj2k
                | Self::JpegXl
                | Self::JpegXlJpegRecompression
        )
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
            Self::JpegBaseline | Self::JpegExtended => Format::Jpeg,
            Self::JpegLossless | Self::JpegLosslessSv1 => Format::JpegLossless,
            Self::JpegLsLossless | Self::JpegLsNearLossless => Format::JpegLs,
            Self::Jpeg2000Lossless | Self::Jpeg2000 => Format::Jpeg2000,
            Self::Htj2kLossless | Self::Htj2kLosslessRpcl | Self::Htj2k => Format::Htj2k,
            Self::JpegXlLossless | Self::JpegXlJpegRecompression | Self::JpegXl => Format::Jxl,
            Self::RleLossless => Format::Rle,
            _ => return None,
        })
    }

    /// What `encode_frame` writes for this syntax (lossless syntaxes only, plus JPEG Baseline at quality 90).
    pub const fn encoding(self) -> Option<Encode> {
        Some(match self {
            Self::JpegBaseline => Encode::JPEG_DEFAULT,
            Self::JpegLosslessSv1 | Self::JpegLossless => Encode::JPEG_LOSSLESS_SV1,
            Self::JpegLsLossless => Encode::JpegLs,
            Self::Jpeg2000Lossless => Encode::JPEG2000_DEFAULT,
            Self::Htj2kLossless => Encode::Htj2k {
                decompositions: 5,
                rpcl: false,
            },
            Self::Htj2kLosslessRpcl => Encode::Htj2k {
                decompositions: 5,
                rpcl: true,
            },
            Self::JpegXlLossless => Encode::Jxl,
            Self::RleLossless => Encode::Rle,
            _ => return None,
        })
    }
}

/// What the Image Pixel module says about a frame: Columns, Rows, Bits Stored, Samples per Pixel
/// (as `color`; Photometric Interpretation YBR_* is decoded to RGB by the codecs that use it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameShape {
    pub width: u32,
    pub height: u32,
    pub bits_stored: u8,
    pub color: ColorType,
}

/// Decodes one frame. Native frames must be little endian, Planar Configuration 0, Bits Allocated 8 or 16.
/// A stream whose own precision is above Bits Stored (writers often put P = 16) comes back with
/// `bits_stored` when every sample fits.
pub fn decode_frame(ts: TransferSyntax, frame: &[u8], shape: FrameShape) -> Result<Image> {
    let image = match ts {
        TransferSyntax::ImplicitVrLittleEndian
        | TransferSyntax::ExplicitVrLittleEndian
        | TransferSyntax::DeflatedExplicitVrLittleEndian => {
            let len = shape.width as usize
                * shape.height as usize
                * shape.color.channels()
                * if shape.bits_stored <= 8 { 1 } else { 2 };
            let data = frame
                .get(..len)
                .ok_or_else(|| Error::corrupt("native", format!("{} bytes, {len} expected", frame.len())))?;
            let image = Image::from_le_bytes(
                shape.width,
                shape.height,
                if shape.bits_stored <= 8 { 8 } else { 16 },
                shape.color,
                data,
            )?;
            return Ok(retag(image, shape.bits_stored));
        }
        TransferSyntax::ExplicitVrBigEndian => {
            return Err(Error::unsupported("native", "big endian pixel data"));
        }
        TransferSyntax::RleLossless => decode_rle(frame, shape)?,
        _ => {
            let format = ts.format().ok_or_else(|| Error::unsupported("dicom", ts.uid()))?;
            crate::Decode::new(trim_padding(frame)).format(format).run()?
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

/// Encodes one frame for `ts`; native syntaxes give little-endian bytes.
pub fn encode_frame(ts: TransferSyntax, image: &Image) -> Result<Vec<u8>> {
    if !ts.is_encapsulated() {
        return Ok(image.to_le_bytes());
    }
    let how = ts
        .encoding()
        .ok_or_else(|| Error::unsupported("dicom", format!("encoding to {}", ts.uid())))?;
    let mut out = image.encode(how)?;
    if out.len() % 2 == 1 {
        out.push(0);
    }
    Ok(out)
}

#[cfg(feature = "rle")]
fn decode_rle(frame: &[u8], shape: FrameShape) -> Result<Image> {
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
    fn uids_round_trip() {
        for ts in TransferSyntax::ALL {
            assert_eq!(TransferSyntax::from_uid(ts.uid()), Some(ts));
        }
        assert_eq!(
            TransferSyntax::from_uid("1.2.840.10008.1.2.4.80\0"),
            Some(TransferSyntax::JpegLsLossless)
        );
    }
}
