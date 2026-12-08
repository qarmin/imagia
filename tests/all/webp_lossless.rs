//! The own VP8L decoder against image-webp on every lossless WebP of the corpus, plus damaged input.
#![allow(clippy::unwrap_used)]
use std::io::Cursor;
use std::path::Path;

fn corpus_files() -> Vec<std::path::PathBuf> {
    let dir = std::env::var("IMGALIFIER_DIFF_DIR").map_or_else(
        |_| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/webp"),
        Into::into,
    );
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    let extra = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/webp_anim");
    files.extend(std::fs::read_dir(extra).unwrap().map(|e| e.unwrap().path()));
    files.sort();
    files
}

fn is_lossless(bytes: &[u8]) -> bool {
    bytes.windows(4).any(|w| w == b"VP8L") && !bytes.windows(4).any(|w| w == b"VP8 ")
}

#[test]
fn matches_image_webp_bit_for_bit() {
    let mut checked = 0;
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        if !is_lossless(&bytes) {
            continue;
        }
        let ours = imgalifier::decode(&bytes).unwrap();
        let mut reference = image_webp::WebPDecoder::new(Cursor::new(&bytes[..])).unwrap();
        let mut expected = vec![0; reference.output_buffer_size().unwrap()];
        reference.read_image(&mut expected).unwrap();
        assert_eq!(ours.as_u8().unwrap(), &expected[..], "{path:?}");
        checked += 1;
    }
    assert!(checked >= 8, "only {checked} lossless files");
}

fn panicked(bytes: &[u8]) -> bool {
    matches!(imgalifier::decode(bytes), Err(imgalifier::Error::Panic { .. }))
}

#[test]
fn damaged_streams_are_errors_not_panics() {
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        if !is_lossless(&bytes) {
            continue;
        }
        for cut in (0..bytes.len()).step_by(7) {
            assert!(!panicked(&bytes[..cut]), "{path:?} cut at {cut}");
        }
        for at in (20..bytes.len().min(300)).step_by(3) {
            for flip in [0x01u8, 0x80, 0xFF] {
                let mut damaged = bytes.clone();
                damaged[at] ^= flip;
                assert!(!panicked(&damaged), "{path:?} byte {at} ^ {flip:#x}");
            }
        }
    }
}

fn encode_webp(image: &imgalifier::Image) -> Vec<u8> {
    image.encode(imgalifier::Encode::Webp).unwrap()
}

