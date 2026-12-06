//! The own PNG codec against the `png` crate: corpus files, generated images of every colour type and bit depth, our
//! encoder read back by `png`, damaged input.
#![allow(clippy::unwrap_used)]
use std::io::Cursor;
use std::path::Path;

use imgalifier::{ColorType, Decode, Image, Pixels};

fn reference(bytes: &[u8]) -> Option<(u32, u32, ColorType, Pixels)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buf).ok()?;
    let color = match frame.color_type {
        png::ColorType::Grayscale => ColorType::Gray,
        png::ColorType::GrayscaleAlpha => ColorType::GrayAlpha,
        png::ColorType::Rgb => ColorType::Rgb,
        png::ColorType::Rgba => ColorType::Rgba,
        png::ColorType::Indexed => return None,
    };
    let samples = frame.width as usize * color.channels();
    let wide = frame.bit_depth == png::BitDepth::Sixteen;
    let rows = buf.chunks_exact(frame.line_size).take(frame.height as usize);
    let pixels = if wide {
        Pixels::U16(
            rows.flat_map(|r| {
                r[..samples * 2]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| u16::from_be_bytes([p[0], p[1]]))
            })
            .collect(),
        )
    } else {
        Pixels::U8(rows.flat_map(|r| r[..samples].iter().copied()).collect())
    };
    Some((frame.width, frame.height, color, pixels))
}

fn assert_same(bytes: &[u8], name: &str) {
    let ours = imgalifier::decode(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    let (w, h, color, pixels) = reference(bytes).unwrap();
    assert_eq!((ours.width(), ours.height(), ours.color()), (w, h, color), "{name}");
    assert_eq!(ours.pixels(), &pixels, "{name}");
}

#[test]
fn corpus_matches_png_crate() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/png");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        assert_same(&std::fs::read(&path).unwrap(), &path.display().to_string());
        checked += 1;
    }
    assert!(checked >= 40);
}

fn pattern(len: usize, seed: u32) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    (0..len)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if i % 7 < 4 { (i / 3) as u8 } else { (state >> 24) as u8 }
        })
        .collect()
}

#[test]
fn generated_files_of_every_type_match_png_crate() {
    let types = [
        (png::ColorType::Grayscale, &[1u8, 2, 4, 8, 16][..], 1),
        (png::ColorType::Rgb, &[8, 16], 3),
        (png::ColorType::Indexed, &[1, 2, 4, 8], 1),
        (png::ColorType::GrayscaleAlpha, &[8, 16], 2),
        (png::ColorType::Rgba, &[8, 16], 4),
    ];
    let filters = [
        png::Filter::NoFilter,
        png::Filter::Sub,
        png::Filter::Up,
        png::Filter::Avg,
        png::Filter::Paeth,
        png::Filter::Adaptive,
    ];
    let mut n = 0;
    for (color, depths, channels) in types {
        for &depth in depths {
            for (w, h) in [(1u32, 1u32), (7, 5), (33, 17)] {
                for with_trns in [false, true] {
                    let bit_depth = png::BitDepth::from_u8(depth).unwrap();
                    let mut out = Vec::new();
                    let mut enc = png::Encoder::new(&mut out, w, h);
                    enc.set_color(color);
                    enc.set_depth(bit_depth);
                    enc.set_filter(filters[n % filters.len()]);
                    if color == png::ColorType::Indexed {
                        enc.set_palette(pattern(3 * 256, 9));
                    }
                    if with_trns {
                        match color {
                            png::ColorType::Indexed => enc.set_trns(pattern(1 << depth.min(4), 4)),
                            png::ColorType::Grayscale => enc.set_trns(vec![0, 1]),
                            png::ColorType::Rgb => enc.set_trns(vec![0, 1, 0, 2, 0, 3]),
                            _ => continue,
                        }
                    }
                    let row = (w as usize * channels * depth as usize).div_ceil(8);
                    let data = pattern(row * h as usize, n as u32);
                    let mut writer = enc.write_header().unwrap();
                    writer.write_image_data(&data).unwrap();
                    writer.finish().unwrap();
                    if reference(&out).is_some() {
                        assert_same(&out, &format!("{color:?} {depth} {w}x{h} trns={with_trns}"));
                    }
                    n += 1;
                }
            }
        }
    }
    assert!(n > 60);
}

#[test]
fn own_encoder_is_read_back_by_png_crate() {
    for (color, ch) in [
        (ColorType::Gray, 1),
        (ColorType::GrayAlpha, 2),
        (ColorType::Rgb, 3),
        (ColorType::Rgba, 4),
    ] {
        for (w, h) in [(1u32, 1u32), (13, 9), (64, 40)] {
            let len = w as usize * h as usize * ch;
            let img8 = Image::from_u8(w, h, color, pattern(len, 1)).unwrap();
            let wide: Vec<u16> = pattern(len * 2, 2)
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            let img16 = Image::from_u16(w, h, 16, color, wide).unwrap();
            for img in [img8, img16] {
                let bytes = img.to_png().unwrap();
                let (rw, rh, rcolor, pixels) = reference(&bytes).unwrap();
                assert_eq!((rw, rh, rcolor), (w, h, color));
                assert_eq!(&pixels, img.pixels());
                assert_eq!(imgalifier::decode(&bytes).unwrap(), img);
            }
        }
    }
}

