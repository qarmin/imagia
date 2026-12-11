//! `decode_jpeg_cmyk` returns the ink amounts the RGB conversion of `decode` starts from.
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

const FILES: [&str; 3] = [
    "src00-61x37-cmyk.jpg",
    "src00-61x37-magick-ycck.jpg",
    "src00-61x37-pillow-cmyk-adobe.jpg",
];

#[test]
fn ink_amounts_give_the_rgb_of_decode() {
    for name in FILES {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/corpus/jpeg")
            .join(name);
        let bytes = std::fs::read(path).unwrap();
        let (w, h, ink) = imgalifier::decode_jpeg_cmyk(&bytes).unwrap();
        let rgb = imgalifier::decode(&bytes).unwrap();
        assert_eq!((rgb.width(), rgb.height()), (w, h), "{name}");
        assert_eq!(ink.len(), (w * h * 4) as usize, "{name}");
        let expected: Vec<u8> = ink
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let light_k = 255 - u32::from(p[3]);
                [p[0], p[1], p[2]].map(|c| ((255 - u32::from(c)) * light_k / 255) as u8)
            })
            .collect();
        assert_eq!(rgb.as_u8().unwrap(), &expected[..], "{name}");
    }
}

#[test]
fn other_streams_are_refused() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg/src00-61x37-444-q90.jpg");
    imgalifier::decode_jpeg_cmyk(&std::fs::read(path).unwrap()).unwrap_err();
}

fn gradient(w: u32, h: u32) -> Vec<u8> {
    let mut ink = Vec::new();
    for y in 0..h {
        for x in 0..w {
            ink.extend_from_slice(&[
                (x * 255 / (w - 1)) as u8,
                (y * 255 / (h - 1)) as u8,
                ((x + y) * 255 / (w + h - 2)) as u8,
                ((x * 3 + y) % 64) as u8,
            ]);
        }
    }
    ink
}

#[test]
fn encoded_cmyk_and_ycck_read_back_close() {
    let (w, h) = (45, 29);
    let ink = gradient(w, h);
    for ycck in [false, true] {
        let jpeg = imgalifier::encode_jpeg_cmyk(w, h, &ink, 95, ycck).unwrap();
        let (rw, rh, back) = imgalifier::decode_jpeg_cmyk(&jpeg).unwrap();
        assert_eq!((rw, rh), (w, h));
        let sum: u64 = ink.iter().zip(&back).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = sum as f64 / ink.len() as f64;
        assert!(mean < 3.0, "ycck={ycck} mean error {mean}");
        let rgb = imgalifier::decode(&jpeg).unwrap();
        assert_eq!((rgb.width(), rgb.height()), (w, h));
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join(format!("cmyk_enc_ycck{}.jpg", u8::from(ycck))), &jpeg).unwrap();
    }
}

#[test]
fn cmyk_encoder_rejects_bad_input() {
    imgalifier::encode_jpeg_cmyk(4, 4, &[0; 10], 90, false).unwrap_err();
    imgalifier::encode_jpeg_cmyk(0, 4, &[], 90, false).unwrap_err();
}

#[test]
fn subsampled_ycck_reads_back_close_and_plain_cmyk_refuses_it() {
    use imgalifier::Subsampling;
    let (w, h) = (45, 29);
    let ink = gradient(w, h);
    for subsampling in [Subsampling::S422, Subsampling::S420] {
        let full = imgalifier::encode_jpeg_cmyk(w, h, &ink, 95, true).unwrap();
        let jpeg = imgalifier::encode_jpeg_cmyk_with(w, h, &ink, 95, true, subsampling).unwrap();
        assert!(jpeg.len() < full.len(), "{subsampling:?}");
        let (rw, rh, back) = imgalifier::decode_jpeg_cmyk(&jpeg).unwrap();
        assert_eq!((rw, rh), (w, h));
        let sum: u64 = ink.iter().zip(&back).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = sum as f64 / ink.len() as f64;
        assert!(mean < 6.0, "{subsampling:?} mean error {mean}");
        imgalifier::encode_jpeg_cmyk_with(w, h, &ink, 95, false, subsampling).unwrap_err();
    }
}