fn xorshift(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

fn generated_images() -> Vec<imgalifier::Image> {
    use imgalifier::{ColorType, Image};
    let mut state = 12345;
    let mut images = Vec::new();
    for (w, h, channels, color) in [
        (1, 1, 3, ColorType::Rgb),
        (1, 1, 4, ColorType::Rgba),
        (37, 29, 4, ColorType::Rgba),
        (64, 64, 3, ColorType::Rgb),
        (200, 3, 1, ColorType::Gray),
        (5, 300, 2, ColorType::GrayAlpha),
        (130, 70, 3, ColorType::Rgb),
        (17, 33, 4, ColorType::Rgba),
    ] {
        let n = (w * h) as usize * channels;
        let noise: Vec<u8> = (0..n).map(|_| xorshift(&mut state) as u8).collect();
        let gradient: Vec<u8> = (0..n)
            .map(|i| ((i / channels) as u32 % w * 3 + (i / channels) as u32 / w * 2) as u8 ^ (i % channels) as u8)
            .collect();
        let flat = vec![77u8; n];
        let few: Vec<u8> = (0..n)
            .map(|i| [0u8, 255, 9][(i / channels / 5 + i / (channels * w as usize)) % 3])
            .collect();
        let two: Vec<u8> = (0..n).map(|i| if (i / channels) % 7 < 3 { 10 } else { 200 }).collect();
        let sixteen: Vec<u8> = (0..n).map(|i| ((i / channels) % 13 * 17) as u8).collect();
        let many: Vec<u8> = (0..n)
            .map(|i| ((i / channels) % 251) as u8 ^ ((i % channels) as u8 * 31))
            .collect();
        for data in [noise, gradient, flat, few, two, sixteen, many] {
            images.push(Image::from_u8(w, h, color, data).unwrap());
        }
    }
    images
}

#[test]
fn encoder_round_trips() {
    for image in generated_images() {
        let bytes = encode_webp(&image);
        let back = imgalifier::decode(&bytes).unwrap();
        let channels = image.color().channels();
        let expected = image.as_u8().unwrap();
        let got = back.as_u8().unwrap();
        let (w, h) = (image.width() as usize, image.height() as usize);
        for i in 0..w * h {
            let (e, g) = (
                &expected[i * channels..(i + 1) * channels],
                &got[i * back.color().channels()..],
            );
            match image.color() {
                imgalifier::ColorType::Gray => assert!(g[0] == e[0] && g[1] == e[0] && g[2] == e[0]),
                imgalifier::ColorType::GrayAlpha => assert!(g[0] == e[0] && g[2] == e[0] && g[3] == e[1]),
                _ => assert_eq!(&g[..channels], e, "{w}x{h} pixel {i}"),
            }
        }
        let mut reference = image_webp::WebPDecoder::new(Cursor::new(&bytes[..])).unwrap();
        let mut theirs = vec![0; reference.output_buffer_size().unwrap()];
        reference.read_image(&mut theirs).unwrap();
        assert_eq!(theirs, got, "image-webp disagrees");
    }
}

#[test]
fn encoder_output_decodes_with_libwebp() {
    if std::process::Command::new("dwebp").arg("-version").output().is_err() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/webp_enc");
    std::fs::create_dir_all(&dir).unwrap();
    for (n, image) in generated_images().into_iter().enumerate() {
        let src = dir.join(format!("{n}.webp"));
        let out = dir.join(format!("{n}.pam"));
        std::fs::write(&src, encode_webp(&image)).unwrap();
        let status = std::process::Command::new("dwebp")
            .args(["-pam", "-o"])
            .arg(&out)
            .arg(&src)
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "dwebp rejected image {n}: {}",
            String::from_utf8_lossy(&status.stderr)
        );
        let pam = std::fs::read(&out).unwrap();
        let header_end = pam.windows(7).position(|w| w == b"ENDHDR\n").unwrap() + 7;
        let ours = imgalifier::decode(&std::fs::read(&src).unwrap()).unwrap();
        assert_eq!(
            &pam[header_end..],
            ours.as_u8()
                .unwrap()
                .chunks(ours.color().channels())
                .flat_map(|p| {
                    if ours.color() == imgalifier::ColorType::Rgb {
                        vec![p[0], p[1], p[2], 255]
                    } else {
                        p.to_vec()
                    }
                })
                .collect::<Vec<_>>(),
            "image {n}"
        );
    }
}

#[test]
fn encoder_corpus_images_round_trip() {
    let mut total = (0usize, 0usize);
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        let Ok(image) = imgalifier::decode(&bytes) else {
            continue;
        };
        let encoded = encode_webp(&image);
        let back = imgalifier::decode(&encoded).unwrap();
        assert_eq!(back.as_u8(), image.as_u8(), "{path:?}");
        let mut theirs = Vec::new();
        let (w, h) = (image.width(), image.height());
        let color = match image.color() {
            imgalifier::ColorType::Rgba => image_webp::ColorType::Rgba8,
            _ => image_webp::ColorType::Rgb8,
        };
        image_webp::WebPEncoder::new(&mut theirs)
            .encode(image.as_u8().unwrap(), w, h, color)
            .unwrap();
        total.0 += encoded.len();
        total.1 += theirs.len();
    }
    assert!(total.0 < total.1);
}

