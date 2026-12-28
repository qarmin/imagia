//! Frames of animated GIF, APNG and WebP files (tests/animation, written by `scripts/make_animation_fixtures.py`).
#![allow(clippy::unwrap_used)]
use std::path::Path;

use imagia::{ColorType, Decode, Limits};

const DELAYS: [u32; 5] = [100, 150, 80, 200, 50];

fn frames(name: &str) -> Vec<imagia::Frame> {
    let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/animation").join(name)).unwrap();
    Decode::new(&bytes).frames().unwrap()
}

fn squares(frame: &imagia::Frame) -> String {
    let rgba = frame.image.to_color(ColorType::Rgba);
    let (w, samples) = (rgba.width() as usize, rgba.as_u8().unwrap());
    (0..5)
        .map(|j| {
            if samples[(3 * w + 3 * j + 1) * 4 + 3] == 255 {
                'X'
            } else {
                '.'
            }
        })
        .collect()
}

#[test]
fn frames_are_composed_with_their_delays() {
    for ext in ["gif", "png", "webp"] {
        let keep = frames(&format!("keep.{ext}"));
        let clear = frames(&format!("clear.{ext}"));
        assert_eq!(keep.iter().map(|f| f.delay_ms).collect::<Vec<_>>(), DELAYS, "{ext}");
        let expected_keep = ["X....", "XX...", "XXX..", "XXXX.", "XXXXX"];
        let expected_clear = ["X....", ".X...", "..X..", "...X.", "....X"];
        for k in 0..5 {
            assert_eq!(squares(&keep[k]), expected_keep[k], "keep.{ext} frame {k}");
            assert_eq!(squares(&clear[k]), expected_clear[k], "clear.{ext} frame {k}");
            assert_eq!((keep[k].image.width(), keep[k].image.height()), (16, 12));
        }
        let red = keep[4].image.to_color(ColorType::Rgba);
        assert_eq!(
            &red.as_u8().unwrap()[(3 * 16 + 13) * 4..][..4],
            &[255, 160, 0, 255],
            "{ext} colour"
        );
    }
}

#[test]
fn stills_give_one_frame_and_the_limit_applies() {
    let png =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/png/src00-61x37-rgb.png")).unwrap();
    let single = Decode::new(&png).frames().unwrap();
    assert_eq!((single.len(), single[0].delay_ms), (1, 0));
    let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/animation/keep.gif")).unwrap();
    let limits = Limits {
        max_bytes: 16 * 12 * 4 * 2,
        ..Limits::default()
    };
    Decode::new(&bytes).limits(limits).frames().unwrap_err();
}

#[test]
fn damaged_animations_never_panic() {
    for name in [
        "keep.gif",
        "keep.png",
        "keep.webp",
        "clear.gif",
        "clear.png",
        "clear.webp",
    ] {
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/animation").join(name)).unwrap();
        for cut in 0..bytes.len() {
            let result = Decode::new(&bytes[..cut]).frames();
            assert!(!matches!(result, Err(imagia::Error::Panic { .. })), "{name} cut {cut}");
        }
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0x5A;
            let result = Decode::new(&damaged).frames();
            assert!(!matches!(result, Err(imagia::Error::Panic { .. })), "{name} byte {at}");
        }
    }
}

#[test]
fn damaged_animations_never_panic_in_the_lazy_iterator() {
    for name in [
        "keep.gif",
        "keep.png",
        "keep.webp",
        "clear.gif",
        "clear.png",
        "clear.webp",
    ] {
        let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/animation").join(name)).unwrap();
        let drain = |data: &[u8], what: String| {
            let Ok(iter) = Decode::new(data).frame_iter() else {
                return;
            };
            for item in iter.take(64) {
                assert!(!matches!(item, Err(imagia::Error::Panic { .. })), "{name} {what}");
            }
        };
        for cut in 0..bytes.len() {
            drain(&bytes[..cut], format!("cut {cut}"));
        }
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0x5A;
            drain(&damaged, format!("byte {at}"));
        }
    }
}

#[cfg(feature = "gif")]
mod gif_encoder {
    use imagia::{ColorType, Decode, Encode, Frame, Image, encode_frames};

