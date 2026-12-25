//! `Decode::strict` for QOI, PNM and bare JPEG 2000 codestreams: every committed file passes untouched, damage is reported.
#![cfg(all(
    feature = "qoi",
    feature = "jpeg2000",
    feature = "pnm",
    feature = "psd",
    feature = "tga"
))]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::Decode;

fn corpus(dir: &str, extension: &str) -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus").join(dir);
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == extension) {
            out.push((path.display().to_string(), std::fs::read(&path).unwrap()));
        }
    }
    assert!(!out.is_empty(), "{dir}");
    out
}

fn strict_ok(bytes: &[u8]) -> bool {
    Decode::new(bytes).strict(true).run().is_ok()
}

fn check(dir: &str, extension: &str, only_codestreams: bool) {
    let mut checked = 0;
    for (name, bytes) in corpus(dir, extension) {
        if only_codestreams && !bytes.starts_with(&[0xFF, 0x4F]) {
            continue;
        }
        assert!(strict_ok(&bytes), "{name}");
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(!strict_ok(&longer), "{name} with a trailing byte");
        let shorter = &bytes[..bytes.len() - 1];
        assert!(!strict_ok(shorter), "{name} without the last byte");
        checked += 1;
    }
    assert!(checked >= 2, "{dir}: {checked}");
}

#[test]
fn qoi_end_marker_is_checked() {
    check("qoi", "qoi", false);
}

#[test]
fn jpeg2000_codestream_eoc_is_checked() {
    check("jpeg2000", "j2k", true);
}

#[test]
fn psd_image_data_size_is_checked() {
    check("psd", "psd", false);
}

#[test]
fn tga_pixel_data_and_footer_are_checked() {
    check("tga", "tga", false);
}

#[test]
fn pnm_raster_size_is_checked() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/pnm");
    let mut checked = 0;
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        if Decode::new(&bytes).run().is_err() {
            continue;
        }
        let name = path.display().to_string();
        assert!(strict_ok(&bytes), "{name}");
        let ascii = bytes.starts_with(b"P1") || bytes.starts_with(b"P2") || bytes.starts_with(b"P3");
        let mut longer = bytes.clone();
        longer.extend_from_slice(if ascii { b" 1 " } else { b"\0" });
        assert!(!strict_ok(&longer), "{name} with extra data");
        if !ascii {
            assert!(!strict_ok(&bytes[..bytes.len() - 1]), "{name} without the last byte");
        }
        checked += 1;
    }
    assert!(checked >= 10, "{checked}");
}

#[cfg(feature = "dds")]
#[test]
fn dds_size_is_checked() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/dds");
    let mut checked = 0;
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        if Decode::new(&bytes).run().is_err() {
            continue;
        }
        let name = path.display();
        assert!(strict_ok(&bytes), "{name}");
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(!strict_ok(&longer), "{name} with a trailing byte");
        assert!(!strict_ok(&bytes[..bytes.len() - 1]), "{name} without the last byte");
        checked += 1;
    }
    assert!(checked >= 10, "{checked}");
}

#[cfg(feature = "dpx")]
#[test]
fn dpx_size_field_is_checked() {
    let mut cut = 0;
    for (name, bytes) in corpus("dpx", "dpx") {
        assert!(strict_ok(&bytes), "{name}");
        let big = bytes.starts_with(b"SDPX");
        let field = if big {
            u32::from_be_bytes(bytes[16..20].try_into().unwrap())
        } else {
            u32::from_le_bytes(bytes[16..20].try_into().unwrap())
        };
        if field as usize == bytes.len() {
            assert!(!strict_ok(&bytes[..bytes.len() - 1]), "{name} without the last byte");
            cut += 1;
        }
    }
    assert!(cut >= 4, "{cut}");
}

/// `ImageMagick` states the size of three samples per pixel in gray files.
#[cfg(feature = "dpx")]
#[test]
fn a_dpx_size_field_that_is_too_large_does_not_matter_when_every_row_is_there() {
    let samples = (0..7 * 5).map(|i| i * 100).collect();
    let image = imagia::Image::from_u16(7, 5, 12, imagia::ColorType::Gray, samples).unwrap();
    let mut bytes = image.encode(imagia::Encode::Dpx).unwrap();
    let stated = bytes.len() as u32 + 7 * 5;
    bytes[16..20].copy_from_slice(&stated.to_be_bytes());
    assert!(strict_ok(&bytes));
    assert!(!strict_ok(&bytes[..bytes.len() - 1]));
    let partial = imagia::Decode::new(&bytes).partial(true).run().unwrap();
    assert_eq!(partial, image);
}

#[cfg(feature = "hdr")]
#[test]
fn hdr_trailing_data_is_checked() {
    for (name, bytes) in corpus("hdr", "hdr") {
        assert!(strict_ok(&bytes), "{name}");
        let mut longer = bytes;
        longer.push(0);
        assert!(!strict_ok(&longer), "{name} with a trailing byte");
    }
}

#[cfg(feature = "exr")]
#[test]
fn exr_chunks_of_all_parts_are_checked() {
    check("exr", "exr", false);
}

#[cfg(feature = "htj2k")]
#[test]
fn htj2k_codestream_eoc_is_checked() {
    check("htj2k", "j2c", true);
}

/// The animations among the files need all frames, although only the first one is decoded.
#[cfg(feature = "jxl")]
#[test]
fn jpeg_xl_frames_are_checked() {
    check("jxl", "jxl", false);
}

#[cfg(feature = "icns")]
#[test]
fn icns_lengths_are_checked() {
    for (name, bytes) in corpus("icns", "icns") {
        assert!(strict_ok(&bytes), "{name}");
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(!strict_ok(&longer), "{name} with a trailing byte");
        assert!(!strict_ok(&bytes[..bytes.len() - 1]), "{name} without the last byte");
    }
}

#[cfg(feature = "ico")]
#[test]
fn ico_image_extents_are_checked() {
    let mut files = corpus("ico", "ico");
    files.extend(corpus("ico", "cur"));
    for (name, bytes) in files {
        assert!(strict_ok(&bytes), "{name}");
        assert!(!strict_ok(&bytes[..bytes.len() - 1]), "{name} without the last byte");
    }
}

#[test]
fn qoi_data_after_the_last_pixel_is_reported() {
    for (name, mut bytes) in corpus("qoi", "qoi") {
        let whole = Decode::new(&bytes).run().unwrap();
        // one more pixel in front of the end marker
        bytes.insert(bytes.len() - 8, 0xC0);
        assert!(!strict_ok(&bytes), "{name}");
        assert_eq!(Decode::new(&bytes).run().unwrap(), whole, "{name}");
    }
}