#[test]
fn every_corpus_file_matches_image_webp() {
    let mut lossy = 0;
    let mut animated = 0;
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        let mut reference = image_webp::WebPDecoder::new(Cursor::new(&bytes[..])).unwrap();
        let mut expected = vec![0; reference.output_buffer_size().unwrap()];
        let ours = imgalifier::Decode::new(&bytes).run().unwrap();
        reference.read_image(&mut expected).unwrap();
        assert_eq!(ours.as_u8().unwrap(), &expected[..], "{path:?}");
        lossy += usize::from(!is_lossless(&bytes));
        if reference.is_animated() {
            animated += 1;
            let mut reference = image_webp::WebPDecoder::new(Cursor::new(&bytes[..])).unwrap();
            let frames = imgalifier::Decode::new(&bytes).frames().unwrap();
            assert_eq!(frames.len() as u32, reference.num_frames());
            for (n, frame) in frames.iter().enumerate() {
                let mut buf = vec![0; reference.output_buffer_size().unwrap()];
                let delay = reference.read_frame(&mut buf).unwrap();
                assert_eq!(frame.delay_ms, delay, "{path:?} frame {n}");
                assert_eq!(frame.image.as_u8().unwrap(), &buf[..], "{path:?} frame {n}");
            }
        }
    }
    assert!(lossy >= 10, "{lossy} lossy files");
    assert!(animated >= 8, "{animated} animated files");
}

fn smooth_image(w: u32, h: u32, color: imgalifier::ColorType) -> imgalifier::Image {
    let channels = color.channels();
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for c in 0..channels {
                let v = 128.0 + 90.0 * ((x as f32 / 9.0 + c as f32).sin() * (y as f32 / 13.0).cos());
                data.push(if channels == 4 && c == 3 || channels == 2 && c == 1 {
                    ((x * 4) % 256) as u8
                } else {
                    v as u8
                });
            }
        }
    }
    imgalifier::Image::from_u8(w, h, color, data).unwrap()
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let mse = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10()
}

#[test]
fn lossy_encoder_round_trips_with_quality_and_exact_alpha() {
    use imgalifier::ColorType;
    for (w, h, color) in [
        (64, 48, ColorType::Rgb),
        (37, 29, ColorType::Rgb),
        (50, 50, ColorType::Gray),
        (45, 33, ColorType::Rgba),
        (16, 16, ColorType::GrayAlpha),
    ] {
        let image = smooth_image(w, h, color);
        let mut last = 0;
        for quality in [20u8, 60, 95] {
            let bytes = image.encode(imgalifier::Encode::WebpLossy { quality }).unwrap();
            assert!(bytes.len() >= last, "{color:?} q{quality} smaller than a lower quality");
            last = bytes.len();
            let back = imgalifier::decode(&bytes).unwrap();
            assert_eq!((back.width(), back.height()), (w, h));
            let (a, b) = (image.to_color(ColorType::Rgba), back.to_color(ColorType::Rgba));
            let (a, b) = (a.as_u8().unwrap(), b.as_u8().unwrap());
            let rgb = |v: &[u8]| {
                v.as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| [p[0], p[1], p[2]])
                    .collect::<Vec<u8>>()
            };
            let quality_db = psnr(&rgb(a), &rgb(b));
            assert!(
                quality_db > if quality == 20 { 22.0 } else { 28.0 },
                "{color:?} q{quality}: {quality_db:.1} dB"
            );
            if matches!(color, ColorType::Rgba | ColorType::GrayAlpha) {
                assert!(a.chunks(4).zip(b.chunks(4)).all(|(p, q)| p[3] == q[3]), "alpha differs");
            }
            let mut reference = image_webp::WebPDecoder::new(Cursor::new(&bytes[..])).unwrap();
            let mut theirs = vec![0; reference.output_buffer_size().unwrap()];
            reference.read_image(&mut theirs).unwrap();
            assert_eq!(theirs, back.as_u8().unwrap());
        }
    }
}