    fn frame(seed: u32, delay_ms: u32, transparent: bool, many_colors: bool) -> Frame {
        let (w, h) = (37u32, 23u32);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = (x * 7 + y * 13 + seed * 31) as u8;
                let a = if transparent && (x + y + seed).is_multiple_of(5) {
                    0
                } else {
                    255
                };
                let (r, g, b) = if many_colors {
                    (v, (x * 6) as u8 ^ seed as u8, (y * 11) as u8)
                } else {
                    (v & 0xC0, v << 6, 0)
                };
                data.extend_from_slice(&[r, g, b, a]);
            }
        }
        Frame {
            image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
            delay_ms,
        }
    }

    fn visible(image: &Image) -> Vec<u8> {
        let rgba = image.to_color(ColorType::Rgba);
        rgba.as_u8()
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| if p[3] == 0 { [0; 4] } else { [p[0], p[1], p[2], p[3]] })
            .collect()
    }

    fn round_trip(frames: &[Frame]) -> Vec<Frame> {
        let bytes = encode_frames(frames, Encode::Gif, 0).unwrap();
        if let Ok(path) = std::env::var("GIF_DUMP") {
            std::fs::write(path, &bytes).unwrap();
        }
        Decode::new(&bytes).frames().unwrap()
    }

    #[test]
    fn exact_when_palette_fits() {
        for transparent in [false, true] {
            let src: Vec<_> = (0..4).map(|i| frame(i, 40 * (i + 1), transparent, false)).collect();
            let back = round_trip(&src);
            assert_eq!(back.len(), 4);
            for (a, b) in src.iter().zip(&back) {
                assert_eq!(a.delay_ms, b.delay_ms);
                assert_eq!(visible(&a.image), visible(&b.image), "transparent={transparent}");
            }
        }
    }

    #[test]
    fn quantised_when_too_many_colours() {
        let src: Vec<_> = (0..3).map(|i| frame(i, 100, false, true)).collect();
        let back = round_trip(&src);
        assert_eq!(back.len(), 3);
        for (a, b) in src.iter().zip(&back) {
            let (a, b) = (visible(&a.image), visible(&b.image));
            let err: u64 = a.iter().zip(&b).map(|(&x, &y)| u64::from(x.abs_diff(y))).sum();
            let mean = err / a.len() as u64;
            assert!(mean < 40, "mean error {mean}");
        }
    }

    fn sprite(n: u32, moving: bool) -> Frame {
        let (w, h) = (40u32, 30u32);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let (left, right) = if moving { (n * 3, n * 3 + 6) } else { (4, 4 + n * 3) };
                let inside = x >= left && x < right && (8..16).contains(&y);
                data.extend_from_slice(&if inside {
                    [(x * 5) as u8, (y * 9) as u8, 200, 255]
                } else {
                    [0, 0, 0, 0]
                });
            }
        }
        Frame {
            image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
            delay_ms: 50,
        }
    }

    #[test]
    fn sprite_on_transparent_background_is_exact() {
        for moving in [false, true] {
            let src: Vec<_> = (0..6).map(|n| sprite(n, moving)).collect();
            let back = round_trip(&src);
            assert_eq!(back.len(), src.len());
            for (a, b) in src.iter().zip(&back) {
                assert_eq!(visible(&a.image), visible(&b.image), "moving={moving}");
            }
        }
    }

    #[test]
    fn growing_sprite_needs_no_full_canvas_frames() {
        let growing: Vec<_> = (0..6).map(|n| sprite(n, false)).collect();
        let moving: Vec<_> = (0..6).map(|n| sprite(n, true)).collect();
        let a = encode_frames(&growing, Encode::Gif, 0).unwrap();
        let b = encode_frames(&moving, Encode::Gif, 0).unwrap();
        assert!(a.len() < b.len(), "{} vs {}", a.len(), b.len());
    }

    #[test]
    fn identical_frames_and_errors() {
        let f = frame(1, 10, false, false);
        let back = round_trip(&[f.clone(), f.clone(), f.clone()]);
        assert_eq!(back.len(), 3);
        assert_eq!(visible(&back[2].image), visible(&f.image));
        encode_frames(&[], Encode::Gif, 0).unwrap_err();
    }

    #[test]
    fn frame_iterator_gives_the_same_frames() {
        let src: Vec<_> = (0..4).map(|i| frame(i, 10 * (i + 1), i % 2 == 0, false)).collect();
        let bytes = encode_frames(&src, Encode::Gif, 3).unwrap();
        let lazy: Vec<Frame> = Decode::new(&bytes).frame_iter().unwrap().map(Result::unwrap).collect();
        assert_eq!(lazy, Decode::new(&bytes).frames().unwrap());
        assert_eq!(lazy.len(), 4);
        assert!(Decode::new(b"GIF89a").frame_iter().is_err());
    }

    #[test]
    fn frame_iterator_stops_quietly_at_a_broken_later_frame() {
        let src: Vec<_> = (0..3).map(|i| frame(i, 10, false, false)).collect();
        let bytes = encode_frames(&src, Encode::Gif, 0).unwrap();
        let cut = bytes.len() - bytes.len() / 4;
        let eager = Decode::new(&bytes[..cut]).frames().unwrap();
        let lazy: Vec<_> = Decode::new(&bytes[..cut]).frame_iter().unwrap().collect();
        assert_eq!(lazy.len(), eager.len());
        assert!(lazy.iter().all(Result::is_ok));
        assert!(!lazy.is_empty() && lazy.len() < 3);
    }
}

#[cfg(feature = "png")]
mod apng_encoder {
    use imagia::{ColorType, Decode, Encode, Frame, Image, encode_frames};

