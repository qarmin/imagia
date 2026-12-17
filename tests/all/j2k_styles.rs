//! JPEG 2000 code-block styles of `Encode::Jpeg2000With` (bypass, reset, termination, causal, segmentation symbols):
//! decoded by our own decoder and by `OpenJPEG` (`opj_decompress`, skipped when it is missing).
#![cfg(feature = "jpeg2000")]
#![allow(clippy::unwrap_used, clippy::print_stderr, clippy::unreachable)]

use std::path::Path;

use imagia::{ColorType, Encode, Image, Pixels, TilePartSplit, decode};

const STYLES: [u8; 12] = [0x01, 0x02, 0x04, 0x08, 0x20, 0x05, 0x0D, 0x2F, 0x27, 0x10, 0x14, 0x3F];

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
                    layers: 1,
                    order: 0,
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
    for style in [0x40, 0x80] {
        let how = Encode::Jpeg2000With {
            resolutions: 1,
            codeblock: 64,
            style,
            tile: 0,
            layers: 1,
            order: 0,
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
            layers: 1,
            order: 0,
        };
        std::fs::write(&path, image.encode(how).unwrap()).unwrap();
        let Ok(run) = crate::external::command("opj_decompress")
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
                    layers: 1,
                    order: 0,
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
fn tile_sizes_off_the_wavelet_grid_round_trip() {
    for (bits, color) in [(8, ColorType::Gray), (12, ColorType::Rgb)] {
        let image = picture(70, 45, bits, color);
        for tile in [69u32, 33, 13, 10, 7, 1] {
            let how = Encode::Jpeg2000With {
                resolutions: 4,
                codeblock: 16,
                style: 0,
                tile,
                layers: 1,
                order: 0,
            };
            assert_eq!(
                decode(&image.encode(how).unwrap()).unwrap(),
                image,
                "{bits} bit {color:?} tile {tile}"
            );
        }
    }
}

#[test]
fn odd_tiles_read_in_openjpeg_lossless_lossy_and_ht() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(70, 45, 8, ColorType::Rgb);
    let Pixels::U8(expected) = image.pixels() else {
        unreachable!()
    };
    let cases = [
        (
            "lossless",
            Encode::Jpeg2000With {
                resolutions: 4,
                codeblock: 16,
                style: 0,
                tile: 13,
                layers: 1,
                order: 0,
            },
            true,
        ),
        (
            "lossy",
            Encode::Jpeg2000LossyTiled {
                quality: 100,
                resolutions: 4,
                codeblock: 16,
                tile: 13,
                parts: 1,
            },
            false,
        ),
        (
            "ht",
            Encode::Htj2kTiled {
                decompositions: 3,
                rpcl: false,
                quality: None,
                tile: 21,
                parts: 1,
            },
            true,
        ),
        (
            "htlossy",
            Encode::Htj2kTiled {
                decompositions: 3,
                rpcl: true,
                quality: Some(100),
                tile: 21,
                parts: 1,
            },
            false,
        ),
    ];
    for (name, how, exact) in cases {
        let stream = image.encode(how).unwrap();
        let own = decode(&stream).unwrap();
        let Pixels::U8(own_samples) = own.pixels() else {
            unreachable!()
        };
        let own_error = own_samples
            .iter()
            .zip(expected)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(
            if exact { own_error == 0 } else { own_error <= 4 },
            "{name}: own decoder error {own_error}"
        );
        let path = dir.join(format!("odd_{name}.j2k"));
        let out = dir.join(format!("odd_{name}.ppm"));
        std::fs::write(&path, stream).unwrap();
        let Ok(run) = crate::external::command("opj_decompress")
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
            "{name}: {}{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        let ppm = std::fs::read(&out).unwrap();
        let decoded = &ppm[ppm.len() - expected.len()..];
        let error = decoded.iter().zip(expected).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(
            if exact { error == 0 } else { error <= 4 },
            "{name}: OpenJPEG error {error}"
        );
    }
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
            layers: 1,
            order: 0,
        };
        std::fs::write(&path, image.encode(how).unwrap()).unwrap();
        let Ok(run) = crate::external::command("opj_decompress")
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

