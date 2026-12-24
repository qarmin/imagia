//! Animated AVIF written by `encode_frames`, read back through the AVIF decoder and, with `IMAGIA_EXTERNAL_TESTS=1`, by `avifdec` (libavif).

#![allow(clippy::unwrap_used)]

use imagia::{AvifAlpha, ColorType, Decode, Encode, Format, Frame, Image, Subsampling, animation_loops, encode_frames};

const WIDTH: u32 = 70;
const HEIGHT: u32 = 53;
const DELAYS: [u32; 5] = [40, 40, 120, 1, 2500];

const LOSSY: Encode = Encode::Avif {
    quality: 90,
    speed: 8,
    alpha_quality: 95,
    bits: 8,
};

/// Mean difference of the samples on the 0 to 255 scale.
fn mean_error(a: &Image, b: &Image) -> f64 {
    assert_eq!((a.width(), a.height(), a.color()), (b.width(), b.height(), b.color()));
    let scaled = |image: &Image| -> Vec<f64> {
        let max = f64::from(image.max_value());
        image
            .samples_u16()
            .iter()
            .map(|&v| f64::from(v) * 255.0 / max)
            .collect()
    };
    let (a, b) = (scaled(a), scaled(b));
    a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64
}

/// A bright disc that moves by 9 pixels per frame over a smooth background; the alpha is 0 in the left `index` columns.
fn picture(index: u32, color: ColorType) -> Image {
    let mut data = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let inside = (x.abs_diff(12 + 9 * index)).pow(2) + y.abs_diff(26).pow(2) < 100;
            let rgb = if inside {
                [250, 220, 30]
            } else {
                [x * 2, y * 3, 90].map(|v| v as u8)
            };
            data.extend(rgb);
            data.push(if x < index { 0 } else { 255 });
        }
    }
    let image = Image::from_u8(WIDTH, HEIGHT, ColorType::Rgba, data).unwrap();
    image.to_color(color)
}

fn frames(color: ColorType) -> Vec<Frame> {
    (0..)
        .zip(DELAYS)
        .map(|(index, delay_ms)| Frame {
            image: picture(index, color),
            delay_ms,
        })
        .collect()
}

fn assert_same_animation(got: &[Frame], source: &[Frame], tolerance: f64, what: &str) {
    assert_eq!(got.len(), source.len(), "{what}");
    for (index, (got, source)) in got.iter().zip(source).enumerate() {
        assert_eq!(got.delay_ms, source.delay_ms, "{what}: delay of frame {index}");
        let error = mean_error(&got.image, &source.image);
        assert!(error < tolerance, "{what}: frame {index} is off by {error}");
    }
}

#[test]
fn every_colour_type_comes_back_with_its_delays() {
    for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
        let source = frames(color);
        let bytes = encode_frames(&source, LOSSY, 0).unwrap();
        assert_eq!(Format::detect(&bytes), Some(Format::Avif));
        let got = Decode::new(&bytes).frames().unwrap();
        assert_same_animation(&got, &source, 2.0, &format!("{color:?}"));
        let first = imagia::decode(&bytes).unwrap();
        assert!(mean_error(&first, &source[0].image) < 2.0, "{color:?}");
    }
}

#[test]
fn deep_subsampled_and_premultiplied_animations_come_back() {
    for (bits, subsampling, alpha) in [
        (10, Subsampling::S444, AvifAlpha::Straight),
        (12, Subsampling::S422, AvifAlpha::Cleaned),
        (8, Subsampling::S420, AvifAlpha::Premultiplied),
    ] {
        let mut see_through = frames(ColorType::Rgb);
        for frame in &mut see_through {
            frame.image = frame.image.to_color(ColorType::Rgba);
            for px in frame.image.as_u8_mut().unwrap().as_chunks_mut::<4>().0 {
                px[3] = 204;
            }
        }
        let how = Encode::AvifWith {
            quality: 95,
            speed: 8,
            alpha_quality: 100,
            bits,
            subsampling,
            alpha,
        };
        let got = Decode::new(&encode_frames(&see_through, how, 0).unwrap())
            .frames()
            .unwrap();
        assert_eq!(got[0].image.bits(), if bits == 8 { 8 } else { 16 });
        assert_same_animation(
            &got,
            &see_through,
            3.0,
            &format!("{bits} bits {subsampling:?} {alpha:?}"),
        );
    }
}

#[test]
fn the_repeat_count_is_stored() {
    let source = frames(ColorType::Rgb);
    for plays in [0, 1, u16::MAX] {
        let bytes = encode_frames(&source[..2], LOSSY, plays).unwrap();
        assert_eq!(animation_loops(&bytes), Some(plays));
    }
}

#[test]
fn frames_of_different_kinds_share_one_layout() {
    let mut source = frames(ColorType::Gray);
    source[2].image = picture(2, ColorType::Rgba);
    let got = Decode::new(&encode_frames(&source, LOSSY, 0).unwrap())
        .frames()
        .unwrap();
    let expected: Vec<Frame> = source
        .into_iter()
        .map(|frame| Frame {
            image: frame.image.to_color(ColorType::Rgba),
            ..frame
        })
        .collect();
    assert_same_animation(&got, &expected, 2.0, "mixed");
}

