//! Our HTJ2K streams read by `OpenJPH` (`ojph_expand`) and its files read by us; skipped when the tools are missing.
#![allow(clippy::unwrap_used, clippy::print_stderr, clippy::unreachable)]

use std::path::{Path, PathBuf};

use imagia::{ColorType, Encode, Image, Pixels, decode};

/// `OpenJPH` refuses codestreams with more than one quality layer (`docs/EXTERNAL_DEPS.md`).
const SINGLE_LAYER_ONLY: &str = "supports 1 quality layer only";

fn test_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/htj2k_openjph");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn picture(w: u32, h: u32, color: ColorType) -> Image {
    let channels = color.channels();
    let mut state = 7u32;
    let mut pixels = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for c in 0..channels as u32 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = state >> 28;
                pixels.push(((x * 3 + y * 2 + c * 40 + noise) & 0xFF) as u8);
            }
        }
    }
    Image::new(w, h, 8, color, Pixels::U8(pixels)).unwrap()
}

fn ext(color: ColorType) -> &'static str {
    if color == ColorType::Gray { "pgm" } else { "ppm" }
}

fn expand(path: &Path, out: &Path) -> Option<Vec<u8>> {
    expand_with("ojph_expand".as_ref(), path, out)
}

fn expand_with(tool: &Path, path: &Path, out: &Path) -> Option<Vec<u8>> {
    let status = crate::external::command(tool)
        .arg("-i")
        .arg(path)
        .arg("-o")
        .arg(out)
        .output()
        .ok()?;
    let stderr = String::from_utf8_lossy(&status.stderr);
    if stderr.contains("error while loading shared libraries") || stderr.contains(SINGLE_LAYER_ONLY) {
        return None;
    }
    assert!(
        status.status.success(),
        "ojph_expand failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&status.stderr)
    );
    Some(std::fs::read(out).unwrap())
}

fn netpbm_samples(bytes: &[u8]) -> &[u8] {
    let mut at = 0;
    let mut fields = 0;
    while fields < 4 {
        while bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        while !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        fields += 1;
    }
    &bytes[at + 1..]
}

#[test]
fn openjph_reads_lossless_streams() {
    let dir = test_dir();
    for (name, w, h, color) in [
        ("gray", 61, 47, ColorType::Gray),
        ("rgb", 70, 33, ColorType::Rgb),
        ("small", 5, 3, ColorType::Gray),
    ] {
        let image = picture(w, h, color);
        for (variant, how) in [
            (
                "rpcl",
                Encode::Htj2k {
                    decompositions: 3,
                    rpcl: true,
                },
            ),
            (
                "lrcp",
                Encode::Htj2k {
                    decompositions: 3,
                    rpcl: false,
                },
            ),
            (
                "flat",
                Encode::Htj2k {
                    decompositions: 0,
                    rpcl: false,
                },
            ),
        ] {
            let path = dir.join(format!("{name}_{variant}.j2c"));
            std::fs::write(&path, image.encode(how).unwrap()).unwrap();
            let out = dir.join(format!("{name}_{variant}.{}", ext(color)));
            let Some(pnm) = expand(&path, &out) else {
                eprintln!("ojph_expand not installed, skipped");
                return;
            };
            let Pixels::U8(expected) = image.pixels() else {
                unreachable!()
            };
            assert_eq!(netpbm_samples(&pnm), expected.as_slice(), "{name} {variant}");
        }
    }
}

#[test]
fn openjph_reads_lossy_streams_close_to_our_decoder() {
    let dir = test_dir();
    let image = picture(64, 48, ColorType::Rgb);
    let path = dir.join("lossy.j2c");
    let bytes = image
        .encode(Encode::Htj2kLossy {
            quality: 90,
            decompositions: 3,
        })
        .unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let Some(pnm) = expand(&path, &dir.join("lossy.ppm")) else {
        eprintln!("ojph_expand not installed, skipped");
        return;
    };
    let ours = decode(&bytes).unwrap();
    let Pixels::U8(ours) = ours.pixels() else {
        unreachable!()
    };
    let theirs = netpbm_samples(&pnm);
    assert_eq!(theirs.len(), ours.len());
    let worst = theirs.iter().zip(ours).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
    assert!(worst <= 2, "OpenJPH and our decoder differ by {worst}");
}