#[test]
fn layered_streams_round_trip() {
    for (bits, color) in [(8, ColorType::Gray), (12, ColorType::Rgb)] {
        let image = picture(70, 45, bits, color);
        for layers in [2u8, 3, 7, 20] {
            for (codeblock, style, tile) in [(16u8, 0u8, 0u32), (64, 0x04, 0), (8, 0x2A, 0), (16, 0, 12)] {
                let how = Encode::Jpeg2000With {
                    resolutions: 3,
                    codeblock,
                    style,
                    tile,
                    layers,
                    order: 0,
                };
                let stream = image.encode(how).unwrap();
                assert_eq!(
                    decode(&stream).unwrap(),
                    image,
                    "{bits} bit {color:?} {layers} layers style {style:#04x} tile {tile}"
                );
            }
        }
    }
}

#[test]
fn layers_are_refused_with_bypass() {
    let image = picture(16, 16, 8, ColorType::Gray);
    let how = Encode::Jpeg2000With {
        resolutions: 2,
        codeblock: 16,
        style: 0x01,
        tile: 0,
        layers: 2,
        order: 0,
    };
    image.encode(how).unwrap_err();
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    let mse = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / a.len() as f64;
    if mse == 0.0 {
        99.0
    } else {
        10.0 * (255.0f64 * 255.0 / mse).log10()
    }
}

#[test]
fn openjpeg_reads_every_layer_prefix_with_growing_quality() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = (96u32, 80u32);
    let samples: Vec<u8> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            (128.0 + 90.0 * ((x as f32) * 0.11).sin() * ((y as f32) * 0.07).cos() + ((x * 7 + y * 13) % 11) as f32)
                as u8
        })
        .collect();
    let image = Image::from_u8(w, h, ColorType::Gray, samples.clone()).unwrap();
    for style in [0u8, 0x04] {
        let layers = 5u8;
        let path = dir.join(format!("layers_{style:02x}.j2k"));
        let how = Encode::Jpeg2000With {
            resolutions: 4,
            codeblock: 16,
            style,
            tile: 0,
            layers,
            order: 0,
        };
        std::fs::write(&path, image.encode(how).unwrap()).unwrap();
        let mut previous = 0.0;
        for used in 1..=layers {
            let out = dir.join(format!("layers_{style:02x}_{used}.pgm"));
            let Ok(run) = crate::external::command("opj_decompress")
                .arg("-i")
                .arg(&path)
                .arg("-o")
                .arg(&out)
                .args(["-l", &used.to_string()])
                .output()
            else {
                eprintln!("opj_decompress not installed, skipped");
                return;
            };
            assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
            let pgm = std::fs::read(&out).unwrap();
            let quality = psnr(&pgm[pgm.len() - samples.len()..], &samples);
            assert!(
                quality >= previous,
                "style {style:#04x}: {used} layers {quality:.1} dB after {previous:.1}"
            );
            previous = quality;
        }
        assert_eq!(previous, 99.0, "all layers are lossless");
    }
}

#[test]
fn every_progression_order_round_trips_and_opens_in_openjpeg() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(70, 45, 8, ColorType::Rgb);
    let Pixels::U8(expected) = image.pixels() else {
        unreachable!()
    };
    for order in 0..=4u8 {
        for (layers, tile) in [(1u8, 0u32), (3, 0), (2, 20)] {
            let how = Encode::Jpeg2000With {
                resolutions: 3,
                codeblock: 16,
                style: 0,
                tile,
                layers,
                order,
            };
            let stream = image.encode(how).unwrap();
            assert_eq!(
                decode(&stream).unwrap(),
                image,
                "order {order} layers {layers} tile {tile}"
            );
            let path = dir.join(format!("order_{order}_{layers}_{tile}.j2k"));
            let out = dir.join(format!("order_{order}_{layers}_{tile}.ppm"));
            std::fs::write(&path, &stream).unwrap();
            let Ok(run) = crate::external::command("opj_decompress")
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
                "order {order}: {}",
                String::from_utf8_lossy(&run.stderr)
            );
            let ppm = std::fs::read(&out).unwrap();
            assert_eq!(
                &ppm[ppm.len() - expected.len()..],
                expected.as_slice(),
                "order {order} layers {layers}"
            );
        }
    }
}

