//! Differential test: our JPEG-LS against codecsls (kept as a dev-dependency): our streams byte for byte, our decoder
//! on its streams, and near-lossless against the corpus.
#![cfg(feature = "jpeg-ls")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use codecsls::jpegls::{self, FrameInfo, Interleave};
use imgalifier::{ColorType, Decode, Encode, Image};

fn lcg(state: &mut u64) -> u32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*state >> 33) as u32
}

fn picture(w: u32, h: u32, bits: u8, channels: usize, kind: u32, seed: u64) -> Vec<u16> {
    let mut s = seed;
    let max = (1u32 << bits) - 1;
    let n = (w * h) as usize * channels;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (x, y, c) = (
            (i / channels) as u32 % w,
            (i / channels) as u32 / w,
            (i % channels) as u32,
        );
        let v = match kind {
            0 => lcg(&mut s) % (max + 1),
            1 => ((x * 3 + y * 5 + c * 11) % (max + 1)).min(max),
            2 => {
                let base = (x / 7 + y / 5 + c) % 3;
                if lcg(&mut s).is_multiple_of(50) {
                    lcg(&mut s) % (max + 1)
                } else {
                    base * (max / 3)
                }
            }
            3 => {
                (max / 2 + ((x as i32 - y as i32) * 2 + (lcg(&mut s) % 5) as i32 - 2).rem_euclid(max as i32 + 1) as u32)
                    % (max + 1)
            }
            _ => {
                if (x + y) % 2 == 0 {
                    0
                } else {
                    max
                }
            }
        };
        out.push(v as u16);
    }
    out
}

#[test]
fn encoder_matches_codecsls_byte_for_byte() {
    let mut cases = 0;
    for bits in [2u8, 3, 5, 7, 8, 10, 12, 13, 14, 15, 16] {
        for channels in [1usize, 2, 3, 4] {
            for (w, h) in [(1u32, 1u32), (2, 3), (17, 9), (64, 5)] {
                for kind in 0..5 {
                    let samples = picture(w, h, bits, channels, kind, u64::from(w * 31 + h) + u64::from(kind));
                    let color = match channels {
                        1 => ColorType::Gray,
                        2 => ColorType::GrayAlpha,
                        3 => ColorType::Rgb,
                        _ => ColorType::Rgba,
                    };
                    let image = Image::from_samples(w, h, bits, color, samples).unwrap();
                    let ours = image.encode(Encode::JpegLs).unwrap();
                    let frame = FrameInfo {
                        width: w,
                        height: h,
                        bits_per_sample: bits,
                        components: channels as u8,
                    };
                    let ilv = if channels == 1 {
                        Interleave::None
                    } else {
                        Interleave::Line
                    };
                    let theirs = jpegls::encode_interleaved(frame, ilv, &image.to_le_bytes()).unwrap();
                    assert_eq!(ours, theirs, "bits {bits} channels {channels} {w}x{h} kind {kind}");
                    assert_eq!(
                        Decode::new(&ours).run().unwrap(),
                        image,
                        "round trip bits {bits} channels {channels} {w}x{h} kind {kind}"
                    );
                    cases += 1;
                }
            }
        }
    }
    eprintln!("{cases} cases");
}

#[test]
fn sample_interleaved_and_unseparated_streams_decode() {
    for bits in [2u8, 8, 12, 16] {
        for (w, h) in [(1u32, 1u32), (9, 4), (40, 17)] {
            for kind in 0..5 {
                let samples = picture(w, h, bits, 3, kind, u64::from(w) + u64::from(kind));
                let image = Image::from_samples(w, h, bits, ColorType::Rgb, samples).unwrap();
                let frame = FrameInfo {
                    width: w,
                    height: h,
                    bits_per_sample: bits,
                    components: 3,
                };
                for ilv in [Interleave::None, Interleave::Line, Interleave::Sample] {
                    let stream = jpegls::encode_interleaved(frame, ilv, &image.to_le_bytes()).unwrap();
                    assert_eq!(
                        Decode::new(&stream).run().unwrap(),
                        image,
                        "bits {bits} {w}x{h} kind {kind}"
                    );
                }
            }
        }
    }
}