#[test]
fn openjph_reads_12_and_16_bit_streams() {
    let dir = test_dir();
    for bits in [12u8, 16] {
        let max = u32::from(u16::MAX >> (16 - bits));
        let samples: Vec<u16> = (0..40 * 30u32)
            .map(|i| ((i * 97 + (i % 7) * 311) % (max + 1)) as u16)
            .collect();
        let image = Image::new(40, 30, bits, ColorType::Gray, Pixels::U16(samples.clone())).unwrap();
        let path = dir.join(format!("gray{bits}.j2c"));
        std::fs::write(&path, image.encode(Encode::HTJ2K_DEFAULT).unwrap()).unwrap();
        let Some(pgm) = expand(&path, &dir.join(format!("gray{bits}.pgm"))) else {
            eprintln!("ojph_expand not installed, skipped");
            return;
        };
        let theirs: Vec<u16> = netpbm_samples(&pgm)
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(theirs, samples, "{bits} bit");
    }
}

#[test]
fn our_decoder_reads_openjph_lossless_files() {
    let dir = test_dir();
    for (name, color, magic) in [("g", ColorType::Gray, "P5"), ("c", ColorType::Rgb, "P6")] {
        let image = picture(53, 41, color);
        let Pixels::U8(samples) = image.pixels() else {
            unreachable!()
        };
        let mut pnm = format!("{magic}\n53 41\n255\n").into_bytes();
        pnm.extend_from_slice(samples);
        let source = dir.join(format!("src_{name}.{}", ext(color)));
        std::fs::write(&source, pnm).unwrap();
        for order in ["LRCP", "RPCL", "CPRL"] {
            let path = dir.join(format!("ojph_{name}_{order}.j2c"));
            let run = crate::external::command("ojph_compress")
                .args(["-i"])
                .arg(&source)
                .arg("-o")
                .arg(&path)
                .args(["-prog_order", order, "-num_decomps", "4", "-reversible", "true"])
                .output();
            let Ok(run) = run else {
                eprintln!("ojph_compress not installed, skipped");
                return;
            };
            assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
            let decoded = decode(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(decoded.pixels(), image.pixels(), "{name} {order}");
        }
    }
}

#[test]
fn refined_streams_decode_like_openjph_and_stay_close_to_the_source() {
    let dir = test_dir();
    // the packaged OpenJPH 0.26.0 decodes the significance propagation pass differently from OpenJPH master
    let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/tools/openjph-build/src/apps/ojph_expand/ojph_expand");
    let tool = if tool.exists() {
        tool
    } else {
        PathBuf::from("ojph_expand_master_missing")
    };
    for (name, w, h, color) in [
        ("rgb", 64, 48, ColorType::Rgb),
        ("gray", 97, 71, ColorType::Gray),
        ("small", 9, 7, ColorType::Gray),
    ] {
        let image = picture(w, h, color);
        let Pixels::U8(source) = image.pixels() else {
            unreachable!()
        };
        for quality in [95u8, 60] {
            let bytes = image
                .encode(Encode::Htj2kLossyRefined {
                    quality,
                    decompositions: 3,
                })
                .unwrap();
            let plain = image
                .encode(Encode::Htj2kLossy {
                    quality,
                    decompositions: 3,
                })
                .unwrap();
            assert!(
                w < 20 || bytes.len() < plain.len(),
                "{name} q{quality}: {} >= {}",
                bytes.len(),
                plain.len()
            );
            let decoded = decode(&bytes).unwrap();
            let Pixels::U8(ours) = decoded.pixels() else {
                unreachable!()
            };
            let mean = source
                .iter()
                .zip(ours)
                .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                .sum::<u64>() as f64
                / source.len() as f64;
            assert!(
                mean < if quality > 80 { 3.0 } else { 12.0 },
                "{name} q{quality}: mean error {mean}"
            );
            let path = dir.join(format!("refined_{name}_{quality}.j2c"));
            std::fs::write(&path, &bytes).unwrap();
            let Some(pnm) = expand_with(
                &tool,
                &path,
                &dir.join(format!("refined_{name}_{quality}.{}", ext(color))),
            ) else {
                eprintln!("ojph_expand not installed, skipped");
                return;
            };
            let theirs = netpbm_samples(&pnm);
            assert_eq!(theirs.len(), ours.len());
            let worst = theirs.iter().zip(ours).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
            assert!(
                worst <= 2,
                "{name} q{quality}: OpenJPH and our decoder differ by {worst}"
            );
        }
    }
}

#[test]
fn two_layer_refined_streams_decode_like_the_single_layer_ones() {
    let dir = test_dir();
    let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/tools/openjph-build/src/apps/ojph_expand/ojph_expand");
    for (name, w, h, color) in [("rgb", 64, 48, ColorType::Rgb), ("gray", 97, 71, ColorType::Gray)] {
        let image = picture(w, h, color);
        for quality in [95u8, 60] {
            let single = image
                .encode(Encode::Htj2kLossyRefined {
                    quality,
                    decompositions: 3,
                })
                .unwrap();
            let layered = image
                .encode(Encode::Htj2kLossyRefinedLayers {
                    quality,
                    decompositions: 3,
                })
                .unwrap();
            assert_eq!(
                decode(&layered).unwrap(),
                decode(&single).unwrap(),
                "{name} q{quality}: layers change the picture"
            );
            let path = dir.join(format!("layers_{name}_{quality}.j2c"));
            std::fs::write(&path, &layered).unwrap();
            if !tool.exists() {
                eprintln!("OpenJPH master not built, skipped");
                continue;
            }
            let Some(pnm) = expand_with(
                &tool,
                &path,
                &dir.join(format!("layers_{name}_{quality}.{}", ext(color))),
            ) else {
                continue;
            };
            let Pixels::U8(ours) = decode(&layered).unwrap().pixels().clone() else {
                unreachable!()
            };
            let worst = netpbm_samples(&pnm)
                .iter()
                .zip(&ours)
                .map(|(&a, &b)| a.abs_diff(b))
                .max()
                .unwrap();
            assert!(worst <= 2, "{name} q{quality}: OpenJPH differs by {worst}");
        }
    }
}

#[test]
fn precincts_round_trip_and_openjph_reads_them() {
    let dir = test_dir();
    let mut openjph = true;
    for color in [ColorType::Gray, ColorType::Rgb] {
        let image = picture(150, 93, color);
        for precinct in [2_u8, 5, 6, 9, 15] {
            for order in 0..5 {
                for tile in [0, 64] {
                    let how = Encode::Htj2kPrecincts {
                        decompositions: 3,
                        precinct,
                        tile,
                        order,
                        quality: None,
                    };
                    let stream = image.encode(how).unwrap();
                    let label = format!("{color:?} precinct {precinct} order {order} tile {tile}");
                    assert_eq!(decode(&stream).unwrap(), image, "{label}");
                    if !openjph {
                        continue;
                    }
                    let path = dir.join(format!("precincts_{color:?}_{precinct}_{order}_{tile}.j2c"));
                    std::fs::write(&path, &stream).unwrap();
                    let Some(pnm) = expand(&path, &path.with_extension(ext(color))) else {
                        eprintln!("ojph_expand not installed, skipped");
                        openjph = false;
                        continue;
                    };
                    let Pixels::U8(expected) = image.pixels() else {
                        unreachable!()
                    };
                    assert_eq!(netpbm_samples(&pnm), expected.as_slice(), "OpenJPH {label}");
                }
            }
        }
    }
}

#[test]
fn lossy_precincts_decode_like_the_same_stream_without() {
    let image = picture(150, 93, ColorType::Rgb);
    let plain = decode(
        &image
            .encode(Encode::Htj2kLossy {
                quality: 70,
                decompositions: 3,
            })
            .unwrap(),
    )
    .unwrap();
    for precinct in [3_u8, 6] {
        let how = Encode::Htj2kPrecincts {
            decompositions: 3,
            precinct,
            tile: 0,
            order: 2,
            quality: Some(70),
        };
        assert_eq!(
            decode(&image.encode(how).unwrap()).unwrap(),
            plain,
            "precinct {precinct}"
        );
    }
}