#[test]
fn truncated_and_damaged_files_do_not_panic() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/png");
    for entry in std::fs::read_dir(dir).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        for cut in (0..bytes.len()).step_by(bytes.len() / 40 + 1) {
            let _ = imgalifier::decode(&bytes[..cut]);
        }
        for at in (0..bytes.len()).step_by(bytes.len() / 60 + 1) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0x5A;
            if let Err(imgalifier::Error::Panic { .. }) = imgalifier::decode(&damaged) {
                panic!("panic at {at}");
            }
        }
    }
}

#[test]
fn bad_crc_in_a_critical_chunk_is_an_error() {
    let img = Image::from_u8(2, 2, ColorType::Gray, vec![1, 2, 3, 4]).unwrap();
    let mut bytes = img.to_png().unwrap();
    bytes[29] ^= 1;
    imgalifier::decode(&bytes).unwrap_err();
}

#[test]
fn partial_decode_returns_the_rows_of_a_truncated_or_corrupt_file() {
    let (w, h) = (64usize, 64usize);
    let data = pattern(w * h * 3, 9);
    let original = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone()).unwrap();
    let bytes = original.to_png().unwrap();

    let cut = &bytes[..bytes.len() * 7 / 10];
    imgalifier::decode(cut).unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width() as usize, image.height() as usize), (w, h));
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..8 * w * 3] == data[..8 * w * 3]);

    let mut crc_damaged = bytes.clone();
    crc_damaged[29] ^= 1;
    imgalifier::decode(&crc_damaged).unwrap_err();
    let image = Decode::new(&crc_damaged).partial(true).run().unwrap();
    assert!(image == original);

    let intact = Decode::new(&bytes).partial(true).run().unwrap();
    assert!(intact == original);
}

#[test]
fn partial_decode_stops_at_a_row_with_an_unknown_filter_type() {
    let (w, h) = (16usize, 16usize);
    let data = pattern(w * h, 3);
    let image = Image::from_u8(w as u32, h as u32, ColorType::Gray, data.clone()).unwrap();
    let bytes = image.to_png().unwrap();
    let mut idat_start = 8;
    while &bytes[idat_start + 4..idat_start + 8] != b"IDAT" {
        let len = u32::from_be_bytes(bytes[idat_start..idat_start + 4].try_into().unwrap()) as usize;
        idat_start += 12 + len;
    }
    let len = u32::from_be_bytes(bytes[idat_start..idat_start + 4].try_into().unwrap()) as usize;
    let zdata = &bytes[idat_start + 8..idat_start + 8 + len];
    let mut raw = miniz_oxide::inflate::decompress_to_vec_zlib(zdata).unwrap();
    let row = 1 + w;
    raw[8 * row] = 9;
    let recompressed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    let mut damaged = bytes[..idat_start].to_vec();
    damaged.extend_from_slice(&(recompressed.len() as u32).to_be_bytes());
    let mut chunk = b"IDAT".to_vec();
    chunk.extend_from_slice(&recompressed);
    let crc = {
        let mut c = 0xFFFF_FFFFu32;
        for &b in &chunk {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    };
    damaged.extend_from_slice(&chunk);
    damaged.extend_from_slice(&crc.to_be_bytes());
    damaged.extend_from_slice(&bytes[idat_start + 12 + len..]);

    imgalifier::decode(&damaged).unwrap_err();
    let got = Decode::new(&damaged).partial(true).run().unwrap();
    let Pixels::U8(got) = got.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..8 * w] == data[..8 * w]);
    assert!(got[8 * w..].iter().all(|&v| v == 0));
}

#[test]
fn partial_decode_of_a_truncated_interlaced_file_keeps_the_first_passes() {
    let (w, h) = (64usize, 64usize);
    let data = pattern(w * h * 3, 5);
    let original = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone()).unwrap();
    let bytes = original.encode(imgalifier::Encode::PngInterlaced).unwrap();

    let cut = &bytes[..bytes.len() * 7 / 10];
    imgalifier::decode(cut).unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width() as usize, image.height() as usize), (w, h));
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    for y in (0..h).step_by(8) {
        for x in (0..w).step_by(8) {
            let at = (y * w + x) * 3;
            assert!(got[at..at + 3] == data[at..at + 3], "pixel {x},{y}");
        }
    }
}

#[test]
fn partial_decode_of_a_truncated_sixteen_bit_file_keeps_the_leading_rows() {
    let (w, h) = (64usize, 64usize);
    let data: Vec<u16> = pattern(w * h * 3 * 2, 11)
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let original = Image::from_u16(w as u32, h as u32, 16, ColorType::Rgb, data.clone()).unwrap();
    let bytes = original.to_png().unwrap();

    let cut = &bytes[..bytes.len() * 7 / 10];
    imgalifier::decode(cut).unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width() as usize, image.height() as usize), (w, h));
    let Pixels::U16(got) = image.pixels() else {
        panic!("16-bit pixels expected")
    };
    assert!(got[..4 * w * 3] == data[..4 * w * 3]);
}

