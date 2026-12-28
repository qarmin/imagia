//! Lossy and small lossless JPEG XL encoder: quality against the source and agreement with `djxl` (skipped without the tool).
#![cfg(feature = "jxl")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::process::Command;

use imagia::{ColorType, Decode, Encode, Frame, Image, encode_frames};

fn picture(w: usize, h: usize) -> Image {
    let mut data = Vec::with_capacity(w * h * 3);
    let mut seed = 12345u32;
    for y in 0..h {
        for x in 0..w {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = ((seed >> 24) as f32 - 128.0) * if (x / 40 + y / 40) % 2 == 0 { 0.02 } else { 0.4 };
            let edge = if x > w / 2 { 60.0 } else { 0.0 };
            for c in 0..3 {
                let base = 90.0 + 70.0 * ((x as f32 * 0.05 + c as f32).sin() * (y as f32 * 0.04).cos()) + edge;
                data.push((base + noise).clamp(0.0, 255.0) as u8);
            }
        }
    }
    Image::from_u8(w as u32, h as u32, ColorType::Rgb, data).unwrap()
}

fn smooth_picture(w: usize, h: usize) -> Image {
    let mut data = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            data.push((40.0 + 150.0 * fx) as u8);
            data.push((200.0 - 120.0 * fy + 30.0 * (fx * 6.0).sin()) as u8);
            data.push((90.0 + 60.0 * fx * fy) as u8);
        }
    }
    Image::from_u8(w as u32, h as u32, ColorType::Rgb, data).unwrap()
}

/// Every sample is a ramp that wraps around, so there are hard edges in every block.
fn sawtooth(side: u32) -> Image {
    let pixels = (0..side * side).flat_map(|i| {
        let (x, y) = (i % side, i / side);
        [x * 17 + y * 5, x * 9 + y * 13, x * 3 + y * 31].map(|v| v as u8)
    });
    Image::from_u8(side, side, ColorType::Rgb, pixels.collect()).unwrap()
}

/// Thin lines, small squares and corners on a flat ground, which the transforms of a single block are made for.
fn drawing(side: u32) -> Image {
    let pixels = (0..side * side).flat_map(|i| {
        let (x, y) = (i % side, i / side);
        if (x + 2 * y).is_multiple_of(37) || x == 45 || y == 90 {
            [20, 20, 30]
        } else if x % 29 < 3 && y % 23 < 3 {
            [200, 30, 40]
        } else if x > 100 && y > 100 {
            [40, 120, 200]
        } else {
            [245, 245, 240]
        }
    });
    Image::from_u8(side, side, ColorType::Rgb, pixels.collect()).unwrap()
}

/// `cjxl -d 0.3 -e 3` 0.11.1 writes this picture with 27.8 dB in 7756 bytes.
#[test]
fn hard_edges_are_not_blurred() {
    let image = sawtooth(67);
    let bytes = image.encode(Encode::JxlLossy { quality: 95 }).unwrap();
    let quality = psnr(&image, &Decode::new(&bytes).run().unwrap());
    assert!(
        quality > 28.0 && bytes.len() < 8000,
        "{quality} dB in {} bytes",
        bytes.len()
    );
}