    fn frame(seed: u32, delay_ms: u32, alpha: bool, still_left: bool) -> Frame {
        let (w, h) = (41u32, 19u32);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let moving = !still_left || x > 20;
                let v = if moving { x * 7 + y * 13 + seed * 31 } else { x * 3 + y };
                let a = if alpha && (x + y + seed).is_multiple_of(4) {
                    100
                } else {
                    255
                };
                data.extend_from_slice(&[v as u8, (v >> 1) as u8 ^ 7, (y * 11) as u8, a]);
            }
        }
        Frame {
            image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
            delay_ms,
        }
    }

    #[test]
    fn round_trip_is_exact() {
        for alpha in [false, true] {
            for still_left in [false, true] {
                let src: Vec<_> = (0..5).map(|i| frame(i, 30 * (i + 1), alpha, still_left)).collect();
                let bytes = encode_frames(&src, Encode::Png, 3).unwrap();
                let back = Decode::new(&bytes).frames().unwrap();
                assert_eq!(back.len(), src.len());
                for (a, b) in src.iter().zip(&back) {
                    assert_eq!(a.delay_ms, b.delay_ms);
                    assert_eq!(
                        a.image.to_color(ColorType::Rgba),
                        b.image.to_color(ColorType::Rgba),
                        "alpha={alpha}"
                    );
                }
                assert_eq!(
                    Decode::new(&bytes).run().unwrap().to_color(ColorType::Rgba),
                    src[0].image.to_color(ColorType::Rgba)
                );
            }
        }
    }

    #[test]
    fn blend_over_is_chosen_for_split_changes_and_stays_exact() {
        let make = |seed: u32| {
            let (w, h) = (41u32, 19u32);
            let mut data = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    let moving = !(5..=35).contains(&x);
                    let v = if moving {
                        x * 7 + y * 13 + seed * 31
                    } else {
                        (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(97_531)) >> 7
                    };
                    let a = if (x, y) == (20, 9) { 0 } else { 255 };
                    data.extend_from_slice(&[v as u8, (v >> 1) as u8 ^ 7, (y * 11) as u8, a]);
                }
            }
            Frame {
                image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
                delay_ms: 40,
            }
        };
        let src: Vec<_> = (0..4).map(make).collect();
        let bytes = encode_frames(&src, Encode::Png, 0).unwrap();
        let blend_ops: Vec<u8> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == b"fcTL")
            .map(|(i, _)| bytes[i + 4 + 25])
            .collect();
        assert!(blend_ops.contains(&1), "{blend_ops:?}");
        let back = Decode::new(&bytes).frames().unwrap();
        for (a, b) in src.iter().zip(&back) {
            assert_eq!(a.image.to_color(ColorType::Rgba), b.image.to_color(ColorType::Rgba));
        }
    }

    #[test]
    fn moving_sprite_uses_dispose_to_background_and_stays_exact() {
        let make = |step: u32| {
            let (w, h) = (64u32, 32u32);
            let mut data = vec![0u8; (w * h * 4) as usize];
            for y in 8..16u32 {
                for x in step * 12..step * 12 + 8 {
                    let v = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(97_531)) >> 5;
                    let i = ((y * w + x) * 4) as usize;
                    data[i..i + 4].copy_from_slice(&[v as u8, (v >> 3) as u8, (v >> 6) as u8, 255]);
                }
            }
            Frame {
                image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
                delay_ms: 40,
            }
        };
        let src: Vec<_> = (0..4).map(make).collect();
        let bytes = encode_frames(&src, Encode::Png, 0).unwrap();
        let dispose_ops: Vec<u8> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == b"fcTL")
            .map(|(i, _)| bytes[i + 4 + 24])
            .collect();
        assert_eq!(dispose_ops.len(), 4);
        assert!(dispose_ops.contains(&1), "{dispose_ops:?}");
        let back = Decode::new(&bytes).frames().unwrap();
        assert_eq!(back.len(), src.len());
        for (a, b) in src.iter().zip(&back) {
            assert_eq!(a.image.to_color(ColorType::Rgba), b.image.to_color(ColorType::Rgba));
        }
    }

    #[test]
    fn blinking_sprites_over_a_background_use_dispose_to_previous_and_stay_exact() {
        let (w, h) = (64u32, 32u32);
        let background = |x: u32, y: u32| (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(97_531)) >> 5;
        let make = |sprite: Option<u32>| {
            let mut data = Vec::with_capacity((w * h * 3) as usize);
            for y in 0..h {
                for x in 0..w {
                    let in_sprite = sprite.is_some_and(|s| (8..16).contains(&y) && (s * 12..s * 12 + 8).contains(&x));
                    let v = if in_sprite { 200 - x } else { background(x, y) };
                    data.extend_from_slice(&[v as u8, (v >> 3) as u8, (v >> 6) as u8]);
                }
            }
            Frame {
                image: Image::from_u8(w, h, ColorType::Rgb, data).unwrap(),
                delay_ms: 40,
            }
        };
        let src: Vec<_> = [None, Some(0), Some(2), Some(4), Some(1)]
            .into_iter()
            .map(make)
            .collect();
        let bytes = encode_frames(&src, Encode::Png, 0).unwrap();
        let dispose_ops: Vec<u8> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == b"fcTL")
            .map(|(i, _)| bytes[i + 4 + 24])
            .collect();
        assert_eq!(dispose_ops.len(), src.len());
        assert!(dispose_ops.contains(&2), "{dispose_ops:?}");
        let back = Decode::new(&bytes).frames().unwrap();
        assert_eq!(back.len(), src.len());
        for (a, b) in src.iter().zip(&back) {
            assert_eq!(a.image.to_color(ColorType::Rgb), b.image.to_color(ColorType::Rgb));
        }
    }

    #[test]
    fn frame_iterator_gives_the_same_frames() {
        let src: Vec<_> = (0..4).map(|i| frame(i, 10 * (i + 1), i % 2 == 0, true)).collect();
        let bytes = encode_frames(&src, Encode::Png, 2).unwrap();
        let lazy: Vec<Frame> = Decode::new(&bytes).frame_iter().unwrap().map(Result::unwrap).collect();
        assert_eq!(lazy, Decode::new(&bytes).frames().unwrap());
        assert_eq!(lazy.len(), 4);
        assert!(Decode::new(b"\x89PNG\r\n\x1a\n").frame_iter().is_err());
    }

    #[test]
    fn frame_iterator_of_a_plain_png_gives_one_frame() {
        let f = frame(3, 10, true, false);
        let bytes = f.image.encode(Encode::Png).unwrap();
        let lazy: Vec<_> = Decode::new(&bytes).frame_iter().unwrap().collect();
        assert_eq!(lazy.len(), 1);
        assert_eq!(lazy[0].as_ref().unwrap().image, f.image);
    }

    #[test]
    fn frame_iterator_stops_quietly_at_a_broken_later_frame() {
        let src: Vec<_> = (0..3).map(|i| frame(i, 10, false, false)).collect();
        let bytes = encode_frames(&src, Encode::Png, 0).unwrap();
        let cut = bytes.len() - bytes.len() / 4;
        let eager = Decode::new(&bytes[..cut]).frames();
        let lazy: Vec<_> = Decode::new(&bytes[..cut]).frame_iter().unwrap().collect();
        if let Ok(eager) = eager {
            assert_eq!(lazy.len(), eager.len());
        }
        assert!(lazy.iter().all(Result::is_ok));
    }

    #[test]
    fn single_and_identical_frames() {
        let f = frame(1, 10, false, false);
        let one = encode_frames(std::slice::from_ref(&f), Encode::Png, 0).unwrap();
        assert_eq!(Decode::new(&one).run().unwrap(), f.image.to_color(ColorType::Rgb));
        let same = encode_frames(&[f.clone(), f.clone(), f.clone()], Encode::Png, 0).unwrap();
        let back = Decode::new(&same).frames().unwrap();
        assert_eq!(back.len(), 3);
        assert_eq!(
            back[2].image.to_color(ColorType::Rgba),
            f.image.to_color(ColorType::Rgba)
        );
        encode_frames(&[], Encode::Png, 0).unwrap_err();
    }

    #[test]
    fn ffmpeg_reads_it() {
        let Ok(dir) = std::env::current_dir() else { return };
        let path = dir.join("tmp/test_out/apng_enc.png");
        let src: Vec<_> = (0..4).map(|i| frame(i, 100, true, true)).collect();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, encode_frames(&src, Encode::Png, 0).unwrap()).unwrap();
        let Ok(out) = crate::external::command("ffprobe")
            .args([
                "-v",
                "error",
                "-count_frames",
                "-select_streams",
                "v",
                "-show_entries",
                "stream=nb_read_frames",
                "-of",
                "csv=p=0",
            ])
            .arg(&path)
            .output()
        else {
            return;
        };
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "4",
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[cfg(feature = "webp")]
mod webp_encoder {
    use imagia::{ColorType, Decode, Encode, Frame, Image, encode_frames};

