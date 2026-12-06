//! TIFF encoder compressions and multi-page files against the own decoder, the tiff crate and libtiff's tiffcp.
#![allow(clippy::unwrap_used)]
use std::path::Path;
use std::process::Command;

use imgalifier::{ColorType, Decode, Encode, Frame, Image, TiffCompression, encode_frames};

const COMPRESSIONS: [TiffCompression; 4] = [
    TiffCompression::None,
    TiffCompression::Lzw,
    TiffCompression::PackBits,
    TiffCompression::Deflate,
];

fn sample_image(w: u32, h: u32, color: ColorType, sixteen: bool, kind: u32) -> Image {
    let n = (w * h) as usize * color.channels();
    let mut state = 0x1234_5678u32 ^ kind;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let value = |i: usize, noise: u32| -> u32 {
        match kind {
            0 => noise,
            1 => (i as u32 / 3) % 251,
            2 => 77,
            _ => ((i / 5) % 4 * 60) as u32 + (noise & 3),
        }
    };
    if sixteen {
        let data: Vec<u16> = (0..n)
            .map(|i| ((value(i, next()) & 0xFF) * 257).wrapping_add(i as u32 & 1) as u16)
            .collect();
        Image::from_u16(w, h, 16, color, data).unwrap()
    } else {
        let data: Vec<u8> = (0..n).map(|i| value(i, next()) as u8).collect();
        Image::from_u8(w, h, color, data).unwrap()
    }
}

#[test]
fn every_compression_round_trips() {
    for compression in COMPRESSIONS {
        for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
            for sixteen in [false, true] {
                for (kind, (w, h)) in [
                    (0, (310, 190)),
                    (1, (97, 61)),
                    (2, (1, 1)),
                    (3, (500, 300)),
                    (0, (13, 1)),
                ] {
                    let image = sample_image(w, h, color, sixteen, kind);
                    let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
                    let back = imgalifier::decode(&bytes).unwrap();
                    assert_eq!(
                        back, image,
                        "{compression:?} {color:?} 16={sixteen} kind {kind} {w}x{h}"
                    );
                }
            }
        }
    }
}

#[test]
fn default_encoder_is_unchanged_deflate() {
    let image = sample_image(50, 40, ColorType::Rgb, false, 1);
    assert_eq!(
        image.encode(Encode::Tiff).unwrap(),
        image
            .encode(Encode::TiffWith {
                compression: TiffCompression::Deflate
            })
            .unwrap()
    );
}

#[test]
fn tiff_crate_reads_every_compression() {
    for compression in COMPRESSIONS {
        for (kind, color) in [(0, ColorType::Rgb), (3, ColorType::Rgba), (1, ColorType::Gray)] {
            let image = sample_image(333, 211, color, false, kind);
            let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
            let mut decoder = tiff::decoder::Decoder::new(std::io::Cursor::new(&bytes)).unwrap();
            let tiff::decoder::DecodingResult::U8(theirs) = decoder.read_image().unwrap() else {
                panic!("not 8-bit");
            };
            assert_eq!(&theirs[..], image.as_u8().unwrap(), "{compression:?} {color:?}");
        }
    }
}

fn frames_of(images: &[Image]) -> Vec<Frame> {
    images
        .iter()
        .map(|image| Frame {
            image: image.clone(),
            delay_ms: 0,
        })
        .collect()
}

#[test]
fn multi_page_round_trip() {
    let pages = [
        sample_image(40, 30, ColorType::Rgb, false, 1),
        sample_image(17, 90, ColorType::Gray, true, 0),
        sample_image(64, 64, ColorType::Rgba, false, 3),
    ];
    for compression in COMPRESSIONS {
        let bytes = encode_frames(&frames_of(&pages), Encode::TiffWith { compression }, 0).unwrap();
        let back = Decode::new(&bytes).frames().unwrap();
        assert_eq!(back.len(), 3, "{compression:?}");
        for (a, b) in pages.iter().zip(&back) {
            assert_eq!(a, &b.image, "{compression:?}");
        }
        assert_eq!(&imgalifier::decode(&bytes).unwrap(), &pages[0]);
    }
}

