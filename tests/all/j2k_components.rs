//! `decode_jpeg2000_components`: reduced resolutions match `opj_decompress -r` (the references are its output), the
//! colour space and alpha follow the JP2 boxes, and palettes can stay as indices.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use imagia::{Jpeg2000Colour, Jpeg2000Request, decode, decode_jpeg2000_components};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn corpus(name: &str) -> Vec<u8> {
    std::fs::read(root().join(format!("corpus/jpeg2000/src00-61x37-{name}"))).unwrap()
}

fn interleaved(planes: &[Vec<u16>]) -> Vec<u8> {
    (0..planes[0].len())
        .flat_map(|i| planes.iter().map(move |p| u8::try_from(p[i]).unwrap()))
        .collect()
}

/// Decodes `name` without `reduce` levels and compares it with the `opj_decompress` output, allowing `tolerance` levels.
fn check_reduced(name: &str, reduce: u32, tolerance: u8) {
    let (w, h) = (61u32.div_ceil(1 << reduce), 37u32.div_ceil(1 << reduce));
    let request = Jpeg2000Request {
        fit: Some((61 >> reduce, 37 >> reduce)),
        ..Jpeg2000Request::default()
    };
    let image = decode_jpeg2000_components(&corpus(&format!("{name}.j2k")), request).unwrap();
    assert_eq!(
        (image.width, image.height, image.precision),
        (w, h, 8),
        "{name} r{reduce}"
    );
    let ext = if image.planes.len() == 1 { "gray" } else { "rgb" };
    let expected = std::fs::read(root().join(format!("data/j2k_reduce/{name}-r{reduce}-{w}x{h}.{ext}"))).unwrap();
    let got = interleaved(&image.planes);
    assert_eq!(got.len(), expected.len(), "{name} r{reduce}");
    let worst = got.iter().zip(&expected).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    assert!(worst <= tolerance, "{name} r{reduce}: {worst} levels off");
}

#[test]
fn reduced_lossless_streams_match_openjpeg_exactly() {
    for name in ["gray-lossless", "opj-rgb-lossless-rpcl", "opj-cprl-tiles-parts"] {
        for reduce in [1, 2] {
            check_reduced(name, reduce, 0);
        }
    }
}

#[test]
fn reduced_lossy_streams_match_openjpeg_within_a_level() {
    for name in ["opj-irreversible-q40", "opj-lossy-r50-mct"] {
        for reduce in [1, 2] {
            check_reduced(name, reduce, 1);
        }
    }
}

#[test]
fn a_fit_larger_than_the_image_decodes_it_whole() {
    let bytes = corpus("opj-rgb-lossless-rpcl.j2k");
    let request = Jpeg2000Request {
        fit: Some((1000, 1000)),
        ..Jpeg2000Request::default()
    };
    let image = decode_jpeg2000_components(&bytes, request).unwrap();
    assert_eq!((image.width, image.height), (61, 37));
    assert_eq!(interleaved(&image.planes), decode(&bytes).unwrap().as_u8().unwrap());
}

#[test]
fn colour_and_alpha_follow_the_boxes() {
    let cases = [
        ("gray-lossless.j2k", Jpeg2000Colour::Gray, false),
        ("opj-rgb-lossless-rpcl.j2k", Jpeg2000Colour::Rgb, false),
        ("rgba-lossless.jp2", Jpeg2000Colour::Rgb, true),
        ("opj-jp2-icc-profile.jp2", Jpeg2000Colour::Rgb, false),
    ];
    for (name, colour, alpha) in cases {
        let bytes = corpus(name);
        let image = decode_jpeg2000_components(&bytes, Jpeg2000Request::default()).unwrap();
        assert_eq!((image.colour, image.has_alpha), (colour, alpha), "{name}");
        assert_eq!(image.planes.len(), colour.channels() + usize::from(alpha), "{name}");
        assert_eq!(
            interleaved(&image.planes),
            decode(&bytes).unwrap().as_u8().unwrap(),
            "{name}"
        );
    }
}

