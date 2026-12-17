//! Committed JPEG, lossless JPEG and JPEG-LS corpus files, truncated and with single bytes damaged, must decode to an error or an image, never to `Error::Panic`.
#![cfg(all(feature = "jpeg", feature = "jpeg-lossless", feature = "jpeg-ls"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

use imagia::{Decode, Error, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

const DIRS: [&str; 3] = [
    "tests/corpus/jpeg",
    "tests/corpus/jpeg-lossless",
    "tests/corpus/jpeg-ls",
];

const EXTENSIONS: [&str; 3] = ["jpg", "ljpg", "jls"];

fn check(name: &str, what: &str, bytes: &[u8], problems: &mut Vec<String>) {
    if let Err(Error::Panic { codec, message }) = Decode::new(bytes).limits(LIMITS).run() {
        problems.push(format!("{name} ({what}): {codec} panicked: {message}"));
    }
}

fn damage_file(name: &str, bytes: &[u8], problems: &mut Vec<String>) {
    let step = (bytes.len() / 400).max(1);
    let positions = || (0..bytes.len()).step_by(step).chain(0..bytes.len().min(128));
    for len in positions() {
        check(name, &format!("truncated to {len}"), &bytes[..len], problems);
    }
    for at in positions() {
        for value in [0x00, 0xFF, bytes[at] ^ 0x80] {
            let mut copy = bytes.to_vec();
            copy[at] = value;
            check(name, &format!("byte {at} set to {value:#x}"), &copy, problems);
        }
    }
}

#[test]
fn damaged_committed_jpeg_files_never_panic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in DIRS {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
            if !extension.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            if !bytes.is_empty() {
                files.push((format!("{dir}/{}", path.file_name().unwrap().to_string_lossy()), bytes));
            }
        }
    }
    eprintln!("{} jpeg files", files.len());
    assert!(!files.is_empty());
    let problems = crate::par::for_each(&files, |(name, bytes), problems| damage_file(name, bytes, problems));
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn damaged_generated_jpeg_variants_never_panic() {
    use imagia::{ColorType, Encode, Image, Subsampling};

    let (w, h) = (80u32, 56u32);
    let pixel = |x: usize, y: usize, c: usize| ((x * 3 + y * 5 + c * 40) as u32 ^ ((x * y) as u32 >> 4)) as u8;
    let rgb_data: Vec<u8> = (0..(w * h * 3) as usize)
        .map(|i| pixel((i / 3) % w as usize, (i / 3) / w as usize, i % 3))
        .collect();
    let rgb = Image::from_u8(w, h, ColorType::Rgb, rgb_data).unwrap();
    let (quality, subsampling) = (80, Subsampling::S420);

    let encodings = [
        ("baseline", Encode::Jpeg { quality, subsampling }),
        ("optimized", Encode::JpegOptimized { quality, subsampling }),
        ("progressive", Encode::JpegProgressive { quality, subsampling }),
        ("arithmetic", Encode::JpegArithmetic { quality, subsampling }),
        (
            "arithmetic progressive",
            Encode::JpegArithmeticProgressive { quality, subsampling },
        ),
        (
            "restart",
            Encode::JpegRestart {
                quality,
                subsampling,
                interval: 3,
                optimize: false,
            },
        ),
        (
            "progressive restart",
            Encode::JpegProgressiveRestart {
                quality,
                subsampling,
                interval: 3,
            },
        ),
        ("lossless", Encode::JpegLossless { predictor: 7 }),
        ("jpeg-ls", Encode::JpegLs),
        ("jpeg-ls separate", Encode::JpegLsSeparate { near: 0 }),
    ];
    let mut problems = Vec::new();
    for (name, encode) in encodings {
        let bytes = rgb.encode(encode).unwrap();
        damage_file(&format!("generated {name}"), &bytes, &mut problems);
    }
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn partial_decode_keeps_the_mcus_before_the_damage_and_grays_the_rest() {
    use imagia::{ColorType, Image, Pixels};

    let (w, h) = (64usize, 64usize);
    let mut seed = 12345_u32;
    let data: Vec<u8> = (0..w * h * 3)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / 3 % w) * 3 + (seed >> 28) as usize) as u8
        })
        .collect();
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data)
        .unwrap()
        .to_jpeg(90)
        .unwrap();
    let whole = Decode::new(&bytes).run().unwrap();
    let Pixels::U8(whole_pixels) = whole.pixels() else {
        panic!("8-bit pixels expected")
    };

    let cut = &bytes[..bytes.len() * 8 / 10];
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width() as usize, image.height() as usize), (w, h));
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..16 * w * 3] == whole_pixels[..16 * w * 3]);
    assert!(got[(h - 4) * w * 3..] != whole_pixels[(h - 4) * w * 3..]);

    let intact = Decode::new(&bytes).partial(true).run().unwrap();
    assert_eq!(intact, whole);
}

#[test]
fn partial_decode_of_a_truncated_progressive_file_keeps_the_scans_before_the_cut() {
    use imagia::{ColorType, Encode, Image, Pixels, Subsampling};

    let (w, h) = (64usize, 64usize);
    let mut seed = 777_u32;
    let data: Vec<u8> = (0..w * h * 3)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / 3 % w) * 3 + (seed >> 28) as usize) as u8
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data).unwrap();
    let bytes = image
        .encode(Encode::JpegProgressive {
            quality: 90,
            subsampling: Subsampling::S444,
        })
        .unwrap();
    let whole = Decode::new(&bytes).run().unwrap();

    let cut = &bytes[..bytes.len() * 6 / 10];
    let partial = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((partial.width() as usize, partial.height() as usize), (w, h));
    let (Pixels::U8(got), Pixels::U8(full)) = (partial.pixels(), whole.pixels()) else {
        panic!("8-bit pixels expected")
    };
    assert!(got != full);
    let error: u64 = got.iter().zip(full).map(|(&a, &b)| u64::from(a.abs_diff(b))).sum();
    assert!(
        error / (got.len() as u64) < 64,
        "the first scans should give a recognisable picture"
    );

    let intact = Decode::new(&bytes).partial(true).run().unwrap();
    assert_eq!(intact, whole);
}

#[test]
fn partial_decode_resynchronises_inside_a_damaged_progressive_scan() {
    use imagia::Pixels;

    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/jpeg/src00-64x48-cjpeg-progressive-restart.jpg");
    let bytes = std::fs::read(path).unwrap();
    let whole = Decode::new(&bytes).run().unwrap();
    let sos = bytes.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    let header = usize::from(u16::from_be_bytes([bytes[sos + 2], bytes[sos + 3]]));
    let data = sos + 2 + header;
    let mut damaged = bytes.clone();
    for pair in damaged[data + 30..data + 44].chunks_exact_mut(2) {
        pair.copy_from_slice(&[0xFF, 0x00]);
    }
    let partial = Decode::new(&damaged).partial(true).run().unwrap();
    let (Pixels::U8(got), Pixels::U8(full)) = (partial.pixels(), whole.pixels()) else {
        panic!("8-bit pixels expected")
    };
    assert!(got != full, "the damage has an effect");
    let row = 64 * 3;
    assert!(
        got[..16 * row] == full[..16 * row],
        "the intervals before the damage are intact"
    );
    assert!(
        got[32 * row..] == full[32 * row..],
        "everything after the damaged restart interval (MCU rows 2 and 3) decodes as usual"
    );
}