    fn frame(seed: u32, delay_ms: u32, alpha: bool, still_left: bool) -> Frame {
        let (w, h) = (41u32, 19u32);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = if !still_left || x > 21 {
                    x * 7 + y * 13 + seed * 31
                } else {
                    x * 3 + y
                };
                let a = if alpha && (x + y + seed).is_multiple_of(4) {
                    100
                } else {
                    255
                };
                data.extend_from_slice(&[v as u8, (v >> 1) as u8 ^ 7, (y * 11) as u8, a]);
            }
        }
        Frame {
            image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
            delay_ms,
        }
    }

    #[test]
    fn round_trip_is_exact() {
        for alpha in [false, true] {
            for still_left in [false, true] {
                let src: Vec<_> = (0..5).map(|i| frame(i, 30 * (i + 1), alpha, still_left)).collect();
                let bytes = encode_frames(&src, Encode::Webp, 2).unwrap();
                let back = Decode::new(&bytes).frames().unwrap();
                assert_eq!(back.len(), src.len());
                for (a, b) in src.iter().zip(&back) {
                    assert_eq!(a.delay_ms, b.delay_ms);
                    assert_eq!(
                        a.image.to_color(ColorType::Rgba),
                        b.image.to_color(ColorType::Rgba),
                        "alpha={alpha}"
                    );
                }
            }
        }
        encode_frames(&[], Encode::Webp, 0).unwrap_err();
    }

    #[test]
    fn frame_iterator_gives_the_same_frames() {
        let src: Vec<_> = (0..4).map(|i| frame(i, 10 * (i + 1), i % 2 == 0, true)).collect();
        let bytes = encode_frames(&src, Encode::Webp, 2).unwrap();
        let lazy: Vec<Frame> = Decode::new(&bytes).frame_iter().unwrap().map(Result::unwrap).collect();
        assert_eq!(lazy, Decode::new(&bytes).frames().unwrap());
        assert_eq!(lazy.len(), 4);
        assert!(Decode::new(b"RIFF\0\0\0\0WEBP").frame_iter().is_err());
    }

    #[test]
    fn frame_iterator_of_a_still_webp_gives_one_frame() {
        let f = frame(3, 10, true, false);
        let bytes = f.image.encode(Encode::Webp).unwrap();
        let lazy: Vec<_> = Decode::new(&bytes).frame_iter().unwrap().collect();
        assert_eq!(lazy.len(), 1);
        assert_eq!(lazy[0].as_ref().unwrap().image, f.image);
    }

    #[test]
    fn partial_decode_keeps_the_frames_before_a_truncated_one() {
        let src: Vec<_> = (0..4).map(|i| frame(i, 10 * (i + 1), false, false)).collect();
        let bytes = encode_frames(&src, Encode::Webp, 0).unwrap();
        let full = Decode::new(&bytes).frames().unwrap();
        let cut = &bytes[..bytes.len() - 24];
        let kept = Decode::new(cut).partial(true).frames().unwrap();
        assert!((3..=4).contains(&kept.len()), "{} frames", kept.len());
        for k in 0..3 {
            assert_eq!(kept[k], full[k], "frame {k}");
        }
    }

    #[test]
    fn frame_iterator_stops_quietly_at_a_broken_later_frame() {
        let src: Vec<_> = (0..3).map(|i| frame(i, 10, false, false)).collect();
        let bytes = encode_frames(&src, Encode::Webp, 0).unwrap();
        let cut = bytes.len() - bytes.len() / 4;
        let lazy: Vec<_> = Decode::new(&bytes[..cut])
            .frame_iter()
            .map(std::iter::Iterator::collect::<Vec<_>>)
            .unwrap_or_default();
        assert!(lazy.iter().all(Result::is_ok));
    }

    #[test]
    fn blending_is_chosen_for_split_changes_and_stays_exact() {
        let make = |seed: u32| {
            let (w, h) = (41u32, 19u32);
            let mut data = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    let v = if (6..=34).contains(&x) {
                        (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(97_531)) >> 7
                    } else {
                        x * 7 + y * 13 + seed * 31
                    };
                    let a = if (x, y) == (20, 9) { 0 } else { 255 };
                    data.extend_from_slice(&[v as u8, (v >> 1) as u8 ^ 7, (y * 11) as u8, a]);
                }
            }
            Frame {
                image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
                delay_ms: 40,
            }
        };
        let src: Vec<_> = (0..4).map(make).collect();
        let bytes = encode_frames(&src, Encode::Webp, 0).unwrap();
        let blends: Vec<bool> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == b"ANMF")
            .map(|(i, _)| bytes[i + 8 + 15] & 0b10 == 0)
            .collect();
        assert!(blends.contains(&true), "{blends:?}");
        let back = Decode::new(&bytes).frames().unwrap();
        for (a, b) in src.iter().zip(&back) {
            assert_eq!(a.image.to_color(ColorType::Rgba), b.image.to_color(ColorType::Rgba));
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/anim_blend.webp");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        if let Ok(out) = crate::external::command("webpmux").arg("-info").arg(&path).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(text.contains("Number of frames: 4"), "{text}");
        }
    }

    #[test]
    fn moving_sprite_uses_dispose_to_background_and_stays_exact() {
        let make = |step: u32| {
            let (w, h) = (64u32, 32u32);
            let mut data = vec![0u8; (w * h * 4) as usize];
            for y in 8..16u32 {
                for x in step * 12..step * 12 + 8 {
                    let v = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(97_531)) >> 5;
                    let i = ((y * w + x) * 4) as usize;
                    data[i..i + 4].copy_from_slice(&[v as u8, (v >> 3) as u8, (v >> 6) as u8, 255]);
                }
            }
            Frame {
                image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
                delay_ms: 40,
            }
        };
        let src: Vec<_> = (0..4).map(make).collect();
        let bytes = encode_frames(&src, Encode::Webp, 0).unwrap();
        let disposes: Vec<bool> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == b"ANMF")
            .map(|(i, _)| bytes[i + 8 + 15] & 1 != 0)
            .collect();
        assert_eq!(disposes.len(), 4);
        assert!(disposes.contains(&true), "{disposes:?}");
        let back = Decode::new(&bytes).frames().unwrap();
        assert_eq!(back.len(), src.len());
        for (a, b) in src.iter().zip(&back) {
            assert_eq!(a.image.to_color(ColorType::Rgba), b.image.to_color(ColorType::Rgba));
        }
    }

    #[test]
    fn webpmux_reads_it() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/anim_enc.webp");
        let src: Vec<_> = (0..4).map(|i| frame(i, 100, true, true)).collect();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, encode_frames(&src, Encode::Webp, 0).unwrap()).unwrap();
        let Ok(out) = crate::external::command("webpmux").arg("-info").arg(&path).output() else {
            return;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains("Number of frames: 4"),
            "{text} {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn smooth(seed: u32, alpha: bool) -> Frame {
        let (w, h) = (48u32, 32u32);
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let moved = if x > 24 { seed * 9 } else { 0 };
                let a = if alpha && x < 8 { 120 } else { 255 };
                data.extend_from_slice(&[(x * 4 + moved) as u8, (y * 6) as u8, (100 + x + y) as u8, a]);
            }
        }
        Frame {
            image: Image::from_u8(w, h, ColorType::Rgba, data).unwrap(),
            delay_ms: 40 + seed,
        }
    }

    #[test]
    fn lossy_animation_is_close_and_readable_by_libwebp() {
        for alpha in [false, true] {
            let src: Vec<_> = (0..4).map(|i| smooth(i, alpha)).collect();
            let bytes = encode_frames(&src, Encode::WebpLossy { quality: 90 }, 0).unwrap();
            let back = Decode::new(&bytes).frames().unwrap();
            assert_eq!(back.len(), 4);
            for (a, b) in src.iter().zip(&back) {
                assert_eq!(a.delay_ms, b.delay_ms);
                let (x, y) = (a.image.to_color(ColorType::Rgba), b.image.to_color(ColorType::Rgba));
                let total: u32 = x
                    .as_u8()
                    .unwrap()
                    .iter()
                    .zip(y.as_u8().unwrap())
                    .map(|(&p, &q)| u32::from(p.abs_diff(q)))
                    .sum();
                let mean = f64::from(total) / x.as_u8().unwrap().len() as f64;
                assert!(mean < 8.0, "alpha={alpha}: mean error {mean}");
            }
            let path =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tmp/test_out/anim_lossy_{alpha}.webp"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &bytes).unwrap();
            if let Ok(out) = crate::external::command("webpmux").arg("-info").arg(&path).output() {
                let text = String::from_utf8_lossy(&out.stdout);
                assert!(text.contains("Number of frames: 4"), "{text}");
            }
            if let Ok(out) = crate::external::command("anim_dump")
                .args(["-folder", "tmp/test_out", "-prefix", "lossy_dump_"])
                .arg(&path)
                .output()
            {
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            }
        }
    }
}

