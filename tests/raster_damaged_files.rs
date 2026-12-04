//! Committed PNG, GIF, WebP and BMP files (corpus, animations), truncated and with single bytes damaged, must decode to an error or an image, never to `Error::Panic`.
#![cfg(all(feature = "png", feature = "gif", feature = "webp", feature = "bmp"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

use imgalifier::{Decode, Error, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

const DIRS: [&str; 7] = [
    "tests/corpus/png",
    "tests/corpus/gif",
    "tests/corpus/webp",
    "tests/corpus/bmp",
    "tests/animation",
    "tests/data/webp_anim",
    "tests/metadata",
];

const EXTENSIONS: [&str; 4] = ["png", "gif", "webp", "bmp"];

fn check(name: &str, what: &str, bytes: &[u8], problems: &mut Vec<String>) {
    if let Err(Error::Panic { codec, message }) = Decode::new(bytes).limits(LIMITS).run() {
        problems.push(format!("{name} ({what}): {codec} panicked: {message}"));
    }
}

fn damage_file(name: &str, bytes: &[u8], problems: &mut Vec<String>) {
    let step = (bytes.len() / 200).max(1);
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
fn damaged_committed_raster_files_never_panic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut problems = Vec::new();
    let mut files = 0;
    for dir in DIRS {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
            if !extension.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            if bytes.is_empty() {
                continue;
            }
            files += 1;
            damage_file(
                &format!("{dir}/{}", path.file_name().unwrap().to_string_lossy()),
                &bytes,
                &mut problems,
            );
        }
    }
    eprintln!("{files} raster files");
    assert!(files > 0);
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn damaged_generated_pngs_of_every_filter_never_panic() {
    use imgalifier::{ColorType, Encode, Image, PngFilter};

    let (w, h) = (300u32, 200u32);
    let data: Vec<u8> = (0..(w * h * 4) as usize)
        .map(|i| {
            let (x, y) = ((i / 4) % w as usize, (i / 4) / w as usize);
            ((x * 3 + y * 5 + (i % 4) * 40) as u32 ^ ((x * y) as u32 >> 5)) as u8
        })
        .collect();
    let image = Image::from_u8(w, h, ColorType::Rgba, data).unwrap();
    let mut problems = Vec::new();
    for filter in [
        PngFilter::Adaptive,
        PngFilter::None,
        PngFilter::Sub,
        PngFilter::Up,
        PngFilter::Average,
        PngFilter::Paeth,
    ] {
        let bytes = image.encode(Encode::PngWith { level: 1, filter }).unwrap();
        damage_file(&format!("generated {filter:?}"), &bytes, &mut problems);
    }
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn damaged_generated_bmp_gif_and_webp_files_never_panic() {
    use imgalifier::{ColorType, Encode, Image};

    let (w, h) = (96u32, 64u32);
    let pixel = |x: usize, y: usize, c: usize| ((x * 3 + y * 5 + c * 40) as u32 ^ ((x * y) as u32 >> 4)) as u8;
    let rgb_data: Vec<u8> = (0..(w * h * 3) as usize)
        .map(|i| pixel((i / 3) % w as usize, (i / 3) / w as usize, i % 3))
        .collect();
    let gray_data: Vec<u8> = (0..(w * h) as usize)
        .map(|i| pixel(i % w as usize, i / w as usize, 0))
        .collect();
    let rgb = Image::from_u8(w, h, ColorType::Rgb, rgb_data).unwrap();
    let gray = Image::from_u8(w, h, ColorType::Gray, gray_data).unwrap();

    let mut problems = Vec::new();
    let files = [
        ("bmp", rgb.encode(Encode::Bmp).unwrap()),
        ("bmp rle", gray.encode(Encode::BmpRle).unwrap()),
        ("bmp palette", gray.encode(Encode::BmpPalette).unwrap()),
        ("gif", gray.encode(Encode::Gif).unwrap()),
        (
            "gif quantized",
            rgb.encode(Encode::GifQuantized { dither: true }).unwrap(),
        ),
        ("webp lossless", rgb.encode(Encode::Webp).unwrap()),
        ("webp lossy", rgb.encode(Encode::WebpLossy { quality: 70 }).unwrap()),
    ];
    for (name, bytes) in &files {
        damage_file(&format!("generated {name}"), bytes, &mut problems);
    }
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn damaged_generated_interlaced_sixteen_bit_and_palette_pngs_never_panic() {
    use imgalifier::{ColorType, Encode, Image};

    let (w, h) = (96u32, 64u32);
    let pixel = |x: usize, y: usize, c: usize| (x * 3 + y * 5 + c * 40) as u32 ^ ((x * y) as u32 >> 4);
    let rgb_data: Vec<u8> = (0..(w * h * 3) as usize)
        .map(|i| pixel((i / 3) % w as usize, (i / 3) / w as usize, i % 3) as u8)
        .collect();
    let wide_data: Vec<u16> = (0..(w * h * 3) as usize)
        .map(|i| (pixel((i / 3) % w as usize, (i / 3) / w as usize, i % 3) * 257) as u16)
        .collect();
    let few_colors: Vec<u8> = (0..(w * h) as usize)
        .flat_map(|i| {
            let v = ((i % w as usize) / 24 * 60) as u8;
            [v, 255 - v, 90]
        })
        .collect();
    let rgb = Image::from_u8(w, h, ColorType::Rgb, rgb_data).unwrap();
    let wide = Image::from_u16(w, h, 16, ColorType::Rgb, wide_data).unwrap();
    let palette = Image::from_u8(w, h, ColorType::Rgb, few_colors).unwrap();

    let mut problems = Vec::new();
    let files = [
        ("interlaced rgb", rgb.encode(Encode::PngInterlaced).unwrap()),
        ("sixteen bit", wide.encode(Encode::Png).unwrap()),
        ("sixteen bit interlaced", wide.encode(Encode::PngInterlaced).unwrap()),
        ("palette", palette.encode(Encode::Png).unwrap()),
    ];
    for (name, bytes) in &files {
        damage_file(&format!("generated {name}"), bytes, &mut problems);
    }
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
