//! `dicom::decode_frame` with what the DICOM header adds to the codestream: Photometric Interpretation of RGB JPEG
//! and `YBR_FULL` lossless frames, signed JPEG 2000 components, the uncompressed and deflated encapsulated syntaxes.
//! Checked against pydicom (pylibjpeg-libjpeg, -openjpeg, -rle) on its test files by a script, these tests keep the
//! rules.
#![cfg(all(
    feature = "jpeg",
    feature = "jpeg-lossless",
    feature = "jpeg-ls",
    feature = "jpeg2000",
    feature = "rle"
))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use imagia::{
    ColorType, Encode, Image,
    dicom::{FrameShape, Photometric, TransferSyntax, decode_frame},
};

fn picture(w: u32, h: u32, bits: u8, color: ColorType) -> Image {
    let max = u32::from(imagia::max_value(bits));
    let samples = (0..w * h * color.channels() as u32)
        .map(|i| ((i.wrapping_mul(2654435761) >> 7) % (max + 1)) as u16)
        .collect();
    Image::from_samples(w, h, bits, color, samples).unwrap()
}

fn shape(image: &Image, photometric: Photometric) -> FrameShape {
    FrameShape {
        photometric,
        ..FrameShape::new(image.width(), image.height(), image.bits(), image.color())
    }
}

/// Removes every `APPn` segment (JFIF, Adobe) of a JPEG stream.
fn strip_app(jpeg: &[u8]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    let mut at = 2;
    while (0xE0..=0xEF).contains(&jpeg[at + 1]) {
        at += 2 + usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
    }
    out.extend_from_slice(&jpeg[at..]);
    out
}

#[test]
fn rgb_jpeg_without_markers_is_not_colour_converted() {
    let image = picture(24, 16, 8, ColorType::Rgb);
    let stream = strip_app(&image.encode(Encode::JPEG_DEFAULT).unwrap());
    let ybr = decode_frame(
        TransferSyntax::JpegBaseline,
        &stream,
        shape(&image, Photometric::YbrFull422),
    )
    .unwrap();
    let raw = decode_frame(TransferSyntax::JpegBaseline, &stream, shape(&image, Photometric::Rgb)).unwrap();
    // The RGB-labelled frame keeps the coded components: converting them as YCbCr gives the YBR-labelled result.
    let converted = decode_frame(
        TransferSyntax::ExplicitVrLittleEndian,
        &raw.to_le_bytes(),
        shape(&image, Photometric::YbrFull),
    )
    .unwrap();
    assert_ne!(raw, ybr);
    for (a, b) in converted.samples_u16().iter().zip(ybr.samples_u16()) {
        assert!(a.abs_diff(b) <= 2, "{a} vs {b}");
    }
}

#[test]
fn ybr_full_lossless_frames_come_out_as_rgb() {
    let gray = picture(9, 7, 12, ColorType::Gray).samples_u16();
    let ycc: Vec<u16> = gray.iter().flat_map(|&y| [y, 2048, 2048]).collect();
    let image = Image::from_samples(9, 7, 12, ColorType::Rgb, ycc).unwrap();
    let expected: Vec<u16> = gray.iter().flat_map(|&y| [y, y, y]).collect();
    for ts in [
        TransferSyntax::JpegLosslessSv1,
        TransferSyntax::JpegLsLossless,
        TransferSyntax::RleLossless,
    ] {
        let stream = imagia::dicom::encode_frame(ts, &image).unwrap();
        for photometric in [Photometric::YbrFull, Photometric::YbrFull422] {
            let rgb = decode_frame(ts, &stream, shape(&image, photometric)).unwrap();
            assert_eq!(rgb.samples_u16(), expected, "{ts:?} {photometric:?}");
        }
    }
}

#[test]
fn signed_jpeg2000_comes_out_as_twos_complement() {
    let image = picture(16, 12, 12, ColorType::Gray);
    let mut stream = image.encode(Encode::JPEG2000_DEFAULT).unwrap();
    let siz = stream.windows(2).position(|w| w == [0xFF, 0x51]).unwrap();
    stream[siz + 40] |= 0x80;
    let signed = decode_frame(
        TransferSyntax::Jpeg2000Lossless,
        &stream,
        shape(&image, Photometric::Monochrome2),
    )
    .unwrap();
    let expected: Vec<u16> = image
        .samples_u16()
        .iter()
        .map(|&v| v.wrapping_sub(2048) & 0xFFF)
        .collect();
    assert_eq!(signed.bits(), 12);
    assert_eq!(signed.samples_u16(), expected);
}

#[test]
fn encapsulated_uncompressed_and_retired_jpeg_syntaxes() {
    let image = picture(5, 3, 16, ColorType::Gray);
    let frame = decode_frame(
        TransferSyntax::EncapsulatedUncompressed,
        &image.to_le_bytes(),
        shape(&image, Photometric::Monochrome2),
    )
    .unwrap();
    assert_eq!(frame, image);
    for (uid, lossless) in [("1.2.840.10008.1.2.4.55", false), ("1.2.840.10008.1.2.4.66", true)] {
        let ts = TransferSyntax::from_uid(uid).unwrap();
        assert_eq!(ts.uid(), uid);
        assert_eq!(ts.is_lossless(), lossless);
        assert!(ts.is_encapsulated());
    }
}

