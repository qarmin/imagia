//! The own JPEG decoder against zune-jpeg with libjpeg-turbo-compatible output, scaled or not.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use imagia::{ColorType, Encode, Image, Scale, Subsampling, decode_jpeg_without_fallback};

const SCALES: [Scale; 4] = [Scale::Full, Scale::Half, Scale::Quarter, Scale::Eighth];

fn photo(w: u32, h: u32, channels: usize, seed: u32) -> Vec<u8> {
    let mut s = seed | 1;
    (0..w as usize * h as usize * channels)
        .map(|i| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let x = (i / channels) as u32 % w;
            let y = (i / channels) as u32 / w;
            (((x * 3 + y * 5 + (i % channels) as u32 * 40) % 256) ^ (s & 15)) as u8
        })
        .collect()
}

fn zune(jpeg: &[u8], scale: Scale, gray: bool) -> Vec<u8> {
    use zune_core::colorspace::ColorSpace;
    use zune_core::options::{DecoderOptions, JpegScale};
    let scale = match scale {
        Scale::Full => None,
        Scale::Half => Some(JpegScale::Half),
        Scale::Quarter => Some(JpegScale::Quarter),
        Scale::Eighth => Some(JpegScale::Eighth),
        other => panic!("zune-jpeg has no {other:?} scale"),
    };
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(if gray { ColorSpace::Luma } else { ColorSpace::RGB })
        .jpeg_set_scale(scale);
    zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(jpeg), options)
        .decode()
        .unwrap()
}

fn check_scales(jpeg: &[u8], what: &str) {
    for scale in SCALES {
        let own = decode_jpeg_without_fallback(jpeg, scale)
            .map_err(|e| format!("{what}: {e}"))
            .unwrap();
        let gray = own.channels() == 1;
        assert_eq!(
            own.as_u8().unwrap(),
            zune(jpeg, scale, gray),
            "{what} {scale:?}: vs zune-jpeg"
        );
    }
}

/// Progressive (spectral selection, with and without restarts) and sequential with one scan per component
/// (`jpeg-encoder` writes those with optimised tables, which it gathers without restarts, so none here).
#[test]
fn multi_scan_streams_match_zune() {
    use jpeg_encoder::{ColorType as Ct, Encoder, SamplingFactor as Sf};
    for (w, h, color, sampling) in [
        (1, 1, Ct::Luma, Sf::F_1_1),
        (45, 29, Ct::Luma, Sf::F_1_1),
        (9, 7, Ct::Rgb, Sf::F_2_2),
        (61, 37, Ct::Rgb, Sf::F_2_2),
        (33, 17, Ct::Rgb, Sf::F_2_1),
        (40, 41, Ct::Rgb, Sf::F_1_1),
    ] {
        let channels = if matches!(color, Ct::Luma) { 1 } else { 3 };
        let pixels = photo(w, h, channels, w * 7 + h);
        for (progressive, restart) in [(true, 0), (true, 3), (false, 0)] {
            for q in [40, 95] {
                let mut jpeg = Vec::new();
                let mut e = Encoder::new(&mut jpeg, q);
                e.set_sampling_factor(sampling);
                e.set_progressive(progressive);
                e.set_optimized_huffman_tables(!progressive);
                e.set_restart_interval(restart);
                e.encode(&pixels, w as u16, h as u16, color).unwrap();
                check_scales(
                    &jpeg,
                    &format!("{w}x{h} {sampling:?} progressive {progressive} restart {restart} q{q}"),
                );
            }
        }
    }
}

/// libjpeg-turbo progressive files (successive approximation: DC and AC refinement scans, EOB runs).
#[test]
fn successive_approximation_matches_zune() {
    for name in ["progressive-gray-q95", "progressive-420-q95", "progressive-420-q50"] {
        let jpeg = std::fs::read(crate::repo_root().join(format!("tests/data/{name}.jpg"))).unwrap();
        check_scales(&jpeg, name);
    }
}

#[test]
fn own_encoder_output_matches_zune() {
    for (w, h, color, sub) in [
        (1, 1, ColorType::Gray, Subsampling::S420),
        (9, 7, ColorType::Rgb, Subsampling::S420),
        (33, 17, ColorType::Rgb, Subsampling::S422),
        (40, 41, ColorType::Rgb, Subsampling::S444),
        (130, 66, ColorType::Gray, Subsampling::S420),
        (257, 129, ColorType::Rgb, Subsampling::S420),
    ] {
        let img = Image::from_u8(w, h, color, photo(w, h, color.channels(), w ^ h)).unwrap();
        for quality in [30, 90, 100] {
            let jpeg = img
                .encode(Encode::Jpeg {
                    quality,
                    subsampling: sub,
                })
                .unwrap();
            check_scales(&jpeg, &format!("{w}x{h} {color:?} {sub:?} q{quality}"));
        }
    }
}