#[test]
fn subsampled_chroma_of_a_bare_codestream_is_converted_like_decode() {
    let bytes = corpus("opj-subsampled-420.j2k");
    let image = decode_jpeg2000_components(&bytes, Jpeg2000Request::default()).unwrap();
    assert_eq!(image.colour, Jpeg2000Colour::Rgb);
    assert_eq!(interleaved(&image.planes), decode(&bytes).unwrap().as_u8().unwrap());
}

#[test]
fn the_expected_channel_count_decides_for_a_bare_codestream() {
    let bytes = corpus("opj-rgb-lossless-rpcl.j2k");
    let gray_alpha = Jpeg2000Request {
        colour_channels: Some(2),
        ..Jpeg2000Request::default()
    };
    let image = decode_jpeg2000_components(&bytes, gray_alpha).unwrap();
    assert_eq!((image.colour, image.has_alpha), (Jpeg2000Colour::Other(2), true));
    let subsampled = corpus("opj-subsampled-420.j2k");
    let rgb = Jpeg2000Request {
        colour_channels: Some(3),
        ..Jpeg2000Request::default()
    };
    let stored = decode_jpeg2000_components(&subsampled, rgb).unwrap();
    let converted = decode_jpeg2000_components(&subsampled, Jpeg2000Request::default()).unwrap();
    assert_eq!((stored.colour, stored.has_alpha), (Jpeg2000Colour::Rgb, false));
    assert_ne!(
        stored.planes, converted.planes,
        "a stated colour space is taken as stored"
    );
}

fn jp2_box(kind: [u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = u32::try_from(body.len() + 8).unwrap().to_be_bytes().to_vec();
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out
}

/// The gray codestream wrapped in a JP2 whose palette maps index `i` to (i, 255 - i, i / 2).
fn paletted() -> (Vec<u8>, Vec<u8>) {
    let stream = corpus("gray-lossless.j2k");
    let mut pclr = vec![1, 0, 3, 7, 7, 7];
    for i in 0..=255u8 {
        pclr.extend_from_slice(&[i, 255 - i, i / 2]);
    }
    let cmap = [0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 1, 2];
    let mut ihdr = 37u32.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&61u32.to_be_bytes());
    ihdr.extend_from_slice(&[0, 1, 7, 7, 0, 0]);
    let header = [
        jp2_box(*b"ihdr", &ihdr),
        jp2_box(*b"colr", &[1, 0, 0, 0, 0, 0, 16]),
        jp2_box(*b"pclr", &pclr),
        jp2_box(*b"cmap", &cmap),
    ]
    .concat();
    let file = [
        jp2_box(*b"jP  ", &[0x0D, 0x0A, 0x87, 0x0A]),
        jp2_box(*b"ftyp", b"jp2 \0\0\0\0jp2 "),
        jp2_box(*b"jp2h", &header),
        jp2_box(*b"jp2c", &stream),
    ]
    .concat();
    (file, stream)
}

#[test]
fn a_palette_is_mapped_or_left_as_indices() {
    let (file, stream) = paletted();
    let gray = decode(&stream).unwrap().as_u8().unwrap().to_vec();
    let mapped = decode_jpeg2000_components(&file, Jpeg2000Request::default()).unwrap();
    assert_eq!(
        (mapped.colour, mapped.has_alpha, mapped.precision),
        (Jpeg2000Colour::Rgb, false, 8)
    );
    let expected: Vec<u8> = gray.iter().flat_map(|&i| [i, 255 - i, i / 2]).collect();
    assert_eq!(interleaved(&mapped.planes), expected);
    let indices = Jpeg2000Request {
        resolve_palette: false,
        ..Jpeg2000Request::default()
    };
    let left = decode_jpeg2000_components(&file, indices).unwrap();
    assert_eq!(
        (left.colour, left.has_alpha, left.planes.len()),
        (Jpeg2000Colour::Gray, false, 1)
    );
    assert_eq!(interleaved(&left.planes), gray);
}
