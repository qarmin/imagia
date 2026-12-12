//! Every committed TIFF variant, truncated and with single bytes damaged, must decode to an error or an image, never to `Error::Panic`.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use imagia::{Decode, Error, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

fn check(name: &str, what: &str, bytes: &[u8], problems: &mut Vec<String>) {
    if let Err(Error::Panic { codec, message }) = Decode::new(bytes).limits(LIMITS).run() {
        problems.push(format!("{name} ({what}): {codec} panicked: {message}"));
    }
}

#[test]
fn damaged_committed_tiff_files_never_panic() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiff");
    let files: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&path).unwrap())
        })
        .collect();
    eprintln!("{} TIFF files", files.len());
    assert!(!files.is_empty());
    let problems = crate::par::for_each(&files, |(name, bytes), problems| {
        let step = (bytes.len() / 400).max(1);
        for len in (0..bytes.len()).step_by(step).chain(0..bytes.len().min(256)) {
            check(name, &format!("truncated to {len}"), &bytes[..len], problems);
        }
        for at in (0..bytes.len()).step_by(step).chain(0..bytes.len().min(256)) {
            for value in [0x00, 0xFF, bytes[at] ^ 0x80] {
                let mut copy = bytes.clone();
                copy[at] = value;
                check(name, &format!("byte {at} set to {value:#x}"), &copy, problems);
            }
        }
    });
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn damaged_many_strip_files_never_panic_in_the_parallel_batches() {
    use imagia::{ColorType, Encode, Image, TiffCompression};

    let (w, h) = (900u32, 700u32);
    let mut state = 0x9E37_79B9u32;
    let data: Vec<u8> = (0..(w * h * 3) as usize)
        .map(|i| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            if i % 3 == 0 {
                (state & 0xFF) as u8
            } else {
                (i / 900 % 251) as u8
            }
        })
        .collect();
    let image = Image::from_u8(w, h, ColorType::Rgb, data).unwrap();
    let mut problems = Vec::new();
    for compression in [
        TiffCompression::None,
        TiffCompression::Lzw,
        TiffCompression::PackBits,
        TiffCompression::Deflate,
    ] {
        let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
        let name = format!("{compression:?}");
        let step = (bytes.len() / 60).max(1);
        for len in (0..bytes.len()).step_by(step) {
            check(&name, &format!("truncated to {len}"), &bytes[..len], &mut problems);
        }
        for at in (0..bytes.len()).step_by(step) {
            for value in [0x00, 0xFF, bytes[at] ^ 0x55] {
                let mut copy = bytes.clone();
                copy[at] = value;
                check(&name, &format!("byte {at} set to {value:#x}"), &copy, &mut problems);
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn damaged_tiled_and_bigtiff_files_never_panic() {
    use imagia::{ColorType, Encode, Image, TiffCompression};

    let (w, h) = (300u32, 200u32);
    let data: Vec<u8> = (0..(w * h * 3) as usize).map(|i| ((i * 7) ^ (i / 300)) as u8).collect();
    let image = Image::from_u8(w, h, ColorType::Rgb, data).unwrap();
    let mut problems = Vec::new();
    for compression in [
        TiffCompression::None,
        TiffCompression::Lzw,
        TiffCompression::PackBits,
        TiffCompression::Deflate,
    ] {
        let variants = [
            ("tiled", Encode::TiffTiled { compression, tile: 64 }),
            (
                "bigtiff strips",
                Encode::BigTiff {
                    compression,
                    tile: None,
                },
            ),
            (
                "bigtiff tiles",
                Encode::BigTiff {
                    compression,
                    tile: Some(32),
                },
            ),
        ];
        for (label, encode) in variants {
            let bytes = image.encode(encode).unwrap();
            let name = format!("{label} {compression:?}");
            let step = (bytes.len() / 150).max(1);
            for len in (0..bytes.len()).step_by(step).chain(0..bytes.len().min(200)) {
                check(&name, &format!("truncated to {len}"), &bytes[..len], &mut problems);
            }
            for at in (0..bytes.len()).step_by(step).chain(0..bytes.len().min(200)) {
                for value in [0x00, 0xFF, bytes[at] ^ 0x55] {
                    let mut copy = bytes.clone();
                    copy[at] = value;
                    check(&name, &format!("byte {at} set to {value:#x}"), &copy, &mut problems);
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn damaged_sixteen_bit_gray_and_rgba_tiffs_never_panic() {
    use imagia::{ColorType, Encode, Image, TiffCompression};

    let (w, h) = (120u32, 90u32);
    let gray16: Vec<u16> = (0..(w * h) as usize)
        .map(|i| ((i * 37) ^ (i / 120 * 301)) as u16)
        .collect();
    let rgba8: Vec<u8> = (0..(w * h * 4) as usize).map(|i| ((i * 5) ^ (i / 480)) as u8).collect();
    let images = [
        ("gray16", Image::from_u16(w, h, 16, ColorType::Gray, gray16).unwrap()),
        ("rgba8", Image::from_u8(w, h, ColorType::Rgba, rgba8).unwrap()),
    ];
    let mut problems = Vec::new();
    for (label, image) in &images {
        for compression in [
            TiffCompression::None,
            TiffCompression::Lzw,
            TiffCompression::PackBits,
            TiffCompression::Deflate,
        ] {
            let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
            let name = format!("{label} {compression:?}");
            let step = (bytes.len() / 150).max(1);
            for len in (0..bytes.len()).step_by(step).chain(0..bytes.len().min(200)) {
                check(&name, &format!("truncated to {len}"), &bytes[..len], &mut problems);
            }
            for at in (0..bytes.len()).step_by(step).chain(0..bytes.len().min(200)) {
                for value in [0x00, 0xFF, bytes[at] ^ 0x55] {
                    let mut copy = bytes.clone();
                    copy[at] = value;
                    check(&name, &format!("byte {at} set to {value:#x}"), &copy, &mut problems);
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn partial_decode_skips_damaged_strips_and_keeps_the_rest() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (900usize, 700usize);
    let data: Vec<u8> = (0..w * h * 3).map(|i| ((i / (w * 3)) * 7 + i % 3) as u8).collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone()).unwrap();
    for compression in [TiffCompression::None, TiffCompression::Deflate] {
        let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
        let mut damaged = bytes.clone();
        let at = bytes.len() * 3 / 4;
        damaged[at..at + 64].fill(0xA5);
        let image = Decode::new(&damaged).partial(true).run().unwrap();
        assert_eq!(
            (image.width() as usize, image.height() as usize),
            (w, h),
            "{compression:?}"
        );
        let Pixels::U8(got) = image.pixels() else {
            panic!("8-bit pixels expected")
        };
        assert!(
            got[..w * 3] == data[..w * 3],
            "{compression:?}: the first row must survive"
        );

        let intact = Decode::new(&bytes).partial(true).run().unwrap();
        assert!(intact == Decode::new(&bytes).run().unwrap(), "{compression:?}");
    }
}

#[test]
fn partial_decode_of_a_truncated_file_keeps_the_strips_before_the_cut() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (900usize, 700usize);
    let data: Vec<u8> = (0..w * h * 3).map(|i| ((i / (w * 3)) * 7 + i % 3) as u8).collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone()).unwrap();
    let bytes = image
        .encode(Encode::TiffWith {
            compression: TiffCompression::None,
        })
        .unwrap();
    let cut = &bytes[..bytes.len() * 3 / 5];
    Decode::new(cut).run().unwrap_err();

    let kept = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((kept.width() as usize, kept.height() as usize), (w, h));
    let Pixels::U8(got) = kept.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..w * 3] == data[..w * 3], "the first row must survive");
    assert!(
        got[(h - 1) * w * 3..].iter().all(|&b| b == 0),
        "the last row lies beyond the cut"
    );
}

#[test]
fn partial_decode_of_a_truncated_deflate_file_keeps_the_strips_before_the_cut() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (900usize, 700usize);
    let mut state = 0x2545_F491u32;
    let data: Vec<u8> = (0..w * h * 3)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / (w * 3)) as u8).wrapping_mul(3).wrapping_add((state >> 29) as u8)
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone()).unwrap();
    let bytes = image
        .encode(Encode::TiffWith {
            compression: TiffCompression::Deflate,
        })
        .unwrap();
    let cut = &bytes[..bytes.len() * 3 / 5];
    Decode::new(cut).run().unwrap_err();

    let kept = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((kept.width() as usize, kept.height() as usize), (w, h));
    let Pixels::U8(got) = kept.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..w * 3] == data[..w * 3], "the first row must survive");
    assert!(
        got[(h - 1) * w * 3..].iter().all(|&b| b == 0),
        "the last row lies beyond the cut"
    );
}

#[test]
fn partial_decode_of_a_truncated_lzw_or_packbits_file_keeps_the_strips_before_the_cut() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (900usize, 700usize);
    let mut state = 0x1357_9BDFu32;
    let data: Vec<u8> = (0..w * h * 3)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / (w * 3)) as u8).wrapping_mul(3).wrapping_add((state >> 29) as u8)
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.clone()).unwrap();
    for compression in [TiffCompression::Lzw, TiffCompression::PackBits] {
        let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
        let cut = &bytes[..bytes.len() * 3 / 5];
        assert!(Decode::new(cut).run().is_err(), "{compression:?}");

        let kept = Decode::new(cut).partial(true).run().unwrap();
        assert_eq!(
            (kept.width() as usize, kept.height() as usize),
            (w, h),
            "{compression:?}"
        );
        let Pixels::U8(got) = kept.pixels() else {
            panic!("8-bit pixels expected")
        };
        assert!(
            got[..w * 3] == data[..w * 3],
            "{compression:?}: the first row must survive"
        );
        assert!(
            got[(h - 1) * w * 3..].iter().all(|&b| b == 0),
            "{compression:?}: the last row lies beyond the cut"
        );
    }
}