#[test]
fn partial_decode_of_a_truncated_rgba_file_keeps_the_leading_rows() {
    let (w, h) = (64usize, 64usize);
    let data = pattern(w * h * 4, 13);
    let original = Image::from_u8(w as u32, h as u32, ColorType::Rgba, data.clone()).unwrap();
    let bytes = original.to_png().unwrap();

    let cut = &bytes[..bytes.len() * 7 / 10];
    imgalifier::decode(cut).unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width() as usize, image.height() as usize), (w, h));
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..4 * w * 4] == data[..4 * w * 4]);
}

#[test]
fn partial_decode_of_a_truncated_gray_and_gray_alpha_file_keeps_the_leading_rows() {
    let (w, h) = (64usize, 64usize);
    for (color, seed) in [(ColorType::Gray, 17), (ColorType::GrayAlpha, 19)] {
        let channels = color.channels();
        let data = pattern(w * h * channels, seed);
        let original = Image::from_u8(w as u32, h as u32, color, data.clone()).unwrap();
        let bytes = original.to_png().unwrap();

        let cut = &bytes[..bytes.len() * 7 / 10];
        imgalifier::decode(cut).unwrap_err();
        let image = Decode::new(cut).partial(true).run().unwrap();
        assert_eq!((image.width() as usize, image.height() as usize), (w, h), "{color:?}");
        let Pixels::U8(got) = image.pixels() else {
            panic!("8-bit pixels expected")
        };
        assert!(got[..4 * w * channels] == data[..4 * w * channels], "{color:?}");
    }
}

#[test]
fn partial_decode_of_a_truncated_palette_file_keeps_the_leading_rows() {
    let (w, h) = (128usize, 128usize);
    let indices = pattern(w * h, 23);
    let data: Vec<u8> = indices
        .iter()
        .flat_map(|&v| {
            let c = (v % 5) as usize;
            [(c * 50) as u8, (c * 11) as u8, (c * 3) as u8]
        })
        .collect();
    let original = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone()).unwrap();
    let bytes = original.to_png().unwrap();
    assert!(bytes.windows(4).any(|w| w == b"PLTE"));

    let cut = &bytes[..bytes.len() * 7 / 10];
    imgalifier::decode(cut).unwrap_err();
    let image = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((image.width() as usize, image.height() as usize), (w, h));
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..4 * w * 3] == data[..4 * w * 3]);
}

#[test]
fn partial_decode_of_a_truncated_low_depth_gray_file_keeps_the_leading_rows() {
    let (w, h) = (256usize, 256usize);
    for (step, depth) in [(255u32, 1u8), (85, 2), (17, 4)] {
        let data: Vec<u8> = pattern(w * h, 31)
            .iter()
            .map(|&v| ((v as u32 % (255 / step + 1)) * step) as u8)
            .collect();
        let original = Image::from_u8(w as u32, h as u32, ColorType::Gray, data.clone()).unwrap();
        let bytes = original.encode(imgalifier::Encode::Png).unwrap();
        assert_eq!(bytes[24], depth, "step {step}");

        let cut = &bytes[..bytes.len() * 7 / 10];
        imgalifier::decode(cut).unwrap_err();
        let image = Decode::new(cut).partial(true).run().unwrap();
        assert_eq!((image.width() as usize, image.height() as usize), (w, h), "step {step}");
        let Pixels::U8(got) = image.pixels() else {
            panic!("8-bit pixels expected")
        };
        assert!(got[..4 * w] == data[..4 * w], "step {step}");
    }
}

#[test]
fn trailing_bytes_after_iend_do_not_change_the_decode() {
    let (w, h) = (40usize, 30usize);
    let data = pattern(w * h * 3, 5);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone())
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    for tail in [&b"\0"[..], &b"garbage after the end"[..], &[0u8; 64][..]] {
        let mut padded = bytes.clone();
        padded.extend_from_slice(tail);
        let image = imgalifier::decode(&padded).unwrap();
        let Pixels::U8(got) = image.pixels() else {
            panic!("8-bit pixels expected")
        };
        assert!(got == data.as_slice(), "tail of {} bytes", tail.len());
    }
}

#[test]
fn empty_idat_chunks_between_data_chunks_are_skipped() {
    let (w, h) = (48usize, 32usize);
    let data = pattern(w * h * 3, 9);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone())
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    let mut out = bytes[..8].to_vec();
    let mut idat = Vec::new();
    let mut pos = 8;
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = bytes[pos + 4..pos + 8].try_into().unwrap();
        let body = &bytes[pos + 8..pos + 8 + len];
        pos += 12 + len;
        match &kind {
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => {
                push_chunk(&mut out, *b"IDAT", &[]);
                for part in idat.chunks(50) {
                    push_chunk(&mut out, *b"IDAT", part);
                    push_chunk(&mut out, *b"IDAT", &[]);
                }
                push_chunk(&mut out, *b"IEND", &[]);
            }
            _ => push_chunk(&mut out, kind, body),
        }
    }
    let image = imgalifier::decode(&out).unwrap();
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got == data.as_slice());
}