#[test]
fn progression_orders_above_four_are_refused() {
    let image = picture(8, 8, 8, ColorType::Gray);
    let how = Encode::Jpeg2000With {
        resolutions: 2,
        codeblock: 16,
        style: 0,
        tile: 0,
        layers: 1,
        order: 5,
    };
    image.encode(how).unwrap_err();
}

#[test]
fn tile_parts_round_trip_and_read_in_openjpeg() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(70, 45, 8, ColorType::Rgb);
    let Pixels::U8(expected) = image.pixels() else {
        unreachable!()
    };
    for (tile, layers, order, parts) in [
        (0u32, 1u8, 0u8, 2u8),
        (0, 1, 2, 4),
        (32, 3, 0, 3),
        (32, 2, 1, 255),
        (13, 1, 4, 5),
    ] {
        let how = Encode::Jpeg2000TileParts {
            resolutions: 3,
            codeblock: 16,
            tile,
            layers,
            order,
            parts,
        };
        let stream = image.encode(how).unwrap();
        let sot = stream.windows(2).filter(|w| w == &[0xFF, 0x90]).count();
        assert!(sot > 1, "tile {tile} parts {parts}: {sot} tile-parts");
        let name = format!("{tile}_{layers}_{order}_{parts}");
        assert_eq!(decode(&stream).unwrap(), image, "own decoder {name}");
        let path = dir.join(format!("parts_{name}.j2k"));
        let out = dir.join(format!("parts_{name}.ppm"));
        std::fs::write(&path, stream).unwrap();
        let Ok(run) = crate::external::command("opj_decompress")
            .arg("-i")
            .arg(&path)
            .arg("-o")
            .arg(&out)
            .output()
        else {
            eprintln!("opj_decompress not installed, skipped");
            return;
        };
        assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
        let ppm = std::fs::read(&out).unwrap();
        assert_eq!(&ppm[ppm.len() - expected.len()..], expected, "OpenJPEG {name}");
    }
}

#[test]
fn lossy_tile_parts_decode_like_a_single_part() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(70, 45, 8, ColorType::Rgb);
    for (tile, ht) in [(0u32, false), (32, false), (0, true), (32, true)] {
        let lossy = |parts| {
            if ht {
                Encode::Htj2kTiled {
                    decompositions: 2,
                    rpcl: false,
                    quality: Some(80),
                    tile,
                    parts,
                }
            } else {
                Encode::Jpeg2000LossyTiled {
                    quality: 80,
                    resolutions: 3,
                    codeblock: 16,
                    tile,
                    parts,
                }
            }
        };
        let single = image.encode(lossy(1)).unwrap();
        let split = image.encode(lossy(3)).unwrap();
        let sot = split.windows(2).filter(|w| w == &[0xFF, 0x90]).count();
        assert!(sot >= 3, "tile {tile}: {sot} tile-parts");
        let expected = decode(&single).unwrap();
        assert_eq!(decode(&split).unwrap(), expected, "own decoder, tile {tile} ht {ht}");
        let path = dir.join(format!("lossy_parts_{tile}_{ht}.j2k"));
        let out = dir.join(format!("lossy_parts_{tile}_{ht}.ppm"));
        std::fs::write(&path, split).unwrap();
        let Ok(run) = crate::external::command("opj_decompress")
            .arg("-i")
            .arg(&path)
            .arg("-o")
            .arg(&out)
            .output()
        else {
            eprintln!("opj_decompress not installed, skipped");
            return;
        };
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        let Pixels::U8(samples) = expected.pixels() else {
            unreachable!()
        };
        let ppm = std::fs::read(&out).unwrap();
        let theirs = &ppm[ppm.len() - samples.len()..];
        let worst = samples.iter().zip(theirs).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 2, "OpenJPEG tile {tile}: worst difference {worst}");
    }
}