fn psnr(a: &Image, b: &Image) -> f64 {
    let (a, b) = (a.samples_u16(), b.samples_u16());
    assert_eq!(a.len(), b.len());
    let mse = a
        .iter()
        .zip(&b)
        .map(|(&p, &q)| (f64::from(p) - f64::from(q)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

#[test]
fn quality_orders_the_error_and_the_size() {
    for (w, h) in [(203usize, 141usize), (64, 64), (9, 7)] {
        let image = picture(w, h);
        let mut previous = (0.0f64, 0usize);
        for quality in [30u8, 60, 90] {
            let bytes = image.encode(Encode::JxlLossy { quality }).unwrap();
            let decoded = Decode::new(&bytes).run().unwrap();
            let p = psnr(&image, &decoded);
            assert!(p >= previous.0 - 0.5, "{w}x{h} q{quality}: {p} after {}", previous.0);
            assert!(bytes.len() * 10 >= previous.1 * 9, "{w}x{h} q{quality}: size shrank");
            if w > 100 {
                assert!(
                    p > [27.0, 31.0, 36.0][usize::from(quality / 30 - 1)],
                    "{w}x{h} q{quality}: {p}"
                );
            }
            previous = (p, bytes.len());
        }
    }
}

#[test]
fn djxl_agrees_with_our_decoder() {
    if Command::new("djxl").arg("--version").output().is_err() {
        eprintln!("djxl is missing, skipped");
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/jxl_lossy");
    std::fs::create_dir_all(&dir).unwrap();
    for (image, smooth) in [
        (picture(203, 141), false),
        (picture(300, 20), false),
        (picture(17, 300), false),
        (sawtooth(67), false),
        (drawing(160), false),
        (smooth_picture(300, 270), true),
        (smooth_picture(131, 77), true),
    ] {
        let (w, h) = (image.width(), image.height());
        let bytes = image.encode(Encode::JxlLossy { quality: 75 }).unwrap();
        let (jxl, png) = (dir.join(format!("{w}x{h}.jxl")), dir.join(format!("{w}x{h}.png")));
        std::fs::write(&jxl, &bytes).unwrap();
        let status = Command::new("djxl")
            .arg(&jxl)
            .arg(&png)
            .arg("--quiet")
            .status()
            .unwrap();
        assert!(status.success(), "{w}x{h}: djxl failed");
        let theirs = Decode::new(&std::fs::read(&png).unwrap()).run().unwrap();
        let ours = Decode::new(&bytes).run().unwrap();
        let p = psnr(&ours, &theirs);
        assert!(p > 45.0, "{w}x{h}: PSNR between the decoders {p}");
        if smooth {
            assert!(
                psnr(&image, &ours) > 33.0,
                "{w}x{h}: smooth picture far from the source"
            );
        }
    }
}

fn with_alpha(w: usize, h: usize, color: ColorType, bits16: bool) -> Image {
    let rgb = picture(w, h);
    let channels = color.channels();
    let colour_channels = channels - 1;
    let mut samples = Vec::with_capacity(w * h * channels);
    for (i, p) in rgb.as_u8().unwrap().chunks(3).enumerate() {
        for c in 0..colour_channels {
            samples.push(u16::from(p[c.min(2)]) * if bits16 { 257 } else { 1 });
        }
        let (x, y) = (i % w, i / w);
        let alpha = if (x / 17 + y / 23) % 3 == 0 {
            255
        } else {
            (x * 3 + y * 5) % 256
        };
        samples.push(alpha as u16 * if bits16 { 257 } else { 1 });
    }
    if bits16 {
        Image::from_u16(w as u32, h as u32, 16, color, samples).unwrap()
    } else {
        Image::from_u8(w as u32, h as u32, color, samples.iter().map(|&v| v as u8).collect()).unwrap()
    }
}

#[test]
fn alpha_is_stored_exactly() {
    for (w, h) in [(40usize, 30usize), (300, 270), (257, 9)] {
        for color in [ColorType::Rgba, ColorType::GrayAlpha] {
            for bits16 in [false, true] {
                let image = with_alpha(w, h, color, bits16);
                let bytes = image.encode(Encode::JxlLossy { quality: 80 }).unwrap();
                let decoded = Decode::new(&bytes).run().unwrap();
                assert_eq!(decoded.color(), color, "{w}x{h} {color:?} {bits16}");
                let (a, b) = (image.samples_u16(), decoded.samples_u16());
                let channels = color.channels();
                for (i, (p, q)) in a.iter().zip(&b).enumerate() {
                    if i % channels == channels - 1 {
                        assert_eq!(p, q, "{w}x{h} {color:?} {bits16}: alpha of sample {}", i / channels);
                    }
                }
            }
        }
    }
}

#[test]
fn djxl_reads_the_alpha_channel() {
    if Command::new("djxl").arg("--version").output().is_err() {
        eprintln!("djxl is missing, skipped");
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/jxl_lossy");
    std::fs::create_dir_all(&dir).unwrap();
    for (w, h) in [(40usize, 30usize), (300, 270)] {
        let image = with_alpha(w, h, ColorType::Rgba, false);
        let bytes = image.encode(Encode::JxlLossy { quality: 80 }).unwrap();
        let (jxl, png) = (dir.join(format!("a{w}x{h}.jxl")), dir.join(format!("a{w}x{h}.png")));
        std::fs::write(&jxl, &bytes).unwrap();
        let status = Command::new("djxl")
            .arg(&jxl)
            .arg(&png)
            .arg("--quiet")
            .status()
            .unwrap();
        assert!(status.success(), "{w}x{h}: djxl failed");
        let theirs = Decode::new(&std::fs::read(&png).unwrap()).run().unwrap();
        assert_eq!(theirs.color(), ColorType::Rgba);
        let (a, b) = (image.samples_u16(), theirs.samples_u16());
        assert!(
            a.chunks(4).zip(b.chunks(4)).all(|(p, q)| p[3] == q[3]),
            "{w}x{h}: alpha differs"
        );
    }
}

#[test]
fn lossless_wp_roundtrips_single_and_multi_group() {
    for (w, h) in [(37, 21), (300, 270)] {
        let image = picture(w, h);
        let bytes = image.encode(Encode::JxlLosslessWp).unwrap();
        let back = Decode::new(&bytes).run().unwrap();
        assert_eq!(back.as_u8(), image.as_u8(), "{w}x{h}");
        let plain = image.encode(Encode::Jxl).unwrap();
        assert!(bytes.len() < plain.len(), "{w}x{h}: {} vs {}", bytes.len(), plain.len());
    }
}

fn flat_blocks(w: u32, h: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let mut data = Vec::with_capacity((w * h) as usize * channels);
    for y in 0..h {
        for x in 0..w {
            let shade = (((x / 23) + (y / 17)) % 5) as u8 * 50;
            let mut pixel = vec![shade, 255 - shade, shade / 2 + 3];
            if matches!(color, ColorType::Gray | ColorType::GrayAlpha) {
                pixel.truncate(1);
            }
            if color.has_alpha() {
                pixel.push(if (x / 40) % 2 == 0 { 255 } else { 90 });
            }
            data.extend(pixel);
        }
    }
    Image::from_u8(w, h, color, data).unwrap()
}

#[test]
fn lossless_wp_palette_pictures_roundtrip_and_shrink() {
    for (w, h) in [(120, 90), (600, 300)] {
        for color in [ColorType::Rgb, ColorType::Rgba, ColorType::Gray, ColorType::GrayAlpha] {
            let image = flat_blocks(w, h, color);
            let bytes = image.encode(Encode::JxlLosslessWp).unwrap();
            let back = Decode::new(&bytes).run().unwrap();
            assert_eq!(back.as_u8(), image.as_u8(), "{w}x{h} {color:?}");
            assert!(
                bytes.len() < w as usize * h as usize / 20,
                "{w}x{h} {color:?}: {}",
                bytes.len()
            );
        }
    }
}

/// A picture whose left half repeats the sample above and whose right half repeats the sample to the left, up to rare jumps: no single predictor fits both.
fn two_textures(w: u32, h: u32) -> Image {
    let mut state = 11u32;
    let mut random = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state >> 16
    };
    let (columns, rows): (Vec<u8>, Vec<u8>) = (
        (0..w).map(|_| random() as u8).collect(),
        (0..h).map(|_| random() as u8).collect(),
    );
    let data = (0..h as usize)
        .flat_map(|y| (0..w as usize).map(move |x| (x, y)))
        .map(|(x, y)| if x < w as usize / 2 { columns[x] } else { rows[y] })
        .collect();
    Image::from_u8(w, h, ColorType::Gray, data).unwrap()
}

#[test]
fn the_learned_tree_separates_parts_that_need_other_predictors() {
    // what cannot be predicted: one byte per column of the left half (again in every group) and per row of the right one
    for (w, h, unpredictable) in [(200, 200, 100 + 200), (600, 500, 2 * 300 + 2 * 500)] {
        let image = two_textures(w, h);
        let bytes = image.encode(Encode::JxlLosslessWp).unwrap();
        assert_eq!(Decode::new(&bytes).run().unwrap().as_u8(), image.as_u8(), "{w}x{h}");
        assert!(bytes.len() < unpredictable * 5 / 2, "{w}x{h}: {} bytes", bytes.len());
    }
}

#[test]
fn lossless_wp_is_read_by_djxl_and_does_not_depend_on_the_threads() {
    let deep = |w: u32, h: u32, color: ColorType| {
        let samples = (0..w * h * color.channels() as u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 20) as u16 + (i / w * 37 % 60_000) as u16)
            .collect();
        Image::from_u16(w, h, 16, color, samples).unwrap()
    };
    let pictures = [
        picture(1, 1),
        picture(257, 3),
        flat_blocks(600, 300, ColorType::Rgba),
        two_textures(520, 300),
        deep(300, 270, ColorType::Rgb),
        deep(40, 30, ColorType::GrayAlpha),
        page(600, 300, ColorType::Rgb, 16, 9, 500),
        page(300, 300, ColorType::GrayAlpha, 8, 9, 300),
        page(200, 200, ColorType::Rgba, 8, 9, 100),
    ];
    let with_djxl = Command::new("djxl").arg("--version").output().is_ok();
    let dir = "tmp/test_out/jxl_lossless";
    std::fs::create_dir_all(dir).unwrap();
    for (at, image) in pictures.iter().enumerate() {
        let bytes = image.encode(Encode::JxlLosslessWp).unwrap();
        let threaded = image.encode_threaded(Encode::JxlLosslessWp, 5).unwrap();
        assert!(bytes == threaded, "picture {at} differs with 5 threads");
        assert!(Decode::new(&bytes).run().unwrap() == *image, "picture {at}");
        if with_djxl {
            let (file, out) = (format!("{dir}/{at}.jxl"), format!("{dir}/{at}.png"));
            std::fs::write(&file, &bytes).unwrap();
            assert!(
                Command::new("djxl").args([&file, &out]).status().unwrap().success(),
                "picture {at}"
            );
            let theirs = Decode::new(&std::fs::read(&out).unwrap()).run().unwrap();
            assert!(theirs.to_color(image.color()) == *image, "djxl differs on picture {at}");
        }
    }
}

const LETTER: (usize, usize) = (9, 11);

/// A page with `letters` random shapes in `count` places on a background of two colours.
fn page(w: u32, h: u32, color: ColorType, bits: u8, letters: usize, count: usize) -> Image {
    let channels = color.channels();
    let max = (1u32 << bits) - 1;
    let mut state = 77u32;
    let mut random = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state >> 8
    };
    let shapes: Vec<Vec<u32>> = (0..letters)
        .map(|_| {
            (0..LETTER.0 * LETTER.1 * channels)
                .map(|_| random() % (max / 2))
                .collect()
        })
        .collect();
    let mut data: Vec<u16> = (0..h as usize)
        .flat_map(|y| {
            let background = if y < h as usize / 2 { max } else { max - 5 };
            core::iter::repeat_n(background as u16, w as usize * channels)
        })
        .collect();
    let per_row = w as usize / (LETTER.0 + 2);
    for i in 0..count {
        let shape = &shapes[random() as usize % letters];
        let (x0, y0) = (i % per_row * (LETTER.0 + 2) + 1, i / per_row * (LETTER.1 + 3) + 1);
        for y in 0..LETTER.1 {
            for x in 0..LETTER.0 * channels {
                let sample = &mut data[(y0 + y) * w as usize * channels + x0 * channels + x];
                *sample = (u32::from(*sample) - shape[y * LETTER.0 * channels + x]) as u16;
            }
        }
    }
    if bits == 8 {
        Image::from_u8(w, h, color, data.iter().map(|&v| v as u8).collect()).unwrap()
    } else {
        Image::from_u16(w, h, bits, color, data).unwrap()
    }
}

#[test]
fn repeated_letters_are_stored_once() {
    let (letters, count) = (20, 600);
    let image = page(400, 392, ColorType::Gray, 8, letters, count); // no letter on the border of the backgrounds
    let bytes = image.encode(Encode::JxlLosslessWp).unwrap();
    assert!(Decode::new(&bytes).run().unwrap() == image);
    // a letter has 7 random bits per pixel, a place on the page takes at most 3 bytes
    let expected = letters * LETTER.0 * LETTER.1 + count * 3;
    assert!(
        bytes.len() < expected * 3 / 2,
        "{} bytes, {expected} expected",
        bytes.len()
    );
}

#[test]
fn frames_with_patches_keep_their_place_in_an_animation() {
    let page = page(400, 300, ColorType::Rgba, 8, 12, 300);
    let mut moved = page.clone();
    moved.as_u8_mut().unwrap()[4 * 400 * 40..].rotate_right(4 * (400 * 14 + 11));
    let frames: Vec<Frame> = [&page, &moved, &page]
        .map(|image| Frame {
            image: image.clone(),
            delay_ms: 40,
        })
        .into();
    let bytes = encode_frames(&frames, Encode::JxlLosslessWp, 0).unwrap();
    let back = Decode::new(&bytes).frames().unwrap();
    assert_eq!(back.len(), 3);
    for (at, (frame, original)) in back.iter().zip(&frames).enumerate() {
        assert!(frame.image == original.image, "frame {at}");
    }

    let bytes = encode_frames(&frames, Encode::JxlLossy { quality: 90 }, 0).unwrap();
    let back = Decode::new(&bytes).frames().unwrap();
    assert_eq!(back.len(), 3);
    for (at, (frame, original)) in back.iter().zip(&frames).enumerate() {
        let error = colour_psnr(&frame.image, &original.image);
        assert!(error > 45.0, "lossy frame {at}: {error} dB");
    }
}

/// Difference of the colours of two pictures of the same type in dB, with 8 bit samples.
fn colour_psnr(a: &Image, b: &Image) -> f64 {
    let rgb = |image: &Image| image.to_color(ColorType::Rgb).convert_bits(8).unwrap();
    psnr(&rgb(a), &rgb(b))
}

#[test]
fn lossy_letters_are_stored_once_and_stay_sharp() {
    let (letters, count) = (20, 600);
    let image = page(400, 392, ColorType::Rgb, 8, letters, count);
    let quality = 90;
    let bytes = image.encode(Encode::JxlLossy { quality }).unwrap();
    // three samples of at most 7 bits per pixel of a letter, 3 bytes for a place on the page, once more for the rest
    let expected = letters * LETTER.0 * LETTER.1 * 3 + count * 3;
    assert!(bytes.len() < expected * 2, "{} bytes, {expected} expected", bytes.len());
    let back = Decode::new(&bytes).run().unwrap();
    assert!(psnr(&image, &back) > 45.0, "{}", psnr(&image, &back));
}

#[test]
fn djxl_reads_lossy_files_with_patches() {
    let with_djxl = Command::new("djxl").arg("--version").output().is_ok();
    let dir = "tmp/test_out/jxl_lossy";
    std::fs::create_dir_all(dir).unwrap();
    let pictures = [
        (page(400, 300, ColorType::Rgb, 8, 9, 300), 100),
        (page(400, 300, ColorType::Rgb, 16, 9, 300), 95),
        (page(300, 300, ColorType::GrayAlpha, 8, 9, 300), 90),
        (page(200, 200, ColorType::Rgba, 8, 9, 100), 80),
        (page(600, 300, ColorType::Rgba, 16, 9, 500), 50),
    ];
    for (at, (image, quality)) in pictures.iter().enumerate() {
        let how = Encode::JxlLossy { quality: *quality };
        let bytes = image.encode(how).unwrap();
        assert!(
            bytes == image.encode_threaded(how, 5).unwrap(),
            "picture {at} differs with 5 threads"
        );
        let ours = Decode::new(&bytes).run().unwrap();
        let (error, least) = (colour_psnr(image, &ours), 20.0 + f64::from(*quality) / 5.0);
        assert!(error > least, "picture {at}: {error} dB");
        let alpha = |image: &Image| -> Vec<u16> {
            let channels = image.channels();
            image.samples_u16().chunks(channels).map(|p| p[channels - 1]).collect()
        };
        assert!(
            !image.color().has_alpha() || alpha(image) == alpha(&ours),
            "alpha of picture {at}"
        );
        if with_djxl {
            let (file, out) = (format!("{dir}/patches{at}.jxl"), format!("{dir}/patches{at}.png"));
            std::fs::write(&file, &bytes).unwrap();
            assert!(
                Command::new("djxl").args([&file, &out]).status().unwrap().success(),
                "picture {at}"
            );
            let theirs = Decode::new(&std::fs::read(&out).unwrap()).run().unwrap();
            let between = colour_psnr(&ours, &theirs);
            assert!(between > 50.0, "picture {at}: {between} dB between the decoders");
        }
    }
}