#[test]
fn palette_encoding_for_few_colours() {
    for (colors, color) in [
        (2usize, ColorType::Rgb),
        (4, ColorType::Rgb),
        (13, ColorType::Rgba),
        (200, ColorType::Rgb),
        (256, ColorType::Rgba),
    ] {
        let channels = color.channels();
        let (w, h) = (37usize, 29usize);
        let mut data = Vec::new();
        for i in 0..w * h {
            let c = (i * 7 + i / w) % colors;
            let mut px = [(c * 5 % 256) as u8, (c * 11 % 256) as u8, (c * 3 % 256) as u8, 255];
            if colors == 13 {
                px[3] = (c * 20) as u8;
            }
            data.extend_from_slice(&px[..channels]);
        }
        let image = Image::from_u8(w as u32, h as u32, color, data).unwrap();
        let bytes = image.to_png().unwrap();
        assert!(
            colors > 16 || bytes.windows(4).any(|w| w == b"PLTE"),
            "{colors} colours should be indexed"
        );
        assert_eq!(
            imgalifier::Decode::new(&bytes).run().unwrap(),
            image,
            "{colors} {color:?}"
        );
        assert_same(&bytes, &format!("{colors} {color:?}"));
    }
    let many = Image::from_u8(
        30,
        30,
        ColorType::Rgb,
        (0..2700).map(|v| (v * 13 % 251) as u8).collect(),
    )
    .unwrap();
    assert!(!many.to_png().unwrap().windows(4).any(|w| w == b"PLTE"));
}

#[test]
fn interlaced_encoder_matches_png_crate() {
    for (w, h) in [(1usize, 1usize), (2, 3), (7, 5), (8, 8), (13, 29), (61, 37)] {
        for (color, deep) in [
            (ColorType::Gray, false),
            (ColorType::GrayAlpha, true),
            (ColorType::Rgb, false),
            (ColorType::Rgba, true),
        ] {
            let n = w * h * color.channels();
            let pixels = pattern(n * 2, (w * h) as u32);
            let image = if deep {
                Image::from_u16(
                    w as u32,
                    h as u32,
                    16,
                    color,
                    pixels.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect(),
                )
            } else {
                Image::from_u8(w as u32, h as u32, color, pixels[..n].to_vec())
            }
            .unwrap();
            let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
            assert_eq!(bytes[28], 1, "interlace flag");
            assert_eq!(
                imgalifier::Decode::new(&bytes).run().unwrap(),
                image,
                "{w}x{h} {color:?}"
            );
            assert_same(&bytes, &format!("{w}x{h} {color:?}"));
        }
    }
}

#[test]
fn fixed_filters_and_levels_are_read_back_by_png_crate() {
    use imgalifier::PngFilter::{Adaptive, Average, None, Paeth, Sub, Up};
    let (w, h) = (53usize, 29usize);
    for color in [ColorType::Gray, ColorType::Rgb, ColorType::Rgba] {
        let n = w * h * color.channels();
        let image = Image::from_u8(w as u32, h as u32, color, pattern(n, 7)[..n].to_vec()).unwrap();
        for filter in [Adaptive, None, Sub, Up, Average, Paeth] {
            for level in [0u8, 1, 6, 10] {
                let bytes = image.encode(imgalifier::Encode::PngWith { level, filter }).unwrap();
                assert_eq!(
                    imgalifier::Decode::new(&bytes).run().unwrap(),
                    image,
                    "{color:?} {filter:?} {level}"
                );
                assert_same(&bytes, &format!("{color:?} {filter:?} {level}"));
            }
        }
    }
}

#[test]
fn gray_with_few_levels_is_stored_at_a_low_depth_and_decodes_identically() {
    let (w, h) = (37usize, 11usize);
    for (step, depth) in [(255u32, 1u8), (85, 2), (17, 4), (3, 8)] {
        let data: Vec<u8> = (0..w * h)
            .map(|i| ((i as u32 * 7 % (255 / step + 1)) * step) as u8)
            .collect();
        let image = Image::from_u8(w as u32, h as u32, ColorType::Gray, data).unwrap();
        let bytes = image.encode(imgalifier::Encode::Png).unwrap();
        assert_eq!(bytes[24], depth, "step {step}");
        assert_eq!(imgalifier::Decode::new(&bytes).run().unwrap(), image, "step {step}");
        assert_same(&bytes, &format!("step {step}"));
    }
}

#[test]
fn large_images_take_the_banded_filter_path_and_stay_exact_for_every_filter() {
    use imgalifier::{Encode, PngFilter};
    let (w, h) = (1100u32, 1000u32);
    let n = (w * h) as usize * 4;
    let data: Vec<u8> = (0..n)
        .map(|i| {
            let (x, y) = ((i / 4) % w as usize, (i / 4) / w as usize);
            ((x * 3 + y * 5 + (i % 4) * 40) as u32 ^ ((x * y) as u32 >> 6)) as u8
        })
        .collect();
    let image = Image::from_u8(w, h, ColorType::Rgba, data).unwrap();
    for filter in [
        PngFilter::Adaptive,
        PngFilter::None,
        PngFilter::Sub,
        PngFilter::Up,
        PngFilter::Average,
        PngFilter::Paeth,
    ] {
        let bytes = image.encode(Encode::PngWith { level: 1, filter }).unwrap();
        assert_eq!(imgalifier::Decode::new(&bytes).run().unwrap(), image, "{filter:?}");
        let (rw, rh, color, pixels) = reference(&bytes).unwrap();
        assert_eq!((rw, rh, color), (w, h, ColorType::Rgba), "{filter:?}");
        assert_eq!(&pixels, image.pixels(), "{filter:?}");
    }
}