#[test]
fn tile_parts_cut_at_resolution_and_layer_boundaries() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(70, 45, 8, ColorType::Rgb);
    let Pixels::U8(expected) = image.pixels() else {
        unreachable!()
    };
    let sot_count = |stream: &[u8]| stream.windows(2).filter(|w| w == &[0xFF, 0x90]).count();
    for (tile, layers, order, split, parts) in [
        (0u32, 1u8, 1u8, TilePartSplit::Resolution, 3usize),
        (0, 3, 0, TilePartSplit::Layer, 3),
        (32, 3, 1, TilePartSplit::Layer, 6 * 9),
        (0, 2, 2, TilePartSplit::Resolution, 3),
    ] {
        let how = Encode::Jpeg2000TilePartsAt {
            resolutions: 3,
            codeblock: 16,
            tile,
            layers,
            order,
            split,
        };
        let stream = image.encode(how).unwrap();
        let name = format!("{tile}_{layers}_{order}_{split:?}");
        assert_eq!(sot_count(&stream), parts, "tile-parts of {name}");
        assert_eq!(decode(&stream).unwrap(), image, "own decoder {name}");
        let path = dir.join(format!("split_{name}.j2k"));
        let out = dir.join(format!("split_{name}.ppm"));
        std::fs::write(&path, stream).unwrap();
        let Ok(run) = crate::external::command("opj_decompress")
            .arg("-i")
            .arg(&path)
            .arg("-o")
            .arg(&out)
            .output()
        else {
            eprintln!("opj_decompress not installed, skipped");
            return;
        };
        assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
        let ppm = std::fs::read(&out).unwrap();
        assert_eq!(&ppm[ppm.len() - expected.len()..], expected, "OpenJPEG {name}");
    }
    let too_many = Encode::Jpeg2000TilePartsAt {
        resolutions: 3,
        codeblock: 16,
        tile: 0,
        layers: 100,
        order: 1,
        split: TilePartSplit::Layer,
    };
    image.encode(too_many).unwrap_err();
}

#[test]
fn layers_by_distortion_round_trip_and_read_in_openjpeg() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/j2k_styles");
    std::fs::create_dir_all(&dir).unwrap();
    let image = picture(70, 45, 8, ColorType::Rgb);
    for (quality, tile, layers, order) in [(None, 0u32, 3u8, 0u8), (None, 32, 4, 2), (Some(85), 0, 3, 1)] {
        let stream = image
            .encode(Encode::Jpeg2000Layered {
                resolutions: 3,
                codeblock: 16,
                tile,
                layers,
                order,
                quality,
            })
            .unwrap();
        let name = format!("{tile}_{layers}_{order}_{}", quality.unwrap_or(0));
        let own = decode(&stream).unwrap();
        if quality.is_none() {
            assert_eq!(own, image, "own decoder {name}");
        }
        let path = dir.join(format!("rd_{name}.j2k"));
        let out = dir.join(format!("rd_{name}.ppm"));
        std::fs::write(&path, &stream).unwrap();
        let Ok(run) = crate::external::command("opj_decompress")
            .arg("-i")
            .arg(&path)
            .arg("-o")
            .arg(&out)
            .output()
        else {
            eprintln!("opj_decompress not installed, skipped");
            return;
        };
        assert!(run.status.success(), "{name}: {}", String::from_utf8_lossy(&run.stderr));
        let ppm = std::fs::read(&out).unwrap();
        let Pixels::U8(expected) = own.pixels() else {
            unreachable!()
        };
        let drift = ppm[ppm.len() - expected.len()..]
            .iter()
            .zip(expected)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(
            drift <= if quality.is_none() { 0 } else { 2 },
            "OpenJPEG {name} differs by {drift}"
        );
    }
    image
        .encode(Encode::Jpeg2000Layered {
            resolutions: 3,
            codeblock: 16,
            tile: 0,
            layers: 3,
            order: 0,
            quality: None,
        })
        .unwrap();
}
