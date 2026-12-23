//! `encode_placed_frames`: frames written with the caller's offsets, dispose and blend flags.
#![allow(clippy::unwrap_used)]
use imagia::{BlendMode, ColorType, Decode, DisposeMode, Encode, Image, PlacedFrame};

fn solid(w: u32, h: u32, rgba: [u8; 4]) -> Image {
    Image::from_u8(w, h, ColorType::Rgba, rgba.repeat((w * h) as usize)).unwrap()
}

fn pixel(image: &Image, x: usize, y: usize) -> [u8; 4] {
    let rgba = image.to_color(ColorType::Rgba);
    let i = (y * rgba.width() as usize + x) * 4;
    rgba.as_u8().unwrap()[i..i + 4].try_into().unwrap()
}

fn placed(image: Image, x: u32, y: u32, dispose: DisposeMode, blend: BlendMode) -> PlacedFrame {
    PlacedFrame {
        image,
        x,
        y,
        delay_ms: 40,
        dispose,
        blend,
    }
}

fn sample_frames() -> Vec<PlacedFrame> {
    vec![
        placed(
            solid(8, 6, [255, 0, 0, 255]),
            0,
            0,
            DisposeMode::None,
            BlendMode::Source,
        ),
        placed(
            solid(2, 2, [0, 0, 255, 255]),
            2,
            2,
            DisposeMode::Background,
            BlendMode::Source,
        ),
        placed(solid(2, 2, [0, 255, 0, 255]), 4, 2, DisposeMode::None, BlendMode::Over),
    ]
}

#[test]
fn placed_webp_frames_keep_flags_and_offsets() {
    for how in [Encode::Webp, Encode::WebpLossy { quality: 100 }] {
        let bytes = imagia::encode_placed_frames((8, 6), &sample_frames(), how, 3).unwrap();
        let frames = Decode::new(&bytes).frames().unwrap();
        assert_eq!(frames.len(), 3);
        assert!(frames.iter().all(|f| f.delay_ms == 40));
        let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) < 24);
        assert!(near(pixel(&frames[1].image, 2, 2), [0, 0, 255, 255]), "{how:?}");
        assert!(near(pixel(&frames[1].image, 0, 0), [255, 0, 0, 255]), "{how:?}");
        assert_eq!(pixel(&frames[2].image, 2, 2)[3], 0, "disposed to background {how:?}");
        assert!(near(pixel(&frames[2].image, 4, 2), [0, 255, 0, 255]), "{how:?}");
        assert!(near(pixel(&frames[2].image, 0, 5), [255, 0, 0, 255]), "{how:?}");
        if how == Encode::Webp {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/placed_frames.webp");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &bytes).unwrap();
        }
    }
}

#[test]
fn placed_frames_reject_bad_geometry() {
    let off_canvas = vec![placed(solid(4, 4, [0; 4]), 6, 0, DisposeMode::None, BlendMode::Over)];
    imagia::encode_placed_frames((8, 6), &off_canvas, Encode::Webp, 0).unwrap_err();
    let odd = vec![placed(solid(2, 2, [0; 4]), 1, 0, DisposeMode::None, BlendMode::Over)];
    imagia::encode_placed_frames((8, 6), &odd, Encode::Webp, 0).unwrap_err();
    imagia::encode_placed_frames((8, 6), &[], Encode::Webp, 0).unwrap_err();
    imagia::encode_placed_frames((8, 6), &sample_frames(), Encode::Qoi, 0).unwrap_err();
}

