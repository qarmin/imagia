//! `dicom_rs::Adapter` through the dicom-rs `PixelDataReader`/`PixelDataWriter` traits on an in-memory object.
#![allow(clippy::unwrap_used)]

use std::borrow::Cow;

use dicom_encoding::adapters::{EncodeOptions, PixelDataObject, PixelDataReader, PixelDataWriter, RawPixelData};
use imagia::{
    ColorType, Encode, Image,
    dicom::{RetiredJpeg, TransferSyntax},
    dicom_rs::Adapter,
};

struct Object {
    ts: TransferSyntax,
    image: Image,
    bits_allocated: u16,
    photometric: String,
    frame: Vec<u8>,
}

impl Object {
    fn native(image: &Image) -> Self {
        let bits_allocated = if image.bits() <= 8 { 8 } else { 16 };
        let frame = match bits_allocated {
            8 => image.samples_u16().into_iter().map(|s| s as u8).collect(),
            _ => image.samples_u16().into_iter().flat_map(u16::to_le_bytes).collect(),
        };
        let photometric = if image.color() == ColorType::Rgb {
            "RGB"
        } else {
            "MONOCHROME2"
        };
        Self {
            ts: TransferSyntax::ExplicitVrLittleEndian,
            image: image.clone(),
            bits_allocated,
            photometric: photometric.into(),
            frame,
        }
    }
}

impl PixelDataObject for Object {
    fn transfer_syntax_uid(&self) -> &str {
        self.ts.uid()
    }

    fn rows(&self) -> Option<u16> {
        u16::try_from(self.image.height()).ok()
    }

    fn cols(&self) -> Option<u16> {
        u16::try_from(self.image.width()).ok()
    }

    fn samples_per_pixel(&self) -> Option<u16> {
        Some(self.image.color().channels() as u16)
    }

    fn bits_allocated(&self) -> Option<u16> {
        Some(self.bits_allocated)
    }

    fn bits_stored(&self) -> Option<u16> {
        Some(u16::from(self.image.bits()))
    }

    fn photometric_interpretation(&self) -> Option<&str> {
        Some(&self.photometric)
    }

    fn number_of_frames(&self) -> Option<u32> {
        Some(1)
    }

    fn number_of_fragments(&self) -> Option<u32> {
        self.ts.is_encapsulated().then_some(1)
    }

    fn fragment(&self, fragment: usize) -> Option<Cow<'_, [u8]>> {
        (fragment == 0).then_some(Cow::Borrowed(self.frame.as_slice()))
    }

    fn offset_table(&self) -> Option<Cow<'_, [u32]>> {
        None
    }

    fn raw_pixel_data(&self) -> Option<RawPixelData> {
        None
    }

    fn frame_pixel_data(&self, frame: u32) -> Option<Cow<'_, [u8]>> {
        self.fragment(frame as usize)
    }
}

fn picture(w: u32, h: u32, bits: u8, color: ColorType) -> Image {
    let max = u32::from(imagia::max_value(bits));
    let samples = (0..w * h * color.channels() as u32)
        .map(|i| {
            let (x, y) = (i % (w * 3), i / (w * 3));
            let v = x * 3 + y * 5 + (i.wrapping_mul(2654435761) >> 28);
            (v * max / (w * 9 + h * 5 + 15)) as u16
        })
        .collect();
    Image::from_samples(w, h, bits, color, samples).unwrap()
}

fn every_syntax() -> Vec<TransferSyntax> {
    TransferSyntax::ALL
        .into_iter()
        .chain(RetiredJpeg::ALL.map(TransferSyntax::JpegRetired))
        .collect()
}

#[test]
fn for_uid_covers_every_encapsulated_syntax() {
    for ts in every_syntax() {
        for uid in [ts.uid().to_owned(), format!("{}\0", ts.uid()), format!("{} ", ts.uid())] {
            let adapter = Adapter::for_uid(&uid);
            assert_eq!(adapter.map(|a| a.ts), ts.is_encapsulated().then_some(ts), "{uid:?}");
        }
    }
    for uid in [
        "",
        "1.2.840.10008.1.2.4.100",
        "1.2.840.10008.1.2.4.94",
        "1.2.840.10008.1.2.4.5",
    ] {
        assert!(Adapter::for_uid(uid).is_none(), "{uid}");
    }
}

/// Photometric Interpretation of the object once the changes an encoder asks for are made.
fn photometric_after(before: &str, ops: Vec<dicom_core::ops::AttributeOp>) -> String {
    let mut photometric = before.to_owned();
    for op in ops {
        if op.selector == dicom_core::Tag(0x0028, 0x0004).into()
            && let dicom_core::ops::AttributeAction::SetStr(s) = op.action
        {
            photometric = s.into_owned();
        }
    }
    photometric
}