#[cfg(all(feature = "gif", feature = "png", feature = "webp"))]
#[test]
fn loop_counts_are_read_back() {
    let frame = |v: u8| imagia::Frame {
        image: imagia::Image::from_u8(6, 6, ColorType::Rgb, vec![v; 6 * 6 * 3]).unwrap(),
        delay_ms: 100,
    };
    let frames = [frame(10), frame(200)];
    for loops in [0u16, 3] {
        for how in [imagia::Encode::Gif, imagia::Encode::Png, imagia::Encode::Webp] {
            let bytes = imagia::encode_frames(&frames, how, loops).unwrap();
            assert_eq!(imagia::animation_loops(&bytes), Some(loops), "{how:?} {loops}");
        }
    }
    let still = frame(1).image.encode(imagia::Encode::Gif).unwrap();
    assert_eq!(imagia::animation_loops(&still), Some(1));
    assert_eq!(imagia::animation_loops(b"garbage"), None);
}

#[cfg(all(feature = "gif", feature = "png", feature = "webp"))]
#[test]
fn lazy_iterator_matches_frames_for_encoded_animations() {
    let frame = |seed: u32| {
        let data = (0..12 * 9 * 3).map(|i| (i * 11 + seed * 70) as u8).collect();
        imagia::Frame {
            image: imagia::Image::from_u8(12, 9, ColorType::Rgb, data).unwrap(),
            delay_ms: 40 + seed * 10,
        }
    };
    let src: Vec<_> = (0..4).map(frame).collect();
    for how in [imagia::Encode::Gif, imagia::Encode::Png, imagia::Encode::Webp] {
        let bytes = imagia::encode_frames(&src, how, 0).unwrap();
        let eager = Decode::new(&bytes).frames().unwrap();
        let lazy = Decode::new(&bytes)
            .frame_iter()
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(eager.len(), src.len(), "{how:?}");
        assert!(lazy == eager, "{how:?}");
    }
}

