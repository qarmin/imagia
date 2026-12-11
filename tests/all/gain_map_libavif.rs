//! `decode_gain_map` on AVIF files made by `avifgainmaputil combine` (libavif); skipped without the tool.
#![cfg(all(feature = "avif", feature = "png"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;
use std::process::Command;

use imgalifier::{ColorType, Encode, Image, decode, decode_gain_map};

fn srgb_to_linear(v: u16) -> f32 {
    let v = f32::from(v) / 255.0;
    if v > 0.04045 {
        ((v + 0.055) / 1.055).powf(2.4)
    } else {
        v / 12.92
    }
}

#[test]
fn libavif_gain_map_files_decode_to_the_alternate_picture() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/gain_map_libavif");
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = (64u32, 48u32);
    let (mut sdr, mut alt) = (Vec::new(), Vec::new());
    for y in 0..h {
        for x in 0..w {
            let base = [40 + 170 * x / w, 60 + 100 * y / h, 90 + 60 * x / w];
            let gain = 1.0 + 1.5 * x as f32 / w as f32;
            sdr.extend(base.map(|v| v as u8));
            alt.extend(base.map(|v| (v as f32 * gain).min(255.0) as u8));
        }
    }
    let sdr = Image::from_u8(w, h, ColorType::Rgb, sdr).unwrap();
    let alt = Image::from_u8(w, h, ColorType::Rgb, alt).unwrap();
    let (sdr_path, alt_path, avif) = (dir.join("sdr.png"), dir.join("alt.png"), dir.join("out.avif"));
    std::fs::write(&sdr_path, sdr.encode(Encode::Png).unwrap()).unwrap();
    std::fs::write(&alt_path, alt.encode(Encode::Png).unwrap()).unwrap();
    let Ok(run) = Command::new("avifgainmaputil")
        .arg("combine")
        .args([&sdr_path, &alt_path, &avif])
        .args(["-q", "90", "--qgain-map", "90"])
        .output()
    else {
        eprintln!("avifgainmaputil not installed, skipped");
        return;
    };
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));

    let map = decode_gain_map(&std::fs::read(&avif).unwrap()).unwrap();
    assert_eq!((map.base.width(), map.base.height()), (w, h));
    assert_eq!(map.metadata.gamma, [1.0; 3]);
    assert_eq!(map.metadata.offset_sdr, [1.0 / 64.0; 3]);
    assert!(!map.metadata.base_is_hdr);
    // The green channel is never clipped; its largest linear ratio (the right edge, 2.5x in sRGB) is about 2^2.75.
    let metadata = &map.metadata;
    assert!((metadata.max_log2[1] - 2.75).abs() < 0.15, "{:?}", metadata.max_log2);
    assert!(
        metadata.min_log2.iter().all(|v| v.abs() < 0.1),
        "{:?}",
        metadata.min_log2
    );

    let hdr = map.to_hdr(1.0).unwrap();
    let alt_samples = decode(&std::fs::read(&alt_path).unwrap()).unwrap().samples_u16();
    let errors: Vec<f32> = hdr
        .data()
        .iter()
        .zip(&alt_samples)
        .map(|(&a, &b)| (a - srgb_to_linear(b)).abs())
        .collect();
    let worst = errors.iter().copied().fold(0.0, f32::max);
    let mean = errors.iter().sum::<f32>() / errors.len() as f32;
    assert!(worst < 0.1 && mean < 0.02, "worst {worst} mean {mean}");
}