#[test]
fn twelve_bit_cmyk_and_ycck_read_back_close() {
    let (w, h) = (45, 29);
    let ink: Vec<u16> = gradient(w, h)
        .iter()
        .map(|&v| u16::from(v) * 16 + u16::from(v) / 16)
        .collect();
    for ycck in [false, true] {
        let jpeg = imgalifier::encode_jpeg_cmyk16(w, h, 12, &ink, 95, ycck).unwrap();
        let (rw, rh, bits, back) = imgalifier::decode_jpeg_cmyk16(&jpeg).unwrap();
        assert_eq!((rw, rh, bits), (w, h, 12));
        let sum: u64 = ink.iter().zip(&back).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = sum as f64 / ink.len() as f64;
        assert!(mean < 48.0, "ycck={ycck} mean error {mean}");
        imgalifier::decode_jpeg_cmyk(&jpeg).unwrap_err();
        let rgb = imgalifier::decode(&jpeg).unwrap();
        assert_eq!((rgb.width(), rgb.height()), (w, h));
    }
    let eight =
        imgalifier::encode_jpeg_cmyk16(w, h, 8, &ink.iter().map(|v| v >> 4).collect::<Vec<_>>(), 95, false).unwrap();
    assert_eq!(imgalifier::decode_jpeg_cmyk16(&eight).unwrap().2, 8);
    imgalifier::encode_jpeg_cmyk16(w, h, 10, &ink, 95, false).unwrap_err();
    imgalifier::encode_jpeg_cmyk16(w, h, 12, &vec![5000; ink.len()], 95, false).unwrap_err();
}

#[test]
fn cmyk_files_transform_losslessly_in_the_dct_domain() {
    use imgalifier::Subsampling;
    use imgalifier::ops::Orientation;
    let (w, h) = (64u32, 48u32);
    let ink = gradient(w, h);
    // orientation, transpose, flip_x, flip_y
    let ops = [
        (Orientation::FlipHorizontal, false, true, false),
        (Orientation::FlipVertical, false, false, true),
        (Orientation::Rotate180, false, true, true),
        (Orientation::Transpose, true, false, false),
        (Orientation::Rotate90, true, true, false),
        (Orientation::Transverse, true, true, true),
        (Orientation::Rotate270, true, false, true),
    ];
    for (ycck, subsampling) in [
        (false, Subsampling::S444),
        (true, Subsampling::S444),
        (true, Subsampling::S420),
    ] {
        let jpeg = imgalifier::encode_jpeg_cmyk_with(w, h, &ink, 95, ycck, subsampling).unwrap();
        let (_, _, source) = imgalifier::decode_jpeg_cmyk(&jpeg).unwrap();
        for (orientation, transpose, flip_x, flip_y) in ops {
            let moved = imgalifier::transform_jpeg(&jpeg, orientation).unwrap();
            let (nw, nh, back) = imgalifier::decode_jpeg_cmyk(&moved).unwrap();
            let (ew, eh) = if transpose { (h, w) } else { (w, h) };
            assert_eq!((nw, nh), (ew, eh), "{orientation:?}");
            let mut worst = 0u8;
            for ny in 0..eh {
                for nx in 0..ew {
                    let sx = if flip_x { ew - 1 - nx } else { nx };
                    let sy = if flip_y { eh - 1 - ny } else { ny };
                    let (x, y) = if transpose { (sy, sx) } else { (sx, sy) };
                    for c in 0..4 {
                        let a = source[((y * w + x) * 4) as usize + c];
                        let b = back[((ny * ew + nx) * 4) as usize + c];
                        worst = worst.max(a.abs_diff(b));
                    }
                }
            }
            assert!(worst <= 4, "ycck={ycck} {subsampling:?} {orientation:?} worst {worst}");
        }
    }
}

