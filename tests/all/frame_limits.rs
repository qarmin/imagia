//! `Limits::max_bytes` bounds the total of all frames or pages, not only each one.
#![cfg(all(feature = "gif", feature = "png", feature = "tiff"))]
#![allow(clippy::unwrap_used)]
use imagia::{ColorType, Decode, Encode, Error, Frame, Image, Limits, encode_frames};

const SIDE: u32 = 16;
const FRAMES: usize = 6;

fn frame(n: usize, color: ColorType) -> Frame {
    frame_of(SIDE, n, color)
}

fn frame_of(side: u32, n: usize, color: ColorType) -> Frame {
    let channels = color.channels();
    let mut data = Vec::new();
    for _y in 0..side {
        for x in 0..side {
            let shade = ((x as usize / 4 + n) * 40) as u8;
            for c in 0..channels {
                data.push(if c == 3 { 255 } else { shade.wrapping_add(c as u8 * 17) });
            }
        }
    }
    Frame {
        image: Image::from_u8(side, side, color, data).unwrap(),
        delay_ms: 20,
    }
}

fn limits_for_three_frames() -> Limits {
    limits_for(3, SIDE, SIDE)
}

fn limits_for(frames: u64, width: u32, height: u32) -> Limits {
    Limits {
        max_bytes: u64::from(width * height) * 4 * frames,
        ..Limits::default()
    }
}

fn check(how: Encode, color: ColorType) {
    let frames: Vec<Frame> = (0..FRAMES).map(|n| frame(n, color)).collect();
    let bytes = encode_frames(&frames, how, 0).unwrap();
    let all = Decode::new(&bytes).frames().unwrap();
    assert_eq!(all.len(), FRAMES, "{how:?}: default limits keep every frame");
    let err = Decode::new(&bytes).limits(limits_for_three_frames()).frames();
    assert!(
        matches!(err, Err(Error::LimitExceeded { .. })),
        "{how:?}: six frames must exceed a three frame budget"
    );
    let first = encode_frames(&frames[..1], how, 0).unwrap();
    assert!(
        Decode::new(&first).limits(limits_for_three_frames()).frames().is_ok(),
        "{how:?}: one frame fits"
    );
}

#[test]
fn gif_total_is_limited() {
    check(Encode::Gif, ColorType::Rgb);
}

#[test]
fn apng_total_is_limited() {
    check(Encode::Png, ColorType::Rgba);
}

#[test]
fn tiff_pages_total_is_limited() {
    check(Encode::Tiff, ColorType::Rgb);
}

/// The iterator holds one frame at a time, so only the size of a frame counts, not the length of the animation.
#[test]
fn frame_iter_streams_past_the_total() {
    let check = |name: &str, bytes: &[u8], limits: Limits| {
        let all = Decode::new(bytes).frames().unwrap();
        let err = Decode::new(bytes).limits(limits).frames();
        assert!(matches!(err, Err(Error::LimitExceeded { .. })), "{name}: {err:?}");
        let lazy = Decode::new(bytes).limits(limits).frame_iter().unwrap();
        let lazy = lazy.collect::<Result<Vec<_>, _>>().unwrap();
        assert!(lazy == all, "{name}: {} of {} frames", lazy.len(), all.len());
    };
    // the tables and float planes of the JPEG XL decoder count against the limit too
    const LARGER_SIDE: u32 = 96;
    let frames: Vec<Frame> = (0..FRAMES).map(|n| frame_of(LARGER_SIDE, n, ColorType::Rgba)).collect();
    for how in [
        Encode::Gif,
        Encode::Png,
        #[cfg(feature = "webp")]
        Encode::Webp,
        #[cfg(feature = "jxl")]
        Encode::Jxl,
    ] {
        let bytes = encode_frames(&frames, how, 0).unwrap();
        check(&format!("{how:?}"), &bytes, limits_for(5, LARGER_SIDE, LARGER_SIDE));
    }
    #[cfg(feature = "avif")]
    {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/avif_fixtures/sequence/anim.avif");
        let bytes = std::fs::read(file).unwrap();
        let info = imagia::info(&bytes).unwrap();
        check("avif", &bytes, limits_for(3, info.width, info.height));
    }
}