#[test]
fn rle_segments_follow_bits_allocated() {
    let eight = picture(7, 5, 8, ColorType::Rgb);
    let words = Image::from_samples(7, 5, 16, ColorType::Rgb, eight.samples_u16()).unwrap();
    let stream = words.encode(Encode::Rle).unwrap();
    let frame = decode_frame(TransferSyntax::RleLossless, &stream, shape(&eight, Photometric::Rgb)).unwrap();
    assert_eq!(frame, eight);
}

/// pydicom's `JPEG-lossy.dcm` has Se = 0 in the scan header of its sequential 12-bit frame; libjpeg ignores it.
#[test]
fn sequential_scan_band_fields_are_ignored() {
    let image = picture(24, 16, 12, ColorType::Gray);
    let how = Encode::Jpeg12 {
        quality: 90,
        subsampling: imagia::Subsampling::S444,
    };
    let stream = image.encode(how).unwrap();
    let mut patched = stream.clone();
    let sos = patched.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    let n = usize::from(patched[sos + 4]);
    patched[sos + 5 + 2 * n + 1] = 0;
    let shape = shape(&image, Photometric::Monochrome2);
    let expected = decode_frame(TransferSyntax::JpegExtended, &stream, shape).unwrap();
    assert_eq!(
        decode_frame(TransferSyntax::JpegExtended, &patched, shape).unwrap(),
        expected
    );
}

fn element(group: u16, element: u16, vr: [u8; 2], value: &[u8]) -> Vec<u8> {
    let mut out = [group.to_le_bytes(), element.to_le_bytes()].concat();
    out.extend_from_slice(&vr);
    if &vr == b"OB" {
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    } else {
        out.extend_from_slice(&(value.len() as u16).to_le_bytes());
    }
    out.extend_from_slice(value);
    out
}

/// A native explicit VR little endian 8-bit colour file with `frame` as its pixel data.
fn dicom_file(photometric: &str, w: u16, h: u16, frame: &[u8]) -> Vec<u8> {
    let uid = |s: &str| format!("{s}\0").into_bytes();
    let mut meta = element(2, 2, *b"UI", &uid("1.2.840.10008.5.1.4.1.1.7"));
    meta.extend(element(2, 3, *b"UI", &uid("1.2.3.4")));
    meta.extend(element(2, 0x10, *b"UI", &uid("1.2.840.10008.1.2.1")));
    let mut file = vec![0u8; 128];
    file.extend_from_slice(b"DICM");
    file.extend(element(2, 0, *b"UL", &(meta.len() as u32).to_le_bytes()));
    file.extend(meta);
    file.extend(element(8, 0x16, *b"UI", &uid("1.2.840.10008.5.1.4.1.1.7")));
    file.extend(element(8, 0x18, *b"UI", &uid("1.2.3.4")));
    let us = |v: u16| v.to_le_bytes();
    file.extend(element(0x28, 2, *b"US", &us(3)));
    let mut photo = photometric.as_bytes().to_vec();
    photo.resize(photo.len().next_multiple_of(2), b' ');
    file.extend(element(0x28, 4, *b"CS", &photo));
    file.extend(element(0x28, 6, *b"US", &us(0)));
    file.extend(element(0x28, 8, *b"IS", b"1 "));
    file.extend(element(0x28, 0x10, *b"US", &us(h)));
    file.extend(element(0x28, 0x11, *b"US", &us(w)));
    for (tag, value) in [(0x100, 8), (0x101, 8), (0x102, 7), (0x103, 0)] {
        file.extend(element(0x28, tag, *b"US", &us(value)));
    }
    file.extend(element(0x7FE0, 0x10, *b"OB", frame));
    file
}

#[test]
fn subsampled_ybr_422_frames_match_dcmtk() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/dicom_frames");
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = (8u16, 4u16);
    let frame: Vec<u8> = (0..u32::from(w) * u32::from(h) * 2)
        .map(|i| 16 + (i.wrapping_mul(2654435761) >> 9) as u8 % 220)
        .collect();
    for (name, photometric) in [
        ("YBR_FULL_422", Photometric::YbrFull422),
        ("YBR_PARTIAL_422", Photometric::YbrPartial422),
    ] {
        let path = dir.join(format!("{name}.dcm"));
        let out = dir.join(format!("{name}.ppm"));
        std::fs::write(&path, dicom_file(name, w, h, &frame)).unwrap();
        let Ok(run) = crate::external::command("dcm2pnm")
            .arg("+op")
            .arg(&path)
            .arg(&out)
            .output()
        else {
            eprintln!("dcm2pnm not installed, skipped");
            return;
        };
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        let ppm = std::fs::read(&out).unwrap();
        let reference = &ppm[ppm.len() - frame.len() / 2 * 3..];
        let shape = FrameShape {
            photometric,
            ..FrameShape::new(u32::from(w), u32::from(h), 8, ColorType::Rgb)
        };
        let ours = decode_frame(TransferSyntax::ExplicitVrLittleEndian, &frame, shape)
            .unwrap()
            .to_le_bytes();
        let worst = reference.iter().zip(&ours).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
        assert!(worst <= 3, "{name}: dcmtk and we differ by {worst}");
    }
}