#[test]
fn unchanged_frames_cost_next_to_nothing() {
    let mut seed = 1u32;
    let noise = (0..96 * 96 * 3)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u8
        })
        .collect();
    let image = Image::from_u8(96, 96, ColorType::Rgb, noise).unwrap();
    let still = image.encode(LOSSY).unwrap().len();
    let source = vec![Frame { image, delay_ms: 100 }; 8];
    let animation = encode_frames(&source, LOSSY, 0).unwrap().len();
    assert!(animation < still * 2, "{animation} against {still} of one frame");
}

#[test]
fn one_frame_is_a_still_and_a_missing_delay_is_the_shortest_one() {
    let mut source = frames(ColorType::Rgb);
    source[0].delay_ms = 0;
    let still = encode_frames(&source[..1], LOSSY, 0).unwrap();
    assert_eq!(animation_loops(&still), None);
    assert_eq!(Decode::new(&still).frames().unwrap().len(), 1);
    let got = Decode::new(&encode_frames(&source, LOSSY, 0).unwrap())
        .frames()
        .unwrap();
    assert_eq!(got[0].delay_ms, 1);
}

#[test]
fn unusable_frames_are_refused() {
    let small = Frame {
        image: picture(0, ColorType::Rgb).crop(0, 0, 15, 40).unwrap(),
        delay_ms: 10,
    };
    let mut mixed = frames(ColorType::Rgb);
    mixed[3] = small.clone();
    for source in [vec![], mixed, vec![small; 2]] {
        encode_frames(&source, LOSSY, 0).unwrap_err();
    }
    let smallest = Frame {
        image: picture(0, ColorType::Rgb).crop(0, 0, 16, 16).unwrap(),
        delay_ms: 10,
    };
    let bytes = encode_frames(&vec![smallest; 2], LOSSY, 0).unwrap();
    assert_eq!(Decode::new(&bytes).frames().unwrap().len(), 2);
}

#[test]
fn metadata_can_be_added_and_removed() {
    let bytes = encode_frames(&frames(ColorType::Rgba), LOSSY, 3).unwrap();
    let before = Decode::new(&bytes).frames().unwrap();
    let meta = imagia::Metadata {
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
        ..imagia::Metadata::default()
    };
    let with = imagia::embed_metadata(&bytes, &meta).unwrap();
    assert_eq!(imagia::metadata(&with).unwrap().xmp, meta.xmp);
    let without = imagia::strip_metadata(&with, imagia::MetadataKinds::all()).unwrap();
    for changed in [with.as_slice(), &without] {
        assert_eq!(Decode::new(changed).frames().unwrap(), before);
        assert_eq!(animation_loops(changed), Some(3));
    }
}

#[cfg(feature = "png")]
#[test]
fn libavif_reads_the_same_frames() {
    use crate::external::{command, enabled, run_ok};

    if !enabled() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/avif_animation");
    std::fs::create_dir_all(&dir).unwrap();
    for (color, bits, plays, repetition) in [
        (ColorType::Rgb, 8, 0, "Repeat Count   : Infinite"),
        (ColorType::Rgba, 10, 1, "Repeat Count   : 0"),
        (ColorType::Gray, 8, 5, "Repeat Count   : 4"),
    ] {
        let how = Encode::Avif {
            quality: 90,
            speed: 8,
            alpha_quality: 95,
            bits,
        };
        let bytes = encode_frames(&frames(color), how, plays).unwrap();
        let file = dir.join(format!("{color:?}.avif"));
        std::fs::write(&file, &bytes).unwrap();
        let info = command("avifdec").arg("--info").arg(&file).output().unwrap();
        let text = String::from_utf8_lossy(&info.stdout);
        assert!(info.status.success(), "{text}{}", String::from_utf8_lossy(&info.stderr));
        assert!(text.contains(repetition), "{color:?}: {text}");
        for (index, ours) in Decode::new(&bytes).frames().unwrap().iter().enumerate() {
            let png = dir.join(format!("{color:?}-{index}.png"));
            run_ok(
                command("avifdec")
                    .args(["-u", "nearest", "-d", &ours.image.bits().to_string(), "--index"])
                    .arg(index.to_string())
                    .args([&file, &png]),
            );
            let theirs = imagia::decode(&std::fs::read(&png).unwrap())
                .unwrap()
                .to_color(ours.image.color());
            let worst = ours
                .image
                .samples_u16()
                .iter()
                .zip(theirs.samples_u16())
                .map(|(a, b)| a.abs_diff(b))
                .max();
            let one_level = if bits == 8 { 1 } else { 65535 / 1023 + 1 };
            assert!(worst <= Some(one_level), "{color:?} frame {index}: {worst:?}");
        }
    }
}