#[test]
fn corpus_cmyk_files_transform_trim_and_crop() {
    use imgalifier::ops::Orientation;
    for name in FILES {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/corpus/jpeg")
            .join(name);
        let bytes = std::fs::read(path).unwrap();
        let (w, h, source) = imgalifier::decode_jpeg_cmyk(&bytes).unwrap();
        let moved = imgalifier::transform_jpeg_trimmed(&bytes, Orientation::Rotate180).unwrap();
        let (nw, nh, back) = imgalifier::decode_jpeg_cmyk(&moved).unwrap();
        assert!(nw <= w && nh <= h && nw >= w - 16 && nh >= h - 16, "{name}");
        for ny in 0..nh as usize {
            for nx in 0..nw as usize {
                let src = ((nh as usize - 1 - ny) * w as usize + nw as usize - 1 - nx) * 4;
                for c in 0..4 {
                    let a = source[src + c];
                    let b = back[(ny * nw as usize + nx) * 4 + c];
                    assert!(a.abs_diff(b) <= 4, "{name} at {nx},{ny}");
                }
            }
        }
        let cropped = imgalifier::crop_jpeg(&bytes, 0, 0, 16, 16).unwrap();
        let (cw, ch, _) = imgalifier::decode_jpeg_cmyk(&cropped).unwrap();
        assert_eq!((cw, ch), (16, 16), "{name}");
    }
}

#[test]
fn cmyk_transforms_equal_jpegtran() {
    use imgalifier::Subsampling;
    use imgalifier::ops::Orientation;
    let ops: [(Orientation, &[&str]); 4] = [
        (Orientation::FlipHorizontal, &["-flip", "horizontal"]),
        (Orientation::Rotate180, &["-rotate", "180"]),
        (Orientation::Transpose, &["-transpose"]),
        (Orientation::Rotate90, &["-rotate", "90"]),
    ];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("cmyk_jpegtran_in.jpg");
    let (w, h) = (64, 48);
    let ink = gradient(w, h);
    let mut compared = 0;
    for (ycck, subsampling) in [
        (false, Subsampling::S444),
        (true, Subsampling::S444),
        (true, Subsampling::S420),
    ] {
        let jpeg = imgalifier::encode_jpeg_cmyk_with(w, h, &ink, 90, ycck, subsampling).unwrap();
        std::fs::write(&input, &jpeg).unwrap();
        for (orientation, args) in ops {
            let Ok(out) = std::process::Command::new("jpegtran")
                .args(args)
                .args(["-copy", "all"])
                .arg(&input)
                .output()
            else {
                eprintln!("jpegtran not installed, skipped");
                return;
            };
            if !out.status.success() {
                continue;
            }
            let ours = imgalifier::transform_jpeg(&jpeg, orientation).unwrap();
            assert_eq!(
                imgalifier::decode_jpeg_cmyk(&ours).unwrap(),
                imgalifier::decode_jpeg_cmyk(&out.stdout).unwrap(),
                "ycck={ycck} {subsampling:?} {orientation:?}"
            );
            compared += 1;
        }
    }
    let _ = std::fs::remove_file(&input);
    assert!(compared > 0);
}

fn without_adobe_marker(jpeg: &[u8]) -> Vec<u8> {
    let mut pos = 2;
    while jpeg[pos] == 0xFF {
        let len = usize::from(jpeg[pos + 2]) << 8 | usize::from(jpeg[pos + 3]);
        if jpeg[pos + 1] == 0xEE && jpeg[pos + 4..].starts_with(b"Adobe") {
            return [&jpeg[..pos], &jpeg[pos + 2 + len..]].concat();
        }
        pos += 2 + len;
    }
    panic!("no Adobe marker");
}

#[test]
fn cmyk_without_adobe_marker_is_not_inverted() {
    let (w, h) = (37, 21);
    let ink = gradient(w, h);
    let jpeg = imgalifier::encode_jpeg_cmyk(w, h, &ink, 95, false).unwrap();
    let plain = without_adobe_marker(&jpeg);
    let (_, _, inverted) = imgalifier::decode_jpeg_cmyk(&jpeg).unwrap();
    let (rw, rh, direct) = imgalifier::decode_jpeg_cmyk(&plain).unwrap();
    assert_eq!((rw, rh), (w, h));
    for (a, b) in inverted.iter().zip(&direct) {
        assert_eq!(*a, 255 - *b);
    }
    let rgb = imgalifier::decode(&plain).unwrap();
    assert_eq!((rgb.width(), rgb.height()), (w, h));
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("cmyk_no_adobe.jpg"), &plain).unwrap();
}