/// Encodes through `PixelDataWriter`, applies the returned attribute changes the way dicom-rs would (only
/// Photometric Interpretation matters here) and decodes through `PixelDataReader`.
fn round_trip(ts: TransferSyntax, image: &Image) -> Vec<u8> {
    let adapter = Adapter::for_uid(ts.uid()).unwrap();
    let source = Object::native(image);
    let mut encoded = Vec::new();
    let ops = adapter
        .encode_frame(&source, 0, EncodeOptions::default(), &mut encoded)
        .unwrap_or_else(|e| panic!("{ts:?} {:?}: {e}", image.color()));
    let photometric = photometric_after(&source.photometric, ops);
    let object = Object {
        ts,
        frame: encoded,
        photometric,
        ..Object::native(image)
    };
    let mut native = Vec::new();
    adapter
        .decode_frame(&object, 0, &mut native)
        .unwrap_or_else(|e| panic!("{ts:?} {:?}: {e}", image.color()));
    native
}

#[test]
fn every_encodable_syntax_round_trips() {
    let mut checked = 0;
    let raw_frames = [
        TransferSyntax::EncapsulatedUncompressed,
        TransferSyntax::DeflatedImageFrame,
    ];
    for ts in every_syntax()
        .into_iter()
        .filter(|ts| ts.encoding().is_some() || raw_frames.contains(ts))
    {
        for (bits, color) in [
            (8, ColorType::Gray),
            (12, ColorType::Gray),
            (16, ColorType::Gray),
            (8, ColorType::Rgb),
        ] {
            if (ts == TransferSyntax::JpegBaseline && bits > 8) || (ts == TransferSyntax::JpegExtended && bits == 16) {
                continue;
            }
            let image = picture(37, 21, bits, color);
            let native = round_trip(ts, &image);
            let expected = Object::native(&image).frame;
            assert_eq!(native.len(), expected.len(), "{ts:?} {bits} {color:?}");
            if ts.is_lossless() {
                assert!(native == expected, "{ts:?} {bits} {color:?}");
            } else {
                let samples = |b: &[u8]| -> Vec<u16> {
                    if bits <= 8 {
                        b.iter().map(|&v| u16::from(v)).collect()
                    } else {
                        b.as_chunks::<2>().0.iter().map(|&p| u16::from_le_bytes(p)).collect()
                    }
                };
                let worst = samples(&native)
                    .iter()
                    .zip(samples(&expected))
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap();
                let limit = 40 << (bits - 8);
                assert!(worst <= limit, "{ts:?} {bits} {color:?}: {worst}");
            }
            checked += 1;
        }
    }
    assert!(checked >= 30, "{checked}");
}

#[test]
fn ybr_frames_keep_their_colours_in_lossy_syntaxes() {
    // pure red in YBR_FULL
    let red = [76u8, 85, 255];
    let source = Object {
        photometric: "YBR_FULL".into(),
        frame: red.repeat(16 * 16),
        ..Object::native(&Image::from_u8(16, 16, ColorType::Rgb, red.repeat(16 * 16)).unwrap())
    };
    for ts in every_syntax().into_iter().filter(|ts| ts.encoding().is_some()) {
        let adapter = Adapter::for_uid(ts.uid()).unwrap();
        let mut encoded = Vec::new();
        let ops = adapter.encode_frame(&source, 0, EncodeOptions::default(), &mut encoded);
        let Ok(ops) = ops else {
            assert!(ts.is_lossless(), "{ts:?}");
            continue;
        };
        let object = Object {
            ts,
            photometric: photometric_after(&source.photometric, ops),
            frame: encoded,
            ..Object::native(&source.image)
        };
        let mut native = Vec::new();
        adapter.decode_frame(&object, 0, &mut native).unwrap();
        let worst = native
            .iter()
            .zip([255u8, 0, 0].iter().cycle())
            .map(|(a, b)| a.abs_diff(*b))
            .max();
        assert!(worst.unwrap() < 12, "{ts:?} {:?}", &native[..3]);
    }
}

#[test]
fn decode_only_syntaxes_read_streams_of_their_process() {
    let gray = picture(19, 11, 8, ColorType::Gray);
    let expected = Object::native(&gray).frame;
    let lossless = gray.encode(Encode::JPEG_LOSSLESS_SV1).unwrap();
    let baseline = gray.encode(Encode::JPEG_DEFAULT).unwrap();
    let cases = [
        (TransferSyntax::JpegRetired(RetiredJpeg::Lossless15), &lossless, true),
        (TransferSyntax::JpegExtended, &baseline, false),
        (
            TransferSyntax::JpegRetired(RetiredJpeg::Extended3And5),
            &baseline,
            false,
        ),
        (
            TransferSyntax::JpegRetired(RetiredJpeg::FullProgression10And12),
            &baseline,
            false,
        ),
        (TransferSyntax::EncapsulatedUncompressed, &expected, true),
    ];
    for (ts, frame, lossless) in cases {
        let object = Object {
            ts,
            frame: frame.clone(),
            ..Object::native(&gray)
        };
        let mut native = Vec::new();
        Adapter::for_uid(ts.uid())
            .unwrap()
            .decode_frame(&object, 0, &mut native)
            .unwrap_or_else(|e| panic!("{ts:?}: {e}"));
        let worst = native.iter().zip(&expected).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert_eq!(native.len(), expected.len(), "{ts:?}");
        assert!(worst <= if lossless { 0 } else { 40 }, "{ts:?}: {worst}");
    }
}
