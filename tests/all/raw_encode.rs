//! DNG files written by `Encode::Dng` read back by the raw decoder.

#![cfg(feature = "raw")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use imgalifier::{ColorType, Encode, Format, Image};

#[test]
fn flat_gray_dng_decodes_to_a_similar_gray() {
    let (w, h) = (32u32, 24u32);
    let image = Image::from_u8(w, h, ColorType::Rgb, vec![128; (w * h * 3) as usize]).unwrap();
    let bytes = image.encode(Encode::Dng).unwrap();
    assert_eq!(Format::detect(&bytes), Some(Format::Raw));
    let back = imgalifier::decode(&bytes).unwrap();
    assert!(back.width() <= w && back.height() <= h && back.width() >= w - 16);
    let samples = back.samples_u16();
    let mean = samples.iter().map(|&v| u64::from(v)).sum::<u64>() / samples.len() as u64;
    assert!(mean > 8000 && mean < 60000, "mean {mean}");
}

#[test]
fn raw_preview_and_orient_fall_back_to_developing_without_an_embedded_picture() {
    let image = Image::from_u8(32, 24, ColorType::Rgb, vec![90; 32 * 24 * 3]).unwrap();
    let bytes = image.encode(Encode::Dng).unwrap();
    let plain = imgalifier::decode(&bytes).unwrap();
    let with_options = imgalifier::Decode::new(&bytes)
        .raw_preview(true)
        .orient(true)
        .run()
        .unwrap();
    assert_eq!(plain, with_options);
}

#[test]
fn the_exif_of_a_tiff_based_raw_is_a_standalone_block_without_image_pointers() {
    let image = Image::from_u8(32, 24, ColorType::Rgb, vec![90; 32 * 24 * 3]).unwrap();
    let bytes = image.encode(Encode::Dng).unwrap();
    let exif = imgalifier::metadata(&bytes).unwrap().exif.unwrap();
    assert!(exif.len() < bytes.len());
    let parsed = imgalifier::read_exif(&bytes).unwrap().unwrap();
    assert_eq!(parsed.make().as_deref(), Some("imgalifier"));
    assert_eq!(parsed.model().as_deref(), Some("synthetic"));
    let ids: Vec<u16> = parsed.entries().iter().map(|e| e.tag.id).collect();
    assert!(ids.contains(&50706), "DNGVersion kept");
    assert!(!ids.iter().any(|id| [273, 279, 324, 325, 330].contains(id)), "{ids:?}");
}

#[test]
fn exiftool_reads_the_written_dng_without_warnings() {
    let image = Image::from_u8(32, 24, ColorType::Rgb, vec![90; 32 * 24 * 3]).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/dng_enc");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("exiftool.dng");
    std::fs::write(&path, image.encode(Encode::Dng).unwrap()).unwrap();
    let Ok(run) = std::process::Command::new("exiftool")
        .arg("-a")
        .arg("-G1")
        .arg(&path)
        .output()
    else {
        eprintln!("exiftool not installed, skipped");
        return;
    };
    let text = String::from_utf8_lossy(&run.stdout);
    assert!(!text.contains("Warning") && !text.contains("Error"), "{text}");
    for expected in [
        "DNG Version",
        "CFA Pattern",
        "White Level",
        "Color Matrix 1",
        "Photometric Interpretation",
    ] {
        assert!(text.contains(expected), "{expected} missing in\n{text}");
    }
}