#[test]
fn near_lossless_is_within_the_bound_and_smaller() {
    for bits in [8u8, 12, 16] {
        for near in [1u8, 2, 3, 7, 20] {
            for kind in 0..5 {
                let (w, h) = (45u32, 23u32);
                let samples = picture(w, h, bits, 3, kind, u64::from(near));
                let image = Image::from_samples(w, h, bits, ColorType::Rgb, samples.clone()).unwrap();
                let stream = image.encode(Encode::JpegLsNear { near }).unwrap();
                let back = Decode::new(&stream).run().unwrap();
                let worst = samples
                    .iter()
                    .zip(back.samples_u16())
                    .map(|(&a, b)| a.abs_diff(b))
                    .max()
                    .unwrap();
                assert!(
                    worst <= u16::from(near),
                    "bits {bits} near {near} kind {kind}: error {worst}"
                );
            }
        }
    }
    let smooth = Image::from_samples(64, 64, 8, ColorType::Gray, picture(64, 64, 8, 1, 3, 1)).unwrap();
    assert!(
        smooth.encode(Encode::JpegLsNear { near: 3 }).unwrap().len() < smooth.encode(Encode::JpegLs).unwrap().len()
    );
}

#[test]
fn separate_scans_round_trip_and_near_lossless_stays_in_bound() {
    for bits in [2u8, 8, 12, 16] {
        for channels in [2usize, 3, 4] {
            for (w, h) in [(1u32, 1u32), (9, 4), (40, 17)] {
                for kind in 0..5 {
                    let samples = picture(w, h, bits, channels, kind, u64::from(w) + u64::from(kind));
                    let color = match channels {
                        2 => ColorType::GrayAlpha,
                        3 => ColorType::Rgb,
                        _ => ColorType::Rgba,
                    };
                    let image = Image::from_samples(w, h, bits, color, samples.clone()).unwrap();
                    let bytes = image.encode(Encode::JpegLsSeparate { near: 0 }).unwrap();
                    assert_eq!(
                        bytes.windows(2).filter(|p| *p == [0xFF, 0xDA]).count(),
                        channels,
                        "one scan per component"
                    );
                    assert_eq!(
                        Decode::new(&bytes).run().unwrap(),
                        image,
                        "bits {bits} channels {channels} {w}x{h} kind {kind}"
                    );
                    if bits >= 8 {
                        let near = 2;
                        let bytes = image.encode(Encode::JpegLsSeparate { near: near as u8 }).unwrap();
                        let back = Decode::new(&bytes).run().unwrap().samples_u16();
                        assert!(
                            back.iter()
                                .zip(&samples)
                                .all(|(&a, &b)| (i32::from(a) - i32::from(b)).abs() <= near),
                            "near bound, bits {bits} channels {channels} {w}x{h} kind {kind}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn sample_interleaved_encoder_matches_codecsls_byte_for_byte() {
    for bits in [2u8, 5, 8, 12, 16] {
        for (w, h) in [(1u32, 1u32), (2, 3), (17, 9), (64, 5)] {
            for kind in 0..5 {
                let samples = picture(w, h, bits, 3, kind, u64::from(w * 7 + h) + u64::from(kind));
                let image = Image::from_samples(w, h, bits, ColorType::Rgb, samples).unwrap();
                let ours = image.encode(Encode::JpegLsSample { near: 0 }).unwrap();
                let frame = FrameInfo {
                    width: w,
                    height: h,
                    bits_per_sample: bits,
                    components: 3,
                };
                let theirs = jpegls::encode_interleaved(frame, Interleave::Sample, &image.to_le_bytes()).unwrap();
                assert_eq!(
                    Decode::new(&ours).run().unwrap(),
                    image,
                    "bits {bits} {w}x{h} kind {kind}"
                );
                assert_eq!(ours, theirs, "bits {bits} {w}x{h} kind {kind}");
            }
        }
    }
    let gray = Image::from_u8(4, 4, ColorType::Gray, vec![1; 16]).unwrap();
    gray.encode(Encode::JpegLsSample { near: 0 }).unwrap_err();
}
