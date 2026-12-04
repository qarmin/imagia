//! Frames of animated GIF, APNG and WebP files (tests/animation, written by scripts/make_animation_fixtures.py).
#![allow(clippy::unwrap_used)]
use std::path::Path;

use imgalifier::{ColorType, Decode, Limits};

const DELAYS: [u32; 5] = [100, 150, 80, 200, 50];

fn frames(name: &str) -> Vec<imgalifier::Frame> {
    let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/animation").join(name)).unwrap();
    Decode::new(&bytes).frames().unwrap()
}

fn squares(frame: &imgalifier::Frame) -> String {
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
            assert!(
                !matches!(result, Err(imgalifier::Error::Panic { .. })),
                "{name} cut {cut}"
            );
        }
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0x5A;
            let result = Decode::new(&damaged).frames();
            assert!(
                !matches!(result, Err(imgalifier::Error::Panic { .. })),
                "{name} byte {at}"
            );
        }
    }
}