#[test]
fn lossy_output_decodes_with_libwebp() {
    use imgalifier::ColorType;
    if std::process::Command::new("dwebp").arg("-version").output().is_err() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/webp_enc");
    std::fs::create_dir_all(&dir).unwrap();
    for (n, color) in [ColorType::Rgb, ColorType::Rgba].into_iter().enumerate() {
        let image = smooth_image(70, 41, color);
        let src = dir.join(format!("lossy{n}.webp"));
        let out = dir.join(format!("lossy{n}.pam"));
        std::fs::write(
            &src,
            image.encode(imgalifier::Encode::WebpLossy { quality: 80 }).unwrap(),
        )
        .unwrap();
        let status = std::process::Command::new("dwebp")
            .args(["-pam", "-o"])
            .arg(&out)
            .arg(&src)
            .output()
            .unwrap();
        assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
        let pam = std::fs::read(&out).unwrap();
        let header_end = pam.windows(7).position(|w| w == b"ENDHDR\n").unwrap() + 7;
        let ours = imgalifier::decode(&std::fs::read(&src).unwrap())
            .unwrap()
            .to_color(ColorType::Rgba);
        let diff = pam[header_end..]
            .iter()
            .zip(ours.as_u8().unwrap())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(diff <= 3, "libwebp and own decoder differ by {diff}");
    }
}

#[test]
fn channel_correlated_images_round_trip_through_the_cross_colour_transform() {
    let (w, h) = (97u32, 61u32);
    let mut state = 12345u32;
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let g = ((x * 3 + y * 5) % 251) as i32 + (xorshift(&mut state) % 7) as i32;
            let r = (g * 3 / 2 + 20).clamp(0, 255);
            let b = (255 - g + r / 4).clamp(0, 255);
            data.extend_from_slice(&[r as u8, g.clamp(0, 255) as u8, b as u8]);
        }
    }
    let image = imgalifier::Image::from_u8(w, h, imgalifier::ColorType::Rgb, data).unwrap();
    let bytes = encode_webp(&image);
    assert_eq!(imgalifier::decode(&bytes).unwrap(), image);
}

#[test]
fn entropy_image_streams_decode_with_image_webp() {
    let (w, h) = (300u32, 220u32);
    let mut state = 12345u32;
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let noisy = (x / 40 + y / 40) % 2 == 0;
            let v = if noisy {
                xorshift(&mut state) as u8
            } else {
                (x / 3) as u8
            };
            data.extend_from_slice(&[v, if noisy { (v >> 2) ^ y as u8 } else { 90 }, (y / 2) as u8]);
        }
    }
    let image = imgalifier::Image::from_u8(w, h, imgalifier::ColorType::Rgb, data.clone()).unwrap();
    let bytes = encode_webp(&image);
    assert_eq!(imgalifier::decode(&bytes).unwrap(), image);
    let mut reference = image_webp::WebPDecoder::new(Cursor::new(&bytes[..])).unwrap();
    let mut expected = vec![0; reference.output_buffer_size().unwrap()];
    reference.read_image(&mut expected).unwrap();
    assert_eq!(expected, data);
}

#[test]
fn partial_decode_keeps_the_rows_before_a_truncated_lossless_stream() {
    use imgalifier::{ColorType, Decode, Image, Pixels};

    let (w, h) = (64usize, 64usize);
    let mut state = 777u32;
    let data: Vec<u8> = (0..w * h * 3)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    let original = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data).unwrap();
    let bytes = original.encode(imgalifier::Encode::Webp).unwrap();
    let full = Decode::new(&bytes).run().unwrap();

    let cut = &bytes[..bytes.len() * 6 / 10];
    imgalifier::decode(cut).unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width(), image.height()), (full.width(), full.height()));
    let (Pixels::U8(got), Pixels::U8(want)) = (image.pixels(), full.pixels()) else {
        panic!("8-bit pixels expected")
    };
    let row = got.len() / h;
    assert!(got[..8 * row] == want[..8 * row]);
    assert!(got[(h - 1) * row..] != want[(h - 1) * row..]);

    let intact = Decode::new(&bytes).partial(true).run().unwrap();
    assert!(intact == full);
}

