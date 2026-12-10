//! JPEG 2000 code-block styles of `Encode::Jpeg2000With` (bypass, reset, termination, causal, segmentation symbols):
//! decoded by our own decoder and by OpenJPEG (`opj_decompress`, skipped when it is missing).
#![cfg(feature = "jpeg2000")]
#![allow(clippy::unwrap_used, clippy::print_stderr, clippy::unreachable)]

use std::path::Path;
use std::process::Command;

use imgalifier::{ColorType, Encode, Image, Pixels, decode};

const STYLES: [u8; 9] = [0x01, 0x02, 0x04, 0x08, 0x20, 0x05, 0x0D, 0x2F, 0x27];

fn picture(w: u32, h: u32, bits: u8, color: ColorType) -> Image {
    let max = (1u32 << bits) - 1;
    let mut state = 12345u32;
    let samples: Vec<u16> = (0..w * h * color.channels() as u32)
        .map(|i| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (((i % w) * 5 + (state >> 20)) & max) as u16
        })
        .collect();
    Image::from_samples(w, h, bits, color, samples).unwrap()
}

#[test]
fn every_supported_style_round_trips() {
    for (bits, color) in [(8, ColorType::Gray), (12, ColorType::Gray), (8, ColorType::Rgb)] {
        let image = picture(70, 45, bits, color);
        for style in STYLES {
            for codeblock in [16u8, 64] {
                let how = Encode::Jpeg2000With {
                    resolutions: 3,
                    codeblock,
                    style,
                    tile: 0,
                };
                let stream = image.encode(how).unwrap();
                assert_eq!(
                    decode(&stream).unwrap(),
                    image,
                    "{bits} bit {color:?} style {style:#04x} block {codeblock}"
                );
            }
        }
    }
}

#[test]
fn unsupported_styles_are_refused() {
    let image = picture(8, 8, 8, ColorType::Gray);
    for style in [0x10, 0x40, 0x80] {
        let how = Encode::Jpeg2000With {
            resolutions: 1,
            codeblock: 64,
            style,
            tile: 0,
        };
        assert!(image.encode(how).is_err(), "{style:#04x}");
    }
}

#[test]
fn openjpeg_reads_the_styled_streams() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(70, 45, 8, ColorType::Gray);
    let Pixels::U8(expected) = image.pixels() else {
        unreachable!()
    };
    for style in STYLES {
        let path = dir.join(format!("style_{style:02x}.j2k"));
        let out = dir.join(format!("style_{style:02x}.pgm"));
        let how = Encode::Jpeg2000With {
            resolutions: 3,
            codeblock: 16,
            style,
            tile: 0,
        };
        std::fs::write(&path, image.encode(how).unwrap()).unwrap();
        let Ok(run) = Command::new("opj_decompress")
            .arg("-i")
            .arg(&path)
            .arg("-o")
            .arg(&out)
            .output()
        else {
            eprintln!("opj_decompress not installed, skipped");
            return;
        };
        assert!(
            run.status.success(),
            "style {style:#04x}: {}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let pgm = std::fs::read(&out).unwrap();
        assert_eq!(
            &pgm[pgm.len() - expected.len()..],
            expected.as_slice(),
            "style {style:#04x}"
        );
    }
}

const TILES: [u32; 4] = [8, 12, 20, 36];

#[test]
fn tiled_streams_round_trip() {
    for (bits, color) in [(8, ColorType::Gray), (12, ColorType::Rgb)] {
        let image = picture(70, 45, bits, color);
        for tile in TILES {
            for (codeblock, style) in [(8u8, 0u8), (16, 0x01), (64, 0x2F)] {
                let how = Encode::Jpeg2000With {
                    resolutions: 3,
                    codeblock,
                    style,
                    tile,
                };
                let stream = image.encode(how).unwrap();
                assert_eq!(
                    decode(&stream).unwrap(),
                    image,
                    "{bits} bit {color:?} tile {tile} block {codeblock}"
                );
            }
        }
    }
}

#[test]
fn tile_sizes_that_break_the_wavelet_alignment_are_refused() {
    let image = picture(40, 40, 8, ColorType::Gray);
    let how = Encode::Jpeg2000With {
        resolutions: 3,
        codeblock: 16,
        style: 0,
        tile: 10,
    };
    image.encode(how).unwrap_err();
}

#[test]
fn openjpeg_reads_the_tiled_streams() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(70, 45, 8, ColorType::Rgb);
    let Pixels::U8(expected) = image.pixels() else {
        unreachable!()
    };
    for tile in TILES {
        let path = dir.join(format!("tile_{tile}.j2k"));
        let out = dir.join(format!("tile_{tile}.ppm"));
        let how = Encode::Jpeg2000With {
            resolutions: 3,
            codeblock: 16,
            style: 0,
            tile,
        };
        std::fs::write(&path, image.encode(how).unwrap()).unwrap();
        let Ok(run) = Command::new("opj_decompress")
            .arg("-i")
            .arg(&path)
            .arg("-o")
            .arg(&out)
            .output()
        else {
            eprintln!("opj_decompress not installed, skipped");
            return;
        };
        assert!(
            run.status.success(),
            "tile {tile}: {}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let ppm = std::fs::read(&out).unwrap();
        assert_eq!(&ppm[ppm.len() - expected.len()..], expected.as_slice(), "tile {tile}");
    }
}