#[test]
fn large_sixteen_bit_images_stay_exact_for_every_filter() {
    use imgalifier::{Encode, PngFilter};
    let (w, h) = (700u32, 800u32);
    let n = (w * h) as usize * 3;
    let data: Vec<u16> = (0..n)
        .map(|i| {
            let (x, y) = ((i / 3) % w as usize, (i / 3) / w as usize);
            ((x * 93 + y * 61 + (i % 3) * 4001) as u32 ^ ((x * y) as u32 >> 3)) as u16
        })
        .collect();
    let image = Image::from_u16(w, h, 16, ColorType::Rgb, data).unwrap();
    for filter in [
        PngFilter::Adaptive,
        PngFilter::Sub,
        PngFilter::Up,
        PngFilter::Average,
        PngFilter::Paeth,
    ] {
        let bytes = image.encode(Encode::PngWith { level: 1, filter }).unwrap();
        assert_eq!(imgalifier::Decode::new(&bytes).run().unwrap(), image, "{filter:?}");
        let (rw, rh, color, pixels) = reference(&bytes).unwrap();
        assert_eq!((rw, rh, color), (w, h, ColorType::Rgb), "{filter:?}");
        assert_eq!(&pixels, image.pixels(), "{filter:?}");
    }
}

#[test]
fn large_interlaced_images_match_png_crate() {
    for (w, h, color) in [
        (1031usize, 777usize, ColorType::Rgb),
        (900, 1100, ColorType::Rgba),
        (1500, 600, ColorType::Gray),
    ] {
        let n = w * h * color.channels();
        let data: Vec<u8> = (0..n)
            .map(|i| {
                let (x, y) = ((i / color.channels()) % w, (i / color.channels()) / w);
                (x * 7 + y * 13 + (i % color.channels()) * 29) as u8 ^ ((x * y) >> 4) as u8
            })
            .collect();
        let image = Image::from_u8(w as u32, h as u32, color, data).unwrap();
        let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
        assert_eq!(bytes[28], 1, "interlace flag");
        assert_eq!(
            imgalifier::Decode::new(&bytes).run().unwrap(),
            image,
            "{w}x{h} {color:?}"
        );
        assert_same(&bytes, &format!("{w}x{h} {color:?}"));
    }
}

#[test]
fn large_low_depth_gray_images_decode_identically() {
    let (w, h) = (4000usize, 2200usize);
    for (step, depth) in [(255u32, 1u8), (85, 2), (17, 4)] {
        let levels = 255 / step + 1;
        let data: Vec<u8> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                (((x / 3 + y / 2 + (x * y) / 977) as u32 % levels) * step) as u8
            })
            .collect();
        let image = Image::from_u8(w as u32, h as u32, ColorType::Gray, data).unwrap();
        let bytes = image.encode(imgalifier::Encode::Png).unwrap();
        assert_eq!(bytes[24], depth, "step {step}");
        assert_eq!(imgalifier::Decode::new(&bytes).run().unwrap(), image, "step {step}");
        assert_same(&bytes, &format!("step {step}"));
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    let mut checked = kind.to_vec();
    checked.extend_from_slice(body);
    out.extend_from_slice(&checked);
    out.extend_from_slice(&crc32(&checked).to_be_bytes());
}

fn rechunk(bytes: &[u8], idat_size: usize) -> Vec<u8> {
    let mut out = bytes[..8].to_vec();
    let mut idat = Vec::new();
    let mut pos = 8;
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = bytes[pos + 4..pos + 8].try_into().unwrap();
        let body = &bytes[pos + 8..pos + 8 + len];
        pos += 12 + len;
        match &kind {
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => {
                for part in idat.chunks(idat_size) {
                    push_chunk(&mut out, *b"IDAT", part);
                }
                idat.clear();
                push_chunk(&mut out, *b"teSt", b"after the image data");
                push_chunk(&mut out, *b"tEXt", b"Comment\0chunked");
                push_chunk(&mut out, *b"IEND", &[]);
            }
            _ => {
                push_chunk(&mut out, kind, body);
                if &kind == b"IHDR" {
                    push_chunk(&mut out, *b"teSt", b"before the image data");
                }
            }
        }
    }
    out
}

#[test]
fn idat_split_into_tiny_chunks_with_unknown_chunks_decodes_identically() {
    for (w, h, color) in [
        (37usize, 29usize, ColorType::Rgb),
        (64, 48, ColorType::Rgba),
        (50, 50, ColorType::Gray),
    ] {
        let data = pattern(w * h * color.channels(), 11);
        let image = Image::from_u8(w as u32, h as u32, color, data).unwrap();
        for encode in [imgalifier::Encode::Png, imgalifier::Encode::PngInterlaced] {
            let bytes = image.encode(encode).unwrap();
            for idat_size in [1usize, 2, 7, 100] {
                let split = rechunk(&bytes, idat_size);
                let name = format!("{w}x{h} {color:?} idat {idat_size}");
                assert_eq!(imgalifier::Decode::new(&split).run().unwrap(), image, "{name}");
                assert_same(&split, &name);
            }
        }
    }
}

