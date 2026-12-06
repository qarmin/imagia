//! Lossless JPEG transformations: the result decodes to the pixels `jpegtran` produces (same coefficients) and, for 4:4:4, to
//! the transformed pixels of the source within IDCT rounding.
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::process::Command;

use imgalifier::ops::Orientation;
use imgalifier::{ColorType, Decode, Encode, Image, Subsampling, auto_orient_jpeg, transform_jpeg};

const OPS: [(Orientation, &[&str]); 7] = [
    (Orientation::FlipHorizontal, &["-flip", "horizontal"]),
    (Orientation::FlipVertical, &["-flip", "vertical"]),
    (Orientation::Rotate180, &["-rotate", "180"]),
    (Orientation::Transpose, &["-transpose"]),
    (Orientation::Rotate90, &["-rotate", "90"]),
    (Orientation::Transverse, &["-transverse"]),
    (Orientation::Rotate270, &["-rotate", "270"]),
];

fn picture(width: u32, height: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let mut data = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let base = [
                (x * 5 + y * 2) as u8,
                (x * x / 7 + y * 3) as u8,
                ((x ^ y) * 9) as u8,
                255,
            ];
            data.extend_from_slice(&base[..channels]);
        }
    }
    Image::from_u8(width, height, color, data).unwrap()
}

fn jpegtran(bytes: &[u8], args: &[&str]) -> Option<Vec<u8>> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
    std::fs::create_dir_all(&dir).unwrap();
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let input = dir.join(format!(
        "jpegtran_in_{}.jpg",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::write(&input, bytes).unwrap();
    let out = Command::new("jpegtran")
        .args(args)
        .args(["-copy", "all"])
        .arg(&input)
        .output()
        .ok()?;
    let _ = std::fs::remove_file(&input);
    out.status.success().then_some(out.stdout)
}

#[test]
fn every_operation_equals_jpegtran() {
    let cases = [
        (64, 48, ColorType::Rgb, Subsampling::S444),
        (64, 48, ColorType::Rgb, Subsampling::S420),
        (64, 48, ColorType::Rgb, Subsampling::S422),
        (48, 32, ColorType::Gray, Subsampling::S444),
        (16, 16, ColorType::Rgb, Subsampling::S420),
    ];
    let mut compared = 0;
    for (w, h, color, sub) in cases {
        let source = picture(w, h, color);
        let jpeg = source
            .encode(Encode::Jpeg {
                quality: 85,
                subsampling: sub,
            })
            .unwrap();
        for (op, args) in OPS {
            let ours = transform_jpeg(&jpeg, op).unwrap();
            let ours_pixels = Decode::new(&ours).run().unwrap();
            let expected_size = if matches!(
                op,
                Orientation::Transpose | Orientation::Rotate90 | Orientation::Transverse | Orientation::Rotate270
            ) {
                (h, w)
            } else {
                (w, h)
            };
            assert_eq!((ours_pixels.width(), ours_pixels.height()), expected_size, "{op:?}");
            if let Some(reference) = jpegtran(&jpeg, args) {
                let theirs = Decode::new(&reference).run().unwrap();
                assert_eq!(ours_pixels, theirs, "{op:?} {w}x{h} {sub:?} {color:?}");
                compared += 1;
            }
            if sub == Subsampling::S444 {
                let decoded = Decode::new(&jpeg).run().unwrap().apply_orientation(op);
                let (a, b) = (decoded.as_u8().unwrap(), ours_pixels.as_u8().unwrap());
                let worst = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
                assert!(worst <= 3, "{op:?} differs from the pixel transform by {worst}");
            }
        }
    }
    assert!(compared == 0 || compared == 35, "{compared} comparisons with jpegtran");
}

#[test]
fn unaligned_mirrored_sides_are_refused_and_transpose_is_not() {
    let jpeg = picture(61, 37, ColorType::Rgb)
        .encode(Encode::Jpeg {
            quality: 85,
            subsampling: Subsampling::S420,
        })
        .unwrap();
    transform_jpeg(&jpeg, Orientation::FlipHorizontal).unwrap_err();
    transform_jpeg(&jpeg, Orientation::Rotate90).unwrap_err();
    transform_jpeg(&jpeg, Orientation::Transpose).unwrap();
}

#[test]
fn auto_orient_applies_the_tag_and_resets_it() {
    let source = picture(64, 48, ColorType::Rgb);
    let jpeg = source
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    for (value, op) in [
        (6u16, Orientation::Rotate90),
        (3, Orientation::Rotate180),
        (8, Orientation::Rotate270),
        (2, Orientation::FlipHorizontal),
    ] {
        let tagged = imgalifier::embed_metadata(
            &jpeg,
            &imgalifier::Metadata {
                exif: Some(exif_with_orientation(value)),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(imgalifier::metadata(&tagged).unwrap().orientation, Some(op));
        let upright = auto_orient_jpeg(&tagged).unwrap();
        assert_eq!(
            imgalifier::metadata(&upright).unwrap().orientation,
            Some(Orientation::Normal)
        );
        let expected = Decode::new(&tagged).orient(true).run().unwrap();
        let got = Decode::new(&upright).run().unwrap();
        assert_eq!((got.width(), got.height()), (expected.width(), expected.height()));
        let worst = got
            .as_u8()
            .unwrap()
            .iter()
            .zip(expected.as_u8().unwrap())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 3, "{op:?}: {worst}");
    }
    assert_eq!(auto_orient_jpeg(&jpeg).unwrap(), jpeg);
}

fn exif_with_orientation(value: u16) -> Vec<u8> {
    let mut exif = b"II*\0\x08\0\0\0\x01\0".to_vec();
    exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0]);
    exif.extend_from_slice(&value.to_le_bytes());
    exif.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    exif
}