#[cfg(feature = "jxl")]
mod jxl_encoder {
    use imagia::{ColorType, Decode, Encode, Frame, Image, encode_frames};

    fn frame(seed: u32, delay_ms: u32, color: ColorType) -> Frame {
        let (w, h) = (37u32, 21u32);
        let data = (0..w * h * color.channels() as u32)
            .map(|i| (i * 7 + seed * 53 + (i / 5) * 3) as u8)
            .collect();
        Frame {
            image: Image::from_u8(w, h, color, data).unwrap(),
            delay_ms,
        }
    }

    #[test]
    fn round_trip_is_exact_with_delays_and_loops() {
        for color in [ColorType::Gray, ColorType::GrayAlpha, ColorType::Rgb, ColorType::Rgba] {
            for loops in [0u16, 3, 70] {
                let src: Vec<_> = [1, 40, 300, 5000]
                    .iter()
                    .enumerate()
                    .map(|(i, &d)| frame(i as u32, d, color))
                    .collect();
                let bytes = encode_frames(&src, Encode::Jxl, loops).unwrap();
                let back = Decode::new(&bytes).frames().unwrap();
                assert_eq!(back.len(), src.len(), "{color:?}");
                for (a, b) in src.iter().zip(&back) {
                    assert_eq!(a.delay_ms, b.delay_ms, "{color:?}");
                    assert_eq!(a.image, b.image, "{color:?}");
                }
                assert_eq!(imagia::animation_loops(&bytes), Some(loops), "{color:?} {loops}");
            }
        }
        encode_frames(&[], Encode::Jxl, 0).unwrap_err();
    }