#[test]
fn placed_gif_frames_keep_offsets_and_disposal() {
    let frames = vec![
        placed(
            solid(8, 6, [255, 0, 0, 255]),
            0,
            0,
            DisposeMode::None,
            BlendMode::Source,
        ),
        placed(
            solid(3, 2, [0, 0, 255, 255]),
            1,
            3,
            DisposeMode::Background,
            BlendMode::Over,
        ),
        placed(solid(2, 2, [0, 255, 0, 255]), 4, 2, DisposeMode::None, BlendMode::Over),
    ];
    let bytes = imagia::encode_placed_frames((8, 6), &frames, Encode::Gif, 2).unwrap();
    let decoded = Decode::new(&bytes).frames().unwrap();
    assert_eq!(decoded.len(), 3);
    assert_eq!(pixel(&decoded[1].image, 1, 3), [0, 0, 255, 255]);
    assert_eq!(pixel(&decoded[1].image, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&decoded[2].image, 1, 3)[3], 0, "disposed to background");
    assert_eq!(pixel(&decoded[2].image, 4, 2), [0, 255, 0, 255]);
    assert_eq!(pixel(&decoded[2].image, 0, 0), [255, 0, 0, 255]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/placed_frames.gif");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, &bytes).unwrap();
}

#[test]
fn placed_gif_rejects_source_blend_with_transparency_and_bad_geometry() {
    let clear = vec![placed(solid(2, 2, [0; 4]), 0, 0, DisposeMode::None, BlendMode::Source)];
    imagia::encode_placed_frames((8, 6), &clear, Encode::Gif, 0).unwrap_err();
    let off_canvas = vec![placed(
        solid(4, 4, [9, 9, 9, 255]),
        6,
        0,
        DisposeMode::None,
        BlendMode::Over,
    )];
    imagia::encode_placed_frames((8, 6), &off_canvas, Encode::Gif, 0).unwrap_err();
}

#[test]
fn placed_png_frames_keep_offsets_disposal_and_blend() {
    let frames = vec![
        placed(
            solid(8, 6, [255, 0, 0, 255]),
            0,
            0,
            DisposeMode::None,
            BlendMode::Source,
        ),
        placed(
            solid(3, 2, [0, 0, 255, 255]),
            1,
            3,
            DisposeMode::Background,
            BlendMode::Over,
        ),
        placed(solid(2, 2, [0, 255, 0, 255]), 4, 2, DisposeMode::None, BlendMode::Over),
    ];
    let bytes = imagia::encode_placed_frames((8, 6), &frames, Encode::Png, 2).unwrap();
    let decoded = Decode::new(&bytes).frames().unwrap();
    assert_eq!(decoded.len(), 3);
    assert!(decoded.iter().all(|f| f.delay_ms == 40));
    assert_eq!(pixel(&decoded[1].image, 1, 3), [0, 0, 255, 255]);
    assert_eq!(pixel(&decoded[1].image, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&decoded[2].image, 1, 3)[3], 0, "disposed to background");
    assert_eq!(pixel(&decoded[2].image, 4, 2), [0, 255, 0, 255]);
    assert_eq!(pixel(&decoded[2].image, 0, 0), [255, 0, 0, 255]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/placed_frames.png");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, &bytes).unwrap();
}

#[test]
fn placed_png_rejects_bad_geometry() {
    let off_canvas = vec![placed(solid(4, 4, [0; 4]), 6, 0, DisposeMode::None, BlendMode::Over)];
    imagia::encode_placed_frames((8, 6), &off_canvas, Encode::Png, 0).unwrap_err();
    let partial = vec![placed(solid(2, 2, [0; 4]), 0, 0, DisposeMode::None, BlendMode::Over)];
    imagia::encode_placed_frames((8, 6), &partial, Encode::Png, 0).unwrap_err();
    let whole = vec![placed(
        solid(8, 6, [1, 2, 3, 255]),
        0,
        0,
        DisposeMode::None,
        BlendMode::Over,
    )];
    imagia::encode_placed_frames((8, 6), &whole, Encode::Png, 0).unwrap();
}

/// The delay is a fraction of 16-bit numbers: thousandths end at 65.535 s, coarser units go on.
#[cfg(feature = "png")]
#[test]
fn long_png_delays_are_not_cut() {
    let delays = [40, 65_535, 90_000, 700_040, 6_600_400, u32::MAX];
    let written = [40, 65_535, 90_000, 700_000, 6_600_000, 65_535_000];
    let images = (0..6).map(|n| solid(2, 2, [n * 40, 0, 0, 255]));
    let frames: Vec<_> = images
        .zip(delays)
        .map(|(image, delay_ms)| imagia::Frame { image, delay_ms })
        .collect();
    let placed: Vec<_> = frames
        .iter()
        .map(|frame| PlacedFrame {
            delay_ms: frame.delay_ms,
            ..placed(frame.image.clone(), 0, 0, DisposeMode::None, BlendMode::Source)
        })
        .collect();
    for file in [
        imagia::encode_frames(&frames, Encode::Png, 0).unwrap(),
        imagia::encode_placed_frames((2, 2), &placed, Encode::Png, 0).unwrap(),
    ] {
        let read: Vec<_> = Decode::new(&file)
            .frames()
            .unwrap()
            .iter()
            .map(|f| f.delay_ms)
            .collect();
        assert_eq!(read, written);
    }
}