#[test]
fn partial_decode_of_a_truncated_gray_file_keeps_the_strips_before_the_cut() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (1200usize, 900usize);
    let mut state = 0x0BAD_5EEDu32;
    let data: Vec<u8> = (0..w * h)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / w) as u8).wrapping_mul(3).wrapping_add((state >> 29) as u8)
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Gray, data.clone()).unwrap();
    for compression in [TiffCompression::None, TiffCompression::Deflate] {
        let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
        let cut = &bytes[..bytes.len() * 3 / 5];
        assert!(Decode::new(cut).run().is_err(), "{compression:?}");

        let kept = Decode::new(cut).partial(true).run().unwrap();
        assert_eq!(
            (kept.width() as usize, kept.height() as usize),
            (w, h),
            "{compression:?}"
        );
        let Pixels::U8(got) = kept.pixels() else {
            panic!("8-bit pixels expected")
        };
        assert!(got[..w] == data[..w], "{compression:?}: the first row must survive");
        assert!(
            got[(h - 1) * w..].iter().all(|&b| b == 0),
            "{compression:?}: the last row lies beyond the cut"
        );
    }
}

#[test]
fn partial_decode_of_a_truncated_tiled_file_keeps_the_tiles_before_the_cut() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (1024usize, 1024usize);
    let mut state = 0x0DEC_0DEDu32;
    let data: Vec<u8> = (0..w * h)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / w) as u8).wrapping_mul(3).wrapping_add((state >> 29) as u8)
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Gray, data.clone()).unwrap();
    let bytes = image
        .encode(Encode::TiffTiled {
            compression: TiffCompression::None,
            tile: 256,
        })
        .unwrap();
    let cut = &bytes[..bytes.len() * 3 / 5];
    Decode::new(cut).run().unwrap_err();

    let kept = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((kept.width() as usize, kept.height() as usize), (w, h));
    let Pixels::U8(got) = kept.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..256] == data[..256], "the first tile row must survive");
    assert!(
        got[(h - 1) * w..].iter().all(|&b| b == 0),
        "the last row lies beyond the cut"
    );
}