    #[test]
    fn frame_iterator_gives_the_same_frames() {
        let src: Vec<_> = [10, 20, 30]
            .iter()
            .enumerate()
            .map(|(i, &d)| frame(i as u32, d, ColorType::Rgb))
            .collect();
        let bytes = encode_frames(&src, Encode::Jxl, 0).unwrap();
        let lazy: Vec<Frame> = Decode::new(&bytes).frame_iter().unwrap().map(Result::unwrap).collect();
        assert_eq!(lazy, Decode::new(&bytes).frames().unwrap());
        assert!(Decode::new(b"not an image").frame_iter().is_err());
    }

    #[test]
    fn partial_decode_keeps_the_frames_before_a_truncated_one() {
        let src: Vec<_> = (0..4).map(|i| frame(i, 10, ColorType::Rgb)).collect();
        let bytes = encode_frames(&src, Encode::Jxl, 0).unwrap();
        let cut = &bytes[..bytes.len() - 24];
        let kept = Decode::new(cut).partial(true).frames().unwrap();
        assert!(!kept.is_empty() && kept.len() < src.len());
        for (a, b) in src.iter().zip(&kept) {
            assert_eq!(a.image, b.image);
        }
    }

    /// A 64x64 picture of noise with a 3x3 square that moves.
    fn moving_square() -> Vec<Frame> {
        let noise = |i: u32| (i.wrapping_mul(0x9E37_79B1) >> 24) as u8;
        (0..10u32)
            .map(|n| {
                let pixels = (0..64 * 64u32).flat_map(|i| {
                    let (x, y) = (i % 64, i / 64);
                    let inside = (n * 5..n * 5 + 3).contains(&x) && (30..33).contains(&y);
                    if inside {
                        [250, 10, n as u8]
                    } else {
                        [noise(i * 3), noise(i * 3 + 1), noise(i * 3 + 2)]
                    }
                });
                let image = Image::from_u8(64, 64, ColorType::Rgb, pixels.collect()).unwrap();
                Frame { image, delay_ms: 40 }
            })
            .collect()
    }

    #[test]
    fn only_the_changed_rectangle_is_stored() {
        let src = moving_square();
        for how in [Encode::Jxl, Encode::JxlLosslessWp] {
            let first = encode_frames(&src[..1], how, 0).unwrap();
            let all = encode_frames(&src, how, 0).unwrap();
            assert!(
                all.len() < first.len() * 3 / 2,
                "{how:?}: {} after {}",
                all.len(),
                first.len()
            );
            assert_eq!(Decode::new(&all).frames().unwrap(), src, "{how:?}");
        }
    }

    #[test]
    fn unchanged_frames_and_a_delay_of_zero_are_kept() {
        let mut src = vec![frame(1, 0, ColorType::Rgba); 3];
        let bytes = encode_frames(&src, Encode::Jxl, 0).unwrap();
        for f in &mut src {
            f.delay_ms = 1;
        }
        assert_eq!(Decode::new(&bytes).frames().unwrap(), src);
    }

