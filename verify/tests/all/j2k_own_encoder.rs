//! The own JPEG 2000 encoder against openjp2: its streams must decode losslessly with openjp2 (and `opj_decompress` when installed), and stay close in size to openjp2's own.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use imagia::{ColorType, Encode, Image, decode};

use crate::j2k_reference;

fn picture(w: u32, h: u32, color: ColorType, bits: u8, seed: u32) -> Image {
    let max = (1u32 << bits) - 1;
    let channels = color.channels();
    let planes: Vec<Vec<u16>> = (0..channels)
        .map(|c| {
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    let smooth = (x * 3 + y * 2 + c as u32 * 40 + seed) % (max + 1);
                    let noise = (i.wrapping_mul(2_654_435_761) >> 20) % 16;
                    ((smooth + noise).min(max)) as u16
                })
                .collect()
        })
        .collect();
    Image::from_planes(w, h, bits, color, &planes).unwrap()
}

#[test]
fn own_encoder_streams_decode_with_openjp2_and_match_its_size() {
    let mut worst_ratio: f64 = 0.0;
    for (w, h, color, bits) in [
        (257, 129, ColorType::Rgb, 8),
        (200, 100, ColorType::Gray, 8),
        (333, 77, ColorType::Gray, 16),
        (64, 64, ColorType::Rgb, 12),
        (1, 1, ColorType::Gray, 8),
        (5, 300, ColorType::Rgb, 8),
        (31, 17, ColorType::Gray, 8),
    ] {
        for (resolutions, codeblock) in [(1, 64), (3, 32), (6, 64), (5, 16), (4, 8)] {
            let image = picture(w, h, color, bits, u32::from(resolutions));
            let own = image.encode(Encode::Jpeg2000 { resolutions, codeblock }).unwrap();
            let name = format!("{w}x{h} {color:?} {bits} bits, {resolutions} resolutions, block {codeblock}");
            assert_eq!(
                j2k_reference::decode(&own).unwrap(),
                image,
                "openjp2 reads the own stream: {name}"
            );
            assert_eq!(decode(&own).unwrap(), image, "own round trip: {name}");
            if let Ok(reference) = j2k_reference::encode(&image, resolutions, codeblock) {
                let ratio = own.len() as f64 / reference.len() as f64;
                worst_ratio = worst_ratio.max(ratio);
                eprintln!(
                    "{name}: own {} bytes, openjp2 {} bytes, ratio {ratio:.3}",
                    own.len(),
                    reference.len()
                );
            }
        }
    }
    assert!(
        worst_ratio < 1.05,
        "own streams are up to {worst_ratio:.3}x the openjp2 size"
    );
}

fn psnr(a: &Image, b: &Image) -> f64 {
    let (x, y): (Vec<f64>, Vec<f64>) = match (a.as_u8(), b.as_u8()) {
        (Some(p), Some(q)) => (
            p.iter().map(|&v| f64::from(v)).collect(),
            q.iter().map(|&v| f64::from(v)).collect(),
        ),
        _ => (
            a.as_u16().unwrap().iter().map(|&v| f64::from(v)).collect(),
            b.as_u16().unwrap().iter().map(|&v| f64::from(v)).collect(),
        ),
    };
    let mse = x.iter().zip(&y).map(|(p, q)| (p - q).powi(2)).sum::<f64>() / x.len() as f64;
    let peak = f64::from((1u32 << a.bits()) - 1);
    10.0 * (peak * peak / mse.max(1e-9)).log10()
}

#[test]
fn lossy_streams_decode_with_openjp2_and_the_own_decoder() {
    for (w, h, color, bits) in [
        (257, 129, ColorType::Rgb, 8),
        (200, 100, ColorType::Gray, 8),
        (333, 77, ColorType::Gray, 16),
        (64, 64, ColorType::Rgb, 12),
        (1, 1, ColorType::Gray, 8),
    ] {
        let image = picture(w, h, color, bits, 3);
        let lossless = image
            .encode(Encode::Jpeg2000 {
                resolutions: 5,
                codeblock: 64,
            })
            .unwrap()
            .len();
        let mut last_size = usize::MAX;
        for quality in [100u8, 90, 70, 40] {
            let own = image
                .encode(Encode::Jpeg2000Lossy {
                    quality,
                    resolutions: 5,
                    codeblock: 64,
                })
                .unwrap();
            let name = format!("{w}x{h} {color:?} {bits} bits, quality {quality}");
            let ours = decode(&own).unwrap();
            let theirs = j2k_reference::decode(&own).unwrap();
            let (p_own, p_ref) = (psnr(&image, &ours), psnr(&image, &theirs));
            eprintln!(
                "{name}: {} bytes (lossless {lossless}), PSNR own {p_own:.1}, openjp2 {p_ref:.1}",
                own.len()
            );
            assert!((p_own - p_ref).abs() < 0.5, "decoders agree: {name}");
            if w * h > 1 {
                assert!(quality < 70 || p_own > 30.0, "quality {name}");
                assert!(
                    own.len() <= last_size.saturating_add(64),
                    "size shrinks with quality: {name}"
                );
                last_size = own.len();
            }
        }
    }
}

#[test]
fn own_htj2k_streams_decode_with_openjp2_and_the_own_decoder() {
    for (w, h, color, bits) in [
        (257, 129, ColorType::Rgb, 8),
        (200, 100, ColorType::Gray, 8),
        (333, 77, ColorType::Gray, 16),
        (64, 64, ColorType::Rgb, 12),
        (1, 1, ColorType::Gray, 8),
        (5, 300, ColorType::Rgb, 8),
    ] {
        let image = picture(w, h, color, bits, 3);
        for rpcl in [false, true] {
            let name = format!("{w}x{h} {color:?} {bits} bits, rpcl {rpcl}");
            let own = image
                .encode(Encode::Htj2k {
                    decompositions: 4,
                    rpcl,
                })
                .unwrap();
            assert_eq!(decode(&own).unwrap(), image, "own round trip: {name}");
            assert_eq!(
                j2k_reference::decode(&own).unwrap(),
                image,
                "openjp2 reads the stream: {name}"
            );
        }
        let lossy = image
            .encode(Encode::Htj2kLossy {
                quality: 80,
                decompositions: 4,
            })
            .unwrap();
        let (ours, theirs) = (decode(&lossy).unwrap(), j2k_reference::decode(&lossy).unwrap());
        let (p_own, p_ref) = (psnr(&image, &ours), psnr(&image, &theirs));
        eprintln!("{w}x{h} {color:?} {bits} bits lossy: PSNR own {p_own:.1}, openjp2 {p_ref:.1}");
        assert!(
            (p_own - p_ref).abs() < 0.5,
            "lossy decoders agree: {w}x{h} {color:?} {bits}"
        );
    }
}