#[test]
fn large_sixteen_bit_interlaced_images_match_png_crate() {
    for (w, h, color) in [(613usize, 487usize, ColorType::Rgb), (800, 500, ColorType::Gray)] {
        let ch = color.channels();
        let data: Vec<u16> = (0..w * h * ch)
            .map(|i| {
                let (x, y) = ((i / ch) % w, (i / ch) / w);
                ((x * 97 + y * 53 + (i % ch) * 3001) as u32 ^ ((x * y) as u32 >> 2)) as u16
            })
            .collect();
        let image = Image::from_u16(w as u32, h as u32, 16, color, data).unwrap();
        let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
        assert_eq!(bytes[28], 1, "interlace flag");
        assert_eq!(
            imgalifier::Decode::new(&bytes).run().unwrap(),
            image,
            "{w}x{h} {color:?}"
        );
        assert_same(&bytes, &format!("{w}x{h} {color:?} 16-bit"));
    }
}

#[test]
fn sixteen_bit_idat_split_into_tiny_chunks_decodes_identically() {
    for (w, h, color) in [(33usize, 21usize, ColorType::Rgb), (40, 30, ColorType::GrayAlpha)] {
        let ch = color.channels();
        let data: Vec<u16> = (0..w * h * ch)
            .map(|i| ((i as u32 * 2477) ^ (i as u32 >> 3)) as u16)
            .collect();
        let image = Image::from_u16(w as u32, h as u32, 16, color, data).unwrap();
        for encode in [imgalifier::Encode::Png, imgalifier::Encode::PngInterlaced] {
            let bytes = image.encode(encode).unwrap();
            for idat_size in [1usize, 3, 64] {
                let split = rechunk(&bytes, idat_size);
                let name = format!("{w}x{h} {color:?} 16-bit idat {idat_size}");
                assert_eq!(imgalifier::Decode::new(&split).run().unwrap(), image, "{name}");
                assert_same(&split, &name);
            }
        }
    }
}

#[test]
fn bad_crc_in_an_ancillary_chunk_is_ignored_unless_it_is_critical() {
    let (w, h) = (24usize, 16usize);
    let data = pattern(w * h * 3, 9);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone())
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    let mut text = Vec::new();
    push_chunk(&mut text, *b"tEXt", b"Comment\0hello");
    let last = text.len() - 1;
    text[last] ^= 0xFF;
    let mut damaged = bytes[..33].to_vec();
    damaged.extend_from_slice(&text);
    damaged.extend_from_slice(&bytes[33..]);
    let image = imgalifier::decode(&damaged).unwrap();
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got == data.as_slice());
}

#[test]
fn bad_crc_in_a_critical_chunk_is_rejected() {
    let (w, h) = (24usize, 16usize);
    let data = pattern(w * h * 3, 11);
    let mut bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data)
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    let iend_crc_end = bytes.len() - 12;
    bytes[iend_crc_end - 1] ^= 0xFF;
    imgalifier::decode(&bytes).unwrap_err();
}

#[test]
fn missing_iend_chunk_still_decodes() {
    let (w, h) = (24usize, 16usize);
    let data = pattern(w * h * 3, 13);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone())
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    let cut = &bytes[..bytes.len() - 12];
    let image = imgalifier::decode(cut).unwrap();
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got == data.as_slice());
}

#[test]
fn unknown_ancillary_chunks_before_idat_are_skipped() {
    let (w, h) = (24usize, 16usize);
    let data = pattern(w * h * 3, 15);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone())
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    let mut extra = Vec::new();
    push_chunk(&mut extra, *b"teSt", b"private data");
    push_chunk(&mut extra, *b"zzZz", &[]);
    let mut padded = bytes[..33].to_vec();
    padded.extend_from_slice(&extra);
    padded.extend_from_slice(&bytes[33..]);
    let image = imgalifier::decode(&padded).unwrap();
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got == data.as_slice());
}

#[test]
fn unknown_ancillary_chunk_between_idat_and_iend_is_skipped() {
    let (w, h) = (24usize, 16usize);
    let data = pattern(w * h * 3, 17);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone())
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    let mut extra = Vec::new();
    push_chunk(&mut extra, *b"teSt", b"after the image data");
    let split = bytes.len() - 12;
    let mut padded = bytes[..split].to_vec();
    padded.extend_from_slice(&extra);
    padded.extend_from_slice(&bytes[split..]);
    let image = imgalifier::decode(&padded).unwrap();
    let Pixels::U8(got) = image.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got == data.as_slice());
}

#[test]
fn zero_or_oversized_dimensions_in_ihdr_are_rejected() {
    let (w, h) = (24usize, 16usize);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, pattern(w * h * 3, 19))
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    for (bad_w, bad_h) in [(0u32, 16u32), (24, 0), (0x8000_0000, 16), (24, u32::MAX)] {
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&bad_w.to_be_bytes());
        ihdr.extend_from_slice(&bad_h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        let mut patched = bytes[..8].to_vec();
        push_chunk(&mut patched, *b"IHDR", &ihdr);
        patched.extend_from_slice(&bytes[33..]);
        assert!(
            imgalifier::decode(&patched).is_err(),
            "{bad_w}x{bad_h} must be rejected"
        );
    }
}