    #[test]
    fn a_first_frame_without_alpha_does_not_drop_the_alpha_of_the_others() {
        let src = [frame(1, 10, ColorType::Gray), frame(2, 10, ColorType::Rgba)];
        let bytes = encode_frames(&src, Encode::Jxl, 0).unwrap();
        let back = Decode::new(&bytes).frames().unwrap();
        assert_eq!(back[0].image, src[0].image.to_color(ColorType::Rgba));
        assert_eq!(back[1].image, src[1].image);
    }

    #[test]
    fn lossy_frames_stay_close_with_exact_alpha() {
        let src: Vec<Frame> = (0..3u32)
            .map(|n| {
                let pixels = (0..90 * 70u32).flat_map(|i| {
                    let (x, y) = (i % 90, i / 90);
                    let lit = if x > 40 && y > 30 { n * 25 } else { 0 };
                    [
                        (60 + x + lit) as u8,
                        (200 - y * 2) as u8,
                        90,
                        if x == n { 0 } else { 255 },
                    ]
                });
                let image = Image::from_u8(90, 70, ColorType::Rgba, pixels.collect()).unwrap();
                Frame { image, delay_ms: 20 }
            })
            .collect();
        let bytes = encode_frames(&src, Encode::JxlLossy { quality: 95 }, 0).unwrap();
        let back = Decode::new(&bytes).frames().unwrap();
        assert_eq!(back.len(), 3);
        for (a, b) in src.iter().zip(&back) {
            let (a, b) = (a.image.as_u8().unwrap(), b.image.as_u8().unwrap());
            let mut error = 0;
            for (p, q) in a.chunks(4).zip(b.chunks(4)) {
                assert_eq!(p[3], q[3]);
                error += (0..3).map(|c| u32::from(p[c].abs_diff(q[c]))).sum::<u32>();
            }
            assert!(
                error < 2 * 3 * 90 * 70,
                "mean error {}",
                f64::from(error) / f64::from(3 * 90 * 70)
            );
        }
    }

    #[test]
    fn mismatched_frames_are_refused() {
        let a = frame(0, 10, ColorType::Rgb);
        let mut b = frame(1, 10, ColorType::Rgb);
        b.image = Image::from_u8(36, 21, ColorType::Rgb, vec![0; 36 * 21 * 3]).unwrap();
        encode_frames(&[a, b], Encode::Jxl, 0).unwrap_err();
    }
}

#[cfg(feature = "jxl")]
#[test]
fn jxl_limits_apply_before_decoding() {
    use imagia::{Decode, Encode, Limits};
    let image = imagia::Image::from_u8(300, 200, ColorType::Rgb, vec![7; 300 * 200 * 3]).unwrap();
    let bytes = image.encode(Encode::Jxl).unwrap();
    let tight = Limits {
        max_pixels: 1000,
        ..Limits::default()
    };
    Decode::new(&bytes).limits(tight).run().unwrap_err();
    Decode::new(&bytes).run().unwrap();
}

#[test]
fn partial_decode_of_a_truncated_gif_or_apng_keeps_the_leading_frames() {
    for ext in ["gif", "png"] {
        let name = format!("keep.{ext}");
        let bytes = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/animation")
                .join(&name),
        )
        .unwrap();
        let full = Decode::new(&bytes).frames().unwrap();
        assert_eq!(full.len(), 5, "{ext}");

        let cut = &bytes[..bytes.len() - 24];
        let kept = Decode::new(cut).partial(true).frames().unwrap();
        assert!((4..=5).contains(&kept.len()), "{ext}: {} frames", kept.len());
        for k in 0..4 {
            assert!(kept[k].image == full[k].image, "{ext} frame {k}");
            assert_eq!(kept[k].delay_ms, DELAYS[k], "{ext} frame {k}");
        }

        let lazy = Decode::new(cut)
            .partial(true)
            .frame_iter()
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(lazy.len(), kept.len(), "{ext} lazy");
    }
}

#[test]
fn frame_count_and_has_alpha() {
    let name = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/animation"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .find(|n| n.ends_with(".gif"))
        .unwrap();
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/animation")
            .join(&name),
    )
    .unwrap();
    assert_eq!(imagia::frame_count(&bytes).unwrap(), DELAYS.len());
    let rgba = imagia::Image::from_u8(2, 2, ColorType::Rgba, vec![0; 16]).unwrap();
    let png = rgba.encode(imagia::Encode::Png).unwrap();
    assert!(imagia::info(&png).unwrap().has_alpha());
    assert_eq!(imagia::frame_count(&png).unwrap(), 1);
}

#[test]
fn frame_count_matches_decoded_frames() {
    for name in ["keep", "clear"] {
        for ext in ["gif", "png", "webp"] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/animation/{name}.{ext}"));
            let bytes = std::fs::read(path).unwrap();
            let decoded = Decode::new(&bytes).frames().unwrap().len();
            assert_eq!(imagia::frame_count(&bytes).unwrap(), decoded, "{name}.{ext}");
        }
    }
}
