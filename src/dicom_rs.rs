//! imagia codecs as dicom-rs pixel data adapters. Works on any `PixelDataObject` (a dicom-object
//! `FileDicomObject` is one):
//!
//! ```ignore
//! let adapter = imagia::dicom_rs::Adapter::for_uid(obj.meta().transfer_syntax()).unwrap();
//! let mut native = Vec::new();
//! adapter.decode_frame(&obj, 0, &mut native)?;
//! ```
//!
//! They are not registered in dicom-rs's transfer syntax registry: two adapters for one UID would make the
//! choice depend on link order.

#[cfg(feature = "dicom-object")]
pub mod display;

use dicom_core::{
    Tag,
    ops::{AttributeAction, AttributeOp},
};
use dicom_encoding::adapters::{
    DecodeError, DecodeResult, EncodeError, EncodeOptions, EncodeResult, PixelDataObject, PixelDataReader,
    PixelDataWriter,
};

use crate::{
    ColorType, Image,
    dicom::{FrameShape, Photometric, TransferSyntax, decode_frame, encode_frame},
};

#[derive(Debug, Clone, Copy)]
pub struct Adapter {
    pub ts: TransferSyntax,
}

impl Adapter {
    pub fn for_uid(uid: &str) -> Option<Self> {
        TransferSyntax::from_uid(uid)
            .filter(|ts| ts.is_encapsulated())
            .map(|ts| Self { ts })
    }
}

fn decode_err(message: impl core::fmt::Display) -> DecodeError {
    DecodeError::Custom {
        message: message.to_string(),
        source: None,
    }
}

fn encode_err(message: impl core::fmt::Display) -> EncodeError {
    EncodeError::Custom {
        message: message.to_string(),
        source: None,
    }
}

pub(crate) fn shape(src: &dyn PixelDataObject) -> Result<FrameShape, &'static str> {
    let width = u32::from(src.cols().ok_or("Columns")?);
    let height = u32::from(src.rows().ok_or("Rows")?);
    let bits_stored = src.bits_stored().ok_or("BitsStored")? as u8;
    let color = match src.samples_per_pixel().unwrap_or(1) {
        1 => ColorType::Gray,
        3 => ColorType::Rgb,
        _ => return Err("SamplesPerPixel other than 1 or 3"),
    };
    let photometric = src
        .photometric_interpretation()
        .map_or(Photometric::default_for(color), Photometric::from_dicom);
    Ok(FrameShape {
        width,
        height,
        bits_stored,
        color,
        photometric,
        planar: false,
    })
}

/// Little-endian samples at `bits_allocated` per sample.
fn native(image: &Image, bits_allocated: u16, dst: &mut Vec<u8>) {
    match bits_allocated {
        8 => dst.extend(image.samples_u16().into_iter().map(|s| s as u8)),
        _ => dst.extend(image.samples_u16().into_iter().flat_map(u16::to_le_bytes)),
    }
}

impl PixelDataReader for Adapter {
    fn decode_frame(&self, src: &dyn PixelDataObject, frame: u32, dst: &mut Vec<u8>) -> DecodeResult<()> {
        let shape = shape(src).map_err(|name| decode_err(format!("missing or unsupported {name}")))?;
        let data = src.frame_pixel_data(frame).ok_or(DecodeError::FrameRangeOutOfBounds)?;
        let image = crate::error::guard("dicom-rs", || decode_frame(self.ts, &data, shape)).map_err(decode_err)?;
        native(
            &image,
            src.bits_allocated()
                .unwrap_or(if shape.bits_stored <= 8 { 8 } else { 16 }),
            dst,
        );
        Ok(())
    }
}

/// The Photometric Interpretation of an RGB image in the codestreams of `ts`, `None` when the components stay as they are.
const fn encoded_photometric(ts: TransferSyntax) -> Option<&'static str> {
    match ts {
        TransferSyntax::JpegBaseline | TransferSyntax::JpegExtended => Some("YBR_FULL_422"),
        TransferSyntax::Jpeg2000Lossless
        | TransferSyntax::Jpeg2000Part2Lossless
        | TransferSyntax::Htj2kLossless
        | TransferSyntax::Htj2kLosslessRpcl => Some("YBR_RCT"),
        TransferSyntax::Jpeg2000 | TransferSyntax::Jpeg2000Part2 | TransferSyntax::Htj2k => Some("YBR_ICT"),
        _ => None,
    }
}

impl PixelDataWriter for Adapter {
    fn encode_frame(
        &self,
        src: &dyn PixelDataObject,
        frame: u32,
        _options: EncodeOptions,
        dst: &mut Vec<u8>,
    ) -> EncodeResult<Vec<AttributeOp>> {
        let shape = shape(src).map_err(|name| encode_err(format!("missing or unsupported {name}")))?;
        let data = src.frame_pixel_data(frame).ok_or(EncodeError::FrameRangeOutOfBounds)?;
        let allocated = src
            .bits_allocated()
            .unwrap_or(if shape.bits_stored <= 8 { 8 } else { 16 });
        let encoded_photometric = encoded_photometric(self.ts).filter(|_| shape.color == ColorType::Rgb);
        let ybr = shape.color == ColorType::Rgb && shape.photometric.is_ybr();
        if ybr && self.ts.is_lossless() && encoded_photometric.is_some() {
            return Err(encode_err(
                "YBR frames cannot be stored without loss in a syntax whose encoder transforms RGB",
            ));
        }
        let to_rgb = ybr && !self.ts.is_lossless();
        let image = if to_rgb {
            decode_frame(TransferSyntax::ExplicitVrLittleEndian, &data, shape)
        } else if allocated == 8 {
            Image::from_samples(
                shape.width,
                shape.height,
                shape.bits_stored,
                shape.color,
                data.iter().map(|&b| u16::from(b)).collect(),
            )
        } else {
            let max = crate::max_value(shape.bits_stored);
            Image::from_samples(
                shape.width,
                shape.height,
                shape.bits_stored,
                shape.color,
                data.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&p| u16::from_le_bytes(p) & max)
                    .collect(),
            )
        }
        .map_err(encode_err)?;
        let encoded = encode_frame(self.ts, &image).map_err(encode_err)?;
        dst.extend_from_slice(&encoded);
        let mut ops = Vec::new();
        let photometric = encoded_photometric.or(to_rgb.then_some("RGB"));
        if let Some(photometric) = photometric {
            ops.push(AttributeOp::new(
                Tag(0x0028, 0x0004),
                AttributeAction::SetStr(photometric.into()),
            ));
        }
        if !self.ts.is_lossless() {
            ops.push(AttributeOp::new(
                Tag(0x0028, 0x2110),
                AttributeAction::SetStr("01".into()),
            ));
        }
        Ok(ops)
    }
}