#[test]
fn partial_decode_of_a_truncated_compressed_tiled_file_keeps_the_leading_tile_row() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (1024usize, 1024usize);
    let mut state = 0x7117_ED01u32;
    let data: Vec<u8> = (0..w * h)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / w) as u8).wrapping_mul(3).wrapping_add((state >> 29) as u8)
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Gray, data.clone()).unwrap();
    for compression in [
        TiffCompression::Deflate,
        TiffCompression::Lzw,
        TiffCompression::PackBits,
    ] {
        let bytes = image.encode(Encode::TiffTiled { compression, tile: 256 }).unwrap();
        let cut = &bytes[..bytes.len() * 3 / 5];
        Decode::new(cut).run().unwrap_err();

        let kept = Decode::new(cut).partial(true).run().unwrap();
        assert_eq!((kept.width() as usize, kept.height() as usize), (w, h));
        let Pixels::U8(got) = kept.pixels() else {
            panic!("8-bit pixels expected")
        };
        assert!(got[..256] == data[..256], "the first tile must survive");
        assert!(
            got[(h - 1) * w..].iter().all(|&b| b == 0),
            "the last row lies beyond the cut"
        );
    }
}

#[test]
fn partial_decode_of_a_truncated_sixteen_bit_file_keeps_the_strips_before_the_cut() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (900usize, 700usize);
    let mut state = 0x16B1_7D0Cu32;
    let data: Vec<u16> = (0..w * h)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((i / w) as u16).wrapping_mul(7).wrapping_add((state >> 20) as u16)
        })
        .collect();
    let image = Image::from_u16(w as u32, h as u32, 16, ColorType::Gray, data.clone()).unwrap();
    let bytes = image
        .encode(Encode::TiffWith {
            compression: TiffCompression::None,
        })
        .unwrap();
    let cut = &bytes[..bytes.len() * 3 / 5];
    Decode::new(cut).run().unwrap_err();

    let kept = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((kept.width() as usize, kept.height() as usize), (w, h));
    let Pixels::U16(got) = kept.pixels() else {
        panic!("16-bit pixels expected")
    };
    assert!(got[..w] == data[..w], "the first row must survive");
    assert!(
        got[(h - 1) * w..].iter().all(|&s| s == 0),
        "the last row lies beyond the cut"
    );
}

#[test]
fn partial_decode_of_a_truncated_rgba_file_keeps_the_strips_before_the_cut() {
    use imagia::{ColorType, Encode, Image, Pixels, TiffCompression};

    let (w, h) = (700usize, 500usize);
    let mut state = 0x4B6A_0021u32;
    let data: Vec<u8> = (0..w * h * 4)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgba, data.clone()).unwrap();
    let bytes = image
        .encode(Encode::TiffWith {
            compression: TiffCompression::None,
        })
        .unwrap();
    let cut = &bytes[..bytes.len() * 3 / 5];
    Decode::new(cut).run().unwrap_err();

    let kept = Decode::new(cut).partial(true).run().unwrap();
    assert_eq!((kept.width() as usize, kept.height() as usize), (w, h));
    let Pixels::U8(got) = kept.pixels() else {
        panic!("8-bit pixels expected")
    };
    assert!(got[..w * 4] == data[..w * 4], "the first row must survive");
    assert!(
        got[(h - 1) * w * 4..].iter().all(|&s| s == 0),
        "the last row lies beyond the cut"
    );
}