#[test]
fn partial_decode_keeps_the_macroblocks_before_a_truncated_lossy_stream() {
    use imgalifier::{ColorType, Decode, Image, Pixels};

    let (w, h) = (64usize, 64usize);
    let mut state = 4242u32;
    let data: Vec<u8> = (0..w * h * 3)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    let original = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data).unwrap();
    let bytes = original.encode(imgalifier::Encode::WebpLossy { quality: 90 }).unwrap();
    let full = Decode::new(&bytes).run().unwrap();

    let cut = &bytes[..bytes.len() * 6 / 10];
    imgalifier::decode(cut).unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width(), image.height()), (full.width(), full.height()));
    let (Pixels::U8(got), Pixels::U8(want)) = (image.pixels(), full.pixels()) else {
        panic!("8-bit pixels expected")
    };
    let row = got.len() / h;
    assert!(got[..8 * row] == want[..8 * row]);
    assert!(got[(h - 1) * row..] != want[(h - 1) * row..]);

    let intact = Decode::new(&bytes).partial(true).run().unwrap();
    assert!(intact == full);
}

#[test]
fn fast_mode_is_lossless_and_independent_of_threads() {
    use imgalifier::{ColorType, Encode, Image};
    for (w, h, color) in [
        (1u32, 1u32, ColorType::Rgb),
        (37, 21, ColorType::Rgba),
        (300, 200, ColorType::Rgb),
        (700, 400, ColorType::Gray),
    ] {
        let planes: Vec<Vec<u16>> = (0..color.channels() as u32)
            .map(|c| {
                (0..w * h)
                    .map(|i| {
                        (((i % w) * 3 + (i / w) * 2 + c * 40 + (i.wrapping_mul(2_654_435_761) >> 28)) % 256) as u16
                    })
                    .collect()
            })
            .collect();
        let image = Image::from_planes(w, h, 8, color, &planes).unwrap();
        let one = image.encode_threaded(Encode::WebpFast, 1).unwrap();
        assert_eq!(one, image.encode_threaded(Encode::WebpFast, 4).unwrap(), "{w}x{h}");
        assert!(
            imgalifier::decode(&one).unwrap().to_color(color) == image,
            "{w}x{h} {color:?}"
        );
        let mut reference = image_webp::WebPDecoder::new(Cursor::new(&one[..])).unwrap();
        let mut expected = vec![0; reference.output_buffer_size().unwrap()];
        reference.read_image(&mut expected).unwrap();
        assert_eq!(
            imgalifier::decode(&one)
                .unwrap()
                .to_color(if reference.has_alpha() {
                    ColorType::Rgba
                } else {
                    ColorType::Rgb
                })
                .as_u8()
                .unwrap(),
            &expected[..],
            "image-webp reads {w}x{h}"
        );
    }
}

#[test]
fn lossy_files_match_image_webp() {
    let mut checked = 0;
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        if !bytes.windows(4).any(|w| w == b"VP8 ") || bytes.windows(4).any(|w| w == b"ANMF") {
            continue;
        }
        let Ok(mut reference) = image_webp::WebPDecoder::new(Cursor::new(&bytes[..])) else {
            continue;
        };
        let mut expected = vec![0; reference.output_buffer_size().unwrap()];
        if reference.read_image(&mut expected).is_err() {
            continue;
        }
        let ours = imgalifier::decode(&bytes).unwrap();
        let ours = ours.to_color(if reference.has_alpha() {
            imgalifier::ColorType::Rgba
        } else {
            imgalifier::ColorType::Rgb
        });
        assert!(ours.as_u8().unwrap() == &expected[..], "{path:?}");
        checked += 1;
    }
    assert!(checked >= 8, "only {checked} lossy files");
}