#[test]
fn corpus_files_equal_jpegtran_where_supported() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg");
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let (mut done, mut skipped) = (0, 0);
    for entry in entries {
        let path = entry.unwrap().path();
        if !path.to_string_lossy().contains("64x48") || path.extension().is_none_or(|e| e != "jpg") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        for (op, args) in OPS {
            let Ok(ours) = transform_jpeg(&bytes, op) else {
                skipped += 1;
                continue;
            };
            let Some(reference) = jpegtran(&bytes, args) else {
                continue;
            };
            let (a, b) = (Decode::new(&ours).run(), Decode::new(&reference).run());
            match (a, b) {
                (Ok(a), Ok(b)) => assert_eq!(a, b, "{path:?} {op:?}"),
                (Err(_), Err(_)) => {}
                (a, b) => panic!("{path:?} {op:?}: ours {:?}, jpegtran {:?}", a.err(), b.err()),
            }
            done += 1;
        }
    }
    eprintln!("{done} corpus comparisons, {skipped} unsupported");
}

#[test]
fn arithmetic_files_are_transformed_into_huffman_files() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg");
    for name in [
        "src00-64x48-cjpeg-arithmetic.jpg",
        "src00-64x48-cjpeg-arithmetic-gray.jpg",
        "src00-64x48-cjpeg-arithmetic-progressive.jpg",
        "src00-64x48-cjpeg-arithmetic-420-restart.jpg",
    ] {
        let source = std::fs::read(dir.join(name)).unwrap();
        let original = imgalifier::decode(&source).unwrap();
        let same = transform_jpeg(&source, Orientation::Normal).unwrap();
        assert!(
            !same.windows(2).any(|w| w == [0xFF, 0xC9] || w == [0xFF, 0xCA]),
            "{name}"
        );
        let back = imgalifier::decode(&same).unwrap();
        assert_eq!(
            (back.width(), back.height()),
            (original.width(), original.height()),
            "{name}"
        );
        let (a, b) = (original.samples_u16(), back.samples_u16());
        let worst = a.iter().zip(&b).map(|(&x, &y)| x.abs_diff(y)).max().unwrap();
        assert!(worst <= 4, "{name}: {worst}");
        let flipped = transform_jpeg(&source, Orientation::Rotate180).unwrap();
        assert_eq!(
            imgalifier::decode(&flipped).unwrap().width(),
            original.width(),
            "{name}"
        );
    }
}

#[test]
fn crop_on_mcu_boundaries_matches_cropping_the_pixels() {
    let data: Vec<u8> = (0..64 * 48 * 3).map(|i| ((i * 7) ^ (i / 13)) as u8).collect();
    let image = Image::from_u8(64, 48, ColorType::Rgb, data).unwrap();
    let jpeg = image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let full = imgalifier::decode(&jpeg).unwrap();
    for (x, y, w, h) in [(8, 8, 32, 16), (0, 0, 64, 48), (16, 24, 41, 19), (56, 40, 8, 8)] {
        let cropped = imgalifier::crop_jpeg(&jpeg, x, y, w, h).unwrap();
        let decoded = imgalifier::decode(&cropped).unwrap();
        assert_eq!(
            decoded,
            full.crop(x as u32, y as u32, w as u32, h as u32).unwrap(),
            "{x},{y} {w}x{h}"
        );
    }
    imgalifier::crop_jpeg(&jpeg, 3, 0, 8, 8).unwrap_err();
    imgalifier::crop_jpeg(&jpeg, 8, 8, 100, 8).unwrap_err();
    imgalifier::crop_jpeg(&jpeg, 8, 8, 0, 8).unwrap_err();
}

#[test]
fn trimmed_transforms_work_on_any_size() {
    let data: Vec<u8> = (0..61 * 37 * 3).map(|i| ((i * 5) ^ (i / 11)) as u8).collect();
    let image = Image::from_u8(61, 37, ColorType::Rgb, data).unwrap();
    let jpeg = image
        .encode(Encode::Jpeg {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    transform_jpeg(&jpeg, Orientation::FlipHorizontal).unwrap_err();
    let flipped = imgalifier::transform_jpeg_trimmed(&jpeg, Orientation::FlipHorizontal).unwrap();
    let out = imgalifier::decode(&flipped).unwrap();
    assert_eq!((out.width(), out.height()), (56, 37));
    let rotated = imgalifier::transform_jpeg_trimmed(&jpeg, Orientation::Rotate90).unwrap();
    let out = imgalifier::decode(&rotated).unwrap();
    assert!(
        matches!((out.width(), out.height()), (37, 56) | (32, 61)),
        "{}x{}",
        out.width(),
        out.height()
    );
}