#[test]
fn libtiff_reads_and_copies_our_files() {
    if Command::new("tiffcp").output().is_err() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/tiff_enc");
    std::fs::create_dir_all(&dir).unwrap();
    let pages = [
        sample_image(300, 120, ColorType::Rgb, false, 0),
        sample_image(70, 33, ColorType::Gray, true, 1),
        sample_image(64, 64, ColorType::Rgba, false, 3),
    ];
    for compression in COMPRESSIONS {
        let src = dir.join(format!("{compression:?}.tif"));
        let dst = dir.join(format!("{compression:?}-copy.tif"));
        std::fs::write(
            &src,
            encode_frames(&frames_of(&pages), Encode::TiffWith { compression }, 0).unwrap(),
        )
        .unwrap();
        let out = Command::new("tiffcp")
            .args(["-c", "none"])
            .arg(&src)
            .arg(&dst)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{compression:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let copy = Decode::new(&std::fs::read(&dst).unwrap()).frames().unwrap();
        assert_eq!(copy.len(), 3);
        for (a, b) in pages.iter().zip(&copy) {
            assert_eq!(a, &b.image, "{compression:?}");
        }
    }
}

#[test]
fn damaged_page_chains_do_not_panic_or_loop() {
    let pages = [
        sample_image(20, 20, ColorType::Gray, false, 1),
        sample_image(10, 10, ColorType::Gray, false, 1),
    ];
    let mut bytes = encode_frames(&frames_of(&pages), Encode::Tiff, 0).unwrap();
    for at in 0..bytes.len().min(400) {
        let saved = bytes[at];
        bytes[at] ^= 0xFF;
        let _ = Decode::new(&bytes).limits(imgalifier::Limits::default()).frames();
        bytes[at] = saved;
    }
    let first_ifd_end = u32::from_le_bytes(bytes[8 + 2 + 11 * 12..8 + 2 + 11 * 12 + 4].try_into().unwrap());
    assert!(first_ifd_end > 0);
    bytes[8 + 2 + 11 * 12..8 + 2 + 11 * 12 + 4].copy_from_slice(&8u32.to_le_bytes());
    assert_eq!(
        Decode::new(&bytes)
            .limits(imgalifier::Limits::default())
            .frames()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn tiled_files_round_trip_and_libtiff_reads_them() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/tiff_tiles");
    std::fs::create_dir_all(&dir).unwrap();
    let have_tiffcp = Command::new("tiffcp").output().is_ok();
    for compression in COMPRESSIONS {
        for (color, sixteen, kind, (w, h), tile) in [
            (ColorType::Rgb, false, 0, (100u32, 70u32), 16u16),
            (ColorType::Gray, true, 1, (33, 33), 32),
            (ColorType::Rgba, false, 3, (64, 64), 64),
            (ColorType::GrayAlpha, false, 1, (17, 5), 16),
            (ColorType::Rgb, false, 2, (200, 130), 48),
        ] {
            let image = sample_image(w, h, color, sixteen, kind);
            let bytes = image.encode(Encode::TiffTiled { compression, tile }).unwrap();
            let label = format!("{compression:?} {color:?} 16={sixteen} {w}x{h} tile {tile}");
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{label}");
            if have_tiffcp {
                let (src, dst) = (dir.join("in.tif"), dir.join("out.tif"));
                std::fs::write(&src, &bytes).unwrap();
                let status = Command::new("tiffcp")
                    .args(["-c", "none", "-s"])
                    .arg(&src)
                    .arg(&dst)
                    .status()
                    .unwrap();
                assert!(status.success(), "tiffcp rejects {label}");
                assert_eq!(
                    imgalifier::decode(&std::fs::read(&dst).unwrap()).unwrap(),
                    image,
                    "{label}"
                );
            }
        }
    }
    let image = sample_image(20, 20, ColorType::Rgb, false, 0);
    image
        .encode(Encode::TiffTiled {
            compression: TiffCompression::None,
            tile: 20,
        })
        .unwrap_err();
}

#[test]
fn bigtiff_round_trips_and_libtiff_reads_it() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/tiff_big");
    std::fs::create_dir_all(&dir).unwrap();
    let have_tiffcp = Command::new("tiffcp").output().is_ok();
    for compression in COMPRESSIONS {
        for (color, sixteen, kind, (w, h), tile) in [
            (ColorType::Rgb, false, 0, (310u32, 190u32), None),
            (ColorType::Rgba, true, 1, (97, 61), None),
            (ColorType::Gray, false, 3, (500, 300), None),
            (ColorType::GrayAlpha, true, 0, (13, 1), None),
            (ColorType::Rgb, false, 1, (100, 70), Some(32u16)),
            (ColorType::Rgba, false, 0, (1, 1), None),
        ] {
            let image = sample_image(w, h, color, sixteen, kind);
            let bytes = image.encode(Encode::BigTiff { compression, tile }).unwrap();
            let label = format!("{compression:?} {color:?} 16={sixteen} {w}x{h} tile {tile:?}");
            assert_eq!(&bytes[..4], b"II+\0", "{label}");
            assert_eq!(imgalifier::decode(&bytes).unwrap(), image, "{label}");
            if have_tiffcp {
                let (src, dst) = (dir.join("in.tif"), dir.join("out.tif"));
                std::fs::write(&src, &bytes).unwrap();
                let status = Command::new("tiffcp")
                    .args(["-c", "none", "-s"])
                    .arg(&src)
                    .arg(&dst)
                    .status()
                    .unwrap();
                assert!(status.success(), "tiffcp rejects {label}");
                assert_eq!(
                    imgalifier::decode(&std::fs::read(&dst).unwrap()).unwrap(),
                    image,
                    "{label}"
                );
            }
        }
    }
}

#[test]
fn low_depth_gray_round_trips_in_every_compression() {
    for bits in [1u8, 2, 4] {
        for (w, h) in [(1u32, 1u32), (13, 7), (64, 40)] {
            let max = (1u16 << bits) - 1;
            let data: Vec<u8> = (0..w * h).map(|i| ((i * 5 + i / w) as u16 % (max + 1)) as u8).collect();
            let image = Image::new(w, h, bits, ColorType::Gray, imgalifier::Pixels::U8(data)).unwrap();
            for compression in COMPRESSIONS {
                let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
                assert_eq!(
                    Decode::new(&bytes).run().unwrap(),
                    image,
                    "{bits}-bit {w}x{h} {compression:?}"
                );
            }
        }
    }
}

#[test]
fn ccitt_g4_round_trips_and_libtiff_reads_it() {
    let (w, h) = (203u32, 77u32);
    let mut state = 7u32;
    let mut bits = Vec::new();
    for y in 0..h {
        for x in 0..w {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let block = (x / 17 + y / 5) % 2 == 0;
            let noisy = state >> 28 == 0;
            bits.push(u16::from(block != noisy));
        }
    }
    let image = Image::from_samples(w, h, 1, ColorType::Gray, bits).unwrap();
    let bytes = image
        .encode(Encode::TiffWith {
            compression: TiffCompression::CcittG4,
        })
        .unwrap();
    let back = imgalifier::decode(&bytes).unwrap();
    assert_eq!(back.as_u8(), image.as_u8());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/tiff_g4");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("in.tif"), &bytes).unwrap();
    if let Ok(status) = Command::new("tiffcp")
        .args(["-c", "none"])
        .arg(dir.join("in.tif"))
        .arg(dir.join("out.tif"))
        .status()
    {
        assert!(status.success());
        let raw = imgalifier::decode(&std::fs::read(dir.join("out.tif")).unwrap()).unwrap();
        assert_eq!(raw.as_u8(), image.as_u8());
    }
}

#[test]
fn many_strip_files_round_trip_through_the_parallel_batches() {
    for compression in COMPRESSIONS {
        for (kind, color, sixteen, (w, h)) in [
            (0, ColorType::Rgb, false, (1100, 700)),
            (3, ColorType::Rgba, false, (900, 800)),
            (0, ColorType::Gray, true, (1300, 600)),
            (1, ColorType::Rgb, true, (700, 900)),
        ] {
            let image = sample_image(w, h, color, sixteen, kind);
            let bytes = image.encode(Encode::TiffWith { compression }).unwrap();
            let back = imgalifier::decode(&bytes).unwrap();
            assert_eq!(
                back, image,
                "{compression:?} {color:?} 16={sixteen} kind {kind} {w}x{h}"
            );
        }
    }
}

#[test]
fn many_tile_files_round_trip_through_the_parallel_batches() {
    for compression in COMPRESSIONS {
        for (kind, color, sixteen, (w, h), tile) in [
            (0, ColorType::Rgb, false, (1100u32, 700u32), 64u16),
            (3, ColorType::Rgba, false, (900, 800), 128),
            (0, ColorType::Gray, true, (1300, 600), 32),
        ] {
            let image = sample_image(w, h, color, sixteen, kind);
            let bytes = image.encode(Encode::TiffTiled { compression, tile }).unwrap();
            let back = imgalifier::decode(&bytes).unwrap();
            assert_eq!(
                back, image,
                "{compression:?} {color:?} 16={sixteen} kind {kind} {w}x{h} tile {tile}"
            );
        }
    }
}

#[test]
fn thread_count_does_not_change_the_decoded_pixels() {
    let image = sample_image(1100, 700, ColorType::Rgb, false, 0);
    let strips = image
        .encode(Encode::TiffWith {
            compression: TiffCompression::Deflate,
        })
        .unwrap();
    let tiles = image
        .encode(Encode::TiffTiled {
            compression: TiffCompression::Deflate,
            tile: 64,
        })
        .unwrap();
    for bytes in [strips, tiles] {
        for threads in [0, 1, 2, 3, 64] {
            let back = Decode::new(&bytes).threads(threads).run().unwrap();
            assert_eq!(back, image, "threads {threads}");
        }
    }
}

#[test]
fn thread_count_does_not_change_pixels_for_every_compression_and_depth() {
    for compression in COMPRESSIONS {
        for (color, sixteen) in [
            (ColorType::Gray, false),
            (ColorType::Rgb, true),
            (ColorType::Rgba, false),
        ] {
            let image = sample_image(517, 301, color, sixteen, 1);
            let files = [
                image.encode(Encode::TiffWith { compression }).unwrap(),
                image.encode(Encode::TiffTiled { compression, tile: 64 }).unwrap(),
                image
                    .encode(Encode::BigTiff {
                        compression,
                        tile: Some(32),
                    })
                    .unwrap(),
            ];
            for bytes in files {
                for threads in [1, 2, 5] {
                    let back = Decode::new(&bytes).threads(threads).run().unwrap();
                    assert_eq!(back, image, "{compression:?} {color:?} 16={sixteen} threads {threads}");
                }
            }
        }
    }
}

#[test]
fn tiff_crate_reads_tiled_and_bigtiff_files() {
    for compression in COMPRESSIONS {
        if compression == TiffCompression::Lzw {
            // tiff 0.11 reports "no lzw end code found" for tiled LZW files, also for ones written by libtiff and
            // ImageMagick; libtiff reads ours in `tiled_files_round_trip_and_libtiff_reads_them`
            continue;
        }
        for (kind, color, (w, h)) in [(0, ColorType::Rgb, (333u32, 211u32)), (1, ColorType::Gray, (130, 97))] {
            let image = sample_image(w, h, color, false, kind);
            let tiled = image.encode(Encode::TiffTiled { compression, tile: 64 }).unwrap();
            let big_strips = image
                .encode(Encode::BigTiff {
                    compression,
                    tile: None,
                })
                .unwrap();
            let big_tiles = image
                .encode(Encode::BigTiff {
                    compression,
                    tile: Some(32),
                })
                .unwrap();
            for (name, bytes) in [
                ("tiled", tiled),
                ("bigtiff strips", big_strips),
                ("bigtiff tiles", big_tiles),
            ] {
                let mut decoder = tiff::decoder::Decoder::new(std::io::Cursor::new(&bytes)).unwrap();
                let tiff::decoder::DecodingResult::U8(theirs) = decoder
                    .read_image()
                    .unwrap_or_else(|e| panic!("{name} {compression:?} {color:?} {w}x{h}: {e}"))
                else {
                    panic!("not 8-bit");
                };
                assert_eq!(
                    &theirs[..],
                    image.as_u8().unwrap(),
                    "{name} {compression:?} {color:?} {w}x{h}"
                );
            }
        }
    }
}