#[test]
fn truncated_png_never_panics_and_is_rejected_at_every_cut() {
    let (w, h) = (24usize, 16usize);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, pattern(w * h * 3, 23))
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    for cut in 0..bytes.len() - 12 {
        assert!(
            imgalifier::decode(&bytes[..cut]).is_err(),
            "cut at {cut} must be rejected"
        );
    }
}

#[test]
fn png_without_any_idat_chunk_is_rejected() {
    let (w, h) = (24usize, 16usize);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, pattern(w * h * 3, 29))
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    let mut headerless = bytes[..33].to_vec();
    push_chunk(&mut headerless, *b"IEND", &[]);
    imgalifier::decode(&headerless).unwrap_err();
}

#[test]
fn invalid_colour_type_and_bit_depth_combinations_in_ihdr_are_rejected() {
    let (w, h) = (24usize, 16usize);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, pattern(w * h * 3, 31))
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    for (depth, colour) in [(4u8, 2u8), (1, 6), (8, 1), (8, 5), (3, 0), (8, 7), (0, 2), (32, 2)] {
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(h as u32).to_be_bytes());
        ihdr.extend_from_slice(&[depth, colour, 0, 0, 0]);
        let mut patched = bytes[..8].to_vec();
        push_chunk(&mut patched, *b"IHDR", &ihdr);
        patched.extend_from_slice(&bytes[33..]);
        assert!(
            imgalifier::decode(&patched).is_err(),
            "depth {depth} colour type {colour} must be rejected"
        );
    }
}

#[test]
fn unknown_compression_filter_or_interlace_method_in_ihdr_is_rejected() {
    let (w, h) = (24usize, 16usize);
    let bytes = Image::from_u8(w as u32, h as u32, ColorType::Rgb, pattern(w * h * 3, 37))
        .unwrap()
        .encode(imgalifier::Encode::Png)
        .unwrap();
    for (compression, filter, interlace) in [(1u8, 0u8, 0u8), (0, 1, 0), (0, 0, 2), (0, 0, 255)] {
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(h as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, compression, filter, interlace]);
        let mut patched = bytes[..8].to_vec();
        push_chunk(&mut patched, *b"IHDR", &ihdr);
        patched.extend_from_slice(&bytes[33..]);
        assert!(
            imgalifier::decode(&patched).is_err(),
            "methods {compression}/{filter}/{interlace} must be rejected"
        );
    }
}

#[test]
fn single_row_and_single_column_images_round_trip_for_every_colour_type() {
    for (w, h) in [(1usize, 1usize), (1, 37), (37, 1)] {
        for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
            let data = pattern(w * h * color.channels(), 77);
            let bytes = Image::from_u8(w as u32, h as u32, color, data.clone())
                .unwrap()
                .encode(imgalifier::Encode::Png)
                .unwrap();
            let image = imgalifier::decode(&bytes).unwrap();
            let Pixels::U8(got) = image.pixels() else {
                panic!("8-bit pixels expected")
            };
            assert!(got == data.as_slice(), "{w}x{h} {color:?}");
        }
    }
}

#[test]
fn single_row_and_single_column_sixteen_bit_images_round_trip_and_match_png_crate() {
    for (w, h) in [(1u32, 1u32), (1, 37), (37, 1)] {
        for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
            let n = (w * h) as usize * color.channels();
            let data: Vec<u16> = (0..n).map(|i| (i as u32 * 2549 + 11) as u16).collect();
            let image = Image::from_u16(w, h, 16, color, data).unwrap();
            let bytes = image.encode(imgalifier::Encode::Png).unwrap();
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{w}x{h} {color:?}");
            let (rw, rh, rcolor, pixels) = reference(&bytes).unwrap();
            assert_eq!((rw, rh, rcolor), (w, h, color), "{w}x{h} {color:?}");
            assert_eq!(&pixels, image.pixels(), "{w}x{h} {color:?}");
        }
    }
}

#[test]
fn low_depth_gray_images_with_every_row_remainder_round_trip_and_match_png_crate() {
    for (step, depth) in [(255u32, 1u8), (85, 2), (17, 4)] {
        let levels = 255 / step + 1;
        for w in 1usize..=17 {
            let h = 5usize;
            let data: Vec<u8> = (0..w * h).map(|i| ((i as u32 * 7 + 3) % levels * step) as u8).collect();
            let image = Image::from_u8(w as u32, h as u32, ColorType::Gray, data).unwrap();
            let bytes = image.encode(imgalifier::Encode::Png).unwrap();
            assert_eq!(bytes[24], depth, "step {step} width {w}");
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "step {step} width {w}");
            assert_same(&bytes, &format!("step {step} width {w}"));
        }
    }
}

#[test]
fn interlaced_images_up_to_nine_by_nine_with_empty_adam7_passes_match_png_crate() {
    for w in 1usize..=9 {
        for h in 1usize..=9 {
            let n = w * h * 3;
            let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, pattern(n, (w * 31 + h) as u32)).unwrap();
            let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{w}x{h}");
            assert_same(&bytes, &format!("{w}x{h}"));
        }
    }
}

