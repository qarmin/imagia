//! JPEG restart intervals: the same pixels as without them, and libjpeg's djpeg reads the file.
#![cfg(feature = "jpeg")]
#![allow(clippy::unwrap_used)]

use std::process::Command;

use imgalifier::{ColorType, Encode, Image, Subsampling};

fn picture(w: u32, h: u32, color: ColorType) -> Image {
    let n = color.channels();
    let data = (0..(w * h) as usize * n)
        .map(|i| ((i / n % w as usize) * 5 + (i / n / w as usize) * 3 + (i % n) * 40) as u8)
        .collect();
    Image::from_u8(w, h, color, data).unwrap()
}

#[test]
fn restart_intervals_keep_the_pixels() {
    for color in [ColorType::Gray, ColorType::Rgb] {
        for subsampling in [Subsampling::S444, Subsampling::S420, Subsampling::S422] {
            let image = picture(75, 53, color);
            let plain = imgalifier::decode(
                &image
                    .encode(Encode::Jpeg {
                        quality: 80,
                        subsampling,
                    })
                    .unwrap(),
            )
            .unwrap();
            for (interval, optimize) in [(1u16, false), (3, false), (7, true), (1000, false), (2, true)] {
                let bytes = image
                    .encode(Encode::JpegRestart {
                        quality: 80,
                        subsampling,
                        interval,
                        optimize,
                    })
                    .unwrap();
                assert!(bytes.windows(2).any(|w| w == [0xFF, 0xDD]));
                let back = imgalifier::decode(&bytes).unwrap();
                assert_eq!(
                    back, plain,
                    "{color:?} {subsampling:?} interval {interval} optimize {optimize}"
                );
                let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
                std::fs::create_dir_all(&dir).unwrap();
                let path = dir.join("restart.jpg");
                std::fs::write(&path, &bytes).unwrap();
                if let Ok(out) = Command::new("djpeg").args(["-pnm"]).arg(&path).output() {
                    assert!(
                        out.status.success(),
                        "djpeg rejected {interval} {optimize}: {}",
                        String::from_utf8_lossy(&out.stderr)
                    );
                    assert!(
                        out.stderr.is_empty(),
                        "djpeg warned: {}",
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
            }
        }
    }
}

#[test]
fn twelve_bit_encoder_round_trips_and_ffmpeg_reads_it() {
    for color in [ColorType::Gray, ColorType::Rgb] {
        for subsampling in [Subsampling::S444, Subsampling::S420] {
            let (w, h) = (45u32, 37u32);
            let n = color.channels();
            let data: Vec<u16> = (0..(w * h) as usize * n)
                .map(|i| (((i / n % w as usize) * 80 + (i / n / w as usize) * 40 + (i % n) * 500) % 4096) as u16)
                .collect();
            let image = Image::from_u16(w, h, 12, color, data).unwrap();
            let bytes = image
                .encode(Encode::Jpeg12 {
                    quality: 95,
                    subsampling,
                })
                .unwrap();
            let back = imgalifier::decode(&bytes).unwrap();
            assert_eq!((back.width(), back.height(), back.bits()), (w, h, 12));
            let (a, b) = (image.samples_u16(), back.samples_u16());
            let mean = a.iter().zip(&b).map(|(&x, &y)| f64::from(x.abs_diff(y))).sum::<f64>() / a.len() as f64;
            let limit = if subsampling == Subsampling::S444 { 40.0 } else { 400.0 };
            assert!(mean < limit, "{color:?} {subsampling:?}: mean error {mean}");
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("twelve.jpg"), &bytes).unwrap();
            if let Ok(out) = Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(dir.join("twelve.jpg"))
                .args(["-f", "null", "-"])
                .output()
            {
                assert!(
                    out.status.success() && out.stderr.is_empty(),
                    "ffmpeg: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
        }
    }
}

#[test]
fn progressive_restart_intervals_keep_the_pixels() {
    for color in [ColorType::Gray, ColorType::Rgb] {
        for subsampling in [Subsampling::S444, Subsampling::S420] {
            let image = picture(75, 53, color);
            let plain = imgalifier::decode(
                &image
                    .encode(Encode::JpegProgressive {
                        quality: 80,
                        subsampling,
                    })
                    .unwrap(),
            )
            .unwrap();
            for interval in [1u16, 3, 7, 1000] {
                let bytes = image
                    .encode(Encode::JpegProgressiveRestart {
                        quality: 80,
                        subsampling,
                        interval,
                    })
                    .unwrap();
                assert!(bytes.windows(2).any(|w| w == [0xFF, 0xDD]));
                let back = imgalifier::decode(&bytes).unwrap();
                assert_eq!(back, plain, "{color:?} {subsampling:?} interval {interval}");
                let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out");
                std::fs::create_dir_all(&dir).unwrap();
                let path = dir.join("restart_progressive.jpg");
                std::fs::write(&path, &bytes).unwrap();
                if let Ok(out) = Command::new("djpeg").args(["-pnm"]).arg(&path).output() {
                    assert!(
                        out.status.success() && out.stderr.is_empty(),
                        "djpeg: {}",
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
            }
        }
    }
}

#[test]
fn arithmetic_restart_intervals_keep_the_pixels() {
    for color in [ColorType::Gray, ColorType::Rgb] {
        for subsampling in [Subsampling::S444, Subsampling::S420] {
            let image = picture(75, 53, color);
            for progressive in [false, true] {
                let plain = if progressive {
                    Encode::JpegArithmeticProgressive {
                        quality: 80,
                        subsampling,
                    }
                } else {
                    Encode::JpegArithmetic {
                        quality: 80,
                        subsampling,
                    }
                };
                let plain = imgalifier::decode(&image.encode(plain).unwrap()).unwrap();
                for interval in [1u16, 3, 7, 1000] {
                    let bytes = image
                        .encode(Encode::JpegArithmeticRestart {
                            quality: 80,
                            subsampling,
                            interval,
                            progressive,
                        })
                        .unwrap();
                    assert!(bytes.windows(2).any(|w| w == [0xFF, 0xDD]));
                    let back = imgalifier::decode(&bytes).unwrap();
                    assert_eq!(
                        back, plain,
                        "{color:?} {subsampling:?} progressive {progressive} interval {interval}"
                    );
                }
            }
        }
    }
}

/// Not compiled yet: the pixels must not depend on the DAC conditioning, only the DAC segment and the statistics bins.
#[test]
fn arithmetic_conditioning_keeps_the_pixels() {
    for color in [ColorType::Gray, ColorType::Rgb] {
        for subsampling in [Subsampling::S444, Subsampling::S420] {
            let image = picture(75, 53, color);
            let plain = imgalifier::decode(
                &image
                    .encode(Encode::JpegArithmetic {
                        quality: 80,
                        subsampling,
                    })
                    .unwrap(),
            )
            .unwrap();
            for (dc_l, dc_u, ac_kx) in [
                (0u8, 1u8, 5u8),
                (0, 2, 5),
                (1, 3, 9),
                (2, 15, 1),
                (0, 0, 63),
                (15, 15, 20),
            ] {
                let bytes = image
                    .encode(Encode::JpegArithmeticConditioned {
                        quality: 80,
                        subsampling,
                        dc_l,
                        dc_u,
                        ac_kx,
                        chroma: None,
                        progressive: false,
                    })
                    .unwrap();
                let dac = bytes.windows(2).position(|m| m == [0xFF, 0xCC]).unwrap();
                assert_eq!(bytes[dac + 5], dc_u << 4 | dc_l, "DAC DC byte");
                assert_eq!(bytes[dac + 7], ac_kx, "DAC AC byte");
                assert_eq!(
                    imgalifier::decode(&bytes).unwrap(),
                    plain,
                    "{color:?} {subsampling:?} L={dc_l} U={dc_u} Kx={ac_kx}"
                );
            }
        }
    }
    let image = picture(8, 8, ColorType::Gray);
    for (dc_l, dc_u, ac_kx) in [(3u8, 2u8, 5u8), (0, 16, 5), (0, 1, 0), (0, 1, 64)] {
        image
            .encode(Encode::JpegArithmeticConditioned {
                quality: 80,
                subsampling: Subsampling::S444,
                dc_l,
                dc_u,
                ac_kx,
                chroma: None,
                progressive: false,
            })
            .unwrap_err();
    }
}

#[test]
fn progressive_arithmetic_conditioning_decodes_like_the_default() {
    for (color, subsampling) in [
        (ColorType::Gray, Subsampling::S444),
        (ColorType::Rgb, Subsampling::S444),
        (ColorType::Rgb, Subsampling::S420),
    ] {
        let image = picture(40, 33, color);
        let plain = imgalifier::decode(
            &image
                .encode(Encode::JpegArithmeticProgressive {
                    quality: 80,
                    subsampling,
                })
                .unwrap(),
        )
        .unwrap();
        for (dc_l, dc_u, ac_kx) in [(0u8, 2u8, 5u8), (1, 3, 9), (2, 15, 1), (15, 15, 20)] {
            let bytes = image
                .encode(Encode::JpegArithmeticConditioned {
                    quality: 80,
                    subsampling,
                    dc_l,
                    dc_u,
                    ac_kx,
                    chroma: None,
                    progressive: true,
                })
                .unwrap();
            assert!(bytes.windows(2).any(|m| m == [0xFF, 0xCA]), "SOF10");
            assert_eq!(
                imgalifier::decode(&bytes).unwrap(),
                plain,
                "{color:?} {subsampling:?} L={dc_l} U={dc_u} Kx={ac_kx}"
            );
        }
    }
}

#[cfg(feature = "pnm")]
#[test]
fn djpeg_reads_progressive_arithmetic_conditioning() {
    let image = picture(40, 33, ColorType::Rgb);
    let bytes = image
        .encode(Encode::JpegArithmeticConditioned {
            quality: 80,
            subsampling: Subsampling::S420,
            dc_l: 1,
            dc_u: 3,
            ac_kx: 9,
            chroma: Some((2, 5, 20)),
            progressive: true,
        })
        .unwrap();
    let dir = std::path::Path::new("tmp/test_out/jpeg_prog_cond");
    std::fs::create_dir_all(dir).unwrap();
    let (jpg, ppm) = (dir.join("a.jpg"), dir.join("a.ppm"));
    std::fs::write(&jpg, &bytes).unwrap();
    let Ok(status) = Command::new("djpeg")
        .arg("-dct")
        .arg("int")
        .arg("-outfile")
        .arg(&ppm)
        .arg(&jpg)
        .status()
    else {
        return;
    };
    assert!(status.success());
    let theirs = imgalifier::decode(&std::fs::read(&ppm).unwrap()).unwrap();
    assert_eq!(theirs, imgalifier::decode(&bytes).unwrap());
}

#[test]
fn chroma_tables_take_their_own_arithmetic_conditioning() {
    for progressive in [false, true] {
        for subsampling in [Subsampling::S444, Subsampling::S420] {
            let image = picture(40, 33, ColorType::Rgb);
            let plain = imgalifier::decode(
                &image
                    .encode(Encode::JpegArithmeticConditioned {
                        quality: 80,
                        subsampling,
                        dc_l: 0,
                        dc_u: 1,
                        ac_kx: 5,
                        chroma: None,
                        progressive,
                    })
                    .unwrap(),
            )
            .unwrap();
            let bytes = image
                .encode(Encode::JpegArithmeticConditioned {
                    quality: 80,
                    subsampling,
                    dc_l: 1,
                    dc_u: 3,
                    ac_kx: 9,
                    chroma: Some((2, 5, 20)),
                    progressive,
                })
                .unwrap();
            let luma = [0x00, 3 << 4 | 1];
            let chroma = [0x01, 5 << 4 | 2];
            let has = |needle: &[u8]| bytes.windows(2).any(|w| w == needle);
            assert!(
                has(&luma) && has(&chroma) && has(&[0x10, 9]) && has(&[0x11, 20]),
                "DAC entries"
            );
            assert_eq!(
                imgalifier::decode(&bytes).unwrap(),
                plain,
                "{subsampling:?} progressive={progressive}"
            );
        }
    }
    picture(8, 8, ColorType::Rgb)
        .encode(Encode::JpegArithmeticConditioned {
            quality: 80,
            subsampling: Subsampling::S444,
            dc_l: 0,
            dc_u: 1,
            ac_kx: 5,
            chroma: Some((4, 2, 5)),
            progressive: false,
        })
        .unwrap_err();
}