#[test]
fn interlaced_sixteen_bit_rgba_images_with_empty_adam7_passes_match_png_crate() {
    for (w, h) in [(1u32, 1u32), (2, 3), (3, 2), (5, 5), (9, 7), (16, 1), (1, 16)] {
        let n = (w * h) as usize * 4;
        let data: Vec<u16> = (0..n).map(|i| (i as u32 * 4093 + 29) as u16).collect();
        let image = Image::from_u16(w, h, 16, ColorType::Rgba, data).unwrap();
        let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
        assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{w}x{h}");
        assert_same(&bytes, &format!("{w}x{h}"));
    }
}

#[test]
fn interlaced_eight_bit_gray_and_gray_alpha_images_with_empty_adam7_passes_match_png_crate() {
    for color in [ColorType::Gray, ColorType::GrayAlpha] {
        for (w, h) in [(1u32, 1u32), (2, 3), (3, 2), (5, 5), (9, 7), (16, 1), (1, 16)] {
            let n = (w * h) as usize * color.channels();
            let data: Vec<u8> = (0..n).map(|i| (i * 37 + 11) as u8).collect();
            let image = Image::from_u8(w, h, color, data).unwrap();
            let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{color:?} {w}x{h}");
            assert_same(&bytes, &format!("{color:?} {w}x{h}"));
        }
    }
}

#[test]
fn interlaced_eight_bit_rgb_and_rgba_images_with_empty_adam7_passes_match_png_crate() {
    for color in [ColorType::Rgb, ColorType::Rgba] {
        for (w, h) in [(1u32, 1u32), (2, 3), (3, 2), (5, 5), (9, 7), (16, 1), (1, 16)] {
            let n = (w * h) as usize * color.channels();
            let data: Vec<u8> = (0..n).map(|i| (i * 53 + 7) as u8).collect();
            let image = Image::from_u8(w, h, color, data).unwrap();
            let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{color:?} {w}x{h}");
            assert_same(&bytes, &format!("{color:?} {w}x{h}"));
        }
    }
}

#[test]
fn interlaced_sixteen_bit_gray_and_gray_alpha_images_with_empty_adam7_passes_match_png_crate() {
    for color in [ColorType::Gray, ColorType::GrayAlpha] {
        for (w, h) in [(1u32, 1u32), (2, 3), (3, 2), (5, 5), (9, 7), (16, 1), (1, 16)] {
            let n = (w * h) as usize * color.channels();
            let data: Vec<u16> = (0..n).map(|i| (i as u32 * 2713 + 41) as u16).collect();
            let image = Image::from_u16(w, h, 16, color, data).unwrap();
            let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{color:?} {w}x{h}");
            assert_same(&bytes, &format!("{color:?} {w}x{h}"));
        }
    }
}

#[test]
fn interlaced_sixteen_bit_rgb_images_with_empty_adam7_passes_match_png_crate() {
    for (w, h) in [(1u32, 1u32), (2, 3), (3, 2), (5, 5), (9, 7), (16, 1), (1, 16)] {
        let n = (w * h) as usize * ColorType::Rgb.channels();
        let data: Vec<u16> = (0..n).map(|i| (i as u32 * 3911 + 17) as u16).collect();
        let image = Image::from_u16(w, h, 16, ColorType::Rgb, data).unwrap();
        let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
        assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "Rgb {w}x{h}");
        assert_same(&bytes, &format!("Rgb {w}x{h}"));
    }
}

#[test]
fn interlaced_single_row_and_column_eight_bit_images_match_png_crate() {
    for color in [ColorType::Gray, ColorType::Rgb, ColorType::Rgba] {
        for (w, h) in [(1u32, 33u32), (33, 1), (1, 2), (2, 1)] {
            let n = (w * h) as usize * color.channels();
            let image = Image::from_u8(w, h, color, pattern(n, 7)[..n].to_vec()).unwrap();
            let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{color:?} {w}x{h}");
            assert_same(&bytes, &format!("{color:?} {w}x{h}"));
        }
    }
}

#[test]
fn interlaced_single_row_and_column_sixteen_bit_images_match_png_crate() {
    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
        for (w, h) in [(1u32, 33u32), (33, 1), (1, 2), (2, 1)] {
            let n = (w * h) as usize * color.channels();
            let data: Vec<u16> = (0..n).map(|i| (i as u16).wrapping_mul(2657).wrapping_add(11)).collect();
            let image = Image::from_u16(w, h, 16, color, data).unwrap();
            let bytes = image.encode(imgalifier::Encode::PngInterlaced).unwrap();
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{color:?} {w}x{h}");
            assert_same(&bytes, &format!("{color:?} {w}x{h}"));
        }
    }
}

#[test]
fn non_interlaced_sixteen_bit_wide_and_tall_images_match_png_crate() {
    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
        for (w, h) in [(1u32, 33u32), (33, 1), (257, 3), (3, 257)] {
            let n = (w * h) as usize * color.channels();
            let data: Vec<u16> = (0..n).map(|i| (i as u16).wrapping_mul(1237).wrapping_add(5)).collect();
            let image = Image::from_u16(w, h, 16, color, data).unwrap();
            let bytes = image.encode(imgalifier::Encode::Png).unwrap();
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{color:?} {w}x{h}");
            assert_same(&bytes, &format!("{color:?} {w}x{h}"));
        }
    }
}
